"""The steps :func:`.wrangler.parse` takes after scanning: years shared and moved back, the
day each relative period counts from, one match or a span resolved into ranges, and the
diagnostics and confidence that go with them.
"""

from __future__ import annotations

import re
from dataclasses import replace
from datetime import date, timedelta

from ._connectors import (
    _ARTICLE,
    _COMPARISON_LEAD,
    _ENDS_IN_LAST_TO_DATE,
    _ENDS_IN_MONTH_TO_DATE,
    _ENDS_IN_WEEKDAY,
    _GAP_WORDS,
    _NTH_LEAD,
    _NTH_TAIL,
    _ORDINAL_THEN,
    _QUALIFIER_AFTER,
    _QUALIFIER_BEFORE,
    _RANGE_LEAD,
    _SPLIT_YEAR_TAIL,
    _THEN_A_MONTH,
    _THEN_A_YEAR,
    _UNIT_OF,
    _WEEKDAY_THEN_WEEK,
    _WEEKS_ON,
    Diagnostic,
    _Raw,
)
from ._linking import _apply_modifier, _unify, names_another_year
from ._qualifiers import REACH, shares_its_lead, unread_beside
from ._rules_dates import _TD_A_FIGURE, _TD_DAY_ENDS
from .config import WranglerConfig
from .normalize import Normalized
from .resolve import (
    UnresolvableSpec,
    _apply_mod,
    default_year_for,
    resolve,
    to_date_ending,
)
from .spec import Kind, Spec
from .types import DateMatch, DateRange, Grain, grain_rank
from .vocab import (
    MONTH_NAMES,
    WEEKDAY_DISPLAY,
    WEEKDAY_NAMES,
    alt,
)

#: The link before a match, as the caller sees it. "and" and a comma both list.
_JOINED_BY = {"and": "list", "list": "list", "compare": "compare", "range": "range"}

#: A relative period that counts from whatever was just named: "the previous month", "the
#: same quarter last year", "prior year", "the year before".
_COUNTS_FROM_NAMED = re.compile(
    r"^(?:the\s+)?(?:previous|prior|preceding|same)\b"
    r"|^(?:the\s+)?(?:day|week|fortnight|month|quarter|half|year)\s+(?:before|after)\b",
    re.IGNORECASE,
)


#: "vs LY", "against PY": the finance shorthand for the same period last year. Read only
#: straight after a comparison word -- on its own "PY" is as likely a file extension.
_SHORT_YEAR_BACK = re.compile(
    rf"\s*{_GAP_WORDS}(?:vs\.?|v/s|versus|against|compared\s+(?:to|with)|as\s+against"
    r"|(with|to|and))\s+(ly|py)\b",
    re.IGNORECASE,
)


_A_YEAR_BEFORE = re.compile(r"\b(?:19|20)\d{2}[\s-]{1,3}$")
_LY_OR_PY = re.compile(r"\b[LlPp][Yy]\b")


def _short_years_back(raws: list[_Raw], text: str) -> list[_Raw]:
    """Add "LY" and "PY" where a comparison ends in one: "Q1 2024 vs LY", "Q1 FY25 claims
    vs PY", "compare Q1 2024 with LY".

    REGRESSION: neither was read, so the comparison had one side.
    """
    if ("y" not in text and "Y" not in text) or _LY_OR_PY.search(text) is None:
        return raws
    out: list[_Raw] = []
    for i, raw in enumerate(raws):
        out.append(raw)
        m = _SHORT_YEAR_BACK.match(text, raw.end)
        if m is None or (i + 1 < len(raws) and m.end() > raws[i + 1].start):
            continue
        # "with", "to" and "and" compare only after a word that says so, as between dates.
        if m.group(1) and not _COMPARISON_LEAD.search(text[max(0, raw.start - 40) : raw.start]):
            continue
        out.append(_Raw("same_period", Spec(Kind.THIS_PERIOD, year_offset=-1), *m.span(2)))
    return out


def _is_same_period(spec: Spec) -> bool:
    """"the same period last year", "LY": a period with no unit of its own."""
    return spec.kind is Kind.THIS_PERIOD and spec.unit is None


#: "a year earlier", "3 months before": a count back from whatever was just named.
_EARLIER = re.compile(r"\b(?:earlier|before|prior)\s*$", re.IGNORECASE)


def _periods_moved_back(raws: list[_Raw], links: list[str | None], text: str) -> set[int]:
    """Make a period named only as another moved back into that period, moved back.

    "Q1 2024 vs the same period last year" is Q1 2023, "YTD vs LY" last year's year to
    date, "March 2024 vs a year earlier" March 2023 and "vs 3 months earlier" December
    2023. REGRESSION: "the same period last year" was all of last year, and "a year
    earlier" the year before today -- each a period nobody compared with. Returns where
    that was done; the spec there is now its partner's, moved.
    """
    out: set[int] = set()
    for k, link in enumerate(links):
        if link is None or link == "range":
            continue
        a, b = raws[k], raws[k + 1]
        if b.rule == "same_period" and _is_same_period(b.spec):
            years = b.spec.year_offset or -1
            b.spec = a.spec.with_(year_offset=(a.spec.year_offset or 0) + years)
            out.add(k + 1)
        elif (
            b.rule == "ago"
            and (unit := b.spec.unit) is not None
            and (count := b.spec.count)
            and a.spec.shift is None
            and _EARLIER.search(text[b.start : b.end])
        ):
            if unit is Grain.YEAR:
                b.spec = a.spec.with_(year_offset=(a.spec.year_offset or 0) - count)
            else:
                b.spec = a.spec.with_(shift=(-count, unit))
            out.add(k + 1)
    return out


def _anchors(
    raws: list[_Raw],
    links: list[str | None],
    text: str,
    day: date,
    cfg: WranglerConfig,
    moved_back: set[int],
) -> dict[int, date]:
    """The day each relative period counts from, when it is not today.

    "March 2024 compared to the previous month" is February 2024, not the month before
    today; "2024 vs prior year" is 2023. REGRESSION: both counted from today, so the
    comparison was against a period nobody named. A period already moved back from its
    partner (:func:`_periods_moved_back`) is its partner's, and counts from where it does.
    """
    out: dict[int, date] = {}
    for k, link in enumerate(links):
        if link is None or link == "range" or k + 1 in moved_back:
            continue
        a, b = raws[k], raws[k + 1]
        if a.spec.is_relative or not b.spec.is_relative:
            continue
        if not _COUNTS_FROM_NAMED.match(text[b.start : b.end]):
            continue
        try:
            start = _start_beside(raws, links, k, day, cfg)
        except UnresolvableSpec:
            continue
        if start is not None:
            out[k + 1] = start
    return out


def _start_beside(
    raws: list[_Raw], links: list[str | None], k: int, day: date, cfg: WranglerConfig
) -> date | None:
    """Where the period at ``k`` starts, for the one that counts from it. The March of "2024
    MTD to March vs the month before" is 2024's."""
    if k and links[k - 1] == "range":
        ends = to_date_ending(*_unify(raws[k - 1].spec, raws[k].spec), day, cfg)
        if ends is not None:
            return ends[1].start
    return resolve(raws[k].spec, day, cfg).start


def _number_groups(
    matches: list[DateMatch], groups: list[tuple[int, str | None]]
) -> list[DateMatch]:
    """Give each match its group, numbered 0, 1, 2... in the order they appear.

    Inside :func:`parse` a group is known by the index of its first scanned fragment, which
    counts fragments that never became a match. The caller should not see that. Most text
    holds one date, already in group 0, so most matches are returned as they are.
    """
    number: dict[int, int] = {}
    out: list[DateMatch] = []
    for m, (run, joined) in zip(matches, groups, strict=True):
        n = number.setdefault(run, len(number))
        out.append(m if n == 0 and joined is None else replace(m, group=n, joined_by=joined))
    return out
#: Matches that can describe a noun -- "the March figures", "the Q1 numbers", "the 15 March
#: meeting" -- and so leave "the" to the noun. An ordinal is not one: "the 15th of March".
_DESCRIBES = re.compile(
    rf"(?:{alt(MONTH_NAMES)}|{alt(WEEKDAY_NAMES)}|today|yesterday|tomorrow)\b"
    r"|'|\d(?!\d*(?:st|nd|rd|th)\b)|[qh]\s*\d|[fc]\.?y\.?\s*'?\d",
    re.IGNORECASE,
)


#: Between a to-date and the month or day it ends at, written straight after it on the same
#: line: "FYTD March", "YTD 15 March", "YTD as of 15 March 2024".
_TO_DATE_END = re.compile(
    r"[^\S\r\n]+(as\s+(?:of|at|on)[^\S\r\n]+|end(?:ing|ed)[^\S\r\n]+)?", re.IGNORECASE
)
_A_DAY_LED = re.compile(rf"(?!{_TD_A_FIGURE})", re.IGNORECASE)
_A_DAY_ENDS = re.compile(rf"(?!{_TD_A_FIGURE}){_TD_DAY_ENDS}", re.IGNORECASE)


def _to_dates_with_an_end(
    raws: list[_Raw], links: list[str | None], text: str, day: date, cfg: WranglerConfig
) -> None:
    """Join a to-date to the month or day written straight after it, as "to" and "through"
    join them. Only where that is an end it can have: "last MTD March" and "MTD March next
    year" stay two. REGRESSION: "FYTD March" lost the March, and "YTD 15 March" was the
    year to date and a day.
    """
    for k, link in enumerate(links):
        a, b = raws[k], raws[k + 1]
        if (
            link is not None
            or a.spec.kind is not Kind.TO_DATE
            or b.spec.kind not in (Kind.ABS_MONTH, Kind.ABS_DAY)
            or b.spec.day_span is not None
        ):
            continue
        gap = _TO_DATE_END.fullmatch(text, a.end, b.start)
        # "MTD 1 March to 15 March" is a span beside an MTD, not where the MTD ends.
        if gap is None or "range" in links[max(0, k - 1) : k + 2]:
            continue
        if b.spec.kind is Kind.ABS_DAY and text[b.start].isalpha() and b.spec.year is None:
            # "FYTD March 12 deals": the 12 is not a day of March, or may not be.
            stands = (_A_DAY_LED if gap.group(1) else _A_DAY_ENDS).match(text, b.end)
            if stands is None:
                continue
        elif text[b.start : b.end] == "may" and _A_DAY_ENDS.match(text, b.end) is None:
            continue  # "sales MTD may differ"
        elif b.spec.year is None and _A_YEAR_BEFORE.search(text, max(0, a.start - 8), a.start):
            continue  # "2024 MTD May orders": a year no rule took, so which May is not known
        if to_date_ending(*_unify(a.spec, b.spec), day, cfg) is not None:
            links[k] = "range"


def _take_article(matches: list[DateMatch], text: str) -> list[DateMatch]:
    """Give "the" to the phrase it belongs to: "the year 2013", "the last quarter".

    It was left outside the match, so replacing the phrase kept it and wrote "sales for the
    January 2013 to December 2013". "the 1990s" always took its "the". A match that can
    describe a noun -- "the March figures" -- leaves it alone, since there the article is
    the noun's: "the March 2026 figures" is the right rewrite.
    """
    out: list[DateMatch] = []
    floor = 0
    for m in matches:
        lo, hi = m.span
        start = max(floor, lo - 12)
        # Most matches have no "the" in front; a substring test turns them away cheaply.
        if "the" not in text[start:lo].lower():
            out.append(m)
            floor = hi
            continue
        article = _ARTICLE.search(text, start, lo)
        if article is not None and not _DESCRIBES.match(m.text):
            m = replace(m, text=text[article.start() : hi], span=(article.start(), hi))
        out.append(m)
        floor = m.span[1]
    return out


def _diagnostics_to_original(
    diags: list[Diagnostic] | None, mark: int, norm: Normalized
) -> None:
    """Re-point the diagnostics added since ``mark`` at the caller's string.

    They are found in the normalised text, where "¼" is three characters, so a span taken
    there can run past the end of what the caller passed. Matches are mapped in
    :func:`_emit`; this does the same for everything that did not become one.
    """
    if diags is None:
        return
    for k in range(mark, len(diags)):
        d = diags[k]
        lo, hi = norm.to_original(*d.span)
        diags[k] = replace(d, text=norm.original[lo:hi], span=(lo, hi))


def _flag_unread_qualifiers(
    matches: list[DateMatch],
    body: str,
    norm: Normalized,
    diags: list[Diagnostic] | None,
) -> list[DateMatch]:
    """Lower confidence where a meaning-changing word next to a match went unread.

    The rules cover the combinations people actually write, but not every one. When a
    qualifier is left over the honest answer is "I read part of this", not a confident
    range -- so the match survives with reduced confidence and, if the caller asked for
    diagnostics, an explanation naming the words that were dropped.
    """
    if not matches:
        return matches
    spans = [m.span for m in matches]
    out: list[DateMatch] = []
    lead = ""
    shared = shares_its_lead(
        [
            norm.original[prev:lo]
            for prev, (lo, _) in zip([0, *(end for _, end in spans)], spans, strict=False)
        ],
        norm.original,
        [end for _, end in spans],
    )
    for idx, m in enumerate(matches):
        lo, hi = m.span
        said = norm.original[lo:hi]
        after = norm.original[hi : hi + 24]
        prev_end = spans[idx - 1][1] if idx else 0
        before = norm.original[max(prev_end, lo - 24) : lo]
        dropped = _QUALIFIER_AFTER.match(after) or _QUALIFIER_BEFORE.search(before)
        if dropped is None and norm.original[hi - 4 : hi].isdigit():
            # "Q3 2024-25": the second year of a split year, left behind.
            dropped = _SPLIT_YEAR_TAIL.match(after)
        # In each of these the words beside the match are looked at first: most often there
        # are none, and they are read much sooner than the match is.
        if dropped is None:
            tail = _NTH_TAIL.match(after)
            dropped = tail if tail is not None and _NTH_LEAD.match(said) else None
        if dropped is None:
            weeks = _WEEKDAY_THEN_WEEK.match(after) or _WEEKS_ON.search(before)
            dropped = weeks if weeks is not None and _ENDS_IN_WEEKDAY.search(said) else None
        if dropped is None:
            read_next = idx + 1 < len(spans) and spans[idx + 1][0] < hi + 24
            month = None if read_next else _THEN_A_MONTH.match(after)
            dropped = month if month is not None and _ENDS_IN_LAST_TO_DATE.match(said) else None
        year = _THEN_A_YEAR.match(after) if dropped is None else None
        if year is not None and _ENDS_IN_MONTH_TO_DATE.search(said):
            dropped = year
            # Unless the number opens a date of its own: "March YTD 2024 Q1". The year read
            # by itself is still one that may be this month's.
            if idx + 1 < len(spans):
                opens, ends = spans[idx + 1]
                if opens < hi + year.end() < ends:
                    dropped = None
        if dropped is None and said.lower().startswith("last "):
            dropped = _ORDINAL_THEN.search(before)
        if dropped is None:
            # "the quarter of <something not read as a month>": a bigger period that holds
            # the date. "the month of March" is March, so only a coarser unit counts.
            ends_in = before.rstrip().lower()
            unit = _UNIT_OF.search(before) if ends_in.endswith(("of", "the", "ing")) else None
            if unit is not None and grain_rank(Grain(unit.group(1).lower())) > grain_rank(
                m.range.grain
            ):
                dropped = unit
        between = norm.original[prev_end:lo]
        if not shared[idx]:
            lead = between[-REACH:]
        words = dropped.group(0).strip() if dropped is not None else None
        if words is None:
            words = unread_beside(
                said,
                between[-REACH:],
                norm.original[hi : hi + REACH],
                lead=lead,
                day_before=matches[idx - 1].text if idx and not between.strip() else None,
                then_a_date=idx + 1 < len(spans)
                and not norm.original[hi : spans[idx + 1][0]].strip(),
            )
        if words is None:
            out.append(m)
            continue
        if diags is not None:
            diags.append(
                Diagnostic(
                    norm.original[lo:hi],
                    m.span,
                    "partial",
                    f"read {norm.original[lo:hi]!r} but not {words!r}, "
                    "which changes the period",
                )
            )
        out.append(replace(m, confidence=min(m.confidence, 0.5)))
    return out


def _emit(
    r: DateRange,
    start: int,
    end: int,
    norm: Normalized,
    confidence: float,
    endpoints: tuple[DateRange, DateRange] | None = None,
) -> DateMatch:
    lo, hi = norm.to_original(start, end)
    return DateMatch(
        range=r, text=norm.original[lo:hi], span=(lo, hi), confidence=confidence,
        endpoints=endpoints,
    )


def _day_span_ends(spec: Spec, r: DateRange) -> tuple[DateRange, DateRange] | None:
    """The first and last day of "1-15 March", read as one fragment rather than two."""
    if spec.day_span is None or spec.mod is not None or r.start is None or r.end is None:
        return None
    last = r.end - timedelta(days=1)
    return (
        DateRange(r.start, r.start + timedelta(days=1), Grain.DAY, r.basis),
        DateRange(last, r.end, Grain.DAY, r.basis),
    )


def _usable(r: DateRange) -> bool:
    """Whether a resolved range is worth handing back.

    A zero-width range is not an answer. ``clamp`` may legitimately produce one, but we
    must never invent one: it reads as a valid result and quietly matches no rows.
    """
    return not r.is_empty


def _single(
    raw: _Raw,
    day: date,
    cfg: WranglerConfig,
    body: str,
    norm: Normalized,
    diags: list[Diagnostic] | None,
    floor: int = 0,
) -> DateMatch | None:
    raw = _apply_modifier(raw, body, floor)
    try:
        r = resolve(raw.spec, day, cfg)
    except UnresolvableSpec as exc:
        if diags is not None:
            diags.append(
                Diagnostic(body[raw.start : raw.end], (raw.start, raw.end), raw.rule, str(exc))
            )
        return None
    if not _usable(r):
        if diags is not None:
            diags.append(
                Diagnostic(
                    body[raw.start : raw.end], (raw.start, raw.end), raw.rule,
                    "resolved to an empty period",
                )
            )
        return None
    confidence = raw.spec.confidence
    if _year_guessed(raw.spec, day, cfg):
        confidence = min(confidence, YEAR_GUESSED)
    doubt = _weekday_clash(raw.spec, r) or _shift_doubt(raw, r) or _part_of_day(raw, body)
    if doubt is not None:
        confidence = min(confidence, 0.5)
        if diags is not None:
            span = (raw.start, raw.end)
            diags.append(Diagnostic(body[raw.start : raw.end], span, raw.rule, doubt))
    return _emit(r, raw.start, raw.end, norm, confidence, _day_span_ends(raw.spec, r))


#: The confidence of a period whose year was not written, and was taken from today:
#: "September", "Q1", "15 March". The period is certain; the year is a guess.
YEAR_GUESSED = 0.7


def _year_guessed(spec: Spec, day: date, cfg: WranglerConfig) -> bool:
    """Whether resolving ``spec`` takes its year from today because none was written.

    "last March" and "Q1 last year" say which year, relative to today; "Q3 to date" says it
    is the current one. "September" does not say at all.
    """
    return (
        spec.year is None
        and spec.year_offset is None
        and not spec.through_today
        and default_year_for(spec, day, cfg) is not None
    )


def _weekday_clash(spec: Spec, r: DateRange) -> str | None:
    """"Monday, 15 March 2024" -- when the weekday written is not the date's."""
    if spec.weekday is None or r.start is None or r.days != 1:
        return None
    actual = r.start.weekday()
    if actual == spec.weekday:
        return None
    return (
        f"{r.start:%d %B %Y} is a {WEEKDAY_DISPLAY[actual]}, not a "
        f"{WEEKDAY_DISPLAY[spec.weekday]}, so one of the two is wrong"
    )


def _shift_doubt(raw: _Raw, r: DateRange) -> str | None:
    """A count from a date that may not mean what it is read as."""
    if raw.spec.shift is None:
        return None
    unit = raw.spec.shift[1]
    if raw.rule == "shift_the" and grain_rank(unit) > grain_rank(r.grain):
        # "the week before 15 March": the 8th, or the whole week before it?
        return (
            f"read as the {r.grain.value} a {unit.value} away; it may mean the whole "
            f"{unit.value} before or after instead"
        )
    if raw.rule == "shift" and grain_rank(unit) < grain_rank(r.grain):
        return f"moved a {r.grain.value} by {unit.value}s, which does not land on whole ones"
    return None


def _part_of_day(raw: _Raw, body: str) -> str | None:
    text = body[raw.start : raw.end]
    if raw.rule == "within_of":
        return (
            f"read {text!r} as the date alone: the window may run either side of it, or "
            "only after it"
        )
    if raw.rule == "last_days" and raw.spec.count != 1:
        return f"read {text!r} as all the days from the first of them to the last"
    if raw.rule != "part_of_day":
        return None
    return f"read {text!r} as today: date-wrangler answers in whole days"


def _so_far(
    to_date: DateRange, month: DateRange, day: date
) -> tuple[DateRange, DateRange]:
    """"MTD June", in June, is June so far: the month it names is the one it is in."""
    if day not in month:
        return to_date, month
    end = day + timedelta(days=1)
    return replace(to_date, end=end), replace(month, end=end)


#: How many days on a week of the next year may end a span after a dash.
_FARTHEST_WEEK = 183
_WEEKS = (Kind.ISO_WEEK, Kind.NUMBERED_WEEK)


def _is_a_far_week(a: Spec, b: Spec, gap: str, days: int) -> bool:
    """Whether the dash in "1 March 2027 - week 1 kickoff" only sets the words apart: not in
    "November 2027 - week 3", "week 30 - week 4" or "1 March 2027 to week 1". REGRESSION:
    the first ran to January 2028."""
    return (
        b.kind in _WEEKS
        and a.kind not in _WEEKS
        and days > _FARTHEST_WEEK
        and gap.strip() in ("-", "\u2013", "\u2014")
    )


def _no_such_end(a: Spec, b: Spec) -> bool:
    """Whether ``b`` may not move a year to make a span: "last MTD to March", asked in June,
    is not last month to a March to come. "last QTD to May" runs forward as it stands."""
    return (
        a.kind is Kind.TO_DATE
        and a.unit is not Grain.YEAR
        and (a.direction < 0 or a.year is not None or a.year_offset is not None)
        and b.kind in (Kind.ABS_MONTH, Kind.ABS_DAY)
        and b.year in (None, a.year)
    )


def _latest_begun(
    a: Spec, b: Spec, ra: DateRange, rb: DateRange, day: date, cfg: WranglerConfig
) -> DateRange | None:
    """The start of a span that names no year, a year back, where the start in the year in
    progress is still to come: ``ra`` and ``rb`` are its two ends there, out of order.
    None where a year is said, an end counts from today, or the span has begun -- or where
    a weekday written with a day says it is another year: "Monday 16 November to 10
    January", asked in June 2026, is the November to come, whose 16th is a Monday."""
    if a.is_relative or b.is_relative or ra.start is None or ra.start <= day:
        return None
    if names_another_year(a) or names_another_year(b):
        return None
    back = _a_year_back(a, day, cfg)
    if back is None or back.start is None or rb.end is None or back.start >= rb.end:
        return None
    if _weekday_clash(a, back) is not None or _weekday_clash(b, rb) is not None:
        return None
    return back


def _a_year_back(spec: Spec, day: date, cfg: WranglerConfig) -> DateRange | None:
    """``spec`` a year before the one it would be read in, if there is such a day."""
    base = spec.year if spec.year is not None else default_year_for(spec, day, cfg)
    if base is None:
        return None
    try:
        return resolve(spec.with_(year=base - 1), day, cfg)
    except UnresolvableSpec:
        return None


def _merge(
    chain: list[_Raw],
    day: date,
    cfg: WranglerConfig,
    body: str,
    norm: Normalized,
    diags: list[Diagnostic] | None,
    floor: int = 0,
) -> DateMatch | None:
    """Resolve a span of joined periods as one range: "Q1 to Q3", "from March to June",
    "between March and June". It runs from the start of the first to the end of the last,
    wrapping a year if they invert.

    A list -- "Q1 and Q3" -- never gets here: "and" without "between" links its periods
    as a list, and each comes back on its own (see :func:`_link_kinds`).
    """
    a, b = chain[0], chain[-1]
    start = a.start
    window = max(floor, a.start - 12)
    lead = _RANGE_LEAD.search(body[window : a.start])
    if lead:
        start = window + lead.start()

    sa, sb = _unify(a.spec, b.spec, year_first=a.rule == "year_first")
    try:
        ends = to_date_ending(sa, sb, day, cfg) if len(chain) == 2 else None
        beside = _TO_DATE_END.fullmatch(body, a.end, b.start) if ends is not None else None
        if ends and beside and not beside.group(1) and b.spec.kind is Kind.ABS_MONTH:
            ends = _so_far(*ends, day)
        ra, rb = ends or (resolve(sa, day, cfg), resolve(sb, day, cfg))
    except UnresolvableSpec as exc:
        if diags is not None:
            diags.append(Diagnostic(body[a.start : b.end], (a.start, b.end), "range", str(exc)))
        return None

    begun: DateRange | None = None
    either_year = went_back = False
    # The far end must finish strictly after the near end begins. Testing only for
    # "ends before it starts" misses adjacency: in "Q2 to Q1" the end of Q1 is exactly
    # the start of Q2, giving an empty range that quietly matches no rows.
    if ra.start is not None and rb.end is not None and rb.end <= ra.start:
        # Which end to shift depends on which one the writer pinned. "Q4 2024 to Q1"
        # means the Q1 after it; "from H2 to H1 2025" means the H2 before it. Only an
        # inferred year may move, so "Mar 2024 to Jan 2024" stays rejected.
        #
        # The year comes from the unified spec: default_year_for() returns None once
        # _unify has supplied one, and a fiscal label cannot be read off the dates.
        #
        # An end counted from today -- "last month", "today", "Friday" -- has no year to
        # move, so the start moves instead: "15 March to last month" began last March.
        # REGRESSION: such an end stopped the search, which mattered once a month with no
        # year took the fiscal year in progress, and so could fall after last month.
        #
        # With no year on either, it is the latest one begun: "November to January", asked in
        # June 2026, began in November 2025. REGRESSION: the end always moved on, so "15
        # March to 20 April" on an April year, asked in December, was next spring's.
        near, far = ra.start, rb.end
        # "November to January last year" is the one that ended last year, as with a year
        # written. It may be the one that began then; "last year's November" says so.
        either_year = sb.year_offset is not None and a.rule != "year_first"
        if ends is None and a.rule != "year_first":
            begun = _latest_begun(sa, sb, ra, rb, day, cfg)
            ra = begun or ra
            went_back = begun is not None
        b_year = None
        if begun is None and not names_another_year(b.spec) and not _no_such_end(sa, sb):
            b_year = sb.year if sb.year is not None else default_year_for(sb, day, cfg)
        if b_year is not None:
            try:
                retried = resolve(sb.with_(year=b_year + 1), day, cfg)
            except UnresolvableSpec:
                retried = None
            if retried is not None and retried.end is not None and retried.end > near:
                if _is_a_far_week(sa, sb, body[a.end : b.start], (retried.end - near).days):
                    return None  # two dates, and nothing wrong with either
                rb = retried
        elif begun is None and not names_another_year(a.spec) and not _no_such_end(sa, sb):
            retried = _a_year_back(sa, day, cfg)
            if retried is not None and retried.start is not None and far > retried.start:
                ra, went_back = retried, True
        if ra.start is not None and rb.end is not None and rb.end <= ra.start:
            if diags is not None:
                diags.append(
                    Diagnostic(
                        body[a.start : b.end],
                        (a.start, b.end),
                        "range",
                        "range does not end after it starts",
                    )
                )
            return None

    # "1Q to yesterday to 2000": a middle that falls outside the two ends does not run
    # forward, so the chain is not one span. REGRESSION: the middle was never looked at,
    # and the span ran from Q1 to 2000 over a "yesterday" that came before both.
    for mid in chain[1:-1]:
        sm = _unify(mid.spec, sb)[0]
        try:
            rm = resolve(sm, day, cfg)
        except UnresolvableSpec:
            rm = None
        if (
            went_back and rm is not None and rm.start is not None
            and rb.end is not None and rm.start >= rb.end
        ):
            rm = _a_year_back(sm, day, cfg)  # "November to December to January"
        if rm is None or (
            ra.start is not None
            and rb.end is not None
            and (
                (rm.start is not None and rm.start < ra.start)
                or (rm.end is not None and rm.end > rb.end)
            )
        ):
            if diags is not None:
                diags.append(
                    Diagnostic(
                        body[a.start : b.end], (a.start, b.end), "range",
                        "range does not run forward through its middle",
                    )
                )
            return None

    grain = ra.grain if ra.grain == rb.grain else max(ra.grain, rb.grain, key=_grain_rank)
    # "weeks 3-5 of FY25" runs from one counted week to another, so it is counted too.
    counted = ra.counted_in_period and rb.counted_in_period
    merged = DateRange(ra.start, rb.end, grain, ra.basis, counted_in_period=counted)
    if not _usable(merged):
        if diags is not None:
            diags.append(
                Diagnostic(
                    body[a.start : b.end], (a.start, b.end), "range",
                    "resolved to an empty period",
                )
            )
        return None

    if ends is not None:
        # "before YTD to March" is before that year to date, as "before YTD March" is.
        # REGRESSION: a span has no modifier of its own, so the "before" was dropped.
        whole = _apply_modifier(_Raw(a.rule, a.spec, a.start, b.end), body, floor)
        if whole.spec.mod is not None:
            bounded = _apply_mod(merged, whole.spec.mod, day)
            return _emit(bounded, whole.start, whole.end, norm, whole.spec.confidence)

    confidence = min(a.spec.confidence, b.spec.confidence)
    # A relative end fixes the other's year: "Q1 to last month" is this year's Q1.
    if either_year or (_year_guessed(sa, day, cfg) and not sb.is_relative) or (
        _year_guessed(sb, day, cfg) and not sa.is_relative
    ):
        confidence = min(confidence, YEAR_GUESSED)
    clash = _weekday_clash(sa, ra) or _weekday_clash(sb, rb)
    if clash is not None:
        confidence = min(confidence, 0.5)
        if diags is not None:
            diags.append(Diagnostic(body[a.start : b.end], (a.start, b.end), "range", clash))
    # "from the start of A to the end of B" is a sensible thing to ask even when B lies
    # inside A -- "Q1 to 15 March" stops partway through Q1. It stops being sensible when
    # B begins no later than A does: "Q1 to January" is just January, and A has said
    # nothing at all. Keep the literal range, but do not vouch for it.
    if (
        ra.start is not None
        and ra.end is not None
        and rb.start is not None
        and rb.end is not None
        and rb.start <= ra.start
        and rb.end < ra.end
    ):
        confidence = min(confidence, 0.5)
        if diags is not None:
            diags.append(
                Diagnostic(
                    body[start : b.end],
                    (start, b.end),
                    "range",
                    f"read {body[start : b.end]!r} as {merged}, but it ends inside the "
                    "period it starts with, so the first period adds nothing",
                )
            )
    return _emit(merged, start, b.end, norm, confidence, (ra, rb))


#: Coarsest grain wins when a range joins two resolutions. The ordering itself lives beside
#: the enum in :mod:`.types`, so joining and intersecting cannot drift apart.
_grain_rank = grain_rank
