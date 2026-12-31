"""Rules that read a named period: fiscal months, quarters, halves, months, years and
assessment years; counts back and ahead ("3 months ago"); "last", "this" and "next";
and a part of a period ("the end of March").
"""

from __future__ import annotations

import re

from ._rule_parts import (
    _AGO_FUTURE,
    _AGO_WORDS,
    _BARE_YEAR,
    _BASIS_WORD,
    _COUNT,
    _COUNTS_NOTHING,
    _CY_WORD,
    _DIRWORD,
    _FY_WORD,
    _HWORD,
    _MARKED_YEAR,
    _MONTH,
    _NUM,
    _ORD,
    _QWORD,
    _REL_YEAR,
    _THE_YEAR,
    _UNIT,
    _YEAR,
    _YEAR_NOT_A_COUNT,
    _YEAR_SUFFIX,
    Parts,
    _basis_of,
    _direction_of,
    _fy_label_of_span,
    _month_year_basis,
    _not_one_fiscal_year,
    _period_suffix,
    _pivot_year,
    _scale_of,
    _unit_of,
    _year_from_suffix,
    parse_year_token,
)
from ._rules_dates import _DECADE, _TO_DATE, _p_decade, _p_numeric_month, _p_period_ending
from .config import WranglerConfig
from .spec import Kind, Part, Spec
from .types import Anchor, Basis, Grain
from .vocab import (
    MONTHS,
    find_month,
    ordinal_to_int,
    word_to_int,
)


def _p_period_to_date(text: str, cfg: WranglerConfig) -> Spec | None:
    """"this year to date", "Q3 to date", "March 2024 to date".

    Only the abbreviations and "year to date" were read before. Spelled out with "this",
    or with a named period, the period was read and "to date" was left over -- so the
    safety net flagged it at 0.5 and the answer was the whole period, future included.
    """
    m = re.match(rf"\s*(.+?){_TO_DATE}\b", text, re.IGNORECASE)
    if not m:
        return None
    target = _target_spec(m.group(1), cfg)
    if target is None:
        return None
    return target.with_(through_today=True)


def _p_fiscal_month(text: str, cfg: WranglerConfig) -> Spec | None:
    """An index into a fiscal year, not a calendar month: "the third month of FY24"."""
    m = re.match(rf"\s*(?:the\s+)?({_ORD})\s+month", text, re.IGNORECASE)
    if not m:
        return None
    index = ordinal_to_int(m.group(1))
    if index is None or not 1 <= index <= 12:
        return None
    year, basis = _year_from_suffix(text, cfg)
    return Spec(Kind.FISCAL_MONTH, year=year, index=index, basis=basis or Basis.FISCAL)


#: "1h" and "2h" are hours far more often than halves -- "a 2h drive" read as H2 -- and
#: "4q" is rarely a quarter. A digit written *before* the letter is the finance shorthand
#: when the letter is a capital (1H, 3Q), the rule the bare COB acronym follows, or when a
#: year comes after it ("from 1q 2024 to 3q 2024"). "1h 30m" and "1h24" have neither. The
#: scanner lowers text before matching, so case is checked on the original fragment.
_DIGIT_FIRST = re.compile(r"\b[1-4]\s*([qQhH])(?![a-zA-Z])")
_YEAR_AFTER = re.compile(r"\s+(?:(?:'\d{2}|(?:19|20)\d{2})\b|[fFcC]\.?[yY])")


def _digit_first_is_capital(text: str) -> bool:
    m = _DIGIT_FIRST.search(text)
    if m is None or m.group(1).isupper():
        return True
    return _YEAR_AFTER.match(text, m.end()) is not None


def _p_quarter(text: str, cfg: WranglerConfig) -> Spec | None:
    if not _digit_first_is_capital(text):
        return None
    low = text.lower()
    index: int | None = None
    m = re.search(rf"{_QWORD}\s*([1-4])(?!\d)", low)
    if m:
        index = int(m.group(1))
    else:
        m2 = re.search(rf"({_ORD})\s*{_QWORD}", low)
        if m2:
            index = ordinal_to_int(m2.group(1))
    if index is None or not 1 <= index <= 4:
        return None
    year, basis, offset = _period_suffix(text, cfg)
    return Spec(Kind.ABS_QUARTER, year=year, index=index, basis=basis, year_offset=offset)


#: Quarters with the Q said once: "Q2 and 3 of FY25", "quarters 1, 2 and 3 of 2024", "Q2 & 3
#: 2024". Only with a year after them, which "Q2 and 3 people" has not.
_QUARTER_LIST = (
    rf"{_QWORD}\s*[1-4]\b(?:\s*,\s*[1-4]\b)*\s*(?:,\s*)?(?:and\s+|or\s+|&\s*)[1-4]\b"
)
_QUARTERS_OF = (
    rf"(?:\s*{_MARKED_YEAR}|\s+of\s+(?:{_THE_YEAR})?(?:{_MARKED_YEAR}|{_BARE_YEAR})"
    # Not a count: "Q1 and 2 2000 customers churned".
    rf"|\s+{_YEAR_NOT_A_COUNT}|\s+of\s+{_REL_YEAR})(?![-/.]?\d)"
)
#: The same with only commas, "Q2, 3 of FY25", where "3 of FY25 hires" would count: so only
#: where nothing that can be counted follows.
_QUARTER_COMMAS = rf"{_QWORD}\s*[1-4]\b(?:\s*,\s*[1-4]\b)+"
_COMMAS_OF = (
    rf"\s+of\s+(?:{_THE_YEAR})?(?:{_MARKED_YEAR}|{_BARE_YEAR})(?![-/.]?\d){_COUNTS_NOTHING}"
)


def _p_quarter_list(text: str, cfg: WranglerConfig) -> Parts | None:
    """Each quarter of "Q2 and 3 of FY25", as "Q2 and Q3 of FY25" has them. REGRESSION: "3 of
    FY25" was the 3rd of April."""
    listed = re.match(rf"{_QUARTER_LIST}|{_QUARTER_COMMAS}", text, re.IGNORECASE)
    if listed is None:
        return None
    of = text[listed.end() :]
    numbers = list(re.finditer(r"[1-4]", listed.group()))
    parts: Parts = []
    for i, n in enumerate(numbers):
        spec = _p_quarter(f"Q{n.group()} {of}", cfg)
        if spec is None:
            return None
        end = len(text) if n is numbers[-1] else n.end()
        parts.append((spec, n.start() if i else 0, end))
    return parts


#: A quarter or half as a label: Q3, 3Q, H1, 1H, and written out -- "Qtr 3", "Qtr. 3",
#: "Quarter 3", "Half 1" -- so a year joins them as it joins Q3. REGRESSION: "Qtr 3-24" was
#: this year's Q3, "2024QTR3" and "FY24Qtr3" were nothing, and "FY2024-25QTR3" was FY2024.
_QH = r"(?:(?:quarter|qtrs?\.?|q)\s*[1-4]|[1-4]\s*q|(?:half|h)\s*[12]|[12]\s*h)"
#: An FY or CY touching the H of "1HFY24", "1HCY 2024", where no word boundary falls.
_H_FY = r"(?=[fc]\.?y\.?[\s-]*'?\d)"
#: A basis written beside one: "fiscal Q3", "Q3 FY", "calendar H1".
_BASIS_TAG = r"(?:fiscal|financial|calendar|fy|cy)"

#: The spellings that the quarter and half rules either split apart or never saw, each a
#: full match on the fragment so the label and the year cannot be confused -- "3Q24" read
#: left to right has a "Q2" in it.
_LABELLED_FORMS = tuple(
    re.compile(p, re.IGNORECASE)
    for p in (
        rf"\s*(?P<basis>{_BASIS_TAG})\s+(?P<qh>{_QH})(?P<tail>.*)",          # fiscal Q3 [2024]
        rf"\s*(?P<qh>{_QH})\s+(?P<basis>fiscal|financial|calendar|fy|cy)\s*",  # Q3 fiscal
        rf"\s*(?P<qh>{_QH})['/-](?P<yr>\d{{2}}(?:\d{{2}})?)\s*",               # Q3'24 Q3/2024
        rf"\s*(?P<yr>(?:19|20)\d{{2}})\s*(?:-\s*)?(?P<qh>{_QH})\s*",                # 2024-Q3 2024Q3
        rf"\s*(?P<basis>{_FY_WORD}|{_CY_WORD})[\s-]*'?(?P<yr>\d{{2,4}})"          # FY2024-25 Q3
        rf"(?P<span>[-/]'?\d{{2,4}})?\s*(?:-\s*)?(?P<qh>{_QH})\s*",
        r"\s*(?P<qh>[1-4]\s*q|[12]\s*h)\s*'?(?P<yr>\d{2,4})\s*",             # 3Q24 1H2024
    )
)


def _p_labelled_period(text: str, cfg: WranglerConfig) -> Spec | None:
    """"fiscal Q3", "Q3 FY", "Q3'24", "Q3-2024", "2024-Q3", "FY24 Q3", "3Q24", "1H24".

    Each of these used to lose part of itself, and confidently. A stated basis was dropped,
    so "fiscal Q3" followed the configured default and became a calendar quarter under a
    calendar one. An attached year was dropped, so "Q3'24" meant Q3 of *this* year. And
    a dash between year and quarter read as a range, so "2024-Q3" ran from January 2024
    to the end of Q3.

    The result is the same shape "Q3 2024" produces, so with no basis written it follows
    ``bare_period_basis`` exactly as that does.
    """
    if not _digit_first_is_capital(text):
        return None
    for form in _LABELLED_FORMS:
        m = form.fullmatch(text)
        if m:
            break
    else:
        return None
    groups = m.groupdict()
    qh = re.sub(r"\s+", "", groups["qh"]).lower()
    digit = int(re.search(r"\d", qh).group(0))  # type: ignore[union-attr]
    kind = Kind.ABS_QUARTER if "q" in qh else Kind.ABS_HALF
    if not (1 <= digit <= (4 if kind is Kind.ABS_QUARTER else 2)):
        return None

    basis: Basis | None = None
    word = (groups.get("basis") or "").strip().lower()
    if word:
        basis = Basis.CALENDAR if word.startswith("c") else Basis.FISCAL

    year: int | None = None
    if groups.get("span"):
        # "FY2024-25 Q3": a quarter of the fiscal year written with both its years.
        year = _fy_label_of_span(groups["yr"] + groups["span"], cfg)
        if year is None:
            raise ValueError(_not_one_fiscal_year(text))
        basis = Basis.FISCAL
    elif groups.get("yr"):
        year = _pivot_year(groups["yr"], cfg)
    elif groups.get("tail"):
        year, tail_basis = _year_from_suffix(groups["tail"], cfg)
        if groups["tail"].strip() and year is None:
            return None  # something follows that is not a year; leave it to other rules
        basis = basis or tail_basis
    return Spec(kind, year=year, index=digit, basis=basis)


def _p_half(text: str, cfg: WranglerConfig) -> Spec | None:
    if not _digit_first_is_capital(text):
        return None
    low = text.lower()
    index: int | None = None
    m = re.search(r"\bh\s*([12])(?!\d)", low) or re.search(r"\bhalf\s*([12])(?!\d)", low)
    if m:
        index = int(m.group(1))
    else:
        m2 = re.search(rf"\b([12])\s*h(?:\b|{_H_FY})", low)
        if m2:
            index = int(m2.group(1))
        else:
            m3 = re.search(rf"({_ORD})\s+{_HWORD}", low)
            if m3:
                index = ordinal_to_int(m3.group(1))
    if index is None or index not in (1, 2):
        return None
    year, basis, offset = _period_suffix(text, cfg)
    return Spec(Kind.ABS_HALF, year=year, index=index, basis=basis, year_offset=offset)


def _p_month(text: str, cfg: WranglerConfig) -> Spec | None:
    """"June", "June 2025", "June FY25", "Jun-FY25".

    A plain year beside a month is the calendar year the month falls in, whatever
    year_basis says -- nobody means June 2024 by "June 2025". Only FY makes the year a
    fiscal label, and then the month is the one inside that fiscal year: with an April
    year, "June FY25" is June 2024. The label is kept as written and looked up when
    resolved, so in "Oct to Mar FY25" each end lands in its own calendar year.
    """
    month = find_month(text)
    if month is None:
        return None
    year, rel_basis, offset = _period_suffix(text, cfg)
    # "June of this fiscal year": the June inside the fiscal year in progress.
    basis = _month_year_basis(text) if year is not None else rel_basis
    return Spec(Kind.ABS_MONTH, year=year, month=month, year_offset=offset, basis=basis)


_NEAREST = {"last": -1, "previous": -1, "this": 0, "next": 1, "coming": 1}


def _p_month_nearest(text: str, cfg: WranglerConfig) -> Spec | None:
    """"last March", "this March", "next March" -- the nearest one to today.

    REGRESSION: matched nothing at all, though "March last year" and "last Monday" did.
    """
    m = re.match(rf"\s*(last|this|next|previous|coming)\s+({_MONTH})", text, re.IGNORECASE)
    if not m:
        return None
    if m.group(2) == "may":
        return None  # "at last may we" -- a lower-case "may" is the verb
    return Spec(
        Kind.ABS_MONTH, month=MONTHS[m.group(2).lower()], nearest=_NEAREST[m.group(1).lower()]
    )


def _p_year(text: str, cfg: WranglerConfig) -> Spec | None:
    year, basis = parse_year_token(text, cfg)
    if year is None:
        return None
    # FY or CY sets the basis; with only the word "year" -- "the year 2013" -- it stays
    # unset and year_basis decides, the same as for a bare "2013".
    return Spec(Kind.ABS_YEAR, year=year, basis=basis)


#: The year a fiscal year's income is assessed in, as tax returns in India and Bangladesh
#: name it: always the year after. "AY 2025-26" is the fiscal year 2024-25.
_AY_WORD = r"(?:a\.?y\.?|assessment\s+year)"


def _p_assessment_year(text: str, cfg: WranglerConfig) -> Spec | None:
    """"AY 2025-26", "A.Y. 2025-26", "assessment year 2025-26", "AY26": the fiscal year
    before it, whose income it assesses, on the configured fiscal calendar.

    REGRESSION: "AY 2015-16" was declined as an academic year, which is written out --
    "academic year 2015-16" -- where AY names the tax year.
    """
    digits = re.sub(rf"^\s*{_AY_WORD}", "", text, flags=re.IGNORECASE)
    try:
        label, _ = parse_year_token(f"FY{digits.strip(' -')}", cfg)
    except ValueError:
        raise ValueError(_not_one_fiscal_year(text)) from None
    if label is None:
        return None
    return Spec(Kind.ABS_YEAR, year=label - 1, basis=Basis.FISCAL)


def _p_bare_year(text: str, cfg: WranglerConfig) -> Spec | None:
    m = re.fullmatch(rf"\s*({_BARE_YEAR})\s*", text)
    if not m:
        return None
    # Nothing says which kind of year, so year_basis decides -- "2024", "in 2024" and "the
    # year 2024" are read alike, and alike with "Q4 2024" and "the second half of 2024".
    return Spec(Kind.ABS_YEAR, year=int(m.group(1)), confidence=0.8)


def _p_ago(text: str, cfg: WranglerConfig) -> Spec | None:
    m = re.match(rf"\s*({_COUNT})\s+({_UNIT})\s+({_AGO_WORDS})", text, re.IGNORECASE)
    if not m:
        return None
    count = word_to_int(m.group(1))
    unit = _unit_of(m.group(2))
    if count is None or unit is None:
        return None
    # "before"/"after" belong here as well as in the modifier prefixes, or "6 month
    # before" falls through to the fiscal-month rule and answers with the sixth month.
    direction = 1 if m.group(3).lower() in _AGO_FUTURE else -1
    return _counted(count, m.group(2), unit, direction)


def _counted(count: int, word: str, unit: Grain, direction: int) -> Spec:
    """One period ``count`` units away: "3 months ago", "in 2 weeks".

    A fortnight is fourteen days, not a period of the calendar, so "a fortnight ago" is the
    day fourteen days back. REGRESSION: it was read as two weeks, and so as the whole week
    two weeks back.
    """
    if word.lower().startswith("fortnight"):
        return Spec(Kind.AGO, count=count * 14, unit=Grain.DAY, direction=direction)
    return Spec(Kind.AGO, count=count * _scale_of(word), unit=unit, direction=direction)


def _p_relative_fy(text: str, cfg: WranglerConfig) -> Spec | None:
    m = re.match(rf"\s*({_DIRWORD})\s+(?:({_NUM})\s+)?({_FY_WORD}|{_CY_WORD})\b", text, re.I)
    if not m:
        return None
    count = word_to_int(m.group(2)) if m.group(2) else 1
    if count is None:
        return None
    basis = Basis.CALENDAR if re.match(r"c", m.group(3).strip(), re.I) else Basis.FISCAL
    return Spec(
        Kind.RELATIVE,
        count=count,
        unit=Grain.YEAR,
        direction=_direction_of(m.group(1)),
        basis=basis,
    )


def _period_basis(word: str | None, unit: Grain) -> Basis | None:
    """A stated basis, where it can change anything.

    Only years, halves and quarters have a fiscal form. "this fiscal month" is this month
    -- months, weeks and days are calendar facts -- so the word is accepted and ignored
    rather than stamping a fiscal label on a calendar month.
    """
    if unit in (Grain.YEAR, Grain.HALF, Grain.QUARTER):
        return _basis_of(word)
    return None


def _p_relative(text: str, cfg: WranglerConfig) -> Spec | None:
    m = re.match(
        rf"\s*({_DIRWORD})\s+(?:({_COUNT})\s+)?(?:({_BASIS_WORD})\s+)?({_UNIT})\b",
        text,
        re.IGNORECASE,
    )
    if not m:
        return None
    # A plural with no number is vague, not one unit: "in the coming months" came back as
    # exactly one month at full confidence. Nothing is a better answer than a made-up one.
    if not m.group(2) and re.search(r"(?:s|halves)$", m.group(4), re.IGNORECASE):
        return None
    count = word_to_int(m.group(2)) if m.group(2) else 1
    unit = _unit_of(m.group(4))
    if count is None or unit is None:
        return None
    # "trailing 12 months" is TTM spelled out, and "rolling" says what it means; both name
    # the anchoring outright, so neither should follow the configured default.
    word = m.group(1).lower()
    anchor = {"trailing": Anchor.ANCHORED, "rolling": Anchor.ROLLING}.get(word)
    return Spec(
        Kind.RELATIVE,
        count=count * _scale_of(m.group(4)),
        unit=unit,
        direction=_direction_of(m.group(1)),
        anchor=anchor,
        basis=_period_basis(m.group(3), unit),
    )


def _p_this(text: str, cfg: WranglerConfig) -> Spec | None:
    """"this year", "this fiscal year", "current quarter", "this FY".

    The basis word used to be read only after "last"/"next" ("last fiscal year"), so
    "this fiscal year" -- the commonest of them -- matched nothing at all.
    """
    m = re.match(
        rf"\s*(?:this|current|present)\s+(?:({_BASIS_WORD})\s+)?({_UNIT})\b",
        text,
        re.IGNORECASE,
    )
    if m:
        unit = _unit_of(m.group(2))
        if unit is None:
            return None
        if _scale_of(m.group(2)) == 10:
            # A decade is ten years counted back or forward, but "this decade" is the 2020s,
            # which no unit of years can say.
            raise ValueError(
                f"{text.strip()!r} is not resolved: name the decade, as in 'the 2020s'"
            )
        return Spec(Kind.THIS_PERIOD, unit=unit, basis=_period_basis(m.group(1), unit))
    m = re.match(rf"\s*(?:this|current|present)\s+({_FY_WORD}|{_CY_WORD})\b", text, re.I)
    if m:
        calendar = m.group(1).strip().lower().startswith("c")
        return Spec(
            Kind.THIS_PERIOD,
            unit=Grain.YEAR,
            basis=Basis.CALENDAR if calendar else Basis.FISCAL,
        )
    return None


#: Words naming a slice of a period. "middle" before "mid" would never match, so the
#: longer spelling of each pair comes first.
_PART_WORDS: tuple[tuple[str, Part], ...] = (
    # REGRESSION: "first-half of March 2024" was H1 2024, January to June.
    (r"first[\s-]+half|1st[\s-]+half|front[\s-]+half", Part.FIRST_HALF),
    # "last half of 2024" was read as "last half" -- the previous half-year, counted back
    # from today -- plus a stray 2024. It means the second half, as "latter half" does, and
    # "the back half" in a finance review.
    (
        r"second[\s-]+half|2nd[\s-]+half|latter[\s-]+half|last[\s-]+half|final[\s-]+half"
        r"|back[\s-]+half",
        Part.SECOND_HALF,
    ),
    # "begin", "beginning", "starting", "begining" only with "of": "starting March" and
    # "beginning March 2024" are since March, as a notice says "beginning 1 April, fees
    # rise". REGRESSION: "beginning March 2024" was 1-10 March. The "... part" forms first:
    # the parse takes what follows the word as the period, so "early" alone would leave
    # "part of 2024" to be read as one.
    (
        r"(?:early|earlier|first)\s+part|start|early"
        r"|(?:begin|beginning|begining|starting)(?=[\s-]+of\b)",
        Part.EARLY,
    ),
    (r"middle\s+part|middle|mid", Part.MID),
    (r"(?:latter|later|last|final)\s+part|end|late|close", Part.LATE),
)
_PART_ALT = "|".join(p for p, _ in _PART_WORDS)

#: The period a part or an ordinal day can be taken from.
#: A month in numbers as the period a part is taken from: "by the end of 2024-03". And a
#: year there may not be the start of one: REGRESSION -- "the end of 2024-03" was refused
#: as two calendar years, and "end of 2024-03-15" was the end of 2024.
_NUMERIC_MONTH = (
    r"(?:(?:19|20)\d{2}[-/](?:0?[1-9]|1[0-2])|(?:0?[1-9]|1[0-2])[-/](?:19|20)\d{2})(?![\d/.-])"
)
#: A month's year joined by a mark or touching it -- "March-24", "March/24", "Mar.24",
#: "March2024" -- or, two digits, after a space where the clause ends: "the 15th of
#: March 24". REGRESSION: "15 of March 24" was this year's 15 March, and "15 of March24"
#: the 24th of this March.
#:
#: Two digits with a month after them are the next date's day, not this one's year; and
#: after a space they are a year before the next date as at the end of the clause, and
#: after a comma too, where no count can be meant. REGRESSION: "15 of March-20 of April
#: 2024" was 15 March 2020, and "15 of March 24 to 20 of April 24" ran from this year's
#: March. The token reader's two_digit_year is the same.
_NEXT_DAY = (
    r"\s*(?:-|to|till|until|through|thru|and|&|or|vs\.?|versus)\s*(?:the\s+)?"
    rf"\d{{1,2}}(?:st|nd|rd|th)?[-/.\s]*(?:of\s+)?{_MONTH}\b"
)
_MONTH_JOINED_YEAR = (
    rf"\.?(?:[-/.]?(?:\d{{4}}|\d{{2}}(?![-/.\s]*(?:of\s+)?{_MONTH}\b))(?!\d)"
    rf"|\s+\d{{2}}(?=\s*(?:[,.;:!?)]|$)|{_NEXT_DAY})"
    # After a comma, only where the next date has its year so too: in "15 of March, 20-22 of
    # April" the 20 is a day.
    rf"|\s*,\s*\d{{2}}(?={_NEXT_DAY}\s*,?\s*\d{{2}}(?!\w)))"
)
#: The fiscal or calendar year with nothing to say which -- "the fiscal year", "the
#: financial quarter", "the FY" -- as a period something is taken from: the one in
#: progress, as "this fiscal year" is. REGRESSION: "the last month of the fiscal year" was
#: last month, and "the end of the fiscal year" nothing.
_THE_BASIS_UNIT = (
    rf"(?:{_BASIS_WORD}\s+{_UNIT}|{_FY_WORD}|{_CY_WORD})(?![\w'])(?!\s*(?:-\s*)?'?\d)"
)
_FULL_YEAR_WORD = {"f": "fiscal year", "c": "calendar year"}
#: The same, named from this one: "the fiscal year", "last FY", "the following FY".
_NAMED_BASIS_UNIT = (
    rf"(?:(?:the\s+)?(?:{_DIRWORD}|this|current)\s+|the\s+)?{_THE_BASIS_UNIT}"
)
_PART_TARGET = (
    rf"(?:{_MONTH}(?:{_MONTH_JOINED_YEAR}|{_YEAR_SUFFIX})"
    rf"|{_QWORD}\s*[1-4](?!\d){_YEAR_SUFFIX}|[1-4]\s*q(?![a-z]){_YEAR_SUFFIX}"
    rf"|(?:the\s+)?{_ORD}\s+(?:quarter|qtr){_YEAR_SUFFIX}"
    rf"|h\s*[12](?!\d){_YEAR_SUFFIX}|{_DECADE}|{_NUMERIC_MONTH}|{_YEAR}(?![-/.]\d)"
    rf"|(?:the\s+)?{_DIRWORD}\s+(?:{_BASIS_WORD}\s+)?{_UNIT}"
    rf"|(?:the\s+)?(?:this|current)\s+(?:{_BASIS_WORD}\s+)?{_UNIT}"
    rf"|{_NAMED_BASIS_UNIT}|(?:the\s+)?{_UNIT})"
)


def _part_of(text: str) -> Part | None:
    for pattern, part in _PART_WORDS:
        if re.match(rf"\s*(?:the\s+)?(?:{pattern})\b", text, re.IGNORECASE):
            return part
    return None


#: What separates a part from its period: "mid-March" and "mid March" are the same phrase,
#: and "end of the month" carries an article the period itself does not want.
_OF = r"(?:\s*-\s*|\s+)(?:(?:of|in)(?:\s*-\s*|\s+))?(?:the\s+)?"  # also "end-of-month"


def _target_spec(tail: str, cfg: WranglerConfig) -> Spec | None:
    """Read the period a part or ordinal is being taken out of."""
    tail = tail.strip()
    if not tail:
        return None
    if re.fullmatch(_ENDING_TARGET, tail, re.IGNORECASE):
        # "the quarter ended June 2024", "FY ending March 2025": the period-ending rule's
        # own reader, so "the last day of the quarter ended June 2024" is 30 June 2024.
        ending = _p_period_ending(tail, cfg)
        if ending is not None:
            return ending
    if re.fullmatch(_DECADE, tail, re.IGNORECASE):
        return _p_decade(tail, cfg)  # "the early 1990s", "mid-1990s"
    tail = re.sub(r"^the\s+", "", tail, flags=re.IGNORECASE)  # "the 1st of the next month"
    if re.fullmatch(_YEAR_THEN_LABEL, tail, re.IGNORECASE):
        return _target_spec(" ".join(reversed(tail.split(None, 1))), cfg)
    if re.fullmatch(_NUMERIC_MONTH, tail):
        return _p_numeric_month(tail, cfg)  # "the end of 2024-03"
    dashed = re.fullmatch(
        rf"({_MONTH})\.?(?:[-/.]?(\d{{4}}|\d{{2}})|\s*,?\s*(\d{{2}}))", tail, re.IGNORECASE
    )
    if dashed:
        # "start of Mar-24", "15 of March24", "the 15th of March 24": March 2024. And "15
        # of March, 24", which only reaches here before the next date. REGRESSION: the year
        # was lost, and it was this year's March.
        return Spec(
            Kind.ABS_MONTH, month=MONTHS[dashed.group(1).lower()],
            year=_pivot_year(dashed.group(2) or dashed.group(3), cfg),
        )
    if find_month(tail) is not None:
        # The month rule's own reader, so "the first week of June FY25" is June 2024 with
        # an April year, the same as "June FY25" is.
        return _p_month(tail, cfg)
    # Quarters and halves divide as neatly as months do -- "early Q1" is its first month.
    for reader in (_p_quarter, _p_half):
        spec = reader(tail, cfg)
        if spec is not None:
            return spec
    # The rules' own readers, so a target understands exactly what the rule does --
    # "end of this fiscal year" and "first day of next fiscal quarter" included. A
    # private copy of these regexes is how the basis word got missed here before.
    for reader in (_p_relative, _p_this):
        spec = reader(tail, cfg)
        if spec is not None:
            return spec
    named = re.fullmatch(
        rf"\s*(?:({_DIRWORD}|this|current)\s+)?({_THE_BASIS_UNIT})\s*", tail, re.IGNORECASE
    )
    if named:
        # "the fiscal year" is the one in progress; "last FY" the fiscal year before it.
        word, unit = (named.group(1) or "this").lower(), named.group(2)
        # Each way of naming the year as the readers below take it: "FY", "tax year" and
        # "fiscal-year" as "fiscal year", "CY" as "calendar year".
        if re.fullmatch(_FY_WORD, unit, re.IGNORECASE):
            unit = "fiscal year"
        elif re.fullmatch(_CY_WORD, unit, re.IGNORECASE):
            unit = "calendar year"
        reader = _p_this if word in ("this", "current") else _p_relative
        return reader(f"{word} {unit}", cfg)
    year, basis = _year_from_suffix(tail, cfg)
    if year is not None:
        # This is always a year with a part taken out of it -- "the second half of 2024",
        # "early 2024", "the first 3 months of 2024" -- because a year standing alone never
        # reaches here. Such a year follows of_year_basis, which inherits year_basis, so
        # "the second half of 2024" and "the last quarter of 2024" are read on the same
        # calendar: they used to disagree, one forced to the calendar year and the other
        # following the fiscal setting. A year that says what it is -- FY2024, CY2024 --
        # keeps the basis it states.
        if basis is None and re.fullmatch(
            rf"\s*(?:the\s+)?(?:year\s+)?{_BARE_YEAR}\s*", tail, re.IGNORECASE
        ):
            basis = cfg.effective_of_year_basis
        return Spec(Kind.ABS_YEAR, year=year, basis=basis)
    bare = re.fullmatch(rf"\s*({_UNIT})\s*", tail, re.IGNORECASE)
    if bare:
        unit = _unit_of(bare.group(1))
        if unit is not None:
            return Spec(Kind.THIS_PERIOD, unit=unit)
    return None


def _p_part_of(text: str, cfg: WranglerConfig) -> Spec | None:
    """"first half of March", "late 2024", "end of next month".

    Without this "first half of March" scanned as a fiscal H1 plus a stray March, and the
    H1 won -- so a phrase about two weeks in March resolved to six months in April.
    """
    part = _part_of(text)
    if part is None:
        return None
    m = re.match(rf"\s*(?:the\s+)?(?:{_PART_ALT}){_OF}(.+)$", text, re.IGNORECASE)
    if not m:
        return None
    target = _target_spec(m.group(1), cfg)
    if target is None:
        return None
    return target.with_(part=part)
#: An ordinal that may also count from the end: "third Thursday", "last Friday".
_NTH = rf"(?:{_ORD}|last|final)"
#: These two rules insist on the preposition, and a bare unit target has to carry "the".
#: Without that, "the first Monday in months" -- ordinary English, not a date at all --
#: reads as the first Monday of this month.
_NTH_OF = r"\s+(?:of|in)\s+"
#: Where a period named by its end stops: a day, a month or a year.
_ENDING_AT = (
    rf"(?:\d{{4}}-\d{{1,2}}-\d{{1,2}}|\d{{1,2}}[/.-]\d{{1,2}}[/.-](?:\d{{4}}|\d{{2}})"
    rf"|\d{{1,2}}(?:st|nd|rd|th)?\s+{_MONTH}(?:\s+\d{{4}})?"
    rf"|{_MONTH}\s+\d{{1,2}}(?:st|nd|rd|th)?(?!\d)(?:,?\s+\d{{4}})?"
    rf"|{_MONTH}{_YEAR_SUFFIX}|{_YEAR})"
)
#: A period named by where it ends, as something is counted in or taken out of: "the half
#: year ending June 2024", "FY ending March 2025", "the quarter ended 30 June 2024".
#: REGRESSION: "week 3 of the half year ending June 2024" took "the half" -- this year's --
#: and "month 3 of the fiscal year ending March 2025" was the 3rd *day* of this one.
_ENDING_TARGET = (
    rf"(?:the\s+)?(?:half[\s-]?years?|{_FY_WORD}|{_CY_WORD}|{_UNIT})(?:\s+period)?"
    rf"(?:\s+|-)end(?:ing|ed)\s+{_ENDING_AT}"
)
#: "Jun-25" and "Jun25", where the digits are joined to the month. After a space, or before
#: a year, they are a day: "the last week of March 31", "the first week of June-25, 2027".
_DASHED_YEAR = r"[-/]?\d{2}(?!\w|[-/.:]\d|,?\s*(?:19|20)\d{2}\b)"
#: "the first week of 2027 March", "the first weekend of 2027 Q2"; not "the first week of
#: 2027 may slip". REGRESSION: the first was the first week of January.
_YEAR_THEN_LABEL = (
    rf"(?:19|20)\d{{2}}\s+(?:(?!may\s+[a-z]){_MONTH}|q[1-4]|h[12])(?![\w'])(?!\s+\d)"
)
_NTH_TARGET = (
    rf"(?:{_ENDING_TARGET}|{_MONTH}(?:{_DASHED_YEAR}|{_YEAR_SUFFIX})|{_QWORD}\s*[1-4](?!\d){_YEAR_SUFFIX}"
    rf"|h\s*[12](?!\d){_YEAR_SUFFIX}|{_NUMERIC_MONTH}|{_YEAR_THEN_LABEL}"
    rf"|(?:{_THE_YEAR})?{_YEAR}(?![-/.]\d)"
    rf"|(?:the\s+)?(?:{_DIRWORD}|this|current)\s+(?:{_BASIS_WORD}\s+)?{_UNIT}|the\s+{_UNIT}"
    rf"|{_NAMED_BASIS_UNIT}"
    # A single unit needs no article: "last day of month". REGRESSION: it fell through to
    # "last day" -- yesterday. Plurals still do: "the first Monday in months" is not a date.
    # Nor one that is numbered, "the first weekend of week 32", which "last day of month 5 PM"
    # and "month" with "2. Send invoices" on the next line are not.
    r"|(?:month|mth|quarter|qtr|year|yr|week|wk)(?![a-z]|[ \t]+\d{1,2}[ \t]*"
    r"(?:$|[\r\n,;)(\[?!]|[.:](?!\d)|-[ \t]|(?:of|in|is|was)\b|(?:19|20)\d{2}\b)))"
)
#: Not the head of a period named by where it ends: in "week 3 of the half year ending June
#: 2024" the period is not "the half", nor in "week 12 of FY ending March 2025" "FY".
#: REGRESSION: each was this year's half or fiscal year, and the period-ending phrase lost.
_NOT_ENDING = r"(?![\s-]+(?:(?:half[\s-]?)?years?[\s-]+|period\s+)?end(?:ing|ed|s)?\b)"
