"""The library as one tool an AI agent can call: a schema, a function, and one answer.

A model is poor at date arithmetic and good at knowing when it needs some. So it gets a
single tool, ``resolve_dates``, and everything it needs to judge the answer comes back
with it: each date's first and last day, which settings were assumed rather than given
*and whether they changed the answer*, and why a fragment was not read. All of that is
worked out in the Rust core, beside the parser. The layers on top -- the definition handed to a
model, the MCP server (``date-wrangler-mcp``), the skill, the CLI's ``--json`` -- pass
arguments in and this answer out, and hold no date logic of their own.

    >>> from date_wrangler import tool
    >>> tool.definition()["name"]
    'resolve_dates'
    >>> answer = tool.call({"text": "Q3 FY24", "today": "2026-11-16"})
    >>> answer["matches"][0]["first_day"], answer["matches"][0]["last_day"]
    ('2023-10-01', '2023-12-31')
"""

from __future__ import annotations

import copy
import json
from collections.abc import Callable, Iterable, Mapping
from datetime import date, datetime, tzinfo
from enum import Enum
from typing import Any

from . import _clock, _core
from ._core import TOOL_DESCRIPTION as DESCRIPTION, TOOL_NAME as NAME
from .config import DateOrder, MonthNumber, WeekNumbering, WranglerConfig, YearLabel
from .types import Anchor, Basis
from .wrangler import _resolve_today, _settings

__all__ = ["NAME", "DESCRIPTION", "INPUT_SCHEMA", "OUTPUT_SCHEMA", "ToolInputError",
           "definition", "call", "resolve_dates"]  # fmt: skip

#: What the tool takes and what it answers, as JSON Schema.
INPUT_SCHEMA: dict[str, Any]
OUTPUT_SCHEMA: dict[str, Any]
INPUT_SCHEMA, OUTPUT_SCHEMA = map(json.loads, _core.tool_schemas())


class ToolInputError(ValueError):
    """Arguments the tool cannot use. The message is written for the model that sent them:
    hand it back as the tool's error result, and the model can correct the call."""


def definition() -> dict[str, Any]:
    """The tool as most model APIs take it: ``name``, ``description``, ``input_schema``.

    Claude's Messages API takes this dict as it is. MCP calls the schema ``inputSchema``
    and OpenAI-style APIs ``parameters``: pass :data:`INPUT_SCHEMA` there. A fresh copy
    each time, so adding ``strict`` or ``cache_control`` to one leaves the next alone.
    """
    return {"name": NAME, "description": DESCRIPTION, "input_schema": copy.deepcopy(INPUT_SCHEMA)}


def call(
    arguments: Mapping[str, Any],
    *,
    config: WranglerConfig | None = None,
    assumed: Iterable[str] = (),
    comparisons: bool = False,
) -> dict[str, Any]:
    """Run the tool on arguments exactly as a model sent them.

    Checked before anything runs, because a model's arguments are not a programmer's: an
    unknown name or a month of 13 comes back as :class:`ToolInputError` naming what to
    change, never as a crash or a silently ignored setting. A JSON ``null`` counts as
    left out, and a value is matched whatever its case.

    ``config`` is the host's, not the model's: the organisation's settings, which the
    model's arguments can override for one call. ``assumed``, the settings in it nobody
    chose, and ``comparisons`` are the host's too. See :func:`resolve_dates` for all three.
    """
    return _run(arguments, config=config, assumed=assumed, comparisons=comparisons)


def resolve_dates(
    text: str,
    *,
    today: date | datetime | str | None = None,
    timezone: tzinfo | str | None = None,
    fiscal_start_month: int | str | None = None,
    fiscal_year_label: YearLabel | str | None = None,
    year_basis: Basis | str | None = None,
    date_order: DateOrder | str | None = None,
    month_number: MonthNumber | str | None = None,
    two_digit_pivot: int | str | None = None,
    week_starts_on: int | str | None = None,
    week_numbering: WeekNumbering | str | None = None,
    anchor: Anchor | str | None = None,
    weekend: list[str] | tuple[str, ...] | str | None = None,
    holidays: list[str | date] | tuple[str | date, ...] | str | None = None,
    config: WranglerConfig | None = None,
    assumed: Iterable[str] = (),
    strictness: str | None = None,
    min_confidence: float = 0.0,
    comparisons: bool = False,
) -> dict[str, Any]:
    """Every date in ``text``, resolved, with what an agent needs to judge each one.

    A setting left as None is *assumed*: the library default is used, and the text is read
    again with the setting at its other values. If that reads a match as other days, the
    default changed the answer, and ``assumptions`` says so, with what the dates would be
    otherwise. A default that changed nothing is not reported, so an empty list means no
    setting the caller left out made a difference. Business days are found by reading the
    text with a weekend no real calendar has, and today by reading it a year on.

    ``config`` is a whole :class:`WranglerConfig`, for a host that has one: the dates are
    then exactly what :func:`parse` gives under it, ``of_year_basis`` and all, and every
    setting it holds counts as given -- none is tried or reported as assumed, since the
    host chose it. A setting passed as well overrides the config's for this call, which is
    how a model's argument and an organisation's settings combine.

    ``assumed`` names the settings of ``config`` nobody chose -- the organisation never said
    how it writes dates, and the config holds a default: ``assumed=["date_order"]``. They
    are used, and reported like any setting left out when they changed an answer. A config
    cannot tell a default from the same value chosen, so the host says.

    ``comparisons=True`` gives each match the periods it is usually set beside, under
    ``comparisons``: ``previous`` (:meth:`DateRange.previous`) and ``year_earlier``
    (:meth:`DateRange.year_earlier`), each with its first and last day, or null for an
    open-ended range. Inside the match and under their own names, so a model cannot take
    one for a date the text named. Off by default, to keep the answer to what was asked.

    That makes a call several reads of the text where :func:`parse` is one -- milliseconds,
    nothing beside a model's turn, but :func:`parse` is the one for bulk work.
    ``config``, ``assumed``, ``strictness`` (default: the config's, else "balanced"),
    ``min_confidence`` and ``comparisons`` are for Python and the CLI, not the tool schema.

    Returns a JSON-ready dict matching :data:`OUTPUT_SCHEMA`, each match carrying
    ``first_day`` and ``last_day`` (inclusive), ``reads_as``, ``confidence``, ``notes`` and
    ``relative_to_today`` alongside everything :meth:`DateMatch.to_dict` gives.
    """
    arguments = {
        "text": text, "today": today, "timezone": timezone,
        "fiscal_start_month": fiscal_start_month,
        "fiscal_year_label": fiscal_year_label,
        "year_basis": year_basis,
        "date_order": date_order,
        "month_number": month_number,
        "two_digit_pivot": two_digit_pivot,
        "week_starts_on": week_starts_on,
        "week_numbering": week_numbering,
        "anchor": anchor,
        "weekend": weekend,
        "holidays": holidays,
    }  # fmt: skip
    return _run(
        arguments,
        config=config,
        assumed=assumed,
        strictness=strictness,
        min_confidence=min_confidence,
        comparisons=comparisons,
    )


def _run(
    arguments: object,
    *,
    config: WranglerConfig | None,
    assumed: Iterable[str],
    strictness: str | None = None,
    min_confidence: float = 0.0,
    comparisons: bool,
) -> dict[str, Any]:
    if isinstance(assumed, str):
        raise TypeError(f"assumed must be a collection of setting names, got {assumed!r}")
    assumed = [str(name) for name in assumed]
    if config is None and assumed:
        raise TypeError("assumed= names settings of config=, and there is no config")
    if strictness not in (None, "strict", "balanced", "greedy"):
        raise ToolInputError(
            f"strictness must be 'strict', 'balanced' or 'greedy', got {strictness!r}"
        )
    text = arguments.get("text") if isinstance(arguments, Mapping) else None
    if text is not None and not isinstance(text, str):
        raise ToolInputError(f"text must be a string, got {type(text).__name__}")
    clock: Callable[[str | None], date | str | None] = _clock.today
    if isinstance(arguments, Mapping):
        arguments = dict(arguments)
        zone = arguments.get("timezone")
        if isinstance(zone, tzinfo):
            clock = _clock.of(zone)
            arguments["timezone"] = str(zone)
        day = arguments.get("today")
        if isinstance(day, datetime):
            arguments["today"] = _day_of(day, zone)
    try:
        # NaN and infinity are no JSON.
        sent = json.dumps(arguments, default=_plain, ensure_ascii=False, allow_nan=False)
    except ValueError as exc:
        raise ToolInputError(f"the arguments are not JSON: {exc}") from None
    answer: dict[str, Any] = json.loads(
        _core.tool_call(
            sent,
            clock,
            None if config is None else _settings(config),
            assumed,
            strictness,
            min_confidence,
            comparisons,
        )
    )
    if text is not None:
        answer["text"] = text  # as it came: it may hold half a surrogate pair, and JSON's cannot
    return answer


def _day_of(moment: datetime, zone: object) -> date:
    """The day that a moment is on, in the time zone if there is one."""
    there = _clock.zone(zone.strip()) if isinstance(zone, str) else zone
    try:
        # A zone that there is none of is for the core to refuse.
        return _resolve_today(moment, there if isinstance(there, tzinfo) else None)
    except ValueError as exc:
        raise ToolInputError(f"today: {exc}") from None


def _plain(value: object) -> object:
    """What JSON has for a value of Python's that it does not have."""
    if isinstance(value, Enum):
        return value.value
    if isinstance(value, datetime):
        value = value.date()
    if isinstance(value, date):
        return value.isoformat()
    if isinstance(value, (set, frozenset)):
        return list(value)
    if isinstance(value, Mapping):
        return dict(value)
    return repr(value)
