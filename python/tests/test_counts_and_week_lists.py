"""How many quarters is not which quarter, parts of a period named before them, and lists
that say "KW" or "weeks" once."""

from __future__ import annotations

from datetime import date

import pytest

from date_wrangler import WeekNumbering, WranglerConfig, diagnose, parse

TODAY = date(2026, 12, 29)


def read(text: str, config: WranglerConfig | None = None) -> list[tuple[str, str, float]]:
    matches = parse(text, today=TODAY, config=config or WranglerConfig())
    return [(str(m.start), str(m.end), m.confidence) for m in matches]


@pytest.mark.parametrize(
    "text",
    ["3 quarters", "sales fell 3 quarters in a row", "for 2 quarters", "3 qtrs", "2 halves",
     "the 3 quarters", "2 or 3 quarters", "first 3 quarters",
     "3 quarters 2024 vs 3 quarters 2025"],
)
def test_a_count_of_quarters_names_none_of_them(text):
    """REGRESSION: "3 quarters" was the third quarter."""
    matches, diagnostics = diagnose(text, today=TODAY)
    assert not matches
    assert "how many, not which" in diagnostics[0].reason


@pytest.mark.parametrize(
    "text",
    ["last year 3 quarters", "3 quarters last year", "3 quarters of last year",
     "3 quarters of 2025", "2 halves of 2025", "3 quarters of\n2025", "3quarters of 2025",
     "3\u00a0quarters of\u00a02025"],
)
def test_a_year_beside_a_count_of_quarters_is_flagged(text):
    """REGRESSION: "last year 3 quarters" was last year's Q3, at full confidence."""
    matches, diagnostics = diagnose(text, today=TODAY)
    assert [(m.start, m.end, m.confidence) for m in matches] == [
        (date(2025, 1, 1), date(2026, 1, 1), 0.5)
    ]
    assert any("but not" in d.reason for d in diagnostics)


def test_only_a_year_is_flagged_for_a_count_of_quarters():
    assert read("YTD through March 2 qtrs") == [("2026-01-01", "2026-04-01", 1.0)]


@pytest.mark.parametrize(
    "text",
    ["3rd quarter 2025", "third quarter 2025", "3 quarter 2025", "3 qtr 2025", "Q3 2025",
     "quarter 3 2025", "3Q 2025", "2025 3rd quarter", "last year 3rd quarter"],
)
def test_the_third_quarter_is_still_one(text):
    assert read(text) == [("2025-07-01", "2025-10-01", 1.0)]


@pytest.mark.parametrize(
    "text",
    ["1 and 2 quarters of 2025", "Q1 and 2 quarters of 2025", "1st and 2 quarters of 2025",
     "1st & 2 quarters 2025"],
)
def test_a_list_of_quarter_numbers_is_not_a_count(text):
    assert read(text)[-1] == ("2025-04-01", "2025-07-01", 1.0)


@pytest.mark.parametrize("text", ["3 quarters up to March 2025", "4 quarters through March 2025",
                                  "2 quarters until March 2025", "3 quarters of 2025 to date"])
def test_a_count_left_out_of_a_bound_is_flagged(text):
    assert [confidence for _, _, confidence in read(text)] == [0.5]


@pytest.mark.parametrize("text, same_as", [
    ("last year's first 3 quarters", "first 3 quarters of last year"),
    ("last year's first three quarters", "first 3 quarters of last year"),
    ("last year first 3 quarters", "first 3 quarters of last year"),
    ("first 3 quarters last year", "first 3 quarters of last year"),
    ("2025's first 3 quarters", "first 3 quarters of 2025"),
    ("2025 first 3 quarters", "first 3 quarters of 2025"),
    ("first 3 quarters 2025", "first 3 quarters of 2025"),
    ("the first 2 months 2025", "first 2 months of 2025"),
    ("FY25 first 3 quarters", "first 3 quarters of FY25"),
    ("first 3 quarters FY25", "first 3 quarters of FY25"),
    ("FY25's last 2 quarters", "last 2 quarters of FY25"),
    ("last year's last 2 quarters", "last 2 quarters of last year"),
    ("last year's last quarter", "last quarter of last year"),
    ("FY25's final quarter", "final quarter of FY25"),
    ("last year's last month", "last month of last year"),
    ("last year's first week", "first week of last year"),
    ("last month's first 3 days", "first 3 days of last month"),
    ("last month's last week", "last week of last month"),
    ("March 2025's first week", "first week of March 2025"),
    ("Q1 2025's last month", "last month of Q1 2025"),
    ("2020's first 3 months", "first 3 months of 2020"),
])  # fmt: skip
def test_a_period_named_before_its_part(text, same_as):
    """REGRESSION: "last year's first 3 quarters" was all of last year, at full confidence,
    and this year's Q3."""
    expected = read(same_as)
    assert len(expected) == 1
    assert read(text) == expected
    assert read(text, WranglerConfig(year_basis="fiscal")) == read(
        same_as, WranglerConfig(year_basis="fiscal")
    )


@pytest.mark.parametrize(
    "text",
    # On another line, a count from today, and a year that goes with the words before it.
    ["last year\nfirst 3 quarters", "last year last 2 quarters",
     "compared to last year first 3 quarters are up"],
)
def test_a_part_of_something_else_is_not_the_years(text):
    assert read(text)[0] == ("2025-01-01", "2026-01-01", 1.0)


@pytest.mark.parametrize(
    "text",
    ["last year's first week-end", "last year\u2019s last week-end", "last year's last month-end",
     "last year's last month end close", "FY25's last quarter-end", "last year's last day-rate",
     "last year's first week June"],
)
def test_a_part_that_goes_on_is_not_cut_short(text):
    """The first answer stays the year's: no week, month or quarter is picked out of it."""
    start, end, _ = read(text)[0]
    assert (date.fromisoformat(end) - date.fromisoformat(start)).days == 365


@pytest.mark.parametrize(
    "text",
    ["$2000 first 3 months free", "Rs 2000 first 3 months free", "room 2025 first 2 weeks",
     "The invoice total is 1999 first 3 months free", "Rent: 2000 first 6 months",
     "Pay only 1999 first 3 months.", "Rs.2000 first 3 months", "Flat 2012 first 3 months",
     "first 3 months 2000, then 2500", "Salary 2040 first 3 months, then 2500",
     "Version 2023 first 2 months by usage", "Office 2016 first 3 months"],
)
def test_a_price_is_no_year_to_take_months_of(text):
    assert read(text) == []


@pytest.mark.parametrize("text, first, second", [
    ("2025 first 3 quarters vs 2024 first 3 quarters", "2025-01-01", "2024-01-01"),
    ("this year first 3 quarters vs last year first 3 quarters", "2026-01-01", "2025-01-01"),
    ("this year first 3 quarters compared to last year first 3 quarters",
     "2026-01-01", "2025-01-01"),
])  # fmt: skip
def test_both_sides_of_a_comparison_are_parts(text, first, second):
    ends = {"2024-01-01": "2024-10-01", "2025-01-01": "2025-10-01", "2026-01-01": "2026-10-01"}
    assert read(text) == [(first, ends[first], 1.0), (second, ends[second], 1.0)]


def test_both_sides_of_a_comparison_are_quarters():
    """REGRESSION: "this year Q1 vs last year Q1" set a quarter against a whole year."""
    q1, last_q1 = ("2026-01-01", "2026-04-01", 1.0), ("2025-01-01", "2025-04-01", 1.0)
    assert read("this year Q1 vs last year Q1") == [q1, last_q1]
    assert read("this year Q1 compared to last year Q1") == [q1, last_q1]
    assert read("this year Q1 vs last year Q1 (audited)") == [q1, last_q1]
    assert read("this year Q1 vs last year Q1 sales") == [q1, last_q1]
    assert read("this year Q1 sales were better than last year Q1 sales") == [q1, last_q1]
    assert read("Q1 this year vs last year Q1 results") == [q1, last_q1]
    assert read("from last year Q1 to this year Q1") == [("2025-01-01", "2026-04-01", 1.0)]
    assert read("compared to last year Q1 is up")[0] == ("2025-01-01", "2026-01-01", 1.0)
    assert read("the last year Q1")[0] == ("2025-01-01", "2026-01-01", 1.0)


@pytest.mark.parametrize(
    "text",
    ["compared to last year Q1 is up", "compared to last year Q1 showed growth",
     "Compared with last year Q1 saw a 5% lift", "Versus last year Q1 did well.",
     "Compared to last year Q1 operating margin was up", "Unlike last year Q1 starts slowly"],
)
def test_the_quarter_a_sentence_goes_on_about_is_this_years(text):
    assert read(text) == [("2025-01-01", "2026-01-01", 1.0), ("2026-01-01", "2026-04-01", 0.7)]


@pytest.mark.parametrize(
    "text", ["May's last week at the company", "April's last week before her wedding"]
)
def test_the_last_week_of_somebody_is_last_week(text):
    assert read(text) == read("last week")


@pytest.mark.parametrize(
    "text",
    ["May's first day at school", "April's first week on the job", "June\u2019s first week",
     "June's first 3 months at the company", "March's first 3 months"],
)
def test_the_first_days_of_somebody_are_no_date(text):
    assert read(text) == []


@pytest.mark.parametrize("text", ["weeks 10 and 12 (2027)", "weeks 10 and 12: 2027"])
def test_weeks_beside_a_year_not_joined_to_them_are_not_this_years(text):
    assert read(text) == []


def test_somebody_called_may_has_no_months():
    assert read("May's last month here") == read("last month")


def test_a_part_counted_in_what_follows_is_that_ones():
    assert read("last year's first 3 days of June") == [("2025-06-01", "2025-06-04", 1.0)]


WEEK_10, WEEK_11, WEEK_12 = (
    ("2027-03-08", "2027-03-15", 1.0),
    ("2027-03-15", "2027-03-22", 1.0),
    ("2027-03-22", "2027-03-29", 1.0),
)


@pytest.mark.parametrize(
    "text",
    ["KW 10 and 12 of 2027", "KW10 and 12 2027", "CW 10 & 12 of 2027", "KW 10 or 12 of 2027",
     "calendar week 10 and 12 of 2027", "calendar weeks 10 and 12 of 2027",
     "weeks 10 and 12 2027", "weeks 10 and 12 of 2027", "week 10 and 12 of 2027",
     "KW 10 and 12 next year", "weeks 10 and 12 of next year", "KW 10 and 12/2027",
     "KW 10 and 12, 2027"],
)
def test_weeks_listed_with_the_word_said_once(text):
    """REGRESSION: "KW 10 and 12 of 2027" was this year's week 10 and all of 2027."""
    assert read(text) == [WEEK_10, WEEK_12]


def test_three_weeks_listed():
    assert read("KW 10, 11 and 12 of 2027") == [WEEK_10, WEEK_11, WEEK_12]
    assert read("calendar weeks 10, 11, and 12 2027") == [WEEK_10, WEEK_11, WEEK_12]


@pytest.mark.parametrize("text", ["KW 10 and 12", "weeks 10 and 12", "week 10 and 12",
                                  "weeks 10 and 12 were slow", "sales in KW 10 and 12."])
def test_weeks_listed_with_no_year(text):
    assert read(text) == [("2026-03-02", "2026-03-09", 0.7), ("2026-03-16", "2026-03-23", 0.7)]


@pytest.mark.parametrize(
    "text", ["KW 10 and 12 people", "week 10 and 12 people", "KW 10 and 60 of them",
             "in KW 10, 12 of the team left", "week 10 and 12 days later",
             "week 10 and 12 by the team", "week 10 and 12 to go", "week 10 and 2 costs rose",
             "KW 10 and 12 in the north region"],
)
def test_a_number_that_counts_is_not_a_week(text):
    assert ("2026-03-16", "2026-03-23", 0.7) not in read(text)
    assert read(text)[0] == ("2026-03-02", "2026-03-09", 0.7)


@pytest.mark.parametrize(
    "text", ["weeks 2 and 3 - March 2027", "weeks 2 and 3 (March 2027)",
             "weeks 2, 3 and 4 for March 2027"],
)
def test_weeks_that_may_be_a_months_are_not_the_years(text):
    assert read(text) == [("2027-03-01", "2027-04-01", 1.0)]


def test_every_week_listed_is_read():
    assert read("KW 10 and 11 and 12 of 2027") == [WEEK_10, WEEK_11, WEEK_12]


def test_a_time_and_a_year_on_the_next_line_are_not_the_lists():
    assert read("KW 10 and 12:30") == [("2026-03-02", "2026-03-09", 0.7)]
    assert read("weeks 10 and 12\n2027")[:2] == read("weeks 10 and 12")


def test_a_day_after_a_week_is_a_day():
    assert read("KW 10 and 12 March 2027") == [WEEK_10, ("2027-03-12", "2027-03-13", 1.0)]


def test_weeks_with_between_are_a_span():
    span = [("2027-03-08", "2027-03-29", 1.0)]
    assert read("between KW 10 and 12 of 2027") == span
    assert read("between weeks 10 and 12 of 2027") == span


def test_listed_weeks_are_numbered_as_the_setting_says():
    """KW is an ISO week on either setting; "week" follows it."""
    us = WranglerConfig(week_starts_on=6, week_numbering=WeekNumbering.JANUARY_1)
    assert read("KW 10 and 12 of 2027", us) == [WEEK_10, WEEK_12]
    assert read("weeks 10 and 12 of 2027", us) == read("week 10 of 2027", us) + read(
        "week 12 of 2027", us
    )
