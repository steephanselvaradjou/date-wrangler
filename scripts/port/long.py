"""What long texts give, as one line for each: `PYTHONPATH=python python scripts/port/long.py PART`.

Run it with each package and compare what they print. Short texts do not show an engine that gives up.
"""
import datetime, random, sys, hashlib
from pathlib import Path
from date_wrangler import parse, substitute

part = int(sys.argv[1]); R = random.Random(part)
today = datetime.date(2026, 10, 8)
lines = Path("python/tests/snapshots/answers.txt").read_text(encoding="utf-8").splitlines()
phrases = sorted({line.split(" | ")[1] for line in lines})
words = "the committee met and results were as good as they had hoped for one by one in may be second last of year".split()

def prose(n):
    return " ".join(R.choice(words) for _ in range(n))

def show(text, name):
    out = [f"{m.span} {m.range} {m.confidence}" for m in parse(text, today=today)]
    print(name, len(text), len(out), hashlib.md5("\n".join(out).encode()).hexdigest(), out[-1:] )

# Documents of 60 to 300 kB with a date now and then, and one of 600 kB with a date at its end.
for at, (size, apart) in enumerate([(60, 600), (120, 600), (300, 600), (600, 100_000)]):
    text = ""
    while len(text) < size * 1000:
        text += prose(R.randint(5, apart)) + R.choice([" ", ". ", "\n\n", ", "]) + R.choice(phrases) + R.choice([" ", ". ", "\n"])
    show(text, f"document {part}.{at}")
# Every phrase with one of its gaps made long. Much longer ones take the original code minutes.
for phrase in phrases[part::4]:
    gaps = [i for i, c in enumerate(phrase) if c == " "]
    if gaps:
        gap = R.choice(gaps)
        blank = R.choice([" ", "\t", "\u00a0", "\n"]) * 600
        show(phrase[:gap] + blank + phrase[gap:], f"gap {phrase!r}")
