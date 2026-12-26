"""The words between dates and around them: what links two dates into a span, a list or a
comparison, and the modifiers and qualifiers before and after a date.
"""

from __future__ import annotations

import re
from dataclasses import dataclass

from .spec import Kind, Spec
from .types import Mod
from .vocab import (
    BUSINESS_DAYS,
    COUNT_WORDS,
    MONTH_NAMES,
    UNIT_WORDS,
    WEEKDAY_NAMES,
    alt,
)

# ---------------------------------------------------------------------------
# Connectors, comparisons and modifiers
# ---------------------------------------------------------------------------

#: A gap that joins two periods into one span.
_STRONG_LINK = re.compile(
    r"^\s*(?:to|through(?:\s+to)?|thru(?:\s+to)?|until|till|up\s*to|upto|-|–|—)\s*$", re.I
)
#: "and" joins a range only when nothing suggests a list.
#: "and" joins a range only when nothing suggests a list. A relative period after it may
#: keep its article: "2024 and the year before".
_WEAK_LINK = re.compile(r"^\s*(?:and|&)\s*(?:the\s+)?$", re.IGNORECASE)
#: A comma means the writer is enumerating, not describing a span; so does "or".
#: REGRESSION: "in 2012 or 2013" was 2012 alone -- "or" linked nothing, and the second
#: year, left without a cue, was dropped.
_LIST_LINK = re.compile(
    # "(?:,\s*)?" rather than ",?\s*": after the leading \s*, a second bare \s* made a long
    # run of spaces quadratic to match.
    r"^\s*(?:,\s*(?:and\s+|or\s+)?|(?:,\s*)?(?:or|and/or)\s+"
    # REGRESSION: each of these left the two periods unrelated, and a bare year after
    # them unread: "Q1 FY25 as well as Q1 FY26", "2023 plus 2024".
    r"|(?:as\s+well\s+as|along\s+with|together\s+with|plus)\s+|\+\s*)(?:the\s+)?$",
    re.IGNORECASE,
)
#: "Jan/Feb 2024" lists; "2024-03-15/2024-03-20" is an ISO interval. The ends decide.
_SLASH_LINK = re.compile(r"^\s*/\s*$")

#: Up to three plain words -- no comma, no full stop -- on either side of a comparison:
#: "claims in Q1 FY25 vs claims in Q1 FY26", "Q1 FY25 claims vs Q1 FY26 claims", "Q1 FY25
#: was higher than Q1 FY26". REGRESSION: the measure written again on either side left the
#: two periods unrelated.
_GAP_WORDS = r"(?:[a-z]+\s+){0,3}?"
_GAP_WORDS_AFTER = rf"\s+{_GAP_WORDS}(?:(?:in|for|during|of|on|at)\s+)?(?:the\s+)?"
#: Gaps that mean "these are two things being contrasted", never one range. REGRESSION:
#: "compared to the previous month" linked nothing, for the "the"; "v/s", "as against",
#: "as compared to", "in comparison with", "vis-a-vis", "how does A compare to B" and "A
#: stacks up against B" linked nothing at all.
_COMPARISON_GAP = re.compile(
    rf"^\s*{_GAP_WORDS}(?:vs\.?|v\.?|v/s|v\.s\.?|versus|against|vis[-\s]+[aà][-\s]+vis"
    r"|(?:as\s+)?compared\s+(?:to|with|against)|in\s+comparison\s+(?:to|with)|as\s+against"
    r"|relative\s+to|compares?\s+(?:to|with|against)|(?:stacks?|measures?)\s+up\s+(?:against|to)"
    rf"|than){_GAP_WORDS_AFTER}$"
    # "over" only on its own, since it is a preposition first: "spread over three regions".
    r"|^\s*over\s+(?:the\s+)?$",
    re.IGNORECASE,
)
#: Text before the first period that turns even a plain "to" into a comparison. "the
#: difference between Q1 and Q3" compares two quarters, where "between Q1 and Q3" is a
#: span: REGRESSION -- it ran from Q1 to Q3, holding a quarter nobody named.
_COMPARISON_LEAD = re.compile(
    r"\b(?:(?:compare[ds]?|comparing|comparison|benchmark(?:ed)?|contrast)\b"
    r"|(?:differences?|variances?|gaps?|deltas?)\b[^.;!?]{0,24}?\bbetween\b)[^.;!?]{0,24}$",
    re.I,
)
#: After such a lead, "with" compares, and "and", "to" and "with" may carry the measure
#: written again: "compare claims paid in Q1 FY25 with Q1 FY26", "compare claims in Q1
#: FY25 with claims in Q1 FY26". On their own they tie nothing together -- "sales in Q1
#: with returns in Q2". REGRESSION: after "compare" each linked nothing, so the two
#: quarters came back as unrelated, where "vs" made them one comparison.
_LED_LINK = re.compile(rf"^\s*{_GAP_WORDS}(?:with|to|and|&){_GAP_WORDS_AFTER}$", re.IGNORECASE)

_MOD_PREFIXES: tuple[tuple[re.Pattern[str], Mod], ...] = (
    (re.compile(r"\bas\s+(?:of|on|at)\s+$", re.IGNORECASE), Mod.AS_OF),
    # Inclusive and negated bounds come first. Each ends in a word a plain prefix below
    # would claim on its own -- "on or after" ends in "after", "not before" in "before" --
    # and read that way the boundary day is lost ("on or after 1 April" began on the 2nd)
    # or the meaning is reversed ("not before 1 April" meant up to 31 March).
    # REGRESSION: "not later than March" was after March -- the "not" unread -- and "on and
    # after 15 March" began on the 16th.
    (
        re.compile(
            r"\b(?:(?:on|in)\s+(?:or|and)\s+after|not\s+before|no[t]?\s+earlier\s+than"
            r"|from\s+and\s+including|as\s+from|with\s+effect\s+from|w\.?\s?e\.?\s?f)\.?\s+$",
            re.IGNORECASE,
        ),
        Mod.SINCE,
    ),
    (
        re.compile(
            r"\b(?:(?:on|in)\s+(?:or|and)\s+before|not\s+after|no[t]?\s+later\s+than"
            r"|(?:up\s+to|until|till)\s+and\s+including|by)\s+$",
            re.IGNORECASE,
        ),
        Mod.UNTIL,
    ),
    # "starting 2012", "beginning from Q1": REGRESSION -- the word was not read, and the
    # answer was 2012 alone rather than everything from it.
    (
        re.compile(
            r"\b(?:since|(?:starting|beginning|commencing)(?:\s+(?:from|in|on|with))?)\s+$",
            re.IGNORECASE,
        ),
        Mod.SINCE,
    ),
    # "ahead of", "preceding", "older than", "pre March". REGRESSION: each was dropped, and
    # the answer was the period itself.
    (
        re.compile(
            r"\b(?:prior\s+to|earlier\s+than|before|ahead\s+of|preceding|older\s+than|pre)\s+$",
            re.IGNORECASE,
        ),
        Mod.BEFORE,
    ),
    (re.compile(r"\bpre-$", re.IGNORECASE), Mod.BEFORE),
    # "through 31 March" on its own is a deadline, inclusive. Inside a range ("Jan through
    # Mar") the two ends are merged before any modifier is looked for, so this never sees it.
    # "til", "untill", "uptil" as they are typed.
    (
        re.compile(r"\b(?:up\s*to|upto|until|untill|till|til|uptil|through|thru)\s+$", re.I),
        Mod.UNTIL,
    ),
    # Not "post March" without its hyphen: "post March figures" is a verb as often.
    (
        re.compile(
            # "newer than 1 March" was 1 March alone.
            r"\b(?:after|later\s+than|newer\s+than|more\s+recent\s+than|subsequent\s+to"
            r"|beyond)\s+$",
            re.IGNORECASE,
        ),
        Mod.AFTER,
    ),
    (re.compile(r"\bpost-$", re.IGNORECASE), Mod.AFTER),
)
#: The prefixes above as one pattern, searched once rather than each in turn. Every one
#: ends where the date starts, so the leftmost match is the longest phrase -- "no later
#: than" over "later than", "on or after" over "after" -- the precedence the list keeps.
_MOD_PREFIX_ANY = re.compile(
    "|".join(f"(?P<m{i}>{p.pattern})" for i, (p, _) in enumerate(_MOD_PREFIXES)), re.IGNORECASE
)
#: The words those prefixes can end in. Most dates follow some other word -- "in", "for",
#: a measure -- and need no search at all.
_PREFIX_LAST_WORDS = frozenset({
    "of", "on", "at", "after", "before", "than", "including", "from", "wef", "w.e.f", "by",
    "e.f", "f",  # "w.e. f." and "w e f", spaced as people type it
    "since", "starting", "beginning", "commencing", "in", "with", "to", "preceding", "pre",
    "upto", "until", "untill", "till", "til", "uptil", "through", "thru", "beyond",
})


def _prefix_mod(before: str) -> re.Match[str] | None:
    """The bounding words straight before a date -- "no later than", "w.e.f." -- if any."""
    if before.endswith("-"):
        return _MOD_PREFIX_ANY.search(before)  # "pre-2012", "post-2012"
    if not before[-1:].isspace():
        return None
    words = before.split()
    if not words or words[-1].rstrip(".").lower() not in _PREFIX_LAST_WORDS:
        return None
    return _MOD_PREFIX_ANY.search(before)

#: As a query is written: ">= 2024-03-15". REGRESSION: the operator was not read, and the
#: answer was the day alone. Looked for only when one of its characters is there.
_OPERATOR = re.compile(r"(?:^|[\s(])(>=|=>|≥|<=|=<|≤|>|<)\s*$")
_OPERATOR_MOD = {
    ">=": Mod.SINCE, "=>": Mod.SINCE, "≥": Mod.SINCE,
    "<=": Mod.UNTIL, "=<": Mod.UNTIL, "≤": Mod.UNTIL,
    ">": Mod.AFTER, "<": Mod.BEFORE,
}  # fmt: skip
_OPERATOR_CHARS = frozenset("<>≥≤")


def _operator_before(before: str) -> re.Match[str] | None:
    """A comparison operator straight before a date, if there is one."""
    return _OPERATOR.search(before) if not _OPERATOR_CHARS.isdisjoint(before) else None


#: "from" starts something only when what follows is a single day: "from 1 April",
#: "from Monday". After a period it more often names a source -- "the figures from Q1" are
#: Q1's figures, not everything since -- so a period after "from" is left as it is.
_FROM_PREFIX = re.compile(r"\bfrom\s+$", re.IGNORECASE)
#: Unless it goes on: "from 2012 forward", "from Q1 on". Only after "from", and only where
#: the clause ends -- "let's march forward" and "Q1 on the west coast" are not dates.
#: REGRESSION: each was the period alone.
_FROM_FORWARD = re.compile(r"^\s*(?:forwards?|on)(?=\s*(?:[.,;:!?)]|$))", re.IGNORECASE)
_DAY_KINDS = frozenset({Kind.ABS_DAY, Kind.DAY_KEYWORD, Kind.WEEKDAY})


def _a_day_from_today(spec: Spec) -> bool:
    """One day named from today -- "today", "tomorrow", "Friday", "next Monday" -- which a
    count can move on from, as it moves on from "15 March". Not a run of weekdays."""
    return spec.kind is Kind.DAY_KEYWORD or (
        spec.kind is Kind.WEEKDAY and spec.weekday_span is None and spec.count is None
    )


def _names_a_day(spec: Spec) -> bool:
    """Whether ``spec`` is one day: "15 March", but also "15th of March", "the 15th", "the
    last day of March", "the first Monday of March" -- a day picked out of a period.

    REGRESSION: only the first kind counted, so "from 15 March" ran onwards while "from
    15th of March" was the 15th alone.
    """
    return (
        spec.kind in _DAY_KINDS
        or spec.day_of_period is not None
        or spec.nth_weekday is not None
    )
_COUNT_WORD = rf"(?:\d{{1,3}}|{COUNT_WORDS})"
#: "two weeks from Friday" counts on from Friday; it does not start there. A duration
#: ahead of "from" leaves the word for the safety net, which flags the phrase as partial.
_DURATION_FROM = re.compile(
    rf"\b{_COUNT_WORD}\s+(?:(?:day|week|fortnight|month|quarter|half|year)s?|{BUSINESS_DAYS})"
    r"\s+from\s+$",
    re.IGNORECASE,
)
#: "two weeks from 1 April", "two weeks following 1 April", "two weeks past 1 April": the
#: date moved on by the count. REGRESSION: the count was dropped, and the answer was the
#: date itself. "5 business days from 3 March" steps over weekends and holidays. REGRESSION:
#: it was everything from the 3rd on.
_COUNT_ON = re.compile(
    rf"\b({_COUNT_WORD})\s+({alt(UNIT_WORDS)}|{BUSINESS_DAYS})\s+(?:from|following|past)\s+$",
    re.IGNORECASE,
)
#: "1 April 2024 + 2 weeks", "15 March 2024 minus 3 days", "March 2024 plus a year". Not
#: a bare "-": "1 April - 15 April" is a span.
_PLUS_COUNT = re.compile(
    rf"^\s*(plus|\+|minus)\s*({_COUNT_WORD})\s+({alt(UNIT_WORDS)}|{BUSINESS_DAYS})\b", re.IGNORECASE
)
_PLUS_STARTS = frozenset("+pPmM")
_COUNT_ON_HINT = re.compile(r"(?:from|following|past)\s+$", re.IGNORECASE)

#: Not followed by the start of another date: a number, a quarter or half, a month, a
#: fiscal or calendar year, or a word counting from today.
_NO_DATE_AFTER = (
    rf"(?!\s+(?:the\s+)?(?:\d|[qh]\s*\d|(?:{alt(MONTH_NAMES)}|fy|cy|last|next|this|today"
    rf"|yesterday|tomorrow)\b))"
)

#: "before the end of March" is a deadline for all of March, not "before its last third".
_END_OF = re.compile(r"(?:the\s+)?end\s+of\b", re.IGNORECASE)
_MOD_SUFFIXES: tuple[tuple[re.Pattern[str], Mod | None], ...] = (
    (re.compile(r"^\s*onwards?\b", re.IGNORECASE), Mod.SINCE),
    # "2012 and later", "2012 or after": everything from it, inclusive -- but not when
    # another date follows, as in "Q1 and after Q2", where the word is that date's.
    # REGRESSION (found by Hypothesis): "1Q and since 1Q" gave the word to both quarters,
    # and the two matches overlapped.
    (
        re.compile(rf"^\s*(?:and|or)\s+(?:later|after|beyond|onwards?)\b{_NO_DATE_AFTER}", re.I),
        Mod.SINCE,
    ),
    # Not before one unit: "2024 and prior year" is two years. REGRESSION: it was "up to
    # 2024", with the prior year beside it. "2012 and prior years" is still up to 2012.
    (
        re.compile(
            rf"^\s*(?:and|or)\s+(?:earlier|before|prior)\b{_NO_DATE_AFTER}"
            r"(?!\s+(?:year|quarter|month|week|fortnight|half|day|period)\b)",
            re.I,
        ),
        Mod.UNTIL,
    ),
    (re.compile(r"^\s*to\s+date\b", re.IGNORECASE), None),  # handled by the to_date rule
)

#: Words that introduce a range and belong inside its span -- leaving them out makes
#: substitution ungrammatical ("between from April to September"). "the years" may follow:
#: "between the years 2010 and 2015".
_RANGE_LEAD = re.compile(
    r"\b(?:from|between|betwn|b/w)\s+(?:the\s+)?(?:(?:years?|period)\s+)?$", re.IGNORECASE
)

#: The only words that make "and" a span rather than a list: "between March and June".
#: Not "from" -- "the figures from Q1 and Q3" are each quarter's figures.
_BETWEEN_LEAD = re.compile(
    r"\b(?:between|betwn|b/w)\s+(?:the\s+)?(?:(?:years?|period)\s+)?$", re.IGNORECASE
)

#: Words that make a bare month or year read as a date rather than a noun.
_CUE = re.compile(
    r"\b(?:in|on|at|for|during|of|since|from|until|till|by|through|throughout|between|before|after|"
    r"no\s+(?:later|earlier)\s+than|"
    r"vs|versus|compared\s+(?:to|with)|v/s|v\.s|as\s+against|"
    # The words that make "to" a comparison: "compare 2023 with 2024". REGRESSION: both
    # years were dropped, there being no other cue.
    r"compare[ds]?|comparing|comparison|benchmark(?:ed)?|contrast|"
    r"sales|revenue|profit|data|report|numbers|figures|results|performance|growth|"
    r"spend|cost|budget|forecast|actuals|"
    # Everyday text, not just reporting. Without these "Can we meet Thursday?" and
    # "Rent is due on the 1st" found nothing, which is most of how dates get written.
    r"meet|meeting|due|deadline|scheduled|schedule|booked|book|expires|expiry|effective|"
    r"dated|born|joined|starts|starting|ends|ending|arrives|arriving|departing|returning|"
    r"delivered|delivery|ships|shipping|submitted|signed|executed|commencing|"
    r"admitted|discharged|appointment|renew|renewal|payable|"
    # "the years 2012 through 2014", "for the period 2012-2014".
    r"years?|period)"
    # An article may sit between the cue and the date: "on the 15th", "in the March figures".
    r"(?:\s+the)?\W*$",
    re.IGNORECASE,
)

#: Nouns that make a *preceding* month read as a date -- "the March figures", where "the"
#: is no cue at all. Only honoured for a capitalised month, because "it may report a loss"
#: is a modal verb and "they march to the capitol" is a march.
_TRAILING_CUE = re.compile(
    r"^(?:'s)?\W*(?:sales|revenue|revenues|profit|profits|data|report|reports|numbers|figures|"
    r"results|performance|growth|spend|costs?|budget|forecast|actuals|earnings|totals?|"
    r"quarter|close|invoices?|statements?|cohort|intake|targets?|releases?|launch|"
    r"deadline|payroll|salary|rent|billing|renewals?)\b",
    re.IGNORECASE,
)

#: Titles that make whatever follows a person: "Dr. June Patel".
_NAME_TITLE = re.compile(
    r"\b(?:mr|mrs|ms|miss|dr|prof|professor|sir|madam|rev)\.?\s+$", re.IGNORECASE
)

#: Things a person does and a month does not. Deliberately excludes "is"/"was"/"will",
#: which read fine either way -- "sales in June was strong" must stay a date.
_PERSON_VERB = re.compile(
    r"^\s+(?:said|says|told|tells|asked|asks|thinks|thought|wants|wanted|joined|joins|"
    r"resigned|wrote|writes|replied|replies|emailed|emails|phoned|signed|signs|agreed|"
    r"agrees|mentioned|mentions|confirmed|confirms|approved|approves|reviewed|reviews|"
    r"suggested|suggests|recommended|recommends|complained|apologised|apologized)\b",
    re.IGNORECASE,
)

#: A capitalised word straight after a capitalised month -- "June Patel" -- unless it is
#: one of the nouns a month legitimately qualifies ("June Quarter"), or a word joining it
#: to another date: REGRESSION -- in "March Vs June" March was taken for a person.
_SURNAME = re.compile(r"^\s+([A-Z][a-z]+)")
_JOINING_WORDS = frozenset({
    "vs", "versus", "and", "or", "to", "through", "thru", "till", "until", "against",
    "compared", "plus", "than", "over",
})

#: "June's laptop" is a person; "March's figures" is a month. The noun decides.
_POSSESSIVE = re.compile(r"^'s\s+([A-Za-z]+)")

#: Nouns a month can own or qualify, so they are never surname or possessive evidence.
_MONTH_NOUNS = frozenset({
    "quarter", "month", "year", "half", "period", "results", "figures", "numbers",
    "revenue", "revenues", "sales", "report", "reports", "data", "total", "totals",
    "earnings", "close", "forecast", "budget", "actuals", "performance", "growth",
    "spend", "cost", "costs", "invoice", "invoices", "statement", "statements",
    "onwards", "quarterly", "monthly", "target", "targets", "run", "intake", "cohort",
})

#: Rules whose matches are weak enough to need a cue in "balanced" mode.
_WEAK_RULES = frozenset(
    {"month", "bare_year", "weekday", "ordinal_day", "week_bare", "quoted_year"}
)

#: In front of these, a dotted number is a version, not a date: "version 2.1.2024".
_VERSION_LEAD = re.compile(
    r"\b(?:v|ver|version|release|rel|build|rev|revision|firmware|update|patch)\.?\s*$",
    re.IGNORECASE,
)

#: Rules that only mean something joined to the date before them: "to present", "to date".
_ENDS_ONLY = frozenset({"to_now"})

#: Words that change which days a period covers. Left unread beside a match, the answer is
#: not the one the writer asked for -- "March 2024 to date" is not all of March 2024. We
#: cannot resolve every combination, but we can refuse to pretend we read it.
#: A clock time. It has to carry am/pm or a colon: a bare number beside a date is far more
#: often a day or a year, and "15 Mar 24" must not read its own year as four in the morning.
_CLOCK = (
    r"(?:\d{1,2}(?::\d{2})?\s*(?:a\.m\.|p\.m\.|am|pm)|\d{1,2}:\d{2}|noon|midday|midnight)"
)

_QUALIFIER_AFTER = re.compile(
    r"^\W*(?:to\s+date|ago|onwards?|or\s+(?:later|earlier)|ytd|mtd|qtd)\b"
    # "yesterday at 2pm" is a moment; the answer is a whole day. That is a wider period
    # than the one asked for, so it may not be wrong, but it is certainly not complete.
    # Only a preposition counts: a clock time sitting straight against a date is part of a
    # timestamp -- "2024-03-15T14:30:00Z", "Mar 15 14:30:00" -- where the day is the
    # documented answer and nothing was overlooked.
    rf"|^\W*(?:at|by|around|@)\s*{_CLOCK}(?!\w)"
    # A part of the day needs no preposition: "tomorrow morning" is half a day at most.
    r"|^\s+(?:morning|afternoon|evening|night|lunchtime|midday|noon)\b",
    re.IGNORECASE,
)

#: The "-25" of "Q3 2024-25", where nothing said whether 2024-25 is one fiscal year or two.
_SPLIT_YEAR_TAIL = re.compile(r"^[-/]'?\d{2}(?![\d/-])")

#: "next Monday week", "Monday week" -- British for the Monday after next. Read as the
#: weekday alone it is a week early, so a weekday followed by "week" is a partial read.
_WEEKDAY_THEN_WEEK = re.compile(r"^\s+week\b(?!\s*\d)", re.IGNORECASE)
_ENDS_IN_WEEKDAY = re.compile(rf"\b(?:{alt(WEEKDAY_NAMES)})\s*$", re.IGNORECASE)
#: "a week on Monday", "two weeks from Friday" -- a weekday pushed on by a stated count.
_WEEKS_ON = re.compile(
    r"\b(?:a|one|two|three|\d+)\s+weeks?\s+(?:on|from)\s+$", re.IGNORECASE
)
#: "the week of", "the quarter of", "week commencing" -- a period named by a date in it.
_UNIT_OF = re.compile(
    r"\b(week|month|quarter|half|year)\s+(?:of|commencing|beginning|starting)\s+(?:the\s+)?$",
    re.IGNORECASE,
)
# One blank, then the rest of the run left to "\W*", which takes blanks too: "\s+\W*" tries
# every split of a long run of blanks between the two, and so costs its length squared.
_QUALIFIER_BEFORE = re.compile(
    r"\b(?:first\s+half|second\s+half|latter\s+half|beginning|start|early|middle|mid|late|"
    r"end|same|this\s+time|\d{1,2}(?:st|nd|rd|th))\s(?:\s*(?:of|in)\s)?\W*$"
    # "a year from March" is March next year, not March. Only "from now"/"from today"
    # are actually resolved, so any other tail here is a period we did not compute.
    r"|\b(?:a|an|\d{1,2}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)\s+"
    r"(?:day|week|fortnight|month|quarter|half|year)s?\s+from\s(?:\s*the\s)?\W*$"
    # "between 2 and 5 years ago" is a run of years; only its far end was read.
    r"|\bbetween\s+(?:\d{1,3}|one|two|three|four|five|six|seven|eight|nine|ten)\s+and\s+$"
    # "within 30 days of 15 March": a window around the date, either side of it.
    r"|\bwithin\s+(?:a|an|\d{1,3}|one|two|three|four|five|six|seven|eight|nine|ten)\s+"
    r"(?:day|week|fortnight|month|quarter|year)s?\s+of\s+(?:the\s+)?$"
    # The same clock time, on the other side: "at 3pm on Tuesday", "between 2pm and 4pm
    # yesterday".
    rf"|\b(?:at|by|around)\s+{_CLOCK}(?:\s+(?:on|of))?\s*\W*$"
    # Two clocks first, so "between 2pm and 4pm yesterday" reports the window it dropped
    # rather than just the "4pm" nearest the match. Leftmost wins, so order is enough.
    rf"|\b{_CLOCK}\s*(?:and|to|till|until|-)\s*{_CLOCK}\s*\W*$"
    rf"|\b{_CLOCK}\s*\W*$",
    re.IGNORECASE,
)


#: An nth-of phrase whose period went unread: "last day of term", "the last Friday of her
#: career", "last 3 months of the year". The rules that cover the targets we *can* read run
#: first, so anything still shaped like this had its target dropped -- and the answer is
#: then a different date, not a rounder one. "last day of term" resolves to yesterday.
_NTH_LEAD = re.compile(
    r"^(?:the\s+)?(?:last|first|final|second|third|fourth|fifth|"
    r"\d{1,2}(?:st|nd|rd|th))\b",
    re.IGNORECASE,
)
#: Takes a word or two past the preposition, so the diagnostic can name what it dropped --
#: "of her career" rather than "of h".
_NTH_TAIL = re.compile(
    r"^\W*(?:of|in)\s+(?:the\s+)?[a-z]+(?:\s+[a-z]+)?", re.IGNORECASE
)


#: "last MTD March", when last month was not March: the month is left unread.
_ENDS_IN_LAST_TO_DATE = re.compile(
    r"^(?:the\s+)?(?:l[mq]td|(?:last|previous|prior|ly|py)\b.*\b[mqw]td)\s*$", re.IGNORECASE
)
_THEN_A_MONTH = re.compile(
    rf"^\s+(?:(?:to|through|until|till|ending)\s+)?(?!may\s+[a-z])(?:{alt(MONTH_NAMES)})\b",
    re.IGNORECASE,
)
#: "March MTD 2024 orders": the month's year, or a count of orders?
_ENDS_IN_MONTH_TO_DATE = re.compile(
    rf"\b(?:{alt(MONTH_NAMES)})\s+(?:[ymq]\W?t\W?d\.?|year[\s-]*to[\s-]*date)$", re.IGNORECASE
)
_THEN_A_YEAR = re.compile(r"^\.?\s+(?:19|20)\d{2}(?![-/.]?\d)(?!\w)")
#: "the second last Friday", with nothing it is counted in: of the month, or before last?
_ORDINAL_THEN = re.compile(r"\bthe\s+(?:second|third|fourth|fifth)[\s-]+$", re.IGNORECASE)


def _looks_like_a_person(text: str, start: int, end: int) -> bool:
    """Whether a month word is being used as somebody's name.

    Four signals, each on its own enough: a title in front, a surname behind, a possessive
    over a noun no month owns, or a verb only people perform. None of them needs a name
    list, which is the point -- June, May, April and August are all common names and no
    list would ever be complete.

    This is shape, not meaning: "June saw record sales" is genuinely ambiguous and stays a
    month. The aim is only to stop the confident errors.
    """
    before = text[max(0, start - 24) : start]
    after = text[end : end + 24]
    if _NAME_TITLE.search(before) or _PERSON_VERB.match(after):
        return True
    if text[start].isupper():
        surname = _SURNAME.match(after)
        if surname and surname.group(1).lower() not in _MONTH_NOUNS | _JOINING_WORDS:
            return True
    owned = _POSSESSIVE.match(after)
    return bool(owned and owned.group(1).lower() not in _MONTH_NOUNS)


@dataclass(frozen=True, slots=True)
class Diagnostic:
    """A fragment that looked like a date but could not be resolved."""

    text: str
    span: tuple[int, int]
    rule: str
    reason: str


@dataclass(slots=True)
class _Raw:
    """A scanned fragment, before linking and resolution."""

    rule: str
    spec: Spec
    start: int
    end: int


_ARTICLE = re.compile(r"(?<![\w'])the\s+$", re.IGNORECASE)
