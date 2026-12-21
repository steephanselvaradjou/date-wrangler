"""The published benchmark corpus, held to what the README says about it.

benchmark/corpus.jsonl carries expected ranges worked out by plain calendar arithmetic,
independently of this library. These tests keep two promises: the file is exactly what its
generator writes, and the cases this library gets wrong are the ones listed here -- no
more, so a regression fails, and no fewer, so a fix has to update the published list.
"""

from __future__ import annotations

import importlib.util
import json
from datetime import date
from pathlib import Path

import pytest

from date_wrangler import FiscalCalendar, WranglerConfig, parse_one

BENCH = Path(__file__).resolve().parents[1] / "benchmark"
pytestmark = pytest.mark.skipif(
    not (BENCH / "corpus.jsonl").is_file(), reason="the benchmark is not shipped here"
)

#: Cases this library reads differently from every accepted answer, as (text, today).
KNOWN_MISSES = {
    # Counting from a day: read as the week around it, or as the starting day.
    *((text, day) for text in ("a week from today", "2 weeks from tomorrow",
                               "a fortnight ago", "a week ago today")
      for day in ("2026-12-14", "2026-02-10", "2024-02-29", "2024-12-31", "2025-03-31")),
    # Not read at all.
    ("Christmas 2026", "2026-12-14"),
    ("New Year's Day 2025", "2026-12-14"),
    ("the 20th", "2026-12-14"),
    ("two Fridays ago", "2026-12-14"),
    ("15 de marzo de 2024", "2026-12-14"),
    ("15. März 2024", "2026-12-14"),
    ("15 mars 2024", "2026-12-14"),
    ("avant-hier", "2026-12-14"),
    ("pasado mañana", "2026-12-14"),
    # Read as the last ten days of January rather than its last day.
    ("end of next month", "2026-12-14"),
}


def _cases() -> list[dict]:
    lines = (BENCH / "corpus.jsonl").read_text(encoding="utf-8").splitlines()
    return [json.loads(line) for line in lines if line.strip()]


def _read(case: dict):
    s = case["settings"]
    cfg = WranglerConfig(
        week_starts_on=6 if s["week_starts"] == "sunday" else 0,
        fiscal=FiscalCalendar(start_month=s.get("fiscal_year_starts", 4)),
    )
    m = parse_one(case["text"], today=date.fromisoformat(case["today"]), config=cfg)
    if m is None:
        return None
    r = m.range
    return [r.start.isoformat() if r.start else None, r.end.isoformat() if r.end else None]


def test_the_corpus_file_is_what_its_generator_writes(tmp_path, monkeypatch):
    spec = importlib.util.spec_from_file_location("build_corpus", BENCH / "build_corpus.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    monkeypatch.setattr(module, "HERE", tmp_path)
    module.main()
    assert (tmp_path / "corpus.jsonl").read_text(encoding="utf-8") == (
        BENCH / "corpus.jsonl"
    ).read_text(encoding="utf-8"), "run python benchmark/build_corpus.py"


def test_the_library_misses_exactly_the_listed_cases():
    misses = set()
    for case in _cases():
        got = _read(case)
        ok = got is None if not case["accept"] else got in case["accept"]
        if not ok:
            misses.add((case["text"], case["today"]))
    assert misses - KNOWN_MISSES == set(), "newly wrong"
    assert KNOWN_MISSES - misses == set(), "now right: remove from KNOWN_MISSES and the README"
