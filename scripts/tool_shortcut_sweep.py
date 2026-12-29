"""Check the agent tool's shortcuts change no answer, over every phrase the tests know.

To say which settings an answer assumed, the tool reads the text again under each other
value of each setting it was not given. ``tool._reach`` limits that to the matches a
setting could change. It only skips work, so every answer must be the same as trying
every setting on every match. ``tests/test_tool.py`` checks this on the cases that once
broke; this checks it on every phrase the answer sweep reads -- the snapshot's, the extra
formats and every string in the tests -- under three settings on three days.

    python scripts/tool_shortcut_sweep.py

Exit status 0 when nothing differs, 1 otherwise. A run takes several minutes.
"""

from __future__ import annotations

import sys
from datetime import date
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from answer_sweep import phrases  # noqa: E402

from date_wrangler import tool  # noqa: E402

DAYS = [date(2026, 10, 8), date(2026, 3, 31), date(2025, 3, 1)]
SETTINGS: list[dict[str, object]] = [{}, {"year_basis": "fiscal"}, {"date_order": "MDY"}]


def _answers(texts: list[str]) -> dict[str, object]:
    out: dict[str, object] = {}
    for day in DAYS:
        for given in SETTINGS:
            for text in texts:
                try:
                    found: object = tool.call({"text": text, "today": day.isoformat(), **given})
                except Exception as exc:  # a refusal is an answer too
                    found = f"raised {type(exc).__name__}: {exc}"
                out[f"{day} {given} | {text}"] = found
    return out


def main() -> int:
    texts = phrases()
    fast = _answers(texts)
    shortcut = tool._reach
    tool._reach = lambda reach, found, relative, text: found  # type: ignore[assignment]
    try:
        full = _answers(texts)
    finally:
        tool._reach = shortcut  # type: ignore[assignment]
    changed = [k for k in fast if fast[k] != full[k]]
    for k in changed:
        print(k)
        print("  shortcut:", fast[k])
        print("  in full: ", full[k])
    print(f"{len(texts)} phrases x {len(fast) // len(texts)} settings: {len(changed)} differ")
    return 1 if changed else 0


if __name__ == "__main__":
    sys.exit(main())
