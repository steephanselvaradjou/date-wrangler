"""Words beside a period that make it another one: "more than 30 days ago", "last month but
one", "2 days before the launch", "everything but March".

Each of these was read without them, most at full confidence. They are read whole where the
words are certain, and otherwise the reading is flagged at 0.5, or refused with a reason.
"""

from __future__ import annotations

from datetime import date

import pytest

from date_wrangler import DateMatch, WranglerConfig, diagnose, parse, substitute

TODAY = date(2025, 6, 18)  # a Wednesday


def _show(found: list[DateMatch]) -> str:
    return "; ".join(f"{m.range.start or ''}..{m.range.end or ''}" for m in found)


def _read(text: str, today: date = TODAY) -> str:
    found = parse(text, today=today)
    assert all(text[slice(*m.span)] == m.text for m in found)
    assert all(m.confidence > 0.5 for m in found), text
    return _show(found)


def _flagged(text: str) -> DateMatch:
    (found,), notes = diagnose(text, today=TODAY)
    assert found.confidence == 0.5, text
    assert notes, text
    return found


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        ("weekend before last", "2025-06-07..2025-06-09"),
        ("sales for the weekend before last", "2025-06-07..2025-06-09"),
        ("the weekend before last was quiet", "2025-06-07..2025-06-09"),
        ("weekend after next", "2025-07-05..2025-07-07"),
        ("on the Friday before last", "2025-06-06..2025-06-07"),
        ("the Friday after next", "2025-06-27..2025-06-28"),
        ("last month but one", "2025-04-01..2025-05-01"),
        ("sales last month but one by region", "2025-04-01..2025-05-01"),
        ("last week but one vs last week", "2025-06-02..2025-06-09; 2025-06-09..2025-06-16"),
        ("last quarter but two", "2024-07-01..2024-10-01"),
        ("next week but one", "2025-06-30..2025-07-07"),
        ("last Friday but one", "2025-06-06..2025-06-07"),
        ("last weekend but one", "2025-06-07..2025-06-09"),
        ("the next to last month", "2025-04-01..2025-05-01"),
        ("next-to-last month", "2025-04-01..2025-05-01"),
        ("next to last month", "2025-04-01..2025-05-01"),
        ("sales for next to last month", "2025-04-01..2025-05-01"),
        # Beside last month; and the one is an order.
        ("put it next to last month", "2025-05-01..2025-06-01"),
        ("we shipped all last week but one order is late", "2025-06-09..2025-06-16"),
    ],
)
def test_the_one_before_the_last(text: str, dates: str) -> None:
    assert _read(text) == dates


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        ("more than 30 days ago", "..2025-05-19"),
        ("orders placed more than 30 days ago", "..2025-05-19"),
        ("at least 30 days ago", "..2025-05-20"),
        ("no less than 30 days ago", "..2025-05-20"),
        ("less than 30 days ago", "2025-05-20.."),
        ("fewer than 30 days ago", "2025-05-20.."),
        ("at most 30 days ago", "2025-05-19.."),
        ("no more than 30 days ago", "2025-05-19.."),
        ("over 30 days ago", "..2025-05-19"),
        ("placed just over 30 days ago", "..2025-05-19"),
        ("just under 30 days ago", "2025-05-20.."),
        # Measured to the day, not to the edge of the month or the year.
        ("more than 3 months ago", "..2025-03-18"),
        ("more than a year ago", "..2024-06-18"),
        ("customers who joined more than a year ago", "..2024-06-18"),
        ("at least a fortnight ago", "..2025-06-05"),
        # What is compared with the period, not a bound on it.
        ("sales are 10% more than a year ago", "2024-01-01..2025-01-01"),
        ("sold 50 fewer than 2 years ago", "2023-01-01..2024-01-01"),
        ("costs are lower than a year ago", "2024-01-01..2025-01-01"),
        # The "over" is the verb's.
        ("she took over 2 years ago", "2023-01-01..2024-01-01"),
        ("it was handed over 3 weeks ago", "2025-05-26..2025-06-02"),
        ("nearly 3 months ago", "2025-03-01..2025-04-01"),
    ],
)
def test_more_or_less_than_so_long_ago(text: str, dates: str) -> None:
    assert _read(text) == dates


@pytest.mark.parametrize(
    "text",
    [
        # More than then, or longer ago?
        "we sold more than a year ago",
        "sales were more than a year ago",
        "spread over 3 months ago",
        "more than 2 weeks from now",
        "more than 3 days before 15 March 2025",
        "at least 3 days after 15 March 2025",
        "more than 5 business days ago",
    ],
)
def test_a_limit_that_may_mean_something_else_is_flagged(text: str) -> None:
    _flagged(text)


def test_the_last_day_of_a_month_is_not_lost_going_back() -> None:
    assert _show(parse("more than a month ago", today=date(2025, 3, 30))) == "..2025-02-28"
    assert _show(parse("less than a month ago", today=date(2025, 3, 30))) == "2025-03-01.."
    assert _read("1 month before 30 March 2025") == "2025-02-28..2025-03-01"


@pytest.mark.parametrize(
    "text",
    [
        "2 days before Christmas",
        "2 days before the launch",
        "3 weeks after the launch",
        "2 weeks after we launched",
        "3 days later than the launch",
        "10 days prior to the event",
        "3 days ahead of the deadline",
        "3 business days after the launch",
        "a year after the merger",
        "30 days after delivery",
        "2 weeks after 9/11",
    ],
)
def test_a_count_from_something_unread_is_refused(text: str) -> None:
    found, notes = diagnose(text, today=TODAY)
    assert found == []
    assert "counts from" in notes[0].reason
    assert text[slice(*notes[0].span)] == notes[0].text


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        ("6 months before", "2024-12-01..2025-01-01"),
        ("3 months before, sales were better", "2025-03-01..2025-04-01"),
        ("sales 3 months before and now", "2025-03-01..2025-04-01"),
        ("3 months later the price rose", "2025-09-01..2025-10-01"),
        ("3 months before\nSales", "2025-03-01..2025-04-01"),
        ("3 days before 15 March 2025", "2025-03-12..2025-03-13"),
        ("Q1 2024 vs 3 months before", "2024-01-01..2024-04-01; 2023-10-01..2024-01-01"),
    ],
)
def test_a_count_from_today_or_a_date_stands(text: str, dates: str) -> None:
    assert _read(text) == dates


def test_a_period_a_count_moves_is_flagged() -> None:
    assert _show([_flagged("3 weeks after last month")]) == "2025-05-01..2025-06-01"
    _flagged("5 business days from March 2026")
    _flagged("5 weekdays after 3 March 2025")


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        ("5 business days from March 3", "2025-03-10..2025-03-11"),
        ("5 business days after March 3", "2025-03-10..2025-03-11"),
        ("3 working days following 14 March 2025", "2025-03-19..2025-03-20"),
        ("5 working days from Friday", "2025-06-27..2025-06-28"),
        ("14 March 2025 + 3 business days", "2025-03-19..2025-03-20"),
        ("5 business days from now", "2025-06-25..2025-06-26"),
    ],
)
def test_business_days_counted_from_a_day(text: str, dates: str) -> None:
    assert _read(text) == dates


def test_business_days_from_a_day_keep_the_holidays() -> None:
    cfg = WranglerConfig(holidays=frozenset({date(2025, 3, 5)}))
    (found,) = parse("5 business days from March 3", today=TODAY, config=cfg)
    assert found.range.start == date(2025, 3, 11)


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        ("H1 and 2 of 2024", "2024-01-01..2024-07-01; 2024-07-01..2025-01-01"),
        ("H1 and 2 of FY25", "2024-04-01..2024-10-01; 2024-10-01..2025-04-01"),
        ("H1 and 2 FY25", "2024-04-01..2024-10-01; 2024-10-01..2025-04-01"),
        ("H1, 2 of FY25", "2024-04-01..2024-10-01; 2024-10-01..2025-04-01"),
        ("Q2, 3 of FY25", "2024-07-01..2024-10-01; 2024-10-01..2025-01-01"),
        ("Q2, 3 of 2024 by region", "2024-04-01..2024-07-01; 2024-07-01..2024-10-01"),
        ("FY25 Q2 and 3", "2024-07-01..2024-10-01; 2024-10-01..2025-01-01"),
        ("2025 Q2, 3 and 4",
         "2025-04-01..2025-07-01; 2025-07-01..2025-10-01; 2025-10-01..2026-01-01"),
        ("FY25 H1 and 2", "2024-04-01..2024-10-01; 2024-10-01..2025-04-01"),
        ("2025 week 2 and 3", "2025-01-06..2025-01-13; 2025-01-13..2025-01-20"),
        # The number counts something.
        ("2025 Q2 and 3 people", "2025-04-01..2025-07-01"),
        ("2025 week 2 and 3 people", "2025-01-06..2025-01-13"),
        # Days are still days.
        ("day 3 of FY25", "2024-04-03..2024-04-04"),
        ("15 of March 2024", "2024-03-15..2024-03-16"),
        ("1 of next month", "2025-07-01..2025-07-02"),
    ],
)
def test_the_letter_said_once(text: str, dates: str) -> None:
    assert _read(text) == dates


@pytest.mark.parametrize("text", ["In Q2, 3 of 2024's hires left", "In Q2, 3 of 2024 hires left"])
def test_a_number_of_a_year_is_not_its_day(text: str) -> None:
    """REGRESSION: "3 of 2024" was the 3rd of January."""
    assert date(2024, 1, 3) not in [m.range.start for m in parse(text, today=TODAY)]


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        ("everything but March 2026", "2026-03-01..2026-04-01"),
        ("sales excluding March 2026", "2026-03-01..2026-04-01"),
        ("every month except for March 2026", "2026-03-01..2026-04-01"),
        ("last month except Monday", "2025-05-01..2025-06-01"),
        ("last month excluding weekends", "2025-05-01..2025-06-01"),
        ("last month (excluding bank holidays)", "2025-05-01..2025-06-01"),
        ("all of 2025 except December", "2025-01-01..2026-01-01"),
        ("2026 excluding March", "2026-01-01..2027-01-01"),
    ],
)
def test_a_period_left_out_is_flagged(text: str, dates: str) -> None:
    assert _show([_flagged(text)]) == dates
    assert substitute(text, today=TODAY) == text


def test_what_is_left_out_of_a_year_is_of_that_year() -> None:
    """REGRESSION: "2026 except Q1" was this year's Q1, the 2026 dropped."""
    found = parse("2026 except Q1", today=TODAY)
    assert _show(found) == "2026-01-01..2027-01-01; 2026-01-01..2026-04-01"
    assert [m.confidence for m in found] == [0.5, 0.5]


@pytest.mark.parametrize(
    "text",
    [
        "2024 except Q1 and Q2",
        "sales excluding March 2024 and April 2024",
        "Mondays in March 2024, April 2024 and May 2024",
    ],
)
def test_the_whole_list_is_left_out(text: str) -> None:
    found = parse(text, today=TODAY)
    assert {m.confidence for m in found} == {0.5}
    assert {m.range.start.year for m in found if m.range.start} == {2024}


@pytest.mark.parametrize(
    "text",
    [
        "sales in 2025 excluding VAT",
        "last month excluding returns",
        "nothing but March 2026",
        "up in March 2025 but not until June 2025",
    ],
)
def test_leaving_out_something_else_changes_no_period(text: str) -> None:
    assert parse(text, today=TODAY)
    _read(text)


@pytest.mark.parametrize(
    "text",
    [
        "weekdays in March 2026",
        "Mondays in March 2026",
        "the Mondays of March 2026",
        "every Monday in March 2026",
        "each weekday in March 2026",
        "business days in March 2026",
        "weekdays last week",
        "March 2026 on weekdays",
        "last month's Mondays",
    ],
)
def test_some_of_its_days_is_flagged(text: str) -> None:
    _flagged(text)


@pytest.mark.parametrize(
    "text",
    [
        "every day in March 2024",
        "sales for each month of 2024",
        "how many business days in March 2026",
        "the number of Mondays in March 2026",
        "it took 5 business days in March 2026",
        "Monday in March 2026",
    ],
)
def test_all_of_its_days_is_not(text: str) -> None:
    assert parse(text, today=TODAY)
    _read(text)


@pytest.mark.parametrize(
    "text",
    [
        "the weekend before the launch",
        "the weekend after Easter",
        "the weekend of the wedding",
        "last week but one of the term",
        "within 2 weeks after the launch",
        "the last 2 weeks before the launch",
    ],
)
def test_a_period_named_from_something_unread_is_flagged(text: str) -> None:
    _flagged(text)


@pytest.mark.parametrize(
    "text",
    ["weekend before last week", "the Monday before 15 March 2025", "the Monday after 1 May 2025"],
)
def test_a_day_before_a_date_is_no_bound(text: str) -> None:
    assert {m.confidence for m in parse(text, today=TODAY)} == {0.5}


@pytest.mark.parametrize(
    "text", ["this weekend after lunch", "call me on Monday after lunch", "closed at the weekend"]
)
def test_a_weekend_or_weekday_alone_stands(text: str) -> None:
    assert parse(text, today=TODAY)
    _read(text)


# ---------------------------------------------------------------------------
# The same words, meaning something else
# ---------------------------------------------------------------------------

TWO_YEARS_AGO = "2023-01-01..2024-01-01"
LAST_WEEK = "2025-06-09..2025-06-16"


@pytest.mark.parametrize(
    "text",
    [
        "revenue is $5k more than 2 years ago",
        "revenue is 5 million more than 2 years ago",
        "sales are way more than 2 years ago",
        "costs are significantly less than 2 years ago",
        "margin is 25bps more than 2 years ago",
    ],
)
def test_a_figure_compared_with_a_period_puts_no_bound_on_it(text: str) -> None:
    assert _read(text) == TWO_YEARS_AGO


@pytest.mark.parametrize(
    "text",
    ["sales are ten fewer than 2 years ago", "we hired more than 2 years ago",
     "revenue is 10 dollars more than 2 years ago", "we are just over 2 years ago levels"],
)  # fmt: skip
def test_a_figure_that_may_be_compared_is_flagged(text: str) -> None:
    assert _show([_flagged(text)]) == TWO_YEARS_AGO


def test_never_more_than_is_not_more_than() -> None:
    assert _show([_flagged("never more than 30 days ago")]) == "2025-05-19..2025-05-20"


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        ("last week but one or two came in", LAST_WEEK),
        ("everyone was in last week but one by one they fell ill", LAST_WEEK),
        ("busy last month but two or three clients left", "2025-05-01..2025-06-01"),
        ("last year but one to watch is Acme", "2024-01-01..2025-01-01"),
        ("last weekend but one or two were late", "2025-06-14..2025-06-16"),
        ("we got through last week but one, next steps tomorrow",
         "..2025-06-16; 2025-06-19..2025-06-20"),
        ("last month but one and last month", "2025-04-01..2025-05-01; 2025-05-01..2025-06-01"),
        ("last month but one to last month", "2025-04-01..2025-06-01"),
    ],
)
def test_but_one_that_counts_something_else(text: str, dates: str) -> None:
    assert _read(text) == dates


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        ("everyone came in last week but one, Sam, was sick", LAST_WEEK),
        ("we closed every ticket last week but one.", "2025-06-02..2025-06-09"),
        ("last month but one was quiet", "2025-05-01..2025-06-01"),
        # Counted in weeks and in years: the length would be lost.
        ("last fortnight but one", "2025-06-02..2025-06-16"),
        ("last decade but one", "2015-01-01..2025-01-01"),
        ("last FY but one", "2024-04-01..2025-04-01"),
        ("previous month but one", "2025-05-01..2025-06-01"),
        ("the month before last but one", "2025-04-01..2025-05-01"),
    ],
)
def test_but_one_that_may_be_the_period_is_flagged(text: str, dates: str) -> None:
    assert _show([_flagged(text)]) == dates


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        ("within 5 business days from 3 March", "2025-03-10..2025-03-11"),
        ("5 to 7 business days from 3 March", "2025-03-12..2025-03-13"),
        ("5-7 business days from 3 March", "2025-03-12..2025-03-13"),
        ("the 5 business days from 3 March", "2025-03-10..2025-03-11"),
        ("2 to 3 weeks from 1 April", "2025-04-22..2025-04-23"),
        ("the 2 weeks from 1 April", "2025-04-15..2025-04-16"),
        ("2 to 3 weeks ago", "2025-05-26..2025-06-02"),
        ("2 - 3 weeks ago", "2025-05-26..2025-06-02"),
        ("twenty-five days ago", "2025-06-13..2025-06-14"),
        ("the 3 days before 1 April", "2025-03-29..2025-03-30"),
        ("5 or 6 days ago", "2025-06-12..2025-06-13"),
    ],
)
def test_a_stretch_read_as_its_last_day_is_flagged(text: str, dates: str) -> None:
    assert _show([_flagged(text)]) == dates


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        ("5 business days from 3 March to 10 March", "2025-03-03..2025-03-11"),
        ("sales for 3 months ago", "2025-03-01..2025-04-01"),
        ("Invoice 77 - 2 weeks ago", "2025-06-02..2025-06-09"),
        ("he is 45 and 2 years ago he moved", TWO_YEARS_AGO),
        ("last 30 days before today", "2025-05-19..2025-06-18; ..2025-06-18"),
        ("remind me for 2 weeks from now", "2025-06-30..2025-07-07"),
        ("2 weeks ago and 3 weeks ago", "2025-06-02..2025-06-09; 2025-05-26..2025-06-02"),
    ],
)
def test_a_count_that_is_no_stretch_stands(text: str, dates: str) -> None:
    assert _read(text) == dates


def test_a_window_counted_from_a_date_is_flagged() -> None:
    """REGRESSION: "within 2 weeks" was counted from today, at full confidence."""
    found = parse("within 2 weeks from 1 April", today=TODAY)
    assert [m.confidence for m in found] == [0.5, 0.5]


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        ("In Q3, 5 of 2024 stores closed", "2024-07-01..2024-10-01"),
        ("H2, 3 of 2024 cohort churned", "2024-07-01..2025-01-01"),
        ("In Q2, 3 of FY25 hires left", "2024-07-01..2024-10-01"),
        ("In March, 3 of 2024 hires left", "2024-03-01..2024-04-01"),
        # Which intake, and not when.
        ("In Q1, 2 of the 2024 intake resigned", "2025-01-01..2025-04-01"),
    ],
)
def test_a_period_beside_some_of_a_year_is_of_that_year(text: str, dates: str) -> None:
    assert _show(parse(text, today=TODAY)[:1]) == dates


@pytest.mark.parametrize(
    "lead", ["day ", "Day  ", "days ", "day-", "Day: ", "day #", "day number ", "day no. "]
)
def test_a_day_of_a_year_is_that_day(lead: str) -> None:
    assert _read(f"{lead}3 of 2024") == "2024-01-03..2024-01-04"
    assert _read(f"{lead}3 of FY25") == "2024-04-03..2024-04-04"


@pytest.mark.parametrize(
    "text",
    [
        "Excluding March 2025, April 2025 was our best month",
        "Excluding March 2025, April 2025 beat every forecast",
        "Apart from March 2025, April 2025 was fine",
        "Excluding March 2025, and April 2025 was great",
        "Closed on Mondays in March 2025, April 2025 was normal",
    ],
)
def test_the_clause_after_the_comma_is_not_left_out(text: str) -> None:
    march, april = parse(text, today=TODAY)
    assert (march.confidence, april.confidence) == (0.5, 1.0)


@pytest.mark.parametrize(
    "text",
    [
        "Excluding March 2025, April 2025, May 2025 and June 2025, sales rose",
        "Sales: excluding March 2025, April 2025, May 2025.",
        "Excluding March 2025, April 2025, sales rose",
    ],
)
def test_a_list_left_out_at_the_start_is_left_out_whole(text: str) -> None:
    assert {m.confidence for m in parse(text, today=TODAY)} == {0.5}


@pytest.mark.parametrize(
    "text", ["call ext 2045 except holidays", "we have 2050 excluding the 3rd party"]
)
def test_a_count_with_something_left_out_is_no_year(text: str) -> None:
    assert parse(text, today=TODAY) == []


@pytest.mark.parametrize("lead", ["we got", "Total:"])
def test_what_is_left_out_of_a_count_is_not_of_that_year(lead: str) -> None:
    assert _show([_flagged(f"{lead} 2000 except in March")]) == "2025-03-01..2025-04-01"


@pytest.mark.parametrize(
    "text",
    [
        "we were outside in March 2025",
        "March 2025 excluding 1st-line support",
        "March 2025 excluding 3rd-party sales",
        "it took five business days in March 2025",
        "total working days for March 2025",
    ],
)
def test_words_that_take_no_days_away(text: str) -> None:
    assert _read(text) == "2025-03-01..2025-04-01"
