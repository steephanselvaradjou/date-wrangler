"""Core value types.

:class:`DateRange` is half-open: ``end`` is the first day *outside* the range. That way
periods tile exactly (Q1.end == Q2.start), generated SQL is safe against TIMESTAMP columns,
and ``end=None`` has an obvious meaning. Use :attr:`DateRange.end_inclusive` for display.
"""

from __future__ import annotations

import calendar
import re
from collections.abc import Collection, Iterator, Sequence
from dataclasses import dataclass, field, fields, replace
from datetime import date, timedelta
from enum import Enum
from itertools import zip_longest

from .arith import DEFAULT_WEEKEND, DateRangeOverflow, add_months, count_business_days

__all__ = ["Grain", "Basis", "Anchor", "Mod", "SqlDialect", "DateRange", "DateMatch"]


class Grain(str, Enum):
    """Resolution the period was expressed at. Decides the GROUP BY bucket."""

    DAY = "day"
    WEEK = "week"
    MONTH = "month"
    QUARTER = "quarter"
    HALF = "half"
    YEAR = "year"


#: Grains from finest to coarsest. The ordering is a fact about the enum, so it lives here
#: rather than with any one caller: a range joining two resolutions takes the coarser, and
#: a range intersecting two takes the finer.
_GRAIN_ORDER: tuple[Grain, ...] = (
    Grain.DAY, Grain.WEEK, Grain.MONTH, Grain.QUARTER, Grain.HALF, Grain.YEAR,
)
_GRAIN_RANK: dict[Grain, int] = {g: i for i, g in enumerate(_GRAIN_ORDER)}


def grain_rank(g: Grain) -> int:
    """Position from finest (``DAY`` = 0) to coarsest (``YEAR``)."""
    return _GRAIN_RANK[g]


class Basis(str, Enum):
    """Which calendar a period was measured against."""

    FISCAL = "fiscal"
    CALENDAR = "calendar"


class Anchor(str, Enum):
    """Where a *relative* period's edges fall.

    ANCHORED snaps to whole calendar units: asked on 4 September, "last month" is
    1-31 August. ROLLING measures back from today instead: 8 August - 7 September.

    Anchored is the default because it is what reporting means, and because only whole
    units are comparable -- rolling months are 28 to 31 days long, so month-on-month
    stops being a like-for-like. Rolling is what you want for "the last 30 days of
    activity", where the cutoff is genuinely now.

    Orthogonal to :class:`Basis`, which picks the *calendar*, and to absolute vs relative,
    which is whether a period was named outright ("March 2024") or computed from today.
    """

    ANCHORED = "anchored"
    ROLLING = "rolling"


class Mod(str, Enum):
    """Open-ended and point-in-time qualifiers.

    UNTIL includes the named period, BEFORE excludes it: "until March" ends April 1st,
    "before March" ends March 1st.
    """

    SINCE = "since"
    UNTIL = "until"
    BEFORE = "before"
    AFTER = "after"
    AS_OF = "as_of"


#: How many months one unit of a grain spans. Week and day are not whole months.
_MONTHS_PER_GRAIN = {
    Grain.YEAR: 12,
    Grain.HALF: 6,
    Grain.QUARTER: 3,
    Grain.MONTH: 1,
}
_DAYS_PER_GRAIN = {
    Grain.WEEK: 7,
    Grain.DAY: 1,
}


def _advance(day: date, grain: Grain, periods: int) -> date:
    """``day`` moved by ``periods`` whole units of ``grain``.

    Month-based grains go through :func:`add_months`, so a quarter moves by three months
    rather than by an assumed 90 days -- which is the arithmetic callers get wrong.
    """
    months = _MONTHS_PER_GRAIN.get(grain)
    if months is not None:
        return add_months(day, months * periods)
    days = _DAYS_PER_GRAIN.get(grain)
    if days is None:
        raise ValueError(f"not a Grain: {grain!r}")
    try:
        return day + timedelta(days=days * periods)
    except (OverflowError, ValueError) as exc:
        raise DateRangeOverflow(
            f"{day.isoformat()} {periods:+} {grain.value}(s) falls outside the supported "
            f"year range"
        ) from exc


def _reaches(start: date, grain: Grain, periods: int) -> date | None:
    """``start`` moved ``periods`` units on, or None past the end of the calendar."""
    try:
        return _advance(start, grain, periods)
    except DateRangeOverflow:
        return None


def _units(start: date, end: date, grain: Grain) -> int:
    """How many units of ``grain`` from ``start`` it takes to reach ``end`` -- the number
    of buckets :meth:`DateRange.split` cuts, counted rather than built, so a range over
    centuries costs no more than a quarter."""
    days = _DAYS_PER_GRAIN.get(grain)
    if days is not None:
        return -(-(end - start).days // days)
    per = _MONTHS_PER_GRAIN[grain]
    months = (end.year - start.year) * 12 + end.month - start.month
    n = max(1, months // per)
    while n > 1 and (_reaches(start, grain, n - 1) or date.max) >= end:
        n -= 1
    while (_reaches(start, grain, n) or date.max) < end:
        n += 1
    return n


def _last_back(first: date, last: date, grain: Grain, periods: int) -> date:
    """The inclusive last day of a range from ``first`` to ``last``, moved back ``periods``
    units. In a range of whole months -- one starting on the 1st -- a month's last day stays
    a month's last day, so February 2025 a year back is all of February 2024. Days that
    only happen to end on a month's last keep their length: 22-28 February 2025 gives
    22-28 February 2024, not the 29th as well."""
    moved = _advance(last, grain, -periods)
    if (
        grain in _MONTHS_PER_GRAIN
        and first.day == 1
        and last.day == calendar.monthrange(last.year, last.month)[1]
    ):
        moved = moved.replace(day=calendar.monthrange(moved.year, moved.month)[1])
    return moved


#: A name needing no quotes anywhere: a letter or underscore, then word characters.
_PLAIN_IDENTIFIER = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")

#: Words common enough as column names to be worth quoting, and reserved somewhere that
#: matters. Deliberately not an exhaustive per-engine list: over-quoting one of these is
#: harmless now that quoting folds to the stored case, while missing a common one is not.
_RESERVED = frozenset({
    "all", "and", "any", "as", "asc", "begin", "between", "by", "case", "check", "column",
    "comment", "create", "cross", "current", "date", "day", "dec", "default", "desc",
    "distinct", "drop", "else", "end", "exists", "false", "from", "full", "group",
    "having", "in", "index", "inner", "insert", "interval", "into", "is", "join", "key",
    "left", "level", "like", "limit", "minus", "mode", "month", "natural", "not", "null",
    "number", "of", "offset", "on", "or", "order", "outer", "over", "partition",
    "percent", "primary", "range", "rank", "right", "row", "rows", "select", "session",
    "set", "size", "start", "table", "then", "time", "timestamp", "to", "true", "union",
    "unique", "update", "user", "using", "value", "values", "when", "where", "window",
    "with", "year",
})


@dataclass(frozen=True, slots=True)
class SqlDialect:
    """How one engine spells an identifier and a date literal.

    Two independent choices rather than a list of engine names, so an engine nobody here
    has heard of is still expressible, and the presets are only shorthand for a pair.

    ``literal`` matters more than it looks. A bare ``'2026-07-01'`` is implicitly converted
    on most engines, but Oracle converts it with the session's ``NLS_DATE_FORMAT`` --
    commonly ``DD-MON-RR`` -- so the same predicate raises there, or worse, parses to a
    different date. ``quote`` matters for the ordinary reason: ``order``, ``date`` and
    ``group`` are reserved words, and a column named with a space is unquotable text.
    """

    quote_open: str = ""
    quote_close: str = ""
    #: "plain" -> '2026-07-01'; "date" -> DATE '2026-07-01'; "cast" -> CAST(... AS DATE).
    literal: str = "plain"
    #: Which case the engine stores an *unquoted* identifier in: "upper" for Oracle,
    #: Snowflake, HANA and DB2, "lower" for Postgres and Redshift, "none" for the rest.
    folds: str = "none"
    #: Quote identifiers "always", or only when "needed". Needed is the safe default --
    #: see :meth:`identifier`.
    quoting: str = "needed"
    #: How ``quote_close`` is written inside of a quoted name: "doubled", as standard SQL has it,
    #: or after a "backslash", as BigQuery does.
    escapes: str = "doubled"

    def __post_init__(self) -> None:
        if self.literal not in ("plain", "date", "cast"):
            raise ValueError(
                f"SqlDialect.literal must be plain/date/cast, got {self.literal!r}"
            )
        if self.folds not in ("upper", "lower", "none"):
            raise ValueError(f"SqlDialect.folds must be upper/lower/none, got {self.folds!r}")
        if self.quoting not in ("always", "needed"):
            raise ValueError(
                f"SqlDialect.quoting must be always/needed, got {self.quoting!r}"
            )
        if self.escapes not in ("doubled", "backslash"):
            raise ValueError(
                f"SqlDialect.escapes must be doubled/backslash, got {self.escapes!r}"
            )
        if bool(self.quote_open) != bool(self.quote_close):
            raise ValueError("SqlDialect needs both quote characters, or neither")

    def identifier(self, column: str) -> str:
        """``column``, quoted for this engine only where quoting is actually required.

        **Quoting everything is not safe.** Oracle, Snowflake, HANA and DB2 store an
        unquoted name in upper case, so ``CREATE TABLE t (claim_date DATE)`` holds
        ``CLAIM_DATE`` and the quoted ``"claim_date"`` is an invalid identifier. Bare
        ``claim_date`` is correct on every engine, so a plain name is left alone.

        A name that *needs* quoting falls in two groups, and they are not treated alike.
        One that is not a plain identifier at all -- a space, a hyphen, a leading digit --
        must have been created quoted, so it is quoted exactly as given. One that is plain
        but happens to be a reserved word was almost certainly created unquoted, so it is
        folded to the case the engine stored it in: ``"DATE"`` on Oracle, ``"date"`` on
        Postgres.

        A qualified name is quoted part by part. ``m.claim_date`` is a table and a column,
        not one column with a dot in its name, and quoting it whole produces SQL that
        looks right and refers to nothing.
        """
        return ".".join(self._one(part) for part in column.split("."))

    def _one(self, part: str) -> str:
        if not self.quote_open:
            return part
        plain = _PLAIN_IDENTIFIER.match(part) is not None
        if self.quoting == "needed" and plain and part.lower() not in _RESERVED:
            return part
        if plain:
            # Quoted only because it is reserved, so match how an unquoted CREATE stored it.
            part = part.upper() if self.folds == "upper" else (
                part.lower() if self.folds == "lower" else part
            )
        if self.escapes == "backslash":
            inner = part.replace("\\", "\\\\").replace(self.quote_close, "\\" + self.quote_close)
        else:
            inner = part.replace(self.quote_close, self.quote_close * 2)
        return f"{self.quote_open}{inner}{self.quote_close}"

    def date_literal(self, day: date) -> str:
        iso = day.isoformat()
        if self.literal == "date":
            return f"DATE '{iso}'"
        if self.literal == "cast":
            return f"CAST('{iso}' AS DATE)"
        return f"'{iso}'"

    # ---- presets ------------------------------------------------------------

    @classmethod
    def plain(cls) -> SqlDialect:
        """No quoting, bare literals. What :meth:`DateRange.sql` has always emitted."""
        return cls()

    @classmethod
    def ansi(cls) -> SqlDialect:
        return cls('"', '"', "date")

    @classmethod
    def postgres(cls) -> SqlDialect:
        return cls('"', '"', "date", folds="lower")

    @classmethod
    def oracle(cls) -> SqlDialect:
        return cls('"', '"', "date", folds="upper")

    @classmethod
    def snowflake(cls) -> SqlDialect:
        return cls('"', '"', "date", folds="upper")

    @classmethod
    def redshift(cls) -> SqlDialect:
        """Postgres's rules: Redshift stores every name in lower case, quoted or not."""
        return cls('"', '"', "date", folds="lower")

    @classmethod
    def tsql(cls) -> SqlDialect:
        """SQL Server and Fabric. Brackets, and CAST rather than a DATE literal."""
        return cls("[", "]", "cast")

    @classmethod
    def fabric(cls) -> SqlDialect:
        """A Fabric Warehouse or SQL analytics endpoint, which speak T-SQL: :meth:`tsql`.

        Its default collation is case-sensitive, and T-SQL never folds a name, so a name
        quoted here keeps the case it was given. Spark SQL in a Fabric notebook is
        :meth:`databricks`.
        """
        return cls.tsql()

    @classmethod
    def mysql(cls) -> SqlDialect:
        return cls("`", "`", "plain")

    @classmethod
    def bigquery(cls) -> SqlDialect:
        return cls("`", "`", "date", escapes="backslash")

    @classmethod
    def databricks(cls) -> SqlDialect:
        """Databricks and Spark SQL: backticks, and names matched in any case."""
        return cls("`", "`", "date")

    @classmethod
    def hana(cls) -> SqlDialect:
        """SAP HANA: names stored in upper case, as on Oracle, and a CAST literal.

        HANA documents its typed literal only as ``DATE'2026-07-01'``, with no space, so
        the standard CAST is written instead, with the string in HANA's default date
        format, YYYY-MM-DD.
        """
        return cls('"', '"', "cast", folds="upper")

    @classmethod
    def sqlite(cls) -> SqlDialect:
        return cls('"', '"', "plain")


def _restore(self: SqlDialect, state: Sequence[str]) -> None:
    """From a pickle, where one of 2.8.0 has no ``escapes``, its last field."""
    for one, value in zip_longest(fields(self), state, fillvalue="doubled"):
        object.__setattr__(self, one.name, value)  # type: ignore[union-attr]


# Here and not in the class, where Python 3.10 puts its own in its place.
SqlDialect.__setstate__ = _restore  # type: ignore[attr-defined]


#: What :meth:`DateRange.sql` uses when none is given: exactly the previous output.
_PLAIN_SQL = SqlDialect()


# An unbounded start is -infinity and an unbounded end is +infinity, so which of the four
# helpers to reach for depends on whether you are narrowing or widening. Spelling them out
# separately beats one clever function, because getting the infinity backwards turns
# "since March" into "nothing at all" without raising anything.


def _later(a: date | None, b: date | None) -> date | None:
    """The later of two starts, where None means -infinity."""
    if a is None:
        return b
    if b is None:
        return a
    return max(a, b)


def _earlier(a: date | None, b: date | None) -> date | None:
    """The earlier of two ends, where None means +infinity."""
    if a is None:
        return b
    if b is None:
        return a
    return min(a, b)


def _earlier_start(a: date | None, b: date | None) -> date | None:
    """The earlier of two starts. Unbounded wins, since nothing precedes -infinity."""
    return None if a is None or b is None else min(a, b)


def _later_end(a: date | None, b: date | None) -> date | None:
    """The later of two ends. Unbounded wins, since nothing follows +infinity."""
    return None if a is None or b is None else max(a, b)


@dataclass(frozen=True, slots=True)
class DateRange:
    """A half-open date interval ``[start, end)``, either end optionally unbounded."""

    start: date | None
    end: date | None
    grain: Grain
    basis: Basis = Basis.CALENDAR
    mod: Mod | None = None
    #: Only meaningful for a relative period; an absolute one like "March 2024" is always
    #: ANCHORED, since it names its own edges.
    anchor: Anchor = Anchor.ANCHORED
    #: True for units counted from the first day of a period -- "week 3 of FY25", "the 2nd
    #: week of January", "the first 2 months of FY25" -- rather than on the calendar's own
    #: grid, as "W12" and "last week" are. Both kinds of week are Monday to Sunday often
    #: enough to look alike, but a year earlier they part: :meth:`year_earlier` takes the
    #: same position in the earlier period for this one, 52 weeks back for the other.
    #: Left out of equality, so ranges on the same days stay equal whichever they are.
    counted_in_period: bool = field(default=False, compare=False, repr=False)

    def __post_init__(self) -> None:
        if self.start is not None and self.end is not None and self.end < self.start:
            raise ValueError(
                f"end {self.end} precedes start {self.start}; a DateRange must not be inverted"
            )

    # ---- bounds -------------------------------------------------------------

    @property
    def is_bounded(self) -> bool:
        """True when both ends are known, i.e. the range is safe to query directly."""
        return self.start is not None and self.end is not None

    @property
    def is_empty(self) -> bool:
        """True for a zero-width range. Half-open means start == end contains nothing."""
        return self.is_bounded and self.start == self.end

    @property
    def end_inclusive(self) -> date | None:
        """The last day *inside* the range, for display. None when unbounded above."""
        return None if self.end is None else self.end - timedelta(days=1)

    @property
    def days(self) -> int | None:
        """Number of days covered, or None when either end is unbounded."""
        if self.start is None or self.end is None:
            return None
        return (self.end - self.start).days

    def business_days(
        self,
        *,
        weekend: Sequence[int] = DEFAULT_WEEKEND,
        holidays: Collection[date] = (),
    ) -> int | None:
        """Working days in the range, or None when either end is unbounded.

        Takes the calendar as arguments rather than reading configuration, for the same
        reason :meth:`split` does: a range does not carry one, and the answer should not
        depend on settings that are not visible at the call site. Pass the same
        ``weekend`` and ``holidays`` as the :class:`WranglerConfig` you parsed with.
        """
        if self.start is None or self.end is None:
            return None
        return count_business_days(self.start, self.end, weekend, holidays)

    # ---- operations ---------------------------------------------------------

    def __contains__(self, item: date | DateRange) -> bool:
        """``day in r``, and also ``smaller in bigger`` for a whole range."""
        if isinstance(item, DateRange):
            return self.covers(item)
        below = self.start is not None and item < self.start
        above = self.end is not None and item >= self.end
        return not (below or above)

    def clamp(self, lo: date | None = None, hi: date | None = None) -> DateRange:
        """Close off unbounded ends against a window you supply.

        We never guess whether "since March" means "up to today" or "for all time", so
        ``end`` stays None until you say. Existing bounds are tightened, never widened.
        """
        start, end = self.start, self.end
        if lo is not None:
            start = lo if start is None else max(start, lo)
        if hi is not None:
            end = hi if end is None else min(end, hi)
        if start is not None and end is not None and end < start:
            end = start
        return replace(self, start=start, end=end)

    # ---- algebra ------------------------------------------------------------
    #
    # An unbounded end is treated as an infinity throughout, which is the only reading that
    # makes "since March" compose. Results take the finer grain, because an intersection is
    # never longer than the shorter side, and a calendar-neutral basis and anchor where the
    # two disagree -- so `a & b` and `b & a` are the same range in every field.

    def _meta(self, other: DateRange) -> tuple[Grain, Basis, Anchor]:
        grain = min(self.grain, other.grain, key=grain_rank)
        basis = self.basis if self.basis is other.basis else Basis.CALENDAR
        anchor = self.anchor if self.anchor is other.anchor else Anchor.ANCHORED
        return grain, basis, anchor

    def overlaps(self, other: DateRange) -> bool:
        """Whether the two share at least one day. An empty range overlaps nothing."""
        if self.is_empty or other.is_empty:
            return False
        starts_before_other_ends = (
            self.start is None or other.end is None or self.start < other.end
        )
        other_starts_before_self_ends = (
            other.start is None or self.end is None or other.start < self.end
        )
        return starts_before_other_ends and other_starts_before_self_ends

    def covers(self, other: DateRange) -> bool:
        """Whether every day of ``other`` is also in this range."""
        if other.is_empty:
            return True
        after_start = self.start is None or (
            other.start is not None and other.start >= self.start
        )
        before_end = self.end is None or (other.end is not None and other.end <= self.end)
        return after_start and before_end

    def intersection(self, other: DateRange) -> DateRange:
        """The days in both. Disjoint ranges give an empty range, not an error.

            >>> q1 = DateRange(date(2024, 1, 1), date(2024, 4, 1), Grain.QUARTER)
            >>> since = DateRange(date(2024, 2, 1), None, Grain.MONTH, mod=Mod.SINCE)
            >>> str(q1 & since)
            '2024-02-01 .. 2024-03-31 (60 days)'

        This is the general form of :meth:`clamp`, which is intersection against a window
        you write out by hand. Use ``is_empty`` on the result rather than checking for
        ``None``, so a chain of intersections keeps working.
        """
        start = _later(self.start, other.start)
        end = _earlier(self.end, other.end)
        if start is not None and end is not None and end < start:
            end = start  # disjoint: an empty range, positioned where they failed to meet
        grain, basis, anchor = self._meta(other)
        return DateRange(start, end, grain, basis, None, anchor)

    def hull(self, other: DateRange) -> DateRange:
        """The smallest range covering both, gap included.

        Named rather than spelled ``|`` because for ranges that do not meet this is a
        deliberate widening: the hull of Q1 and Q3 quietly contains Q2. :meth:`union`
        refuses that case; this one is how you ask for it anyway.
        """
        if self.is_empty:
            return other
        if other.is_empty:
            return self
        grain, basis, anchor = self._meta(other)
        return DateRange(
            _earlier_start(self.start, other.start),
            _later_end(self.end, other.end),
            grain,
            basis,
            None,
            anchor,
        )

    def union(self, other: DateRange) -> DateRange:
        """The two joined into one range. Raises if they neither overlap nor touch.

        A union that spans a gap is not a range, it is two of them, and quietly returning
        the hull is how "Q1 and Q3" comes to include Q2. Call :meth:`hull` if the widening
        is what you want, or keep the two ranges apart.
        """
        if self.is_empty:
            return other
        if other.is_empty:
            return self
        if not (self.overlaps(other) or self._touches(other)):
            raise ValueError(
                f"{self} and {other} do not meet, so their union is not a single range; "
                f"use hull() to widen over the gap"
            )
        return self.hull(other)

    def _touches(self, other: DateRange) -> bool:
        """Whether the two are adjacent with no day between. Half-open makes this exact."""
        return (self.end is not None and self.end == other.start) or (
            other.end is not None and other.end == self.start
        )

    def difference(self, other: DateRange) -> list[DateRange]:
        """The days in this range but not in ``other``.

        Returns nothing when ``other`` swallows this range, one range when it bites off an
        end, and *two* when it takes a piece out of the middle -- which is why this is a
        list and not an operator.
        """
        if self.is_empty:
            return []
        if not self.overlaps(other):
            return [self]
        grain, basis, anchor = self._meta(other)
        pieces = []
        if other.start is not None and (self.start is None or self.start < other.start):
            pieces.append(DateRange(self.start, other.start, grain, basis, None, anchor))
        if other.end is not None and (self.end is None or other.end < self.end):
            pieces.append(DateRange(other.end, self.end, grain, basis, None, anchor))
        return pieces

    def __and__(self, other: DateRange) -> DateRange:
        return self.intersection(other)

    def __or__(self, other: DateRange) -> DateRange:
        return self.union(other)

    def shift(self, periods: int, grain: Grain | None = None) -> DateRange:
        """This range moved by ``periods`` whole units, for period-over-period comparison.

        The default unit is the range's own :attr:`grain`, so ``shift(-1)`` on a quarter is
        the previous quarter. Pass ``grain`` to step by something else: the comparison
        everyone actually wants is the same period a year earlier, which is
        ``shift(-1, Grain.YEAR)`` whatever the range happens to be.

            >>> q = DateRange(date(2024, 4, 1), date(2024, 7, 1), Grain.QUARTER, Basis.FISCAL)
            >>> q.shift(-1).start
            datetime.date(2024, 1, 1)
            >>> q.shift(-1, Grain.YEAR).start
            datetime.date(2023, 4, 1)

        Length is preserved, and both ends move together, so this stays correct where hand
        rolled arithmetic does not: ``- timedelta(days=90)`` drifts because quarters are
        90 to 92 days, ``- timedelta(days=365)`` breaks across a leap year, and
        ``replace(year=...)`` raises on 29 February.

        Basis is carried along rather than recomputed, which is what makes a fiscal shift
        right: a fiscal Q1 starts on a fiscal boundary already, so stepping back three
        months lands on fiscal Q4 of the year before. An unbounded end stays unbounded, so
        ``shift`` on "since March" gives "since February".
        """
        step = self.grain if grain is None else grain
        return replace(
            self,
            start=None if self.start is None else _advance(self.start, step, periods),
            end=None if self.end is None else _advance(self.end, step, periods),
        )

    def previous(self) -> DateRange:
        """The period just before this one, as long, for a period-over-period comparison.

        A range of whole units steps back by its own length in its own units, and ends
        where this one starts: Q1 FY26 gives Q4 FY25, "last 3 months" the three before
        them, "last 30 days" the thirty before.

            >>> q1 = DateRange(date(2025, 4, 1), date(2025, 7, 1), Grain.QUARTER, Basis.FISCAL)
            >>> str(q1.previous())
            '2025-01-01 .. 2025-03-31 (90 days)'

        A period cut short -- month, quarter or year to date -- gives the same stretch of
        the one before, the usual like-for-like: 1-17 November gives 1-17 October, and
        1-30 March gives all of February, the days February has. Anything else, such as
        "15 March to last month", gives as many days again, just before it.

        Raises ValueError for a range with an open end, which has no period of the same
        length before it, and for an empty one, which has no length.
        """
        if self.start is None or self.end is None:
            raise ValueError("an open-ended DateRange has no period before it; clamp() it first")
        if self.start >= self.end:
            raise ValueError("an empty DateRange has no period before it")
        units = _units(self.start, self.end, self.grain)
        if _reaches(self.start, self.grain, units) == self.end:
            return replace(self, start=_advance(self.start, self.grain, -units), end=self.start)
        if units == 1:
            last = self.end - timedelta(days=1)
            return replace(
                self,
                start=_advance(self.start, self.grain, -1),
                end=_last_back(self.start, last, self.grain, 1) + timedelta(days=1),
            )
        length = self.end - self.start
        try:
            start = self.start - length
        except OverflowError as exc:
            raise DateRangeOverflow(f"the {length.days} days before {self.start} start "
                                    "outside the supported year range") from exc
        return replace(self, start=start, end=self.start, grain=Grain.DAY)

    def year_earlier(self) -> DateRange:
        """The same period a year before, for a year-on-year comparison.

        A week on the calendar's grid -- "last week", "W12 2026", "week ending 6 March" --
        goes back 52 weeks, so it is still a week from the same weekday: the one a report
        grouping by weeks has. Everything else takes the same dates a year back, and that
        includes a week counted from a period's first day (see :attr:`counted_in_period`):
        "week 3 of FY25" gives week 3 of FY24. The first and last days move a year each:
        29 February becomes the 28th, 28 February 2028 stays the 28th, and a month's last
        day stays its month's last, so all of February 2025 gives all of February 2024.

            >>> w = DateRange(date(2026, 3, 16), date(2026, 3, 23), Grain.WEEK)
            >>> str(w.year_earlier())
            '2025-03-17 .. 2025-03-23 (7 days)'

        Raises ValueError for a range with an open end, as :meth:`previous` does.
        """
        if self.start is None or self.end is None:
            raise ValueError("an open-ended DateRange has no year-earlier period; clamp() it first")
        if (
            self.grain is Grain.WEEK
            and self.anchor is Anchor.ANCHORED
            and not self.counted_in_period
        ):
            return self.shift(-52, Grain.WEEK)
        if self.start >= self.end:
            return self.shift(-1, Grain.YEAR)
        # The inclusive last day, not the exclusive end: a range ending on 28 February 2028
        # ends before 29 February, and moving that a year back gave 28 February 2027 -- a
        # day short, and an empty range for the 28th alone.
        last = _last_back(self.start, self.end - timedelta(days=1), Grain.YEAR, 1)
        return replace(
            self, start=_advance(self.start, Grain.YEAR, -1), end=last + timedelta(days=1)
        )

    def split(self, grain: Grain) -> list[DateRange]:
        """This range cut into consecutive buckets of ``grain``, for a GROUP BY axis.

        Parsing gives one range; a chart or a report needs one row per bucket.

            >>> r = DateRange(date(2025, 6, 1), date(2025, 9, 1), Grain.MONTH)
            >>> [str(b) for b in r.split(Grain.MONTH)]
            ['2025-06-01 .. 2025-06-30 (30 days)',
             '2025-07-01 .. 2025-07-31 (31 days)',
             '2025-08-01 .. 2025-08-31 (31 days)']

        The buckets tile exactly -- each one's ``end`` is the next one's ``start`` -- so
        they partition the range with no gap and no overlap, and ``sql()`` on each is a
        safe predicate for that bucket alone.

        **The grid starts at** :attr:`start`, not at a calendar boundary. For everything
        the parser produces at an aligned grain that is the same thing, because the range
        already begins on one: a fiscal year splits into its own fiscal quarters, a
        calendar month into calendar weeks-from-the-1st. It also means the answer never
        depends on a fiscal calendar or a week-start setting that this range does not
        carry. For a range that starts mid-unit -- a rolling period, or "the last 45 days"
        -- the buckets are measured from its start instead of snapping outwards, so the
        result never covers a day the range did not.

        Only the final bucket can be short, and :attr:`days` says by how much. A range
        shorter than one bucket comes back as a single truncated bucket; an empty range
        comes back empty. Raises if either end is unbounded -- clamp it first, since only
        you know what "since March" should stop at.
        """
        if self.start is None or self.end is None:
            raise ValueError("cannot split an unbounded DateRange; clamp() it first")
        buckets: list[DateRange] = []
        cursor, periods = self.start, 1
        while cursor < self.end:
            try:
                edge = _advance(self.start, grain, periods)
            except DateRangeOverflow:
                edge = self.end  # the last bucket runs off the end of the calendar
            if edge > self.end:
                edge = self.end
            buckets.append(
                DateRange(cursor, edge, grain, self.basis, None, self.anchor)
            )
            cursor, periods = edge, periods + 1
        return buckets

    def iter_days(self) -> Iterator[date]:
        """Every day in the range. Raises if either end is unbounded."""
        if self.start is None or self.end is None:
            raise ValueError("cannot iterate an unbounded DateRange; clamp() it first")
        day, stop = self.start, self.end
        while day < stop:
            yield day
            day += timedelta(days=1)

    def sql(
        self,
        column: str,
        *,
        inclusive: bool = False,
        dialect: SqlDialect | None = None,
    ) -> str:
        """A SQL predicate for this range, covering all four bound states.

        The default closes the upper bound with ``<`` against the day *after* the range,
        which is correct whatever the column holds. ``inclusive=True`` closes it with
        ``<=`` against the last day instead -- the way the predicate is usually written by
        hand, and **only correct when the column is a DATE**:

            >>> q2 = DateRange(date(2025, 4, 1), date(2025, 7, 1), Grain.QUARTER)
            >>> q2.sql("order_date")
            "order_date >= '2025-04-01' AND order_date < '2025-07-01'"
            >>> q2.sql("order_date", inclusive=True)
            "order_date >= '2025-04-01' AND order_date <= '2025-06-30'"

        SQL reads a bare ``'2025-06-30'`` as ``'2025-06-30 00:00:00'``, the first instant
        of the day rather than the day. On a TIMESTAMP or DATETIME column ``<=`` therefore
        keeps only rows stamped exactly midnight and silently drops the rest of the last
        day -- which is most of it. Pass ``inclusive=True`` only when you know the column
        carries no time.

        ``dialect`` quotes the identifier and spells the literal for one engine. The
        default quotes nothing and writes a bare string, which is what this method has
        always emitted and what most engines accept:

            >>> q2.sql("order date", dialect=SqlDialect.tsql())
            "[order date] >= CAST('2025-04-01' AS DATE) AND ..."
        """
        d = dialect if dialect is not None else _PLAIN_SQL
        col = d.identifier(column)
        parts = []
        if self.start is not None:
            parts.append(f"{col} >= {d.date_literal(self.start)}")
        if self.end is not None:
            if inclusive:
                last = self.end_inclusive
                assert last is not None
                parts.append(f"{col} <= {d.date_literal(last)}")
            else:
                parts.append(f"{col} < {d.date_literal(self.end)}")
        return " AND ".join(parts) if parts else "TRUE"

    # ---- serialisation ------------------------------------------------------

    def to_dict(self) -> dict[str, object]:
        """A JSON-ready dict. Dates become ISO strings, enums their values.

        ``end`` stays the exclusive bound, because this is the machine-facing form and
        round-tripping has to be exact. ``end_inclusive`` is alongside it for anything
        that will be shown to a person, so neither side has to recompute it.
        """
        out: dict[str, object] = {
            "start": self.start.isoformat() if self.start else None,
            "end": self.end.isoformat() if self.end else None,
            "end_inclusive": self.end_inclusive.isoformat() if self.end_inclusive else None,
            "days": self.days,
            "grain": self.grain.value,
            "basis": self.basis.value,
            "mod": self.mod.value if self.mod else None,
            "anchor": self.anchor.value,
        }
        if self.counted_in_period:
            out["counted_in_period"] = True  # only where it is, so every other dict is as before
        return out

    @classmethod
    def from_dict(cls, data: dict[str, object]) -> DateRange:
        """Rebuild a range from :meth:`to_dict`. Derived keys are ignored."""

        def day(key: str) -> date | None:
            raw = data.get(key)
            return None if raw is None else date.fromisoformat(str(raw))

        return cls(
            start=day("start"),
            end=day("end"),
            grain=Grain(data["grain"]),
            basis=Basis(data.get("basis", Basis.CALENDAR)),
            mod=None if data.get("mod") is None else Mod(data["mod"]),
            anchor=Anchor(data.get("anchor", Anchor.ANCHORED)),
            counted_in_period=data.get("counted_in_period") is True,
        )

    def __str__(self) -> str:
        """The range as a person reads it, with the last day *inside* it.

        ``repr`` still shows the stored fields, exclusive ``end`` and all. This is the one
        people see, and the half-open form read as an off-by-one every time: "today"
        printing as ``[2025-09-04, 2025-09-05)`` looks like two days however correct the
        bracket is.
        """
        if self.is_empty:
            assert self.start is not None
            return f"empty at {self.start.isoformat()}"
        last = self.end_inclusive
        if self.start is None:
            return "any date" if last is None else f"up to {last.isoformat()}"
        if last is None:
            return f"{self.start.isoformat()} onwards"
        if last == self.start:
            return f"{self.start.isoformat()} (1 day)"
        return f"{self.start.isoformat()} .. {last.isoformat()} ({self.days} days)"


@dataclass(frozen=True, slots=True)
class DateMatch:
    """A resolved range plus where it came from. ``span`` indexes the original text."""

    range: DateRange
    text: str
    span: tuple[int, int]
    confidence: float = 1.0
    #: Dates named together share a group: "Q1 and Q3", "2019 versus 2020". Groups are
    #: numbered from 0 in the order they appear, and a date on its own has one to itself,
    #: so two dates in different sentences of one question are never taken as compared.
    group: int = 0
    #: How this match is joined to the one before it in its group: "list" for and, & or a
    #: comma; "compare" for vs, versus, against or compared to; "range" for a span that
    #: could not be made, which the diagnostics explain. None for the first in a group.
    joined_by: str | None = None
    #: The two periods a span was made from, each as it reads on its own: "from 2012 to
    #: 2013" is 2012 and 2013, "1-15 March" the 1st and the 15th. "YTD to March 2024" is
    #: the year to date as it stood then, and March 2024. None for anything else.
    endpoints: tuple[DateRange, DateRange] | None = None

    @property
    def start(self) -> date | None:
        return self.range.start

    @property
    def end(self) -> date | None:
        return self.range.end

    def to_dict(self) -> dict[str, object]:
        """A JSON-ready dict, including where in the text the match came from."""
        return {
            "text": self.text,
            "span": list(self.span),
            "confidence": self.confidence,
            "range": self.range.to_dict(),
            "group": self.group,
            "joined_by": self.joined_by,
            "endpoints": (
                None if self.endpoints is None else [e.to_dict() for e in self.endpoints]
            ),
        }

    @classmethod
    def from_dict(cls, data: dict[str, object]) -> DateMatch:
        span = data["span"]
        if not isinstance(span, (list, tuple)):
            raise TypeError(f"span must be a [start, end] pair, not {type(span).__name__}")
        ends = data.get("endpoints")
        joined = data.get("joined_by")
        return cls(
            range=DateRange.from_dict(data["range"]),  # type: ignore[arg-type]
            text=str(data["text"]),
            span=(int(span[0]), int(span[1])),
            confidence=float(data.get("confidence", 1.0)),  # type: ignore[arg-type]
            group=int(data.get("group", 0)),  # type: ignore[call-overload]
            joined_by=None if joined is None else str(joined),
            endpoints=(
                None
                if not isinstance(ends, (list, tuple))
                else (DateRange.from_dict(ends[0]), DateRange.from_dict(ends[1]))
            ),
        )
