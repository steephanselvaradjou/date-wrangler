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

import gc
import importlib
import pkgutil
import re
import time
from datetime import date

import pytest

import date_wrangler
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

def _compiled_in_the_package() -> list[tuple[str, re.Pattern[str]]]:
    """Every compiled pattern any module of the package holds, once each. Not just the
    parser's: a pattern moved to another module must still be timed here."""
    seen: dict[int, tuple[str, re.Pattern[str]]] = {}
    for info in pkgutil.iter_modules(date_wrangler.__path__):
        if info.name in ("mcp_server", "__main__"):
            continue  # an optional dependency, and an entry point; neither reads text
        module = importlib.import_module(f"date_wrangler.{info.name}")
        for name, value in vars(module).items():
            if isinstance(value, re.Pattern):
                seen.setdefault(id(value), (f"{info.name}.{name}", value))
    return list(seen.values())


PATTERNS = [
    (r.name, re.compile(r.pattern, re.IGNORECASE)) for r in RULES if r.pattern
] + _compiled_in_the_package()


SHORT, LONG = 1500, 6000  # a run four times as long: linear time x4, quadratic x16
GROWTH = 9
NOTICEABLE = 0.005  # seconds; below this a ratio is timer noise
#: A pattern that seems to grow too fast is timed once more at twice the length: linear time
#: doubles, quadratic time quadruples. One slow measurement of the short run -- a busy
#: machine -- made a linear pattern look quadratic, and this tells the two apart.
CONFIRM, CONFIRM_GROWTH = 2 * LONG, 2.8  # between x2 and x4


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
            if long <= GROWTH * max(short, 1e-4):
                continue
            longer = _took(pattern, seed + " " * CONFIRM + "x")
            if longer > CONFIRM_GROWTH * long:
                slow.append((name, seed, round(short, 4), round(long, 4), round(longer, 4)))
    assert not slow, slow


@pytest.mark.parametrize("run", [" ", "\n", "- ", ". ", ", ", "'", "*", "#"])
def test_no_pattern_slows_more_than_linearly_on_a_run_that_begins_it(run):
    """REGRESSION: "[ \\t]*:?[ \\t]*" and the like, met by blanks alone, tried every way of
    sharing them out: 80 spaces after "March 2027" took a sixteenth of a second, and a few
    hundred minutes. Short runs, doubled, so that a pattern that bad fails and does not hang."""
    slow = []
    for name, pattern in PATTERNS:
        before = 0.0
        for length in (50, 100, 200, 400, 800, 1600, 3200):
            now = _took(pattern, run * (length // len(run)) + "x")
            if now > 0.004 and now > 2.8 * before:
                again = _took(pattern, run * (2 * length // len(run)) + "x")
                if again > CONFIRM_GROWTH * now:
                    slow.append((name, length, round(before, 5), round(now, 5), round(again, 5)))
                    break
            before = now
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
        ("March 2027", "x\n- week 1"),
        ("March 2027\n- week 1", "x"),
        ("March 2027\n\nWeek 1", "x"),
        ("March 2027\n- week 1\n", "x\n- week 2"),
        ("March 2027, week 1", "x week 2"),
        ("March week 2", "x '27"),
        ("1 March 2027\n- 5 March 2027", "x"),
        ("December 2026 and", "January"),
    ],
)
def test_parsing_a_long_run_of_blanks_takes_linear_time(head, tail, blank):
    parse("warm up 2024 Q1 März", today=TODAY)
    text = head + blank * 20_000 + tail
    start = time.perf_counter()
    parse(text, today=TODAY)
    substitute(text, today=TODAY)
    assert time.perf_counter() - start < 2.0, (head, tail, repr(blank))


@pytest.mark.parametrize(
    "item", ["1, 2, ", "1 and ", "Q1, 2, ", "over ", "2 days before the x ", "over 3 days ago ",
             "weeks 10, ",
             "March 2027 (week 1, ", "week 2 vs ", "week 2, March 2027 ",
             "March 2027\n- week 1: a\n", "- March 2027\n", "March 2027\n\nweek 1: a\n",
             "Q4 and Q1, "]
)
@pytest.mark.parametrize("tail", ["March 2024", "33 units"])
def test_a_long_list_takes_linear_time(item, tail):
    """REGRESSION: a column of small numbers, "1, 2, 1, 2, ...", was read again to its end
    from every number in it, which took quadratic time. Processor time, and against a
    list a quarter as long, so a busy machine does not fail it. Garbage collection waits:
    one full pass looks at every test pytest has loaded, and took longer than the parsing."""

    def cost(chars: int) -> float:
        text = "sales " + item * (chars // len(item)) + tail
        gc.disable()
        try:
            start = time.process_time()
            for _ in range(3):
                parse(text, today=date(2025, 6, 18))
            return time.process_time() - start
        finally:
            gc.enable()

    cost(500)
    short, long = cost(2_000), cost(8_000)
    assert long < 8 * max(short, 0.05), (item, short, long)
