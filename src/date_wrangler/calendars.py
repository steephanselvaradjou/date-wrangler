"""Period arithmetic for every grain, on both the calendar and fiscal bases.

A fiscal year *label* and a calendar year are different kinds of number and are never
interchangeable here -- conflating them is how a bare "Q1" ends up in the wrong year.

Everything returned is half-open, so nothing in this module subtracts a day.
"""

from __future__ import annotations

from datetime import date, timedelta

from .arith import (
    DEFAULT_WEEKEND,
    DateRangeOverflow,
    _check_year,
    add_business_days,
    add_months,
    count_business_days,
    is_business_day,
)
from .config import FiscalCalendar, YearLabel
from .types import Basis, DateRange, Grain

__all__ = [
    "add_months",
    "fiscal_year_start",
    "fiscal_year_of",
    "current_fiscal_year",
    "year_range",
    "half_range",
    "quarter_range",
    "month_range",
    "fiscal_month_range",
    "week_range",
    "iso_week_range",
    "DEFAULT_WEEKEND",
    "is_business_day",
    "add_business_days",
    "count_business_days",
    "day_range",
    "DateRangeOverflow",
]


# ---------------------------------------------------------------------------
# Fiscal year <-> calendar year
# ---------------------------------------------------------------------------


def _label_offset(cal: FiscalCalendar) -> int:
    """How far the fiscal label sits ahead of the year the fiscal year starts in.

    Zero for a January start -- it begins and ends in the same calendar year, so both
    conventions agree -- and for START_YEAR labelling. One otherwise.
    """
    if cal.is_calendar_aligned or cal.label_by is YearLabel.START_YEAR:
        return 0
    return 1


def fiscal_year_start(label: int, cal: FiscalCalendar) -> date:
    """The first day of the fiscal year named ``label``."""
    start_year = _check_year(label - _label_offset(cal), f"fiscal year {label}")
    return date(start_year, cal.start_month, 1)


def fiscal_year_of(day: date, cal: FiscalCalendar) -> int:
    """The label of the fiscal year containing ``day``."""
    start_year = day.year if day.month >= cal.start_month else day.year - 1
    return start_year + _label_offset(cal)


def calendar_year_of(month: int, label: int, cal: FiscalCalendar) -> int:
    """The calendar year ``month`` falls in within the fiscal year named ``label``."""
    start = fiscal_year_start(label, cal)
    return start.year + (1 if month < start.month else 0)


def current_fiscal_year(today: date, cal: FiscalCalendar) -> int:
    """The label of the fiscal year in progress on ``today``."""
    return fiscal_year_of(today, cal)


# ---------------------------------------------------------------------------
# Period constructors
# ---------------------------------------------------------------------------


def _span(start: date, months: int, grain: Grain, basis: Basis) -> DateRange:
    return DateRange(start=start, end=add_months(start, months), grain=grain, basis=basis)


def year_range(label: int, cal: FiscalCalendar, basis: Basis) -> DateRange:
    """A full year, fiscal or calendar."""
    if basis is Basis.FISCAL:
        return _span(fiscal_year_start(label, cal), 12, Grain.YEAR, basis)
    _check_year(label, f"year {label}")
    return _span(date(label, 1, 1), 12, Grain.YEAR, basis)


def half_range(label: int, half: int, cal: FiscalCalendar, basis: Basis) -> DateRange:
    """H1 or H2 of the given year."""
    if half not in (1, 2):
        raise ValueError(f"half must be 1 or 2, got {half}")
    base = year_range(label, cal, basis).start
    assert base is not None
    return _span(add_months(base, 6 * (half - 1)), 6, Grain.HALF, basis)


def quarter_range(label: int, quarter: int, cal: FiscalCalendar, basis: Basis) -> DateRange:
    """Q1-Q4 of the given year, counted from the start of the fiscal year.

    With an April start Q1 is Apr-Jun, matching pandas' ``freq='Q-MAR'``.
    """
    if not 1 <= quarter <= 4:
        raise ValueError(f"quarter must be 1-4, got {quarter}")
    base = year_range(label, cal, basis).start
    assert base is not None
    return _span(add_months(base, 3 * (quarter - 1)), 3, Grain.QUARTER, basis)


def month_range(year: int, month: int) -> DateRange:
    """A single calendar month. Months are calendar facts; there is no fiscal variant."""
    if not 1 <= month <= 12:
        raise ValueError(f"month must be 1-12, got {month}")
    _check_year(year, f"{year}-{month:02d}")
    return _span(date(year, month, 1), 1, Grain.MONTH, Basis.CALENDAR)


def fiscal_month_range(label: int, index: int, cal: FiscalCalendar) -> DateRange:
    """The ``index``-th month of a fiscal year, 1-based.

    With an April start the 12th month of FY2026 is March 2026, not December.
    """
    if not 1 <= index <= 12:
        raise ValueError(f"fiscal month index must be 1-12, got {index}")
    return _span(
        add_months(fiscal_year_start(label, cal), index - 1), 1, Grain.MONTH, Basis.FISCAL
    )


def week_range(day: date, week_starts_on: int = 0) -> DateRange:
    """The week containing ``day``. ``week_starts_on`` is 0=Monday through 6=Sunday."""
    if not 0 <= week_starts_on <= 6:
        raise ValueError(f"week_starts_on must be 0-6, got {week_starts_on}")
    start = day - timedelta(days=(day.weekday() - week_starts_on) % 7)
    return DateRange(start, start + timedelta(days=7), Grain.WEEK, Basis.CALENDAR)


def iso_week_range(iso_year: int, week: int) -> DateRange:
    """ISO 8601 week ``week`` of ``iso_year``: "2026-W42", "week 42".

    Always Monday to Sunday, whatever ``week_starts_on`` says, because that is what the
    standard defines a numbered week to be -- renumbering them from Sunday would make the
    same label mean different days in different configurations.

    The ISO year is not the calendar year. 2026-W01 begins on 29 December 2025, and a
    year has 52 or 53 weeks depending on which weekday it starts on, so week 53 exists in
    some years and not others. Asking for one that does not exist is refused rather than
    rounded into the next year.
    """
    if not 1 <= week <= 53:
        raise ValueError(f"ISO week must be 1-53, got {week}")
    _check_year(iso_year, f"{iso_year}-W{week:02d}")
    try:
        start = date.fromisocalendar(iso_year, week, 1)
    except ValueError as exc:
        raise DateRangeOverflow(f"{iso_year} has no week {week}") from exc
    return DateRange(start, start + timedelta(days=7), Grain.WEEK, Basis.CALENDAR)


def numbered_week_range(year: int, week: int, week_starts_on: int = 0) -> DateRange:
    """Week ``week`` of ``year``, where week 1 is the one that holds 1 January.

    Every week is seven days, so week 1 may open in December, and the last of a year may
    be week 1 of the next. A week that would open in the next year is refused.
    """
    if not 1 <= week <= 54:
        raise ValueError(f"week must be 1-54, got {week}")
    _check_year(year, f"week {week} of {year}")
    try:
        first = week_range(date(year, 1, 1), week_starts_on).start
        assert first is not None
        start = first + timedelta(weeks=week - 1)
        if start.year > year:
            raise DateRangeOverflow(f"{year} has no week {week}")
        return DateRange(start, start + timedelta(days=7), Grain.WEEK, Basis.CALENDAR)
    except OverflowError as exc:
        raise DateRangeOverflow(f"week {week} of {year} is off the calendar") from exc


def day_range(day: date) -> DateRange:
    """A single day as a half-open range."""
    return DateRange(day, day + timedelta(days=1), Grain.DAY, Basis.CALENDAR)
