"""Rendering ranges back to text.

Formatting is a separate, replaceable function, which is what makes the output format
configurable -- and lets :func:`~date_wrangler.wrangler.parse` return an unbounded range
without having to phrase one.
"""

from __future__ import annotations

from collections.abc import Callable

from . import _core
from .types import DateRange

__all__ = ["format_range", "format_iso", "make_formatter"]


def format_iso(r: DateRange) -> str:
    """ISO 8601 interval notation, with ``..`` for an unbounded side."""
    return _core.format_iso(r)


def format_range(r: DateRange) -> str:
    """A readable phrase for ``r``, at the grain it was expressed at."""
    return _core.format_range(r)


def make_formatter(
    *,
    date_format: str = "%Y-%m-%d",
    closed: str = "{start} to {end}",
    single: str = "{start}",
    since: str = "{start} onwards",
    until: str = "up to {end}",
    before: str = "before {end}",
    after: str = "{start} onwards",
    as_of: str = "as of {start}",
    unbounded: str = "any date",
    inclusive_end: bool = True,
    day_format: str | None = "%Y-%m-%d",
) -> Callable[[DateRange], str]:
    """Build a formatter from format strings, so you need not write one.

    ``date_format`` is a strftime pattern for each bound; the templates are ``str.format``
    patterns taking ``{start}`` and ``{end}``, one per shape of range.

    ``inclusive_end`` decides which day ``{end}`` names -- the last day inside the period
    (the default, for people) or the exclusive bound (for machines).

    ``day_format`` is the fallback for a range a coarse ``date_format`` cannot describe
    without overstating it. With ``date_format="%B %Y"``, "YTD" on 15 October renders as
    "April 2026 to October 2026", which reads as all of October -- sixteen days the range
    does not cover. When the format cannot show a day *and* the range does not sit on
    whole months, both ends use ``day_format`` instead. Pass ``None`` to render exactly
    what was asked for, overstatement and all. The default ``date_format`` already shows
    days, so this changes nothing unless the format is coarse.

    Unlike :func:`format_range`, ``%B`` and ``%A`` here are locale-sensitive::

        fmt = make_formatter(date_format="%d/%m/%Y", closed="{start} - {end}")
        substitute("sales in Q1 FY25", formatter=fmt)   # '01/04/2024 - 30/06/2024'
    """
    style = (
        date_format, closed, single, since, until, before, after, as_of, unbounded, inclusive_end,
        day_format,
    )  # fmt: skip
    made = _core.Formatter(
        style,
        lambda pattern, day: day.strftime(pattern),
        lambda template, start, end: template.format(start=start, end=end),
    )
    return made.write
