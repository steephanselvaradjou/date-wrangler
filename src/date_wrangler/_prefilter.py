"""The prefilter: a cheap test of whether text may hold a date at all, so most text never
reaches the rules, and the scanner the rules are run through.
"""

from __future__ import annotations

import re
from functools import cache
from typing import Any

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
    alt,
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


try:  # Python 3.11 moved the regex parser; it is the same module either way.
    from re import _parser as _sre  # type: ignore[attr-defined]
except ImportError:  # pragma: no cover
    import sre_parse as _sre


def _first_chars(pattern: str) -> str | None:
    """A character class holding every character a match of ``pattern`` can begin with,
    or None when that cannot be narrowed down.

    Python tries the alternatives of a pattern one at a time, so at every word in the text
    each rule runs until it fails -- and a rule that opens with thirty month names fails
    slowly. A one-character lookahead in front of it fails at once. It can only be a
    superset of what the rule accepts, so it changes the speed, never the matches; a test
    holds the guarded scanner to the plain one.
    """
    found: set[str] = set()

    def walk(items: Any) -> bool | None:
        """Add the first characters of a sequence; True if it can match empty, None if
        it can start with anything."""
        for op, av in items:
            empty = step(op, av)
            if empty is None:
                return None
            if not empty:
                return False
        return True

    def step(op: Any, av: Any) -> bool | None:
        if op is _sre.LITERAL:
            found.add(re.escape(chr(av)))
            return False
        if op is _sre.IN:
            for o, a in av:
                if o is _sre.LITERAL:
                    found.add(re.escape(chr(a)))
                elif o is _sre.RANGE:
                    found.add(f"{re.escape(chr(a[0]))}-{re.escape(chr(a[1]))}")
                elif o is _sre.CATEGORY and a is _sre.CATEGORY_DIGIT:
                    found.add(r"\d")
                else:
                    return None  # \s, \w, a negated class: too wide to be worth it
            return False
        if op is _sre.SUBPATTERN:
            return walk(av[-1])
        if op is _sre.BRANCH:
            empty = False
            for branch in av[1]:
                result = walk(branch)
                if result is None:
                    return None
                empty = empty or result
            return empty
        if op in (_sre.MAX_REPEAT, _sre.MIN_REPEAT):
            low, _, item = av
            result = walk(item)
            return None if result is None else (result or low == 0)
        if op in (_sre.AT, _sre.ASSERT, _sre.ASSERT_NOT):
            return True  # takes up no characters
        return None

    if walk(_sre.parse(pattern)) is not False or not found:
        return None
    return "[" + "".join(sorted(found)) + "]"


def _guarded(rule: Rule) -> str:
    assert rule.pattern is not None
    first = _first_chars(rule.pattern)
    return rule.pattern if first is None else f"(?={first}){rule.pattern}"


#: The rules read by a regular expression. The rest are read from tokens (tokens.py).
_PATTERN_RULES = [rule for rule in RULES if rule.pattern is not None]


@cache
def _scan_pattern() -> str:
    """Every rule's pattern, guarded, as one alternation. Built on first use, with the
    scanner: working out the guards reads every pattern through the regex parser."""
    return "|".join(f"(?P<{rule.name}>{_guarded(rule)})" for rule in _PATTERN_RULES)


#: Where each rule stands in RULES: of two dates starting at the same place, the earlier
#: rule's wins, whichever of the two readers found it.
_ORDER: dict[str, int] = {rule.name: k for k, rule in enumerate(RULES)}
#: One more branch, last: where a date read from tokens opens -- "March", "15 March",
#: "15mar" -- and no rule matches. Without it the scanner, finding nothing at "15 March
#: 2024", works on through "March" and on to "2024", a year by itself, which the token
#: reader's date then swallows: searched for, found and thrown away. With it the scanner
#: stops there, and starts again after the date. Being last, it matches only where no rule
#: does, so it changes where scanning stops, never what it finds; a test holds _scan to the
#: plain scanner over every phrase the tests hold. Only for text that names a month:
#: elsewhere it never matches, and trying it at every word cost text dense with dates two
#: per cent.
_HOP = rf"(?P<_hop>(?=[a-z\d])(?:\d{{1,4}}(?:st|nd|rd|th)?[ \-/.]?)?{alt(MONTH_NAMES)}(?![a-z]))"
#: The scanners compiled so far, by (case-sensitive, with the hop branch).
_SCANNERS: dict[tuple[bool, bool], re.Pattern[str]] = {}


def _scanner(*, cased: bool, hop: bool) -> re.Pattern[str]:
    """The rules as one regular expression, compiled the first time it is asked for.

    Every rule opens with \\b, so it is checked once, ahead of the alternation, instead of
    once per rule at every position. Most positions are inside a word and fail it, and they
    fail after one test rather than forty-eight -- about a third of scanning time, with
    nothing able to match differently, since each branch still begins with its own \\b. A
    test holds every rule to that opening, because one without it would quietly lose
    matches.

    ``cased`` is the case-sensitive one, for the lowered-ASCII fast path in :func:`_scan`:
    every rule pattern is written in lower case, so the two accept exactly the same
    fragments. The other is only for text that is not ASCII. Each, with the hop branch or
    without it, takes a sixth of a second to compile, and all four were compiled on import,
    which was nearly all of import's time: most programs need two, and only once they are
    asked to read something. REGRESSION: importing the package took 1.3 seconds.
    """
    found = _SCANNERS.get((cased, hop))
    if found is None:
        body = f"{_scan_pattern()}|{_HOP}" if hop else _scan_pattern()
        found = re.compile(rf"\b(?:{body})", 0 if cased else re.IGNORECASE)
        _SCANNERS[(cased, hop)] = found
    return found


#: Every place a word starts or ends: each rule opens with \b, so it can match only there.
_BOUNDARY = re.compile(r"\b")
_ASCII = [chr(c) for c in range(128)]
#: What a class like \d or \s matches among ASCII characters, asked of the engine itself.
_CATEGORY_CHARS = {
    category: frozenset(c for c in _ASCII if re.fullmatch(probe, c))
    for category, probe in (
        (_sre.CATEGORY_DIGIT, r"\d"), (_sre.CATEGORY_NOT_DIGIT, r"\D"),
        (_sre.CATEGORY_SPACE, r"\s"), (_sre.CATEGORY_NOT_SPACE, r"\S"),
        (_sre.CATEGORY_WORD, r"\w"), (_sre.CATEGORY_NOT_WORD, r"\W"),
    )
}  # fmt: skip
#: How far a rule's openings are worked out: two characters.
_OPEN_DEPTH = 2


class _TooWide(Exception):
    """A pattern whose openings cannot be told: its rule is tried at every word."""


def _openings(pattern: str) -> frozenset[str] | None:
    """Every way a match of ``pattern`` can begin, to two characters, among ASCII -- a
    shorter one where it may end sooner -- or None where that cannot be told.

    A superset of what the rule accepts: a lookaround or \\b takes up nothing and is passed
    over, so the rule may be tried where it then refuses, but never left out where it
    would match. A test holds the rules tried this way to the scanner.
    """
    try:
        found = _follow(_sre.parse(pattern), {""})
    except _TooWide:
        return None
    return None if "" in found else frozenset(found)


def _chars(op: Any, av: Any) -> set[str] | None:
    """The characters one item matches, both cases, or None if it is not one character."""
    if op is _sre.LITERAL:
        return {chr(av), chr(av).lower()} if av < 128 else set()
    if op is _sre.NOT_LITERAL:
        return {c for c in _ASCII if c != chr(av)}
    if op is _sre.ANY:
        return {c for c in _ASCII if c != "\n"}
    if op is not _sre.IN:
        return None
    found: set[str] = set()
    negate = False
    for o, a in av:
        if o is _sre.NEGATE:
            negate = True
        elif o is _sre.LITERAL:
            found.update((chr(a), chr(a).lower()) if a < 128 else ())
        elif o is _sre.RANGE:
            found.update(chr(c) for c in range(a[0], min(a[1], 127) + 1))
        elif o is _sre.CATEGORY and a in _CATEGORY_CHARS:
            found |= _CATEGORY_CHARS[a]
        else:
            raise _TooWide(o)
    found |= {c.lower() for c in found}
    return set(_ASCII) - found if negate else found


def _follow(items: Any, prefixes: set[str]) -> set[str]:
    """``prefixes`` carried on through ``items``, each until it is two characters long."""
    for op, av in items:
        short = {p for p in prefixes if len(p) < _OPEN_DEPTH}
        if not short:
            break
        prefixes = (prefixes - short) | _step(op, av, short)
    return prefixes


def _step(op: Any, av: Any, prefixes: set[str]) -> set[str]:
    chars = _chars(op, av)
    if chars is not None:
        return {p + c for p in prefixes for c in chars}
    if op is _sre.SUBPATTERN:
        return _follow(av[-1], prefixes)
    if op is _sre.BRANCH:
        out: set[str] = set()
        for branch in av[1]:
            out |= _follow(branch, prefixes)
        return out
    if op in (_sre.MAX_REPEAT, _sre.MIN_REPEAT):
        low, high, item = av
        out = set(prefixes) if low == 0 else set()
        current = prefixes
        for n in range(1, _OPEN_DEPTH + 1):
            current = _follow(item, current)
            # Repeated enough, or two characters already: either way, openings.
            if n >= low or all(len(p) >= _OPEN_DEPTH for p in current):
                out |= current
            if n >= high:
                break
        return out
    if op in (_sre.AT, _sre.ASSERT, _sre.ASSERT_NOT):
        return prefixes
    raise _TooWide(op)


#: The rules to try at one place, each compiled, with its name.
_Tries = tuple[tuple[re.Pattern[str], str], ...]


@cache
def _dispatch() -> tuple[dict[str, _Tries], dict[str, _Tries], _Tries]:
    """Each rule compiled on its own, and which to try where a word opens with which two
    characters -- then with which one, for a rule that may end after it, and the rules
    whose openings cannot be told, which are tried everywhere. Each list in RULES order,
    so of two rules matching at one place the earlier wins, as in the alternation."""
    rules = [(rule.name, rule.pattern) for rule in _PATTERN_RULES if rule.pattern is not None]
    compiled = [re.compile(pattern) for _, pattern in rules]
    by_two: dict[str, set[int]] = {}
    by_one: dict[str, set[int]] = {}
    anywhere: set[int] = set()
    for k, (_, pattern) in enumerate(rules):
        found = _openings(pattern)
        if found is None:
            anywhere.add(k)
            continue
        for opening in found:
            (by_two if len(opening) == 2 else by_one).setdefault(opening, set()).add(k)

    def tries(ks: set[int]) -> _Tries:
        return tuple((compiled[k], rules[k][0]) for k in sorted(ks))

    one = {c: tries(ks | anywhere) for c, ks in by_one.items()}
    two = {
        key: tries(ks | by_one.get(key[0], set()) | anywhere) for key, ks in by_two.items()
    }
    return two, one, tries(anywhere)


def _next_rule(target: str, pos: int, stop: int) -> tuple[int, int, str] | None:
    """The first rule match at or after ``pos`` in lowered ASCII ``target``: its start, end
    and rule. Past ``stop`` -- where the token reader's next date opens -- a hop there
    instead, for that date comes first.

    Only the rules that can open with a word's first two characters are tried there.
    The one alternation over every rule tried each at every word, and most words open
    none: about forty rules let in at "the", "to" or "sales" by their first letter, there
    to fail. REGRESSION: scanning was over a third of parse().
    """
    two, one, anywhere = _dispatch()
    for boundary in _BOUNDARY.finditer(target, pos):
        at = boundary.start()
        if at > stop:
            return stop, stop, "_hop"
        key = target[at : at + 2]
        for pattern, name in two.get(key) or one.get(key[:1], anywhere):
            m = pattern.match(target, at)
            if m is not None:
                return at, m.end(), name
    return (stop, stop, "_hop") if stop <= len(target) else None


def _next_in(
    scanner: re.Pattern[str], target: str, pos: int, stop: int
) -> tuple[int, int, str] | None:
    """The same from the one alternation, for text that is not ASCII. Its own hop branch
    marks where a date read from tokens opens."""
    m = scanner.search(target, pos)
    return None if m is None else (m.start(), m.end(), m.lastgroup or "")


_RULES_BY_NAME: dict[str, Rule] = {rule.name: rule for rule in RULES}
