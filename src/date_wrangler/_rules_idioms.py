"""Rules for words that make a period another one: "more than 30 days ago", "last month but
one", "the Friday before last" -- and lists that say their letter once, "H1 and 2 of 2024".
"""

from __future__ import annotations

import re

from ._rule_parts import (
    _BARE_YEAR,
    _CY_WORD,
    _DIRWORD,
    _FY_YEAR,
    _LISTED_ALONE,
    _QWORD,
    _SEP,
    _UNIT,
    _WEEKDAY_ALT,
    Parts,
    _direction_of,
    _unit_of,
)
from ._rules_counted import _is_week_of, _p_business_ago, _week_kind
from ._rules_periods import _p_ago, _p_half, _p_labelled_period
from ._rules_relative import _p_in_future
from .config import WranglerConfig
from .spec import Kind, Spec
from .types import Grain, Mod
from .vocab import (
    BUSINESS_DAYS,
    COUNT_WORDS,
    MONTH_NAMES,
    UNIT_SCALE,
    WEEKDAYS,
    alt,
    word_to_int,
)

# ---------------------------------------------------------------------------
# "more than 30 days ago"
# ---------------------------------------------------------------------------


def _not_after(*words: str) -> str:
    """Not straight after any of ``words``. One lookbehind each: Python wants them of a
    fixed width."""
    return "".join(rf"(?<!{w}\s)" for w in words)


#: After a quantity "than" plainly compares with the period -- "10% more than a year ago",
#: "way more than 2 years ago" -- and puts no bound on it.
_NO_QUANTITY_BEFORE = _not_after(
    "%", r"\d", r"\d[kmbx]", r"\bpercent", r"\bpct", r"\btimes", r"\bpoints", r"\bpts",
    r"\dbps", r"\sbps", r"\bmillion", r"\bbillion", r"\bthousand", r"\bmuch", r"\beven", r"\bfar",
    r"\bway", r"tly", r"bly", r"\bsomewhat", r"\blot", r"\bstill", r"\bmany",
)
#: A period is what a figure is most often compared with: "we sold more than 2 years ago".
#: Only at the start, or after a word for something that happens once, is it a time.
_ONCE = (
    "joined", "registered", "updated", "modified", "expired", "started", "ended", "founded",
    "dated", "born", "left", "began", "happened", "occurred", "renewed", "moved", "arrived",
    "died", "married", "retired", "graduated",
)
#: These too, but not where someone may have done more of them: "we hired more than 2 years
#: ago".
_ONCE_EACH = (
    "placed", "created", "opened", "closed", "signed", "launched", "released", "published",
    "submitted", "issued", "logged", "sent", "hired", "completed", "cancelled", "canceled",
    "deployed", "merged", "installed", "posted", "filed", "uploaded",
)
_AFTER_ONCE = "|".join(
    [
        r"(?<![^\n])",
        *(rf"(?<=\b{w}\s)" for w in _ONCE),
        *(
            rf"(?<=\b{w}\s)" + "".join(rf"(?<!\b{who}\s{w}\s)" for who in ("we", "they", "i"))
            for w in _ONCE_EACH
        ),
    ]
)
#: "over" is often a verb's -- "it started over 2 years ago" -- so after a word it is a bound
#: only where another measures it; and "sales are just over a year ago" compares them.
_BARELY = r"(?:well|just|far|slightly|a\s+little|a\s+bit)\s+"
_OVER = rf"(?:(?<![^\n])(?:{_BARELY})?|(?:{_AFTER_ONCE}){_BARELY})(?:over|under)"
_THAN = r"(?:(?:no|not)\s+)?(?:more|less|fewer)\s+than"
_MANY = rf"(?:\d{{1,4}}|{COUNT_WORDS})"
#: "more than 30 days ago", "at least 3 months ago", "just over a year ago".
_AGE_BOUND = (
    rf"(?:(?:{_AFTER_ONCE}){_THAN}|at\s+(?:least|most)|{_OVER})\s+{_MANY}"
    rf"\s+{_UNIT}\s+(?:ago|back)"
)
_AGE_BOUND_RE = re.compile(
    r"\s*(?P<limit>(?!\s).*?(?:than|least|most|over|under))\s+(?P<ago>.+)$", re.IGNORECASE
)


#: "older than 90 days", "newer than a week", "more than 90 days old".
_NEWER = r"(?:newer|younger|more\s+recent)"
#: Counted from a date, and not from today: "older than 2 weeks before 1 May". But "delete
#: files older than 30 days from the server" is.
_NOT_FROM_A_DATE = (
    r"(?!\s+(?:before|after|prior\s+to|(?:from|since|past|following)\s+(?:the\s+)?"
    rf"(?:\d|(?:{alt(MONTH_NAMES)}|{_WEEKDAY_ALT}|today|yesterday|tomorrow|now|last|next|this"
    r"|end|start|beginning)\b))\b)"
)
_OLDER_THAN = (
    rf"(?:(?:(?:no|not)\s+)?(?:older|{_NEWER})\s+than\s+{_MANY}\s+{_UNIT}\b(?:\s+ago\b)?"
    rf"{_NOT_FROM_A_DATE}"
    rf"|(?:{_THAN}|at\s+(?:least|most)|over|under)\s+{_MANY}\s+{_UNIT}\s+old)"
)
_OLDER_THAN_RE = re.compile(
    rf"\s*(?P<limit>(?!\s).*?(?:than|least|most|over|under))\s+(?P<count>{_MANY}\s+{_UNIT})\b",
    re.IGNORECASE,
)


def _p_older_than(text: str, cfg: WranglerConfig) -> Spec | None:
    """"older than 90 days" is everything before the day 90 days ago, as "more than 90 days
    ago" is, and "newer than 90 days" everything after it."""
    m = _OLDER_THAN_RE.match(text)
    if m is None:
        return None
    limit = re.sub(r"\bolder(?=\s)", "more", m.group("limit").lower())
    limit = re.sub(rf"\b{_NEWER}(?=\s)", "less", limit)
    return _p_age_bound(f"{limit} {m.group('count')} ago", cfg)


def _p_age_bound(text: str, cfg: WranglerConfig) -> Spec | None:
    """"more than 30 days ago" is everything before that day, "less than 30 days ago"
    everything after it. REGRESSION: both were the one day, at full confidence.

    Measured from today to the day, whatever the unit: more than 3 months ago is before the
    18th of March, not before the whole of it.
    """
    m = _AGE_BOUND_RE.match(text)
    ago = _p_ago(m.group("ago"), cfg) if m else None
    if m is None or ago is None or ago.unit is None or ago.count is None:
        return None
    limit = m.group("limit").lower()
    longer = re.search(r"\b(?:more\s+than|over|least)$", limit) is not None
    negated = re.match(r"(?:no|not)\s", limit) is not None
    if limit.endswith(("least", "most")) or negated:
        # The day itself is in: "at least", "no less than"; "at most", "no more than".
        mod = Mod.UNTIL if longer != negated else Mod.SINCE
    else:
        mod = Mod.BEFORE if longer else Mod.AFTER
    return Spec(Kind.DAY_KEYWORD, direction=0, shift=(-ago.count, ago.unit), mod=mod)


# ---------------------------------------------------------------------------
# "last month but one", "the Friday before last"
# ---------------------------------------------------------------------------

_WEEKEND = r"(?:weekend|wknd)"
#: Only where "one" is plainly what is skipped: at the end, or before another period. "We
#: were in last week but one or two were late", "but one, Sam, was sick" are last week. Not a
#: fortnight or a decade, which are counted in weeks and years and would lose their length.
_BUT_ONE = (
    rf"(?:last|next)\s+(?!{alt(UNIT_SCALE)}\b)(?:{_UNIT}|{_WEEKDAY_ALT}|{_WEEKEND})"
    r"\s+but\s+(?:one|two|three)"
    r"(?=\s*(?:$|[\n\r;)\]?!]|\.(?!\d))|\s+(?:vs|versus|v/s|against|compared)\b"
    r"|\s+by\s+(?!one\b|two\b|three\b)\w"
    r"|\s*(?:,\s*(?:and\s+|or\s+)?|\s(?:and|or|to)\s+)(?:the\s+)?(?:last|this|next)\s+"
    rf"(?:{_UNIT}|{_WEEKDAY_ALT}|{_WEEKEND})\b)"
)
#: What may follow "the weekend before last": not a word "last" may belong to, as in "the
#: weekend before last Christmas".
_BEFORE_LAST_ENDS = (
    rf"(?:{_LISTED_ALONE}|(?=\s*(?:['(]|-\s)|\s+(?:and|or|to|by|for|with|in|on|at|from|we|i"
    r"|he|she|they|it|you|the|was|were|is|are|had|has|have|did|sales|revenue|figures"
    r"|numbers|results)\b))"
)
_DAY_BEFORE_LAST = (
    rf"(?:{_WEEKDAY_ALT}|{_WEEKEND})\s+(?:before\s+last|after\s+next){_BEFORE_LAST_ENDS}"
)


def _nth_named(word: str, count: int, direction: int) -> Spec | None:
    """The ``count``-th last, or next, of a unit, a weekday or a weekend."""
    low = word.lower()
    if low in WEEKDAYS:
        return Spec(Kind.WEEKDAY, index=WEEKDAYS[low], direction=count * direction)
    if re.fullmatch(_WEEKEND, low):
        return Spec(Kind.WEEKEND, direction=count * direction)
    unit = _unit_of(low)
    if unit is None or unit is Grain.DAY:
        return None
    return Spec(Kind.AGO, count=count, unit=unit, direction=direction)


def _p_but_one(text: str, cfg: WranglerConfig) -> Spec | None:
    """"last month but one", "next week but one", "last quarter but two". REGRESSION: "but
    one" was dropped, and the answer was last month."""
    m = re.match(r"\s*(last|next)\s+(\S+)\s+but\s+(\w+)", text, re.IGNORECASE)
    skipped = word_to_int(m.group(3)) if m else None
    if m is None or skipped is None:
        return None
    return _nth_named(m.group(2), skipped + 1, -1 if m.group(1).lower() == "last" else 1)


def _p_day_before_last(text: str, cfg: WranglerConfig) -> Spec | None:
    """"the weekend before last", "the Friday after next". REGRESSION: "the weekend before
    last" was the one to come, at full confidence."""
    m = re.match(r"\s*(?:the\s+)?(\S+)\s+(before|after)\b", text, re.IGNORECASE)
    if m is None:
        return None
    return _nth_named(m.group(1), 2, -1 if m.group(2).lower() == "before" else 1)


# ---------------------------------------------------------------------------
# "two Fridays ago", "the last 3 Mondays"
# ---------------------------------------------------------------------------

_A_DAY_NAME = rf"(?:{_WEEKDAY_ALT}|{_WEEKEND})"
_MORE_THAN_A = rf"(?!an?\s+{_A_DAY_NAME}){_MANY}"
#: Not "back": "I have two Fridays back to back".
_DAYS_AGO = rf"{_MORE_THAN_A}\s+{_A_DAY_NAME}s?\s+(?:ago|from\s+now)"
_DAYS_AGO_RE = re.compile(
    rf"\s*(?P<count>{_MANY})\s+(?P<day>{_A_DAY_NAME})s?\s+(?P<way>\w+)", re.IGNORECASE
)
#: Not "the last 3 Mondays of June", counted back from its end.
_LAST_DAYS = rf"(?:the\s+)?{_DIRWORD}\s+{_MORE_THAN_A}\s+{_A_DAY_NAME}s\b(?!\s+(?:of|in)\b)"
_LAST_DAYS_RE = re.compile(
    rf"\s*(?:the\s+)?(?P<way>{_DIRWORD})\s+(?P<count>{_MANY})\s+(?P<day>{_A_DAY_NAME})s\b",
    re.IGNORECASE,
)


def _p_days_ago(text: str, cfg: WranglerConfig) -> Spec | None:
    """"two Fridays ago" is the Friday before last, "two weekends from now" the one after
    next."""
    m = _DAYS_AGO_RE.match(text)
    count = word_to_int(m.group("count")) if m else None
    if m is None or not count:
        return None
    return _nth_named(m.group("day"), count, 1 if m.group("way").lower() == "from" else -1)


def _p_last_days(text: str, cfg: WranglerConfig) -> Spec | None:
    """"the last 3 Mondays", from the first of them to the last. The days between are not
    meant, which no one range can say, so the pipeline flags it."""
    m = _LAST_DAYS_RE.match(text)
    count = word_to_int(m.group("count")) if m else None
    if m is None or not count:
        return None
    nearest = _nth_named(m.group("day"), 1, _direction_of(m.group("way")))
    return nearest.with_(count=count) if nearest is not None else None


# ---------------------------------------------------------------------------
# "2 to 3 weeks ago"
# ---------------------------------------------------------------------------

#: Not the dash of "twenty-five".
_OR_SO = r"(?:(?<!ty)[-\u2013]|\s+[-\u2013]\s+|\s+(?:to|or)\s+)"
_TWO_COUNTS = rf"{_MANY}{_OR_SO}{_MANY}\s+(?:{_UNIT}|{BUSINESS_DAYS})"
#: What the two counts may follow. The first is as often something else's -- "gate 4 or 5 days
#: ago", "raised the limit from 30 to 90 days ago" -- or both have a word on them that is not
#: read here: "since 2 to 3 weeks ago". After any other word the second is read alone, flagged.
_THINGS = (
    "sales", "orders", "revenue", "traffic", "signups", "tickets", "invoices", "records",
    "files", "data", "logs", "events", "errors", "payments", "emails",
)
_SAYS_WHEN = (
    "about", "around", "roughly", "approximately", "approx", "maybe", "perhaps", "probably",
    "some", "just", "only", "was", "were", "sent", "made", "came", "went", "left", "began",
    "met", "saw", "spoke", "bought", "paid", "broke", "won", "lost", "born", *_THINGS,
)
_FREE_BEFORE = "(?:" + "|".join(
    [
        r"(?<![^\n])",
        r"(?<=(?<![^\n])from\s)",
        r"(?<=[a-z)][,.;:!?]\s)",
        r"(?<=[a-z][a-z][a-df-z]ed\s)",  # "shipped", "created", not "speed" or "bed"
        *(rf"(?<=\b{w}\s)" for w in _SAYS_WHEN),
        *(rf"(?<=\b{w}\sfrom\s)" for w in _THINGS),
    ]
) + ")"
#: "2 to 3 weeks ago", "5 or 6 days ago", "between 2 and 3 weeks ago", "in 2-3 weeks".
_SPAN_AGO = (
    rf"(?:{_FREE_BEFORE}{_TWO_COUNTS}\s+(?:ago|back|from\s+now)|in\s+{_TWO_COUNTS}"
    rf"|(?<=\bbetween\s){_MANY}\s+and\s+{_MANY}\s+(?:{_UNIT}|{BUSINESS_DAYS})"
    r"\s+(?:ago|back|from\s+now))"
)
_SPAN_AGO_RE = re.compile(
    rf"(?P<lead>in\s+)?(?P<first>{_MANY})(?P<gap>{_OR_SO}|\s+and\s+)"
    rf"(?P<second>{_MANY})\s+(?P<unit>{_UNIT}|{BUSINESS_DAYS})(?P<way>\s+(?:ago|back|from\s+now))?$",
    re.IGNORECASE,
)


def _p_span_ago(text: str, cfg: WranglerConfig) -> Parts | None:
    """"2 to 3 weeks ago" runs from three weeks ago to two; "5 or 6 days ago" is two days.
    REGRESSION: the first number was dropped, and it was three weeks ago alone."""
    m = _SPAN_AGO_RE.match(text)
    if m is None:
        return None
    first, second = word_to_int(m.group("first")), word_to_int(m.group("second"))
    if first is None or second is None:
        return None
    way = (m.group("way") or " from now").strip()
    read = _p_business_ago if re.fullmatch(BUSINESS_DAYS, m.group("unit"), re.I) else _p_counted
    if first >= second:
        # "room 12 or 3 weeks ago": two numbers that are no span. The one with the unit is read.
        alone = read(f"{second} {m.group('unit')} {way}", cfg)
        return None if alone is None else [(alone, m.start("second"), len(text))]
    near, far = (read(f"{n} {m.group('unit')} {way}", cfg) for n in (first, second))
    if near is None or far is None:
        return None
    if "or" not in m.group("gap").lower() and not way.lower().startswith("from"):
        near, far = far, near  # a span runs from the longer ago
    return [(near, 0, m.end("first")), (far, m.start("second"), len(text))]


def _p_counted(text: str, cfg: WranglerConfig) -> Spec | None:
    return _p_in_future(text, cfg) if text.lower().endswith("now") else _p_ago(text, cfg)


# ---------------------------------------------------------------------------
# Lists that say the letter once
# ---------------------------------------------------------------------------

_LIST_AND = r"\s*(?:,\s*(?:and\s+|or\s+|&\s*)?|and\s+|or\s+|&\s*)"
#: "H1 and 2", with the year that follows given by the rule.
_HALF_LIST = r"(?:h|half|halves)\s*1\s*(?:,\s*)?(?:and\s+|or\s+|&\s*)2\b"
#: The same with only a comma, which the rule reads where nothing is counted after it.
_HALF_COMMA = r"(?:h|half|halves)\s*1\s*,\s*2\b"
_EITHER_HALF_LIST = rf"(?:{_HALF_LIST}|{_HALF_COMMA})"
#: "2025 Q2 and 3", "FY25 H1 and 2", "2025 week 2 and 3": the year first, so nothing may
#: follow that the last number could count.
_YEAR_THEN_LIST = (
    rf"(?:{_FY_YEAR}|{_CY_WORD}{_SEP}'?\d{{2,4}}|{_BARE_YEAR})\s+"
    rf"(?:{_QWORD}\s*[1-4](?:\s*,\s*[1-4]\b)*{_LIST_AND}[1-4]\b|{_EITHER_HALF_LIST}){_LISTED_ALONE}"
    rf"|(?:19|20)\d{{2}}\s+weeks?\s+\d{{1,2}}(?:\s*,\s*\d{{1,2}}\b)*{_LIST_AND}\d{{1,2}}\b"
    rf"{_LISTED_ALONE}"
)
#: The list alone; the year is what stands before it.
_LIST_AT_THE_END = re.compile(
    rf"(?<=\s)(?P<unit>{_QWORD}|h|half|halves|weeks?)\s*"
    r"(?P<numbers>\d{1,2}(?:\s*(?:,|and\b|or\b|&)\s*)+\d.*)$",
    re.IGNORECASE,
)


def _p_half_list(text: str, cfg: WranglerConfig) -> Parts | None:
    """Both halves of "H1 and 2 of 2024". REGRESSION: "2 of 2024" was the 2nd of January."""
    listed = re.match(_EITHER_HALF_LIST, text, re.IGNORECASE)
    if listed is None:
        return None
    of = text[listed.end() :]
    first, second = _p_half(f"H1 {of}", cfg), _p_half(f"H2 {of}", cfg)
    if first is None or second is None:
        return None
    at = listed.end() - 1
    return [(first, 0, text.index("1") + 1), (second, at, len(text))]


def _p_year_then_list(text: str, cfg: WranglerConfig) -> Parts | None:
    """Each period of "2025 Q2 and 3" and "2025 week 2 and 3". REGRESSION: the first was
    read and the rest dropped, at full confidence."""
    m = _LIST_AT_THE_END.search(text)
    if m is None:
        return None
    year, unit = text[: m.start()].strip(), m.group("unit").lower()
    parts: Parts = []
    for n in re.finditer(r"\d{1,2}", m.group("numbers")):
        number = int(n.group())
        if unit.startswith("w"):
            kind = _week_kind(text, cfg)
            spec = Spec(kind, year=int(year), index=number) if _is_week_of(kind, number) else None
        else:
            letter = "H" if unit.startswith("h") else "Q"
            spec = _p_labelled_period(f"{year} {letter}{number}", cfg)
        if spec is None:
            return None
        lo = m.start("numbers")
        parts.append((spec, lo + n.start() if parts else 0, lo + n.end()))
    return parts
