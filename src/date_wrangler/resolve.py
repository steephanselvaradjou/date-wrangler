"""Turn a :class:`~date_wrangler.spec.Spec` into a concrete :class:`DateRange`.

Where "what did they say" becomes "which days". Three distinctions carry most of the
weight: AGO names one period while RELATIVE names a span, a fiscal period with no stated
year belongs to the current *fiscal* year rather than ``today.year``, and "last YTD"
shifts the window back a year instead of widening to the whole prior year.
"""

from __future__ import annotations

from datetime import date, datetime, timedelta
from typing import Any

from .arith import DateRangeOverflow
from .calendars import (
    add_business_days,
    add_months,
    calendar_year_of,
    day_range,
    fiscal_month_range,
    fiscal_year_of,
    fiscal_year_start,
    half_range,
    is_business_day,
    iso_week_range,
    month_range,
    numbered_week_range,
    quarter_range,
    week_range,
    year_range,
)
from .config import DEFAULT_CONFIG, WranglerConfig
from .spec import Kind, Part, Spec
from .types import Anchor, Basis, DateRange, Grain, Mod, grain_rank
from .vocab import WEEKDAY_DISPLAY

__all__ = ["resolve", "default_year_for", "period_of", "UnresolvableSpec"]


class UnresolvableSpec(ValueError):
    """A spec that cannot be turned into dates, e.g. a quarter index of 7."""


# ---------------------------------------------------------------------------
# Period grids -- where the current day sits on each unit's boundaries
# ---------------------------------------------------------------------------


def _month_start(today: date) -> date:
    return date(today.year, today.month, 1)


def _quarter_start(today: date, cfg: WranglerConfig, basis: Basis) -> date:
    """Start of the quarter containing ``today``, on the relevant grid.

    The grids coincide only for Jan/Apr/Jul/Oct starts, so the basis matters.
    """
    if basis is Basis.FISCAL:
        fy_start = fiscal_year_start(fiscal_year_of(today, cfg.fiscal), cfg.fiscal)
        elapsed = (today.year - fy_start.year) * 12 + (today.month - fy_start.month)
        return add_months(fy_start, (elapsed // 3) * 3)
    return date(today.year, (today.month - 1) // 3 * 3 + 1, 1)


def _year_start(today: date, cfg: WranglerConfig, basis: Basis) -> date:
    if basis is Basis.FISCAL:
        return fiscal_year_start(fiscal_year_of(today, cfg.fiscal), cfg.fiscal)
    return date(today.year, 1, 1)


def _period_start(today: date, cfg: WranglerConfig, unit: Grain, basis: Basis) -> date:
    if unit is Grain.DAY:
        return today
    if unit is Grain.WEEK:
        start = week_range(today, cfg.week_starts_on).start
        assert start is not None
        return start
    if unit is Grain.MONTH:
        return _month_start(today)
    if unit is Grain.QUARTER:
        return _quarter_start(today, cfg, basis)
    if unit is Grain.HALF:
        year_start = _year_start(today, cfg, basis)
        elapsed = (today.year - year_start.year) * 12 + (today.month - year_start.month)
        return add_months(year_start, (elapsed // 6) * 6)
    return _year_start(today, cfg, basis)


def _shift(start: date, unit: Grain, n: int) -> date:
    """``start`` moved by ``n`` whole units."""
    if unit is Grain.DAY:
        return start + timedelta(days=n)
    if unit is Grain.WEEK:
        return start + timedelta(weeks=n)
    months = {Grain.MONTH: 1, Grain.QUARTER: 3, Grain.HALF: 6, Grain.YEAR: 12}[unit]
    return add_months(start, n * months)


def period_of(
    day: date,
    grain: Grain | str,
    config: WranglerConfig | None = None,
    *,
    basis: Basis | str | None = None,
) -> DateRange:
    """The whole period of ``grain`` that holds ``day``: its week, month, quarter, half or
    year.

    The same rule the parser reads "the week of 5 October" and "the quarter of June" by,
    so a report's axis and a parsed phrase never disagree on where a period starts. A week
    starts on ``config.week_starts_on``; a quarter, half or year is on ``year_basis``, the
    fiscal calendar's when that is fiscal, unless ``basis`` says otherwise; a month is a
    calendar month either way.

        >>> from date_wrangler import WranglerConfig
        >>> fiscal = WranglerConfig(year_basis="fiscal")       # April years
        >>> str(period_of(date(2026, 11, 18), "quarter", fiscal))
        '2026-10-01 .. 2026-12-31 (92 days)'
        >>> str(period_of(date(2026, 11, 18), "year", fiscal))
        '2026-04-01 .. 2027-03-31 (365 days)'

    For a trend axis -- every period from one date to another -- take the periods of both
    ends and split what lies between: each bucket is then one whole period.

        >>> first = period_of(date(2026, 2, 10), "quarter", fiscal)
        >>> last = period_of(date(2026, 11, 18), "quarter", fiscal)
        >>> axis = DateRange(first.start, last.end, Grain.QUARTER).split(Grain.QUARTER)
        >>> [b.start.isoformat() for b in axis]
        ['2026-01-01', '2026-04-01', '2026-07-01', '2026-10-01']
    """
    if isinstance(day, datetime):
        day = day.date()
    if not isinstance(day, date):
        raise TypeError(f"day must be a date, got {type(day).__name__}")
    unit = _as(Grain, grain, "grain")
    cfg = DEFAULT_CONFIG if config is None else config
    on = cfg.effective_year_basis if basis is None else _as(Basis, basis, "basis")
    try:
        start = _period_start(day, cfg, unit, on)
        return DateRange(start, _shift(start, unit, 1), unit, on)
    except OverflowError as exc:
        raise DateRangeOverflow(
            f"the {unit.value} that holds {day.isoformat()} runs past the supported year range"
        ) from exc


def _as(kind: type[Grain] | type[Basis], value: object, name: str) -> Any:
    """``value`` as a member of ``kind``, from the member or its value in any case."""
    if isinstance(value, kind):
        return value
    try:
        return kind(str(value).strip().lower())
    except ValueError:
        choices = ", ".join(m.value for m in kind)
        raise ValueError(f"{name} must be one of {choices}, got {value!r}") from None


# ---------------------------------------------------------------------------
# Basis and year defaults
# ---------------------------------------------------------------------------



def _basis_for(spec: Spec, cfg: WranglerConfig) -> Basis:
    """The calendar a period is measured on: what the phrase says, else ``year_basis``.

    One rule, with no per-phrase exceptions. "FY2024", "fiscal Q3" and "this fiscal year"
    say fiscal; "CY2024" and "this calendar year" say calendar; everything else -- "2024",
    "Q4 2024", "Q1", "last quarter", "this year", "YTD", "the second half of 2024" --
    follows ``year_basis``. Earlier versions decided this phrase by phrase, and the
    phrases disagreed: "the second half of 2024" was calendar while "the last quarter of
    2024" was fiscal, and "Q1 2024" and "Q1 of 2024" could land a year apart.
    """
    if spec.basis is not None:
        return spec.basis
    return cfg.effective_year_basis


def _default_year(today: date, cfg: WranglerConfig, basis: Basis) -> int:
    """The year a bare period belongs to: the fiscal one in progress, not today.year."""
    if basis is Basis.FISCAL:
        return fiscal_year_of(today, cfg.fiscal)
    return today.year


def _month_year(month: int, today: date, cfg: WranglerConfig, basis: Basis) -> int:
    """The calendar year a month named without one falls in: the year in progress.

    On ``year_basis``, as "Q4" is: on a fiscal basis the fiscal year in progress, so with
    an April year in November 2026 "January" is January 2027 -- inside the fiscal year
    whose Q4 it is -- and on the calendar, January 2026. REGRESSION: a month always took
    the calendar year, so "January" and "Q4" fell a year apart on a fiscal basis.
    """
    if basis is Basis.FISCAL:
        return calendar_year_of(month, fiscal_year_of(today, cfg.fiscal), cfg.fiscal)
    return today.year


# ---------------------------------------------------------------------------
# Resolution
# ---------------------------------------------------------------------------


#: A week by its number in a year, which moves with the year and not by it.
_NUMBERED = (Kind.ISO_WEEK, Kind.NUMBERED_WEEK)


def default_year_for(spec: Spec, today: date, cfg: WranglerConfig) -> int | None:
    """The year :func:`resolve` would assume for ``spec``, or None if it needs none.

    A range uses this to retry an endpoint a year on. For a fiscal quarter the number is a
    fiscal label, so it cannot be read back off the resolved dates.
    """
    if spec.is_relative or spec.year is not None:
        return None
    if spec.kind is Kind.FISCAL_MONTH:
        return fiscal_year_of(today, cfg.fiscal)
    if spec.kind in (Kind.ABS_MONTH, Kind.ABS_DAY):
        if spec.month is None:
            return today.year
        if spec.basis is Basis.FISCAL:
            # A year on a month that says fiscal -- "June FY25", or "December" beside "last
            # fiscal quarter" -- is a fiscal label to resolve(), so give one. REGRESSION: a
            # calendar year was given, read back as a label, and the span moved two years.
            return fiscal_year_of(today, cfg.fiscal)
        return _month_year(spec.month, today, cfg, _basis_for(spec, cfg))
    if spec.kind is Kind.ISO_WEEK:
        # The ISO year, on any basis: 31 December 2025 is in week 1 of 2026.
        return today.isocalendar()[0]
    if spec.kind is Kind.NUMBERED_WEEK:
        return today.year
    return _default_year(today, cfg, _basis_for(spec, cfg))


def to_date_ending(
    to_date: Spec, end: Spec, today: date, cfg: WranglerConfig
) -> tuple[DateRange, DateRange] | None:
    """The two ends of "YTD to September": the year to date as it stood at that end, and
    the end itself. None when ``to_date`` is not a plain YTD, QTD, MTD or WTD, or ``end``
    is not a date inside one.

    With no year written, the end is the latest September begun, as "YTD September" has it,
    and the year to date is that year's. REGRESSION: the year in progress was taken for
    both, so asked in June it ran to a September still to come. A year that was written is
    kept -- "March next year", "Monday 15 September", whose weekday picks one -- and None
    comes back for a year not yet begun, which has no year to date.

    "2024 YTD to March" and "last YTD to March" say which year, so the March is that
    year's. REGRESSION: it was this year's, fifteen months on. "2024 MTD to March" is the
    March of 2024, and "last MTD to May", asked in June, last month's days to its end; "last
    MTD to March" is neither, and None.
    """
    unit = to_date.unit
    if (
        to_date.kind is not Kind.TO_DATE
        or unit is None
        or to_date.month is not None
        or to_date.mod is not None
        or to_date.shift is not None
        or end.is_relative
        or end.mod is not None
    ):
        return None
    basis = _basis_for(to_date, cfg)
    try:
        within = _period_of_to_date(to_date, unit, today, cfg, basis)
        last = (
            _latest_end(end, today, cfg) if within is None
            else _end_inside(end, within, today, cfg)
        )
        start = None
        if within is not None and within.grain is unit:
            start = within.start
        elif last is not None and last.end is not None:
            start = _period_start(last.end - timedelta(days=1), cfg, unit, basis)
        if within is None and start is not None and start > today:
            return None
    except (DateRangeOverflow, OverflowError):
        return None  # a fiscal year from before year 1, or a week past 9999
    if last is None or start is None or last.end is None:
        return None
    ends, holds = grain_rank(last.grain), grain_rank(unit)
    if ends > holds or (ends == holds and unit is Grain.YEAR):
        return None
    return DateRange(start, last.end, unit, basis), last


def _latest_end(end: Spec, today: date, cfg: WranglerConfig) -> DateRange | None:
    """``end`` as written, or the latest one begun when no year was. A day counts as begun
    with its month: in mid June "YTD to 30 June" is this June's, as "YTD to June" is."""
    year_written = (
        end.year is not None
        or end.year_offset is not None
        or (end.kind is Kind.ABS_DAY and end.weekday is not None)
    )
    last: DateRange | None
    try:
        last = resolve(end, today, cfg)
    except UnresolvableSpec:
        last = None  # 29 February, in a year without one
    begins = None if last is None else last.start
    if last is not None and begins is not None and last.grain is Grain.DAY:
        begins = begins.replace(day=1)
    if not year_written and (begins is None or begins > today):
        last = _latest_begun(end, today, cfg) or last
    return last


def _period_of_to_date(
    to_date: Spec, unit: Grain, today: date, cfg: WranglerConfig, basis: Basis
) -> DateRange | None:
    """The whole period the end must be in: the year of "2024 YTD", "2024 MTD" and "last
    year's MTD", and the one before for "last YTD" and "last MTD". None when none is said."""
    if to_date.year is not None:
        return year_range(to_date.year, cfg.fiscal, basis)
    grain, back = (Grain.YEAR, to_date.year_offset) if to_date.year_offset else (
        unit, to_date.direction
    )
    if not back:
        return None
    this = _period_start(today, cfg, grain, basis)
    return DateRange(_shift(this, grain, back), _shift(this, grain, back + 1), grain, basis)


def _end_inside(
    end: Spec, period: DateRange, today: date, cfg: WranglerConfig
) -> DateRange | None:
    """``end`` in the year, or other period, given, or None if it has none there.

    The year ``end`` takes is a calendar year, a fiscal label or an ISO year, by its kind
    and basis, so each that could fall in ``period`` is tried. Its middle day decides, as
    the Thursday of an ISO week does.
    """
    assert period.start is not None and period.end is not None
    if end.year is not None or end.year_offset is not None:
        tried = [end]
    else:
        first = period.start.year
        tried = [end.with_(year=y) for y in range(max(1, first - 1), min(9999, first + 2) + 1)]
    for spec in tried:
        try:
            found = resolve(spec, today, cfg)
        except (UnresolvableSpec, DateRangeOverflow):
            continue
        if found.start is None or found.end is None:
            continue
        middle = found.start + (found.end - found.start - timedelta(days=1)) // 2
        if period.start <= middle < period.end:
            return found
    return None


def resolve(spec: Spec, today: date, cfg: WranglerConfig) -> DateRange:
    """Resolve ``spec`` against ``today``. Raises :class:`UnresolvableSpec` on bad input."""
    looks_back = spec.mod is not None and _looks_back(spec)
    try:
        base = _resolve_named(spec, today, cfg)
    except UnresolvableSpec:
        # "since 29 February" in a year without one: the latest year that has it.
        # REGRESSION: the year in progress failed, and the bound found nothing.
        earlier = _latest_begun(spec, today, cfg) if looks_back else None
        if earlier is None:
            raise
        return earlier
    if looks_back and base.start is not None and base.start > today:
        earlier = _latest_begun(spec, today, cfg)
        if earlier is not None:
            return earlier
    out = _apply_mod(base, spec.mod, today)
    if spec.sub_period is not None:
        # Counted from the period's first day, not on the calendar's grid: "week 3 of FY25"
        # a year earlier is week 3 of FY24, where "W12" goes back 52 weeks. Built directly:
        # dataclasses.replace() here cost 5% of parsing a corpus full of such runs.
        out = DateRange(out.start, out.end, out.grain, out.basis, out.mod, out.anchor, True)
    return out


def _latest_begun(spec: Spec, today: date, cfg: WranglerConfig) -> DateRange | None:
    """``spec`` in the latest year before the one in progress that holds its month or day:
    a year back, or as far back as 29 February needs. None when no such year resolves."""
    try:
        year = default_year_for(spec, today, cfg)
    except DateRangeOverflow:
        # Early in year 1, the fiscal year in progress starts in year 0: no year before it.
        # REGRESSION: "since March" on a fiscal basis raised out of parse().
        return None
    if year is None:
        return None
    for back in range(1, 9):  # a leap day can be eight years away, across 2100
        try:
            return resolve(spec.with_(year=year - back), today, cfg)
        except UnresolvableSpec:
            continue
    return None


def _resolve_named(spec: Spec, today: date, cfg: WranglerConfig) -> DateRange:
    """The period ``spec`` names, before any bound is put on it."""
    try:
        base = _resolve_core(spec, today, cfg)
        # An ISO week takes its offset in its year, in _resolve_core: week 3 of next year is
        # not this year's week 3 a year on.
        if spec.year_offset and spec.kind not in _NUMBERED:
            base = _shift_years(base, spec.year_offset)
        if spec.through_today and spec.sub_period is None:
            base = _to_date(base, spec, today)
        if spec.day_span is not None:
            base = _pick_day_span(base, *spec.day_span)
        if spec.sub_period is not None:
            picked = _pick_sub_period(base, *spec.sub_period)
            if spec.through_today:
                # "week 3 of FY25 to date" runs from that week to today. REGRESSION: "to
                # date" was put on FY25 before its week was taken out, and the week alone
                # came back.
                if picked.start is not None and picked.start > today and _may_go_back(spec):
                    picked = _pick_sub_period(_shift_years(base, -1), *spec.sub_period)
                picked = _through_today(picked, today)
            base = picked
        if spec.part is not None:
            if spec.kind is Kind.DECADE:
                base = _slice_decade(base, spec.part)
            else:
                base = _slice_part(base, spec.part)
        if spec.nth_weekday is not None:
            base = _pick_weekday(base, *spec.nth_weekday)
            if spec.whole_weekend and base.start is not None:
                base = DateRange(
                    base.start, base.start + timedelta(days=2), Grain.DAY, Basis.CALENDAR
                )
        if spec.weekday_span is not None:
            base = _pick_weekdays(base, *spec.weekday_span)
        if spec.day_of_period is not None:
            if spec.pick_business_day:
                base = _pick_business_day(base, spec.day_of_period, cfg)
            else:
                base = _pick_day(base, spec.day_of_period)
        if spec.within is not None and base.start is not None:
            # "the week of 5 October": the week that holds it, on the configured week.
            basis = _basis_for(spec, cfg)
            start = _period_start(base.start, cfg, spec.within, basis)
            base = DateRange(start, _shift(start, spec.within, 1), spec.within, basis)
        if spec.week_from and base.start is not None:
            # "week commencing 5 October": seven days from it, whatever day it is.
            base = DateRange(
                base.start, base.start + timedelta(days=7), Grain.WEEK, Basis.CALENDAR
            )
        if spec.shift is not None:
            # "3 days before 15 March", "a year after March 2024": the period, moved.
            first, after = base.start, base.end
            if first is None or after is None:
                raise UnresolvableSpec("cannot move an unbounded range")
            n, unit = spec.shift
            if spec.business and unit is Grain.DAY and after - first == timedelta(days=1):
                # "3 business days before 15 March": working days, stepping over weekends
                # and holidays. Only from one day -- a period has no single day to count from.
                base = day_range(add_business_days(first, n, cfg.weekend, cfg.holidays))
            elif after - first == timedelta(days=1):
                # One day stays one. REGRESSION: "1 month before 30 March" was nothing: the
                # 30th and the 31st, its two ends, are both the 28th of February.
                moved_day = day_range(_shift(first, unit, n))
                base = DateRange(moved_day.start, moved_day.end, base.grain, base.basis)
            else:
                moved = _shift(first, unit, n), _shift(after, unit, n)
                base = DateRange(*moved, base.grain, base.basis)
    except (ValueError, OverflowError) as exc:
        if isinstance(exc, UnresolvableSpec):
            raise
        raise UnresolvableSpec(str(exc)) from exc
    return base


def _looks_back(spec: Spec) -> bool:
    """"since" and a month or day with no year: "since March", "since 15 March".

    "Since" points to the past, so it takes the latest such month that has begun rather
    than the one in the year in progress: asked in October on an April fiscal year, that
    year's March is still to come, and "since March" means the one gone. Only "since":
    "from 1 March", "after 31 March", "on or after", "not before" and "by March" may point
    ahead -- "the new price applies from 1 March" -- and keep the year in progress. A year
    written, or one counted from today ("since last March"), is taken as it is.
    """
    return (
        spec.since
        and spec.mod is Mod.SINCE
        and spec.kind in (Kind.ABS_MONTH, Kind.ABS_DAY)
        and spec.year is None
        and spec.year_offset is None
        and not spec.is_relative
    )


def _pick_day_span(r: DateRange, first: int, last: int) -> DateRange:
    """Days ``first`` to ``last`` of a month, both included. "1-15 March"."""
    if r.start is None or r.end is None:
        raise UnresolvableSpec("cannot take days out of an unbounded range")
    start = r.start + timedelta(days=first - 1)
    end = r.start + timedelta(days=last)
    if end > r.end:
        raise UnresolvableSpec(f"{r.start:%B %Y} has no day {last}")
    return DateRange(start, end, Grain.DAY, Basis.CALENDAR)


def _pick_sub_period(r: DateRange, index: int, count: int, unit: Grain) -> DateRange:
    """A run of whole units inside a period: "the first week of April", "the last 3 months
    of the year".

    Counted from the start for a positive ``index`` and from the end for a negative one,
    so "the last week of March" is its final seven days, 25-31 March, and needs no idea of
    which day a week begins on -- the same choice :meth:`DateRange.split` makes. A run that
    would start outside the period is refused; one that only runs past its end is cut there,
    as the fifth week of a 30-day month is.
    """
    if r.start is None or r.end is None:
        raise UnresolvableSpec("cannot take part of an unbounded range")
    months = {Grain.MONTH: 1, Grain.QUARTER: 3, Grain.HALF: 6}.get(unit)
    days = {Grain.DAY: 1, Grain.WEEK: 7}.get(unit)
    if months is not None:
        if index > 0:
            start = add_months(r.start, (index - 1) * months)
            end = add_months(start, count * months)
        else:
            end = add_months(r.end, (index + 1) * months)
            start = add_months(end, -count * months)
    elif days is not None:
        if index > 0:
            start = r.start + timedelta(days=(index - 1) * days)
            end = start + timedelta(days=count * days)
        else:
            end = r.end + timedelta(days=(index + 1) * days)
            start = end - timedelta(days=count * days)
    else:
        raise UnresolvableSpec(f"cannot take a {unit.value} out of a period")
    if not r.start <= start < r.end:
        raise UnresolvableSpec(f"{r.start}..{r.end} does not have that {unit.value}")
    return DateRange(start, min(end, r.end), unit, r.basis)


def _may_go_back(spec: Spec) -> bool:
    """With no year written, "December to date" in October means the December just gone,
    not the one coming -- the same choice "YTD March" already makes. An explicit year is
    taken at its word, so "FY28 to date" is still refused. A relative period is never
    moved: "next month to date" has nothing to date yet."""
    return not spec.has_explicit_year and not spec.is_relative


def _to_date(r: DateRange, spec: Spec, today: date) -> DateRange:
    """``r`` to date, a year back first when it has not started and may go back."""
    if r.start is not None and r.start > today and _may_go_back(spec):
        r = _shift_years(r, -1)
    return _through_today(r, today)


def _through_today(r: DateRange, today: date) -> DateRange:
    """A period "to date": from its start up to and including today.

    For the current period that is the period so far -- "this year to date" is the same
    window as YTD. For one that has already ended it runs on to today, because that is
    what "to date" says: "revenue from March 2024 to date" is everything since March 2024,
    not March 2024 alone. One reading covers both, so there is no case to pick.

    A period that has not started yet has nothing to date, and is refused rather than
    turned into an empty or inverted range.
    """
    if r.start is None:
        raise UnresolvableSpec("a period with no start has nothing to count to date from")
    if r.start > today:
        raise UnresolvableSpec(
            f"the period starts on {r.start}, after today, so there is nothing to date yet"
        )
    return DateRange(r.start, today + timedelta(days=1), r.grain, r.basis, r.mod, r.anchor)


def _shift_years(r: DateRange, offset: int) -> DateRange:
    """The same period, ``offset`` whole years away. "Q1 last year"."""
    if r.start is None or r.end is None:
        raise UnresolvableSpec("cannot shift an unbounded range by a year")
    return DateRange(
        add_months(r.start, 12 * offset),
        add_months(r.end, 12 * offset),
        r.grain,
        r.basis,
        r.mod,
        r.anchor,
    )


def _whole_months(start: date, end: date) -> int | None:
    """How many whole months ``[start, end)`` spans, or None if it is not a whole number."""
    months = (end.year - start.year) * 12 + (end.month - start.month)
    return months if months > 0 and add_months(start, months) == end else None


def _slice_part(r: DateRange, part: Part) -> DateRange:
    """A half or a third of a resolved period.

    Divided by months where that comes out even, otherwise by days: "early 2024" should be
    January to April, not the first 122 days, while "first half of March" has to be days
    because half a month is not a month. Remainders go to the last piece, so the parts tile
    the period exactly rather than leaving a day unaccounted for.
    """
    if r.start is None or r.end is None:
        raise UnresolvableSpec("cannot take part of an unbounded range")
    span = (r.end - r.start).days
    if span < 2:
        raise UnresolvableSpec("period is too short to divide")
    pieces = 2 if part in (Part.FIRST_HALF, Part.SECOND_HALF) else 3
    months = _whole_months(r.start, r.end)

    if months is not None and months % pieces == 0:
        # A slice is no longer the grain it came out of: a third of a year is four months,
        # so MONTH is the bucket to group it by, not YEAR.
        step, cut, grain = months // pieces, add_months, Grain.MONTH
    else:
        step, cut, grain = span // pieces, lambda d, n: d + timedelta(days=n), Grain.DAY

    if part is Part.FIRST_HALF:
        return DateRange(r.start, cut(r.start, step), grain, r.basis)
    if part is Part.SECOND_HALF:
        return DateRange(cut(r.start, step), r.end, grain, r.basis)
    if part is Part.EARLY:
        return DateRange(r.start, cut(r.start, step), grain, r.basis)
    if part is Part.MID:
        return DateRange(cut(r.start, step), cut(r.start, 2 * step), grain, r.basis)
    return DateRange(cut(r.start, 2 * step), r.end, grain, r.basis)


#: Years of a decade in each part. Early, mid and late are read as 0-3, 4-6 and 7-9 -- how
#: "the early 1990s" is meant -- not as thirds of 3,652 days.
_DECADE_PARTS = {
    Part.EARLY: (0, 4), Part.MID: (4, 7), Part.LATE: (7, 10),
    Part.FIRST_HALF: (0, 5), Part.SECOND_HALF: (5, 10),
}


def _slice_decade(r: DateRange, part: Part) -> DateRange:
    """"the early 1990s", "mid-1990s", "the late 90s"."""
    if r.start is None:
        raise UnresolvableSpec("cannot take part of an unbounded range")
    first, last = _DECADE_PARTS[part]
    return DateRange(
        date(r.start.year + first, 1, 1), date(r.start.year + last, 1, 1), Grain.YEAR, r.basis
    )


def _pick_weekdays(r: DateRange, first: int, last: int) -> DateRange:
    """From one weekday to another inside a week: "Monday to Friday last week"."""
    if r.start is None or r.end is None:
        raise UnresolvableSpec("cannot pick weekdays out of an unbounded range")
    days = [r.start + timedelta(days=i) for i in range((r.end - r.start).days)]
    start = next((d for d in days if d.weekday() == first), None)
    end = next((d for d in reversed(days) if d.weekday() == last), None)
    if start is None or end is None or end < start:
        raise UnresolvableSpec(
            f"{WEEKDAY_DISPLAY[first]} to {WEEKDAY_DISPLAY[last]} does not run forward "
            f"inside {r.start}..{r.end}"
        )
    return DateRange(start, end + timedelta(days=1), Grain.DAY, Basis.CALENDAR)


def _pick_day(r: DateRange, day_of_period: int) -> DateRange:
    """One day inside a period. "1st of next month", "the last day of the month".

    Positive counts from the start, negative from the end, matching the way people index
    in both directions. There is no day zero, which is what the guard is for.
    """
    if r.start is None or r.end is None:
        raise UnresolvableSpec("cannot index into an unbounded range")
    if day_of_period == 0:
        raise UnresolvableSpec("there is no day 0 of a period; days count from 1")
    if day_of_period > 0:
        target = r.start + timedelta(days=day_of_period - 1)
    else:
        # end is exclusive, so end - 1 day is the last day inside the period.
        target = r.end + timedelta(days=day_of_period)
    if not r.start <= target < r.end:
        raise UnresolvableSpec(
            f"day {day_of_period} falls outside the period {r.start}..{r.end}"
        )
    return day_range(target)


def _pick_business_day(r: DateRange, index: int, cfg: WranglerConfig) -> DateRange:
    """The nth working day of a period. "the last business day of the month".

    Month-end close, payroll cut-off and settlement dates are all phrased this way, and
    the calendar last day is wrong for every one of them whenever it lands on a weekend.
    """
    if r.start is None or r.end is None:
        raise UnresolvableSpec("cannot index into an unbounded range")
    if index == 0:
        raise UnresolvableSpec("there is no 0th business day of a period")
    days = [
        r.start + timedelta(days=i)
        for i in range((r.end - r.start).days)
        if is_business_day(r.start + timedelta(days=i), cfg.weekend, cfg.holidays)
    ]
    if abs(index) > len(days):
        raise UnresolvableSpec(
            f"{r.start}..{r.end} has {len(days)} business days, not {abs(index)}"
        )
    return day_range(days[index - 1] if index > 0 else days[index])


def _pick_weekday(r: DateRange, index: int, weekday: int) -> DateRange:
    """The nth weekday of a period. "third Thursday of November", "last Friday".

    ``index`` counts forward from 1 and backward from -1, like :func:`_pick_day`. Counting
    from the correct end matters: a month holds four or five of any given weekday, so the
    last one is not the fourth.
    """
    if r.start is None or r.end is None:
        raise UnresolvableSpec("cannot index into an unbounded range")
    if index == 0:
        raise UnresolvableSpec("there is no 0th weekday of a period")
    if index > 0:
        first = r.start + timedelta(days=(weekday - r.start.weekday()) % 7)
        target = first + timedelta(days=7 * (index - 1))
    else:
        last_day = r.end - timedelta(days=1)
        last = last_day - timedelta(days=(last_day.weekday() - weekday) % 7)
        target = last - timedelta(days=7 * (-index - 1))
    if not r.start <= target < r.end:
        name = WEEKDAY_DISPLAY[weekday]
        raise UnresolvableSpec(
            f"there is no {_ordinal_word(index)} {name} in {r.start}..{r.end}"
        )
    return day_range(target)


def _ordinal_word(index: int) -> str:
    if index < 0:
        return "last" if index == -1 else f"{-index}th-from-last"
    return {1: "1st", 2: "2nd", 3: "3rd"}.get(index, f"{index}th")


def _resolve_core(spec: Spec, today: date, cfg: WranglerConfig) -> DateRange:
    basis = _basis_for(spec, cfg)

    if spec.kind is Kind.ABS_DAY:
        if spec.month is None or spec.day is None:
            raise UnresolvableSpec("an absolute day needs a month and a day")
        # "meeting on March 3" states no year: the year in progress, on year_basis.
        year = spec.year if spec.year is not None else _month_year(spec.month, today, cfg, basis)
        if spec.basis is Basis.FISCAL and spec.year is not None:
            year = calendar_year_of(spec.month, spec.year, cfg.fiscal)
        return day_range(date(year, spec.month, spec.day))

    if spec.kind is Kind.ABS_MONTH:
        if spec.month is None:
            raise UnresolvableSpec("a month spec needs a month")
        # Months are calendar facts; only the *year* they land in is in question. With a
        # fiscal label it is the one inside that fiscal year: April-start "June FY25" is
        # June 2024.
        if spec.basis is Basis.FISCAL and (spec.year is not None or spec.year_offset is not None):
            # With no label, "June of this fiscal year" and "June last FY": the fiscal year
            # in progress, which year_offset then moves.
            label = spec.year if spec.year is not None else fiscal_year_of(today, cfg.fiscal)
            index = (spec.month - cfg.fiscal.start_month) % 12 + 1
            return fiscal_month_range(label, index, cfg.fiscal)
        if spec.year is None and spec.nearest:
            # "last March" is the latest March before this month, "next March" the first
            # after it -- counted from today, so the same on either basis.
            year = today.year
            if spec.nearest < 0 and spec.month >= today.month:
                year -= 1
            elif spec.nearest > 0 and spec.month <= today.month:
                year += 1
            return month_range(year, spec.month)
        # "March", and "this March": the year in progress, either side of today.
        year = spec.year if spec.year is not None else _month_year(spec.month, today, cfg, basis)
        return month_range(year, spec.month)

    if spec.kind is Kind.ABS_QUARTER:
        if spec.index is None:
            raise UnresolvableSpec("a quarter spec needs an index")
        year = spec.year if spec.year is not None else _default_year(today, cfg, basis)
        return quarter_range(year, spec.index, cfg.fiscal, basis)

    if spec.kind is Kind.ABS_HALF:
        if spec.index is None:
            raise UnresolvableSpec("a half spec needs an index")
        year = spec.year if spec.year is not None else _default_year(today, cfg, basis)
        return half_range(year, spec.index, cfg.fiscal, basis)

    if spec.kind is Kind.ABS_YEAR:
        year = spec.year if spec.year is not None else _default_year(today, cfg, basis)
        return year_range(year, cfg.fiscal, basis)

    if spec.kind is Kind.FISCAL_MONTH:
        if spec.index is None:
            raise UnresolvableSpec("a fiscal month spec needs an index")
        year = spec.year if spec.year is not None else fiscal_year_of(today, cfg.fiscal)
        return fiscal_month_range(year, spec.index, cfg.fiscal)

    if spec.kind is Kind.DAY_KEYWORD:
        return day_range(today + timedelta(days=spec.direction))

    if spec.kind is Kind.THIS_PERIOD:
        unit = spec.unit or Grain.MONTH
        start = _period_start(today, cfg, unit, basis)
        return DateRange(start, _shift(start, unit, 1), unit, basis)

    if spec.kind is Kind.RELATIVE:
        if spec.business:
            return _business_window(spec, today, cfg)
        return _resolve_relative(spec, today, cfg, basis)

    if spec.kind is Kind.AGO:
        if spec.business:
            return _business_day(spec, today, cfg)
        return _resolve_ago(spec, today, cfg, basis)

    if spec.kind is Kind.TO_DATE:
        return _resolve_to_date(spec, today, cfg, basis)

    if spec.kind in (Kind.WEEKDAY, Kind.WEEKEND):
        nearest = (
            _resolve_weekday(spec, today, cfg)
            if spec.kind is Kind.WEEKDAY
            else _resolve_weekend(spec, today)
        )
        return _run_of_weeks(nearest, spec)

    if spec.kind in _NUMBERED:
        if spec.index is None:
            raise UnresolvableSpec("a week number spec needs a week")
        if spec.kind is Kind.NUMBERED_WEEK:
            year = (spec.year if spec.year is not None else today.year) + (spec.year_offset or 0)
            return numbered_week_range(year, spec.index, cfg.week_starts_on)
        # The ISO year, not the calendar year: on 31 December 2026 the current week is
        # week 53 of 2026, but on 1 January 2027 it is still week 53 of *2026*. A year
        # named from this one -- "week 3 of next year" -- moves that year.
        year = spec.year if spec.year is not None else today.isocalendar()[0]
        return iso_week_range(year + (spec.year_offset or 0), spec.index)

    if spec.kind is Kind.DECADE:
        if spec.year is None:
            raise UnresolvableSpec("a decade needs a year")
        return DateRange(
            date(spec.year, 1, 1), date(spec.year + 10, 1, 1), Grain.YEAR, Basis.CALENDAR
        )

    if spec.kind is Kind.PERIOD_ENDING:
        return _resolve_period_ending(spec, today, cfg, basis)

    raise UnresolvableSpec(f"unhandled spec kind {spec.kind}")


def _resolve_weekday(spec: Spec, today: date, cfg: WranglerConfig) -> DateRange:
    """"last Monday", "next Friday", "this Tuesday".

    Past and future are strict -- on a Thursday, "last Thursday" is a week ago. "This
    Tuesday" is the one in the current week, either side of today, so which week that is
    depends on ``week_starts_on``: on a Sunday-start calendar the Tuesday just gone is
    still "this Tuesday" a day later than it would be on a Monday-start one.
    """
    if spec.index is None:
        raise UnresolvableSpec("a weekday spec needs a weekday")
    if spec.direction == 0:
        week_start = week_range(today, cfg.week_starts_on).start
        assert week_start is not None
        # spec.index counts from Monday and the week may not: on a Sunday-start week,
        # Friday is five days in, not four.
        return day_range(week_start + timedelta(days=(spec.index - cfg.week_starts_on) % 7))
    delta = (spec.index - today.weekday()) % 7
    # Two back is the one before last: "two Fridays ago".
    weeks_more = timedelta(days=7 * (abs(spec.direction) - 1))
    if spec.direction < 0:
        back = delta - 7 if delta else -7
        return day_range(today + timedelta(days=back) - weeks_more)
    return day_range(today + timedelta(days=delta or 7) + weeks_more)


def _run_of_weeks(nearest: DateRange, spec: Spec) -> DateRange:
    """"the last 3 Mondays": from the furthest of them to the ``nearest``."""
    if spec.count is None or nearest.start is None or nearest.end is None:
        return nearest
    weeks = timedelta(days=7 * (spec.count - 1))
    if spec.direction < 0:
        return DateRange(nearest.start - weeks, nearest.end, nearest.grain, nearest.basis)
    return DateRange(nearest.start, nearest.end + weeks, nearest.grain, nearest.basis)


def _resolve_weekend(spec: Spec, today: date) -> DateRange:
    """Saturday and Sunday of the week meant.

    Deliberately measured from a Monday week whatever ``week_starts_on`` says. A weekend
    is the Saturday-Sunday pair, and on a Sunday-start calendar that pair straddles the
    week boundary -- so following the setting would split "this weekend" across two weeks
    and hand back a Sunday from one and a Saturday from the other. Anchoring on Monday
    means "this weekend" is the one ahead of a weekday, and the one you are standing in
    if it is already Saturday, on either calendar.
    """
    week_start = week_range(today).start
    assert week_start is not None
    saturday = week_start + timedelta(days=5 + 7 * spec.direction)
    return DateRange(saturday, saturday + timedelta(days=2), Grain.DAY, Basis.CALENDAR)


def _resolve_period_ending(
    spec: Spec, today: date, cfg: WranglerConfig, basis: Basis
) -> DateRange:
    """"quarter ending June 2024", "six months to 30 June" -- pinned by its end.

    The end is inclusive of the named month or day, and the period runs ``count`` units
    back from just after it. With no year written, the most recent such end that has
    already happened is meant: a report "for the six months to June" describes a June
    that is over.
    """
    unit = spec.unit or Grain.QUARTER
    count = spec.count if spec.count is not None else 1
    if spec.day is not None and spec.month is not None:
        year = spec.year
        if year is None:
            year = today.year if date(today.year, spec.month, spec.day) <= today else today.year - 1
        stop = date(year, spec.month, spec.day) + timedelta(days=1)
        return DateRange(_shift(stop, unit, -count), stop, unit, basis)
    end: date | None
    if spec.month is not None:
        year = spec.year
        if year is None:
            year = today.year if date(today.year, spec.month, 1) <= today else today.year - 1
        end = month_range(year, spec.month).end
    elif spec.year is not None:
        end = year_range(spec.year, cfg.fiscal, basis).end
    else:
        raise UnresolvableSpec("a period-ending spec needs a month or a year to end at")
    assert end is not None
    return DateRange(_shift(end, unit, -count), end, unit, basis)


def _business_window(spec: Spec, today: date, cfg: WranglerConfig) -> DateRange:
    """"last 10 business days" -- the span holding that many working days.

    The range is contiguous and includes any weekend *inside* it, because that is what a
    date filter has to be; :meth:`DateRange.business_days` says how many of its days are
    working ones. Both ends sit on a working day, though. Asked on a Monday, "last
    business day" is Friday -- ending the window at today, the way "last 10 days" does,
    would make it Friday to Sunday.
    """
    n = spec.count if spec.count is not None else 1
    if n < 1:
        raise UnresolvableSpec(f"a business-day count must be at least 1, got {n}")
    if spec.direction < 0:
        start = add_business_days(today, -n, cfg.weekend, cfg.holidays)
        latest = add_business_days(today, -1, cfg.weekend, cfg.holidays)
        return DateRange(start, latest + timedelta(days=1), Grain.DAY, Basis.CALENDAR)
    first = add_business_days(today, 1, cfg.weekend, cfg.holidays)
    last = add_business_days(today, n, cfg.weekend, cfg.holidays)
    return DateRange(first, last + timedelta(days=1), Grain.DAY, Basis.CALENDAR)


def _business_day(spec: Spec, today: date, cfg: WranglerConfig) -> DateRange:
    """"5 business days ago", "in 3 working days", "next business day" -- one day."""
    n = spec.count if spec.count is not None else 1
    if n < 0:
        raise UnresolvableSpec(f"a business-day count cannot be negative, got {n}")
    return day_range(add_business_days(today, n * spec.direction, cfg.weekend, cfg.holidays))


def _resolve_relative(spec: Spec, today: date, cfg: WranglerConfig, basis: Basis) -> DateRange:
    """"last 3 months" -- ``count`` units back, either anchored or rolling.

    Anchored counts whole units and excludes the current one: asked in September that is
    June, July and August, because including a part-finished September would mix a complete
    period with an incomplete one. Rolling measures from today instead, so the same phrase
    is 4 June to 3 September.
    """
    unit = spec.unit or Grain.MONTH
    n = spec.count if spec.count is not None else 1
    if n < 1:
        raise UnresolvableSpec(f"a period count must be at least 1, got {n}")
    anchor = spec.anchor if spec.anchor is not None else cfg.anchor
    if anchor is Anchor.ROLLING:
        # A day is its own unit, so rolling and anchored coincide at DAY grain -- which is
        # why "last 30 days" has always rolled, whatever the setting says.
        if spec.direction < 0:
            return DateRange(_shift(today, unit, -n), today, unit, basis, None, anchor)
        return DateRange(today, _shift(today, unit, n), unit, basis, None, anchor)
    current = _period_start(today, cfg, unit, basis)
    if spec.direction < 0:
        return DateRange(_shift(current, unit, -n), current, unit, basis)
    start = _shift(current, unit, 1)
    return DateRange(start, _shift(start, unit, n), unit, basis)


def _resolve_ago(spec: Spec, today: date, cfg: WranglerConfig, basis: Basis) -> DateRange:
    """"3 months ago" -- the single period ``count`` units away, one unit wide."""
    unit = spec.unit or Grain.MONTH
    n = spec.count if spec.count is not None else 1
    if n < 0:
        raise UnresolvableSpec(f"a period count cannot be negative, got {n}")
    current = _period_start(today, cfg, unit, basis)
    start = _shift(current, unit, n * spec.direction)
    return DateRange(start, _shift(start, unit, 1), unit, basis)


def _resolve_to_date(spec: Spec, today: date, cfg: WranglerConfig, basis: Basis) -> DateRange:
    """YTD / MTD / QTD / WTD: the current period so far, ``today`` included.

    "Last YTD" shifts the whole window back a year, so both are the same length; "last
    MTD" back a month, as LMTD means -- the same days of the month before -- and "last
    QTD" back a quarter. REGRESSION: every one went back a year.
    """
    unit = spec.unit or Grain.YEAR

    if spec.month is not None:
        # With no year, the most recent March that has actually finished.
        year = spec.year
        if spec.year_offset:
            # "March MTD last year": this year's, moved back by the offset. The year is the
            # one "March last year" goes by.
            year = _month_year(spec.month, today, cfg, basis)
        if year is None and spec.direction < 0 and unit is Grain.YEAR:
            # "last YTD March", "YTD March last year": last year's. REGRESSION: "last" was
            # read and then not used, so it was this year's.
            month = Spec(Kind.ABS_MONTH, month=spec.month, basis=Basis.CALENDAR)
            ends = to_date_ending(spec.with_(month=None), month, today, cfg)
            if ends is not None:
                return ends[0]
        if year is None:
            year = today.year if date(today.year, spec.month, 1) <= today else today.year - 1
        end = month_range(year, spec.month).end
        assert end is not None
        start = _period_start(end - timedelta(days=1), cfg, unit, basis)
        if unit is not Grain.YEAR and start <= today < end:
            end = today + timedelta(days=1)  # "June MTD", in June, is June so far
        return DateRange(start, end, unit, basis)

    if spec.year is not None:
        end = year_range(spec.year, cfg.fiscal, basis).end
        assert end is not None
        start = _period_start(end - timedelta(days=1), cfg, unit, basis)
        return DateRange(start, end, unit, basis)

    start = _period_start(today, cfg, unit, basis)
    end = today + timedelta(days=1)
    if spec.direction < 0:
        start, end = _shift(start, unit, -1), _shift(end, unit, -1)
    return DateRange(start, end, unit, basis)


# ---------------------------------------------------------------------------
# Modifiers -- where ranges become open-ended
# ---------------------------------------------------------------------------


def _apply_mod(r: DateRange, mod: Mod | None, today: date) -> DateRange:
    """Reshape a closed range according to a modifier.

    An open end stays None rather than quietly becoming today -- whether "since March"
    means "up to now" or "for all time" is the caller's question, via ``clamp()``.
    """
    if mod is None:
        return r
    if mod is Mod.SINCE:
        return DateRange(r.start, None, r.grain, r.basis, mod)
    if mod is Mod.AFTER:
        return DateRange(r.end, None, r.grain, r.basis, mod)
    if mod is Mod.UNTIL:
        return DateRange(None, r.end, r.grain, r.basis, mod)
    if mod is Mod.BEFORE:
        return DateRange(None, r.start, r.grain, r.basis, mod)
    if mod is Mod.AS_OF:
        # A snapshot, not a span: the last day of whatever period was named.
        anchor = r.end_inclusive if r.end is not None else today
        assert anchor is not None
        snap = day_range(anchor)
        return DateRange(snap.start, snap.end, Grain.DAY, r.basis, mod)
    return r
