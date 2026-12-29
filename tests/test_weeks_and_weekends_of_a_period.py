"""A week beside the month it is in, a weekend of a period, a quarter of a half, and a
month beside a date with its year."""

from __future__ import annotations

from datetime import date

import pytest

from date_wrangler import WranglerConfig, diagnose, parse, substitute

TODAY = date(2026, 12, 29)


def read(text: str) -> list[tuple[str, str, float]]:
    return [(str(m.start), str(m.end), m.confidence) for m in parse(text, today=TODAY)]


@pytest.mark.parametrize(
    "text",
    ["March 2027, week 2", "March 2027 week 2", "March 2027: week 2", "March 2027 - week 2",
     "Mar 2027 wk 2", "week 2, March 2027", "week 2 March 2027", "March 2027 (week 2)"],
)
def test_a_week_beside_a_month_is_the_months(text):
    """REGRESSION: "March 2027, week 2" was the second week of January, at 1.0."""
    assert read(text) == read("week 2 of March 2027") == [("2027-03-08", "2027-03-15", 1.0)]


def test_a_month_with_no_year_is_a_guess():
    assert read("March, week 2") == [("2026-03-08", "2026-03-15", 0.7)]
    assert read("March week 2 sales") == [("2026-03-08", "2026-03-15", 0.7)]


@pytest.mark.parametrize(
    "text", ["March 2027 weeks 2 and 3", "March 2027, week 2 and week 3", "March 2027 week 2 and 3",
             "weeks 2 and 3, March 2027"],
)
def test_weeks_listed_beside_a_month_are_each_the_months(text):
    assert read(text) == [("2027-03-08", "2027-03-15", 1.0), ("2027-03-15", "2027-03-22", 1.0)]


def test_a_run_of_weeks_beside_a_month_is_the_months():
    assert read("March 2027, weeks 2-3") == [("2027-03-08", "2027-03-22", 1.0)]
    assert read("March 2027 weeks 2 to 4") == [("2027-03-08", "2027-03-29", 1.0)]


@pytest.mark.parametrize("text, first", [
    ("week 2, March 8", ("2026-01-05", "2026-01-12", 0.7)),
    ("in week 2 March sales fell", ("2026-01-05", "2026-01-12", 0.7)),
    ("calendar week 2, March 2027", ("2026-01-05", "2026-01-12", 0.7)),
    ("ISO-week 2, March 2027", ("2026-01-05", "2026-01-12", 0.7)),
    ("ISO week 2, March 2027", ("2026-01-05", "2026-01-12", 0.7)),
    ("March 2027, week 10", ("2027-03-01", "2027-04-01", 1.0)),
    ("March 15, week 2", ("2026-03-15", "2026-03-16", 0.7)),
])  # fmt: skip
def test_a_week_that_is_not_the_months_is_not_taken_for_it(text, first):
    assert read(text)[0] == first


def test_a_run_of_weeks_that_goes_back_is_refused():
    matches, diagnostics = diagnose("March 2027, weeks 4-2", today=TODAY)
    assert not matches
    assert "4 is not before 2" in diagnostics[0].reason


@pytest.mark.parametrize("text, start, end, confidence", [
    ("the first weekend of March", "2026-03-07", "2026-03-09", 0.7),
    ("last weekend of March 2027", "2027-03-27", "2027-03-29", 1.0),
    ("the 2nd weekend in June 2026", "2026-06-13", "2026-06-15", 1.0),
    ("last weekend of February 2026", "2026-02-28", "2026-03-02", 1.0),
    ("first weekend of next month", "2027-01-02", "2027-01-04", 1.0),
    ("last year's first weekend", "2025-01-04", "2025-01-06", 1.0),
    ("last month's last weekend", "2026-11-28", "2026-11-30", 1.0),
])  # fmt: skip
def test_a_weekend_of_a_period(text, start, end, confidence):
    """REGRESSION: each was the weekend nearest today, beside the whole period."""
    assert read(text) == [(start, end, confidence)]


@pytest.mark.parametrize(
    "text", ["the first and last weekend of March 2027", "the 1st and 4th weekends of March 2027"],
)
def test_weekends_listed_are_each_read(text):
    assert read(text) == [("2027-03-06", "2027-03-08", 1.0), ("2027-03-27", "2027-03-29", 1.0)]


@pytest.mark.parametrize(
    "text",
    ["2nd-last weekend of March 2027", "the second to last weekend of March 2027",
     "the next to last weekend of March 2027", "penultimate weekend of March 2027"],
)
def test_a_weekend_counted_from_the_end(text):
    """REGRESSION, before release: "2nd-last weekend of the month" ran for sixteen days."""
    assert read(text) == [("2027-03-20", "2027-03-22", 1.0)]


@pytest.mark.parametrize("text, start", [
    ("first weekend of Mar-27", "2027-03-06"),
    ("first week of Jun-25", "2025-06-01"),
    ("first Monday of Jun-25", "2025-06-02"),
])  # fmt: skip
def test_a_year_joined_to_the_month_by_a_dash_is_kept(text, start):
    """REGRESSION: "first week of Jun-25" was this June's."""
    assert [(s, c) for s, _, c in read(text)] == [(start, 1.0)]


def test_a_half_with_a_two_digit_year_is_not_read_without_it():
    assert read("first quarter of H2-25")[0][2] == 0.5
    assert read("last quarter of H1-25") == []


@pytest.mark.parametrize("text, span", [
    ("January to March 2027, week 2", ("2027-01-01", "2027-04-01", 1.0)),
    ("Jan 2027 - Mar 2027 (week 2)", ("2027-01-01", "2027-04-01", 1.0)),
    ("between January and March, week 5", ("2026-01-01", "2026-04-01", 0.7)),
    ("January to March 2027, weeks 2 and 3", ("2027-01-01", "2027-04-01", 1.0)),
])  # fmt: skip
def test_a_week_after_a_span_does_not_cut_it_short(text, span):
    assert read(text)[0] == span


def test_a_span_from_week_to_week():
    assert read("Feb 2027 week 1 to March 2027 week 3") == [("2027-02-01", "2027-03-22", 1.0)]
    assert read("between Feb week 1 and March week 3") == [("2026-02-01", "2026-03-22", 0.7)]


def test_the_brackets_around_a_week_go_together():
    text = "June 2026 (wk 4) review"
    assert parse(text, today=TODAY)[0].text == "June 2026 (wk 4)"
    assert "(" not in substitute(text, today=TODAY)
    assert ")" not in substitute(text, today=TODAY)
    assert read("June (wk 4 review)") == read("wk 4")


def test_the_weeks_of_one_line_are_the_same_months():
    first, second = ("2027-03-01", "2027-03-08", 1.0), ("2027-03-08", "2027-03-15", 1.0)
    assert read("March 2027: week 1 - design, week 2 - build") == [first, second]
    assert read("March 2027: week 1 design\nweek 2 build")[1] == read("week 2")[0]
    assert read("March 2027 week 1 and KW 3")[1] == read("KW 3 2027")[0]
    assert read("March week 1, then Q3 and week 2")[-1] == read("week 2")[0]


def test_other_weekends_are_as_they_were():
    assert read("last weekend") == [("2026-12-26", "2026-12-28", 1.0)]
    assert read("fifth weekend of February 2026") == []  # it has four Saturdays
    assert read("the tenth weekend of 2027") == []
    assert read("May's last weekend at home") == read("last weekend")


@pytest.mark.parametrize("text, quarter", [
    ("the first quarter of H1 2025", "Q1 2025"),
    ("second quarter of H1 2025", "Q2 2025"),
    ("last quarter of H2 2025", "Q4 2025"),
    ("H2 2025's first quarter", "Q3 2025"),
    ("first quarter of H2 FY25", "Q3 FY25"),
    ("first quarter of H2-2025", "Q3 2025"),
    ("the last quarter of H1", "Q2"),
])  # fmt: skip
def test_a_quarter_of_a_half(text, quarter):
    """REGRESSION: "first quarter of H2" was Q1."""
    assert read(text) == read(quarter)


def test_a_half_has_no_third_quarter():
    assert read("third quarter of H1 2025")[0][2] == 0.5


@pytest.mark.parametrize("text, start, end", [
    ("The year ran January to December 2025.", "2025-01-01", "2026-01-01"),
    ("January to March 2027 was good", "2027-01-01", "2027-04-01"),
    ("Contract term: May to July 2027.", "2027-05-01", "2027-08-01"),
    ("Jan - Mar 2027.", "2027-01-01", "2027-04-01"),
    ("January to 15 March 2027 was wet", "2027-01-01", "2027-03-16"),
    ("January to Q3 2027 was good", "2027-01-01", "2027-10-01"),
    ("Nov 2026 to January was cold", "2026-11-01", "2027-02-01"),
    ("january to march 2027 was good", "2027-01-01", "2027-04-01"),
])  # fmt: skip
def test_a_month_joined_to_a_written_year_needs_no_other_cue(text, start, end):
    """REGRESSION: "The year ran January to December 2025." was December 2025, at 1.0."""
    assert read(text) == [(start, end, 1.0)]


@pytest.mark.parametrize("text, starts", [
    ("January and March 2027 were good", ["2027-01-01", "2027-03-01"]),
    ("January, February and March 2027 were good", ["2027-01-01", "2027-02-01", "2027-03-01"]),
    ("January vs March 2027.", ["2027-01-01", "2027-03-01"]),
    ("April and May 2027 were good", ["2027-04-01", "2027-05-01"]),
])  # fmt: skip
def test_months_listed_before_a_written_year_are_all_read(text, starts):
    assert [start for start, _, _ in read(text)] == starts


@pytest.mark.parametrize(
    "text",
    ["We met April and March 2027 was cold", "Ask June, March 2027 was cold",
     "Dr. June to March 2027.", "we may - march 2027", "a may-december romance in March 2027"],
)
def test_a_name_or_a_verb_before_a_written_year_is_not_a_month(text):
    assert read(text) == [("2027-03-01", "2027-04-01", 1.0)]


def test_strict_mode_keeps_a_month_whose_year_is_written_beside_it():
    """REGRESSION: strictly, "Jan to Mar 2024" was March 2024."""
    strict = WranglerConfig(strictness="strict")

    def starts(text: str) -> list[str]:
        return [str(m.start) for m in parse(text, today=TODAY, config=strict)]

    assert starts("Jan to Mar 2024") == ["2024-01-01"]
    assert starts("Jan, Feb and Mar 2024") == ["2024-01-01", "2024-02-01", "2024-03-01"]
    assert starts("March vs March 2024") == ["2024-03-01"]  # the first one's year is a guess
    assert starts("January to March") == []


def _starts(text: str) -> list[tuple[str, float]]:
    return [(str(m.start), m.confidence) for m in parse(text, today=TODAY)]


def test_a_day_or_a_time_after_the_month_is_not_its_year():
    """Only digits joined to the month are its year: "Jun-25", not "March 31"."""
    assert _starts("the last week of March 31") == [("2026-03-25", 0.7)]
    assert _starts("the last day of April 30") == [("2026-04-30", 0.7)]
    assert _starts("the first Monday of March 15:00") == [("2026-03-02", 0.7)]
    assert _starts("the first week of June 25, 2027")[0] == ("2026-06-01", 0.7)
    assert _starts("the first week of June-25, 2027")[0] == ("2026-06-01", 0.7)
    assert _starts("the first week of Jun-25") == [("2025-06-01", 1.0)]
    assert _starts("the first week of Jun25") == [("2025-06-01", 1.0)]


def test_a_later_week_with_a_year_or_a_kind_of_its_own_is_not_the_months():
    def second(text: str) -> str:
        return _starts(f"March 2027, week 2 and {text}")[1][0]

    assert second("week 3") == "2027-03-15"
    assert second("fiscal week 3") == _starts("fiscal week 3")[0][0]
    assert second("ISO week 3") == "2026-01-12"
    assert second("wk 3 FY26") == _starts("week 3 of FY26")[0][0]
    assert second("week 3 last year") == "2025-01-13"
    assert _starts("March 2027: week 1 - design, week 2 - build") == [
        ("2027-03-01", 1.0),
        ("2027-03-08", 1.0),
    ]
    # Never week 5 with week 6 left out.
    assert len(parse("March 2027, weeks 5 and 6", today=TODAY)) == 3


def test_a_month_and_week_take_the_year_counted_from_this_one():
    assert _starts("March week 2 last year") == [("2025-03-08", 1.0)]
    assert _starts("March weeks 2 and 3 last year") == [("2025-03-08", 1.0), ("2025-03-15", 1.0)]


def test_may_and_march_as_verbs_are_not_the_month_of_a_week():
    assert [m.text for m in parse("You may week 1 only", today=TODAY)] == ["week 1"]
    assert [m.text for m in parse("They march week 2", today=TODAY)] == ["week 2"]
    assert _starts("sales march week 2") == [("2026-03-08", 0.7)]


def test_a_first_name_before_a_month_that_is_also_a_name():
    assert _starts("Theresa May and June 2027") == [("2027-06-01", 1.0)]
    assert _starts("Both April and May 2027 were good") == [
        ("2027-04-01", 1.0),
        ("2027-05-01", 1.0),
    ]
