"""Rules for the rest: windows ("within 30 days"), periods inside periods, the same period a
year back, rolling windows, day words, weekends, period edges, counts ahead, reported
periods ("9M 2024"), and the phrases read only to decline them.
"""

from __future__ import annotations

import re
from collections.abc import Callable

from ._rule_parts import (
    _BASIS_WORD,
    _COUNT,
    _COUNTS_NOTHING,
    _CY_WORD,
    _DIRWORD,
    _ENDS_THERE,
    _FY_WORD,
    _GO_WITH_A_YEAR,
    _MARKED_YEAR,
    _MONTH,
    _NUM,
    _ORD,
    _REL_YEAR,
    _SPLIT_YEAR,
    _THE_YEAR,
    _UNIT,
    _WEEKDAY_ALT,
    _YEAR_NOT_A_COUNT,
    _YEAR_SUFFIX,
    _basis_of,
    _direction_of,
    _period_suffix,
    _pivot_year,
    _scale_of,
    _unit_of,
    _year_from_suffix,
)
from ._rules_counted import (
    _EDGE_BIZ,
    _WEEKEND_WORD,
    _WITHIN_HEAD,
    _is_year,
    _nth_index,
    _nth_target,
    _p_edge_day,
    _p_nth_weekday,
    _p_nth_weekend,
    _weeks_in,
)
from ._rules_dates import _p_day_month_year, _p_iso, _p_month_day_year, _p_numeric, _p_ordinal_day
from ._rules_periods import (
    _FULL_YEAR_WORD,
    _NTH_OF,
    _NTH_TARGET,
    _counted,
    _p_month,
    _p_quarter,
    _period_basis,
    _target_spec,
)
from .config import WranglerConfig
from .spec import Kind, Part, Spec
from .types import Anchor, Basis, Grain, Mod
from .vocab import (
    ORDINALS,
    WEEKDAYS,
    alt,
    find_month,
    ordinal_to_int,
    word_to_int,
)


def _p_within(text: str, cfg: WranglerConfig) -> Spec | None:
    """"the week of 5 October", "the quarter of June", "week commencing 5 October".

    REGRESSION: only the date was read, so "the week of 5 October" was that one day at
    full confidence. "of" names the period that holds the date; "commencing" (or
    "beginning", "starting", "w/c") the seven days from it.
    """
    head = _WITHIN_HEAD.match(text)
    if head is None:
        return None
    rest = text[head.end() :]
    # Pick the reader by shape: "June 2024" must not be read as 20 June.
    if re.match(r"\d{4}-", rest):
        spec = _p_iso(rest, cfg)
    elif re.match(r"\d{1,2}[/.]", rest):
        spec = _p_numeric(rest, cfg)
    elif re.fullmatch(r"\d{1,2}(?:st|nd|rd|th)\s*", rest, re.IGNORECASE):
        spec = _p_ordinal_day(rest, cfg)
        spec = spec.with_(confidence=1.0) if spec is not None else None  # "week of" says so
    elif re.match(r"\d", rest):
        spec = _p_day_month_year(rest, cfg)
    elif re.match(rf"{_MONTH}\s+\d{{1,2}}(?:st|nd|rd|th)?(?!\d)", rest, re.IGNORECASE):
        spec = _p_month_day_year(rest, cfg)
    else:
        spec = _p_month(rest, cfg)
    if spec is None:
        return None
    if head.group("from"):
        one_day = spec.kind is Kind.ABS_DAY or spec.day_of_period is not None
        return spec.with_(week_from=True) if one_day else None
    return spec.with_(within=_unit_of(head.group("unit")))


#: The units a run can be measured in, "the first 3 months of", "the last week of".
_SUB_UNIT = r"(?:days?|weeks?|wks?|fortnights?|months?|mths?|mnths?|mos?|quarters?|qtrs?)"
#: An ordinal that says so: a word or a suffixed number. A bare "3" is a count, and "3
#: months of 2024" must not become "the third month of 2024".
_NTH_STRICT = rf"(?:{alt(ORDINALS)}|\d{{1,2}}(?:st|nd|rd|th)|last|final)"


#: Counted back from the end: "2nd last", "second to last", "next to last", "penultimate".
#: Not "first to last", nor "from the 2nd to last Monday", which are spans from one to the
#: other; past "fifth to last" a span is the likelier: "the 10th to last day of June". Nor
#: "the 1st and 2nd last Monday", which names two. REGRESSION: "the second to last Monday of
#: June" was a span too, and "the second last Monday" was the last one, at full confidence.
_NOT_FROM = "".join(
    rf"(?<!{lead}\s)(?<!{lead}\s\s)(?<!{lead}\sthe\s)(?<!{lead}\s\sthe\s)"
    for lead in ("from", "between", "day")
)
_NTH_BACK = r"(?:second|2nd|third|3rd|fourth|4th|fifth|5th)"
_FROM_THE_END = (
    rf"(?:(?<!first\sand\s)(?<!(?:st|nd|rd|th)\sand\s)(?!first\b|1st\b)"
    rf"(?:{alt(ORDINALS)}|\d{{1,2}}(?:st|nd|rd|th))[\s-]+last"
    rf"|{_NOT_FROM}{_NTH_BACK}[\s-]+to[\s-]+last"
    r"|next[\s-]+to[\s-]+last|penultimate)"
)
#: What may be counted so: a weekday, a day or business day, a week, a month, a quarter.
_END_UNIT = (
    rf"(?:{_WEEKDAY_ALT})\.?|(?:{_EDGE_BIZ})?(?:day|date)|{_WEEKEND_WORD}|weeks?|wk|month"
    r"|mth|quarter|qtr"
)


def _p_from_the_end(text: str, cfg: WranglerConfig) -> Spec | None:
    """"the 2nd last Monday of June", "the second to last day of the month", "the
    penultimate week of 2024"."""
    m = re.match(
        rf"\s*(?:the\s+)?(?P<nth>{_FROM_THE_END})\s+(?P<unit>{_END_UNIT}){_NTH_OF}(?P<of>.+)$",
        text,
        re.IGNORECASE,
    )
    if not m:
        return None
    word = re.split(r"[\s-]", m.group("nth").strip(), maxsplit=1)[0].lower()
    back = 2 if word in ("next", "penultimate") else ordinal_to_int(word)
    target = _nth_target(m.group("of"), cfg)
    if back is None or target is None:
        return None
    unit = m.group("unit").lower().rstrip(".")
    if unit.startswith(("weekend", "wknd")):
        whole = target.with_(nth_weekday=(-back, 5), whole_weekend=True)
        return None if back > 5 else whole
    if unit in WEEKDAYS:
        # Five of a weekday is a month's most, as it is counted from the start.
        return None if back > 5 else target.with_(nth_weekday=(-back, WEEKDAYS[unit]))
    if unit.endswith(("day", "date")):
        business = re.match(_EDGE_BIZ, unit, re.IGNORECASE) is not None
        return target.with_(day_of_period=-back, pick_business_day=business)
    if unit.startswith("q"):
        # A quarter is labelled with its year, as "the last quarter of 2024" is.
        if back > 4 or not (target.kind is Kind.ABS_YEAR or target.unit is Grain.YEAR):
            return None
        nth = ("fourth", "third", "second", "first")[back - 1]
        tail = re.sub(rf"^\s*(?:the\s+)?{_THE_YEAR}", "", m.group("of"), flags=re.IGNORECASE)
        return _p_quarter(f"{nth} quarter of {tail}", cfg)
    grain = Grain.WEEK if unit.startswith("w") else Grain.MONTH
    return target.with_(sub_period=(-back, 1, grain))


def _p_sub_period(text: str, cfg: WranglerConfig) -> Spec | None:
    """"the first week of April", "the last month of the year", "the last quarter of 2024",
    "the first 3 months of 2024".

    The ordinal used to be lost along with its unit. "the first week of April" came back
    as all of April, and "the last quarter of 2024" as two matches -- "last quarter",
    counted back from today, and 2024 -- the first of them confidently wrong.
    """
    m = re.match(
        rf"\s*(?:the\s+)?({_NTH_STRICT})\s+(?:({_NUM})\s+)?({_SUB_UNIT}){_NTH_OF}(.+)$",
        text,
        re.IGNORECASE,
    )
    if not m:
        return None
    index = _nth_index(m.group(1))
    count = word_to_int(m.group(2)) if m.group(2) else 1
    word = m.group(3).lower()
    unit = Grain.QUARTER if word.startswith("q") else _unit_of(word)
    if index is None or index == 0 or count is None or count < 1 or unit is None:
        return None
    # A run of several units can only be counted from one end or the other.
    if m.group(2) and index not in (1, -1):
        return None
    target = _nth_target(m.group(4), cfg)
    if target is None:
        return None
    limit = {Grain.DAY: 31, Grain.WEEK: 5, Grain.MONTH: 12, Grain.QUARTER: 4}.get(unit, 0)
    if unit is Grain.WEEK and (
        target.basis is Basis.FISCAL or not _is_year(target) or target.kind is Kind.PERIOD_ENDING
    ):
        # Weeks in what holds them: "the 20th week of FY25" and "the 10th week of Q1" are
        # weeks, as "fiscal week 20 FY25" and "week 10 of Q1" are. REGRESSION: both were
        # refused, five being a month's most. A calendar year keeps five: its numbered
        # weeks are ISO weeks.
        limit = _weeks_in(target)
    if index > limit:
        return None
    # "the first fortnight of March" is its first fourteen days.
    count *= _scale_of(word)
    if unit is Grain.QUARTER and m.group(2):
        # "the first 3 quarters of 2024": REGRESSION -- read as "3 quarters of 2024" and
        # answered with Q3 alone.
        if not (target.kind is Kind.ABS_YEAR or target.unit is Grain.YEAR) or count > 4:
            return None
        return target.with_(sub_period=(index, count, Grain.QUARTER))
    if unit is Grain.QUARTER:
        # A quarter of a year is a quarter labelled with that year, so it is read exactly
        # as "the fourth quarter of 2024" is -- of_year_basis and all -- rather than by
        # slicing the calendar year. Only "last"/"final" reach here; "the third quarter of
        # 2024" is the quarter rule's, and the two must not disagree.
        if index != -1 or count != 1:
            return None
        if not (target.kind is Kind.ABS_YEAR or target.unit is Grain.YEAR):
            return None
        tail = re.sub(rf"^\s*{_THE_YEAR}", "", m.group(4), flags=re.IGNORECASE)
        return _p_quarter(f"fourth quarter of {tail}", cfg)
    return target.with_(sub_period=(index, count, unit))


#: Several from one end, "first 3 quarters", or the one there: "last week". Not "first
#: quarter", which the quarter rule reads and a year is joined to.
_PART = (
    rf"(?:(?:first|1st|last|final)\s+(?:{_NUM}\s+{_SUB_UNIT}|day|week|wk|weekend|wknd|fortnight"
    r"|month|mth)"
    r"|(?:last|final)\s+(?:quarter|qtr)"
    rf"|(?:first|1st|last|final)\s+{_EDGE_BIZ}day"
    rf"|(?:first|1st|second|2nd|third|3rd|fourth|4th|last|final)\s+(?:{_WEEKDAY_ALT}))"
)
_FIRST_FEW = rf"(?:first|1st)\s+{_NUM}\s+(?:months|mths|quarters|qtrs)"
#: Not one word with what follows, nor another period with it: "last year's last week-end",
#: "last year's last month end", "last year's first week June", "... first week of June".
_A_WHOLE_PART = rf"\b(?!-\w|\s+(?:of|in|{_MONTH}|end(?:s|ed|ing)?)\b)"
_YEAR_ALONE_BEFORE = "".join(
    rf"(?<!\b{word} )" for word in (*_GO_WITH_A_YEAR, r"vs\.")
)
#: A bare year only where a year is what comes next: at the start of a line, after "in" or
#: "vs", or after what is reported, "Revenue 2025 first 3 quarters". Anywhere else it may be a
#: price, a room or a version: "Salary 2040 first 3 months", "Office 2016 first 3 months".
_A_YEAR_COMES_NEXT = (
    r"(?:(?<![^\n])|"
    + "|".join(
        rf"(?<=\b{word} )"
        for word in (
            *_GO_WITH_A_YEAR, r"vs\.", "in", "for", "during", "and", "or", "sales", "revenue",
            "revenues", "profit", "profits", "growth", "results", "performance", "earnings",
            "figures", "actuals", "forecast",
        )  # fmt: skip
    )
    + ")"
)
_LIKELY_YEAR = r"(?=20[1-4])"
_YEAR_THEN_PART = (
    rf"(?:(?:{_MARKED_YEAR}|{_REL_YEAR})[ \t]+{_FIRST_FEW}{_A_WHOLE_PART}"
    rf"|{_A_YEAR_COMES_NEXT}{_LIKELY_YEAR}20\d{{2}}[ \t]+{_FIRST_FEW}"
    rf"(?:{_COUNTS_NOTHING}|(?=\s+are\b)))"
)
#: "my first 3 months this year" are not January to March, nor "the baby's".
_NOBODYS = r"(?<!'s )" + "".join(
    rf"(?<!\b{word} )" for word in ("my", "your", "his", "her", "its", "our", "their")
)
#: A part with the period it is in named first, "last year's first 3 quarters", "FY25 first 3
#: months"; or a year straight after it, "first 3 quarters 2025". Not "May's first day" or
#: "April's last week", where that may be somebody, unless with a year; nor months of a month.
#: With no "'s" only the first few, since "last 2 quarters" may be counted from today.
#:
#: Nearly every word can open one, so it looks first for the word each of them has.
_PART_OF_NAMED = (
    r"\b(?=[^\n]{0,60}?(?:\bfirst\b|\b1st\b"
    r"|'s[ \t]+(?:last|final|second|2nd|third|3rd|fourth|4th)\b))"
    rf"(?:(?!{_MONTH}'s\s+\w+\s+(?:{_NUM}\s+)?(?:month|mth|quarter|qtr)"
    rf"|(?:may|april|june|jan|august)'s\s){_NTH_TARGET}'s[ \t]+{_PART}{_A_WHOLE_PART}"
    rf"|(?<!\bthe )(?:{_YEAR_ALONE_BEFORE}{_YEAR_THEN_PART}|{_YEAR_THEN_PART}{_ENDS_THERE})"
    rf"|{_NOBODYS}(?:the\s+)?{_FIRST_FEW}[ \t]+"
    rf"(?:{_MARKED_YEAR}|{_SPLIT_YEAR}|{_LIKELY_YEAR}{_YEAR_NOT_A_COUNT}|{_REL_YEAR})\b)"
)


def _p_part_of_named(text: str, cfg: WranglerConfig) -> Spec | None:
    """"last year's first 3 quarters", read as "the first 3 quarters of last year" is.
    REGRESSION: it was all of last year, at full confidence, and this year's Q3."""
    m = re.fullmatch(rf"\s*(.+?)(?:'s)?\s+({_PART})\s*", text, re.IGNORECASE)
    if m is not None:
        named, part = m.groups()
    else:
        m = re.fullmatch(rf"\s*(?:the\s+)?({_FIRST_FEW})\s+(.+)", text, re.IGNORECASE)
        if m is None:
            return None
        part, named = m.groups()
    whole = f"{part} of {named}"
    if part.lower().split()[-1] in WEEKDAYS:
        return _p_nth_weekday(whole, cfg)
    if part.lower().endswith("day"):
        return _p_edge_day(whole, cfg)
    if part.lower().endswith(("weekend", "wknd")):
        return _p_nth_weekend(whole, cfg)
    return _p_sub_period(whole, cfg)


#: "the first quarter of H1", "H2 2025's last quarter": a half has two.
_ONE_OF_TWO = r"(?:first|1st|second|2nd|last|final)"
_A_HALF = rf"h\s*[12](?!\d){_YEAR_SUFFIX}(?!\s*-\s*\d{{2}}(?!\d))"  # not "H2-25", its year left out
_QUARTER_OF_HALF = (
    rf"\b(?:(?:the\s+)?{_ONE_OF_TWO}\s+(?:quarter|qtr){_NTH_OF}{_A_HALF}"
    rf"|{_A_HALF}'s[ \t]+{_ONE_OF_TWO}\s+(?:quarter|qtr))\b"
)


def _p_quarter_of_half(text: str, cfg: WranglerConfig) -> Spec | None:
    """REGRESSION: "the last quarter of H1" was refused, and "the first quarter of H2" was
    this year's Q1, flagged."""
    part = re.search(rf"\b({_ONE_OF_TWO})\s+(?:quarter|qtr)", text, re.IGNORECASE)
    half = re.search(rf"\b{_A_HALF}", text, re.IGNORECASE)
    index = _nth_index(part.group(1)) if part is not None else None
    target = _nth_target(half.group(), cfg) if half is not None else None
    if index is None or target is None:
        return None
    return target.with_(sub_period=(index, 1, Grain.QUARTER))


def _p_nth_of(text: str, cfg: WranglerConfig) -> Spec | None:
    """"1st of next month", "15th of March" -- one day inside a named period."""
    m = re.match(rf"\s*(?:the\s+)?({_ORD})\s+(?:of\s+)?(.+)$", text, re.IGNORECASE)
    if not m:
        return None
    day = ordinal_to_int(m.group(1))
    if day is None or not 1 <= day <= 31:
        return None
    target = _target_spec(m.group(2), cfg)
    if target is None:
        return None
    return target.with_(day_of_period=day)


def _p_same_period(text: str, cfg: WranglerConfig) -> Spec | None:
    """"same quarter last year", "this time last year" -- today's period, a year back.

    "the same period last year" names no unit: it is the period it is compared with, a
    year back, and the wrangler fills that in. Here it is a THIS_PERIOD with no unit.
    """
    m = re.match(
        rf"\s*(?:the\s+)?same\s+(?:(?P<basis>{_BASIS_WORD})\s+)?(?P<unit>{_UNIT}|period)\s+"
        rf"{_SAME_YEAR_BACK}",
        text,
        re.IGNORECASE,
    )
    if m:
        offset = _direction_of(m.group("dir")) if m.group("dir") else -1  # "a year ago", "LY"
        if m.group("unit").lower() == "period":
            return Spec(Kind.THIS_PERIOD, year_offset=offset)
        unit = _unit_of(m.group("unit"))
        if unit is None:
            return None
        # "same quarter last FY" is today's fiscal quarter a year back. REGRESSION: it was
        # all of last FY, the "same quarter" unread.
        word = m.group("basis") or m.group("ybasis") or ("fiscal" if m.group("fy") else None)
        return Spec(
            Kind.THIS_PERIOD, unit=unit, year_offset=offset, basis=_period_basis(word, unit)
        )
    m2 = re.match(rf"\s*this\s+time\s+({_DIRWORD})\s+year\b", text, re.IGNORECASE)
    if not m2:
        return None
    return Spec(Kind.DAY_KEYWORD, direction=0, year_offset=_direction_of(m2.group(1)))


def _p_rolling(text: str, cfg: WranglerConfig) -> Spec | None:
    """"rolling 3 months" -- a window measured back from today, not to unit boundaries.

    Only the words that say so outright. "last 3 months" follows configuration, and
    "trailing 12 months"/TTM stays anchored: in reporting it means the last twelve
    *completed* months, which is the whole point of quoting it.
    """
    m = re.match(
        rf"\s*(?:the\s+)?(?:rolling|moving|sliding)\s+({_NUM})\s+({_UNIT})\b",
        text,
        re.IGNORECASE,
    )
    if not m:
        return None
    count = word_to_int(m.group(1))
    unit = _unit_of(m.group(2))
    if count is None or unit is None:
        return None
    return Spec(
        Kind.RELATIVE, count=count, unit=unit, direction=-1, anchor=Anchor.ROLLING
    )


#: How the three days are written: in full, short, and misspelt as often as not.
_DAY_WORDS: dict[str, int] = {
    "today": 0, "tdy": 0,
    "yesterday": -1, "yday": -1, "y'day": -1, "yest": -1, "ystd": -1,
    "tomorrow": 1, "tmrw": 1, "tmr": 1, "2moro": 1, "2morrow": 1,
    "tomorow": 1, "tommorow": 1, "tommorrow": 1,
}
_YESTERDAY = alt(w for w, n in _DAY_WORDS.items() if n == -1)
_TOMORROW = alt(w for w, n in _DAY_WORDS.items() if n == 1)
#: The year back in "same month last year", "same quarter of last year", "same month a year
#: ago", "same month LY" -- and a fiscal one: "same quarter last FY", "same quarter of the
#: previous fiscal year". The direction word is captured; the others are a year back.
_SAME_YEAR_BACK = (
    rf"(?:of\s+)?(?:(?:the\s+)?(?P<dir>{_DIRWORD})\s+(?:(?P<ybasis>{_BASIS_WORD})\s+)?"
    rf"(?:year|(?P<fy>f\.?y))|a\s+year\s+ago|ly|py)\b"
)


def _p_day_keyword(text: str, cfg: WranglerConfig) -> Spec | None:
    low = re.sub(r"\s+", " ", text.strip().lower())
    # Idioms, not a modifier plus a day. Read as "before yesterday" they became unbounded
    # ranges reaching back to the beginning of time.
    m = re.fullmatch(r"(?:the )?day (before|after) (\S+)", low)
    if m:
        side = -1 if m.group(1) == "before" else 1
        if _DAY_WORDS.get(m.group(2)) != side:
            return None
        return Spec(Kind.DAY_KEYWORD, direction=2 * side)
    offset = _DAY_WORDS.get(low)
    if offset is None:
        return None
    return Spec(Kind.DAY_KEYWORD, direction=offset)


def _p_weekend(text: str, cfg: WranglerConfig) -> Spec | None:
    """"this weekend", "next weekend" -- Saturday and Sunday of the week meant."""
    m = re.match(rf"\s*(?:(this|{_DIRWORD})\s+)?(?:weekend|wknd)\b", text, re.IGNORECASE)
    if not m:
        return None
    word = (m.group(1) or "this").lower()
    direction = 0 if word == "this" else _direction_of(word)
    return Spec(Kind.WEEKEND, direction=direction)


#: "EOM"/"month end" and friends. The unit each names, which end of it, and the basis when
#: the word says one: "FYE" is the end of the fiscal year.
_EDGE_WORDS: dict[str, tuple[str, Part, Basis | None]] = {
    "eom": ("month", Part.LATE, None),
    "eoq": ("quarter", Part.LATE, None),
    "eoy": ("year", Part.LATE, None),
    "eow": ("week", Part.LATE, None),
    "fye": ("year", Part.LATE, Basis.FISCAL),
}


def _p_period_edge(text: str, cfg: WranglerConfig) -> Spec | None:
    """"month end", "EOY", "fiscal year end", "FYE" -- the edge of the current period.

    A basis said in front of the unit is kept: "fiscal year end" is the end of the fiscal
    year, exactly as "the end of the fiscal year" is. REGRESSION: it was read as "year
    end", the calendar year's, "fiscal" dropped -- and "fiscal year start" its start.

    A direction in front is kept too: "last FYE" is the end of last fiscal year, as "the end
    of last fiscal year" is, and "last month end" the end of last month. REGRESSION: "last"
    was dropped -- "since last FYE" was this fiscal year's end -- or "end" was.
    """
    directed = re.fullmatch(
        rf"\s*(?:the\s+)?({_DIRWORD}|this|current)\s+(.+?)\s*", text, re.IGNORECASE
    )
    if directed:
        inner = _p_period_edge(directed.group(2), cfg)
        word = directed.group(1).lower()
        if inner is None or inner.kind is not Kind.THIS_PERIOD or word in ("this", "current"):
            return inner
        return Spec(
            Kind.RELATIVE, count=1, unit=inner.unit, direction=_direction_of(word),
            basis=inner.basis, part=inner.part,
        )
    started = re.fullmatch(
        rf"\s*(?:the\s+)?(?P<basis>{_BASIS_WORD}[\s-]+)?(?P<unit>year|yr|{_FY_WORD}|{_CY_WORD})"
        r"[-\s](?:start|beginning)\s+(?:of\s+)?(?P<year>.+?)\s*",
        text,
        re.IGNORECASE,
    ) or re.fullmatch(
        rf"\s*(?P<year>(?:19|20)\d{{2}})\s+(?:the\s+)?(?P<basis>{_BASIS_WORD}[\s-]+)?"
        rf"(?P<unit>year|yr|{_FY_WORD}|{_CY_WORD})[-\s](?:start|beginning)\s*",
        text,
        re.IGNORECASE,
    )
    if started:
        # "year start 2024", "fiscal year start FY24", "2024 F.Y. start": the start of that
        # year. A year's end with a year beside it is period_ending's -- "year end 2024" is
        # the year 2024. REGRESSION: "year start 2024" was the start of this year, 2024
        # dropped, and "2024 F.Y. start" this fiscal year's start.
        target = _target_spec(started.group("year"), cfg)
        if target is None or not _is_year(target):
            return None
        said = started.group("basis") or started.group("unit")
        if re.match(r"(?i)(?:fiscal|financial|tax|f\.?y)", said):
            target = target.with_(basis=Basis.FISCAL)
        elif re.match(r"(?i)(?:calendar|c\.?y)", said):
            target = target.with_(basis=Basis.CALENDAR)
        return target.with_(part=Part.EARLY)
    low = re.sub(r"[\s.-]+", " ", text.strip().lower())
    edge = _EDGE_WORDS.get(low.replace(" ", ""))
    if edge is not None:
        unit_word, part, basis = edge
        unit = _unit_of(unit_word)
        return None if unit is None else Spec(Kind.THIS_PERIOD, unit=unit, part=part, basis=basis)
    # "FY end", "F.Y. end", "CY end": the year, its basis written short.
    low = re.sub(r"^(?:the )?([fc]) ?y\b", lambda f: _FULL_YEAR_WORD[f.group(1)], low)
    m = re.fullmatch(
        rf"(?:the\s+)?(?:({_BASIS_WORD})\s+)?({_UNIT})[- ](end|start|beginning|close)", low
    )
    if not m:
        return None
    unit = _unit_of(m.group(2))
    if unit is None:
        return None
    part = Part.LATE if m.group(3) in ("end", "close") else Part.EARLY
    return Spec(Kind.THIS_PERIOD, unit=unit, part=part, basis=_basis_of(m.group(1)))


def _p_in_future(text: str, cfg: WranglerConfig) -> Spec | None:
    """"in 3 days", "2 weeks from now".

    One period that far ahead, matching "3 months ago" in the other direction. Not "from
    today": that names the day counted from, and the count is put on it as on any other
    day -- "3 months from today" is the 14th of March, as "3 months from 14 December" is
    (``wrangler._counted_on``).
    """
    # "after 6 months" is a duration from now; "after March" is the AFTER modifier and is
    # handled elsewhere. The number is what tells them apart.
    m = re.match(rf"\s*(?:in|after|within)\s+({_COUNT})\s+({_UNIT})\b", text, re.IGNORECASE)
    if m is None:
        m = re.match(
            rf"\s*({_COUNT})\s+({_UNIT})\s+from\s+now\b", text, re.IGNORECASE
        )
    if m is None:
        return None
    count = word_to_int(m.group(1))
    unit = _unit_of(m.group(2))
    if count is None or unit is None:
        return None
    if re.match(r"\s*within\b", text, re.IGNORECASE):
        # "within 30 days" is the whole window, as "within the next 30 days" is. REGRESSION:
        # it was the one day thirty days out.
        return Spec(Kind.RELATIVE, count=count * _scale_of(m.group(2)), unit=unit, direction=1)
    return _counted(count, m.group(2), unit, 1)


def _p_months_of_year(text: str, cfg: WranglerConfig) -> Spec | None:
    """"9M 2024", "9M FY24", "9MFY24" -- the first nine months, as results are reported.

    A capital M only: "9m" is nine metres or minutes far more often than nine months.
    """
    m = re.match(r"\s*(\d{1,2})\s*M(.*)$", text)
    if not m:
        return None
    months = int(m.group(1))
    if not 1 <= months <= 12:
        return None
    tail = m.group(2).strip()
    year: int | None
    basis: Basis | None
    if re.fullmatch(r"\d{2}", tail):
        year, basis = _pivot_year(tail, cfg), None
    else:
        year, basis = _year_from_suffix(tail, cfg)
    if year is None:
        return None
    return Spec(Kind.ABS_YEAR, year=year, basis=basis, sub_period=(1, months, Grain.MONTH))


def _p_month_quarter(text: str, cfg: WranglerConfig) -> Spec | None:
    """"the March quarter 2024", "the June quarter" -- a quarter named by its last month."""
    month = find_month(text)
    if month is None:
        return None
    tail = re.sub(r"^.*?\b(?:quarter|qtr)\b", "", text, flags=re.IGNORECASE)
    year, basis, offset = _period_suffix(tail, cfg)
    return Spec(
        Kind.PERIOD_ENDING, unit=Grain.QUARTER, count=1, month=month, year=year, basis=basis,
        year_offset=offset,
    )


def _p_final_quarter(text: str, cfg: WranglerConfig) -> Spec | None:
    """"the final quarter" on its own: the last quarter of the year, Q4."""
    return Spec(Kind.ABS_QUARTER, index=4)


def _p_unit_before_last(text: str, cfg: WranglerConfig) -> Spec | None:
    """"the month before last", "the year after next" -- two periods back or on.

    REGRESSION: matched nothing at all, and said nothing either.
    """
    m = re.match(rf"\s*(?:the\s+)?({_UNIT})\s+(before\s+last|after\s+next)", text, re.I)
    if not m:
        return None
    unit = _unit_of(m.group(1))
    if unit is None:
        return None
    direction = -1 if m.group(2).lower().startswith("before") else 1
    return Spec(Kind.AGO, count=2 * _scale_of(m.group(1)), unit=unit, direction=direction)


#: Units counted back from the one in progress: "the second last month" is the month before
#: last. Not a day: "the second last day" is of something.
_BACK_UNIT = r"(?:week|wk|month|mth|quarter|qtr|year|yr)"
#: Only where the words can mean nothing else: "she came second last month" and "we came
#: second to last year's champion" are last month and last year, "next to last month" is
#: beside it, and "he won the first and the second last year" is last year too.
_NOT_A_RANKING = "".join(rf"(?<!\b{w}\s)" for w in ("and", "was", "were", "is", "are", "be"))
_UNITS_BACK = (
    rf"(?:{_NOT_A_RANKING}the\s+{_NTH_BACK}[\s-]+last"
    rf"|{_NOT_FROM}{_NOT_A_RANKING}the\s+{_NTH_BACK}[\s-]+to[\s-]+last"
    rf"|{_NTH_BACK}(?:-last|-to-last)"
    rf"|(?<![^\n]){_NTH_BACK}\s+(?:to\s+)?last"
    # "put it next to last month" is beside it, but "sales for next to last month" is not.
    rf"|{_NOT_A_RANKING}the\s+next[\s-]+to[\s-]+last|next-to-last"
    r"|(?:(?<=\bfor\s)|(?<=\bin\s)|(?<=\bof\s)|(?<=\bduring\s))next\s+to\s+last"
    r"|(?<![^\n])next\s+to\s+last(?=\s+\w+\s*(?:$|\n)))"
)
#: Not "the second last week of June", counted in June; nor "the second last month-end", a
#: day or two of it; nor "second to last year's winner".
_UNITS_BACK_END = r"(?![\s-]*end\b|\s+(?:of|in)\b)"
#: A little below certain, as "FY24 M3" is: "the second last year" could be the second one.
_UNITS_BACK_CONFIDENCE = 0.8


def _p_units_back(text: str, cfg: WranglerConfig) -> Spec | None:
    """"the second last month", "third-last quarter": the month before last, and the quarter
    before that; "the next to last month" too. REGRESSION: each was last month."""
    m = re.match(
        rf"\s*(?:the\s+)?(?P<nth>{_NTH_BACK}|next)\b.*?(?P<unit>{_BACK_UNIT})$", text, re.IGNORECASE
    )
    if not m:
        return None
    word, unit = m.group("nth").lower(), _unit_of(m.group("unit"))
    count = 2 if word == "next" else ordinal_to_int(word)
    if count is None or unit is None:
        return None
    return Spec(
        Kind.AGO, count=count, unit=unit, direction=-1, confidence=_UNITS_BACK_CONFIDENCE
    )


def _p_unit_before(text: str, cfg: WranglerConfig) -> Spec | None:
    """"the year before", "the day after" -- one period back or on.

    On its own it counts from today; with a date after it -- "the day after 15 March" --
    it counts from that date (see the wrangler, which joins the two).
    """
    m = re.match(rf"\s*(?:the\s+)?({_UNIT})\s+(before|after)", text, re.I)
    if not m:
        return None
    unit = _unit_of(m.group(1))
    if unit is None:
        return None
    direction = -1 if m.group(2).lower() == "before" else 1
    return Spec(Kind.AGO, count=_scale_of(m.group(1)), unit=unit, direction=direction)


def _p_till_now(text: str, cfg: WranglerConfig) -> Spec | None:
    """"till date", "as on date", "to present" -- today, as the end of what came before.

    "01/06/2018 to till date" is how a statement is asked for, and the end was dropped:
    the answer was 1 June alone. The wrangler joins this to the date before it; standing
    alone, "till date" is everything up to today and "as on date" is today.
    """
    low = text.strip().lower()
    if low.startswith("as"):
        return Spec(Kind.DAY_KEYWORD, direction=0, mod=Mod.AS_OF)
    if re.match(r"(?:up\s*)?(?:till|until)\b|upto\b|up\s+to\b", low):
        return Spec(Kind.DAY_KEYWORD, direction=0, mod=Mod.UNTIL)
    return Spec(Kind.DAY_KEYWORD, direction=0)


def _p_decline(reason: str) -> Callable[[str, WranglerConfig], Spec | None]:
    """A rule read only to say why it gives no answer."""

    def parse(text: str, cfg: WranglerConfig) -> Spec | None:
        raise ValueError(reason.format(text=text.strip()))

    return parse


def _p_part_of_day(text: str, cfg: WranglerConfig) -> Spec | None:
    """"this morning", "tonight": today, but only part of it -- flagged, as "tomorrow
    morning" is."""
    return Spec(Kind.DAY_KEYWORD, direction=0, confidence=0.5)


def _p_quoted_year(text: str, cfg: WranglerConfig) -> Spec | None:
    """"in '24" -- the two digits after an apostrophe; the wrangler takes the apostrophe."""
    m = re.fullmatch(r"\s*(\d{2})\s*", text)
    if not m:
        return None
    return Spec(Kind.ABS_YEAR, year=_pivot_year(m.group(1), cfg), confidence=0.8)
