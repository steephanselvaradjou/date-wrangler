"""Period arithmetic for every grain, on both the calendar and fiscal bases.

A fiscal year *label* and a calendar year are different kinds of number and are never
interchangeable here -- conflating them is how a bare "Q1" ends up in the wrong year.

Everything returned is half-open, so nothing in this module subtracts a day.
"""

from __future__ import annotations

from collections.abc import Collection, Sequence
from datetime import date

from . import _core
from ._core import DEFAULT_WEEKEND
from .config import FiscalCalendar
from .types import Basis, DateRange, DateRangeOverflow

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
# Months and working days
# ---------------------------------------------------------------------------


def add_months(d: date, n: int) -> date:
    """``d`` shifted by ``n`` months, clamping to the end of a short month.

    Hot enough to be worth the hand-rolled arithmetic: this is the innermost step of every
    relative period. ``calendar.monthrange`` builds a date of its own to get the weekday it
    is also asked for and we never want, and the overflow message costs an ``isoformat``
    on every call to describe a failure that almost never happens -- so both are deferred.
    """
    return _core.add_months(d, n)


def is_business_day(
    day: date,
    weekend: Sequence[int] = DEFAULT_WEEKEND,
    holidays: Collection[date] = (),
) -> bool:
    """Whether ``day`` is a working day on the calendar you describe.

    Holidays are supplied, never guessed: which days are holidays depends on a country, a
    region, an industry and sometimes a single company's handbook, and a library that
    guessed would be wrong somewhere and confident everywhere.
    """
    return _core.is_business_day(day, weekend, holidays)


def add_business_days(
    day: date,
    n: int,
    weekend: Sequence[int] = DEFAULT_WEEKEND,
    holidays: Collection[date] = (),
) -> date:
    """``day`` moved ``n`` working days, landing on one.

    ``n == 0`` snaps forward to the next working day if ``day`` is not one, which is what
    "the next business day" means when asked on a Saturday.
    """
    return _core.add_business_days(day, n, weekend, holidays)


def count_business_days(
    start: date,
    end: date,
    weekend: Sequence[int] = DEFAULT_WEEKEND,
    holidays: Collection[date] = (),
) -> int:
    """Working days in the half-open range ``[start, end)``.

    Counted a whole week at a time rather than a day at a time, so a decade costs the same
    as a fortnight; only the ragged ends and the holidays are walked.
    """
    return _core.count_business_days(start, end, weekend, holidays)


# ---------------------------------------------------------------------------
# Fiscal year <-> calendar year
# ---------------------------------------------------------------------------


def fiscal_year_start(label: int, cal: FiscalCalendar) -> date:
    """The first day of the fiscal year named ``label``."""
    return _core.fiscal_year_start(label, cal)


def fiscal_year_of(day: date, cal: FiscalCalendar) -> int:
    """The label of the fiscal year containing ``day``."""
    return _core.fiscal_year_of(day, cal)


def current_fiscal_year(today: date, cal: FiscalCalendar) -> int:
    """The label of the fiscal year in progress on ``today``."""
    return _core.fiscal_year_of(today, cal)


# ---------------------------------------------------------------------------
# Period constructors
# ---------------------------------------------------------------------------


def year_range(label: int, cal: FiscalCalendar, basis: Basis) -> DateRange:
    """A full year, fiscal or calendar."""
    return _core.year_range(label, cal, basis)


def half_range(label: int, half: int, cal: FiscalCalendar, basis: Basis) -> DateRange:
    """H1 or H2 of the given year."""
    return _core.half_range(label, half, cal, basis)


def quarter_range(label: int, quarter: int, cal: FiscalCalendar, basis: Basis) -> DateRange:
    """Q1-Q4 of the given year, counted from the start of the fiscal year.

    With an April start Q1 is Apr-Jun, matching pandas' ``freq='Q-MAR'``.
    """
    return _core.quarter_range(label, quarter, cal, basis)


def month_range(year: int, month: int) -> DateRange:
    """A single calendar month. Months are calendar facts; there is no fiscal variant."""
    return _core.month_range(year, month)


def fiscal_month_range(label: int, index: int, cal: FiscalCalendar) -> DateRange:
    """The ``index``-th month of a fiscal year, 1-based.

    With an April start the 12th month of FY2026 is March 2026, not December.
    """
    return _core.fiscal_month_range(label, index, cal)


def week_range(day: date, week_starts_on: int = 0) -> DateRange:
    """The week containing ``day``. ``week_starts_on`` is 0=Monday through 6=Sunday."""
    return _core.week_range(day, week_starts_on)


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
    return _core.iso_week_range(iso_year, week)


def numbered_week_range(year: int, week: int, week_starts_on: int = 0) -> DateRange:
    """Week ``week`` of ``year``, where week 1 is the one that holds 1 January.

    Every week is seven days, so week 1 may open in December, and the last of a year may
    be week 1 of the next. A week that would open in the next year is refused.
    """
    return _core.numbered_week_range(year, week, week_starts_on)


def day_range(day: date) -> DateRange:
    """A single day as a half-open range."""
    return _core.day_range(day)
