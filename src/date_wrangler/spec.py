"""What a rule recognised, before any dates are computed.

Resolution happens later, in :mod:`.resolve`, once ``today`` and the config are known.
Keeping them apart is what lets a range agree on a year and a basis across both endpoints
before either is resolved.
"""

from __future__ import annotations

from dataclasses import dataclass, fields
from enum import Enum, auto

from .types import Anchor, Basis, Grain, Mod

__all__ = ["Kind", "Part", "Spec"]


class Part(Enum):
    """A slice of a named period: "first half of March", "late 2024".

    Thirds for early/mid/late, halves for first/second half. Both are conventions rather
    than facts, so they are named explicitly here instead of being buried in resolve().
    """

    EARLY = auto()        # first third
    MID = auto()          # middle third
    LATE = auto()         # last third
    FIRST_HALF = auto()
    SECOND_HALF = auto()


class Kind(Enum):
    """What sort of thing a rule recognised."""

    ABS_DAY = auto()            # 2024-03-15, 15 Jan 2024
    ABS_MONTH = auto()          # March 2024, March
    ABS_QUARTER = auto()        # Q1 2024, first quarter
    ABS_HALF = auto()           # H1 FY25
    ABS_YEAR = auto()           # FY24, CY2024, 2024
    FISCAL_MONTH = auto()       # "the third month of FY24"
    RELATIVE = auto()           # last 3 months, next 2 quarters
    AGO = auto()                # "3 months ago" -- one period, not a span of three
    THIS_PERIOD = auto()        # this month, current quarter
    DAY_KEYWORD = auto()        # today, yesterday, tomorrow
    TO_DATE = auto()            # YTD, MTD, QTD
    WEEKDAY = auto()            # last Monday, next Friday
    PERIOD_ENDING = auto()      # "quarter ending June 2024" -- a period fixed by its end
    WEEKEND = auto()            # this weekend, next weekend
    DECADE = auto()             # the 1990s
    ISO_WEEK = auto()           # 2026-W42, week 42
    NUMBERED_WEEK = auto()      # week 42, counted from the week that holds 1 January


@dataclass(frozen=True, slots=True)
class Spec:
    """A recognised period, not yet resolved to dates.

    ``None`` in ``year`` or ``basis`` means "not stated": a later stage fills it in from
    the other end of a range, or from config. That distinction is load bearing.
    """

    kind: Kind
    year: int | None = None
    month: int | None = None
    day: int | None = None
    index: int | None = None      # quarter 1-4, half 1-2, fiscal month 1-12
    count: int | None = None      # "3" in "last 3 months"
    unit: Grain | None = None
    direction: int = -1           # -1 past, +1 future
    basis: Basis | None = None    # None => take it from configuration
    mod: Mod | None = None
    confidence: float = 1.0
    #: Whole years to shift the resolved period by: "Q1 last year" is -1. Kept apart from
    #: ``year`` because a fiscal quarter's year is a *label*, not a number to subtract from.
    year_offset: int | None = None
    #: A slice of the period rather than all of it: "first half of March".
    part: Part | None = None
    #: A single day inside the period: "1st of next month". Counted from the start, except
    #: that a negative index counts back from the end, so -1 is "the last day of".
    day_of_period: int | None = None
    #: An ``(index, weekday)`` pair: "third Thursday of November" is ``(3, 3)``. The index
    #: follows the same convention as ``day_of_period``, so "last Friday of the month" is
    #: ``(-1, 4)``.
    nth_weekday: tuple[int, int] | None = None
    #: The Saturday picked by ``nth_weekday`` and the Sunday after it: "the first weekend of
    #: March".
    whole_weekend: bool = False
    #: Count working days rather than calendar days: "5 business days ago". Weekend and
    #: holidays come from configuration.
    business: bool = False
    #: Land on a working day when picking one out of a period: "the last business day of
    #: the month". Kept apart from ``business`` on purpose -- the target here can itself be
    #: relative ("next month"), and one flag read both ways turned "first working day of
    #: next month" into the next working day.
    pick_business_day: bool = False
    #: "this year to date", "Q3 to date", "March 2024 to date": from the start of the
    #: period up to and including today.
    through_today: bool = False
    #: First and last day of a run inside a month: "1-15 March" is ``(1, 15)``.
    day_span: tuple[int, int] | None = None
    #: A run of whole units inside the period: ``(index, count, unit)``. "the first week
    #: of April" is ``(1, 1, WEEK)``; "the last 3 months of the year" is ``(-1, 3, MONTH)``.
    sub_period: tuple[int, int, Grain] | None = None
    #: The period of this grain that holds the date: "the week of 5 October" is WEEK.
    within: Grain | None = None
    #: The seven days from the date: "week commencing 5 October".
    week_from: bool = False
    #: A weekday written with the date -- "Friday, 15 March 2024" -- checked against it
    #: rather than used to find it. Numbered as ``date.weekday()``.
    weekday: int | None = None
    #: Move the resolved period by whole units: "3 days before 15 March" is the 15th moved
    #: by ``(-3, DAY)``.
    shift: tuple[int, Grain] | None = None
    #: The nearest such month to today: -1 the last one, 0 this year's, +1 the next one.
    #: "last March", "this March", "next March".
    nearest: int | None = None
    #: First and last weekday of a run inside a week: "Monday to Friday last week" is
    #: ``(0, 4)``, "Friday last week" ``(4, 4)``.
    weekday_span: tuple[int, int] | None = None
    #: None => take it from configuration. Only relative periods can roll.
    anchor: Anchor | None = None
    #: Bounded by "since", which points to the past: with no year written, the latest such
    #: month or day that has begun. "from", "after" and the rest may point either way.
    since: bool = False

    @property
    def has_explicit_year(self) -> bool:
        return self.year is not None

    @property
    def is_relative(self) -> bool:
        """True when the period floats with ``today`` and so cannot take a year."""
        return self.nearest is not None or self.kind in (
            Kind.RELATIVE,
            Kind.AGO,
            Kind.THIS_PERIOD,
            Kind.DAY_KEYWORD,
            Kind.TO_DATE,
            Kind.WEEKDAY,
            Kind.WEEKEND,
        )

    def with_(self, **changes: object) -> Spec:
        """A copy with ``changes`` made. Field by field rather than dataclasses.replace,
        which goes through ``__init__`` and costs nearly twice as much; most matches make
        one or two."""
        if not _FIELD_NAMES.issuperset(changes):
            raise TypeError(f"Spec has no field {sorted(set(changes) - _FIELD_NAMES)}")
        new = object.__new__(Spec)
        for name in _FIELDS:
            _set(new, name, changes[name] if name in changes else getattr(self, name))
        return new


_FIELDS = tuple(f.name for f in fields(Spec))
_FIELD_NAMES = frozenset(_FIELDS)
_set = object.__setattr__
