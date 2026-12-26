"""Rules for words that make a period another one: "more than 30 days ago", "last month but
one", "the Friday before last" -- and lists that say their letter once, "H1 and 2 of 2024".
"""

from __future__ import annotations

import re

from ._rule_parts import (
    _BARE_YEAR,
    _CY_WORD,
    _FY_YEAR,
    _LISTED_ALONE,
    _QWORD,
    _SEP,
    _UNIT,
    _WEEKDAY_ALT,
    Parts,
    _unit_of,
)
from ._rules_periods import _p_ago, _p_half, _p_labelled_period
from .config import WranglerConfig
from .spec import Kind, Spec
from .types import Grain, Mod
from .vocab import CARDINALS, UNIT_SCALE, WEEKDAYS, alt, word_to_int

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
_MANY = rf"(?:\d{{1,4}}|{alt(w for w in CARDINALS if w not in ('a', 'an', 'one'))})"
#: "more than 30 days ago", "at least 3 months ago", "just over a year ago".
_AGE_BOUND = (
    rf"(?:(?:{_AFTER_ONCE}){_THAN}|at\s+(?:least|most)|{_OVER})\s+(?:{_MANY}|an?|one)"
    rf"\s+{_UNIT}\s+(?:ago|back)"
)
_AGE_BOUND_RE = re.compile(
    r"\s*(?P<limit>.*?(?:than|least|most|over|under))\s+(?P<ago>.+)$", re.IGNORECASE
)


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
        day = Spec(Kind.WEEKDAY, index=WEEKDAYS[low], direction=direction)
        return day.with_(shift=((count - 1) * 7 * direction, Grain.DAY))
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
            spec = Spec(Kind.ISO_WEEK, year=int(year), index=number) if 1 <= number <= 53 else None
        else:
            letter = "H" if unit.startswith("h") else "Q"
            spec = _p_labelled_period(f"{year} {letter}{number}", cfg)
        if spec is None:
            return None
        lo = m.start("numbers")
        parts.append((spec, lo + n.start() if parts else 0, lo + n.end()))
    return parts
