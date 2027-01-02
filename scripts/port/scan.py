"""What the scan finds in whole texts, before anything is joined."""

import json
import re
import sys

from readers import CONFIGS, config, show
from texts import all_texts

from date_wrangler._prefilter import _might_hold_a_date
from date_wrangler._scanning import _ordinal_lists, _scan
from date_wrangler.normalize import normalize


def answer(text, cfg):
    def at(i):
        return len(text[:i].encode())

    def raws(found):
        return [f"{r.rule} {at(r.start)}-{at(r.end)} {show(r.spec)}" for r in found]

    diags = []
    scanned = _scan(text, cfg, diags)
    first = raws(scanned)
    listed = raws(_ordinal_lists(scanned, text, cfg))
    said = [f"{d.rule} {at(d.span[0])}-{at(d.span[1])} {d.reason}" for d in diags]
    return " ; ".join([*first, "|", *(["same"] if listed == first else listed), "|", *said])


def main():
    texts = sorted({normalize(t).text for t in all_texts(15000)})
    configs = [config(c) for c in CONFIGS]
    rows = []
    lost = 0
    for text in texts:
        every = [answer(text, c) for c in configs]
        if any(re.search(r" \d+-\d+ '[^' ]*'(?= ;|$)", a) for a in every):
            # A KeyError of the Python code, which looks "th\u0130s" up and has only "this". The core
            # reads such a word.
            lost += 1
            continue
        held = _might_hold_a_date(text)
        rows.append([text, held, every[0], *(None if a == every[0] else a for a in every[1:])])
    json.dump({"configs": CONFIGS, "rows": rows}, open(sys.argv[1], "w", encoding="utf8"))
    print(len(rows), "texts", sum(not row[1] for row in rows), "without a date;", lost, "left out")


main()
