"""A span that names no year and runs backwards in the year in progress is the latest one
begun, on either basis.

REGRESSION: its end moved on a year instead, so "between 15 March and 20 April" on an
April fiscal year, asked in December 2026, was the spring of 2027: dates still to come, for
a question about records.
"""

from __future__ import annotations

from datetime import date

import pytest

from date_wrangler import FiscalCalendar, WranglerConfig, diagnose, parse

FISCAL = WranglerConfig(fiscal=FiscalCalendar(4), year_basis="fiscal")
CALENDAR = WranglerConfig()
DEC, JUN, JAN = date(2026, 12, 26), date(2026, 6, 18), date(2027, 1, 20)


def span(text: str, today: date, config: WranglerConfig) -> tuple[str, str, float]:
    (m,) = parse(text, today=today, config=config)
    return str(m.start), str(m.end), m.confidence


@pytest.mark.parametrize(
    ("text", "today", "config", "start", "end"),
    [
        ("between 15 March and 20 April", DEC, FISCAL, "2026-03-15", "2026-04-21"),
        ("from 15 March to 20 April", DEC, FISCAL, "2026-03-15", "2026-04-21"),
        ("March to April", DEC, FISCAL, "2026-03-01", "2026-05-01"),
        ("Q4 to Q1", DEC, FISCAL, "2026-01-01", "2026-07-01"),
        ("H2 to H1", JUN, FISCAL, "2025-10-01", "2026-10-01"),
        ("November to January", JUN, CALENDAR, "2025-11-01", "2026-02-01"),
        ("15 November to 20 January", JUN, CALENDAR, "2025-11-15", "2026-01-21"),
        ("Q4 to Q1", JUN, CALENDAR, "2025-10-01", "2026-04-01"),
        ("week 50 to week 2", JUN, CALENDAR, "2025-12-08", "2026-01-12"),
        # Asked while it runs, before its last month: still the one that has begun.
        ("November to February", JAN, CALENDAR, "2026-11-01", "2027-03-01"),
    ],
)
def test_it_is_the_latest_one_begun(text, today, config, start, end):
    assert span(text, today, config) == (start, end, 0.7)


@pytest.mark.parametrize(
    ("today", "start"),
    [
        (date(2026, 10, 31), "2025-11-01"),
        (date(2026, 11, 1), "2026-11-01"),  # it begins today
        (date(2026, 12, 31), "2026-11-01"),
        (date(2027, 1, 1), "2026-11-01"),
    ],
)
def test_it_moves_on_the_day_it_begins(today, start):
    assert span("November to January", today, CALENDAR)[0] == start


@pytest.mark.parametrize(
    ("text", "today", "config", "start", "end"),
    [
        # In order in the year in progress: that year's, begun or not.
        ("March to May", JAN, CALENDAR, "2027-03-01", "2027-06-01"),
        ("January to March", DEC, FISCAL, "2027-01-01", "2027-04-01"),
        # A year on either end decides the other.
        ("15 March 2026 to 20 April", DEC, FISCAL, "2026-03-15", "2026-04-21"),
        ("November to January 2028", JUN, CALENDAR, "2027-11-01", "2028-02-01"),
        ("November 2024 to January", JUN, CALENDAR, "2024-11-01", "2025-02-01"),
        ("November to January next year", JUN, CALENDAR, "2026-11-01", "2027-02-01"),
        # An end counted from today has its own rule.
        ("15 November to last month", JUN, CALENDAR, "2025-11-15", "2026-06-01"),
        ("November to today", JUN, CALENDAR, "2025-11-01", "2026-06-19"),
    ],
)
def test_every_other_span_is_as_it_was(text, today, config, start, end):
    assert span(text, today, config)[:2] == (start, end)


@pytest.mark.parametrize(
    ("text", "today", "config", "start", "end"),
    [
        ("Monday 16 November to 10 January", JUN, CALENDAR, "2026-11-16", "2027-01-11"),
        ("Thursday 31 December to January", JUN, CALENDAR, "2026-12-31", "2027-02-01"),
        ("10 November to Tuesday 5 January", JUN, CALENDAR, "2026-11-10", "2027-01-06"),
        ("Monday 15 March to 20 April", DEC, FISCAL, "2027-03-15", "2027-04-21"),
        # The weekday of the one already begun leaves it there.
        ("Sunday 16 November to 10 January", JUN, CALENDAR, "2025-11-16", "2026-01-11"),
        ("10 November to Monday 5 January", JUN, CALENDAR, "2025-11-10", "2026-01-06"),
    ],
)
def test_a_weekday_says_which_year(text, today, config, start, end):
    """REGRESSION, before it was released: the 16 November a year back is a Sunday."""
    assert span(text, today, config) == (start, end, 0.7)


def test_the_middle_of_a_chain_goes_back_with_it():
    assert span("November to December to January", JUN, CALENDAR) == (
        "2025-11-01", "2026-02-01", 0.7
    )  # fmt: skip
    assert span("Nov to Jan to Feb", JUN, CALENDAR)[:2] == ("2025-11-01", "2026-03-01")


def test_one_with_no_such_day_a_year_back_is_refused_not_moved():
    found, diags = diagnose("30 February to 10 January", today=JUN)
    assert all(m.start != date(2025, 2, 28) for m in found)
    assert diags


def test_a_leap_day_a_year_back_does_not_become_another_day():
    """29 February 2024 has begun, and 29 February 2023 is no day: the end moves on."""
    text, today = "29 February to 10 January", date(2024, 1, 20)
    assert span(text, today, CALENDAR)[:2] == ("2024-02-29", "2025-01-11")
