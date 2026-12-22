"""Score date readers against corpus.jsonl.

    python benchmark/run.py                       # every reader that is installed
    python benchmark/run.py date-wrangler         # one reader
    python benchmark/run.py --misses date-wrangler

A reader gets a case right when its answer equals one of the case's accepted readings, or
when the case accepts nothing and the reader finds nothing. A reader that returns an instant
rather than a range is scored on the day that instant falls on, so it can only get a case
right whose answer is one day; the "start" column gives it credit for the right first day.
"""

from __future__ import annotations

import argparse
import json
import sys
from collections import Counter, defaultdict
from datetime import date, datetime, timedelta
from pathlib import Path

HERE = Path(__file__).resolve().parent


def load() -> list[dict]:
    lines = (HERE / "corpus.jsonl").read_text(encoding="utf-8").splitlines()
    return [json.loads(line) for line in lines if line.strip()]


# ---- readers -------------------------------------------------------------------------------


def date_wrangler():
    sys.path.insert(0, str(HERE.parent / "src"))
    from date_wrangler import FiscalCalendar, WranglerConfig, parse_one

    def read(case: dict):
        s = case["settings"]
        cfg = WranglerConfig(
            week_starts_on=6 if s["week_starts"] == "sunday" else 0,
            fiscal=FiscalCalendar(start_month=s.get("fiscal_year_starts", 4)),
        )
        m = parse_one(case["text"], today=date.fromisoformat(case["today"]), config=cfg)
        if m is None:
            return None
        r = m.range
        return (r.start.isoformat() if r.start else None, r.end.isoformat() if r.end else None)

    return read


def dateparser_reader():
    import dateparser

    def read(case: dict):
        today = datetime.fromisoformat(case["today"])
        # Language detection left on: it is what lets dateparser read other languages, and
        # its own default date order, which reads an unambiguous 03/15/2024.
        got = dateparser.parse(case["text"], settings={"RELATIVE_BASE": today})
        if got is None:
            return None
        d = got.date()
        return (d.isoformat(), (d + timedelta(days=1)).isoformat())

    return read


READERS = {"date-wrangler": date_wrangler, "dateparser": dateparser_reader}


# ---- scoring -------------------------------------------------------------------------------


def right(case: dict, got) -> bool:
    accept = [tuple(a) for a in case["accept"]]
    return got is None if not accept else got in accept


def right_start(case: dict, got) -> bool:
    if not case["accept"]:
        return got is None
    return got is not None and any(got[0] == a[0] for a in case["accept"])


def score(name: str, cases: list[dict]):
    try:
        read = READERS[name]()
    except ImportError as e:
        print(f"{name}: not installed ({e.name})", file=sys.stderr)
        return None
    results = []
    for case in cases:
        try:
            got = read(case)
        except Exception as e:  # noqa: BLE001 -- a crash is a wrong answer, not a stop
            got = ("error", type(e).__name__)
        results.append((case, got))
    return results


def report(scored: dict[str, list]) -> None:
    first = next(iter(scored.values()))
    cats = list(dict.fromkeys(c["category"] for c, _ in first))
    names = list(scored)
    width = max(len(c) for c in cats + ["category"])
    print("| " + "category".ljust(width) + " | cases | "
          + " | ".join(names) + " |")
    print("|" + "-" * (width + 2) + "|------:|" + "|".join("-" * (len(n) + 1) + ":"
                                                       for n in names) + "|")
    totals = Counter()
    for cat in cats:
        row = []
        n = 0
        for name in names:
            hits = [right(c, g) for c, g in scored[name] if c["category"] == cat]
            n = len(hits)
            totals[name] += sum(hits)
            row.append(str(sum(hits)).rjust(len(name)))
        print(f"| {cat.ljust(width)} | {str(n).rjust(5)} | " + " | ".join(row) + " |")
    total = len(first)
    print(f"| {'**all**'.ljust(width)} | {str(total).rjust(5)} | "
          + " | ".join(f"{totals[n]}".rjust(len(n)) for n in names) + " |")
    print()
    for name in names:
        starts = sum(right_start(c, g) for c, g in scored[name])
        print(f"{name}: {totals[name]}/{total} exact, {starts}/{total} with the right first day")


def misses(results) -> None:
    by_cat = defaultdict(list)
    for case, got in results:
        if not right(case, got):
            by_cat[case["category"]].append((case, got))
    for cat, items in by_cat.items():
        print(f"\n## {cat}")
        for case, got in items:
            print(f"  {case['id']}  {case['text']!r} on {case['today']}"
                  f" {case['settings']}\n      got {got}\n      want {case['accept']}")


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("readers", nargs="*", default=list(READERS))
    ap.add_argument("--misses", action="store_true", help="list every case a reader got wrong")
    args = ap.parse_args()
    cases = load()
    scored = {}
    for name in args.readers:
        results = score(name, cases)
        if results is not None:
            scored[name] = results
    if not scored:
        sys.exit("no reader is installed")
    report(scored)
    if args.misses:
        for name, results in scored.items():
            print(f"\n# misses: {name}")
            misses(results)


if __name__ == "__main__":
    main()
