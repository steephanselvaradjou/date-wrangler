"""Core value types. What they work out is worked out by the Rust core.

:class:`DateRange` is half-open: ``end`` is the first day *outside* the range. That way
periods tile exactly (Q1.end == Q2.start), generated SQL is safe against TIMESTAMP columns,
and ``end=None`` has an obvious meaning. Use :attr:`DateRange.end_inclusive` for display.
"""

from __future__ import annotations

import json
from collections.abc import Collection, Iterator, Sequence
from dataclasses import dataclass, field
from datetime import date, datetime
from enum import Enum

from . import _core
from ._core import DEFAULT_WEEKEND

__all__ = [
    "Grain", "Basis", "Anchor", "Mod", "SqlDialect", "DateRange", "DateMatch", "Diagnostic",
    "UnresolvableSpec", "DateRangeOverflow",
]  # fmt: skip


class UnresolvableSpec(ValueError):
    """Words that name no period that can be worked out, such as 30 February."""


class DateRangeOverflow(ValueError):
    """Raised when a period falls outside the range ``datetime.date`` can represent."""


class Grain(str, Enum):
    """Resolution the period was expressed at. Decides the GROUP BY bucket."""

    DAY = "day"
    WEEK = "week"
    MONTH = "month"
    QUARTER = "quarter"
    HALF = "half"
    YEAR = "year"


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

    def __post_init__(self) -> None:
        _core.check_dialect(self)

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
        return _core.sql_identifier(self, column)

    def date_literal(self, day: date) -> str:
        return _core.sql_date(self, day)

    # ---- presets ------------------------------------------------------------

    @classmethod
    def plain(cls) -> SqlDialect:
        """No quoting, bare literals. What :meth:`DateRange.sql` has always emitted."""
        return cls(*_core.preset_dialect("plain"))

    @classmethod
    def ansi(cls) -> SqlDialect:
        return cls(*_core.preset_dialect("ansi"))

    @classmethod
    def postgres(cls) -> SqlDialect:
        return cls(*_core.preset_dialect("postgres"))

    @classmethod
    def oracle(cls) -> SqlDialect:
        return cls(*_core.preset_dialect("oracle"))

    @classmethod
    def snowflake(cls) -> SqlDialect:
        return cls(*_core.preset_dialect("snowflake"))

    @classmethod
    def redshift(cls) -> SqlDialect:
        """Postgres's rules: Redshift stores every name in lower case, quoted or not."""
        return cls(*_core.preset_dialect("redshift"))

    @classmethod
    def tsql(cls) -> SqlDialect:
        """SQL Server and Fabric. Brackets, and CAST rather than a DATE literal."""
        return cls(*_core.preset_dialect("tsql"))

    @classmethod
    def fabric(cls) -> SqlDialect:
        """A Fabric Warehouse or SQL analytics endpoint, which speak T-SQL: :meth:`tsql`.

        Its default collation is case-sensitive, and T-SQL never folds a name, so a name
        quoted here keeps the case it was given. Spark SQL in a Fabric notebook is
        :meth:`databricks`.
        """
        return cls(*_core.preset_dialect("fabric"))

    @classmethod
    def mysql(cls) -> SqlDialect:
        return cls(*_core.preset_dialect("mysql"))

    @classmethod
    def bigquery(cls) -> SqlDialect:
        return cls(*_core.preset_dialect("bigquery"))

    @classmethod
    def databricks(cls) -> SqlDialect:
        """Databricks and Spark SQL: backticks, and names matched in any case."""
        return cls(*_core.preset_dialect("databricks"))

    @classmethod
    def hana(cls) -> SqlDialect:
        """SAP HANA: names stored in upper case, as on Oracle, and a CAST literal.

        HANA documents its typed literal only as ``DATE'2026-07-01'``, with no space, so
        the standard CAST is written instead, with the string in HANA's default date
        format, YYYY-MM-DD.
        """
        return cls(*_core.preset_dialect("hana"))

    @classmethod
    def sqlite(cls) -> SqlDialect:
        return cls(*_core.preset_dialect("sqlite"))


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
        return _core.end_inclusive(self)

    @property
    def days(self) -> int | None:
        """Number of days covered, or None when either end is unbounded."""
        return _core.days(self)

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
        return _core.business_days(self, weekend, holidays)

    # ---- operations ---------------------------------------------------------

    def __contains__(self, item: date | DateRange) -> bool:
        """``day in r``, and also ``smaller in bigger`` for a whole range."""
        if isinstance(item, DateRange):
            return self.covers(item)
        if isinstance(item, datetime):
            raise TypeError("a DateRange holds days: ask for the date() of a datetime")
        return _core.contains(self, item)

    def clamp(self, lo: date | None = None, hi: date | None = None) -> DateRange:
        """Close off unbounded ends against a window you supply.

        We never guess whether "since March" means "up to today" or "for all time", so
        ``end`` stays None until you say. Existing bounds are tightened, never widened.
        """
        return _core.clamp(self, lo, hi)

    # ---- algebra ------------------------------------------------------------
    #
    # An unbounded end is an infinity throughout. Results take the finer grain, and the plain
    # basis and anchor where the two disagree, so `a & b` and `b & a` are the same range.

    def overlaps(self, other: DateRange) -> bool:
        """Whether the two share at least one day. An empty range overlaps nothing."""
        return _core.overlaps(self, other)

    def covers(self, other: DateRange) -> bool:
        """Whether every day of ``other`` is also in this range."""
        return _core.covers(self, other)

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
        return _core.intersection(self, other)

    def hull(self, other: DateRange) -> DateRange:
        """The smallest range covering both, gap included.

        Named rather than spelled ``|`` because for ranges that do not meet this is a
        deliberate widening: the hull of Q1 and Q3 quietly contains Q2. :meth:`union`
        refuses that case; this one is how you ask for it anyway.
        """
        return _core.hull(self, other)

    def union(self, other: DateRange) -> DateRange:
        """The two joined into one range. Raises if they neither overlap nor touch.

        A union that spans a gap is not a range, it is two of them, and quietly returning
        the hull is how "Q1 and Q3" comes to include Q2. Call :meth:`hull` if the widening
        is what you want, or keep the two ranges apart.
        """
        return _core.union(self, other)


    def difference(self, other: DateRange) -> list[DateRange]:
        """The days in this range but not in ``other``.

        Returns nothing when ``other`` swallows this range, one range when it bites off an
        end, and *two* when it takes a piece out of the middle -- which is why this is a
        list and not an operator.
        """
        return _core.difference(self, other)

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
        return _core.shift(self, periods, grain)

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
        return _core.previous(self)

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
        return _core.year_earlier(self)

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
        return _core.split(self, grain)

    def iter_days(self) -> Iterator[date]:
        """Every day in the range. Raises if either end is unbounded."""
        return _core.iter_days(self)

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
        return _core.sql(self, column, inclusive, dialect)

    # ---- serialisation ------------------------------------------------------

    def to_dict(self) -> dict[str, object]:
        """A JSON-ready dict. Dates become ISO strings, enums their values.

        ``end`` stays the exclusive bound, because this is the machine-facing form and
        round-tripping has to be exact. ``end_inclusive`` is alongside it for anything
        that will be shown to a person, so neither side has to recompute it.
        """
        out: dict[str, object] = json.loads(_core.range_to_json(self))
        return out

    @classmethod
    def from_dict(cls, data: dict[str, object]) -> DateRange:
        """Rebuild a range from :meth:`to_dict`. Derived keys are ignored."""
        return _core.range_from_json(json.dumps(data, default=str))

    def __str__(self) -> str:
        """The range as a person reads it, with the last day *inside* it.

        ``repr`` still shows the stored fields, exclusive ``end`` and all. This is the one
        people see, and the half-open form read as an off-by-one every time: "today"
        printing as ``[2025-09-04, 2025-09-05)`` looks like two days however correct the
        bracket is.
        """
        return _core.to_text(self)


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
        return _core.match_from_json(json.dumps(data, default=str))


@dataclass(frozen=True, slots=True)
class Diagnostic:
    """A fragment that looked like a date but could not be resolved."""

    text: str
    span: tuple[int, int]
    rule: str
    reason: str
