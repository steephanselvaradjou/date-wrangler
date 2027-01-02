"""What every rule reads from words made out of its own pattern, and from the texts of the tests."""

import ast
import glob
import json
import random
import re
import re._constants as sre
import re._parser as parser
import sys

sys.path.insert(0, "./src")
from date_wrangler.config import (
    DateOrder,
    FiscalCalendar,
    MonthNumber,
    WeekNumbering,
    WranglerConfig,
    YearLabel,
)
from date_wrangler.rules import RULES
from date_wrangler.spec import Spec
from date_wrangler.types import Basis
from date_wrangler.vocab import MONTHS  # noqa: F401

r = random.Random(int(sys.argv[2]) if len(sys.argv) > 2 else 11)
MADE_PER_RULE = 260
TRIES_PER_RULE = 9000

CONFIGS = [
    dict(),
    dict(start=10, year="fiscal"),
    dict(start=4, label=1, year="fiscal", of="calendar", order="mdy", number="year", pivot=20),
    dict(start=1, of="fiscal", numbering="jan1", order="ymd", bare="fiscal"),
]


def config(c):
    return WranglerConfig(
        fiscal=FiscalCalendar(
            c.get("start", 4), [YearLabel.END_YEAR, YearLabel.START_YEAR][c.get("label", 0)]
        ),
        year_basis=Basis(c["year"]) if "year" in c else None,
        of_year_basis=Basis(c["of"]) if "of" in c else None,
        bare_period_basis=Basis(c.get("bare", "calendar")),
        date_order=next(o for o in DateOrder if o.name.lower() == c.get("order", "dmy")),
        month_number=list(MonthNumber)[1 if "number" in c else 0],
        week_numbering=list(WeekNumbering)[1 if "numbering" in c else 0],
        two_digit_pivot=c.get("pivot", 68),
    )


def char_of(items):
    kind, value = r.choice(items)
    if kind is sre.LITERAL:
        return chr(value)
    if kind is sre.RANGE:
        return chr(r.randint(*value))
    return {
        sre.CATEGORY_DIGIT: lambda: r.choice("0123456789"),
        sre.CATEGORY_SPACE: lambda: " ",
        sre.CATEGORY_WORD: lambda: r.choice("abmy1"),
    }.get(value, lambda: r.choice(" -a"))()


def made(tree):
    out = []
    for op, arg in tree:
        if op is sre.LITERAL:
            out.append(chr(arg))
        elif op in (sre.ANY, sre.NOT_LITERAL):
            out.append(r.choice("ab 1"))
        elif op is sre.IN:
            out.append(r.choice("ab 1") if arg[0][0] is sre.NEGATE else char_of(arg))
        elif op is sre.BRANCH:
            out.append(made(r.choice(arg[1])))
        elif op is sre.SUBPATTERN:
            out.append(made(arg[-1]))
        elif op in (sre.MAX_REPEAT, sre.MIN_REPEAT):
            least, most, inner = arg
            times = r.choice([least, least, least + 1, least + 2])
            if least == 0 and most == 1:
                times = r.randint(0, 1)
            out.extend(made(inner) for _ in range(min(times, most)))
        elif op is sre.ASSERT and (arg[0] < 0 or r.random() < 0.3):
            out.append(made(arg[1]))
    return "".join(out)


def next_year(m):
    return f"{m[1]}{m[2]}{(int(m[1]) + 1) % 100:02}"


def show(s):
    if isinstance(s, list):
        return s
    out = []
    for name in Spec.__dataclass_fields__:
        v = getattr(s, name)
        if name == "kind" or v == Spec.__dataclass_fields__[name].default:
            continue
        said = []
        for x in v if isinstance(v, tuple) else (v,):
            if name == "part":
                said.append(x.name.title().replace("_", ""))
            elif isinstance(x, bool):
                said.append(str(x).lower())
            else:
                said.append(str(getattr(x, "value", x)))
        out.append(f"{name}={','.join(said)}")
    return " ".join([s.kind.name.title().replace("_", ""), *out])


def answer(rule, fragment, cfg):
    try:
        got = rule.parse(fragment, cfg)
    except ValueError as e:
        return f"ERR {e}"
    if got is None:
        return "None"
    if isinstance(got, list):

        def at(i):
            return len(fragment[:i].encode())

        return " ; ".join(f"{at(lo)}-{at(hi)} {show(s)}" for s, lo, hi in got)
    return show(got)


def test_texts():
    texts = set()
    for path in glob.glob("./tests/test_*.py"):
        for node in ast.walk(ast.parse(open(path, encoding="utf8").read())):
            if isinstance(node, ast.Constant) and isinstance(node.value, str):
                if 1 < len(node.value) < 160:
                    texts.add(node.value)
    return sorted(texts)


def main():
    texts = test_texts()
    configs = [config(c) for c in CONFIGS]
    rows, few = [], []
    for rule in RULES:
        if rule.pattern is None:
            continue
        pattern, tree = re.compile(rule.pattern), parser.parse(rule.pattern)
        found = set()

        def take(text, pattern=pattern, found=found):
            low = text.lower() if text.isascii() else text
            for m in pattern.finditer(low):
                found.add(text[m.start() : m.end()])

        for text in texts:
            take(text)
        from_tests = len(found)
        for _ in range(TRIES_PER_RULE):
            text = made(tree)
            if r.random() < 0.6:  # 2024-25 and not 2024-71, which is refused
                text = re.sub(r"(\d\d)(\s*[-/]\s*'?(?:20)?)\d\d(?!\d)", next_year, text)
            take(r.choice([str, str.title, str.upper, str.capitalize])(text))
            if len(found) >= from_tests + MADE_PER_RULE:
                break
        if len(found) < 60:
            few.append((rule.name, len(found)))
        for fragment in sorted(found):
            all_of_them = [answer(rule, fragment, c) for c in configs]
            first = all_of_them[0]
            rows.append(
                [rule.name, fragment, first, *(None if a == first else a for a in all_of_them[1:])]
            )
    json.dump({"configs": CONFIGS, "rows": rows}, open(sys.argv[1], "w", encoding="utf8"))
    read = sum(row[2] != "None" and not row[2].startswith("ERR") for row in rows)
    refused = sum(row[2].startswith("ERR") for row in rows)
    print(len(rows), "fragments", read, "read", refused, "refused; few:", few)


if __name__ == "__main__":
    main()
