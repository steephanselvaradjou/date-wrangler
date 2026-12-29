"""Works out which characters each rule can begin with, for ``date_wrangler._openings``.

The library tries a rule only where a word begins one of the ways the rule can, and
compiles it the first time it is tried. Telling how a rule can begin means reading its
pattern through Python's regex parser, which over every rule takes longer than compiling
the few a phrase needs. So it is done here, once, and kept in a file.

After changing a rule, write that file again::

    python tests/rule_openings.py

``test_openings.py`` fails while it is out of date.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path
from typing import Any

SRC = Path(__file__).resolve().parent.parent / "src"
if __name__ == "__main__":
    sys.path.insert(0, str(SRC))

from date_wrangler._prefilter import DIGIT, OTHER, SPACE  # noqa: E402
from date_wrangler.rules import RULES  # noqa: E402

try:  # Python 3.11 moved the regex parser; it is the same module either way.
    from re import _parser as _sre  # type: ignore[attr-defined]
except ImportError:  # pragma: no cover
    import sre_parse as _sre  # type: ignore[no-redef]

TARGET = SRC / "date_wrangler" / "_openings.py"

_ASCII = [chr(c) for c in range(128)]
#: What characters beyond ASCII are to a pattern: a digit, a blank, or anything else.
_BEYOND = {DIGIT, SPACE, OTHER}
#: What a class like \d or \s matches, asked of the engine itself.
_CATEGORY_CHARS = {
    category: frozenset(c for c in _ASCII if re.fullmatch(probe, c)) | beyond
    for category, probe, beyond in (
        (_sre.CATEGORY_DIGIT, r"\d", {DIGIT}),
        (_sre.CATEGORY_NOT_DIGIT, r"\D", {SPACE, OTHER}),
        (_sre.CATEGORY_SPACE, r"\s", {SPACE}),
        (_sre.CATEGORY_NOT_SPACE, r"\S", {DIGIT, OTHER}),
        (_sre.CATEGORY_WORD, r"\w", {DIGIT, OTHER}),
        (_sre.CATEGORY_NOT_WORD, r"\W", {SPACE, OTHER}),
    )
}


def _literal(code: int) -> set[str]:
    return {chr(code).lower()} if code < 128 else set(_BEYOND)


def _chars(op: Any, av: Any) -> set[str] | None:
    """The characters one item matches, lowered, or None if it is not one character."""
    if op is _sre.LITERAL:
        return _literal(av)
    if op is _sre.NOT_LITERAL:
        return ({*_ASCII} - {chr(av)}) | _BEYOND
    if op is _sre.ANY:
        return ({*_ASCII} - {"\n"}) | _BEYOND
    if op is not _sre.IN:
        return None
    found: set[str] = set()
    negate = False
    for o, a in av:
        if o is _sre.NEGATE:
            negate = True
        elif o is _sre.LITERAL:
            found |= _literal(a)
        elif o is _sre.RANGE:
            found.update(chr(c).lower() for c in range(a[0], min(a[1], 127) + 1))
            if a[1] > 127:
                found |= _BEYOND
        elif o is _sre.CATEGORY:
            found |= _CATEGORY_CHARS[a]
        else:
            raise ValueError(f"cannot tell what {o} matches")
    return ({*_ASCII} - found) | _BEYOND if negate else found


class _Walk:
    """Every way a pattern can begin, to ``len(lead) + 2`` characters, keeping only those
    that begin with ``lead``."""

    def __init__(self, lead: str) -> None:
        self.lead = lead
        self.depth = len(lead) + 2

    def follow(self, items: Any, prefixes: set[str]) -> set[str]:
        """``prefixes`` carried on through ``items``, each until it is long enough."""
        for op, av in items:
            short = {p for p in prefixes if len(p) < self.depth}
            if not short:
                break
            prefixes = (prefixes - short) | self.step(op, av, short)
        return prefixes

    def step(self, op: Any, av: Any, prefixes: set[str]) -> set[str]:
        chars = _chars(op, av)
        if chars is not None:
            return {
                p + c for p in prefixes for c in chars
                if len(p) >= len(self.lead) or self.lead[len(p)] == c
            }  # fmt: skip
        if op is _sre.SUBPATTERN:
            return self.follow(av[-1], prefixes)
        if op is _sre.BRANCH:
            return {p for branch in av[1] for p in self.follow(branch, prefixes)}
        if op in (_sre.MAX_REPEAT, _sre.MIN_REPEAT):
            low, high, item = av
            out = set(prefixes) if low == 0 else set()
            current = prefixes
            for n in range(1, self.depth + 1):
                current = self.follow(item, current)
                # Repeated enough, or long enough already: either way, openings.
                if n >= low or all(len(p) >= self.depth for p in current):
                    out |= current
                if n >= high:
                    break
            return out
        if op in (_sre.AT, _sre.ASSERT, _sre.ASSERT_NOT):
            return prefixes  # takes up no characters
        raise ValueError(f"cannot tell what {op} matches")


def openings(pattern: str, lead: str = "") -> set[str]:
    """The two characters after ``lead`` a match can have, or one where it may end there.

    A superset: a lookaround takes up nothing and is passed over, so the rule may be tried
    where it then refuses, but is never left out where it would match."""
    found = _Walk(lead).follow(_sre.parse(pattern), {""})
    short = {p for p in found if len(p) <= len(lead)}
    if short:
        raise ValueError(f"{pattern[:60]!r} can match {short}, too little to tell it by")
    # One space stands for any blank; the library knows them all.
    return {re.sub(r"\s", " ", p[len(lead) :]) for p in found}


def _packed(found: set[str]) -> tuple[tuple[str, str], ...]:
    """{"la", "ma", "lo", "mo"} as (("lm", "ao"),): first characters with the same seconds."""
    seconds: dict[str, set[str]] = {}
    for opening in found:
        seconds.setdefault(opening[0], set()).add(opening[1:])
    firsts: dict[tuple[str, bool], set[str]] = {}
    for first, after in seconds.items():
        firsts.setdefault(("".join(sorted(after)), "" in after), set()).add(first)
    packed = []
    for (after, may_end), chars in firsts.items():
        packed.append(("".join(sorted(chars)), after))
        if may_end and after:
            packed.append(("".join(sorted(chars)), ""))
    return tuple(sorted(packed))


def tables() -> tuple[dict[str, tuple[tuple[str, str], ...]], ...]:
    patterns = {rule.name: rule.pattern for rule in RULES if rule.pattern is not None}
    after_the = {name: openings(pattern, "the ") for name, pattern in patterns.items()}
    return (
        {name: _packed(openings(pattern)) for name, pattern in patterns.items()},
        {name: _packed(found) for name, found in after_the.items() if found},
    )


def source() -> str:
    out = [
        '"""How each rule can begin. Written by ``python tests/rule_openings.py``: change the',
        'rule, not this file."""',
        "",
        "# ruff: noqa: E501",
        "",
        "from __future__ import annotations",
    ]
    for name, about, table in zip(
        ("OPENINGS", "AFTER_THE"),
        (
            "#: For each rule, first characters and the second ones that may follow any of them;\n"
            '#: none where a match may end there. " " is any blank, and \\x80 to \\x82 what\n'
            "#: _prefilter calls DIGIT, SPACE and OTHER.",
            '#: The same, for what follows "the ".',
        ),
        tables(),
        strict=True,
    ):
        out += ["", about, f"{name}: dict[str, tuple[tuple[str, str], ...]] = {{"]
        for rule, packed in table.items():
            pairs = ", ".join(f"({_quoted(a)}, {_quoted(b)})" for a, b in packed)
            out.append(f'    "{rule}": ({pairs},),')
        out.append("}")
    return "\n".join(out) + "\n"


def _quoted(text: str) -> str:
    return '"' + repr(text + "'")[1:-2].replace('\\"', '"').replace('"', '\\"') + '"'


if __name__ == "__main__":
    TARGET.write_text(source(), encoding="utf-8", newline="\n")
    print(f"wrote {TARGET}")
