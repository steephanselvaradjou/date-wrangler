"""What the tool answers to calls, right and wrong, and what the command line prints."""

import contextlib
import io
import json
import re
import sys
from datetime import date, datetime

from parse import ALL, DAYS, whole_config
from readers import r
from texts import all_texts

from date_wrangler import __main__, tool
from date_wrangler.arith import DateRangeOverflow

NOW = {None: "2026-11-16", "Asia/Kolkata": "2026-11-17", "America/New_York": "2026-11-15"}
CRASHED = []  # the calls that Python answers with an error of its own
SHARED = False  # whether a reading had two dates with a word in common, which the core has not
_today = tool._today


def fixed_today(raw, zone):
    return date.fromisoformat(NOW[zone and str(zone)]) if raw is None else _today(raw, zone)


def watched(read):
    def reading(*args, **kwargs):
        global SHARED
        out = read(*args, **kwargs)
        found, said = out if isinstance(out, tuple) else (out, [])
        spans = {m.span for m in found} | {d.span for d in said if "outside the supp" in d.reason}
        spans = sorted(spans)
        SHARED = SHARED or any(a[1] > b[0] for a, b in zip(spans, spans[1:]))
        return out

    return reading


tool._today = fixed_today
tool.parse, tool.diagnose = watched(tool.parse), watched(tool.diagnose)

DAYS_OF_WEEK = tool._WEEKDAYS
GOOD = {
    "fiscal_start_month": [*range(1, 13), "7", 4.0, " 10 ", "７"],
    "fiscal_year_label": ["end_year", "start_year", "START_YEAR "],
    "year_basis": ["fiscal", "calendar", "Fiscal"],
    "date_order": ["DMY", "MDY", "YMD", "mdy"],
    "month_number": ["day", "year", " Year"],
    "two_digit_pivot": [68, 29, 0, 99, "50", 30.0],
    "week_starts_on": [*DAYS_OF_WEEK, "Sun", 6, "5", 0.0, "satur"],
    "week_numbering": ["iso", "january_1", "ISO"],
    "anchor": ["anchored", "rolling"],
    "weekend": [["friday", "saturday"], [], "fri, SAT", ["sun"], [4, "5"], "", ["thursday", "fri"],
                ["wednesday"], ["sat", "saturday"]],
    "holidays": [["2026-12-25"], [], "2026-11-12, 2026-1-1", ["2026-11-13", "2026-11-13"]],
    "timezone": ["Asia/Kolkata", " America/New_York"],
    "today": [*DAYS, "2026-1-5", "9999-12-01", "0001-01-01", " 2024-02-29 "],
}  # fmt: skip
BAD = [None, True, False, 13, -1, 0, 7.5, "", " ", "x", "¹", "²", "April", "su", "100", [],
       ["x"], [None], [7], {"a": 1}, "2026-02-30", "20261116", "2026-W47-1", "16/11/2026", "IST",
       "America", "it's", 'a "b"', ["2026-12-25", "25/12/2026"], list(DAYS_OF_WEEK), "é\n",
       "2026-11-16-1", "026-1-1", [[]], 1.0, 2024]  # fmt: skip
KINDS = {"int": "a number", "float": "a number", "bool": "true or false", "list": "a list",
         "dict": "an object", "str": "a text"}  # fmt: skip


def as_the_core_says(message, values):
    """A message with the values as JSON has them, and the sorts of them by its names."""
    for value in values:
        for one in [value, *(value if isinstance(value, list) else [])]:
            if not isinstance(one, str) and message.endswith(f"got {one!r}"):
                said = json.dumps(one, ensure_ascii=False, separators=(",", ":"))
                return message[: -len(repr(one))] + said
    for name, words in KINDS.items():
        message = message.removesuffix(f"got {name}") + (
            f"got {words}" if message.endswith(f"got {name}") else ""
        )
    return message


def arguments(texts):
    out = {"text": r.choice(texts)}
    if r.random() < 0.7:
        out["today"] = r.choice(GOOD["today"])
    for name in r.sample(list(GOOD), r.choice([0, 0, 1, 1, 2, 4, 9])):
        out[name] = r.choice(GOOD[name])
    roll = r.random()
    if roll < 0.2:
        out[r.choice([*GOOD, *GOOD, "text"])] = r.choice(BAD)
    elif roll < 0.22:
        out |= {name: 1 for name in r.sample(["year", "b'a", "Text", "é"], r.choice([1, 2]))}
    elif roll < 0.23:
        del out["text"]
    return out


def host():
    names = [n for n in GOOD if n not in ("today", "timezone")]
    out = {"comparisons": r.random() < 0.3, "min_confidence": r.choice([0, 0, 0, 0.6, 0.75, 1])}
    if r.random() < 0.3:
        out["strictness"] = r.choice(["strict", "balanced", "greedy"])
    if r.random() < 0.6:
        out["config"] = r.randrange(len(ALL))
        out["assumed"] = r.sample(names, r.choice([0, 1, 3, 6, len(names)]))
    return out


def called(texts, configs):
    global SHARED
    given, how = arguments(texts), host()
    SHARED = False
    settings = {k: v for k, v in given.items() if k != "text"}
    try:
        if unknown := [k for k in given if k not in tool.INPUT_SCHEMA["properties"]]:
            assert unknown
            tool.call(given)
        if given.get("text") is None:
            tool.call(given)
        answer = tool.resolve_dates(
            given["text"], **settings, config=configs[how["config"]] if "config" in how else None,
            assumed=how.get("assumed", ()), strictness=how.get("strictness"),
            comparisons=how["comparisons"], min_confidence=how["min_confidence"])  # fmt: skip
        del answer["version"]
    except tool.ToolInputError as wrong:
        answer = as_the_core_says(str(wrong), given.values())
    except (OverflowError, DateRangeOverflow) as crash:
        CRASHED.append((given, how, repr(crash)))
        return None
    return None if SHARED else [given, how, answer]


FLAGS = {"--today": "today", "--tz": "timezone", "--fiscal-start": "fiscal_start_month",
         "--label-by": "fiscal_year_label", "--year-basis": "year_basis", "--anchor": "anchor",
         "--date-order": "date_order", "--month-number": "month_number",
         "--two-digit-pivot": "two_digit_pivot", "--week-starts-on": "week_starts_on",
         "--week-numbering": "week_numbering", "--weekend": "weekend",
         "--holidays": "holidays"}  # fmt: skip


def printed(texts):
    global SHARED
    text = r.choice(texts)
    argv = ["--", text] if text.startswith("-") else text.split(" ") if r.random() < 0.2 else [text]
    if any(word.startswith("-") for word in argv[1:]):
        argv = ["--", text]
    options = ["--json"] if r.random() < 0.4 else []
    for flag in r.sample(list(FLAGS), r.choice([0, 1, 1, 2, 5])):
        value = r.choice(GOOD[FLAGS[flag]] if r.random() < 0.95 else ["x", "13", "é"])
        value = ",".join(map(str, value)) if isinstance(value, list) else str(value)
        options += [f"{flag}={value}"] if r.random() < 0.5 or not value else [flag, value]
    if r.random() < 0.2:
        options += ["--basis", r.choice(["fiscal", "calendar"])]
    if r.random() < 0.2:
        options += ["--min-conf", r.choice(["0.6", "1", ".75"])]
    if r.random() < 0.2:
        options += ["--strictness", r.choice(["strict", "greedy"])]
    argv = [*options, *argv]
    out, err, SHARED = io.StringIO(), io.StringIO(), False
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        try:
            code = __main__.main(argv)
        except (OverflowError, DateRangeOverflow) as crash:
            CRASHED.append((argv, repr(crash)))
            return None
        except SystemExit as done:
            return [argv, "", "", done.code]
    # What an option holds is a text to the core.
    err = re.sub(r"(fiscal_start_month must .*got )(\d+)$", r"\1'\2'", err.getvalue(), flags=re.M)
    return None if SHARED else [argv, out.getvalue(), err, code]


def main():
    r.seed(int(sys.argv[2]))
    count = int(sys.argv[3])
    texts = [text for text in all_texts(4000) if len(text) < 400 and "\0" not in text]
    configs = [whole_config(c) for c in ALL]
    began = datetime.now()
    calls = [row for _ in range(count) if (row := called(texts, configs))]
    lines = [row for _ in range(count // 4) if (row := printed(texts))]
    out = {"configs": ALL, "now": [[k, v] for k, v in NOW.items()], "calls": calls, "lines": lines,
           "definition": tool.definition(), "output_schema": tool.OUTPUT_SCHEMA}  # fmt: skip
    json.dump(out, open(sys.argv[1], "w", encoding="utf8"))
    wrong = sum(isinstance(row[2], str) for row in calls)
    print(len(calls), "calls,", wrong, "of them wrong,", len(lines), "lines", datetime.now() - began)
    print(len(CRASHED), "crashed in Python, such as", CRASHED[:3])


if __name__ == "__main__":
    main()
