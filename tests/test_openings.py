"""The rules are tried only where a word opens the way they can, and compiled only then."""

from __future__ import annotations

import os
import re
import subprocess
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).parent))
import reference_scanner
import rule_openings

from date_wrangler import _prefilter, parse
from date_wrangler._prefilter import _lowered, _next_rule

SRC = Path(_prefilter.__file__).parent.parent


def _found(text: str) -> list[tuple[int, int, str | None]]:
    low = _lowered(text)
    out: list[tuple[int, int, str | None]] = []
    pos = 0
    while (hit := _next_rule(low, pos, len(low) + 1)) is not None:
        out.append(hit)
        pos = hit[1]
    return out


def test_the_table_of_openings_is_up_to_date() -> None:
    """A rule changed without it would be tried in the wrong places, and miss dates."""
    assert rule_openings.TARGET.read_text("utf-8") == rule_openings.source(), (
        "run: python tests/rule_openings.py"
    )


def test_lowering_is_what_ignoring_case_does() -> None:
    """The rules are matched, case and all, against lowered text. Every character that
    matches a small letter without regard to case must become that letter, or a date
    written with it is lost, and no other may."""
    small = re.compile("[a-z]", re.IGNORECASE)
    every = [chr(c) for c in range(sys.maxunicode + 1)]
    folding = [c for c in every if small.fullmatch(c)]
    assert len(folding) > 52  # the long s and its like are among them
    for char in folding:
        low = _lowered(char + "\u00e9")[0]
        assert re.fullmatch(char, low, re.IGNORECASE) and "a" <= low <= "z", ascii(char)
    others = "".join(c for c in every if not small.fullmatch(c))
    assert _lowered(others) == others


PIECES = [
    "15/03/2024", "2024-03-15", "the first week of April", "the last 3 months", "Q1 FY25",
    "the  second quarter", "2 to 3 weeks ago", "the 2nd half of 2024", "since the 1990s",
    "fiscal week 12", "L30D", "THE LAST QUARTER", "last\u00a0month", "the\u00a0last month",
    "the \u00a0last month", "2\u20133 weeks ago", "2024\u201325", "\u0662\u0660\u0662\u0664-03-15",
    "\u0663 weeks ago", "the \u0663rd week", "la\u017ft week", "th\u0131s week", "TH\u0130S WEEK",
    "wee\u212a 12", "\u00e9t\u00e9 2024", "M\u00e4rz 2024", "\u00dcbersicht Q3",
    "the \u00fcber week", "the", "the ", "the l", "th", "t", "2", "q1", "h1\u00e9",
    "\u65e5 2024 \u5e74", "'24", "~3 weeks ago",
]  # fmt: skip


@pytest.mark.parametrize("piece", PIECES)
def test_text_beyond_ascii_is_read_as_one_alternation_reads_it(piece: str) -> None:
    beside = (f"\u00e9 {piece}", f"{piece} \u00e9", f"\u00c0 the {piece}, {piece}\u2019s")
    for text in (piece, *beside):
        assert _found(text) == reference_scanner.matches(text), ascii(text)


@pytest.mark.parametrize(
    ("text", "most"),
    [
        ("last month", 20), ("sales in March 2025", 40), ("the last quarter", 25),
        ("M\u00e4rz 2024", 40),
    ],
)
def test_a_first_call_compiles_only_the_rules_its_words_can_open(text: str, most: int) -> None:
    """REGRESSION: the first call compiled every rule, and the first text that was not
    ASCII compiled them all again, as one: seconds before a process had read anything."""
    code = (
        "from date_wrangler import parse; from date_wrangler._prefilter import _COMPILED\n"
        f"parse({text!a}); print(sum(p is not None for p in _COMPILED), len(_COMPILED))"
    )
    done = subprocess.run(
        [sys.executable, "-c", code], capture_output=True, text=True, check=True,
        env={"PYTHONPATH": str(SRC), **{k: v for k, v in os.environ.items() if k != "PYTHONPATH"}},
    )  # fmt: skip
    compiled, every = map(int, done.stdout.split())
    assert 0 < compiled <= most < every


def test_a_kelvin_sign_in_a_word_before_a_date_does_not_raise() -> None:
    """REGRESSION: "week of", its k a Kelvin sign, was looked up as written: KeyError."""
    assert [m.confidence for m in parse("the wee\u212a of last Monday")] == [
        m.confidence for m in parse("the week of last Monday")
    ]
