"""The pieces the date-reading rules are written in: shared pattern fragments, and reading a
year in its many spellings. Used by every ``_rules_*`` module and by the table in
:mod:`.rules`.
"""

from __future__ import annotations

import re
from collections.abc import Callable
from dataclasses import dataclass
from datetime import date

from .calendars import fiscal_year_of
from .config import WranglerConfig
from .spec import Spec
from .types import Basis, Grain
from .vocab import (
    COUNT_WORDS,
    FUTURE_WORDS,
    MONTH_NAMES,
    ORDINALS,
    PAST_WORDS,
    UNIT_SCALE,
    UNIT_WORDS,
    WEEKDAY_NAMES,
    alt,
)

# ---------------------------------------------------------------------------
# Shared fragments
# ---------------------------------------------------------------------------

_MONTH = alt(MONTH_NAMES)
_ORD = rf"(?:{alt(ORDINALS)}|\d{{1,2}}(?:st|nd|rd|th)?)"
_NUM = rf"(?:\d{{1,4}}|{COUNT_WORDS})"
#: Not a count put on a day: "1 month from today" is a month on, not fiscal month 1, and
#: "1 quarter from Friday" is not Q1. REGRESSION: both were read as the period, and "from
#: today" as a second answer, open-ended.
_NOT_COUNTED_ON = r"(?!\s+(?:from|following|past)\s)"
#: Not how many quarters or halves: "3 quarters" is three of them, as "3 months" is, where
#: "3rd quarter" and "3 quarter 2025" are the third. But the 2 of "1 and 2 quarters of 2025"
#: is a number in a list. REGRESSION: "sales fell 3 quarters in a row" was the third quarter.
_NOT_HOW_MANY = (
    "(?:"
    + "|".join(
        rf"(?<={number}{join})"
        for number, joins in (
            (r"\b[1-3]", (" and ", " & ", ", ", ", and ")),
            (r"\b(?:q[1-3]|h1)", (" and ", " & ", ", and ")),
            (r"\b(?:1st|2nd|3rd)", (" and ", " & ", ", ", ", and ")),
        )
        for join in joins
    )
    + r"|(?!\d{1,2}\s*(?:quarters|qtrs|halves)\b))"
)
#: Words a year goes with, before a period it may not be the year of. "vs last year Q1" is last
#: year's where nothing follows it; "compared to last year Q1 showed growth" is about this
#: year's Q1, as is every such sentence, so only `_ENDS_THERE` tells them apart.
_GO_WITH_A_YEAR = (
    "to", "with", "vs", "versus", "than", "over", "from", "against", "on", "like", "unlike",
    "since", "until", "till", "before", "after", "by",
)  # fmt: skip
#: A count where "a couple of" may stand for one: "a couple of weeks ago", "the last couple
#: of months", "in a couple of days". Only in those rules -- see vocab.COUPLE.
_COUNT = rf"(?:{_NUM}|(?:a\s+)?couple\s+of)"
_UNIT = alt(UNIT_WORDS)
_PAST = alt(PAST_WORDS)
_FUTURE = alt(FUTURE_WORDS)
_DIRWORD = rf"(?:{_PAST}|{_FUTURE})"
# ``f\.?y\.?`` also covers "F.Y." and "FY."; the separator allows "fy-24" and "FY 24".
#: A tax year is the fiscal year on the configured calendar, as an assessment year is the
#: one after it: "tax year 2024-25" is FY2024-25. REGRESSION: "tax" was dropped, and "tax
#: year 2024", "tax year start 2024" and "this tax year" were read on the calendar year.
_TAX_YEAR = r"tax[\s-]+year"
#: Hyphened too, as an adjective is: "fiscal-year 2024". REGRESSION: that was the calendar
#: year 2024, "fiscal" dropped.
_FY_WORD = rf"(?:f\.?y\.?|(?:financial|fiscal)[\s-]+year|{_TAX_YEAR})"
#: "fiscal 2024", as US filings write it: the word alone, straight before its year.
_FY_BARE = r"(?:fiscal|financial)(?=\s+'?\d)"
_CY_WORD = r"(?:c\.?y\.?|calendar[\s-]+year)"
_YEAR_WORD = rf"(?:{_FY_WORD}|{_FY_BARE}|{_CY_WORD}|year|yr)"
#: A basis said outright in front of a unit: "this fiscal year", "last calendar quarter".
#: "tax" only in front of a year: "this tax year" is the fiscal year, but a tax day or a tax
#: quarter is not a fiscal one.
_BASIS_WORD = r"(?:fiscal|financial|calendar|tax(?=[\s-]+(?:years?|yrs?)\b))"


def _basis_of(word: str | None) -> Basis | None:
    """The basis a "fiscal"/"financial"/"calendar"/"tax" word names, or None when absent."""
    if word is None:
        return None
    return Basis.CALENDAR if word.lower().startswith("c") else Basis.FISCAL
_SEP = r"[\s-]*"

#: A fiscal year, which may be written with both its calendar years: "FY24", "FY2024-25",
#: "FY23/24". REGRESSION: the second year was not read after a quarter, so "Q1 FY2024-25"
#: stopped at FY2024 and came back a year early. Unspaced, and not before a month, so
#: "FY24 - 15 March" stays a range.
_FY_YEAR = (
    rf"(?:{_FY_WORD}|{_FY_BARE}){_SEP}'?\d{{2,4}}"
    rf"(?:[-/]'?\d{{2,4}}(?![\d/])(?![\s,]+(?:of\s+)?{_MONTH}\b))?"
)

#: A bare two-digit number is never a year -- that is how a day-of-month becomes one.
_MARKED_YEAR = rf"(?:{_FY_YEAR}|{_CY_WORD}{_SEP}'?\d{{2,4}})"

#: A split year with no FY in front: "Q3 2024-25". year_basis decides what it is -- see
#: parse_year_token. Not before a day or a month, so "15 Mar 2024-15 Apr 2024" stays a range.
_SPLIT_YEAR = (
    rf"(?:19|20)\d{{2}}[-/]\d{{2}}(?![\d/-])"
    rf"(?![\s,]+(?:\d{{1,2}}(?:st|nd|rd|th)?\s+)?(?:of\s+)?{_MONTH}\b)"
)

#: A year where nothing else can be meant -- after a month, quarter or half. Any four
#: digits, since "January 2100" is unambiguous. Restricting this to 19xx/20xx meant we
#: could not read back our own output, and substitute() grew the text on every pass.
_YEAR = (
    rf"(?:{_FY_YEAR}|(?:{_CY_WORD}|year){_SEP}'?\d{{2,4}}|'\d{{2}}|{_SPLIT_YEAR}|\d{{4}})"
)

#: A year or a run of two -- "2015", "2015-16", "2015/2016" -- as a season is named by.
_YEAR_RUN = r"(?:19|20)\d{2}(?:\s*[-/]\s*(?:19|20)?\d{2})?"
#: Words that make the years before or after them a name: "the 2015-16 season".
_SEASON_WORD = r"(?:season|academic\s+year|school\s+year|session)"
#: Up to two words naming whose season it is -- "the 2015-16 NBA season", "the 2015-16 flu
#: season" -- but not a word that ties the years to something else: "2015-16 sales by
#: season" is two years of sales. REGRESSION: the league's season was two calendar years.
_SEASON_OWNER = (
    r"(?:(?!(?:by|per|and|or|of|in|for|the|a|an|to|vs|versus|with|each|every|this|that"
    r"|than|from|over|across|on|at|since|until|till|through|between|last|next)\b)[a-z]+\s+)"
    r"{0,2}"
)

#: A year standing alone. Here the century is all that separates a date from a
#: quantity, so "5000" stays a number.
_BARE_YEAR = r"(?:19|20|21)\d{2}"
#: Where a number that could count things counts nothing: at the end, a stop, or a "vs".
_LISTED_ALONE = (
    r"(?=\s*(?:$|[\n\r;)\]?!]|[.,](?!\d))|\s+(?:vs|versus|v/s|against|compared)\b)"
)
#: The same, or before a note on it or the end of a span: "vs last year Q1 (audited)", "from
#: last year Q1 to this year Q1".
_ENDS_THERE = rf"(?:{_LISTED_ALONE}|(?=\s*[:(]|\s+to\s))"
#: As `_LISTED_ALONE`, or before words that cannot be counted: "by", "was", "sales".
_COUNTS_NOTHING = (
    rf"(?:{_LISTED_ALONE}|(?=\s*(?:[(:|&]|/(?!\d))|\s+[-\u2013]\s"
    r"|\s+(?:and|or|by|for|with|than|to|through|until|till|onwards?|as|in|on|at|across|from"
    r"|is|was|were|has|had|rose|fell|grew|dropped|only|summary|sales|revenues?|profits?|data|figures"
    r"|numbers|results|performance|growth|spend|costs?|budget|forecast|actuals|earnings"
    r"|totals?)\b))"
)
#: A bare year where digits could count what follows them: only where nothing does, or what
#: does cannot be counted. "March MTD 2024 sales", but not "March MTD 2000 units".
_YEAR_NOT_A_COUNT = rf"{_BARE_YEAR}(?![-/.]?\d){_COUNTS_NOTHING}"
#: "last year", "next year", "this year" -- a year named by offset rather than by number.
#: Without this "Q1 last year" scans as two separate matches and the Q1 keeps the current
#: year, which is silently wrong rather than merely unrecognised.
#:
#: And a fiscal or calendar one: "Q1 last FY", "June of this fiscal year", "H2 of the
#: financial year". REGRESSION: each was the calendar period with the fiscal year a second,
#: unrelated date, and "June of this fiscal year" lost June altogether.
_FC_Y = r"[fc]\.?y\.?(?![\w'])(?!\s*(?:-\s*)?'?\d)"  # "FY", "CY" with no number after
_REL_YEAR = (
    rf"(?:(?:the\s+)?(?:{_DIRWORD}|this|current)\s+(?:(?:{_BASIS_WORD}\s+)?year|{_FC_Y})"
    rf"|the\s+(?:{_BASIS_WORD}\s+year|{_FC_Y}))"
)

#: "the" before a year that is written: "the year 2024", "the financial year 2024-25",
#: "the calendar year 2024". REGRESSION: only "the year" was taken, and "Q1 of the financial
#: year 2024-25" was this fiscal year's Q1 beside two calendar years.
_THE_YEAR = rf"the\s+(?=year\b|{_MARKED_YEAR})"

#: A marked year may abut ("Q1FY24"); an unmarked one may not, or "Q12024" splits. An
#: apostrophe may stand in for the space: "may'18", and "June' 2018" as statements write it.
_YEAR_SUFFIX = (
    rf"(?:\s*{_MARKED_YEAR}|\s+(?:of\s+)?(?:{_THE_YEAR})?{_YEAR}"
    rf"|'\s*\d{{4}}\b|'\d{{2}}(?!\d)|\s+(?:of\s+)?{_REL_YEAR})?"
)

_QWORD = r"(?:quarters?|qtrs?\.?|q)"
_HWORD = r"(?:halves|half|h)"

#: Words placing a count relative to now: "3 months ago", "5 years after". Defined once
#: because the scanning pattern and the parse function have to agree.
_AGO_WORDS = r"ago|back|earlier|prior|before|later|hence|after|ahead|out"
_AGO_FUTURE = frozenset({"later", "hence", "after", "ahead", "out"})


#: Patterns a parse function runs on every match it is handed. Built once here rather than
#: interpolated per call: the f-string is rebuilt and rehashed for the module cache each
#: time, and these are the innermost loop of scanning.
_WEEKDAY_RE = re.compile(rf"\b({alt(WEEKDAY_NAMES)})\b")
_PAST_RE = re.compile(rf"\s*{_PAST}\b")
_FUTURE_RE = re.compile(rf"\s*{_FUTURE}\b")
# Each run of blanks belongs to the word before it: "'?\s*" after "\s*" tries every split of
# the run between the two, and so costs its length squared.
_YEAR_TAIL_RE = re.compile(rf"\s*(?:of\s+)?(?:'\s*)?({_YEAR})\s*$", re.IGNORECASE)
#: The same, read back: the direction word, and the basis the year states.
_REL_YEAR_TAIL_RE = re.compile(
    rf"\s*(?:of\s+)?(?:(?:the\s+)?(?P<dir>{_DIRWORD}|this|current)\s+"
    rf"(?:(?P<basis>{_BASIS_WORD})\s+)?year"
    rf"|(?:(?:the\s+)?(?P<dir2>{_DIRWORD}|this|current)|the)\s+"
    rf"(?:(?P<basis2>{_BASIS_WORD})\s+year|(?P<fc>[fc])\.?y\.?))\s*$",
    re.IGNORECASE,
)
_OF_RE = re.compile(r"\bof\b", re.IGNORECASE)


#: Several dates read out of one fragment, each with its own span inside it: the days of
#: "1st and 15th March" share the month, but each is a date of its own.
Parts = list[tuple[Spec, int, int]]


@dataclass(frozen=True, slots=True)
class Rule:
    """A named recogniser.

    A rule with no pattern is read from tokens (:mod:`.tokens`) rather than by a regular
    expression. It keeps its place in :data:`RULES`, which is still the order that decides
    between two dates starting at the same place.
    """

    name: str
    pattern: str | None
    parse: Callable[[str, WranglerConfig], Spec | Parts | None] | None


def _from_tokens(name: str) -> Rule:
    return Rule(name, None, None)


# ---------------------------------------------------------------------------
# Year handling
# ---------------------------------------------------------------------------

_YEAR_DIGITS = re.compile(r"'?(\d{2,4})")


def _pivot_year(digits: str, cfg: WranglerConfig) -> int:
    """Expand a written year, applying the two-digit pivot."""
    value = int(digits)
    if len(digits.lstrip("0")) <= 2 and value < 100:
        return 2000 + value if value <= cfg.two_digit_pivot else 1900 + value
    return value


def _stated_basis(token: str) -> Basis | None:
    """The basis a year fragment declares -- "FY24", "CY2024", "fiscal year" -- if any."""
    low = token.lower()
    # No trailing \b -- "cy2024" has no boundary between marker and digits, and
    # requiring one silently drops the CY the writer went out of their way to give.
    if re.search(rf"\bc\.?y\.?(?={_SEP}'?\d)|\bcalendar[\s-]+year\b", low):
        return Basis.CALENDAR
    if re.search(
        rf"\bf\.?y\.?(?={_SEP}'?\d)|\b(?:fiscal|financial)(?:[\s-]+year\b|(?=\s+'?\d))"
        rf"|\b{_TAX_YEAR}\b",
        low,
    ):
        return Basis.FISCAL
    return None


_SPAN_DIGITS = re.compile(r"\d\s*[-/]\s*'?\d")
#: "2024-25" with nothing in front of it.
_PLAIN_SPLIT = re.compile(r"(?<![\w'])(?:19|20)\d{2}[-/]\d{2}(?![\d/-])")


def parse_year_token(token: str, cfg: WranglerConfig) -> tuple[int | None, Basis | None]:
    """Read a year fragment, returning the year and any basis it declared.

    A fiscal year written with both its calendar years -- "FY2024-25" -- is the label the
    calendar gives it, which is not the first number when years are named by their end.

    Without the FY, "2024-25" is what year_basis says, as any other year is: the fiscal
    year 2024-25 on a fiscal basis, and on a calendar one two years -- of which a quarter
    or a month is not one period, so it is refused with what to write instead.
    """
    basis = _stated_basis(token)
    split = basis is None and _PLAIN_SPLIT.fullmatch(token.strip())
    if split and cfg.effective_year_basis is not Basis.FISCAL:
        raise ValueError(
            f"{token.strip()!r} is two calendar years with year_basis='calendar', so a period "
            f"of it is not one period: write FY{token.strip()} for the fiscal year, or set "
            "year_basis='fiscal'"
        )
    if split or (basis is Basis.FISCAL and _SPAN_DIGITS.search(token)):
        label = _fy_label_of_span(token, cfg)
        if label is None:
            raise ValueError(_not_one_fiscal_year(token))
        return label, Basis.FISCAL
    m = _YEAR_DIGITS.search(token.lower())
    return (_pivot_year(m.group(1), cfg) if m else None), basis


def _month_year_basis(text: str) -> Basis | None:
    """The basis of the year written after a month or a day.

    A plain year leaves a month on the calendar: "June 2025" is June 2025. FY makes it a
    label -- "June FY25" is the June inside FY25 -- and so does a split year read as a
    fiscal year: on a fiscal basis "June 2024-25" is June 2024.
    """
    return _stated_basis(text) or (Basis.FISCAL if _PLAIN_SPLIT.search(text) else None)


def _not_one_fiscal_year(text: str) -> str:
    return (
        f"{text.strip()!r} is not one fiscal year: the second year has to follow the first, "
        "as in FY2024-25; for several years write FY22 to FY24"
    )


def _fy_label_of_span(text: str, cfg: WranglerConfig) -> int | None:
    """The fiscal year "2024-25" names: the one that starts in 2024.

    Which number labels it depends on the convention -- 2025 when years are named by their
    end, 2024 when by their start -- so take the first year and ask the calendar.

    None unless the second year is the one after the first. "FY24 - 2023" or "FY24 - 15
    March" is not one fiscal year, and reading it as one was confidently wrong.
    """
    m = re.search(r"'?(\d{2,4})\s*[-/]\s*'?(\d{2,4})", text)
    if not m:
        return None
    first, second = _pivot_year(m.group(1), cfg), _pivot_year(m.group(2), cfg)
    if (first + 1) % 100 != second % 100:
        return None
    return fiscal_year_of(date(first, cfg.fiscal.start_month, 1), cfg.fiscal)


def _year_from_suffix(text: str, cfg: WranglerConfig) -> tuple[int | None, Basis | None]:
    """Pull a trailing year off a period phrase, if one is there."""
    m = _YEAR_TAIL_RE.search(text)
    if not m:
        return None, None
    year, basis = parse_year_token(m.group(1), cfg)
    if basis is None and _OF_RE.search(text):
        basis = cfg.effective_of_year_basis
    return year, basis


def _relative_year_of_suffix(text: str) -> tuple[int, Basis | None] | None:
    """"Q1 last year" -> (-1, None), "Q1 last FY" -> (-1, FISCAL), "Q3 of the fiscal
    year" -> (0, FISCAL). None when no relative year is named."""
    m = _REL_YEAR_TAIL_RE.search(text)
    if not m:
        return None
    word = (m.group("dir") or m.group("dir2") or "this").lower()
    offset = 0 if word in ("this", "current") else _direction_of(word)
    said = m.group("basis") or m.group("basis2") or m.group("fc")
    return offset, _basis_of(said)


def _period_suffix(text: str, cfg: WranglerConfig) -> tuple[int | None, Basis | None, int | None]:
    """The year, basis and year-offset trailing a period phrase. At most one year form. A
    relative year keeps the basis it states: "Q1 last FY" is a fiscal quarter."""
    year, basis = _year_from_suffix(text, cfg)
    if year is not None:
        return year, basis, None
    rel = _relative_year_of_suffix(text)
    if rel is None:
        return None, basis, None
    return None, rel[1] or basis, rel[0]


def _unit_of(word: str) -> Grain | None:
    name = UNIT_WORDS.get(word.lower().rstrip("."))
    return Grain[name] if name else None


def _scale_of(word: str) -> int:
    """How many of the mapped grain the word means: a fortnight is two weeks."""
    return UNIT_SCALE.get(word.lower().rstrip("."), 1)


def _direction_of(word: str) -> int:
    return 1 if word.lower() in FUTURE_WORDS else -1


_WEEKDAY_ALT = alt(WEEKDAY_NAMES)
