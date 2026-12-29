"""Which week is week 1, for a week with a number: ``week_numbering``.

ISO by default: Monday to Sunday, and week 1 has the year's first Thursday. Under
``january_1``, as in the US and Excel, week 1 is the week that holds 1 January, and weeks
start on ``week_starts_on``. Text that says ISO is ISO either way.
"""

from __future__ import annotations

from datetime import date, timedelta

import pytest

from date_wrangler import WeekNumbering, WranglerConfig, describe, diagnose, parse

TODAY = date(2026, 12, 26)
US = WranglerConfig(week_starts_on=6, week_numbering=WeekNumbering.JANUARY_1)
MONDAY = WranglerConfig(week_numbering=WeekNumbering.JANUARY_1)
ISO = WranglerConfig(week_starts_on=6)


def starts(text: str, config: WranglerConfig, today: date = TODAY) -> list[date]:
    found = parse(text, today=today, config=config)
    return [m.start for m in found]


@pytest.mark.parametrize(
    ("text", "us", "monday", "iso"),
    [
        ("week 10 of 2026", (2026, 3, 1), (2026, 3, 2), (2026, 3, 2)),
        ("week 10 of 2027", (2027, 2, 28), (2027, 3, 1), (2027, 3, 8)),
        ("2027 week 10", (2027, 2, 28), (2027, 3, 1), (2027, 3, 8)),
        ("week no. 10, 2027", (2027, 2, 28), (2027, 3, 1), (2027, 3, 8)),
        ("week 10 of next year", (2027, 2, 28), (2027, 3, 1), (2027, 3, 8)),
        ("week 1 of 2027", (2026, 12, 27), (2026, 12, 28), (2027, 1, 4)),
        ("in W10", (2026, 3, 1), (2026, 3, 2), (2026, 3, 2)),
    ],
)
def test_the_setting_numbers_a_week(text, us, monday, iso):
    assert starts(text, US) == [date(*us)]
    assert starts(text, MONDAY) == [date(*monday)]
    assert starts(text, ISO) == [date(*iso)]


@pytest.mark.parametrize(
    "text",
    ["2027-W10", "2027W10", "CW10 2027", "KW 10 2027", "ISO week 10 of 2027", "KW 10 of 2027",
     "in KW 10 of 2027"],
)
def test_text_that_says_iso_is_iso_on_every_setting(text):
    assert starts(text, US) == starts(text, MONDAY) == starts(text, ISO) == [date(2027, 3, 8)]


def test_lists_and_spans_of_weeks_follow_it():
    assert starts("weeks 10 and 12 of 2027", US) == [date(2027, 2, 28), date(2027, 3, 14)]
    (span,) = parse("weeks 10 to 12 of 2027", today=TODAY, config=US)
    assert (span.start, span.end) == (date(2027, 2, 28), date(2027, 3, 21))
    (span,) = parse("ISO weeks 10 to 12 of 2027", today=TODAY, config=US)
    assert (span.start, span.end) == (date(2027, 3, 8), date(2027, 3, 29))


def test_a_span_opened_by_kw_is_iso():
    (span,) = parse("KW 10-12 2027", today=TODAY, config=US)
    assert (span.start, span.end) == (date(2027, 3, 8), date(2027, 3, 29))


@pytest.mark.parametrize(
    "text",
    ["ISO 8601 week 10", "ISO-week 10", "in week 10 (ISO)", "week 10 ISO", "week 10 of 2026 (ISO)"],
)
def test_iso_is_said_in_more_than_one_way(text):
    assert starts(text, US) == [date(2026, 3, 2)]


def test_the_name_of_a_standard_does_not_say_how_weeks_are_numbered():
    assert starts("in week 10 ISO 27001 audit", US) == [date(2026, 3, 1)]


@pytest.mark.parametrize(
    "text",
    ["2026-W10 to W12", "ISO week 10 to week 12", "2026-W10 and W11", "2026-W10, W11 and W12",
     "2026-W10 vs W12", "W10 to 2026-W12"],
)  # fmt: skip
def test_one_week_that_says_iso_says_it_for_those_joined_to_it(text):
    """REGRESSION: "2026-W10 and W11" overlapped, the W11 counted from 1 January."""
    found = [(m.start, m.end) for m in parse(text, today=TODAY, config=US)]
    assert found == [(m.start, m.end) for m in parse(text, today=TODAY, config=ISO)]


def test_weeks_counted_in_a_period_do_not_follow_it():
    for text in ("week 3 of FY25", "week 3 of January", "fiscal week 3", "the last week of 2026"):
        assert parse(text, today=TODAY, config=US) == parse(text, today=TODAY, config=ISO), text


@pytest.mark.parametrize("first", range(7))
def test_week_1_holds_1_january_and_the_weeks_leave_no_day_out(first):
    """Every year a week can open on: the weeks run on from each other, seven days each,
    until the one that holds the next 1 January."""
    config = WranglerConfig(week_starts_on=first, week_numbering=WeekNumbering.JANUARY_1)
    for year in range(2018, 2030):
        (one,) = parse(f"week 1 of {year}", today=TODAY, config=config)
        assert one.start <= date(year, 1, 1) < one.end
        assert one.start.weekday() == first
        begins, week = one.start, 1
        while begins <= date(year, 12, 31):
            assert starts(f"week {week} of {year}", config) == [begins]
            begins, week = begins + timedelta(days=7), week + 1
        assert week in (54, 55)  # the first week the year does not have
        found, diags = diagnose(f"week {week} of {year}", today=TODAY, config=config)
        assert not found and diags


def test_a_54th_week_in_the_years_that_have_one():
    """31 December 2028, a Sunday, opens one. Excel numbers it 54 too."""
    last = (date(2028, 12, 31), date(2029, 1, 7))
    for text in ("week 54 of 2028", "2028 week 54", "W54 2028"):
        assert [(m.start, m.end) for m in parse(text, today=TODAY, config=US)] == [last], text
        assert parse(text, today=TODAY, config=ISO) == [], text
    (span,) = parse("weeks 52 to 54 of 2028", today=TODAY, config=US)
    assert (span.start, span.end) == (date(2028, 12, 17), last[1])
    assert starts("weeks 53 and 54 of 2028", US) == [date(2028, 12, 24), last[0]]
    assert parse("week 54 of FY25", today=TODAY, config=US) == []


def test_a_week_with_no_year_is_this_years():
    assert starts("in week 1", US, date(2026, 6, 1)) == [date(2025, 12, 28)]
    (m,) = parse("week 10", today=date(2026, 6, 1), config=US)
    assert (m.start, m.confidence) == (date(2026, 3, 1), 0.7)


def test_describe_says_how_weeks_are_numbered():
    assert "are ISO weeks" in describe(ISO, today=TODAY)
    assert "numbered from the one that holds 1 January" in describe(US, today=TODAY)
