"""Rules that read a period picked out of another: the nth weekday of a month, a period's
first or last day, week numbers, "the 3rd week of January", "weeks 3-5 of FY25", and
business days.
"""

from __future__ import annotations

import re
from typing import TYPE_CHECKING

from ._rule_parts import (
    _AGO_FUTURE,
    _AGO_WORDS,
    _BARE_YEAR,
    _BASIS_WORD,
    _COUNTS_NOTHING,
    _CY_WORD,
    _DIRWORD,
    _FY_WORD,
    _FY_YEAR,
    _LISTED_ALONE,
    _MARKED_YEAR,
    _MONTH,
    _NUM,
    _REL_YEAR,
    _SEP,
    _TAX_YEAR,
    _UNIT,
    _WEEKDAY_ALT,
    _YEAR_NOT_A_COUNT,
    _YEAR_SUFFIX,
    _direction_of,
    _relative_year_of_suffix,
    _year_from_suffix,
    parse_year_token,
)
from ._rules_periods import _DASHED_YEAR, _NTH, _NTH_OF, _target_spec
from .config import WeekNumbering, WranglerConfig
from .spec import Kind, Spec
from .types import Basis, Grain
from .vocab import (
    BUSINESS_DAY_WORD as _BIZ_WORD,
    BUSINESS_DAYS as _BIZ,
    WEEKDAYS,
    ordinal_to_int,
    word_to_int,
)

if TYPE_CHECKING:
    from ._rule_parts import Parts


def _nth_index(word: str) -> int | None:
    """An ordinal as a signed index. "last" and "final" count back from the end."""
    if word.lower() in ("last", "final"):
        return -1
    return ordinal_to_int(word)


def _nth_target(tail: str, cfg: WranglerConfig) -> Spec | None:
    """The period an nth-of phrase indexes into. The article is ours, not the period's."""
    return _target_spec(re.sub(r"^\s*the\s+", "", tail, flags=re.IGNORECASE), cfg)


def _p_nth_weekday(text: str, cfg: WranglerConfig) -> Spec | None:
    """"third Thursday of November", "last Friday of the month".

    Before this the weekday and the period were separate matches and the period won, so
    "first Monday of March" answered with all 31 days of March -- confidently, since
    nothing was left over for the safety net to notice. "last Friday of the month" was
    worse: the weekday rule read it as the last Friday *before today* and dropped the
    month, giving a date three weeks out.
    """
    m = re.match(
        rf"\s*(?:the\s+)?({_NTH})\s+({_WEEKDAY_ALT})s?\.?{_NTH_OF}(.+)$", text, re.IGNORECASE
    )
    if not m:
        return None
    index = _nth_index(m.group(1))
    # A month holds at most five of any weekday, and a year fifty-three; beyond five this
    # is not a date phrase.
    if index is None or index == 0 or index > 5:
        return None
    target = _nth_target(m.group(3), cfg)
    if target is None:
        return None
    return target.with_(nth_weekday=(index, WEEKDAYS[m.group(2).lower()]))


def _p_edge_day(text: str, cfg: WranglerConfig) -> Spec | None:
    """"the last day of the month", "first day of next quarter".

    "last day" on its own was read as "last 1 day" -- yesterday -- and the period it
    belonged to was discarded, so the answer was not a rounding of the right date but a
    different one entirely.
    """
    m = re.match(
        rf"\s*(?:the\s+)?(first|1st|last|final)\s+({_EDGE_BIZ})?(?:day|date){_NTH_OF}(.+)$",
        text,
        re.IGNORECASE,
    )
    if not m:
        return None
    target = _nth_target(m.group(3), cfg)
    if target is None:
        return None
    # "the last business day of the month" is the close date, and the calendar last day is
    # wrong for it whenever that lands on a weekend.
    return target.with_(
        day_of_period=1 if m.group(1).lower() in ("first", "1st") else -1,
        pick_business_day=m.group(2) is not None,
    )


#: What people write in front of a week number. "cw"/"kw" are the German and Scandinavian
#: abbreviations, which turn up in any supply chain that touches Europe.
_WEEK_WORD = r"(?:calendar\s+week|cal\s+week|week|wk|cw|kw)"
#: The words that say a week is a calendar -- ISO -- week, whatever year follows: "KW3
#: FY25" is ISO week 3 of 2025, never the fiscal year's third. REGRESSION: it was.
_CALENDAR_WEEK = r"(?:calendar\s+week|cal\s+week|cw|kw)"
#: "week 42, 2026" is how a spreadsheet heading reads; the comma is not the
#: period's, so it is allowed here and stripped before the year is read. A tight dash or
#: slash joins the year as it does a quarter's: REGRESSION -- "W11-2024" and "week 11-2024"
#: ran from the week to the end of 2024.
_WEEK_YEAR_SUFFIX = rf"(?:[-/](?:19|20)\d{{2}}(?!\d)|(?:\s*,)?{_YEAR_SUFFIX})"
#: "week 11", "week #11", "week no. 11", "week number 11". REGRESSION: "week number 11 of
#: 2024" was the 11th of January.
_WEEK_NO = r"\s*(?:\.\s*)?(?:(?:#|no\.?|num(?:ber)?\.?)\s*)?"
#: "2024-W11", and the year in front of a week written out: "2024wk11", "2024 week 11".
#: REGRESSION: "2024 week 11" was week 11 of this year, and "2024-wk11" ran from the
#: start of 2024 to the week.
_YEAR_WEEK = r"((?:19|20)\d{2})\s*(?:-\s*)?(?:w|wk|week)\s*(\d{1,2})\b"


def _p_iso_week_compact(text: str, cfg: WranglerConfig) -> Spec | None:
    """"2026-W42", "2026W42" -- the ISO 8601 form, which carries its own year."""
    m = re.match(rf"\s*{_YEAR_WEEK}", text, re.IGNORECASE)
    if not m:
        return None
    kind, week = _week_kind(text, cfg), int(m.group(2))
    return Spec(kind, year=int(m.group(1)), index=week) if _is_week_of(kind, week) else None


#: Forms that say ISO themselves: the standard's own, "2026-W42" and "2026W42", and the
#: German and Scandinavian "KW" and "CW".
_ISO_FORM = re.compile(r"\s*(?:(?:19|20)\d{2}-?w\d|[ck]w(?![a-z]))", re.IGNORECASE)


def _week_kind(text: str, cfg: WranglerConfig) -> Kind:
    """Whether the week ``text`` opens with is counted the ISO way or from 1 January."""
    if cfg.week_numbering is WeekNumbering.ISO or _ISO_FORM.match(text):
        return Kind.ISO_WEEK
    return Kind.NUMBERED_WEEK


def _is_week_of(kind: Kind, week: int) -> bool:
    """Whether some year has a week ``week``. An ISO year stops at 53; counted from 1
    January, a leap year that opens on the last day of a week has a 54th: 31 December 2028,
    in weeks from Sunday."""
    return 1 <= week <= (54 if kind is Kind.NUMBERED_WEEK else 53)


def _p_week_number(text: str, cfg: WranglerConfig) -> Spec | None:
    """"week 42", "wk 42", "CW42", "week 42 2026" -- and "week 3 FY25", a fiscal week.

    A week number is one of the calendar year's, whatever year_basis says, unless the year
    after it is a fiscal one: then it is that year's third week, as "the third week of FY25"
    is. Weeks counted "of" or "in" something -- "week 3 of FY25", "week 3 of January" -- are
    the counted rule's, which comes first.
    """
    m = re.match(rf"\s*({_WEEK_WORD}){_WEEK_NO}(\d{{1,2}})\b(.*)$", text, re.IGNORECASE)
    if not m:
        return None
    week, tail = int(m.group(2)), m.group(3)
    if _SAYS_FISCAL.search(tail) and not _says_calendar_week(m.group(1)):
        target = _fiscal_year_of_tail(tail, cfg) if 1 <= week <= 53 else None
        return None if target is None else target.with_(sub_period=(week, 1, Grain.WEEK))
    of_year = _week_of(tail, cfg, text)
    return of_year.with_(index=week) if _is_week_of(of_year.kind, week) else None


def _says_calendar_week(word: str) -> bool:
    return re.fullmatch(_CALENDAR_WEEK, word.strip(), re.IGNORECASE) is not None


def _week_of(tail: str, cfg: WranglerConfig, text: str) -> Spec:
    """A week, with no number yet, in the year the words after its number name -- written,
    "week 3 2025"; named from this one, "week 3 of next year"; or neither, this year. An ISO
    week, unless ``week_numbering`` and the words that open ``text`` say otherwise.
    REGRESSION: "week 3 of next year" and "week 3 last year" were this year's week 3."""
    year, _ = _year_from_suffix(tail.lstrip(" ,-/"), cfg)
    offset = None
    if year is None:
        rel = _relative_year_of_suffix(tail)
        offset = None if rel is None else rel[0]
    return Spec(_week_kind(text, cfg), year=year, year_offset=offset)


#: A fiscal year said outright: "fiscal", "financial", "FY", "F.Y.", "tax year".
_SAYS_FISCAL = re.compile(
    rf"\b(?:fiscal|financial)\b|\bf\.?y\.?(?![a-z])|\b{_TAX_YEAR}\b", re.IGNORECASE
)
#: The words that make a numbered week or month the fiscal year's: "fiscal week 3", "FY
#: week 3", "tax week 3" -- a tax year's week, as payroll counts them.
_FISCAL_LEAD = r"(?:fiscal|financial|tax|f\.?y\.?)"
#: "fiscal week", "FY week", "financial wk", "tax week": a week counted in a fiscal year.
_FISCAL_WEEK_WORD = rf"{_FISCAL_LEAD}[\s-]*(?:week|wk)"


def _is_year(spec: Spec) -> bool:
    return spec.kind is Kind.ABS_YEAR or spec.unit is Grain.YEAR


def _fiscal_year_of_tail(tail: str, cfg: WranglerConfig) -> Spec | None:
    """The fiscal year a numbered week or month is counted in, from the words after it.

    "FY25" and, after "fiscal week", a plain "2025" are that fiscal year; "the fiscal
    year", "FY" and "last FY" the one in progress and the one before it; nothing at all
    the one in progress, its year unwritten -- so a guess, as "week 3" is. A calendar year
    is no fiscal year to count in, and gives None, as anything not a year does.

    Read off the words, not through year_basis: after "fiscal week" they have said which
    kind of year already.
    """
    rest = re.sub(r"^[\s,/-]*(?:(?:of|in)\s+)?", "", tail, flags=re.IGNORECASE).strip()
    if not rest:
        return Spec(Kind.ABS_YEAR, basis=Basis.FISCAL)
    if re.search(r"\b(?:calendar|c\.?y\.?)(?![a-z])", rest, re.IGNORECASE):
        return None
    target = _nth_target(rest, cfg)
    if target is None or not _is_year(target):
        return None
    return target.with_(basis=Basis.FISCAL)


#: Between the two numbers of a run of weeks: "week 11-12", "weeks 11 to 12".
_WEEK_JOIN = r"\s*(?:-|to|through|thru|till|until)\s*"
#: Between numbers listed: "3, 4 and 5", "3 & 5", "3 or 5".
_LIST_JOIN = r"\s*(?:,\s*(?:and\s+|or\s+|&\s*)?|and\s+|or\s+|&\s*)"
#: Between the two ends of a run: "3-5", "3 to 5".
_SPAN_WORDS = re.compile(r"-|\b(?:to|through|thru|till|until)\b", re.IGNORECASE)
#: The most numbers read as one list, more than the weeks of a year. With no end to it a
#: list of thousands was read through again from each of its numbers.
_MORE = "{0,60}"
_ONE_OR_MORE = "{1,60}"


#: "week 2 - 5 engineers on leave", "week 3 - 5% growth", "week 1 - 12 people joined": after
#: one week and a spaced dash, a number of something, not the week it runs to. Only where
#: the words say so: "week 10 - 12 sales" and "weeks 2 - 5 engineers on leave" are runs.
#: REGRESSION: the first ran to week 5.
_THEN_A_COUNT = (
    r"[ \t]+-[ \t]+\d{1,3}(?:[ \t]*%|[ \t]+(?:people|staff|men|women)\b"
    r"|[ \t]+[a-z]{2,}s[ \t]+(?:on|off|out|away|sick|open|closed|done|due|left|pending|remaining"
    r"|needed|missing|short|free|joined|joining|leaving|shipped|completed|were|are|have)\b)"
)


def _said(unit: str) -> str:
    """The unit said again before a later number, with a fiscal word or without: "week 5",
    "weeks 5", "fiscal week 5" -- "week 3 to fiscal week 5" is one run of fiscal weeks, as
    "fiscal week 3 to week 5" is. REGRESSION: it joined an ISO week to a fiscal one."""
    return rf"(?:{_FISCAL_LEAD}[\s-]*)?{unit}s?{_WEEK_NO}"


def _run(unit: str) -> str:
    """The numbers after a unit word: "3", "s 3-5", " 3 to week 5", "s 3, 4 and 5", " 3
    and week 5". A list needs the unit plural or said again -- "week 3 and 5 people" is
    one week -- and a run joins two."""
    one = rf"{_WEEK_NO}\d{{1,2}}\b"
    said = _said(unit)
    span = rf"{_WEEK_JOIN}(?:{said})?\d{{1,2}}\b"
    return (
        rf"(?:s{one}(?:{span}|(?:{_LIST_JOIN}(?:{said})?\d{{1,2}}\b){_ONE_OR_MORE})?"
        rf"|{one}(?:(?!{_THEN_A_COUNT}){span}|(?:{_LIST_JOIN}{said}\d{{1,2}}\b){_ONE_OR_MORE})?)"
    )


def _list(unit: str, number: str) -> str:
    """A list after a unit said once and not in the plural: " 2 and 3" of "week 2 and 3 of
    FY25". Only where something they are counted in follows, which "week 3 and 5 people"
    has not, and only with a word before the last: "in week 2, 3 of the team" lists nothing.
    REGRESSION: it was week 2 of this year, and "3 of FY25" the 3rd of April."""
    more = rf"(?:{_said(unit)})?{number}\b"
    return rf"{_WEEK_NO}{number}\b(?:\s*,\s*{more}){_MORE}\s*(?:,\s*)?(?:and\s+|or\s+|&\s*){more}"


_WEEK_RUN = _run(r"(?:week|wk)")
_MONTH_RUN = _run(r"(?:month|mth)")
#: The numbers a fiscal year holds: weeks 1 to 53, months 1 to 12.
_WEEK_NUMBER = r"(?:0?[1-9]|[1-4]\d|5[0-3])"
_MONTH_NUMBER = r"(?:0?[1-9]|1[0-2])"
_WEEK_LIST = _list(r"(?:week|wk)", _WEEK_NUMBER)
_MONTH_LIST = _list(r"(?:month|mth)", _MONTH_NUMBER)
#: What such a list may be counted in: a year, a quarter. Not a month, whose days the
#: numbers may be -- "week 2 and 30 of March" -- nor "the 2024 cohort".
_LIST_IN = rf"\s+of\s+(?!(?:the\s+)?{_MONTH}\b|the\s+\d)(?:the\s+)?"


def _whole_run(unit: str, number: str) -> str:
    """The same numbers, where nothing may follow them: never a shorter run than is there.
    Taken one number short, "FY25 weeks 3-5 of Q2" was week 3 of FY25 to the 5th day of Q2,
    and "FY25 weeks 3 and 5 of Q2" week 3 and that day.

    And only numbers a year holds: past them the fiscal year is read alone, as "FY24 M13"
    is. REGRESSION: "FY24 month 13", an ERP's adjustment period, and "FY24 week 0" lost
    FY24 to a refusal."""
    one = rf"{_WEEK_NO}{number}\b"
    said = _said(unit)
    span, any_span = rf"{_WEEK_JOIN}(?:{said})?{number}\b", rf"{_WEEK_JOIN}(?:{said})?\d"
    bare, any_bare = rf"{_LIST_JOIN}(?:{said})?{number}\b", rf"{_LIST_JOIN}(?:{said})?\d"
    again, any_again = rf"{_LIST_JOIN}{said}{number}\b", rf"{_LIST_JOIN}{said}\d"
    return (
        rf"(?:s{one}(?:{span}|(?:{bare}){_ONE_OR_MORE})?(?!{any_span}|{any_bare})"
        rf"|{one}(?:(?!{_THEN_A_COUNT}){span}|(?:{again}){_ONE_OR_MORE})?"
        rf"(?!(?!{_THEN_A_COUNT}){any_span}|{any_again}))"
    )


#: Numbered weeks or months straight after a fiscal year -- "FY25 week 3", "FY24 months
#: 3-5" -- and counted in nothing else: "FY24 week 3 of Q2" is Q2's week, not FY24's.
_FY_WEEKS = (
    rf"\s*(?:(?:fiscal|financial|tax)\s+)?(?:week|wk)"
    rf"{_whole_run('(?:week|wk)', _WEEK_NUMBER)}(?!\s*(?:of|in)\b)"
)
_FY_MONTHS = (
    rf"\s*(?:(?:fiscal|financial|tax)\s+)?(?:month|mth)"
    rf"{_whole_run('(?:month|mth)', _MONTH_NUMBER)}(?!\s*(?:of|in)\b)"
)
#: A fiscal year's month by its number, as reports head a column: "FY24 M3", "FY24-M03",
#: runs "FY24 M3-M5" and "FY24 M3 to 5", lists "FY24 M3 and M5". Only after the fiscal
#: year and only 1 to 12: before one -- "BMW M3 FY24", "500 m3 FY24" -- or past twelve --
#: "FY24 M25 widening" -- it is a model, a measure or a road, and the fiscal year is read
#: alone. Nor cut short: "FY24 M3-M15" is not month 3 with "-M15" left over.
_M_NUMBER = r"(?:0?[1-9]|1[0-2])(?!\w)"
_M_RUN = (
    rf"m{_M_NUMBER}(?:{_WEEK_JOIN}m?{_M_NUMBER}|(?:{_LIST_JOIN}m{_M_NUMBER})+)?"
    rf"(?!{_WEEK_JOIN}m?\d|{_LIST_JOIN}m\d)"
)
#: After the fiscal year, as the month_counted rule takes it: not counted in something
#: else, since "FY24 M3 of Q2" is not FY24's.
_FY_M = rf"\s*(?:-\s*)?{_M_RUN}(?!\s*(?:of|in)\b)"
#: "M3" might be a money-supply measure -- "FY24 M3 growth" -- so it is read a little below
#: certain, as a bare "2024" is.
_M_CONFIDENCE = 0.8
#: What numbered weeks or months are counted in: "of FY25", "in January", "of the fiscal
#: year", "of next quarter".
_COUNTED_IN = r"\s+(?:of|in)\s+(?:the\s+)?"


def _weeks_in(target: Spec) -> int:
    """The most seven-day weeks, counted from its first day, a period can start: five in a
    month, fourteen in a quarter, 27 in a half, 53 in a year -- the last of each cut short
    where the period ends."""
    if _is_year(target):
        return 53
    if target.kind is Kind.ABS_QUARTER or target.unit is Grain.QUARTER:
        return 14
    if target.kind is Kind.ABS_HALF or target.unit is Grain.HALF:
        return 27
    return 5


def _count_limit(unit: Grain, target: Spec) -> tuple[int, str]:
    """How many of ``unit`` the period holds, and what to call it in a refusal. Weeks are
    seven days from its first day, as "the 3rd week of January" counts them."""
    if _is_year(target):
        holder, months = "a year", 12
    elif target.kind is Kind.ABS_QUARTER or target.unit is Grain.QUARTER:
        holder, months = "a quarter", 3
    elif target.kind is Kind.ABS_HALF or target.unit is Grain.HALF:
        holder, months = "a half", 6
    else:
        holder, months = "a month", 0
    return (_weeks_in(target) if unit is Grain.WEEK else months), holder


def _counted_in(
    tail: str, cfg: WranglerConfig, unit: Grain, fiscal: bool, text: str
) -> tuple[Spec | None, Spec | None] | None:
    """What numbered weeks or months are counted in: (period, None), or (None, a week
    with no number yet) for a calendar year's weeks, numbered as ``week_numbering`` and the
    words that open ``text`` say; None when the words name nothing they can be counted in.

    "fiscal week 3 of January" and "week 3 of Q1" are the period's own weeks; "week 3 of
    FY25" and "fiscal week 3 2025" the fiscal year's. "week 3 of 2025", with nothing fiscal
    about it, is the calendar year's -- whatever year_basis says, as week numbers always are.
    """
    rest = re.sub(r"^[\s,/-]*(?:(?:of|in)\s+)?", "", tail, flags=re.IGNORECASE).strip()
    period = _nth_target(rest, cfg) if rest else None
    # A year named by where it ends -- "the year ending March 2025" -- is no calendar year
    # with ISO weeks: it holds its own weeks and months, as a quarter does.
    if period is not None and (not _is_year(period) or period.kind is Kind.PERIOD_ENDING):
        return period, None
    if fiscal:
        target = _fiscal_year_of_tail(tail, cfg)
        return None if target is None else (target, None)
    if period is None:
        return None
    if unit is Grain.MONTH:
        return period, None
    if _SAYS_FISCAL.search(rest):
        target = _fiscal_year_of_tail(tail, cfg)
        return None if target is None else (target, None)
    return None, _week_of(rest, cfg, text)


#: After a fiscal year a list may leave the unit out, "FY25 week 2 and 3", if nothing it
#: could count follows: "FY25 week 2 and 3 people" is one week.
_FY_WEEK_LIST = rf"\s*(?:week|wk){_WEEK_LIST}{_LISTED_ALONE}"
_FY_MONTH_LIST = rf"\s*(?:month|mth){_MONTH_LIST}{_LISTED_ALONE}"
#: "week 2 and 3 of June": a month has five weeks at most, and "the 3rd of June" is how its
#: day is written. "week 2 and 30 of March" is a week and a day.
_MONTH_WEEK_LIST = _list(r"(?:week|wk)", r"[1-5]")


def _p_counted(text: str, cfg: WranglerConfig, unit: Grain) -> Spec | Parts | None:
    """Weeks or months numbered into a period: "fiscal week 3", "week 3 of FY25", "FY25
    weeks 3-5", "month 3 of FY24", "months 3-5 of FY24", "week 3 and week 5 of FY25".

    Each is read exactly as "the 3rd week of FY25" or "the 3rd month of FY24" already was
    -- a fiscal week is seven days counted from the fiscal year's first day -- and a run or
    a list is read whole, every number in the same period. REGRESSION: "fiscal week 3" was
    ISO week 3 of the calendar year, "week 3 of FY25" of calendar 2025, "month 3 of FY24"
    the 3rd *day* of FY24, and "week 3 of January" ISO week 3 beside all of January.

    "FY24 M3" is "month 3 of FY24" too, a little below certain: see _M_CONFIDENCE.
    REGRESSION: it was FY24, M3 left over.
    """
    # A calendar week -- "CW 3", "KW3", "calendar week 3" -- is an ISO week, and is read by
    # week_number whatever follows it.
    word = r"(?:week|wk)" if unit is Grain.WEEK else r"(?:month|mth)"
    run, listed = (
        (_WEEK_RUN, _WEEK_LIST) if unit is Grain.WEEK else (_MONTH_RUN, _MONTH_LIST)
    )
    m = re.match(
        rf"\s*(?:(?P<fy>{_FY_YEAR})\s*(?:(?:fiscal|financial|tax)\s+)?{word}"
        rf"|(?:the\s+)?(?P<fiscal>{_FISCAL_LEAD}[\s-]*)?{word})"
        rf"(?P<run>{listed}|{run})(?P<tail>.*)$",
        text,
        re.IGNORECASE,
    )
    #: The unit said again before a later number, where that number's date starts.
    again_at = rf"{_said(word)}$"
    confidence = 1.0
    if m is None and unit is Grain.MONTH:
        m = re.fullmatch(rf"\s*(?P<fy>{_FY_YEAR})\s*(?:-\s*)?(?P<run>{_M_RUN})\s*", text, re.I)
        again_at, confidence = r"m$", _M_CONFIDENCE
    if not m:
        return None
    fy, tail = m.groupdict().get("fy"), m.groupdict().get("tail") or ""
    # Fiscal when a fiscal word leads, or stands at either end of a run: "week 3 to fiscal
    # week 5" as well as "fiscal week 3 to week 5".
    fiscal = m.groupdict().get("fiscal") is not None or re.search(
        rf"{_FISCAL_LEAD}[\s-]*{word}", m.group("run"), re.IGNORECASE
    ) is not None
    base = m.start("run")
    numbers = [
        (int(n.group()), base + n.start(), base + n.end())
        for n in re.finditer(r"\d{1,2}", m.group("run"))
    ]
    iso: Spec | None = None
    if fy:
        year, basis = parse_year_token(fy, cfg)
        if year is None:
            return None
        period: Spec | None = Spec(Kind.ABS_YEAR, year=year, basis=basis or Basis.FISCAL)
    else:
        counted = _counted_in(tail, cfg, unit, fiscal, text)
        if counted is None:
            if fiscal and re.search(
                r"\b(?:calendar|c\.?y\.?)(?![a-z])", tail, re.IGNORECASE
            ):
                raise ValueError(
                    f"a fiscal {unit.value} is counted in a fiscal year, not a calendar one"
                )
            return None
        period, iso = counted
    # A run has two ends, the first before the last.
    is_run = len(numbers) > 1 and _SPAN_WORDS.search(text[numbers[0][2] : numbers[1][1]])
    if is_run and len(numbers) != 2:
        return None
    if is_run and numbers[0][0] >= numbers[1][0]:
        raise _runs_back(unit, numbers[0][0], numbers[1][0])
    specs = []
    for n, _, _ in numbers:
        if period is None:
            if iso is None or not _is_week_of(iso.kind, n):
                return None
            specs.append(iso.with_(index=n))
            continue
        limit, holder = _count_limit(unit, period)
        if not 1 <= n <= limit:
            if unit is Grain.MONTH and holder == "a year":
                raise ValueError(f"a year has twelve months, and no month {n}")
            raise ValueError(f"{holder} has no {unit.value} {n} in it")
        specs.append(period.with_(sub_period=(n, 1, unit), confidence=confidence))
    return _each_from_its_number(specs, numbers, text, again_at)


def _runs_back(unit: Grain, first: int, last: int) -> ValueError:
    return ValueError(
        f"a run of {unit.value}s goes from the earlier to the later, and "
        f"{first} is not before {last}"
    )


def _each_from_its_number(
    specs: list[Spec], numbers: list[tuple[int, int, int]], text: str, again_at: str
) -> Spec | Parts:
    if len(specs) == 1:
        return specs[0]
    # Each its own date, joined as "weeks 11-12" or "Q1 and Q3" are: the first from the
    # start of the words, the last to their end, the rest the number alone -- with its
    # unit when that is said again, so that only "to" or "and" lies between: "month 3 to
    # month 5" joins as "month 3" to "month 5 of FY24".
    starts = [0]
    for _, lo, _ in numbers[1:]:
        again = re.search(again_at, text[:lo], re.IGNORECASE)
        starts.append(again.start() if again else lo)
    last = len(specs) - 1
    end = len(text.rstrip())
    return [
        (spec, start, end if i == last else hi)
        for i, (spec, start, (_, _, hi)) in enumerate(zip(specs, starts, numbers, strict=True))
    ]


#: Weeks one to five beside the month they are in: "March 2027, week 2", "March weeks 2-3",
#: "week 2, March 2027". After the week the month needs its year: "week 2, March 8" is a day,
#: and "in week 2 March sales fell" is about March, and "the week 5 March 2027" is that of the
#: 5th. REGRESSION: "March 2027, week 2" was the
#: second week of January 2027, at full confidence.
_MONTHS_WEEKS = (
    rf"(?:week|wk)(?:{_MONTH_WEEK_LIST}{_LISTED_ALONE}"
    rf"|{_whole_run('(?:week|wk)', '0?[1-5]')})"
)
#: After the month, with no brackets, only what says "week" once. One that says it again,
#: "week 2 and week 3", is read by itself, and _weeks_beside_months looks at the words
#: around it: "week 2 and fiscal week 3" and "week 2 and week 3 last year" are not both the
#: month's. Nothing at all before a number no month has: "March 2027, week 4 to week 6" is no
#: span of its weeks.
_ONE_WEEK_NO = rf"{_WEEK_NO}0?[1-5]\b"
_PAST_THE_MONTH = r"(?:weeks?\s*|wks?\s*)?(?!0?[1-5]\b)\d"
_NO_FURTHER = rf"(?!{_WEEK_JOIN}(?:\d|{_PAST_THE_MONTH}))"
_WEEKS_SAID_ONCE = (
    rf"(?:week|wk)(?:{_list('(?!)', '[1-5]')}{_LISTED_ALONE}"
    rf"|(?:s{_ONE_WEEK_NO}(?:{_WEEK_JOIN}0?[1-5]\b|(?:{_LIST_JOIN}0?[1-5]\b){_MORE})"
    rf"(?!{_LIST_JOIN}\d){_NO_FURTHER}"
    rf"|{_ONE_WEEK_NO}(?:(?={_THEN_A_COUNT})|(?:{_WEEK_JOIN}0?[1-5]\b)?{_NO_FURTHER}))"
    rf"(?!{_LIST_JOIN}(?:week|wk)s?\s*(?!0?[1-5]\b)\d))"
)
_MONTH_MAYBE_YEAR = rf"{_MONTH}(?:{_DASHED_YEAR}|{_YEAR_SUFFIX})"
_MONTH_THEN_WEEKS = (
    rf"{_MONTH_MAYBE_YEAR}(?:[ \t]*\([ \t]*(?:{_MONTHS_WEEKS}[ \t]*\)"
    # "(week 1 vs week 3)", "(week 1: design, week 2: build)": the first, where another follows.
    r"|(?:week|wk)\s*0?[1-5]\b(?=[^()\n]{1,80}\b(?:week|wk)\s*0?[1-5]\b[^()\n]{0,80}\)))"
    rf"|(?:[ \t]*[,:][ \t]*|[ \t]+-[ \t]+|[ \t]+){_WEEKS_SAID_ONCE}(?!\s*(?:of|in)\b|[:.]\d))"
)
_WEEKS_THEN_MONTH = (
    "".join(
        rf"(?<!\b{word}{gap})"
        for word in ("iso", "fiscal", "financial", "tax", "fy", "cw", "the")
        for gap in (" ", "  ", "-")
    )
    + rf"{_MONTHS_WEEKS}(?:,[ \t]*|[ \t]+){_MONTH}"
    rf"(?:[ \t]+(?:{_MARKED_YEAR}|{_BARE_YEAR}|'\d{{2}})\b|{_DASHED_YEAR})"
    r"(?![-/.]\d)"
)


def _p_month_then_weeks(text: str, cfg: WranglerConfig) -> Spec | Parts | None:
    """"March 2027, week 2", read as "week 2 of March 2027" is."""
    m = re.fullmatch(
        rf"\s*({_MONTH_MAYBE_YEAR})[\s,:(-]+(?:week|wk)(.+)", text, re.IGNORECASE
    )
    period = _nth_target(m.group(1), cfg) if m is not None else None
    if m is None or period is None:
        return None
    base = m.start(2)
    numbers = [
        (int(n.group()), base + n.start(), base + n.end())
        for n in re.finditer(r"\d{1,2}", m.group(2))
    ]
    first, last = numbers[0][0], numbers[-1][0]
    if first >= last and _SPAN_WORDS.search(m.group(2)):
        raise _runs_back(Grain.WEEK, first, last)
    specs = [period.with_(sub_period=(n, 1, Grain.WEEK)) for n, _, _ in numbers]
    return _each_from_its_number(specs, numbers, text, rf"{_said('(?:week|wk)')}$")


#: "the first weekend of March": the first Saturday in it, and the Sunday after.
_WEEKEND_WORD = r"(?:weekend|wknd)s?"


def _p_nth_weekend(text: str, cfg: WranglerConfig) -> Spec | None:
    """REGRESSION: "the first weekend of March" was this weekend, beside all of March."""
    m = re.fullmatch(
        rf"\s*(?:the\s+)?({_NTH})\s+{_WEEKEND_WORD}{_NTH_OF}(.+)", text, re.IGNORECASE
    )
    index = _nth_index(m.group(1)) if m is not None else None
    if m is None or index is None or index == 0 or index > 5:
        return None
    target = _nth_target(m.group(2), cfg)
    return None if target is None else target.with_(nth_weekday=(index, 5), whole_weekend=True)


def _p_week_counted(text: str, cfg: WranglerConfig) -> Spec | Parts | None:
    return _p_counted(text, cfg, Grain.WEEK)


def _p_month_counted(text: str, cfg: WranglerConfig) -> Spec | Parts | None:
    return _p_counted(text, cfg, Grain.MONTH)


def _p_week_span(text: str, cfg: WranglerConfig) -> Parts | None:
    """"week 11-12", "weeks 11 to 12 2024": both ends, each its own, joined as a span.

    REGRESSION: "week 11-12" was week 11 alone, and "weeks 11-12" nothing.
    """
    m = re.match(
        rf"\s*({_WEEK_WORD})s?{_WEEK_NO}(\d{{1,2}}){_WEEK_JOIN}(\d{{1,2}})\b(.*)$",
        text,
        re.IGNORECASE,
    )
    if not m:
        return None
    first, last = int(m.group(2)), int(m.group(3))
    if not 1 <= first < last:
        return None
    if _SAYS_FISCAL.search(m.group(4)) and not _says_calendar_week(m.group(1)):
        # "weeks 3-5 of FY25": fiscal weeks, as "week 3 of FY25" is one.
        target = _fiscal_year_of_tail(m.group(4), cfg) if last <= 53 else None
        if target is None:
            return None
        return [
            (target.with_(sub_period=(first, 1, Grain.WEEK)), 0, m.end(2)),
            (target.with_(sub_period=(last, 1, Grain.WEEK)), m.start(3), len(text.rstrip())),
        ]
    of_year = _week_of(m.group(4), cfg, text)
    if not _is_week_of(of_year.kind, last):
        return None
    return [
        (of_year.with_(index=first), 0, m.end(2)),
        (of_year.with_(index=last), m.start(3), len(text.rstrip())),
    ]


_PAST_FIVE = (
    rf"(?!0?[1-5]\b){_WEEK_NUMBER}\b(?!{_WEEK_JOIN}\d|:\d)"
    r"(?![ \t(,:;-]*(?:in\s+|of\s+)?(?:19|20)\d{2}\b)"
)
_WEEKS_NAMED = (
    rf"{_WEEK_NO}{_WEEK_NUMBER}\b(?:{_LIST_JOIN}{_WEEK_NUMBER}\b){_MORE}"
    rf"\s*(?:,\s*)?(?:and\s+|or\s+|&\s*)"
)
#: Weeks with the word said once: "KW 10 and 12 of 2027", "weeks 10, 11 and 12". With no year,
#: only where the last number counts nothing -- "KW 10 and 12 people" is one week, and so is
#: "week 10 and 12 by the team" -- and is past five: "weeks 2 and 3, March 2027" are March's.
#: Nor beside a year not joined to it, "weeks 10 and 12 (2027)", which are not this year's.
_WEEKS_LISTED = (
    rf"(?:{_WEEK_WORD}s?{_WEEKS_NAMED}{_WEEK_NUMBER}\b(?!{_WEEK_JOIN}\d|:\d)"
    rf"(?:[-/](?:19|20)\d{{2}}(?!\d)|,?[ \t]+(?:{_MARKED_YEAR}|{_YEAR_NOT_A_COUNT})"
    rf"|[ \t]+of[ \t]+(?:the\s+year\s+)?(?:19|20)\d{{2}}\b(?![-/.]\d)"
    rf"|[ \t]+(?:of[ \t]+)?{_REL_YEAR}\b)"
    rf"|{_WEEK_WORD}(?:s{_WEEKS_NAMED}{_PAST_FIVE}{_COUNTS_NOTHING}"
    rf"|{_WEEKS_NAMED}{_PAST_FIVE}{_LISTED_ALONE}))"
)


def _p_week_list(text: str, cfg: WranglerConfig) -> Parts | None:
    """Each week of "KW 10 and 12 of 2027", read as "KW 12 of 2027" is. REGRESSION: it was
    this year's week 10, and all of 2027; "weeks 10 and 12" was nothing."""
    m = re.match(
        rf"({_WEEK_WORD})s?({_WEEK_NO}\d{{1,2}}\b(?:{_LIST_JOIN}\d{{1,2}}\b)+)(.*)$",
        text,
        re.IGNORECASE,
    )
    if m is None:
        return None
    parts: Parts = []
    for n in re.finditer(r"\d{1,2}", m.group(2)):
        spec = _p_week_number(f"{m.group(1)} {n.group()}{m.group(3)}", cfg)
        if spec is None:
            return None
        lo, hi = m.start(2) + n.start(), m.start(2) + n.end()
        parts.append((spec, lo if parts else 0, hi))
    parts[-1] = (parts[-1][0], parts[-1][1], len(text.rstrip()))
    return parts


def _p_week_bare(text: str, cfg: WranglerConfig) -> Spec | None:
    """"W42" with nothing to say it is a week.

    Weak on purpose: an uppercase W and two digits is just as likely to be a part number,
    a room or a bus route, so in balanced mode this needs a cue the way a bare month does.
    """
    # The scanner lowers ASCII text before matching, so the pattern cannot test case --
    # the fragment handed here keeps the original, which is where the check belongs.
    # Same arrangement as the bare COB acronym.
    if not text.lstrip().startswith("W"):
        return None
    m = re.match(r"\s*W\s*(\d{1,2})\b(.*)$", text)
    if not m:
        return None
    week = int(m.group(1))
    of_year = _week_of(m.group(2), cfg, text)
    return of_year.with_(index=week) if _is_week_of(of_year.kind, week) else None


#: The business-day words before "day" in "the last business day of": "business day",
#: "working day", "workday", "biz day", "bus. day".
_EDGE_BIZ = rf"(?:{_BIZ_WORD}|bus\.)[\s-]*"


def _p_business_relative(text: str, cfg: WranglerConfig) -> Spec | None:
    """"last 10 business days", "next business day"."""
    m = re.match(rf"\s*({_DIRWORD})\s+(?:({_NUM})\s+)?{_BIZ}\b", text, re.IGNORECASE)
    if not m:
        return None
    count = word_to_int(m.group(2)) if m.group(2) else 1
    if count is None:
        return None
    return Spec(
        Kind.RELATIVE, count=count, unit=Grain.DAY,
        direction=_direction_of(m.group(1)), business=True,
    )


def _p_business_ago(text: str, cfg: WranglerConfig) -> Spec | None:
    """"5 business days ago", "3 working days from now", "in 2 business days"."""
    m = re.match(rf"\s*in\s+({_NUM})\s+{_BIZ}\b", text, re.IGNORECASE)
    if m:
        count, direction = word_to_int(m.group(1)), 1
    else:
        m = re.match(
            rf"\s*({_NUM})\s+{_BIZ}\s+(from\s+(?:now|today)|{_AGO_WORDS})\b",
            text, re.IGNORECASE,
        )
        if not m:
            return None
        tail = m.group(2).lower()
        direction = 1 if tail.startswith("from") or tail in _AGO_FUTURE else -1
        count = word_to_int(m.group(1))
    if count is None:
        return None
    return Spec(Kind.AGO, count=count, unit=Grain.DAY, direction=direction, business=True)


#: Units finer than a day, and how many of them: "last 3 hours", "half an hour ago".
_SUB_DAY = r"(?:hours?|hrs?|minutes?|mins?|seconds?|secs?)"
_SUB_DAY_COUNT = rf"(?:{_NUM}|an?|half\s+an?|a\s+few|few|several|(?:a\s+)?couple\s+of)"
#: What makes a number a quantity, not a year, when it follows: "12 months", "90 days", "24
#: hours", "15 percent", "15%".
_QUANTITY = (
    rf"\s*(?:%|(?:{_UNIT}|{_SUB_DAY}|percent|per\s*cent|pct|bps|basis\s+points?|times)\b)"
)
#: The direction a period's edge is named from: "last FYE", "next quarter end", "this month
#: end".
_EDGE_DIR = rf"(?:(?:the\s+)?(?:{_DIRWORD}|this|current)\s+)?"
#: A year's end after the year: "2024 year end", "2024 fiscal year close", "FY24 FYE".
_YEAR_END_AFTER = (
    rf"\s+(?:(?:(?:{_BASIS_WORD}\s+)?year|{_FY_WORD}|{_CY_WORD})[\s-]+(?:end(?:ing|ed)?|close)"
    rf"|f\.?y\.?e)\b"
)
#: Not straight after a basis word, whose own form reads the unit: "fiscal year end 6/30"
#: is not the calendar year's end with "fiscal" dropped. REGRESSION: it was.
_NO_BASIS_BEFORE = "".join(
    rf"(?<!{word}{sep})" for word in ("fiscal", "financial", "calendar", "tax") for sep in " -"
)


def _p_sub_day(text: str, cfg: WranglerConfig) -> Spec | None:
    """"last 3 hours", "in 30 minutes", "2 hours ago" -- read only to say why not.

    The library answers in whole days, so a period of hours is not resolved. It used to
    vanish without a word, which looks exactly like text that holds no date; reading it
    to decline gives the caller the reason instead.
    """
    raise ValueError(
        "shorter than a day: date-wrangler answers in whole days, not hours, minutes or "
        "seconds, so this is not resolved"
    )


#: A single day in the forms people write after "the week of".
_ONE_DAY = (
    r"(?:\d{4}-\d{1,2}-\d{1,2}"
    r"|\d{1,2}[/.]\d{1,2}[/.]\d{2,4}"
    rf"|\d{{1,2}}(?:st|nd|rd|th)?\s+(?:of\s+)?{_MONTH}(?:,?\s+\d{{4}})?"
    rf"|{_MONTH}\s+\d{{1,2}}(?:st|nd|rd|th)?(?!\d)(?:,?\s*\d{{4}})?"
    r"|\d{1,2}(?:st|nd|rd|th)(?!\s*\w))"  # "the week of the 5th": a day of this month
)
_ONE_MONTH = rf"{_MONTH}(?:\s+(?:of\s+)?(?:{_FY_WORD}{_SEP}'?\d{{2,4}}|\d{{4}}))?"
_WITHIN_HEAD = re.compile(
    r"\s*(?:the\s+)?(?:(?P<unit>week|wk|month|mth|quarter|half|year)\s+of"
    r"|(?P<from>(?:week|wk)\s+(?:commencing|beginning|starting)|w/c|w\.c\.?|wc))\s+(?:the\s+)?"
    rf"(?:{_WEEKDAY_ALT},?\s+)?",  # "week commencing Monday 5 October"
    re.IGNORECASE,
)
