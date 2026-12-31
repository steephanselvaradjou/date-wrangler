"""What whole texts give, dates and diagnostics, on several days and with several settings."""

import json
import sys
from dataclasses import replace
from datetime import date

from readers import CONFIGS, config, r
from texts import all_texts

from date_wrangler import diagnose, period_of
from date_wrangler.types import Anchor

MORE = [
    dict(strictness="strict", rolling=1),
    dict(strictness="greedy", week=6, weekend=[4, 5]),
    dict(start=7, year="fiscal", week=6, holidays=["2026-12-25", "2026-10-12", "2027-01-01"]),
    dict(start=4, year="fiscal", strictness="strict"),
]
ALL = [*CONFIGS, *MORE]
DAYS = ["2026-10-09", "2026-01-01", "2024-02-29", "2026-03-31", "2026-06-15", "2025-12-31",
        "2027-01-01", "2026-11-18", "2026-05-31"]  # fmt: skip


def whole_config(c):
    return replace(
        config(c),
        strictness=c.get("strictness", "balanced"),
        anchor=Anchor.ROLLING if "rolling" in c else Anchor.ANCHORED,
        week_starts_on=c.get("week", 0),
        weekend=tuple(c.get("weekend", (5, 6))),
        holidays=frozenset(date.fromisoformat(d) for d in c.get("holidays", ())),
    )


def shown(x):
    mod = x.mod.value if x.mod else ""
    counted = " counted" if x.counted_in_period else ""
    ends = f"{x.start or '-'}..{x.end or '-'}"
    return f"{ends} {x.grain.value} {x.basis.value} {x.anchor.value} {mod}{counted}"


def answer(text, day, cfg):
    def at(i):
        return len(text[:i].encode())

    found, diags = diagnose(text, today=day, config=cfg)
    out = []
    for m in found:
        sure = f"{m.confidence:g}"
        one = f"{at(m.span[0])}-{at(m.span[1])} {sure} {m.group} {m.joined_by or ''} {shown(m.range)}"
        if m.endpoints:
            one += f" [{shown(m.endpoints[0])} | {shown(m.endpoints[1])}]"
        out.append(one)
    out += [f"! {at(d.span[0])}-{at(d.span[1])} {d.rule} {d.reason}" for d in diags]
    return "\n".join(out)


def main():
    configs = [whole_config(c) for c in ALL]
    count = int(sys.argv[3]) if len(sys.argv) > 3 else 15000
    rows, failed = [], []
    for text in all_texts(count):
        # The settings in turn, and the default ones always.
        answers = []
        for which in {0, r.randrange(1, len(ALL)), r.randrange(1, len(ALL))}:
            day = r.choice(DAYS)
            try:
                answers.append([day, which, answer(text, date.fromisoformat(day), configs[which])])
            except Exception as e:  # the Python code fails, and there is nothing to compare with
                failed.append((text, repr(e)))
        rows.append([text, answers])
    periods = []
    for _ in range(20000):
        day = date.fromordinal(r.choice([r.randint(1, 800), r.randint(3651300, 3652059),
                                         r.randint(720000, 760000)]))  # fmt: skip
        grain = r.choice(["day", "week", "month", "quarter", "half", "year"])
        basis, which = r.choice([None, "fiscal", "calendar"]), r.randrange(len(ALL))
        try:
            got = shown(period_of(day, grain, configs[which], basis=basis))
        except ValueError as e:
            got = str(e)
        periods.append([day.isoformat(), grain, basis, which, got])
    json.dump({"configs": ALL, "rows": rows, "periods": periods}, open(sys.argv[1], "w", encoding="utf8"))
    print(len(rows), "texts;", len(failed), "failed", failed[:3])


if __name__ == "__main__":
    main()
