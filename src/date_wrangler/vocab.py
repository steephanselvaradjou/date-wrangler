"""Word lists and the conversions that go with them.

Cardinals and ordinals are separate maps on purpose, and :func:`find_month` matches whole
words only -- substring matching makes ``'may' in 'maybe'`` true.
"""

from __future__ import annotations

import re
from collections.abc import Iterable

__all__ = [
    "MONTHS",
    "MONTH_NAMES",
    "WEEKDAYS",
    "WEEKDAY_NAMES",
    "WEEKDAY_DISPLAY",
    "MONTH_DISPLAY",
    "CARDINALS",
    "COUNT_WORDS",
    "ORDINALS",
    "UNIT_WORDS",
    "UNIT_SCALE",
    "PAST_WORDS",
    "FUTURE_WORDS",
    "CONNECTORS",
    "alt",
    "find_month",
    "word_to_int",
    "ordinal_to_int",
]

MONTHS: dict[str, int] = {
    "january": 1, "jan": 1,
    "february": 2, "feb": 2,
    "march": 3, "mar": 3,
    "april": 4, "apr": 4,
    "may": 5,
    "june": 6, "jun": 6,
    "july": 7, "jul": 7,
    "august": 8, "aug": 8,
    "september": 9, "sept": 9, "sep": 9,
    "october": 10, "oct": 10,
    "november": 11, "nov": 11,
    "december": 12, "dec": 12,
}

#: Longest first, so an alternation prefers "september" over "sep".
MONTH_NAMES: tuple[str, ...] = tuple(sorted(MONTHS, key=len, reverse=True))

#: Month names for output. Hardcoded rather than ``strftime('%B')`` because that honours
#: LC_TIME, so an unrelated ``setlocale`` elsewhere in the host process would change this
#: library's output from "June" to "Juni".
MONTH_DISPLAY: tuple[str, ...] = (
    "January", "February", "March", "April", "May", "June",
    "July", "August", "September", "October", "November", "December",
)

CARDINALS: dict[str, int] = {
    "one": 1, "two": 2, "three": 3, "four": 4, "five": 5, "six": 6,
    "seven": 7, "eight": 8, "nine": 9, "ten": 10, "eleven": 11, "twelve": 12,
    # "a month ago" is one month ago. Nobody writes "one month ago" out loud.
    "a": 1, "an": 1,
}

_TEENS = {
    "thirteen": 13, "fourteen": 14, "fifteen": 15, "sixteen": 16, "seventeen": 17,
    "eighteen": 18, "nineteen": 19,
}
_TENS = {
    "twenty": 20, "thirty": 30, "forty": 40, "fifty": 50, "sixty": 60, "seventy": 70,
    "eighty": 80, "ninety": 90,
}
_DIGITS = "(?:one|two|three|four|five|six|seven|eight|nine)"
_UNDER_A_HUNDRED = (
    rf"(?:(?:{'|'.join(_TENS)})(?:[\s-]{_DIGITS}\b)?|{'|'.join(_TEENS)}|ten|eleven|twelve|{_DIGITS})"
)
#: A count in words: "three", "fifteen", "twenty-five", "a hundred", "one hundred and eighty".
COUNT_WORDS = (
    rf"(?:(?:an?|{_DIGITS})\s+hundred(?:\s+(?:and\s+)?{_UNDER_A_HUNDRED}\b)?|{_UNDER_A_HUNDRED}|an?)"
)

#: "business day", "working days", "trading day". Weekend and holidays come from config.
BUSINESS_DAY_WORD = r"(?:business|working|trading|work|biz)"
#: "business days", "working days", "biz days", "business-days", "workdays", "bus. days".
BUSINESS_DAYS = rf"(?:{BUSINESS_DAY_WORD}[\s-]+days?|workdays?|bus\.\s*days?)"

#: "a couple of weeks ago": two, as it is read in practice; "a few" stays vague. Kept out
#: of CARDINALS, which open a dozen rules: in it, every word starting with "c" -- in every
#: text -- became a place each of them had to be tried.
COUPLE = re.compile(r"(?:a\s+)?couple\s+of", re.IGNORECASE)

ORDINALS: dict[str, int] = {
    "first": 1, "1st": 1,
    "second": 2, "2nd": 2,
    "third": 3, "3rd": 3,
    "fourth": 4, "4th": 4,
    "fifth": 5, "5th": 5,
    "sixth": 6, "6th": 6,
    "seventh": 7, "7th": 7,
    "eighth": 8, "8th": 8,
    "ninth": 9, "9th": 9,
    "tenth": 10, "10th": 10,
    "eleventh": 11, "11th": 11,
    "twelfth": 12, "12th": 12,
    # Days of a month, written out: "January first", "the twenty-first of March".
    "thirteenth": 13, "fourteenth": 14, "fifteenth": 15, "sixteenth": 16,
    "seventeenth": 17, "eighteenth": 18, "nineteenth": 19, "twentieth": 20,
    "twenty-first": 21, "twenty-second": 22, "twenty-third": 23, "twenty-fourth": 24,
    "twenty-fifth": 25, "twenty-sixth": 26, "twenty-seventh": 27, "twenty-eighth": 28,
    "twenty-ninth": 29, "thirtieth": 30, "thirty-first": 31,
}

#: Decades by name. Not "the twenties" or "the teens": both now mean two different decades.
DECADE_WORDS: dict[str, int] = {
    "noughties": 2000, "thirties": 1930, "forties": 1940, "fifties": 1950,
    "sixties": 1960, "seventies": 1970, "eighties": 1980, "nineties": 1990,
}

#: Weekday names, mapped to ``date.weekday()`` numbering (Monday is 0).
WEEKDAYS: dict[str, int] = {
    "monday": 0, "mon": 0,
    "tuesday": 1, "tue": 1, "tues": 1,
    "wednesday": 2, "wed": 2, "weds": 2,
    "thursday": 3, "thu": 3, "thur": 3, "thurs": 3,
    "friday": 4, "fri": 4,
    "saturday": 5, "sat": 5,
    "sunday": 6, "sun": 6,
}

#: Longest first, for the same reason as :data:`MONTH_NAMES`.
WEEKDAY_NAMES: tuple[str, ...] = tuple(sorted(WEEKDAYS, key=len, reverse=True))

#: For display, indexed by ``date.weekday()``. Not ``strftime('%A')``, for the same
#: locale reason as :data:`MONTH_DISPLAY`.
WEEKDAY_DISPLAY: tuple[str, ...] = (
    "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday",
)

#: Words that name a period length, mapped to the Grain value name.
UNIT_WORDS: dict[str, str] = {
    "day": "DAY", "days": "DAY",
    "week": "WEEK", "weeks": "WEEK", "wk": "WEEK", "wks": "WEEK",
    "fortnight": "WEEK", "fortnights": "WEEK",
    "month": "MONTH", "months": "MONTH", "mo": "MONTH", "mos": "MONTH",
    "mth": "MONTH", "mths": "MONTH", "mnth": "MONTH", "mnths": "MONTH",
    "dys": "DAY",
    "quarter": "QUARTER", "quarters": "QUARTER", "qtr": "QUARTER", "qtrs": "QUARTER",
    "half": "HALF", "halves": "HALF",
    "year": "YEAR", "years": "YEAR", "yr": "YEAR", "yrs": "YEAR",
    "decade": "YEAR", "decades": "YEAR",
}

#: Units that are a multiple of the grain they map to, so "a fortnight" is two weeks
#: without FORTNIGHT having to become a Grain and appear in every period grid. "the past
#: decade" is the last ten years, as "the past 10 years" is.
UNIT_SCALE: dict[str, int] = {"fortnight": 2, "fortnights": 2, "decade": 10, "decades": 10}

PAST_WORDS: frozenset[str] = frozenset(
    {"last", "past", "previous", "prev", "prev.", "prior", "preceding", "trailing", "rolling"}
)
FUTURE_WORDS: frozenset[str] = frozenset({"next", "coming", "following", "upcoming", "forthcoming"})

#: Words that join two periods into one range. The predecessor supported only
#: ``to``/``and``/``-``; everything else silently produced two separate matches that read
#: as garbage. Dashes arrive here already folded to ASCII by :mod:`.normalize`.
CONNECTORS: tuple[str, ...] = (
    "through", "thru", "until", "till", "upto", "up to", "to", "and", "-",
)


def alt(words: Iterable[str]) -> str:
    """A non-capturing regex alternation over ``words``, longest first.

    Sorting by length matters: an alternation is leftmost-first, so without it ``sep``
    would match inside ``september`` and leave ``tember`` behind.
    """
    items = sorted(words, key=len, reverse=True)
    return "(?:" + "|".join(re.escape(w) for w in items) + ")"


_MONTH_RE = re.compile(rf"\b{alt(MONTH_NAMES)}\b", re.IGNORECASE)


def find_month(text: str) -> int | None:
    """The month named in ``text``, matched as a whole word. None if there is none."""
    m = _MONTH_RE.search(text)
    return MONTHS[m.group(0).lower()] if m else None


def word_to_int(text: str) -> int | None:
    """A cardinal count: ``"three"`` or ``"3"``."""
    low = text.strip().lower()
    if low in CARDINALS:
        return CARDINALS[low]
    if low.isdigit():
        return int(low)
    if COUPLE.fullmatch(low):
        return 2
    return _sum_of_words(low)


def _sum_of_words(low: str) -> int | None:
    """"twenty-five" is 25, "one hundred and eighty" is 180. None for anything else."""
    hundreds, said, rest = low.partition("hundred")
    if said:
        count = CARDINALS.get(hundreds.strip())
        if count is None:
            return None
        rest = rest.strip().removeprefix("and ").strip()
        below = word_to_int(rest) if rest else 0
        return None if below is None else count * 100 + below
    if low in _TEENS:
        return _TEENS[low]
    tens, _, ones = low.replace("-", " ").partition(" ")
    if tens not in _TENS or ones in ("a", "an") or (ones and ones not in CARDINALS):
        return None
    return _TENS[tens] + (CARDINALS[ones] if ones else 0)


def ordinal_to_int(text: str) -> int | None:
    """An ordinal position: ``"third"``, ``"3rd"`` or a bare ``"3"``."""
    low = text.strip().lower()
    if low in ORDINALS:
        return ORDINALS[low]
    stripped = re.sub(r"(?<=\d)(?:st|nd|rd|th)$", "", low)
    if stripped.isdigit():
        return int(stripped)
    return None
