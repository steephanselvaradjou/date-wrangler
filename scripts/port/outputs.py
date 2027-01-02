"""What is made of a date once it is read: phrases, patterns, SQL, JSON, whole texts rewritten, and
the settings in words."""

import json
import sys
from datetime import date, timedelta

from parse import ALL, DAYS, whole_config
from readers import r
from texts import all_texts, joined

from date_wrangler import DateRange, SqlDialect, describe, format_iso, format_range, make_formatter
from date_wrangler import diagnose, parse, substitute
from date_wrangler.wrangler import _annotations_in, _without
from date_wrangler.types import Anchor, Basis, Grain, Mod

STYLES = [
    {},
    dict(date_format="%B %Y"),
    dict(date_format="%B %Y", day_format=None),
    dict(date_format="%d/%m/%Y", closed="{start} - {end}", inclusive_end=False),
    dict(date_format="%b-%y", single="ONE {start}", closed="{{{start}/{end}}}", day_format="%d %b %Y",
         since="from {start} on", until="to {end}", before="<{end}", after=">{start}",
         as_of="at {start} {end}", unbounded="ever"),
    dict(date_format="%Y", closed="{end}<-{start}"),
    dict(date_format="%A %d %B %Y (week %V of %G)"),
]  # fmt: skip
CODES = "YymBbdjAaUWVGuwFDxHMSIpfTXRnt%hCge"
COLUMNS = ["d", "order_date", "Date", "m.order", "order date", "a-b.C", "1st", 'x"y', "x]y", "x`y", "",
           "sales.Year.value", "é", "_x", "a..b", "GROUP", "schema.table.day"]  # fmt: skip
PRESETS = ["plain", "ansi", "postgres", "oracle", "snowflake", "redshift", "tsql", "fabric", "mysql",
           "bigquery", "databricks", "hana", "sqlite"]  # fmt: skip


def a_day():
    k = r.random()
    if k < 0.1:
        return date.fromordinal(r.choice([1, 2, 31, 32, 366, 3652059, 3652058, 3652029, 3651695]))
    if k < 0.4:
        return date(r.randint(1990, 2040), r.randint(1, 12), 1)
    return date.fromordinal(r.randint(720000, 750000) if k < 0.9 else r.randint(1, 3652059))


def a_range():
    start, end = sorted([a_day(), a_day()])
    if r.random() < 0.3:
        end = min(start.toordinal() + r.choice([0, 1, 2, 7, 28, 31]), 3652059)
        end = date.fromordinal(end)
    return DateRange(
        None if r.random() < 0.15 else start,
        None if r.random() < 0.15 else end,
        r.choice(list(Grain)),
        r.choice(list(Basis)),
        r.choice([None, None, None, *Mod]),
        r.choice(list(Anchor)),
        r.random() < 0.2,
    )


def dialect():
    if r.random() < 0.7:
        name = r.choice(PRESETS)
        return name, getattr(SqlDialect, name)()
    marks = r.choice([("", ""), ('"', '"'), ("[", "]"), ("<<", ">>")])
    rest = (r.choice(["plain", "date", "cast"]), r.choice(["upper", "lower", "none"]),
            r.choice(["always", "needed"]))  # fmt: skip
    return [*marks, *rest], SqlDialect(*marks, *rest)


def overlap(text, day, cfg):
    """Whether two dates share a word, which the core reads otherwise. One of them may be a date
    past the last year there is, which is told of only."""
    found, said = diagnose(text, today=day, config=cfg)
    far = [d.span for d in said if "outside the supported" in d.reason]
    spans = sorted({m.span for m in found} | set(far))
    return any(a[1] > b[0] for a, b in zip(spans, spans[1:]))


def bare(text, how):
    """The text that is read when the phrases are kept: without the dates in brackets."""
    day, cfg = how["today"], how["config"]
    if how["keep_text"]:
        try:
            told = _annotations_in(
                text, how["formatter"], lambda s: parse(s, today=day, config=cfg)
            )  # fmt: skip
        except (OverflowError, ValueError):  # the rewriting itself is then left out as well
            return text, day, cfg
        text = _without(text, told)
    return text, day, cfg


def written(day, code):
    try:
        return day.strftime("%" + code)
    except ValueError:  # %y before 1900, on Windows
        return None


def main():
    seed_texts = all_texts(int(sys.argv[3]) if len(sys.argv) > 3 else 6000)
    configs = [whole_config(c) for c in ALL]
    formatters = [make_formatter(**s) for s in STYLES]
    out = {"configs": ALL, "styles": STYLES}
    ranges = [a_range() for _ in range(9000)]
    matches = []
    for text in r.sample(seed_texts, 3000):
        for m in parse(text, today=date(2026, 10, 9), config=r.choice(configs)):
            ranges.append(m.range)
            matches.append(m.to_dict())
    out["matches"] = matches
    rows = out["ranges"] = []
    for x in ranges:
        styled = []
        for f in formatters:
            try:
                styled.append(f(x))
            except (OverflowError, ValueError):  # %y before 1900, on Windows
                styled.append(None)
        try:
            whole = x.to_dict()
        except OverflowError:
            continue
        column, inclusive, (name, how) = r.choice(COLUMNS), r.random() < 0.5, dialect()
        sql = x.sql(column, inclusive=inclusive, dialect=how)
        rows.append([whole, str(x), format_iso(x), format_range(x), styled,
                     [column, inclusive, name, sql]])  # fmt: skip
    rows = out["days"] = []
    for _ in range(6000):
        day = a_day() if r.random() < 0.6 else date(r.randint(2, 9998), r.choice([1, 12]), 1)
        day += timedelta(r.choice([0, 0, 1, 2, 3, 4, 25, 28])) if day.year < 9999 else timedelta(0)
        rows.append([str(day), [written(day, c) for c in CODES if c != "f"]])
    out["codes"] = CODES.replace("f", "")
    rows = out["rewritten"] = []
    texts = {*r.sample(seed_texts, len(seed_texts) // 3), *(joined() for _ in range(1500))}
    glue = [" and ", ". ", " (", ") ", " (2024) ", ", ", " vs ", " ( ) ", "\n", " () "]
    texts |= {r.choice(glue).join(r.sample(seed_texts, 3)) for _ in range(500)}
    for text in sorted(texts):
        which, style = r.randrange(len(configs)), r.choice([None, None, *range(len(STYLES))])
        day, sure = r.choice(DAYS), r.choice([0.6, 0.6, 0, 0.75, 0.9])
        write = format_range if style is None else formatters[style]
        keep = r.random() < 0.7
        how = dict(today=date.fromisoformat(day), config=configs[which], formatter=write,
                   min_confidence=sure, keep_text=keep)  # fmt: skip
        if overlap(text, how["today"], configs[which]) or overlap(*bare(text, how)):
            continue
        try:
            once = substitute(text, **how)
        except (OverflowError, ValueError):
            continue
        rows.append([text, day, which, style, sure, keep, once])
        if overlap(once, how["today"], configs[which]) or overlap(*bare(once, how)):
            continue
        # Its own answer, by the same formatter or another.
        style = r.choice([style, style, 0, 1])
        how["formatter"] = format_range if style is None else formatters[style]
        try:
            rows.append([once, day, which, style, sure, keep, substitute(once, **how)])
        except (OverflowError, ValueError):
            continue
    rows = out["described"] = []
    for _ in range(350):
        which, day = r.randrange(len(configs)), r.choice([*DAYS, str(a_day())])
        try:
            words = describe(configs[which], today=date.fromisoformat(day))
        except ValueError:  # in the first year, where the Python code fails
            continue
        rows.append([day, which, words])
    json.dump(out, open(sys.argv[1], "w", encoding="utf8"))
    print({k: len(v) for k, v in out.items()})


main()
