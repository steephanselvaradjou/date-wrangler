"""The day it is. The core has no clock of its own and asks for it here."""

from __future__ import annotations

from collections.abc import Callable
from datetime import date, datetime, tzinfo
from functools import lru_cache
from zoneinfo import ZoneInfo, available_timezones


@lru_cache(maxsize=1)
def _names() -> dict[str, str]:
    return {name.lower(): name for name in available_timezones()}


def zone(name: str) -> tzinfo | str | None:
    """The time zone of that name, the name that was meant if only its capitals are wrong, or
    None. Windows and macOS find a file whatever its capitals are, so the names are compared."""
    known = _names().get(name.lower())
    if known is not None and known != name:
        return known
    try:
        return ZoneInfo(name)
    # OSError as well: on Windows a directory of the database, "America", is a PermissionError.
    except (KeyError, ValueError, OSError):
        return None


def today(name: str | None) -> date | str | None:
    """The day it is there, or here if there is no name. Else what :func:`zone` says of it."""
    if name is None:
        return date.today()
    there = zone(name)
    return datetime.now(there).date() if isinstance(there, tzinfo) else there


def of(there: tzinfo) -> Callable[[str | None], date]:
    """The clock of one time zone, by whatever name."""
    return lambda name: datetime.now(there).date()
