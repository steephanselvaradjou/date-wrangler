"""A count from a named day lands on one day: "a week from today", "2 weeks from tomorrow".

"2 weeks ago" names no day to count from, and is read as that week. Once a day is named --
today, tomorrow, yesterday, a weekday -- the count is from that day and the answer is the
day it lands on, the way a deadline or a follow-up is set. REGRESSION: "a week from today"
was the whole week after this one, "2 weeks from tomorrow" was tomorrow, "a week ago today"
was all of last week with today as a second answer, and "a fortnight ago" was a week.
"""

from __future__ import annotations

from datetime import date, timedelta

import pytest

from date_wrangler import parse

TODAY = date(2026, 12, 14)  # a Monday


def only(text: str) -> tuple[date | None, date | None]:
    matches = parse(text, today=TODAY)
    assert len(matches) == 1, f"{text!r}: {[m.text for m in matches]}"
    assert matches[0].text == text, f"{text!r} read only {matches[0].text!r}"
    r = matches[0].range
    return r.start, r.end


def one_day(d: date) -> tuple[date, date]:
    return d, d + timedelta(days=1)


@pytest.mark.parametrize(
    "text,day",
    [
        # From today.
        ("a week from today", date(2026, 12, 21)),
        ("2 weeks from today", date(2026, 12, 28)),
        ("10 days from today", date(2026, 12, 24)),
        ("3 months from today", date(2027, 3, 14)),
        ("one year from today", date(2027, 12, 14)),
        ("a fortnight from today", date(2026, 12, 28)),
        # From tomorrow and yesterday.
        ("2 weeks from tomorrow", date(2026, 12, 29)),
        ("a week from tomorrow", date(2026, 12, 22)),
        ("3 days from yesterday", date(2026, 12, 16)),
        ("2 weeks after tomorrow", date(2026, 12, 29)),
        ("two weeks before tomorrow", date(2026, 12, 1)),
        ("3 days before today", date(2026, 12, 11)),
        # Back from today and yesterday.
        ("a week ago today", date(2026, 12, 7)),
        ("2 weeks ago today", date(2026, 11, 30)),
        ("a week ago yesterday", date(2026, 12, 6)),
        ("a year ago today", date(2025, 12, 14)),
        ("a month ago today", date(2026, 11, 14)),
        # From a weekday: the Friday "Friday" means, then on.
        ("a week from Friday", date(2026, 12, 25)),
        ("two weeks from next Monday", date(2027, 1, 4)),
        # A fortnight is fourteen days, not a week of the calendar.
        ("a fortnight ago", date(2026, 11, 30)),
        ("in a fortnight", date(2026, 12, 28)),
        ("2 fortnights ago", date(2026, 11, 16)),
        # "1 month" is also the first fiscal month, and "1 quarter" Q1; not before "from".
        ("1 month from today", date(2027, 1, 14)),
        ("1 quarter from today", date(2027, 3, 14)),
        ("1 month from tomorrow", date(2027, 1, 15)),
        ("1 month from Friday", date(2027, 1, 18)),
        ("1 month from 15 March 2025", date(2025, 4, 15)),
    ],
)
def test_a_count_from_a_named_day_is_the_day_it_lands_on(text, day):
    assert only(text) == one_day(day)


def test_a_month_on_from_the_31st_clips_to_the_shorter_month():
    matches = parse("a month from today", today=date(2027, 1, 31))
    assert [(m.range.start, m.range.end) for m in matches] == [one_day(date(2027, 2, 28))]


@pytest.mark.parametrize(
    "text,start,end",
    [
        # No day named: still the period, as before.
        ("2 weeks ago", date(2026, 11, 30), date(2026, 12, 7)),
        ("in 2 weeks", date(2026, 12, 28), date(2027, 1, 4)),
        ("2 weeks from now", date(2026, 12, 28), date(2027, 1, 4)),
        ("3 months ago", date(2026, 9, 1), date(2026, 10, 1)),
        ("in 3 months", date(2027, 3, 1), date(2027, 4, 1)),
        ("3 days ago", date(2026, 12, 11), date(2026, 12, 12)),
        # A count from a written date was already right.
        ("2 weeks from 15 March 2025", date(2025, 3, 29), date(2025, 3, 30)),
        ("3 days before 15 March 2025", date(2025, 3, 12), date(2025, 3, 13)),
    ],
)
def test_a_count_with_no_day_named_is_unchanged(text, start, end):
    assert only(text) == (start, end)
