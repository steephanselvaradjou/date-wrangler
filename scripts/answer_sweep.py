"""List every answer that differs between two versions of the library.

A release must not change an answer without saying so. This reads a wide set of phrases
-- the snapshot's, the extra formats, and every string literal in the test files -- under
eight configurations on three days, with two source trees, and prints each phrase whose
matches, dates, confidence, grouping or wording differ.

    # the source of the last release, beside the working tree
    git archive -o old.tar v2.6.0 src && mkdir old && tar -xf old.tar -C old
    python scripts/answer_sweep.py old/src src

Exit status 0 when nothing differs, 1 otherwise. Each run takes a minute or two. Every
difference must be read and fit a family named in the changelog before a release.
"""

from __future__ import annotations

import ast
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Run inside a child process, so each tree is imported on its own.
_CHILD = r"""
import json, sys
sys.path.insert(0, sys.argv[1])
from datetime import date
from date_wrangler import WranglerConfig, FiscalCalendar, YearLabel, DateOrder, Anchor, parse
from date_wrangler.format import format_range
CONFIGS = {
    "default": WranglerConfig(),
    "fiscal": WranglerConfig(year_basis="fiscal"),
    "us": WranglerConfig(fiscal=FiscalCalendar(10), date_order=DateOrder.MDY, week_starts_on=6),
    "july-start": WranglerConfig(
        fiscal=FiscalCalendar(7, YearLabel.START_YEAR), year_basis="fiscal"
    ),
    "calendar-fy": WranglerConfig(fiscal=FiscalCalendar(1)),
    "rolling": WranglerConfig(anchor=Anchor.ROLLING),
    "strict": WranglerConfig(strictness="strict"),
    "greedy": WranglerConfig(strictness="greedy", year_basis="fiscal"),
}
DAYS = [date(2026, 10, 8), date(2026, 3, 31), date(2025, 3, 1)]
phrases = json.load(sys.stdin)
out = {}
for name, cfg in CONFIGS.items():
    for day in DAYS:
        for p in phrases:
            try:
                found = [
                    (m.span, str(m.range.start), str(m.range.end), m.range.grain.value,
                     m.range.basis.value if m.range.basis else None,
                     m.range.mod.value if m.range.mod else None, round(m.confidence, 3),
                     m.group, m.joined_by, format_range(m.range))
                    for m in parse(p, today=day, config=cfg)
                ]
            except Exception as e:  # a crash is an answer too
                found = ["raised " + type(e).__name__]
            out[f"{name} {day} | {p}"] = repr(found)
json.dump(out, sys.stdout)
"""


def phrases() -> list[str]:
    seen: dict[str, None] = {}
    snap = ROOT / "tests" / "snapshots" / "answers.txt"
    for line in snap.read_text(encoding="utf-8").splitlines():
        parts = line.split(" | ")
        if len(parts) >= 2:
            seen[parts[1]] = None
    for line in (
        (ROOT / "tests" / "additional_formats.txt").read_text(encoding="utf-8").splitlines()
    ):
        if line.strip():
            seen[line.strip()] = None
    for path in sorted((ROOT / "tests").glob("test_*.py")):
        for node in ast.walk(ast.parse(path.read_text(encoding="utf-8"))):
            if (
                isinstance(node, ast.Constant)
                and isinstance(node.value, str)
                and 2 <= len(node.value) <= 120
                and "\n" not in node.value
                and any(c.isalnum() for c in node.value)
            ):
                seen[node.value] = None
    return list(seen)


def answers(src: str, texts: list[str]) -> dict[str, str]:
    run = subprocess.run(
        [sys.executable, "-I", "-c", _CHILD, src],
        input=json.dumps(texts),
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=True,
    )
    return json.loads(run.stdout)


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print(__doc__)
        return 2
    texts = phrases()
    old, new = (answers(str(Path(a).resolve()), texts) for a in argv)
    changed = [k for k in old if old[k] != new.get(k)]
    for k in changed:
        print(k)
        print("  was:", old[k])
        print("  now:", new[k])
    print(
        f"{len(texts)} phrases x {len(old) // len(texts)} settings: {len(changed)} answers differ"
    )
    return 1 if changed else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
