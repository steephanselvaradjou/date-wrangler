"""Words beside a date that make its answer another period, where no rule reads them: a limit
("more than 2 weeks from now"), an exclusion ("2025 except December"), some of its days
("Mondays in March"), and a count from something unread ("2 days before the launch").
"""

from __future__ import annotations

import re
from collections.abc import Callable

from ._connectors import _Raw
from ._rules_idioms import _NO_QUANTITY_BEFORE
from .spec import Kind
from .types import Grain
from .vocab import (
    BUSINESS_DAYS as _BIZ,
    CARDINALS,
    COUNT_WORDS,
    MONTH_NAMES,
    UNIT_WORDS,
    WEEKDAY_DISPLAY,
    WEEKDAYS,
    alt,
)

#: How much text either side is looked at: enough for the longest phrase below.
REACH = 48

_COUNT = rf"(?:\d{{1,4}}|{COUNT_WORDS})"
_DAY_NAMES = "|".join(day.lower() for day in WEEKDAY_DISPLAY)
#: Days picked out of a period: "Mondays", "weekdays", "business days".
_SOME_DAYS = rf"(?:(?:{_DAY_NAMES}|weekday|weekend)s|{_BIZ})"

# ---------------------------------------------------------------------------
# Refused: a count from something that was not read
# ---------------------------------------------------------------------------

_COUNT_RULES = frozenset({"ago", "business_ago"})
#: After "3 months before", words that carry the sentence on and are not what it counts from.
_GOES_ON = (
    r"(?:and|or|vs|versus|v/s|was|were|is|are|had|has|have|but|to|in|on|at|for|than|with|by"
    r"|compared|against|as|now|also|too|again|so|then|only)\b"
)
_COUNTS_FROM_SOMETHING = re.compile(
    rf"(?:\b(?:before|after)\0[^\S\r\n]+(?!{_GOES_ON})['\"\u201c\u2018(]?[a-z\d]"
    r"|\bprior\0\s+to\s+[a-z]|\b(?:earlier|later)\0\s+than\s+[a-z]|\bahead\0\s+of\s+[a-z])",
    re.IGNORECASE,
)


def counts_from_something_unread(raw: _Raw, text: str) -> bool:
    """Whether ``raw`` is a count from what follows it, which no date was read from: "2 days
    before the launch". A count from a date is joined to it before this is asked.
    REGRESSION: it was counted from today, at full confidence."""
    if raw.rule not in _COUNT_RULES:
        return False
    # The mark is where the match ends: only its own last word may point on.
    words = text[max(raw.start, raw.end - 8) : raw.end] + "\0" + text[raw.end : raw.end + 24]
    return _COUNTS_FROM_SOMETHING.search(words) is not None


# ---------------------------------------------------------------------------
# Refused: how old someone is
# ---------------------------------------------------------------------------

#: Near one of these an age is a living thing's, in any unit.
_YOUNG = re.compile(
    r"\b(?:bab(?:y|ies)|infants?|newborns?|toddlers?|kids?|child(?:ren)?|pupp(?:y|ies)|pups?"
    r"|kittens?|cal(?:f|ves)|lambs?|animals?|patients?|he|she|son|daughter)\b",
    re.IGNORECASE,
)
#: "Must be at least 8 weeks old": of whom, it does not say.
_MUST_BE = re.compile(r"\b(?:must|should|has\s+to|have\s+to)\s+be\s$", re.IGNORECASE)
#: And near one of these, in years.
_PEOPLE = re.compile(
    r"\b(?:(?:user|customer|client|member|person|employee|student|applicant|candidate|driver"
    r"|visitor|guest|player|adult|teenager|voter|resident|parent|boy|girl)s?"
    r"|people|men|women|man|woman|anyone|everyone|someone|those|who)\b",
    re.IGNORECASE,
)
#: In years it is most often somebody's age, unless it is said of something kept.
_KEPT = re.compile(
    r"\b(?:(?:record|file|document|doc|invoice|order|ticket|account|log|backup|email|message|post"
    r"|transaction|payment|loan|lead|contract|row|item|asset|case|claim|job|build|commit|issue"
    r"|photo|image|snapshot|statement|receipt|bill|debt|balance|report|version|archive"
    r"|session|subscription|partition|table|event|request|note)s?"
    r"|data|documentation|entry|entries|policy|policies|branch(?:es)?|anything|everything|created|dated|delete|remove|purge)\b",
    re.IGNORECASE,
)


def _last_end(pattern: re.Pattern[str], text: str) -> int:
    """Where the last match of ``pattern`` ends, or -1."""
    return max((m.end() for m in pattern.finditer(text)), default=-1)


def is_someones_age(raw: _Raw, text: str) -> bool:
    """Whether "older than 18 years" says how old somebody is, and names no date.

    The nearest word says whose age it is: the records of "patient records older than 7
    years", and the users of "accounts of users older than 18 years"."""
    if raw.rule != "older_than":
        return False
    before = text[max(0, raw.start - REACH) : raw.start]
    kept = _last_end(_KEPT, before)
    if _last_end(_YOUNG, before) > kept or (kept < 0 and _MUST_BE.search(before)):
        return True
    if raw.spec.shift is None or raw.spec.shift[1] is not Grain.YEAR:
        return False
    if kept >= 0:
        return _last_end(_PEOPLE, before) > kept
    alone = not before.strip() and not text[raw.end : raw.end + REACH].strip(" .!?")
    return not alone or text[: raw.end].endswith(("old", "OLD", "Old"))


# ---------------------------------------------------------------------------
# Refused: a part number
# ---------------------------------------------------------------------------

_A_FIGURE = (
    r"(?:sales|revenue|turnover|profit|margin|income|expenses?|spend(?:ing)?|costs?|bookings"
    r"|billings|refunds|returns|arr|mrr|gmv|dau|wau|mau|(?:active\s+)?(?:users|customers)|active"
    r"|sign-?ups|churn|retention|engagement|traffic|sessions|visits|(?:page)?views|impressions"
    r"|clicks|conversions?|installs|downloads|transactions|orders|tickets|leads|deals|growth"
    r"|usage|volume|demand|uptime|latency|errors|incidents|average|avg|mean|total|sum|count|rate"
    r"|trend|performance|rolling|trailing)"
)
_A_CODE = r"(?:ttm|ltm|[tl]\d{1,3}[dwmqy])"
_VERSUS = r"(?:vs\.?|versus|against|compared\s+(?:to|with))"
_FIGURE_BEFORE = re.compile(
    rf"\b(?:{_A_FIGURE}\s?[\s(,:]\s?(?:(?:in|for|over|during|of|by)\s)?(?:the\s)?(?:last\s)?"
    rf"|{_A_CODE}\s{_VERSUS}\s)$",
    re.IGNORECASE,
)
_FIGURE_AFTER = re.compile(rf"\s(?:{_A_FIGURE}|{_VERSUS}\s{_A_CODE})\b", re.IGNORECASE)
#: And no name of a thing next: "orders for L30D brackets".
_NO_THING_AFTER = re.compile(
    rf"\s*(?:$|[^\w\s-]|\n|(?:and|or|by|for|in|from|to|per|with|where|only|is|was|are|were"
    rf"|{_VERSUS})(?!\w))",
    re.IGNORECASE,
)


def is_a_part_number(raw: _Raw, text: str) -> bool:
    """Whether "L30D" may be a part, or "L4W" a postcode: it is the last 30 days only by
    itself or beside a figure, "revenue L30D". Months are left: "L3M" names little else."""
    match = text[raw.start : raw.end].lower()
    if raw.rule != "trailing_months" or match[-1:] == "m":
        return False
    before, after = text[max(0, raw.start - REACH) : raw.start], text[raw.end : raw.end + REACH]
    if not before.strip() and not after.strip(" .!?"):
        return False
    if _FIGURE_AFTER.match(after) and not before.endswith("-"):
        return False
    return not (_FIGURE_BEFORE.search(before) and _NO_THING_AFTER.match(after))


# ---------------------------------------------------------------------------
# Flagged: read, but not all of it
# ---------------------------------------------------------------------------

#: A match that is a count: "3 weeks ago", "2 weeks from now", "3 days before 15 March".
_IS_A_COUNT = re.compile(
    rf"{_COUNT}\s+(?:(?:{alt(UNIT_WORDS)}|{_BIZ})\b"
    rf"|(?:{alt(WEEKDAYS)}|weekend|wknd)s?\s+(?:ago|from\s+now)\b)",
    re.IGNORECASE,
)
#: "over" after these is the verb's: "she took over 2 years ago".
_VERBS_OVER = "".join(
    rf"(?<!\b{w}\s)" for w in (
        "took", "taken", "take", "handed", "turned", "moved", "carried", "passed", "changed",
        "switched", "crossed", "went", "came", "got", "ran", "run", "rolled", "signed",
        "pulled", "fell", "won", "knocked", "started", "was", "is", "were", "all", "game",
        "gone", "brought", "bought", "left", "left it", "going", "it",
    )
)  # fmt: skip
_LIMIT_BEFORE = re.compile(
    rf"\b(?:{_NO_QUANTITY_BEFORE}(?:more|less|fewer)\s+than|at\s+least|at\s+most"
    r"|(?:older|newer|younger|more\s+recent)\s+than"
    rf"|{_VERBS_OVER}(?:over|under))\s$",
    re.IGNORECASE,
)
#: "2 to 3 weeks from 1 April", "5 or 6 days after it": the first number was dropped. And the
#: thousand of "a thousand and five days ago", which was five.
_NUMBER = rf"(?:\d{{1,3}}|(?!an?\b){COUNT_WORDS})"
_FIRST_OF_TWO = re.compile(
    # Not "invoice 77 - 2 weeks ago", nor "he is 45 and 2 years ago he moved".
    rf"(?:\b{_NUMBER}(?:[-\u2013]|\s(?:to|or)\s)|^\s*{_NUMBER}\s[-\u2013]\s)$"
    r"|\b(?:hundred|thousand)(?:\s+and)?\s$",
    re.IGNORECASE,
)
#: "within 5 business days from 3 March", "the 2 weeks from 1 April": all of the days up to
#: the one it was read as.
_A_STRETCH_BEFORE = re.compile(r"\b(?:within|up\s+to|the|first|next|last)\s$", re.IGNORECASE)
_A_STRETCH = re.compile(
    rf"{_COUNT}\s+\S+(?:\s+\S+)?\s+(?:from|following|past|before|after)\s+(?!now\b|today\b)",
    re.IGNORECASE,
)
_WITHIN_BEFORE = re.compile(r"\b(?:within|up\s+to)\s$", re.IGNORECASE)
#: "aren't older than 90 days", "not placed more than 30 days ago": the other side of it.
_IS_A_LIMIT = re.compile(
    r"(?:more|less|fewer|older|newer|younger|over|under|well|just|slightly|at\s+(?:least|most))\b",
    re.IGNORECASE,
)
_NOT_BEFORE = re.compile(r"(?:\b(?:not|never|cannot)|n['\u2019]t)\s(?:\w+\s)?$", re.IGNORECASE)
#: "sales excluding March", "every month but March", "all but Q1".
_LEAVES_OUT = r"(?:excluding|excl\.?|except(?:ing)?|apart\s+from|aside\s+from|other\s+than)"
_LEFT_OUT_BEFORE = re.compile(
    # "outside in March" is where they were, not what is left out.
    rf"\b(?:outside(?:\s+of)?\s|(?:{_LEAVES_OUT}(?:\s+for)?|without"
    r"|(?:everything|anything|all|(?:every|any)\s+[a-z]+)\s+but|but\s+not)"
    r"\s(?:(?:in|for|on|during)\s)?)(?:the\s)?$",
    re.IGNORECASE,
)
#: "but not until June", "except since March": a bound, not what is left out.
_IS_BOUNDED = re.compile(r"(?:until|till|since|before|after|by|from)\b", re.IGNORECASE)
#: "last month except Monday", "2025 excluding December": some of the period is taken out of
#: it. Not "2025 excluding VAT", which takes out no days.
_LEAVES_OUT_AFTER = re.compile(
    rf"[\s,(]{{0,3}}{_LEAVES_OUT}\s+(?:(?:for|in|on|the|all|public|bank)\s+){{0,3}}"
    rf"(?:(?:{alt(MONTH_NAMES)}|(?:{_DAY_NAMES}|weekend|weekday)s?|holidays|today|yesterday"
    r"|[qh]\s*[1-4]|(?:19|20)\d{2})\b(?!\s+(?:pay|rates?)\b)"
    # A day, not "3rd-party sales" or "1st line support".
    r"|\d{1,2}(?:st|nd|rd|th)(?=\s*(?:$|[.,;:)!?&])"
    rf"|\s+(?:of|and|or|to|{alt(MONTH_NAMES)})\b)"
    r"|(?:first|last|this)\s+(?:\w+\s+)?(?:day|week|month|quarter)s?\b)",
    re.IGNORECASE,
)
_LEAVES_OUT_GAP = re.compile(
    rf"[\s,(]{{0,3}}{_LEAVES_OUT}\s+(?:(?:for|in|the)\s+){{0,2}}$", re.IGNORECASE
)
_NOT_COUNTED = r"(?<!\d\s)" + "".join(
    rf"(?<!\b{words}\s)" for words in (
        r"how\smany", r"number\sof", r"count\sof", r"couple\sof", "total", "few", "several",
        *(w for w in CARDINALS if w not in ("a", "an")),
    )
)  # fmt: skip
#: "Mondays in March", "weekdays last week", "every Monday in March": not all of March. But
#: "how many Mondays in March" asks about all of it, and "took 5 business days in March".
_SOME_DAYS_BEFORE = re.compile(
    rf"\b(?:{_NOT_COUNTED}{_SOME_DAYS}"
    rf"|(?:every|each)\s+(?:other\s+)?(?:{_DAY_NAMES}|weekday|weekend|{_BIZ})"
    rf"|(?:first|last|final)\s+{_COUNT}\s+(?:{_DAY_NAMES}|weekend)s)"
    r"\s(?:(?:in|of|during|for|over|from|throughout)\s)?(?:the\s)?$",
    re.IGNORECASE,
)
_SOME_DAYS_AFTER = re.compile(rf"(?:'s)?\s+(?:on\s+)?{_SOME_DAYS}\b", re.IGNORECASE)
#: "3 quarters of 2025", "last year 3 quarters": some of the year, and it does not say which.
_SOME_QUARTERS = r"\b\d{1,2}\s*(?:quarters|qtrs|halves)"
_SOME_QUARTERS_BEFORE = re.compile(
    rf"{_SOME_QUARTERS}\s(?:(?:in|of|during)\s)?(?:the\s)?$", re.IGNORECASE
)
_SOME_QUARTERS_AFTER = re.compile(rf"(?:'s)?\s+{_SOME_QUARTERS}\b", re.IGNORECASE)
_A_YEAR = r"(?:(?:19|20)\d{2}(?:[-/]\d{2,4})?|(?:\w+\s+){0,3}year|(?:\w+\s+)?[fc]\.?y\.?[\s'\d/-]*)"
#: Or a bound the count is measured to, "3 quarters up to March 2025".
_OPENS_WITH_A_YEAR = re.compile(
    rf"(?:{_A_YEAR}|up\s+to|through|thru|until|till)(?!\w)", re.IGNORECASE
)
_ENDS_WITH_A_YEAR = re.compile(rf"\b{_A_YEAR}$", re.IGNORECASE)
#: "3 weeks after last month", "5 business days from March 2026": moved by a count that
#: could not be put on it.
_COUNT_BEFORE = re.compile(
    rf"\b{_COUNT}\s+(?:(?:{alt(UNIT_WORDS)}|{_BIZ}|weekdays?)\s+)"
    r"(?:before|after|from|following|prior\s+to)\s(?:the\s)?$",
    re.IGNORECASE,
)
_COUNT_THEN_A_BOUND = re.compile(
    rf"\b{_COUNT}\s+(?:(?:{alt(UNIT_WORDS)}|weekday)s?|{_BIZ})\s$", re.IGNORECASE
)
#: "5 business days from 3 March to 10 March": the dates say it all.
#: And "within 2 weeks from today", "last 30 days before today" are counted from it as it is.
_HAS_AN_END = re.compile(
    r"\w+\s+(?:today|now)$|from\b.*?(?:\b(?:to|until|till|through|thru)\b|[-\u2013])", re.I | re.S
)
_STARTS_AS_A_BOUND = re.compile(r"(?:before|after|from|prior\s+to)\b", re.IGNORECASE)
#: "the weekend before the launch", "weekend of the wedding": which weekend, it does not say.
_A_WEEKEND = re.compile(r"(?:the\s+)?(?:weekend|wknd)", re.IGNORECASE)
_NAMED_FROM = re.compile(r"\s+(?:before|after|following|of)\s+['\"]?[a-z\d]\w*", re.IGNORECASE)
#: "the Monday before 15 March": a day found from a date, and no bound.
_A_DAY_OR_WEEKEND = rf"(?:{_DAY_NAMES}|weekend|wknd)"
_ENDS_IN_A_DAY = re.compile(rf"\b(?<!last\s)(?<!next\s)(?<!this\s){_A_DAY_OR_WEEKEND}\s$", re.I)
_IS_A_DAY = re.compile(rf"(?:the\s+)?{_A_DAY_OR_WEEKEND}$", re.IGNORECASE)
_THEN_A_DATE = re.compile(r"\s+(?:before|after)\s+", re.IGNORECASE)
#: "last week but one of the term", "last fortnight but one": not the last one, or it may not
#: be. "Last week but one or two were late" is.
_LAST_ONE = re.compile(
    r"(?:the\s+)?(?:(?:last|next|previous|prior|past|coming)\s|\w+\s+before\s+last$)", re.I
)
_BUT_ONE_AFTER = re.compile(
    r"\s+but\s+(?:one|two|three)(?:\s+(?:of|in|for|from|at|on|with|and|is|was)\b"
    r"|'s\b|\s*(?:$|[\n.,;:!?)]))",
    re.IGNORECASE,
)
#: "We closed every ticket last week but one": skipped by "one" may be a ticket.
_ENDS_BUT_ONE = re.compile(r"\bbut\s+(?:one|two|three)$", re.IGNORECASE)
_ALL_OF_THEM = re.compile(
    r"\b(?:all|each|every(?:one|body|thing)?|any(?:one|body|thing)?|none|nobody|nothing)\b", re.I
)

#: "within 2 weeks after the launch", "the last 2 weeks before the launch": counted from the
#: launch, not from today.
_A_WINDOW = re.compile(rf"within\s|(?:the\s+)?(?:last|next)\s+{_COUNT}\s", re.IGNORECASE)
_WINDOW_FROM = re.compile(r"\s+(?:before|after|from)\s+(?:the|our|my|your|their)\b", re.I)
_WINDOW_FROM_A_DATE = re.compile(r"\s+(?:before|after|from)\s+(?!today\b|now\b)", re.IGNORECASE)
#: Between the members of a list, which share the words before it: "excluding March and
#: April", "Mondays in March, April and May".
_LISTED = re.compile(r"\s*(?:,\s*(?:(?:and|or)\s)?|(?:and|or)\s|&\s)\s*(?:the\s)?", re.I)


#: "Excluding March, April beat it": opening the sentence, it is done at the comma, where
#: more words follow. "Excluding March, April." is a list.
_OPENS_LEFT_OUT = re.compile(rf"(?:^|[\n.;:!?]\s*){_LEAVES_OUT}\s[^,]*$", re.IGNORECASE)
_MORE_WORDS = re.compile(r"\s+[a-z]", re.IGNORECASE)
#: "Mondays in March, April was normal": April is what the next words are about.
_THEN_A_VERB = re.compile(
    r"\s+(?:is|was|are|were|has|had|have|will|did|does|saw|beat|rose|fell|grew|dropped|went|came"
    r"|looks?|looked)\b",
    re.IGNORECASE,
)


def shares_its_lead(gaps: list[str], text: str, ends: list[int]) -> list[bool]:
    """For each match, whether the words before the one ahead of it are about it too: April
    in "excluding March and April". ``gaps`` is what stands before each match, and ``ends``
    is where each ends."""
    shared = [idx > 0 and _LISTED.fullmatch(gap) is not None for idx, gap in enumerate(gaps)]
    # From the end: whether "and" is still to come in the list each is in.
    joined = False
    for idx in range(len(gaps) - 1, 0, -1):
        if not shared[idx]:
            joined = False
            continue
        if joined:
            continue
        after = text[ends[idx] : ends[idx] + 12]
        first = gaps[idx - 1][-REACH:] if not shared[idx - 1] else None
        link = " ".join(gaps[idx].split()).lower()
        if link == ",":
            opens = first is not None and _OPENS_LEFT_OUT.search(first) and _MORE_WORDS.match(after)
            shared[idx] = not (_THEN_A_VERB.match(after) or opens)
        else:
            # "Excluding March, and April was great": two clauses, not a list of two.
            joined = True
            if first is not None and link[:1] == "," and _THEN_A_VERB.match(after):
                shared[idx] = joined = False
    return shared


def unread_beside(
    match: str, before: str, after: str, *, lead: str, day_before: str | None, then_a_date: bool
) -> str | None:
    """The words straight before or after ``match`` that make it another period, if any.

    ``lead`` is what stands before the list this one is in, or before it alone.
    ``day_before`` is the match this one touches, if there is one, and ``then_a_date``
    whether another touches its end: "weekend before last week" is two matches.
    """
    bounded = _IS_BOUNDED.match(match) is not None
    found = _SOME_DAYS_BEFORE.search(lead) or _COUNT_BEFORE.search(before)
    # What stands beside the match is looked at first where it settles it: most often there
    # is nothing, and looking there is quicker than reading the match.
    if found is None:
        quarters = _SOME_QUARTERS_BEFORE.search(before)
        found = quarters if quarters is not None and _OPENS_WITH_A_YEAR.match(match) else None
    if found is None:
        quarters = _SOME_QUARTERS_AFTER.match(after)
        found = quarters if quarters is not None and _ENDS_WITH_A_YEAR.search(match) else None
    if found is None and before and _IS_A_COUNT.match(match):
        found = _LIMIT_BEFORE.search(before) or _FIRST_OF_TWO.search(before)
        if found is None:
            stretch = _A_STRETCH_BEFORE if _A_STRETCH.match(match) else _WITHIN_BEFORE
            found = stretch.search(before)
    if found is None and before and _IS_A_LIMIT.match(match):
        found = _NOT_BEFORE.search(before)
    if found is None and not bounded:
        found = _LEFT_OUT_BEFORE.search(lead)
    if found is None and _STARTS_AS_A_BOUND.match(match):
        counted = _COUNT_THEN_A_BOUND.search(f"{day_before} " if day_before else before)
        found = (None if _HAS_AN_END.match(match) else counted) or (
            _ENDS_IN_A_DAY.search(f"{day_before} " if day_before else before)
            if match[:1] in "aAbB"
            else None
        )
    if found is None:
        found = _LEAVES_OUT_AFTER.match(after) or _SOME_DAYS_AFTER.match(after)
    if found is None and _A_WEEKEND.fullmatch(match):
        found = _NAMED_FROM.match(after)
    if found is None and then_a_date and _IS_A_DAY.fullmatch(match):
        found = _THEN_A_DATE.match(after)
    if found is None and _A_WINDOW.match(match):
        found = (_WINDOW_FROM_A_DATE if then_a_date else _WINDOW_FROM).match(after)
    if found is None:
        but_one = _BUT_ONE_AFTER.match(after)
        found = but_one if but_one is not None and _LAST_ONE.match(match) else None
    if found is None and before and _ENDS_BUT_ONE.search(match):
        found = _ALL_OF_THEM.search(before)
    return None if found is None else found.group(0).strip(" ,(")


def leaves_some_out(after: str) -> bool:
    """Whether what follows a period takes some of it away: "2026 except Q1"."""
    return _LEAVES_OUT_AFTER.match(after) is not None


#: "In Q3, 5 of 2024 stores closed": the 5 are 2024's, and the Q3 is with them. Not "of the
#: 2024 intake", which says which intake and not when.
_NAMED_PERIODS = frozenset({Kind.ABS_DAY, Kind.ABS_MONTH, Kind.ABS_QUARTER, Kind.ABS_HALF})
_SOME_OF_A_YEAR = re.compile(r"\s*,\s*\d{1,2}\s+of\s+$", re.IGNORECASE)


def years_from_what_is_beside(
    raws: list[_Raw], text: str, is_a_year: Callable[[_Raw], bool]
) -> None:
    """Give a period with no year the one said beside it: the Q1 of "2026 except Q1" is
    2026's, and so is the Q3 of "in Q3, 5 of 2026 stores closed".

    ``is_a_year`` tells a year from a count: "we sold 2000 except in March"."""
    for a, b in zip(raws, raws[1:], strict=False):
        if (
            a.spec.kind in _NAMED_PERIODS
            and a.spec.year is None
            and a.spec.year_offset is None
            and b.spec.kind is Kind.ABS_YEAR
            and b.spec.year is not None
            and _SOME_OF_A_YEAR.match(text[a.end : b.start])
        ):
            basis = a.spec.basis if a.spec.basis is not None else b.spec.basis
            a.spec = a.spec.with_(year=b.spec.year, basis=basis)
        if (
            a.spec.year is not None
            and b.spec.year is None
            and b.spec.year_offset is None
            and not b.spec.is_relative
            and _LEAVES_OUT_GAP.match(text[a.end : b.start])
            and is_a_year(a)
        ):
            basis = b.spec.basis if b.spec.basis is not None else a.spec.basis
            b.spec = b.spec.with_(year=a.spec.year, basis=basis)
