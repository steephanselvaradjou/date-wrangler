"""Reading the dates in a text. The rules are in the Rust core; here are Python's values."""

from __future__ import annotations

from collections.abc import Callable
from datetime import date, datetime, tzinfo
from typing import Any

from . import _core
from ._core import YEAR_GUESSED
from .config import DEFAULT_CONFIG, WranglerConfig
from .types import Basis, DateMatch, DateRange, Diagnostic, Grain

__all__ = [
    "parse", "parse_one", "substitute", "diagnose", "describe", "period_of", "Diagnostic",
    "YEAR_GUESSED",
]  # fmt: skip


def _text(text: object) -> str:
    if not isinstance(text, str):
        raise TypeError(f"text must be a str, got {type(text).__name__}")
    return text


def _settings(config: object) -> WranglerConfig:
    if config is None:
        return DEFAULT_CONFIG
    if not isinstance(config, WranglerConfig):
        raise TypeError(f"config must be a WranglerConfig, got {type(config).__name__}")
    return config


def _resolve_today(today: date | datetime | None, tz: tzinfo | None) -> date:
    """Work out which day "today" is.

    Every relative phrase is measured from one day, so getting it wrong is wrong
    everywhere at once -- a UTC server answering a reader in Asia/Kolkata just after local
    midnight is still on yesterday, and "this month" quietly returns last month.

    Three ways to say it, least to most left to chance: an explicit ``today``, a ``tz``
    (the date *there*), or neither (this machine's local date). A ``datetime`` works
    wherever a ``date`` does, and with ``tz`` it converts first.
    """
    if today is None:
        # datetime.now(None) is the naive local clock.
        return datetime.now(tz).date()
    # datetime subclasses date, so test it first.
    if isinstance(today, datetime):
        if tz is not None:
            if today.tzinfo is None:
                raise ValueError(
                    "cannot convert a naive datetime to tz; attach a tzinfo to `today` "
                    "or pass a plain date"
                )
            today = today.astimezone(tz)
        return today.date()
    if isinstance(today, date):
        return today
    raise TypeError(f"today must be a date, datetime or None, got {type(today).__name__}")


def parse(
    text: str,
    *,
    today: date | datetime | None = None,
    tz: tzinfo | None = None,
    config: WranglerConfig | None = DEFAULT_CONFIG,
    diagnostics: list[Diagnostic] | None = None,
) -> list[DateMatch]:
    """Find every date expression in ``text``.

    Spans index ``text`` as given, so you can highlight or replace without searching
    again. Pass a list as ``diagnostics`` to collect fragments that looked like dates but
    would not resolve -- that is what tells "nothing there" from "could not read it".
    """
    if diagnostics is not None:
        found, notes = diagnose(text, today=today, tz=tz, config=config)
        diagnostics += notes
        return found
    return _core.parse(_text(text), _resolve_today(today, tz), _settings(config))


def parse_one(
    text: str,
    *,
    today: date | datetime | None = None,
    tz: tzinfo | None = None,
    config: WranglerConfig | None = DEFAULT_CONFIG,
) -> DateMatch | None:
    """The first date expression in ``text``, or None."""
    found = parse(text, today=today, tz=tz, config=config)
    return found[0] if found else None


def diagnose(
    text: str,
    *,
    today: date | datetime | None = None,
    tz: tzinfo | None = None,
    config: WranglerConfig | None = DEFAULT_CONFIG,
) -> tuple[list[DateMatch], list[Diagnostic]]:
    """:func:`parse`, with the unresolvable fragments alongside the matches."""
    return _core.diagnose(_text(text), _resolve_today(today, tz), _settings(config))


def substitute(
    text: str,
    *,
    today: date | datetime | None = None,
    tz: tzinfo | None = None,
    config: WranglerConfig | None = DEFAULT_CONFIG,
    formatter: Callable[[DateRange], str] | None = None,
    min_confidence: float = 0.6,
    keep_text: bool = False,
) -> str:
    """Rewrite every date expression in ``text``. Only the matched phrase changes.

    By default the phrase is replaced by its dates. ``keep_text=True`` keeps the phrase and
    puts the dates after it in brackets, so the label survives for whoever reads on and the
    reading is there to check:

        >>> substitute("sales of Q4", today=today)
        'sales of October 2026 to December 2026'
        >>> substitute("sales of Q4", today=today, keep_text=True)
        'sales of Q4 (October 2026 to December 2026)'

    With ``keep_text`` a phrase that already says what the brackets would -- "March 2024" --
    is left alone, and so is one already followed by dates in brackets, whoever wrote them:
    running it again on its own output adds nothing. ``formatter`` decides how the dates
    look either way.

    ``min_confidence`` leaves anything below it exactly as the writer typed it. This is the
    one function that turns a guess into a confident sentence, so by default it declines
    the guesses: a match flagged at 0.5 -- read only in part, or a span that ends inside
    its own start -- stays as typed, while 0.7 and up (a month with no year, a bare "2024",
    an all-numeric date) is rewritten:

        >>> substitute("calls tomorrow morning", today=today)
        'calls tomorrow morning'                       # flagged: "morning" was not read
        >>> substitute("calls tomorrow morning", today=today, min_confidence=0)
        'calls 10 October 2026 morning'

    A list is not a guess: "revenue Q1 and Q3" comes back as its two quarters, each
    rewritten on its own.

    :func:`diagnose` returns that phrase at 0.5 with an explanation. Rewriting it discards
    the explanation and leaves prose that reads as settled, which is worse than leaving the
    original words alone. Pass ``min_confidence=0`` to rewrite everything, as before 1.0;
    0.75 to leave a period with no year as typed -- on historic data today's year is the
    wrong one -- or 0.9 to keep bare years as typed as well.
    """
    return _core.substitute(
        _text(text),
        _resolve_today(today, tz),
        _settings(config),
        formatter,
        min_confidence,
        keep_text,
    )


def describe(config: WranglerConfig | None = None, *, today: date | None = None) -> str:
    """How dates are read under ``config``, in plain words for a model's prompt.

    One paragraph: what a year is and how a fiscal year is named, a period "of" a year,
    a month with no year, all-number dates, two digits after a month and two-digit years,
    weeks, "last 3 months" and "last 30 days", and business days. Each example is quoted
    with the dates this library reads it as, on ``today`` (default: the date where this
    runs) -- the same words a model would pass the tool, and the same answer it would get.

        >>> from date_wrangler import FiscalCalendar, WranglerConfig, Basis
        >>> cfg = WranglerConfig(fiscal=FiscalCalendar(4), year_basis=Basis.FISCAL)
        >>> describe(cfg, today=date(2026, 11, 17)).split(": ")[0]
        'A year here is the fiscal year, April to March, named by the year it ends in'
    """
    return _core.describe(_settings(config), date.today() if today is None else today)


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
    if not isinstance(day, date):
        raise TypeError(f"day must be a date, got {type(day).__name__}")
    of = _as(Grain, grain, "grain")
    on = None if basis is None else _as(Basis, basis, "basis")
    return _core.period_of(day, of, _settings(config), on)


def _as(kind: type[Grain] | type[Basis], value: object, name: str) -> Any:
    """``value`` as a member of ``kind``, from the member or its value in any case."""
    if isinstance(value, kind):
        return value
    try:
        return kind(str(value).strip().lower())
    except ValueError:
        choices = ", ".join(m.value for m in kind)
        raise ValueError(f"{name} must be one of {choices}, got {value!r}") from None
