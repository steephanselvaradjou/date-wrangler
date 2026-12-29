"""The library as one tool an AI agent can call: a schema, a function, and one answer.

A model is poor at date arithmetic and good at knowing when it needs some. So it gets a
single tool, ``resolve_dates``, and everything it needs to judge the answer comes back
with it: each date's first and last day, which settings were assumed rather than given
*and whether they changed the answer*, and why a fragment was not read. All of that is
worked out here, beside the parser. The layers on top -- the definition handed to a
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

import calendar
import copy
import re
from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from datetime import date, datetime, timedelta, tzinfo
from enum import Enum
from typing import Any
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError, available_timezones

from . import __version__
from .config import (
    DEFAULT_CONFIG,
    DateOrder,
    FiscalCalendar,
    MonthNumber,
    WeekNumbering,
    WranglerConfig,
    YearLabel,
)
from .format import format_iso, format_range
from .normalize import normalize
from .types import Anchor, Basis, DateMatch, DateRange, Grain, Mod
from .wrangler import YEAR_GUESSED, Diagnostic, _resolve_today, diagnose, parse

__all__ = ["NAME", "DESCRIPTION", "INPUT_SCHEMA", "OUTPUT_SCHEMA", "ToolInputError",
           "definition", "call", "resolve_dates"]

NAME = "resolve_dates"

DESCRIPTION = (
    "Resolve the dates written in a piece of text to exact first and last days. Call this "
    "whenever an answer depends on what dates a phrase means -- before filtering data, "
    "writing a SQL date condition, comparing periods or stating a date range -- instead of "
    "working the dates out yourself, and above all for relative, fiscal or business-day "
    "phrases: 'last quarter', 'Q3 FY24', 'YTD', 'since March', 'H1 2025 vs H1 2024', "
    "'w.e.f. 1 April 2024', 'the last month of the fiscal year', '5 business days ago'. "
    "Pass the text as the user wrote it: every date in it is found, in order. Pass today "
    "as the user's date when you know it, and the organisation's fiscal year, weekend and "
    "holidays when they are known. Each match has first_day and last_day (both inclusive; "
    "null for an open end), reads_as (a readable form), confidence (below 1 means part of "
    "it is uncertain; notes give the reason where one is recorded) and relative_to_today. "
    "'assumptions' lists "
    "each setting you left out that changed an answer, with what the date would be "
    "otherwise where there is one other reading to give: tell the user, or ask and call "
    "again with that setting. 'diagnostics' lists words that looked like dates but could "
    "not be read, and why."
)

_WEEKDAYS = ("monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday")

#: Plain JSON Schema, inside what strict tool use accepts: enums rather than numeric
#: bounds, ``format`` for dates, no array-length rules, ``additionalProperties`` false.
#: Mutating it changes what :func:`call` accepts; :func:`definition` hands out copies.
INPUT_SCHEMA: dict[str, Any] = {
    "type": "object",
    "properties": {
        "text": {
            "type": "string",
            "description": "The text holding the dates, exactly as written. A whole "
                           "sentence or paragraph is fine; every date in it is found.",
        },
        "today": {
            "type": "string",
            "format": "date",
            "description": "The user's current date, YYYY-MM-DD. 'Last month', 'YTD' and "
                           "a month with no year count from it. Leave out to use the date "
                           "where the tool runs.",
        },
        "timezone": {
            "type": "string",
            "description": "IANA time zone to take today's date in when today is left "
                           "out, e.g. 'Asia/Kolkata' or 'America/New_York'.",
        },
        "fiscal_start_month": {
            "type": "integer",
            "enum": list(range(1, 13)),
            "description": "The month the fiscal year starts, 1-12: 4 for India, the UK "
                           "and Japan, 7 for Australia, 10 for the US federal government. "
                           "Default 4. A tax year ('tax year 2025-26') is read as the fiscal "
                           "year, and an assessment year ('AY 2025-26') as the one before it.",
        },
        "fiscal_year_label": {
            "type": "string",
            "enum": [y.value for y in YearLabel],
            "description": "Which calendar year names a fiscal year. end_year (default): "
                           "with an April start, FY2024 is April 2023 to March 2024. "
                           "start_year: FY2024 begins in 2024.",
        },
        "year_basis": {
            "type": "string",
            "enum": [b.value for b in (Basis.CALENDAR, Basis.FISCAL)],
            "description": "How a year or period that does not say fiscal or calendar is "
                           "read: '2024', 'Q1 2024', 'last quarter', 'YTD', 'year end'. "
                           "Default calendar. 'FY24', 'CY24', 'tax year 2024', 'fiscal week "
                           "3' and 'fiscal year end' always read as written. Week numbers "
                           "('week 3', 'W12') are the calendar year's on either basis.",
        },
        "date_order": {
            "type": "string",
            "enum": [d.value for d in DateOrder],
            "description": "How an all-number date like 03/04/2024 is read. DMY (default) "
                           "is 3 April; MDY, the US order, is 4 March.",
        },
        "month_number": {
            "type": "string",
            "enum": [n.value for n in MonthNumber],
            "description": "What two digits after a month name mean: 'jan 24'. day "
                           "(default) is 24 January; year is January 2024.",
        },
        "two_digit_pivot": {
            "type": "integer",
            "description": "Where a two-digit year changes century, 0-99: years at or below "
                           "it are 20xx, above it 19xx. With 68 (default), '24 is 2024 and "
                           "'85 is 1985.",
        },
        "week_starts_on": {
            "type": "string",
            "enum": list(_WEEKDAYS),
            "description": "The day a week starts, for 'last week', 'this week' and 'this "
                           "Friday'. Default monday; sunday in the US, saturday in parts of "
                           "the Middle East. Week numbers ('W12') follow week_numbering, "
                           "and a fiscal week ('fiscal week 3') or 'the 3rd week of January' "
                           "is seven days counted from the period's first day.",
        },
        "week_numbering": {
            "type": "string",
            "enum": [n.value for n in WeekNumbering],
            "description": "Which week is week 1, for 'week 10 of 2026' and 'W12'. iso "
                           "(default): weeks run Monday to Sunday and week 1 has the year's "
                           "first Thursday. january_1, as in the US and Excel: week 1 holds "
                           "1 January, and weeks start on week_starts_on. '2026-W10' and "
                           "'CW10' are ISO weeks either way.",
        },
        "anchor": {
            "type": "string",
            "enum": [a.value for a in Anchor],
            "description": "Where 'last month' and 'last 3 quarters' fall. anchored "
                           "(default): whole calendar periods before the current one. "
                           "rolling: counted back from today.",
        },
        "weekend": {
            "type": "array",
            "items": {"type": "string", "enum": list(_WEEKDAYS)},
            "description": "The days that are not working days, for '5 business days ago' "
                           "and 'the last working day of the month'. Default saturday and "
                           "sunday; friday and saturday in much of the Middle East.",
        },
        "holidays": {
            "type": "array",
            "items": {"type": "string", "format": "date"},
            "description": "Dates that are not working days, YYYY-MM-DD, for the same "
                           "phrases. None by default: business days skip weekends only "
                           "unless these are given.",
        },
    },
    "required": ["text"],
    "additionalProperties": False,
}

#: The settings of a call, after defaults: every key of :data:`INPUT_SCHEMA` but ``text``
#: and ``today``, which have keys of their own in the answer.
_SETTING_NAMES = tuple(k for k in INPUT_SCHEMA["properties"] if k not in ("text", "today"))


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
    if not isinstance(arguments, Mapping):
        raise ToolInputError(
            f"the arguments must be an object, got {type(arguments).__name__}"
        )
    known = INPUT_SCHEMA["properties"]
    unknown = sorted(str(k) for k in arguments if k not in known)
    if unknown:
        raise ToolInputError(
            f"unknown argument{'s' if len(unknown) > 1 else ''} "
            f"{', '.join(map(repr, unknown))}; the arguments are {', '.join(known)}"
        )
    if arguments.get("text") is None:
        raise ToolInputError("text is required: the words that hold the dates")
    return resolve_dates(
        **arguments, config=config, assumed=assumed, comparisons=comparisons
    )


# ---------------------------------------------------------------------------
# Reading the arguments
# ---------------------------------------------------------------------------

_ISO_DAY = re.compile(r"(\d{4})-(\d{1,2})-(\d{1,2})")


def _whole(raw: object) -> object:
    """``raw`` as an int when it is one written another way: "7", 7.0. Else unchanged.

    ``isdecimal`` and not ``isdigit``: "²" is a digit to Python but no number to ``int``.
    """
    if isinstance(raw, str) and raw.strip().isdecimal():
        return int(raw)
    if isinstance(raw, float) and raw.is_integer():
        return int(raw)
    return raw


def _iso_day(raw: object, name: str) -> date:
    """A date given as a date, or written year-month-day: "2026-11-16", or "2026-1-5".

    Read here rather than by ``date.fromisoformat``, which from Python 3.11 also takes
    "20261116" and "2026-W47-1" and on 3.10 does not: an argument that works on one Python
    and fails on another is worse than one form that works everywhere. The unpadded month
    and day are what the CLI's ``--today`` has always taken.
    """
    if isinstance(raw, datetime):
        return raw.date()
    if isinstance(raw, date):
        return raw
    written = _ISO_DAY.fullmatch(raw.strip()) if isinstance(raw, str) else None
    if written:
        try:
            return date(*(int(part) for part in written.groups()))
        except ValueError:
            raise ToolInputError(f"{name} {raw!r} is not a date in the calendar") from None
    raise ToolInputError(f"{name} must be a date written YYYY-MM-DD, got {raw!r}")


def _weekday(raw: object, name: str) -> str:
    """A day of the week: its name or first three letters, any case, or 0 (Monday)-6."""
    if isinstance(raw, Enum):
        raw = raw.value
    raw = _whole(raw)
    if isinstance(raw, int) and not isinstance(raw, bool) and 0 <= raw <= 6:
        return _WEEKDAYS[raw]
    if isinstance(raw, str):
        wanted = raw.strip().lower()
        for day in _WEEKDAYS:
            if len(wanted) >= 3 and day.startswith(wanted):
                return day
    raise ToolInputError(
        f"{name} must be a day of the week, monday to sunday, got {raw!r}"
    )


def _listed(raw: object, name: str) -> list[object]:
    """A list argument, also taken as one comma-separated string ("sat,sun")."""
    if isinstance(raw, str):
        return [part for part in raw.split(",") if part.strip()]
    if isinstance(raw, (list, tuple, set, frozenset)):
        return list(raw)
    raise ToolInputError(f"{name} must be a list, got {type(raw).__name__}")


def _setting_value(name: str, raw: object) -> Any:
    """``raw`` as the setting's plain JSON value, or a ToolInputError saying what is allowed."""
    if name == "fiscal_start_month":
        month = _whole(raw.value if isinstance(raw, Enum) else raw)
        if isinstance(month, int) and not isinstance(month, bool) and 1 <= month <= 12:
            return month
        raise ToolInputError(f"fiscal_start_month must be a month number, 1-12, got {raw!r}")
    if name == "two_digit_pivot":
        pivot = _whole(raw)
        if isinstance(pivot, int) and not isinstance(pivot, bool) and 0 <= pivot <= 99:
            return pivot
        raise ToolInputError(f"two_digit_pivot must be a whole number, 0-99, got {raw!r}")
    if name == "week_starts_on":
        return _weekday(raw, name)
    if name == "weekend":
        resting = {_weekday(item, "each day of weekend") for item in _listed(raw, name)}
        if len(resting) == 7:
            raise ToolInputError("weekend must leave at least one working day")
        return [day for day in _WEEKDAYS if day in resting]
    if name == "holidays":
        dates = {_iso_day(item, "each holiday") for item in _listed(raw, name)}
        return [d.isoformat() for d in sorted(dates)]
    if isinstance(raw, Enum):
        raw = raw.value
    allowed = INPUT_SCHEMA["properties"][name]["enum"]
    if isinstance(raw, str):
        for value in allowed:
            if value.lower() == raw.strip().lower():
                return value
    raise ToolInputError(
        f"{name} must be one of {', '.join(map(repr, allowed))}, got {raw!r}"
    )


def _zone(raw: object) -> tzinfo | None:
    if raw is None or isinstance(raw, tzinfo):
        return raw
    if isinstance(raw, str) and raw.strip():
        key = raw.strip()
        try:
            return ZoneInfo(key)
        # OSError as well: on Windows a directory of the database, "America", is
        # PermissionError rather than ZoneInfoNotFoundError.
        except (ZoneInfoNotFoundError, ValueError, OSError):
            pass
        near = [z for z in available_timezones() if z.lower() == key.lower()]
        if near:
            raise ToolInputError(f"timezone {raw!r} is not an IANA name; it is {near[0]!r}")
    raise ToolInputError(
        f"timezone must be an IANA name such as 'Asia/Kolkata', got {raw!r}"
    )


def _today(raw: object, zone: tzinfo | None) -> date:
    if raw is None:
        return datetime.now(zone).date() if zone is not None else date.today()
    if isinstance(raw, datetime):
        # As parse reads it: converted to the timezone first, and naive refused with one.
        try:
            return _resolve_today(raw, zone)
        except ValueError as exc:
            raise ToolInputError(f"today: {exc}") from None
    return _iso_day(raw, "today")


# ---------------------------------------------------------------------------
# Settings, and how to tell whether leaving one out mattered
# ---------------------------------------------------------------------------


@dataclass(frozen=True, slots=True)
class _Setting:
    """A setting tried at other values when the caller left it out."""

    name: str
    #: The values tried in its place. A match the other value reads as other days depends
    #: on the setting, and the default becomes an assumption worth reporting.
    others: tuple[Any, ...]
    #: Whether to give the dates under each other value. Not for the fiscal start month:
    #: eleven readings would bury the one fact that matters, that the answer depends on it.
    show_otherwise: bool
    #: Which matches the setting can reach; see :func:`_reach`. When none can, the text is
    #: not read again for it. None reaches every match.
    reach: str | None
    note: str
    #: Another setting whose values change what this one's other values read, tried
    #: together with them when the caller left that one out too -- for finding a
    #: dependence only, never for the readings shown -- and what to add to the note when
    #: only that finds it.
    together: tuple[str, tuple[Any, ...], str] | None = None


_DEFAULTS: dict[str, Any] = {
    "timezone": None,
    "fiscal_start_month": DEFAULT_CONFIG.fiscal.start_month,
    "fiscal_year_label": DEFAULT_CONFIG.fiscal.label_by.value,
    "year_basis": DEFAULT_CONFIG.effective_year_basis.value,
    "date_order": DEFAULT_CONFIG.date_order.value,
    "month_number": DEFAULT_CONFIG.month_number.value,
    "two_digit_pivot": DEFAULT_CONFIG.two_digit_pivot,
    "week_starts_on": _WEEKDAYS[DEFAULT_CONFIG.week_starts_on],
    "week_numbering": DEFAULT_CONFIG.week_numbering.value,
    "anchor": DEFAULT_CONFIG.anchor.value,
    "weekend": [_WEEKDAYS[d] for d in sorted(DEFAULT_CONFIG.weekend)],
    "holidays": sorted(d.isoformat() for d in DEFAULT_CONFIG.holidays),
}

def _others(chosen: Any, *values: Any) -> tuple[Any, ...]:
    return tuple(v for v in values if v != chosen)


def _tried(chosen: Mapping[str, Any]) -> tuple[_Setting, ...]:
    """Each setting, the values to try in place of the one ``chosen``, and what to say of
    it. The chosen ones are the library's defaults, or those of a host's config that it did
    not itself choose, so the words go by what they are."""
    label_ends = chosen["fiscal_year_label"] == YearLabel.END_YEAR.value
    fiscal = chosen["year_basis"] == Basis.FISCAL.value
    order = chosen["date_order"]
    number_is_day = chosen["month_number"] == MonthNumber.DAY.value
    pivot = chosen["two_digit_pivot"]
    iso = chosen["week_numbering"] == WeekNumbering.ISO.value
    anchored = chosen["anchor"] == Anchor.ANCHORED.value
    return (
        # The fiscal settings reach every match. Whether the fiscal calendar went into a date
        # cannot be read off the answer: "15-20 June FY25" is calendar days, on calendar basis,
        # in a year the fiscal calendar chose. Every other start month is tried, because one
        # can miss -- "October of this fiscal year" moves only for a November start.
        _Setting(
            "fiscal_start_month", _others(chosen["fiscal_start_month"], *range(1, 13)),
            False, None,
            "The fiscal year is taken to start in "
            f"{calendar.month_name[chosen['fiscal_start_month']]}. "
            "Pass fiscal_start_month if the organisation's starts in another month.",
        ),
        _Setting(
            "fiscal_year_label",
            _others(chosen["fiscal_year_label"], *(y.value for y in YearLabel)), True, None,
            f"A fiscal year is taken to be named by the calendar year it "
            f"{'ends' if label_ends else 'starts'} in. Pass fiscal_year_label "
            f"'{'start_year' if label_ends else 'end_year'}' if it is named by the year it "
            f"{'starts' if label_ends else 'ends'} in.",
        ),
        # Tried with the fiscal year starting in every month when that is left out too: "last
        # quarter" reads the same on a fiscal year starting in April as on the calendar, and
        # three months later on one starting in February.
        _Setting(
            "year_basis",
            _others(chosen["year_basis"], Basis.CALENDAR.value, Basis.FISCAL.value), True, None,
            "A year or period that does not say fiscal or calendar is read on the "
            f"{'fiscal' if fiscal else 'calendar'} year. Pass year_basis "
            f"'{'calendar' if fiscal else 'fiscal'}' if it means the "
            f"{'calendar' if fiscal else 'fiscal'} year.",
            together=None if fiscal else (
                "fiscal_start_month", tuple(range(1, 13)),
                " Read on the fiscal year, it would also depend on the month that year starts "
                "in: pass fiscal_start_month as well.",
            ),
        ),
        _Setting(
            "date_order", _others(order, *(d.value for d in DateOrder)), True, "numeric",
            f"All-number dates are read {_ORDER_WORDS[order]} first ({order}). Pass date_order "
            + ", or ".join(
                f"'{other}' if {words}" for other, words in _ORDER_IF.items() if other != order
            ) + ".",
        ),
        _Setting(
            "month_number", _others(chosen["month_number"], *(n.value for n in MonthNumber)),
            True, "digit",
            f"Two digits after a month name are read as a {'day' if number_is_day else 'year'}: "
            f"'jan 24' is {'24 January' if number_is_day else 'January 2024'}. Pass month_number "
            f"'{'year' if number_is_day else 'day'}' if they are a "
            f"{'year' if number_is_day else 'day'}.",
        ),
        # The other convention in wide use, not the far ends of the range: Windows and Excel
        # read two-digit years as 1930-2029, where this library reads 1969-2068 (POSIX). The
        # two agree on '00-'29 and '69-'99, so only '30-'68 is reported -- where the century
        # is genuinely in doubt -- and "FY24" is not offered as 1924.
        _Setting(
            "two_digit_pivot", _others(pivot, 68 if pivot == 29 else 29), True, "digit",
            f"Two-digit years are read as {1901 + pivot} to {2000 + pivot}; "
            + ("POSIX reads them as 1969 to 2068" if pivot == 29
               else "Windows and Excel read them as 1930 to 2029")
            + ". Pass two_digit_pivot to choose, or write the year in full.",
        ),
        # The days a week starts on somewhere: Monday (ISO, most of the world), Sunday (the
        # US, Canada, Japan) and Saturday (parts of the Middle East). No country starts it on
        # another day. All are tried, because "Saturday last week" moves only for the last.
        _Setting(
            "week_starts_on", _others(chosen["week_starts_on"], *_WEEK_STARTS), True, None,
            f"Weeks are taken to start on {chosen['week_starts_on'].capitalize()}. Pass "
            "week_starts_on if they start on another day.",
        ),
        # With the week starting on each day when that is left out too: counted from 1 January
        # in weeks from Monday, week 10 of 2026 is the ISO one, and from Sunday it is not.
        _Setting(
            "week_numbering", _others(chosen["week_numbering"], *(n.value for n in WeekNumbering)),
            True, "week number",
            ("Numbered weeks are ISO weeks, Monday to Sunday. Pass week_numbering 'january_1' "
             "if week 1 is the one that holds 1 January, as in the US and Excel." if iso else
             "Weeks are numbered from the one that holds 1 January. Pass week_numbering 'iso' "
             "if they are ISO weeks."),
            together=None if not iso else (
                "week_starts_on", _WEEK_STARTS,
                " Counted from 1 January, they would also depend on the day a week starts: "
                "pass week_starts_on as well.",
            ),
        ),
        _Setting(
            "anchor", _others(chosen["anchor"], *(a.value for a in Anchor)), True, "relative",
            "'Last month' and the like are read as whole calendar periods before the current "
            "one. Pass anchor 'rolling' to count back from today instead." if anchored else
            "'Last month' and the like are counted back from today. Pass anchor 'anchored' for "
            "whole calendar periods before the current one.",
        ),
    )


_WEEK_STARTS = ("monday", "sunday", "saturday")
_ORDER_WORDS = {"DMY": "day", "MDY": "month", "YMD": "year"}
_ORDER_IF = {
    "DMY": "they are written day first",
    "MDY": "they are written month first, as in the US",
    "YMD": "year first",
}

def _weekend_tried(weekend: list[str]) -> tuple[list[str], str]:
    """The weekend tried in place of ``weekend``, and what to say of it. Friday and Saturday
    is the other weekend much of the world keeps."""
    usual, other = ["saturday", "sunday"], ["friday", "saturday"]
    *first, last = [day.capitalize() for day in weekend] or ["no day"]
    days = f"{', '.join(first)} and {last}" if first else last
    return (
        other if weekend == usual else usual,
        f"Business days are counted with {days} as the weekend. Pass weekend if "
        "the organisation's falls on other days.",
    )


def _holidays_note(holidays: list[str]) -> str:
    counted = f"{len(holidays)} holidays" if len(holidays) > 1 else "one holiday"
    return (
        f"Business days are counted with {counted if holidays else 'no holidays'}. Pass "
        "holidays, the organisation's non-working dates, to skip them."
    )


#: How far today is moved to see which dates count from it. Over a year, so that a week,
#: a month, a quarter and a year all change, and a year with no year written lands on
#: another one.
_LATER = timedelta(days=400)

#: An all-number date has digits either side of a dash, slash or dot -- once normalised,
#: as the parser reads it, which folds en dashes, minus signs and fullwidth slashes to
#: these. Digits apart by spaces alone are never read as a date ("03 04 2024" is not one),
#: so words without this cannot depend on the date order.
_NUMERIC_DATE = re.compile(r"\d\s*[-/.]\s*\d")
#: Text that may number a week: a digit, and "week", "wk" or "W10". ("CW" and "KW" are ISO.)
_WEEK_NUMBER = re.compile(r"(?=.*\d).*(?<![a-z])w(?:eek|k|\s*\d)", re.IGNORECASE | re.DOTALL)


def _copied(value: Any) -> Any:
    """A list as a new list, so no two answers, and no answer and the defaults, share one."""
    return list(value) if isinstance(value, list) else value


def _settings_of(cfg: WranglerConfig) -> dict[str, Any]:
    """``cfg`` as the tool's settings, in the values its schema takes."""
    return {
        "timezone": None,
        "fiscal_start_month": cfg.fiscal.start_month,
        "fiscal_year_label": cfg.fiscal.label_by.value,
        "year_basis": cfg.effective_year_basis.value,
        "date_order": cfg.date_order.value,
        "month_number": cfg.month_number.value,
        "two_digit_pivot": cfg.two_digit_pivot,
        "week_starts_on": _WEEKDAYS[cfg.week_starts_on],
        "week_numbering": cfg.week_numbering.value,
        "anchor": cfg.anchor.value,
        "weekend": [_WEEKDAYS[d] for d in sorted(cfg.weekend)],
        "holidays": sorted(d.isoformat() for d in cfg.holidays),
    }


def _config(
    chosen: Mapping[str, Any], strictness: str, base: WranglerConfig = DEFAULT_CONFIG
) -> WranglerConfig:
    """``base`` with the tool's settings put in. Whatever the schema has no setting for --
    ``of_year_basis`` -- stays as ``base`` has it."""
    return base.with_(
        fiscal=FiscalCalendar(chosen["fiscal_start_month"], YearLabel(chosen["fiscal_year_label"])),
        year_basis=Basis(chosen["year_basis"]),
        date_order=DateOrder(chosen["date_order"]),
        month_number=MonthNumber(chosen["month_number"]),
        two_digit_pivot=chosen["two_digit_pivot"],
        week_starts_on=_WEEKDAYS.index(chosen["week_starts_on"]),
        week_numbering=WeekNumbering(chosen["week_numbering"]),
        anchor=Anchor(chosen["anchor"]),
        weekend=tuple(_WEEKDAYS.index(d) for d in chosen["weekend"]),
        holidays=frozenset(date.fromisoformat(d) for d in chosen["holidays"]),
        strictness=strictness,
    )


# ---------------------------------------------------------------------------
# The answer
# ---------------------------------------------------------------------------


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
    if not isinstance(text, str):
        raise ToolInputError(f"text must be a string, got {type(text).__name__}")
    if config is not None and not isinstance(config, WranglerConfig):
        raise TypeError(f"config must be a WranglerConfig, got {type(config).__name__}")
    if config is None and assumed:
        raise TypeError("assumed= names settings of config=, and there is no config")
    base = DEFAULT_CONFIG if config is None else config
    if strictness is None:
        strictness = base.strictness
    if strictness not in ("strict", "balanced", "greedy"):
        raise ToolInputError(
            f"strictness must be 'strict', 'balanced' or 'greedy', got {strictness!r}"
        )
    zone = _zone(timezone)
    day = _today(today, zone)
    raw = {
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
    }
    given = {name: _setting_value(name, value) for name, value in raw.items() if value is not None}
    defaults = _DEFAULTS if config is None else _settings_of(config)
    # Copies: the answer hands these lists to the caller, and _DEFAULTS is shared.
    chosen = {name: _copied(given.get(name, defaults[name])) for name in raw}
    cfg = _config(chosen, strictness, base)
    # A config is the host's choice of every setting in it but those it says are not.
    left_out = (set(raw) if config is None else _named(assumed, raw)) - set(given)

    found, diags = diagnose(text, today=day, config=cfg)
    found = [m for m in found if m.confidence >= min_confidence]
    relative = _relative(text, day, cfg, found)

    assumptions: list[dict[str, Any]] = []
    if today is None and any(relative):
        clock = "the clock where this runs" if zone is None else f"the clock in {zone}"
        assumptions.append({
            "setting": "today",
            "assumed": day.isoformat(),
            "note": f"Relative dates count from today, taken as {day.isoformat()} from "
                    f"{clock}. Pass today as the user's date to be sure.",
            "matches": [_where(m) for m, moves in zip(found, relative, strict=True) if moves],
        })
    read = _Reads(text, day, strictness, base)
    for setting in _tried(chosen) if left_out else ():
        if setting.name not in left_out:
            continue
        reached = _reach(setting.reach, found, relative, text)
        if not reached:
            continue
        changed, only_together = _changed_by(
            setting, read, chosen, found, reached, set(raw) - left_out
        )
        if changed:
            together_note = setting.together[2] if setting.together and only_together else ""
            assumptions.append({
                "setting": setting.name,
                "assumed": _copied(chosen[setting.name]),
                "note": setting.note + together_note,
                "matches": changed,
            })
    if "weekend" in left_out or "holidays" in left_out:
        business = _business(read, chosen, found)
        if business and "weekend" in left_out:
            other_weekend, note = _weekend_tried(chosen["weekend"])
            assumptions.append({
                "setting": "weekend",
                "assumed": _copied(chosen["weekend"]),
                "note": note,
                "matches": _otherwise_for(business, "weekend", [other_weekend], read, chosen),
            })
        if business and "holidays" in left_out:
            assumptions.append({
                "setting": "holidays",
                "assumed": _copied(chosen["holidays"]),
                "note": _holidays_note(chosen["holidays"]),
                "matches": [_where(m) for m in business],
            })

    return {
        "text": text,
        "today": day.isoformat(),
        "settings": {
            **{name: _copied(value) for name, value in chosen.items()},
            "of_year_basis": cfg.effective_of_year_basis.value,
            "timezone": None if zone is None else str(zone),
        },
        "matches": [
            _match(m, diags, moves, comparisons)
            for m, moves in zip(found, relative, strict=True)
        ],
        "assumptions": assumptions,
        "diagnostics": [_diagnostic(d) for d in diags],
        "version": __version__,
    }


def _named(names: Iterable[str], settings: Mapping[str, Any]) -> set[str]:
    """``names`` as a set, each one of ``settings``. The host's to get right, not a model's."""
    if isinstance(names, str):
        raise TypeError(f"assumed must be a collection of setting names, got {names!r}")
    out = set(names)
    unknown = sorted(str(name) for name in out if name not in settings)
    if unknown:
        raise ValueError(
            f"assumed holds {', '.join(map(repr, unknown))}; the settings are "
            f"{', '.join(settings)}"
        )
    return out


def _readings(text: str, day: date, cfg: WranglerConfig) -> dict[tuple[int, int], DateRange]:
    return {m.span: m.range for m in parse(text, today=day, config=cfg)}


class _Reads:
    """The text read under each set of settings one call tries, once each.

    Two questions can need the same reading: the start month is tried at every month on
    its own, and year_basis tries each month again as its baseline. Kept for the one call
    and dropped with it -- nothing is remembered between calls.
    """

    def __init__(self, text: str, day: date, strictness: str, base: WranglerConfig) -> None:
        self._text, self._day, self._strictness, self._base = text, day, strictness, base
        self._seen: dict[tuple[tuple[str, Any], ...], dict[tuple[int, int], DateRange]] = {}

    def __call__(self, chosen: Mapping[str, Any]) -> dict[tuple[int, int], DateRange]:
        key = tuple(
            (name, tuple(value) if isinstance(value, list) else value)
            for name, value in sorted(chosen.items())
        )
        if key not in self._seen:
            cfg = _config(chosen, self._strictness, self._base)
            self._seen[key] = _readings(self._text, self._day, cfg)
        return self._seen[key]


def _moved(m: DateMatch, other: Mapping[tuple[int, int], DateRange]) -> DateRange | None:
    """The other reading of ``m``'s words, when it falls on other days.

    Matched by span, so only the same words read another way count. Words that are no
    date at all under the other setting -- "13/04/2024" read month first -- have only the
    one reading, and a difference in grain or basis that lands on the same days is no
    difference to anyone filtering by date.
    """
    o = other.get(m.span)
    if o is None or (o.start, o.end) == (m.range.start, m.range.end):
        return None
    return o


def _relative(text: str, day: date, cfg: WranglerConfig, found: list[DateMatch]) -> list[bool]:
    """Which matches count from today: those the same words read otherwise a year on.

    Words that are no longer read as a date at all on the other day count too: the only
    thing that changed was today, so their reading depended on it.
    """
    if not found:
        return []
    try:
        later = day + _LATER
    except OverflowError:  # today near 9999-12-31: look a year back instead
        later = day - _LATER
    other = _readings(text, later, cfg)
    return [m.span not in other or _moved(m, other) is not None for m in found]


def _reach(
    reach: str | None, found: list[DateMatch], relative: list[bool], text: str
) -> list[DateMatch]:
    """The matches a setting can change.

    It only skips work: when it is empty the setting is not tried, and when it is not, the
    setting is tried against every match. Each rule is a fact about the parser, checked by
    a test against trying every setting on every match.

    - "relative": anchoring applies only to periods counted from today.
    - "numeric": the date order applies only to all-number dates.
    - "digit": "jan 24" means the day or the year only where there are digits.
    - "week number": weeks are numbered only where there is a "week", "wk" or "W10".
    """
    if reach is None:
        return found
    if reach == "relative":
        return [m for m, moves in zip(found, relative, strict=True) if moves]
    if reach == "numeric":
        return [m for m in found if _NUMERIC_DATE.search(normalize(m.text).text)]
    if reach == "digit":
        return [m for m in found if any(ch.isdigit() for ch in m.text)]
    if reach == "week number":
        # A run says "week" once: "10 to 12" beside "weeks 8 and", so by the text, not the match.
        return found if _WEEK_NUMBER.match(normalize(text).text) else []
    raise AssertionError(reach)


def _changed_by(
    setting: _Setting,
    read: _Reads,
    chosen: Mapping[str, Any],
    found: list[DateMatch],
    reached: list[DateMatch],
    given: set[str],
) -> tuple[list[dict[str, Any]], bool]:
    """The matches whose days depend on ``setting``, each with its other readings, and
    whether any of them was found only by trying ``setting.together``.

    Each other reading changes that one setting and keeps the rest as they were: the
    fiscal reading of "Q1 2024" is on the fiscal year as configured, April by default.
    Where the reading under that one change is the same -- "last quarter", whose fiscal
    quarters on an April year are the calendar's -- the setting named in ``together`` is
    tried with it too, if the caller left that out as well: on a February year "last
    quarter" is three other months. Such a match is listed with no other reading, since
    its reading depends on two settings, and the note says so.

    A setting whose readings are not shown stops as soon as every match it can reach is
    known to depend on it: "Q3 FY24" moves with the first other month tried, and nothing
    the remaining ten could show would change what is reported. Trying ``together`` stops
    the same way.
    """
    otherwise: dict[tuple[int, int], list[dict[str, Any]]] = {}
    pending = {m.span for m in reached}
    for value in setting.others:
        other = read({**chosen, setting.name: value})
        for m in found:
            o = _moved(m, other)
            if o is not None:
                otherwise.setdefault(m.span, []).append({"value": value, **_days(o)})
                pending.discard(m.span)
        if not setting.show_otherwise and not pending:
            break
    together: set[tuple[int, int]] = set()
    if setting.together is not None and setting.together[0] not in given and pending:
        name, values, _ = setting.together
        for other_value in values:
            if other_value == chosen[name]:
                continue  # tried above
            # Against this setting as chosen *at the same other value*, not against the
            # answer: "FY24 Q1" moves with the start month alone, and that is the start
            # month's to report, not this setting's. Every match is compared, not only one
            # that moved off the answer: one whose fiscal reading there happens to equal
            # the answer can still differ from its calendar one.
            base = read({**chosen, name: other_value})
            for value in setting.others:
                other = read({**chosen, setting.name: value, name: other_value})
                for m in found:
                    o, b = other.get(m.span), base.get(m.span)
                    if (
                        m.span in pending and o is not None and b is not None
                        and (o.start, o.end) != (b.start, b.end)
                    ):
                        together.add(m.span)
                        pending.discard(m.span)
            if not pending:
                break
    out = []
    for m in found:
        if m.span in otherwise or m.span in together:
            entry = _where(m)
            if setting.show_otherwise and m.span in otherwise:
                entry["otherwise"] = otherwise[m.span]
            out.append(entry)
    return out, bool(together)


def _business(
    read: _Reads, chosen: Mapping[str, Any], found: list[DateMatch]
) -> list[DateMatch]:
    """The matches counted in working days, found by changing the weekend to an odd one.

    Under a weekend of every day but one that the real calendar does not work, every date
    picked by counting or choosing working days lands on that one day -- where the real
    answer never can. So a business-day match always moves, and nothing else is touched by
    the weekend at all. With no weekend there is no such day, so two are tried: an answer
    may land on a Sunday or on a Wednesday, but not on both.
    """
    if not found:
        return []
    resting = chosen["weekend"][:1] or ["sunday", "wednesday"]
    hits: set[tuple[int, int]] = set()
    for only_working in resting:
        other = read({**chosen, "weekend": [d for d in _WEEKDAYS if d != only_working]})
        hits.update(m.span for m in found if m.span not in other or _moved(m, other))
    return [m for m in found if m.span in hits]


def _otherwise_for(
    matches: list[DateMatch],
    name: str,
    values: list[Any],
    read: _Reads,
    chosen: Mapping[str, Any],
) -> list[dict[str, Any]]:
    """``matches``, each with its reading under each of ``values`` that falls on other days."""
    readings = [(value, read({**chosen, name: value})) for value in values]
    out = []
    for m in matches:
        entry = _where(m)
        others = [
            {"value": value, **_days(o)}
            for value, other in readings
            if (o := _moved(m, other)) is not None
        ]
        if others:
            entry["otherwise"] = others
        out.append(entry)
    return out


def _where(m: DateMatch) -> dict[str, Any]:
    return {"text": m.text, "span": list(m.span)}


def _days(r: DateRange) -> dict[str, Any]:
    last = r.end_inclusive
    return {
        "reads_as": format_range(r),
        "first_day": None if r.start is None else r.start.isoformat(),
        "last_day": None if last is None else last.isoformat(),
    }


def _compared(r: DateRange) -> dict[str, Any]:
    """The periods ``r`` is set beside: the one before it, and the same one a year back."""
    out: dict[str, Any] = {}
    for name, step in (("previous", DateRange.previous), ("year_earlier", DateRange.year_earlier)):
        try:
            out[name] = _days(step(r))
        except (ValueError, OverflowError):  # open-ended, or off the end of the calendar
            out[name] = None
    return out


def _match(
    m: DateMatch, diags: list[Diagnostic], relative: bool, comparisons: bool = False
) -> dict[str, Any]:
    """A match for a reader that is a model: the inclusive days first, then the rest.

    ``range.end`` stays exclusive, as everywhere in this library, for code that queries
    with it; ``first_day`` and ``last_day`` are what a model should quote, because an
    exclusive end read as the last day is an off-by-one nobody notices.

    ``notes`` are the diagnostics about this match's own words, and the unwritten year.
    That is known from the confidence alone, which nothing but an unwritten year sets to
    YEAR_GUESSED; a doubt that lowers it further brings its own diagnostic, and the year
    still shows in ``relative_to_today``. The parser lowers confidence in a few other
    places without recording why -- an all-number date that reads either way (0.9), a bare
    year, "the 15th" or "'24" (0.8), "this morning" (0.5) -- so those have no note; where
    the doubt is a setting left to its default, ``assumptions`` gives the other reading.
    """
    lo, hi = m.span
    notes = [d.reason for d in diags if lo <= d.span[0] and d.span[1] <= hi]
    if m.confidence == YEAR_GUESSED:
        notes.append("The year is not written, so it is taken from today.")
    out = {
        "text": m.text,
        "span": list(m.span),
        **_days(m.range),
        "confidence": m.confidence,
        "notes": notes,
        "relative_to_today": relative,
        **m.to_dict(),
        "iso": format_iso(m.range),
    }
    if comparisons:
        out["comparisons"] = _compared(m.range)
    return out


def _diagnostic(d: Diagnostic) -> dict[str, Any]:
    return {"text": d.text, "span": list(d.span), "rule": d.rule, "reason": d.reason}


# ---------------------------------------------------------------------------
# The answer's shape
# ---------------------------------------------------------------------------

_DAY_OR_NULL = {"type": ["string", "null"], "format": "date"}
_SPAN = {"type": "array", "items": {"type": "integer"}}

_RANGE_SCHEMA = {
    "type": "object",
    "properties": {
        "start": _DAY_OR_NULL,
        "end": _DAY_OR_NULL,
        "end_inclusive": _DAY_OR_NULL,
        "days": {"type": ["integer", "null"]},
        "grain": {"type": "string", "enum": [g.value for g in Grain]},
        "basis": {"type": "string", "enum": [b.value for b in Basis]},
        "mod": {"type": ["string", "null"], "enum": [*(m.value for m in Mod), None]},
        "anchor": {"type": "string", "enum": [a.value for a in Anchor]},
        # Present, and true, only on a run counted from a period's first day.
        "counted_in_period": {"type": "boolean"},
    },
    "required": ["start", "end", "end_inclusive", "days", "grain", "basis", "mod", "anchor"],
}

_DAYS_OR_NULL = {
    "type": ["object", "null"],
    "properties": {
        "reads_as": {"type": "string"},
        "first_day": _DAY_OR_NULL,
        "last_day": _DAY_OR_NULL,
    },
    "required": ["reads_as", "first_day", "last_day"],
}

_READING_SCHEMA = {
    "type": "object",
    "properties": {
        "value": {},
        "reads_as": {"type": "string"},
        "first_day": _DAY_OR_NULL,
        "last_day": _DAY_OR_NULL,
    },
    "required": ["value", "reads_as", "first_day", "last_day"],
}

#: What :func:`resolve_dates` returns, as JSON Schema -- the MCP server declares it as the
#: tool's output schema. Open to keys added later; each key it names is always present.
OUTPUT_SCHEMA: dict[str, Any] = {
    "type": "object",
    "properties": {
        "text": {"type": "string"},
        "today": {"type": "string", "format": "date"},
        "settings": {
            "type": "object",
            "properties": {
                **{
                    name: copy.deepcopy(INPUT_SCHEMA["properties"][name])
                    for name in _SETTING_NAMES
                },
                "timezone": {"type": ["string", "null"]},
                # Not a tool argument: year_basis unless a host's config says otherwise.
                "of_year_basis": {
                    "type": "string", "enum": [b.value for b in (Basis.CALENDAR, Basis.FISCAL)],
                },
            },
            "required": [*_SETTING_NAMES, "of_year_basis"],
        },
        "matches": {
            "type": "array",
            "items": {
                "type": "object",
                "properties": {
                    "text": {"type": "string"},
                    "span": _SPAN,
                    "reads_as": {"type": "string"},
                    "first_day": _DAY_OR_NULL,
                    "last_day": _DAY_OR_NULL,
                    "confidence": {"type": "number"},
                    "notes": {"type": "array", "items": {"type": "string"}},
                    "relative_to_today": {"type": "boolean"},
                    "range": _RANGE_SCHEMA,
                    "group": {"type": "integer"},
                    "joined_by": {"type": ["string", "null"],
                                  "enum": ["list", "compare", "range", None]},
                    "endpoints": {"type": ["array", "null"], "items": _RANGE_SCHEMA},
                    "iso": {"type": "string"},
                    # Only when the host asks: resolve_dates(comparisons=True).
                    "comparisons": {
                        "type": "object",
                        "properties": {"previous": _DAYS_OR_NULL, "year_earlier": _DAYS_OR_NULL},
                        "required": ["previous", "year_earlier"],
                    },
                },
                "required": ["text", "span", "reads_as", "first_day", "last_day", "confidence",
                             "notes", "relative_to_today", "range", "group", "joined_by",
                             "endpoints", "iso"],
            },
        },
        "assumptions": {
            "type": "array",
            "items": {
                "type": "object",
                "properties": {
                    "setting": {"type": "string", "enum": ["today", *_SETTING_NAMES]},
                    "assumed": {},
                    "note": {"type": "string"},
                    "matches": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "text": {"type": "string"},
                                "span": _SPAN,
                                "otherwise": {"type": "array", "items": _READING_SCHEMA},
                            },
                            "required": ["text", "span"],
                        },
                    },
                },
                "required": ["setting", "assumed", "note", "matches"],
            },
        },
        "diagnostics": {
            "type": "array",
            "items": {
                "type": "object",
                "properties": {
                    "text": {"type": "string"},
                    "span": _SPAN,
                    "rule": {"type": "string"},
                    "reason": {"type": "string"},
                },
                "required": ["text", "span", "rule", "reason"],
            },
        },
        "version": {"type": "string"},
    },
    "required": ["text", "today", "settings", "matches", "assumptions", "diagnostics",
                 "version"],
}
