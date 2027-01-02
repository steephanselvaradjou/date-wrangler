"""What ranges and calendars answer in Python, for scripts/port/javascript.mjs to ask in JavaScript.

PYTHONPATH=python python scripts/port/ops.py target/ops1.json 1 20000
"""

import json
import random
import sys
from datetime import date

from date_wrangler import DateRange, FiscalCalendar, SqlDialect, WranglerConfig, YearLabel, calendars, period_of

r = random.Random(int(sys.argv[2]))
GRAINS = ["day", "week", "month", "quarter", "half", "year"]
BASES = ["fiscal", "calendar"]


def day():
    near = r.randint(735000, 745000)
    return date.fromordinal(r.choice([near] * 12 + [r.randint(1, 900), r.randint(3651000, 3652059)]))


def a_range():
    start = day()
    end = min(start.toordinal() + r.choice([0, 1, 6, 7, 28, 30, 31, 90, 91, 92, 365, r.randint(0, 900)]), 3652059)
    whole = r.random()
    if whole < 0.5:
        return calendars.quarter_range(r.randint(2000, 2040), r.randint(1, 4), FiscalCalendar(r.randint(1, 12)),
                                       r.choice(list(calendars.Basis)))  # fmt: skip
    data = {
        "start": None if whole > 0.93 else start.isoformat(),
        "end": None if 0.86 < whole < 0.96 else date.fromordinal(end).isoformat(),
        "grain": r.choice(GRAINS), "basis": r.choice(BASES), "anchor": r.choice(["anchored", "rolling"]),
        "mod": r.choice([None, None, "since", "until", "before", "after", "as_of"]),
        "counted_in_period": r.random() < 0.1,
    }  # fmt: skip
    return DateRange.from_dict(data)


def plain(x):
    if isinstance(x, DateRange):
        return x.to_dict()
    if isinstance(x, date):
        return x.isoformat()
    return [plain(one) for one in x] if isinstance(x, list) else x


def attempt(name, run, *args):
    try:
        got = plain(run())
    except (ValueError, TypeError) as e:
        got = {"error": f"{type(e).__name__}: {e}"}
    return [name, [plain(a) for a in args], got]


def one():
    a, b, n, g = a_range(), a_range(), r.choice([0, 1, -1, 2, -4, 12, 40000, r.randint(-60, 60)]), r.choice(GRAINS)
    if r.random() < 0.4 and a.end and a.start:  # ranges that meet
        try:
            b = r.choice([a.previous, lambda: a.shift(1), lambda: a])() if a.days else a
        except ValueError:
            pass
    d, weekend = day(), r.choice([[5, 6], [4, 5], [6], [], [0, 1, 2, 3, 4]])
    free = sorted({date.fromordinal(min(3652059, d.toordinal() + r.randint(0, 40))) for _ in range(r.randint(0, 5))})
    cal = FiscalCalendar(r.randint(1, 12), r.choice(list(YearLabel)))
    fiscal, basis = [cal.start_month, cal.label_by.value], r.choice(list(calendars.Basis))
    label, k, start = r.choice([r.randint(1990, 2060), r.randint(-3, 3), r.randint(9995, 10002)]), r.randint(-1, 55), r.randint(-1, 7)
    grain, c = calendars.DateRange and type(a.grain), calendars
    small = r.randint(-1, 13)
    asks = {
        "endInclusive": lambda: attempt("endInclusive", lambda: a.end_inclusive, a),
        "days": lambda: attempt("days", lambda: a.days, a),
        "isEmpty": lambda: attempt("isEmpty", lambda: a.is_empty, a),
        "isBounded": lambda: attempt("isBounded", lambda: a.is_bounded, a),
        "businessDays": lambda: attempt("businessDays", lambda: a.business_days(weekend=weekend, holidays=free), a, weekend, free),
        "contains": lambda: attempt("contains", lambda: d in a, a, d),
        "containsRange": lambda: attempt("containsRange", lambda: b in a, a, b),
        "clamp": lambda: attempt("clamp", lambda: a.clamp(b.start, b.end), a, b.start, b.end),
        "overlaps": lambda: attempt("overlaps", lambda: a.overlaps(b), a, b),
        "covers": lambda: attempt("covers", lambda: a.covers(b), a, b),
        "intersection": lambda: attempt("intersection", lambda: a & b, a, b),
        "hull": lambda: attempt("hull", lambda: a.hull(b), a, b),
        "union": lambda: attempt("union", lambda: a | b, a, b),
        "difference": lambda: attempt("difference", lambda: a.difference(b), a, b),
        "shift": lambda: attempt("shift", lambda: a.shift(n), a, n),
        "shiftBy": lambda: attempt("shiftBy", lambda: a.shift(n, grain(g)), a, n, g),
        "previous": lambda: attempt("previous", a.previous, a),
        "yearEarlier": lambda: attempt("yearEarlier", a.year_earlier, a),
        "split": lambda: attempt("split", lambda: a.split(grain(g)), a, g),
        "iterDays": lambda: attempt("iterDays", lambda: list(a.iter_days()), a),
        "equals": lambda: attempt("equals", lambda: a == b, a, b),
        "addMonths": lambda: attempt("addMonths", lambda: c.add_months(d, n), d, n),
        "isBusinessDay": lambda: attempt("isBusinessDay", lambda: c.is_business_day(d, weekend, free), d, weekend, free),
        "addBusinessDays": lambda: attempt("addBusinessDays", lambda: c.add_business_days(d, n, weekend, free), d, n, weekend, free),
        "countBusinessDays": lambda: attempt("countBusinessDays", lambda: c.count_business_days(d, free[-1] if free else d, weekend, free), d, free[-1] if free else d, weekend, free),
        "fiscalYearStart": lambda: attempt("fiscalYearStart", lambda: c.fiscal_year_start(label, cal), label, fiscal),
        "fiscalYearOf": lambda: attempt("fiscalYearOf", lambda: c.fiscal_year_of(d, cal), d, fiscal),
        "yearRange": lambda: attempt("yearRange", lambda: c.year_range(label, cal, basis), label, basis.value, fiscal),
        "halfRange": lambda: attempt("halfRange", lambda: c.half_range(label, small, cal, basis), label, small, basis.value, fiscal),
        "quarterRange": lambda: attempt("quarterRange", lambda: c.quarter_range(label, small, cal, basis), label, small, basis.value, fiscal),
        "monthRange": lambda: attempt("monthRange", lambda: c.month_range(label, small), label, small),
        "fiscalMonthRange": lambda: attempt("fiscalMonthRange", lambda: c.fiscal_month_range(label, small, cal), label, small, fiscal),
        "weekRange": lambda: attempt("weekRange", lambda: c.week_range(d, start), d, start),
        "isoWeekRange": lambda: attempt("isoWeekRange", lambda: c.iso_week_range(label, k), label, k),
        "numberedWeekRange": lambda: attempt("numberedWeekRange", lambda: c.numbered_week_range(label, k, start), label, k, start),
        "dayRange": lambda: attempt("dayRange", lambda: c.day_range(d), d),
        "periodOf": lambda: attempt("periodOf", lambda: period_of(d, g, WranglerConfig(fiscal=cal, week_starts_on=max(0, min(6, start))), basis=basis), d, g, basis.value, fiscal, max(0, min(6, start))),
        "calendar": lambda: attempt("calendar", lambda: [cal.end_month, cal.is_calendar_aligned, str(cal)], fiscal),
        "identifier": lambda: attempt("identifier", lambda: getattr(SqlDialect, name)().identifier(column), name, column),
    }  # fmt: skip
    name = r.choice(["plain", "ansi", "postgres", "oracle", "snowflake", "redshift", "tsql", "fabric", "mysql",
                     "bigquery", "databricks", "hana", "sqlite"])  # fmt: skip
    column = r.choice(["claim_date", "order date", "date", "m.date", 'a"b', "a]b", "a`b", "", "1x", "é", "Group"])
    return asks[r.choice(list(asks))]()


rows = [one() for _ in range(int(sys.argv[3]))]
json.dump(rows, open(sys.argv[1], "w", encoding="utf8"))
print(len(rows), "answers;", sum(isinstance(x[2], dict) and "error" in x[2] for x in rows), "are errors")
