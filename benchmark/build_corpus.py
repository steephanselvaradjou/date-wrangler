"""Build corpus.jsonl: date phrases with the ranges they mean, worked out independently.

Every expected answer here comes from plain calendar arithmetic on ``datetime.date``. Nothing
imports date-wrangler, so the corpus cannot simply agree with the library it is scoring.

Each case is one JSON object per line:

    {"id": "...", "category": "...", "text": "...", "today": "YYYY-MM-DD",
     "settings": {"week_starts": "monday", "fiscal_year_starts": 4},
     "accept": [["YYYY-MM-DD" | null, "YYYY-MM-DD" | null], ...],
     "note": "..."}

``accept`` lists every reading counted as right. A range is half-open: ``[start, end)``,
so a single day is ``[d, d+1)`` and ``null`` is an open side. An empty ``accept`` means the
text holds no date and the right answer is to find nothing. Where people genuinely mean
different things -- whether "last 7 days" includes today, whether "last 12 months" is whole
months or rolling -- each reading is accepted, so no reader is marked down for a
convention. Run ``python benchmark/build_corpus.py`` to regenerate the file.
"""

from __future__ import annotations

import json
from datetime import date, timedelta
from pathlib import Path

HERE = Path(__file__).resolve().parent
ONE = timedelta(days=1)

#: Days chosen because something about them is awkward.
TODAYS = [
    date(2026, 12, 14),  # a Monday: "last week" must not be the week just begun
    date(2026, 12, 20),  # a Sunday: the last day of a Monday week, the first of a Sunday one
    date(2026, 2, 10),  # February: "since March" means last March
    date(2024, 2, 29),  # a leap day
    date(2024, 12, 31),  # the last day of a year
    date(2025, 1, 1),  # the first day of a year
    date(2025, 3, 31),  # the last day of a quarter and of an April fiscal year
    date(2025, 4, 1),  # the first day of an April fiscal year
    date(2026, 6, 6),  # a Saturday
]
SOME = [TODAYS[i] for i in (0, 2, 3, 4, 6)]

WEEKDAYS = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"]
MONTHS = [
    "January", "February", "March", "April", "May", "June",
    "July", "August", "September", "October", "November", "December",
]


# ---- calendar arithmetic -------------------------------------------------------------------


def iso(d: date | None) -> str | None:
    return d.isoformat() if d else None


def day(d: date) -> tuple[date, date]:
    return d, d + ONE


def add_months(d: date, n: int) -> date:
    """The same day n months away, clipped to the end of a shorter month."""
    y, m = divmod(d.month - 1 + n, 12)
    y, m = d.year + y, m + 1
    for dd in (d.day, 30, 29, 28):
        try:
            return date(y, m, dd)
        except ValueError:
            continue
    raise AssertionError


def month_start(d: date) -> date:
    return d.replace(day=1)


def month(d: date, n: int = 0) -> tuple[date, date]:
    s = add_months(month_start(d), n)
    return s, add_months(s, 1)


def quarter(d: date, n: int = 0) -> tuple[date, date]:
    s = add_months(date(d.year, 3 * ((d.month - 1) // 3) + 1, 1), 3 * n)
    return s, add_months(s, 3)


def year(d: date, n: int = 0) -> tuple[date, date]:
    return date(d.year + n, 1, 1), date(d.year + n + 1, 1, 1)


def week(d: date, n: int = 0, starts: int = 0) -> tuple[date, date]:
    s = d - timedelta(days=(d.weekday() - starts) % 7) + timedelta(weeks=n)
    return s, s + timedelta(weeks=1)


def fiscal_year_of(d: date, sm: int) -> tuple[date, date]:
    y = d.year if d.month >= sm else d.year - 1
    s = date(y, sm, 1)
    return s, add_months(s, 12)


def fiscal_year_named(label: int, sm: int) -> tuple[date, date]:
    """FY<label> is named for the calendar year it ends in."""
    s = date(label - 1, sm, 1) if sm > 1 else date(label, 1, 1)
    return s, add_months(s, 12)


def since(start: date, t: date) -> list[tuple[date | None, date | None]]:
    """'since X' is open-ended, or -- the way a report reads it -- runs up to today."""
    return [(start, None), (start, t + ONE)]


def upto(start: date, t: date) -> list[tuple[date, date]]:
    """A period so far, with or without today -- but never an empty range: on the period's
    first day, "without today" would be nothing at all."""
    return [(start, t + ONE)] + ([(start, t)] if start < t else [])


# ---- the cases -----------------------------------------------------------------------------

CASES: list[dict] = []


def add(category, text, today, accept, note="", **settings):
    CASES.append(
        {
            "id": f"{category}-{len(CASES) + 1:03d}",
            "category": category,
            "text": text,
            "today": iso(today),
            "settings": {"week_starts": "monday", **settings},
            "accept": [[iso(s), iso(e)] for s, e in accept],
            "note": note,
        }
    )


def relative_days():
    for t in TODAYS:
        add("relative-day", "yesterday", t, [day(t - ONE)])
        add("relative-day", "today", t, [day(t)])
        add("relative-day", "tomorrow", t, [day(t + ONE)])
        add("relative-day", "the day before yesterday", t, [day(t - 2 * ONE)])
        add("relative-day", "the day after tomorrow", t, [day(t + 2 * ONE)])
    for t in SOME:
        add("relative-day", "3 days ago", t, [day(t - 3 * ONE)])
        add("relative-day", "in 3 days", t, [day(t + 3 * ONE)])
        add("relative-day", "10 days ago", t, [day(t - 10 * ONE)])


def weeks():
    for t in TODAYS:
        add("week", "this week", t, [week(t)], "Monday-start week")
        add("week", "last week", t, [week(t, -1)], "the whole previous week, not the last 7 days")
        add("week", "next week", t, [week(t, 1)])
    for t in (TODAYS[0], TODAYS[1], TODAYS[8]):
        add("week", "this week", t, [week(t, 0, 6)], "Sunday-start week", week_starts="sunday")
        add("week", "last week", t, [week(t, -1, 6)], "Sunday-start week", week_starts="sunday")


def periods():
    for t in SOME:
        for word, n in (("last", -1), ("this", 0), ("next", 1)):
            add("period", f"{word} month", t, [month(t, n)])
            add("period", f"{word} quarter", t, [quarter(t, n)], "calendar quarters")
            add("period", f"{word} year", t, [year(t, n)])


def rolling():
    for t in SOME:
        add("rolling", "last 7 days", t,
            [(t - 7 * ONE, t), (t - 6 * ONE, t + ONE)], "with or without today")
        add("rolling", "last 30 days", t,
            [(t - 30 * ONE, t), (t - 29 * ONE, t + ONE)], "with or without today")
        add("rolling", "next 7 days", t,
            [(t + ONE, t + 8 * ONE), (t, t + 7 * ONE)], "with or without today")
        for text, unit, n in (
            ("last 3 months", "month", 3),
            ("last 12 months", "month", 12),
            ("last 2 quarters", "quarter", 2),
            ("last 2 years", "year", 2),
        ):
            months = n * {"month": 1, "quarter": 3, "year": 12}[unit]
            whole = {"month": month, "quarter": quarter, "year": year}[unit]
            complete = (whole(t, -n)[0], whole(t)[0])
            back = add_months(t, -months)
            add("rolling", text, t,
                [complete, (whole(t, -(n - 1))[0], t + ONE),
                 (back, t), (back, t + ONE), (back + ONE, t + ONE)],
                "whole periods before this one, the current one so far and those before it, "
                "or rolling back from today")
        add("rolling", "2 weeks ago", t, [week(t, -2), day(t - 14 * ONE)], "the week or the day")
        add("rolling", "3 months ago", t, [month(t, -3), day(add_months(t, -3))],
            "the month or the day")


def weekdays():
    for t in TODAYS:
        for name in ("Friday", "Monday"):
            wd = WEEKDAYS.index(name)
            back = (t.weekday() - wd) % 7 or 7
            last = t - timedelta(days=back)
            ahead = (wd - t.weekday()) % 7 or 7
            upcoming = t + timedelta(days=ahead)
            in_next_week = week(t, 1)[0] + timedelta(days=wd)
            in_last_week = week(t, -1)[0] + timedelta(days=wd)
            add("weekday", f"last {name}", t, [day(last), day(in_last_week)],
                "the most recent one before today, or the one in last week")
            add("weekday", f"next {name}", t, [day(upcoming), day(in_next_week)],
                "the coming one, or the one in next week")
        this_fri = week(t)[0] + timedelta(days=4)
        if t.weekday() <= 4:
            add("weekday", "this Friday", t, [day(this_fri)], "Friday of the current week")
        else:
            add("weekday", "this Friday", t, [day(this_fri), day(this_fri + 7 * ONE)],
                "said at the weekend: the one just gone, or the coming one")


def explicit():
    fixed = [
        ("15 March 2024", day(date(2024, 3, 15))),
        ("March 15, 2024", day(date(2024, 3, 15))),
        ("2024-03-15", day(date(2024, 3, 15))),
        ("15/03/2024", day(date(2024, 3, 15))),
        ("03/15/2024", day(date(2024, 3, 15))),
        ("15th of March, 2024", day(date(2024, 3, 15))),
        ("Mar 15 '24", day(date(2024, 3, 15))),
        ("the 1st of January 2025", day(date(2025, 1, 1))),
        ("29 Feb 2024", day(date(2024, 2, 29))),
        ("February 29, 2028", day(date(2028, 2, 29))),
        ("31 Dec 1999", day(date(1999, 12, 31))),
        ("March 2024", month(date(2024, 3, 1))),
        ("Feb 2024", month(date(2024, 2, 1))),
        ("Feb 2025", month(date(2025, 2, 1))),
        ("2024", year(date(2024, 1, 1))),
        ("Q3 2024", quarter(date(2024, 7, 1))),
        ("Q1 2025", quarter(date(2025, 1, 1))),
        ("H1 2025", (date(2025, 1, 1), date(2025, 7, 1))),
        ("H2 2024", (date(2024, 7, 1), date(2025, 1, 1))),
        ("the first week of April 2024", (date(2024, 4, 1), date(2024, 4, 8))),
    ]
    t = date(2026, 12, 14)
    for text, rng in fixed:
        add("explicit", text, t, [rng])
    add("explicit", "week 10 of 2025", t,
        [week(date(2025, 3, 3)), (date(2025, 3, 5), date(2025, 3, 12))],
        "the ISO week, or the tenth seven days of the year")
    add("explicit", "week 1 of 2025", t,
        [week(date(2024, 12, 30)), (date(2025, 1, 1), date(2025, 1, 8))],
        "ISO week 1 starts in the previous December; or the first seven days")
    for text in ("29 Feb 2023", "31 April 2024", "30 February 2024"):
        add("explicit", text, t, [], "no such day")


def since_and_open():
    for t in TODAYS:
        march = date(t.year if t.month >= 3 else t.year - 1, 3, 1)
        add("open-ended", "since March", t, since(march, t),
            "the most recent March that has begun; open, or up to today")
    for t in (TODAYS[0], TODAYS[2], TODAYS[5]):
        dec = date(t.year if t.month >= 12 else t.year - 1, 12, 1)
        add("open-ended", "since December", t, since(dec, t), "open, or up to today")
    t = date(2026, 12, 14)
    for text, rng in (
        ("before 2024", (None, date(2024, 1, 1))),
        ("after March 2024", (date(2024, 4, 1), None)),
        ("up to March 2024", (None, date(2024, 4, 1))),
        ("from 1 April 2024 onwards", (date(2024, 4, 1), None)),
        ("until 30 June 2025", (None, date(2025, 7, 1))),
        ("prior to Q2 2025", (None, date(2025, 4, 1))),
        ("2015 and later", (date(2015, 1, 1), None)),
    ):
        add("open-ended", text, t, [rng])
    add("open-ended", "since 2020", t, since(date(2020, 1, 1), t), "open, or up to today")


def to_date():
    for t in (TODAYS[0], TODAYS[3], TODAYS[5], TODAYS[7]):
        for text, start in (
            ("YTD", year(t)[0]),
            ("MTD", month(t)[0]),
            ("QTD", quarter(t)[0]),
            ("year to date", year(t)[0]),
        ):
            add("to-date", text, t, upto(start, t), "with or without today")


def fiscal():
    for sm in (4, 7, 10):
        for t in (date(2025, 9, 4), date(2026, 2, 10), date(2025, 3, 31)):
            fy = fiscal_year_of(t, sm)
            add("fiscal", "this fiscal year", t, [fy],
                fiscal_year_starts=sm, fiscal_year_named_for="end")
            add("fiscal", "last fiscal year", t, [(add_months(fy[0], -12), fy[0])],
                fiscal_year_starts=sm, fiscal_year_named_for="end")
            add("fiscal", "fiscal YTD", t, upto(fy[0], t),
                "with or without today", fiscal_year_starts=sm,
                fiscal_year_named_for="end")
        t = date(2026, 12, 14)
        fy25 = fiscal_year_named(2025, sm)
        add("fiscal", "FY2025", t, [fy25], "named for the year it ends in",
            fiscal_year_starts=sm, fiscal_year_named_for="end")
        add("fiscal", "FY25", t, [fy25], "named for the year it ends in",
            fiscal_year_starts=sm, fiscal_year_named_for="end")
        add("fiscal", "Q1 FY2025", t, [(fy25[0], add_months(fy25[0], 3))],
            fiscal_year_starts=sm, fiscal_year_named_for="end")
        add("fiscal", "Q4 FY2025", t, [(add_months(fy25[0], 9), fy25[1])],
            fiscal_year_starts=sm, fiscal_year_named_for="end")
        add("fiscal", "H2 FY2026", t,
            [(add_months(fiscal_year_named(2026, sm)[0], 6), fiscal_year_named(2026, sm)[1])],
            fiscal_year_starts=sm, fiscal_year_named_for="end")


def spans():
    t = date(2026, 12, 14)
    for text, rng in (
        ("March to May 2024", (date(2024, 3, 1), date(2024, 6, 1))),
        ("Dec 2025 to Feb 2026", (date(2025, 12, 1), date(2026, 3, 1))),
        ("between 3 and 7 March 2024", (date(2024, 3, 3), date(2024, 3, 8))),
        ("from Q4 2024 to Q1 2025", (date(2024, 10, 1), date(2025, 4, 1))),
        ("2020-2022", (date(2020, 1, 1), date(2023, 1, 1))),
        ("1 Jan 2024 - 31 Mar 2024", (date(2024, 1, 1), date(2024, 4, 1))),
        ("Jan through June 2025", (date(2025, 1, 1), date(2025, 7, 1))),
        ("from 28 Feb to 1 Mar 2024", (date(2024, 2, 28), date(2024, 3, 2))),
        ("from 28 Feb to 1 Mar 2025", (date(2025, 2, 28), date(2025, 3, 2))),
        ("Q2-Q3 2025", (date(2025, 4, 1), date(2025, 10, 1))),
        ("H2 2024 to H1 2025", (date(2024, 7, 1), date(2025, 7, 1))),
        ("from 2019 to 2021", (date(2019, 1, 1), date(2022, 1, 1))),
    ):
        add("span", text, t, [rng])
    t = date(2026, 2, 10)
    add("span", "Nov to Jan", t,
        [(date(2025, 11, 1), date(2026, 2, 1)), (date(2026, 11, 1), date(2027, 2, 1))],
        "over New Year with no year written: the one just gone, or this year's November on")


def counted():
    for t in SOME:
        add("counted", "a week from today", t, [day(t + 7 * ONE)])
        add("counted", "2 weeks from tomorrow", t, [day(t + 15 * ONE)])
        add("counted", "a fortnight ago", t, [day(t - 14 * ONE)])
        add("counted", "a week ago today", t, [day(t - 7 * ONE)])


def other_forms():
    """Forms people write that a range-minded parser may not: times on a day, holidays,
    days of the month without a month, nth weekdays, other languages."""
    t = date(2026, 12, 14)
    for text, rng in (
        ("tomorrow at 5pm", day(t + ONE)),
        ("yesterday morning", day(t - ONE)),
        ("noon on 3 March 2025", day(date(2025, 3, 3))),
        ("15 March 2024 14:30", day(date(2024, 3, 15))),
        ("2024-03-15T09:00:00", day(date(2024, 3, 15))),
        ("Christmas 2026", day(date(2026, 12, 25))),
        ("New Year's Day 2025", day(date(2025, 1, 1))),
        ("the third Monday of January 2025", day(date(2025, 1, 20))),
        ("the last day of February 2024", day(date(2024, 2, 29))),
        ("the first Monday of next month", day(date(2027, 1, 4))),
        ("two Fridays ago", day(date(2026, 12, 4))),
        ("15 de marzo de 2024", day(date(2024, 3, 15))),
        ("15. März 2024", day(date(2024, 3, 15))),
        ("15 mars 2024", day(date(2024, 3, 15))),
        ("avant-hier", day(t - 2 * ONE)),
        ("pasado mañana", day(t + 2 * ONE)),
    ):
        add("other-forms", text, t, [rng])
    add("other-forms", "the 20th", t, [day(date(2026, 12, 20))],
        "this month's, read forward from the 14th")
    add("other-forms", "end of next month", t,
        [day(date(2027, 1, 31))], "the last day of the month")


def not_dates():
    t = date(2026, 12, 14)
    for text in (
        "version 2.0.1",
        "call 555-0123",
        "room 1204",
        "May I come in?",
        "the 4 of us",
        "order #2024 shipped",
        "1,000 units",
        "a 3-1 win",
        "page 12 of 40",
        "a 2-for-1 deal",
    ):
        add("not-a-date", text, t, [], "no date in the text")


for build in (relative_days, weeks, periods, rolling, weekdays, explicit, since_and_open,
              to_date, fiscal, spans, counted, other_forms, not_dates):
    build()


def main() -> None:
    out = HERE / "corpus.jsonl"
    with out.open("w", encoding="utf-8", newline="\n") as f:
        for case in CASES:
            f.write(json.dumps(case, ensure_ascii=False) + "\n")
    print(f"wrote {len(CASES)} cases to {out.name}")


if __name__ == "__main__":
    main()
