"""Long runs of blanks cost time in proportion to their length, never its square.

Text taken from PDFs, scans and fixed-width tables holds long runs of spaces and tabs. A
pattern with two runs of blanks and nothing required between them -- ``\\s*-?\\s*`` -- tries
every way of splitting a run, so its time grows with the run's square, and with three, the
cube. REGRESSION: "week" and 2,000 spaces took 200 seconds to parse, and "2024" and 8,000
spaces two.

Each check here takes milliseconds when the patterns are linear; the limits are loose
enough for a slow machine and far below what any quadratic pattern takes.
"""

from __future__ import annotations

import re
import time
from datetime import date

import pytest

import date_wrangler.wrangler as wrangler
from date_wrangler import parse, substitute
from date_wrangler.rules import RULES

TODAY = date(2026, 12, 12)

#: Every word the rules spell out, and the shapes dates are written in.
SEEDS = sorted(
    {w.lower() for r in RULES if r.pattern for w in re.findall(r"[A-Za-z]{2,}", r.pattern)}
) + [
    "2024",
    "15",
    "Q1",
    "1Q",
    "H1",
    "FY24",
    "'24",
    "3rd",
    "w12",
    "M3",
    "15 March",
    "Mar 24",
    "the 2nd",
    "week 3",
    "FY24 Q1",
    "2024-03",
    "15/03/2024",
]

PATTERNS = [(r.name, re.compile(r.pattern, re.IGNORECASE)) for r in RULES if r.pattern] + [
    (name, value) for name, value in vars(wrangler).items() if isinstance(value, re.Pattern)
]


SHORT, LONG = 1500, 6000  # a run four times as long: linear time x4, quadratic x16
GROWTH = 9
NOTICEABLE = 0.005  # seconds; below this a ratio is timer noise


def _took(pattern: re.Pattern[str], text: str) -> float:
    best = float("inf")
    for _ in range(3):
        start = time.perf_counter()
        pattern.match(text)
        best = min(best, time.perf_counter() - start)
    return best


def test_no_pattern_slows_more_than_linearly_on_a_run_of_spaces_after_any_word():
    slow = []
    for seed in SEEDS:
        for name, pattern in PATTERNS:
            long = _took(pattern, seed + " " * LONG + "x")
            if long < NOTICEABLE:
                continue
            short = _took(pattern, seed + " " * SHORT + "x")
            if long > GROWTH * max(short, 1e-4):
                slow.append((name, seed, round(short, 4), round(long, 4)))
    assert not slow, slow


@pytest.mark.parametrize("blank", [" ", "\t", "\n", "\u00a0"])
@pytest.mark.parametrize(
    "head,tail",
    [
        ("2024", "x"),
        ("week", "x"),
        ("2024", "Q1"),
        ("tomorrow", "Q1"),
        ("apr", "Q1"),
        ("Q1", "2024"),
        ("FY24", "("),
        ("2024", "-"),
        ("weeks", "3"),
    ],
)
def test_parsing_a_long_run_of_blanks_takes_linear_time(head, tail, blank):
    parse("warm up 2024 Q1 März", today=TODAY)
    text = head + blank * 20_000 + tail
    start = time.perf_counter()
    parse(text, today=TODAY)
    substitute(text, today=TODAY)
    assert time.perf_counter() - start < 2.0, (head, tail, repr(blank))
