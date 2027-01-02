"""Phrases in brackets, in quotes and after other signs: each should be read as it is without them.

`PYTHONPATH=python python scripts/port/wrapped.py` lists those that are not.
"""
import datetime
from collections import Counter
from pathlib import Path

from date_wrangler import parse

TODAY = datetime.date(2026, 10, 8)
WRAPS = ["({})", "sales ({})", '"{}"', "“{}”", "'{}'", "[{}]", "due: {}", "sales; {}", "sales — {}", "*{}*", "{}.", "{}!"]
lines = Path("python/tests/snapshots/answers.txt").read_text(encoding="utf-8").splitlines()
phrases = sorted({line.split(" | ")[1] for line in lines})


def read(text):
    return [(str(m.range), m.confidence, m.text) for m in parse(text, today=TODAY)]


other = Counter()
for phrase in phrases:
    plain = read(phrase)
    for wrap in WRAPS:
        found = read(wrap.format(phrase))
        if [f[0] for f in found] != [p[0] for p in plain]:
            other[wrap] += 1
            print(wrap, "|", phrase, "|", plain, "|", found)
print(len(phrases), "phrases;", sum(other.values()), "differ:", dict(other))
