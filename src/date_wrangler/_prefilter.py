"""The prefilter: a cheap test of whether text may hold a date at all, so most text never
reaches the rules, and the scanner the rules are run through.
"""

from __future__ import annotations

import re
from functools import cache

from ._openings import AFTER_THE, OPENINGS
from ._rules_relative import _DAY_WORDS
from .rules import RULES, Rule
from .vocab import (
    DECADE_WORDS,
    FUTURE_WORDS,
    MONTH_NAMES,
    PAST_WORDS,
    UNIT_WORDS,
    WEEKDAY_DISPLAY,
    WEEKDAY_NAMES,
)

# ---------------------------------------------------------------------------
# Prefilter
# ---------------------------------------------------------------------------

#: Every rule needs a digit or one of these words, so text with neither cannot hold a
#: date. Rejects most real traffic for one cheap scan.
_TRIGGERS = (
    set(MONTH_NAMES)
    | set(UNIT_WORDS)
    | set(PAST_WORDS)
    | set(FUTURE_WORDS)
    | set(WEEKDAY_NAMES)
    | {f"{day.lower()}s" for day in WEEKDAY_DISPLAY}  # "two Fridays from now"
    | {
        "q", "qtr", "qtrs", "h", "fy", "cy", "ytd", "mtd", "qtd",
        "this", "current", "present", "today", "yesterday", "tomorrow",
        "fiscal", "financial", "calendar", "since", "until", "till", "onwards",
        "ttm", "ltm", "ending", "ended", "ends",
        # Phrases whose only trigger is the word itself: a bare "weekend" or "EOM"
        # carries no digit and no unit word, so without these it never reaches the
        # scanner at all.
        "weekend", "weekends", "eom", "eoq", "eoy", "eow", "eod", "cob", "eob", "fye",
        "wk", "cw", "kw",
        "beginning", "start", "early", "mid", "middle", "late", "end", "close",
        # Read only to say why they are not answered: "an hour ago" has no other trigger.
        "hour", "hours", "hr", "hrs", "minute", "minutes", "min", "mins",
        "second", "seconds", "sec", "secs", "recently", "lately", "ago", "every",
        # "as on date", "till date": today, as statements are asked for.
        "date", "dated", "tonight",
        "wknd", "workday", "workdays", "biz",
        "wtd", "lytd", "pytd", "lmtd", "lqtd", "fytd", "cytd", "dt", "upto", "uptill",
    }
    | set(DECADE_WORDS)
    | set(_DAY_WORDS)
)
#: Tokenising and intersecting a set beats a 116-way alternation by roughly ten times on
#: text with no date in it, which is the case that has to be cheap: the alternation retries
#: every branch at every position and only stops when one finally matches, so its cost
#: grows with the length of text it is about to reject. Splitting into words is a single
#: character-class pass, and the set does the rest.
_WORDS = re.compile(r"[a-z]+")
_DIGIT = re.compile(r"\d")


#: Dates no trigger word finds: "Y-T-D", "M.T.D.", split into words, are single letters,
#: which would let every "don't" through; "as of now" has only "now", in every text; and
#: "a while back" only words as common. Looked for whole instead. REGRESSION: "a while
#: back" and "some time back" never reached the rule that says why they are not answered.
_UNTRIGGERED = re.compile(
    r"\b[ymqw][.-]t[.-]?d\b|\bas\s+(?:of|at)\s+now\b|\bup\s+to\s+now\b|\be\.o\.[mqyw]\b"
    r"|\bf\.y\.e\b"
    r"|\b(?:a\s+(?:little\s+)?while|some\s*time)\s+back\b",
    re.IGNORECASE,
)


def _might_hold_a_date(text: str) -> bool:
    """Cheap rejection. Every rule needs a digit or one of the trigger words."""
    if _DIGIT.search(text) is not None:
        return True
    if not _TRIGGERS.isdisjoint(_WORDS.findall(text.lower())):
        return True
    return _UNTRIGGERED.search(text) is not None


# ---------------------------------------------------------------------------
# The scanner
# ---------------------------------------------------------------------------

#: The rules read by a regular expression. The rest are read from tokens (tokens.py).
_PATTERN_RULES = [(rule.name, rule.pattern) for rule in RULES if rule.pattern is not None]
#: Each compiled the first time it is tried. REGRESSION: all of them were compiled for the
#: first text read, and again, as one alternation, for the first that was not ASCII: seconds,
#: before a process had read anything.
_COMPILED: list[re.Pattern[str] | None] = [None] * len(_PATTERN_RULES)
#: Where each rule stands in RULES: of two dates starting at the same place, the earlier
#: rule's wins, whichever of the two readers found it.
_ORDER: dict[str, int] = {rule.name: k for k, rule in enumerate(RULES)}
_RULES_BY_NAME: dict[str, Rule] = {rule.name: rule for rule in RULES}

#: Every place a rule can open: each begins with \b, so where a word starts, or where one
#: ends if an apostrophe follows, "FY'24"; beyond ASCII, wherever a word starts or ends.
_BOUNDARY = re.compile(r"\b(?=[\w'\x80-\U0010ffff])")
#: A character beyond ASCII, as the tables of openings know it: "\u00a0" is a SPACE.
DIGIT, SPACE, OTHER = "\x80", "\x81", "\x82"
_BLANKS = "\t\n\x0b\x0c\r\x1c\x1d\x1e\x1f "

#: Capitals to small letters, and the few letters beyond ASCII that match one without
#: regard to case: the Turkish i's, the long s and the Kelvin sign. Never a change of
#: length, which lower() makes of some.
_SMALL = {
    **{ord(c): c.lower() for c in "ABCDEFGHIJKLMNOPQRSTUVWXYZ"},
    0x130: "i", 0x131: "i", 0x17F: "s", 0x212A: "k",
}  # fmt: skip


def _lowered(text: str) -> str:
    """``text`` as the rules, written in small letters, are matched against it: every
    character in its place, so a match is found where it stands in ``text``."""
    return text.lower() if text.isascii() else text.translate(_SMALL)


#: Which rules to try, by number, where a word opens with these two characters, and with
#: this one, for a rule that may end after it.
_Tries = tuple[dict[str, tuple[int, ...]], dict[str, tuple[int, ...]]]


def _tries(table: dict[str, tuple[tuple[str, str], ...]]) -> _Tries:
    """Each list in RULES order, so of two rules matching at one place the earlier wins, as
    in one alternation over them all."""
    two: dict[str, set[int]] = {}
    one: dict[str, set[int]] = {}
    for k, (name, _) in enumerate(_PATTERN_RULES):
        for firsts, seconds in table.get(name, ()):
            for first in firsts.replace(" ", _BLANKS):
                if not seconds:
                    one.setdefault(first, set()).add(k)
                for second in seconds.replace(" ", _BLANKS):
                    two.setdefault(first + second, set()).add(k)
    return (
        {key: tuple(sorted(ks | one.get(key[0], set()))) for key, ks in two.items()},
        {key: tuple(sorted(ks)) for key, ks in one.items()},
    )


@cache
def _dispatch() -> tuple[_Tries, _Tries]:
    """The rules to try at a word, and at one after "the ": 45 can open with "th", and 8
    with "the la"."""
    return _tries(OPENINGS), _tries(AFTER_THE)


def _to_try(tries: _Tries, opening: str) -> tuple[int, ...]:
    if not opening.isascii():
        opening = "".join(
            c if c.isascii() else DIGIT if c.isdecimal() else SPACE if c.isspace() else OTHER
            for c in opening
        )
    two, one = tries
    return two.get(opening) or one.get(opening[:1], ())


def _next_rule(target: str, pos: int, stop: int) -> tuple[int, int, str] | None:
    """The first rule match at or after ``pos`` in ``target``, lowered: its start, end and
    rule. Past ``stop`` -- where the token reader's next date opens -- a hop there instead,
    for that date comes first.

    Only the rules that can open the way a word does are tried there. One alternation over
    every rule tried each at every word, and most words open none.
    """
    words, after_the = _dispatch()
    for boundary in _BOUNDARY.finditer(target, pos):
        at = boundary.start()
        if at > stop:
            return stop, stop, "_hop"
        if target.startswith("the ", at) and not target[at + 4 : at + 5].isspace():
            tries = _to_try(after_the, target[at + 4 : at + 6])
        else:
            tries = _to_try(words, target[at : at + 2])
        for k in tries:
            pattern = _COMPILED[k]
            if pattern is None:
                pattern = _COMPILED[k] = re.compile(_PATTERN_RULES[k][1])
            m = pattern.match(target, at)
            if m is not None:
                return at, m.end(), _PATTERN_RULES[k][0]
    return (stop, stop, "_hop") if stop <= len(target) else None
