"""Rules that read a written date: ISO and numeric forms, a day with its month and year, a
split or fiscal year range, week dates, to-date phrases, periods ending on a day, and
weekdays.
"""

from __future__ import annotations

import re
from datetime import date
from typing import TYPE_CHECKING

from ._rule_parts import (
    _BASIS_WORD,
    _CY_WORD,
    _FUTURE_RE,
    _FY_WORD,
    _FY_YEAR,
    _MARKED_YEAR,
    _MONTH,
    _NUM,
    _PAST,
    _PAST_RE,
    _PLAIN_SPLIT,
    _QWORD,
    _TAX_YEAR,
    _UNIT,
    _WEEKDAY_ALT,
    _WEEKDAY_RE,
    _YEAR,
    _YEAR_NOT_A_COUNT,
    _YEAR_SUFFIX,
    _YEAR_TAIL_RE,
    _fy_label_of_span,
    _month_year_basis,
    _not_one_fiscal_year,
    _period_suffix,
    _pivot_year,
    _scale_of,
    _stated_basis,
    _unit_of,
    _year_from_suffix,
    parse_year_token,
)
from .calendars import calendar_year_of, fiscal_year_of
from .config import MonthNumber, WranglerConfig
from .spec import Kind, Spec
from .types import Anchor, Basis, Grain
from .vocab import (
    DECADE_WORDS,
    MONTHS,
    WEEKDAYS,
    alt,
    find_month,
    word_to_int,
)

if TYPE_CHECKING:
    from ._rule_parts import Parts


# ---------------------------------------------------------------------------
# Parse functions
# ---------------------------------------------------------------------------


def _p_iso(text: str, cfg: WranglerConfig) -> Spec | None:
    m = re.match(r"\s*(\d{4})-(\d{1,2})-(\d{1,2})", text)
    if not m:
        return None
    return Spec(Kind.ABS_DAY, year=int(m.group(1)), month=int(m.group(2)), day=int(m.group(3)))


#: A month name that is not part of a longer word, though digits may touch it: the
#: "june" of "13june2018". find_month() wants a word boundary, which a digit does not give.
_MONTH_IN = re.compile(rf"(?<![a-z])({_MONTH})(?![a-z])", re.IGNORECASE)


def _month_in(text: str) -> int | None:
    m = _MONTH_IN.search(text)
    return None if m is None else MONTHS[m.group(1).lower()]


#: "the 1990s", "the 1990's", "the '90s", "the 90s", "the nineties".
_DECADE = rf"(?:(?:1[89]|20)\d0'?s|'?\d0s|{alt(DECADE_WORDS)})"


def _p_decade(text: str, cfg: WranglerConfig) -> Spec | None:
    """"the 1990s" -- ten years, starting at the zero.

    Two digits name a century only by convention: the '30s to the '90s are the 1900s, the
    '00s to the '20s this century. Without the apostrophe "the 90s" may be a temperature,
    so it reads at 0.8, like a bare year.
    """
    # Case-insensitive: the scanner lowered the text to find this, but the fragment here
    # is the original, and a heading in capitals -- "THE 1990S" -- has a capital S.
    low = text.lower()
    m = re.search(r"\b((?:1[89]|20)\d)0'?s\b", low)
    if m:
        return Spec(Kind.DECADE, year=int(m.group(1)) * 10)
    m = re.search(r"('?)(\d)0s\b", low)
    if m:
        tens = int(m.group(2))
        year = (2000 if tens <= 2 else 1900) + tens * 10
        return Spec(Kind.DECADE, year=year, confidence=1.0 if m.group(1) else 0.8)
    for word, year in DECADE_WORDS.items():
        if re.search(rf"\b{word}\b", low):
            return Spec(Kind.DECADE, year=year)
    return None


def _p_ordinal_day(text: str, cfg: WranglerConfig) -> Spec | None:
    """"the 15th", "on the 1st" -- a day of the current month.

    Weak on purpose: a bare ordinal is far more often a list position than a date, so this
    only survives where a cue vouches for it.
    """
    m = re.search(r"\b(\d{1,2})(?:st|nd|rd|th)\b", text)
    if not m:
        return None
    day = int(m.group(1))
    if not 1 <= day <= 31:
        return None
    return Spec(Kind.THIS_PERIOD, unit=Grain.MONTH, day_of_period=day, confidence=0.8)


def _p_close_of_business(text: str, cfg: WranglerConfig) -> Spec | None:
    """"EOD", "COB Friday" -- a deadline landing on a whole day.

    A weekday after it settles the matter. On its own the acronym has to be capitalised,
    because "cob" in lower case is far more often corn than close of business.
    """
    stripped = text.strip()
    m = _WEEKDAY_RE.search(stripped.lower())
    if m is not None:
        return Spec(Kind.WEEKDAY, index=WEEKDAYS[m.group(1)], direction=0)
    acronym = re.match(r"[A-Za-z]+", stripped)
    if acronym is None or not acronym.group(0).isupper():
        return None
    return Spec(Kind.DAY_KEYWORD, direction=0)


def _p_numeric(text: str, cfg: WranglerConfig) -> Spec | None:
    """An all-numeric date, read per :attr:`WranglerConfig.date_order`.

    A component above 12 can only be a day, so unambiguous input reads right regardless --
    and is certain: only when either number could be the month is the order a guess.
    """
    m = re.fullmatch(r"(\d{1,4})[/.-](\d{1,2})[/.-](\d{1,4})", text.strip())
    if not m:
        return None
    a, b, c = (int(g) for g in m.groups())
    order = cfg.date_order.value
    if order == "YMD" or len(m.group(1)) == 4:
        year, month, day = a, b, c
    elif order == "MDY":
        month, day, year = a, b, c
    else:
        day, month, year = a, b, c
    if month > 12 and day <= 12:  # unambiguously the other way round
        month, day = day, month
    if not (1 <= month <= 12 and 1 <= day <= 31):
        return None
    year = _pivot_year(str(year), cfg) if year < 100 else year
    either_way = len(m.group(1)) != 4 and day <= 12 and day != month
    return Spec(
        Kind.ABS_DAY, year=year, month=month, day=day, confidence=0.9 if either_way else 1.0
    )


def _p_day_month_year(text: str, cfg: WranglerConfig) -> Spec | None:
    m = re.match(r"\s*(\d{1,2})(?:st|nd|rd|th)?\s*", text, re.IGNORECASE)
    if not m:
        return None
    month = _month_in(text)
    if month is None:
        return None
    # "2nd March last year": REGRESSION -- the "last year" was matched and then not read,
    # so the answer was this year's 2 March at full confidence.
    year, _, offset = _period_suffix(text, cfg)
    basis = _month_year_basis(text) if year is not None else None  # "15 June FY25", as a month
    if year is None and offset is None:
        # "15 Mar 24". A bare two-digit number is normally too ambiguous to be a year, but
        # here the day slot is already filled, so nothing else is left for it to be.
        short = re.search(r"\s+(\d{2})\s*$", text)
        if short:
            year = _pivot_year(short.group(1), cfg)
    return Spec(
        Kind.ABS_DAY, year=year, month=month, day=int(m.group(1)), basis=basis,
        year_offset=offset,
    )


def _p_month_day_year(text: str, cfg: WranglerConfig) -> Spec | None:
    """"January 15, 2024", "march 3" -- and the ambiguous "jan 24".

    Only a bare two-digit number with no year beside it is actually in doubt. Everything
    else settles itself: an ordinal suffix or a single digit is a day, an explicit year
    means the number beside it is a day, and anything above 31 can only be a year.
    """
    month = find_month(text)
    if month is None:
        return None
    m = re.search(
        rf"{_MONTH}\.?\s+(?:the\s+)?(\d{{1,2}})(st|nd|rd|th)?", text, re.IGNORECASE
    )
    if not m:
        return None
    digits, suffix = m.group(1), m.group(2)
    year, _, offset = _period_suffix(text, cfg)
    if year is not None or offset is not None or suffix or len(digits) == 1:
        basis = _month_year_basis(text) if year is not None else None
        return Spec(
            Kind.ABS_DAY, year=year, month=month, day=int(digits), basis=basis,
            year_offset=offset,
        )
    value = int(digits)
    if value > 31 or cfg.month_number is MonthNumber.YEAR:
        return Spec(Kind.ABS_MONTH, month=month, year=_pivot_year(digits, cfg))
    return Spec(Kind.ABS_DAY, month=month, day=value)


def _p_fy_range(text: str, cfg: WranglerConfig) -> Spec | None:
    """One fiscal year written with both its calendar years: "FY2024-25".

    REGRESSION: the second year was taken as the label whatever the convention, so where
    years are named by their start "FY2024-25" came back as the year from April 2025.
    """
    label = _fy_label_of_span(text, cfg)
    if label is None:
        raise ValueError(_not_one_fiscal_year(text))
    return Spec(Kind.ABS_YEAR, year=label, basis=Basis.FISCAL)


def _p_split_year(text: str, cfg: WranglerConfig) -> Spec | Parts | None:
    """"2024-25", "2012/13" -- with no FY in front, year_basis decides.

    In a finance team it is a fiscal year; to anyone else, two years. Nothing in the
    phrase says which, so it is read the way every other year is: by year_basis. On a
    fiscal basis it is the fiscal year 2024-25; on a calendar one, 2024 to 2025 -- the two
    years come back as a span, each end its own, exactly as "2024-2025" does.
    """
    m = re.fullmatch(r"\s*((?:19|20)\d{2})\s*[-/]\s*(\d{2}|\d{4})\s*", text)
    if not m:
        return None
    first, second = int(m.group(1)), int(m.group(2))
    if (first + 1) % 100 != second % 100:
        raise ValueError(
            f"{text.strip()!r} is not one fiscal year, whose second year follows the first; "
            "if it is a run of years, write it as one -- '2024 to 2030'"
        )
    if cfg.effective_year_basis is Basis.FISCAL:
        label = _fy_label_of_span(text, cfg)
        return None if label is None else Spec(Kind.ABS_YEAR, year=label, basis=Basis.FISCAL)
    return [
        (Spec(Kind.ABS_YEAR, year=first, confidence=0.8), m.start(1), m.end(1)),
        (Spec(Kind.ABS_YEAR, year=first + 1, confidence=0.8), m.start(2), m.end(2)),
    ]


def _p_numeric_month(text: str, cfg: WranglerConfig) -> Spec | None:
    """"2024-03", "2024/03", "03/2024", "03-2024" -- a month written as numbers.

    "2011-12" is also how a fiscal year is written. year_basis decides, as it does for
    "2024-25": on a fiscal basis it is the fiscal year 2011-12, on a calendar one December
    2011, the ISO reading.
    """
    t = text.strip()
    m = re.fullmatch(r"((?:19|20)\d{2})[-/](\d{1,2})", t) or re.fullmatch(
        r"(\d{1,2})[-/]((?:19|20)\d{2})", t
    )
    if not m:
        return None
    year_first = len(m.group(1)) == 4
    year, month = (int(m.group(1)), int(m.group(2))) if year_first else (
        int(m.group(2)), int(m.group(1))
    )
    if not 1 <= month <= 12:
        return None
    fiscal = cfg.effective_year_basis is Basis.FISCAL
    if fiscal and year_first and len(m.group(2)) == 2 and (year + 1) % 100 == month:
        label = _fy_label_of_span(t, cfg)
        if label is not None:
            return Spec(Kind.ABS_YEAR, year=label, basis=Basis.FISCAL)
    return Spec(Kind.ABS_MONTH, year=year, month=month)


def _p_iso_week_day(text: str, cfg: WranglerConfig) -> Spec | None:
    """"2024-W11-5" -- an ISO week date: the year, the week, the day of the week."""
    m = re.fullmatch(r"\s*((?:19|20)\d{2})-?w(\d{2})-?([1-7])\s*", text, re.IGNORECASE)
    if not m:
        return None
    d = date.fromisocalendar(int(m.group(1)), int(m.group(2)), int(m.group(3)))
    return Spec(Kind.ABS_DAY, year=d.year, month=d.month, day=d.day)


#: A basis said outright with a to-date: "fiscal YTD", "FY YTD", "calendar year to date",
#: "tax year to date" -- "tax" only before "year": "tax YTD" is the tax paid so far.
_TD_BASIS = r"(?:fiscal|financial|calendar|f\.?y\.?|c\.?y\.?|tax(?=[\s-]+year\b))"
#: The same window back: "last YTD", "prior year YTD", "last year's YTD", "LY YTD", "PY YTD".
_TD_PAST = rf"(?:{_PAST}(?:\s+(?:year|month|quarter|week)(?:'s)?)?|ly|py)"
#: The to-dates short -- "YTD", "Y-T-D", "Y.T.D.", "MTD", "QTD", "WTD", "LYTD", "PYTD",
#: "LMTD", "LQTD", "FYTD", "CYTD" -- and the units they are spelt out with.
_TD_SHORT = r"(?:[ymqw][.-]?t[.-]?d\b\.?|[lp]ytd|lmtd|lqtd|fytd|cytd)"
_TD_UNIT_WORD = r"(?:year|month|mth|quarter|qtr|week)"
_TD_CORE = (
    rf"(?:(?:{_TD_BASIS}[\s-]*)?(?:{_TD_SHORT}|{_TD_UNIT_WORD}[\s-]*(?:to|till|until)[\s-]*date)"
    rf"|{_TD_BASIS}[\s-]+to[\s-]+date"
    rf"|(?:(?:this|the)\s+)?(?:{_TD_BASIS}\s+)?{_TD_UNIT_WORD}\s+so\s+far"
    rf"|so\s+far\s+(?:this|the)\s+(?:{_TD_BASIS}\s+)?{_TD_UNIT_WORD})"
)
#: What may follow one: its year -- "YTD 2024", "YTD for 2024", "YTD-2024", "YTD'24" -- or
#: a unit back: "YTD last year", "MTD last month", "YTD LY". Not after a comma or a spaced
#: dash: "YTD, 2024" lists two periods and "YTD - 2024" spans them.
_TD_TAIL = (
    rf"(?:\s+(?:of|for|in)\s+{_YEAR}|-{_YEAR}(?![-/.]\d)|\s+{_YEAR}|'\d{{2}}(?!\d)"
    rf"|\s+(?:{_PAST}\s+{_TD_UNIT_WORD}|ly|py))"
)
#: "2024 MTD may differ" -- but "2024 MTD May sales" is the month.
_MAY_THE_VERB = (
    r"may\s+(?!(?:sales|revenues?|profits?|data|figures|numbers|results|vs|versus|by|for|and)\b)"
    r"[a-z]"
)
#: What may follow a month's: "March MTD 2024", "March YTD last year". Only a year, and one
#: that says which: "March MTD last month" is two periods, "March YTD 2024-25" two years.
_TD_MONTH_TAIL = (
    rf"(?:(?:\s+(?:(?:of|for|in)\s+)?|-)(?:{_MARKED_YEAR}(?![-/.]?\d)|{_YEAR_NOT_A_COUNT})"
    rf"|\s*'\d{{2}}(?![-/.]?\d)|\s+(?:{_PAST}\s+year|ly|py))"
)
#: The month a YTD runs to, and the words that lead to it: "YTD through March 2024". Not
#: "to", which joins two dates: a rule here would also claim "compare YTD to March", which is
#: two periods, and leave the 15 off "YTD to March 15". So "YTD to March" is joined as a
#: span is, and resolve.to_date_ending() gives its two ends.
_TD_UNTIL = r"(?:through|thru|till|until|up\s*to|upto|as\s+(?:of|at|on)|ending|ended)"
_TD_MONTH = rf"{_MONTH}(?:\s*,\s*\d{{4}}|-\d{{2}}(?:\d{{2}})?(?!\d)|{_YEAR_SUFFIX})"
_TD_SCALE = (
    r"hours?|hrs?|min(?:ute)?s?|weekends?|per\s*cent|pct|party|parties"
    r"|thousand|million|billion|lakhs?|crores?|k|m|mn|bn|cr"
)
#: A number that is no day of the month before it: "5%", "2.5", "15:00", "3/4", "15-20",
#: "5 000", "12, 000", "2 weeks ago", "12 million", "1st quarter", "3 and 4", "3rd party".
_TD_A_FIGURE = (
    r"(?:\s*%|[.,:/]\d|,?\s+\d{3}\b|\s*(?:-|–|to|through|and|&|or)\s*\d"
    rf"|\s+(?:{_UNIT}|{_TD_SCALE})\b)"
)
#: What may follow a month and a number for the number to be its day with no word such as
#: "through" before them: the end, a stop, a year, or a word that joins it to another
#: period. "YTD March 12 deals" counts deals.
_TD_DAY_ENDS = (
    r"(?=\s*(?:$|[\n\r;)\]?!]|[.,](?!\d)|\d{4}\b)"
    r"|\s+(?:vs|versus|v/s|against|compared|and|with|for|by|is|was|than)\b)"
)
_TD_DAY = r"\s+(?:the\s+)?(?:0?[1-9]|[12]\d|3[01])(?:st|nd|rd|th)?\b"
#: Not the month of a day: "YTD through March 15" ends on the 15th. REGRESSION: the 15 was
#: left over, and it ran to the end of March.
_TD_NOT_A_DAY_LED = rf"(?!{_TD_DAY}(?!{_TD_A_FIGURE}))"
_TD_NOT_A_DAY = rf"(?!{_TD_DAY}(?!{_TD_A_FIGURE}){_TD_DAY_ENDS})"
#: "March MTD", "March 2024 QTD": the month before a shorter to-date, as before a YTD.
_TD_MQTD = r"(?:[mq][.-]?t[.-]?d\b)"
_TD_YTD = r"(?:y[.-]?t[.-]?d|year[\s-]*to[\s-]*date)"
#: The words before the to-date that end one: the "December FY24" of "December FY24 MTD".
_TD_LAST = re.compile(rf"[\s-]+(?:{_TD_YTD}|{_TD_MQTD})\s*$", re.IGNORECASE)

#: Which to-date a phrase names: the letter of its abbreviation, or the unit spelt out.
_TD_WHICH = re.compile(
    r"\b(?:[lp]?([ymqw])[.-]?t[.-]?d"
    r"|(year|month|mth|quarter|qtr|week)[\s-]*(?:(?:to|till|until)[\s-]*date|so\s+far)"
    r"|so\s+far\s+(?:this|the)\s+(?:(?:fiscal|financial|calendar|tax(?=\s+year))\s+)?"
    r"(year|month|mth|quarter|qtr|week))"
)
_TD_UNITS = {
    "y": Grain.YEAR, "year": Grain.YEAR, "m": Grain.MONTH, "month": Grain.MONTH,
    "mth": Grain.MONTH, "q": Grain.QUARTER, "quarter": Grain.QUARTER, "qtr": Grain.QUARTER,
    "w": Grain.WEEK, "week": Grain.WEEK,
}
_TD_YEAR_BACK = re.compile(rf"\b(?:{_PAST}\s+year|ly|py|[lp]ytd)\b")
_TD_UNIT_BACK = re.compile(rf"\b(?:{_PAST}|lmtd|lqtd)\b")
_TD_FISCAL = re.compile(
    rf"\b(?:fiscal|financial|fytd)\b|\bf\.?y\.?(?![\s'-]*\d)|\b{_TAX_YEAR}\b"
)
_TD_CALENDAR = re.compile(r"\b(?:calendar|cytd)\b|\bc\.?y\.?(?![\s'-]*\d)")
#: The year written with the month: "March 2024", "Mar-24", "March, 2024", "Mar'24".
_TD_MONTH_YEAR = re.compile(
    # Not "\s*[,']?\s*", which tries every split of a run of blanks: its length squared.
    rf"(?:{_MONTH})(?:\s*(?:[,']\s*)?|-)(\d{{4}}|(?<=[-'])\d{{2}}(?!\d))", re.IGNORECASE
)


def _p_to_date(text: str, cfg: WranglerConfig) -> Spec | None:
    """YTD, MTD, QTD, WTD -- short, spelt out or "so far" -- with a basis, a year, a month
    to run to, or a step back.

    REGRESSION: "fiscal year to date" and "FY YTD" were the *calendar* year to date --
    the basis was dropped; "2024-YTD" ran from 2024 to today; "YTD last year" and
    "YTD through March 2024" were two dates each; "this year so far" was the whole year.
    """
    # One blank for a run of them: the searches below would try a long run from every blank.
    text = " ".join(text.split())
    low = text.lower()
    which = _TD_WHICH.search(low)
    unit = Grain.YEAR if which is None else _TD_UNITS[next(g for g in which.groups() if g)]
    year_back = _TD_YEAR_BACK.search(low) is not None
    back = year_back or _TD_UNIT_BACK.search(low) is not None
    spec = Spec(Kind.TO_DATE, unit=unit, direction=-1 if back else 0)
    if year_back and unit is not Grain.YEAR:
        # "last year's MTD": the month so far, a year back -- not last month's.
        spec = spec.with_(direction=0, year_offset=-1)
    stated = (
        Basis.FISCAL if _TD_FISCAL.search(low)
        else Basis.CALENDAR if _TD_CALENDAR.search(low) else None
    )
    month = find_month(low)
    # The year may be on either side: "December FY24 MTD", "December MTD FY24". REGRESSION:
    # one before the to-date was dropped, and "December FY23 YTD" was the last December's.
    dated = text if month is None else _TD_LAST.sub("", text)
    if cfg.effective_year_basis is not Basis.FISCAL and _PLAIN_SPLIT.search(dated):
        dated = text  # "March 2024-25 YTD": two calendar years, and the first is the month's
    year, basis = _year_from_suffix(dated, cfg)
    lead = re.match(rf"\s*((?:19|20)\d{{2}}|{_MARKED_YEAR})[\s-]+(?=[ymq])", text, re.I)
    if year is None and lead is not None:
        # "2024 YTD": the year first, as a column heading puts it.
        year, basis = parse_year_token(lead.group(1), cfg)
    if year is None and month is not None:
        written = _TD_MONTH_YEAR.search(text)  # "March 2024 YTD", "YTD Mar-24"
        if written is not None:
            year = _pivot_year(written.group(1), cfg)
    year_said = _YEAR_TAIL_RE.search(dated) or lead
    if month is not None and year is not None and year_said is not None and (
        _month_year_basis(year_said.group(1)) is Basis.FISCAL
    ):
        # The December of FY24 is in 2023; that of a plain 2024 is in 2024, whatever year a
        # year is by default. REGRESSION: "YTD December FY24" ran to the December of 2024.
        year = calendar_year_of(month, year, cfg.fiscal)
    basis = stated or basis
    if month is not None:
        # Year may still be unstated ("YTD March"); resolve() picks the most recent March.
        return spec.with_(month=month, year=year, basis=basis)
    if year is not None:
        return spec.with_(year=year, basis=basis)
    return spec if basis is None else spec.with_(basis=basis)


#: "to date", "-to-date", "to-date".
_TO_DATE = r"(?:\s+|\s*-\s*)to(?:\s+|\s*-\s*)date"

#: The periods "<period> to date" is written with. Deliberately not "last year" or a bare
#: "year": "last year to date" is last year's YTD -- the same window a year earlier -- and
#: the to_date rule already reads both that way.
_TD_TARGET = (
    rf"(?:{_MONTH}{_YEAR_SUFFIX}|{_QWORD}\s*[1-4](?!\d){_YEAR_SUFFIX}"
    rf"|h\s*[12](?!\d){_YEAR_SUFFIX}|{_YEAR}"
    rf"|(?:this|current|present)\s+(?:(?:{_BASIS_WORD}\s+)?{_UNIT}|{_FY_WORD}|{_CY_WORD}))"
)


#: "L3M", "L30D", "L4W", "L4Q", "L5Y". Not "L1D" or "L2D", a cache and its like; nor "T10Y", a
#: bond; nor the front half of a postcode, "L4W 1S9".
_TRAILING = (
    r"(?:ttm|ltm|(?:[tl]\d{1,2}m|[tl]\d{2,3}d|l[357]d|l\d{1,2}[wqy]|t\d{1,2}q)"
    r"(?!\s*\d[a-z]\d))"
)
_TRAILING_UNITS = {
    "d": Grain.DAY, "w": Grain.WEEK, "m": Grain.MONTH, "q": Grain.QUARTER, "y": Grain.YEAR,
}


def _p_trailing_months(text: str, cfg: WranglerConfig) -> Spec | None:
    """Reporting shorthand: TTM, LTM, T12M, L3M, and L30D, L4W, L4Q, L5Y."""
    low = text.strip().lower()
    unit = Grain.MONTH
    if low in ("ttm", "ltm"):
        count = 12
    else:
        m = re.fullmatch(r"[tl](\d{1,3})([dwmqy])", low)
        if not m:
            return None
        count, unit = int(m.group(1)), _TRAILING_UNITS[m.group(2)]
    if not 1 <= count <= (999 if unit is Grain.DAY else 60):
        return None
    if unit is Grain.DAY:
        return Spec(Kind.RELATIVE, count=count, unit=unit, direction=-1)  # "last 30 days"
    # Always anchored: TTM is the last twelve *completed* months, which is the whole
    # reason the figure gets quoted. Rolling it would make it incomparable period to
    # period, so this ignores the configured default rather than following it.
    return Spec(
        Kind.RELATIVE, count=count, unit=unit, direction=-1, anchor=Anchor.ANCHORED
    )


def _p_period_ending(text: str, cfg: WranglerConfig) -> Spec | None:
    """"quarter ending June 2024", "the 12 months to March 2024", "six months ended 30 June".

    Annual-report phrasing names a period by where it stops, and two parts of it were
    lost. A count was dropped, so "12 months ending March 2024" came back as one month;
    and "to" was not read at all, so "six months to June 2024" and "the year to March
    2024" came back as the month alone.
    """
    # Reporting shorthand, read as its words: "QE June 2024" is the quarter ended June
    # 2024, "YE" the year ended and "FYE" the fiscal year ended, "12M to March 2024" twelve
    # months to it; "2024 year end" is "year end 2024", the year 2024. REGRESSION: that
    # last one was the end of this year, and the rest read only their month; and "FYE 2024"
    # was the calendar year 2024.
    # "FYE 24", "fiscal year end 24": two digits after a fiscal year's end are its year, as
    # "FYE '24" already was. REGRESSION: they were this fiscal year's end, the year dropped.
    two_digits = re.fullmatch(
        rf"\s*(?:the\s+)?(?:f\.?y\.?e\.?|{_FY_WORD}[\s-]*end(?:ing|ed|s)?)\s+(\d{{2}})\s*",
        text,
        re.IGNORECASE,
    )
    if two_digits:
        return _p_period_ending(
            f"fiscal year ended {_pivot_year(two_digits.group(1), cfg)}", cfg
        )
    # "FYE: 2024" and "FYE-2024" as a heading writes them, too.
    short = re.match(
        r"\s*(?:the\s+)?(q/?e|y/?e|f\.?y\.?e\.?)(?:\s*[:,-]\s*|\s+)(.+)$", text, re.IGNORECASE
    )
    if short:
        word = re.sub(r"[./]", "", short.group(1).lower())
        unit_word = {"fye": "fiscal year"}.get(word, "quarter" if word[0] == "q" else "year")
        return _p_period_ending(f"{unit_word} ended {short.group(2)}", cfg)
    months = re.match(r"\s*(?:the\s+)?(\d{1,2})\s*m\s+(to|ended|ending)\s+(.+)$", text, re.I)
    if months:
        n, word, rest = months.groups()
        return _p_period_ending(f"{n} months {word} {rest}", cfg)
    year_first = re.fullmatch(
        rf"\s*((?:19|20)\d{{2}}|{_FY_YEAR})\s+(?:((?:{_BASIS_WORD}\s+)?year|{_FY_WORD}|{_CY_WORD})"
        rf"[\s-]+(?:end(?:ing|ed)?|close)|(f\.?y\.?e\.?))\s*",
        text,
        re.I,
    )
    if year_first:
        # "2024 year end", "2024 fiscal year end", "2024 FYE": the year written first --
        # "year" as year_basis says, a calendar year the calendar's, anything fiscal the
        # fiscal year's. An FY label first is that fiscal year, as "FYE FY24" is: "FY24 FYE".
        # REGRESSION: "2024 CY end" was FY2024 on a fiscal basis, and "FY24 FYE" FY24 beside
        # this fiscal year's end.
        if not year_first.group(1)[0].isdigit():
            label, _ = parse_year_token(year_first.group(1), cfg)
            return None if label is None else Spec(Kind.ABS_YEAR, year=label, basis=Basis.FISCAL)
        said = year_first.group(2) or year_first.group(3)
        if re.match(r"(?i)(?:fiscal|financial|tax|f\.?y)", said):
            unit_word = "fiscal year"
        elif re.match(r"(?i)(?:calendar|c\.?y)", said):
            unit_word = "calendar year"
        else:
            unit_word = "year"
        return _p_period_ending(f"{unit_word} end {year_first.group(1)}", cfg)
    m = re.match(
        rf"\s*(?:the\s+)?(?:({_NUM})\s+)?(half[\s-]?years?|{_FY_WORD}|{_CY_WORD}|{_UNIT})"
        rf"(?:\s+period)?(?:\s+|-)(end(?:ing|ed|s)?|close|to)(?:\s*,\s*|\s+)(.+)$",
        text,
        re.IGNORECASE,
    )
    if m is None:
        # "w/e 15/03/2024": week ending, as timesheets and statements abbreviate it.
        m = re.match(r"\s*()(w/e|w\.e\.)()\s+(.+)$", text, re.IGNORECASE)
    if not m:
        return None
    word = m.group(2).lower()
    calendar = re.fullmatch(_CY_WORD, word) is not None
    if word.startswith("half"):
        unit: Grain | None = Grain.HALF
    elif word.startswith("w"):
        unit = Grain.WEEK
    elif re.fullmatch(_FY_WORD, word) or calendar:
        unit = Grain.YEAR  # "FY ending June 30, 2024": twelve months to then, whatever config
    else:
        unit = _unit_of(m.group(2))
    count = word_to_int(m.group(1)) if m.group(1) else 1
    if unit is None or count is None or count < 1:
        return None
    # "3 days to March" counts down to something; it is not a period that ends in March.
    if m.group(3).lower() == "to" and unit in (Grain.DAY, Grain.WEEK):
        return None
    count *= _scale_of(m.group(2))
    tail = m.group(4)
    # An end given as a day -- "30 June 2024", "June 30, 2024", "31/03/2024" -- rather
    # than a month.
    if re.fullmatch(r"\s*\d{4}-\d{1,2}-\d{1,2}\s*", tail):
        day = _p_iso(tail, cfg)
    elif re.fullmatch(r"\s*\d{1,2}[/.-]\d{1,2}[/.-]\d{2,4}\s*", tail):
        day = _p_numeric(tail, cfg)
    else:
        day = _p_day_month_year(tail, cfg)
    if day is None and re.match(rf"\s*{_MONTH}\s+\d{{1,2}}(?:st|nd|rd|th)?(?!\d)", tail, re.I):
        day = _p_month_day_year(tail, cfg)
    if day is not None and day.kind is Kind.ABS_DAY:
        return Spec(Kind.PERIOD_ENDING, unit=unit, count=count, month=day.month,
                    day=day.day, year=day.year)
    month = find_month(tail)
    year, basis = _year_from_suffix(tail, cfg)
    if month is None and year is None:
        return None
    if month is None and year is not None and calendar and count == 1:
        # "calendar year end 2024", "CY end 2024": the calendar year 2024, on any basis.
        # REGRESSION: "calendar" was dropped -- the fiscal year on a fiscal basis -- and "CY
        # end 2024" was the end of 2024, September to December.
        return Spec(Kind.ABS_YEAR, year=year, basis=Basis.CALENDAR)
    if month is None and year is not None and re.fullmatch(_FY_WORD, word):
        # The basis the year states, not one "of" brings from of_year_basis: "fiscal year
        # end of 2024" names no label.
        if _stated_basis(tail) is Basis.FISCAL:
            # "FYE FY24": a fiscal year named by its label is that fiscal year, whichever
            # year its label is taken from. REGRESSION: it was read as the year FY24's
            # number ends in, a year early with a start-year label.
            return Spec(Kind.ABS_YEAR, year=year, basis=Basis.FISCAL)
        # "fiscal year ended 2024", "FYE 2024": a year alone names the fiscal year that
        # ends in it -- April 2023 to March 2024 with an April year, whichever label that
        # year carries. A month or a day given says where it ends instead, whatever the
        # configuration: "FY ending June 30, 2024".
        end_month = cfg.fiscal.end_month
        if count == 1:
            label = fiscal_year_of(date(year, end_month, 1), cfg.fiscal)
            return Spec(Kind.ABS_YEAR, year=label, basis=Basis.FISCAL)
        return Spec(Kind.PERIOD_ENDING, unit=unit, count=count, month=end_month, year=year)
    if calendar:
        basis = Basis.CALENDAR  # "calendar year ending June 2024" says which kind it is
    return Spec(Kind.PERIOD_ENDING, unit=unit, count=count, month=month, year=year, basis=basis)


def _p_weekday(text: str, cfg: WranglerConfig) -> Spec | None:
    low = text.strip().lower()
    m = _WEEKDAY_RE.search(low)
    if not m:
        return None
    index = WEEKDAYS[m.group(1)]
    if _PAST_RE.match(low):
        direction = -1
    elif _FUTURE_RE.match(low) or low.endswith(" next"):  # "Monday next", as the British say
        direction = 1
    else:
        direction = 0
    confidence = 1.0 if direction or low != m.group(1) else 0.8
    return Spec(Kind.WEEKDAY, index=index, direction=direction, confidence=confidence)


_WEEK_DIRECTION = {
    "last": -1, "previous": -1, "prior": -1, "this": 0, "next": 1, "following": 1,
    "coming": 1,
}


def _p_weekday_of_week(text: str, cfg: WranglerConfig) -> Spec | None:
    """"Friday last week", "Monday to Friday last week", "Wednesday of next week".

    REGRESSION: only "last week" was read, so "Monday to Friday last week" came back as the
    whole seven days, at full confidence.
    """
    m = re.match(
        rf"\s*({_WEEKDAY_ALT})(?:\s*(?:-|to|through|thru|till|until)\s*({_WEEKDAY_ALT}))?"
        r"\s+(?:of\s+)?(?:the\s+)?(last|previous|prior|this|next|following|coming)\s+week",
        text,
        re.IGNORECASE,
    )
    if not m:
        return None
    first = WEEKDAYS[m.group(1).lower()]
    last = WEEKDAYS[m.group(2).lower()] if m.group(2) else first
    direction = _WEEK_DIRECTION[m.group(3).lower()]
    week = (
        Spec(Kind.THIS_PERIOD, unit=Grain.WEEK)
        if direction == 0
        else Spec(Kind.RELATIVE, count=1, unit=Grain.WEEK, direction=direction,
                  anchor=Anchor.ANCHORED)
    )
    return week.with_(weekday_span=(first, last))
