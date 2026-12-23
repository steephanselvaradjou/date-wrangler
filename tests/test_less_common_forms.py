"""Forms the rest of the suite never reached, each with the answer it has to give.

Each group below is a branch of the parser or resolver that no other test ran: a period
moved back by a count beside it, a fiscal label that names two years, a labelled quarter
with its year after it, "CY" as the year a part is taken from, "last June" asked in June,
a weekday that a month does not have five of, and a year to date that ends at a month.
"""

from __future__ import annotations

from datetime import date

import pytest

from date_wrangler import Basis, WranglerConfig, diagnose, parse

TODAY = date(2025, 6, 15)  # a Sunday; the default fiscal year starts in April


def ranges(text: str, config: WranglerConfig | None = None) -> list[tuple[str, date, date]]:
    kwargs = {} if config is None else {"config": config}
    return [(m.text, m.start, m.end) for m in parse(text, today=TODAY, **kwargs)]  # type: ignore[misc]


def only(text: str, config: WranglerConfig | None = None) -> tuple[date, date]:
    found = ranges(text, config)
    assert len(found) == 1, f"{text!r}: {found}"
    assert found[0][0] == text, f"{text!r} read only {found[0][0]!r}"
    return found[0][1], found[0][2]


# A count "earlier" or "before" beside a period moves that period back, so the second
# answer is the same kind of period: three months before March is December.
@pytest.mark.parametrize(
    "text,second",
    [
        (
            "March 2025, three months earlier",
            ("three months earlier", date(2024, 12, 1), date(2025, 1, 1)),
        ),
        (
            "Q1 2025 and 2 quarters earlier",
            ("2 quarters earlier", date(2024, 7, 1), date(2024, 10, 1)),
        ),
        ("Q1 2025, two weeks before", ("two weeks before", date(2024, 12, 18), date(2025, 3, 18))),
    ],
)
def test_a_count_earlier_moves_the_period_beside_it(text, second):
    found = ranges(text)
    assert len(found) == 2, found
    assert found[1] == second


# A fiscal label whose second year does not follow its first is not one fiscal year.
# Nothing is read, and the diagnostic says what to write instead.
@pytest.mark.parametrize("text", ["FY2024-26 Q3", "Q3 FY2023-25"])
def test_a_fiscal_label_over_two_years_is_refused_with_a_reason(text):
    assert ranges(text) == []
    _, diags = diagnose(text, today=TODAY)
    assert any("is not one fiscal year" in d.reason for d in diags), diags


# A quarter or half with its basis written first and its year after it: the year is the
# fiscal label, named for the year the fiscal year ends in.
@pytest.mark.parametrize(
    "text,start,end",
    [
        ("fiscal Q3 2024", date(2023, 10, 1), date(2024, 1, 1)),
        ("fiscal Q3 FY24", date(2023, 10, 1), date(2024, 1, 1)),
        ("fiscal H1 2024", date(2023, 4, 1), date(2023, 10, 1)),
        ("calendar Q1 2025", date(2025, 1, 1), date(2025, 4, 1)),
    ],
)
def test_a_labelled_period_takes_the_year_after_it(text, start, end):
    assert only(text) == (start, end)


# "CY" is the calendar year, the same as writing it out.
@pytest.mark.parametrize(
    "short,long",
    [
        ("end of the CY", "end of this calendar year"),
        ("first day of the CY", "first day of this calendar year"),
        ("end of last CY", "end of last calendar year"),
        ("start of the calendar year", "start of this calendar year"),
    ],
)
def test_cy_as_a_target_is_the_calendar_year(short, long):
    assert only(short) == only(long)


def test_cy_stays_calendar_when_bare_periods_are_fiscal():
    fiscal = WranglerConfig(bare_period_basis=Basis.FISCAL)
    assert only("end of the CY", fiscal) == (date(2025, 9, 1), date(2026, 1, 1))
    assert only("first day of the CY", fiscal) == (date(2025, 1, 1), date(2025, 1, 2))
    # The unlabelled year follows the setting; "CY" does not.
    assert only("end of the year", fiscal) == (date(2025, 12, 1), date(2026, 4, 1))


# "last June" asked in June is a year back: the latest June before this month. A month
# earlier in the year is this year's.
@pytest.mark.parametrize(
    "text,start,end",
    [
        ("last June", date(2024, 6, 1), date(2024, 7, 1)),
        ("last December", date(2024, 12, 1), date(2025, 1, 1)),
        ("last May", date(2025, 5, 1), date(2025, 6, 1)),
    ],
)
def test_last_month_counts_back_from_this_month(text, start, end):
    assert only(text) == (start, end)


# February 2025 has four Mondays and June 2025 four Fridays. A fifth is refused, and the
# reason names the ordinal and the month.
@pytest.mark.parametrize(
    "text,reason",
    [
        ("5th Monday of February 2025", "there is no 5th Monday in 2025-02-01..2025-03-01"),
        ("the 5th Friday of June 2025", "there is no 5th Friday in 2025-06-01..2025-07-01"),
    ],
)
def test_a_weekday_a_month_does_not_have_is_refused(text, reason):
    assert ranges(text) == []
    _, diags = diagnose(text, today=TODAY)
    assert [d.reason for d in diags] == [reason]


# A year to date that ends at a month with no year: the latest such month that is over.
# In June, "YTD March" is this year's; "YTD September" is last year's.
@pytest.mark.parametrize(
    "text,start,end",
    [
        ("YTD March", date(2025, 1, 1), date(2025, 4, 1)),
        ("March YTD", date(2025, 1, 1), date(2025, 4, 1)),
        ("year to date March", date(2025, 1, 1), date(2025, 4, 1)),
        ("YTD through March", date(2025, 1, 1), date(2025, 4, 1)),
        ("YTD September", date(2024, 1, 1), date(2024, 10, 1)),
        ("fiscal YTD March", date(2024, 4, 1), date(2025, 4, 1)),
    ],
)
def test_a_year_to_date_ending_at_a_month_is_the_latest_one_over(text, start, end):
    assert only(text) == (start, end)


# "YTD to September" is the same year to date, and so is one that ends at a day or a
# quarter. REGRESSION: asked in June, it ran to the end of a September still to come, and
# "fiscal YTD to March" was the whole of the fiscal year in progress.
@pytest.mark.parametrize(
    "text,start,end",
    [
        ("YTD to March", date(2025, 1, 1), date(2025, 4, 1)),
        ("YTD to June", date(2025, 1, 1), date(2025, 7, 1)),
        ("YTD to September", date(2024, 1, 1), date(2024, 10, 1)),
        ("YTD to the end of September", date(2024, 1, 1), date(2024, 10, 1)),
        ("YTD to 15 September", date(2024, 1, 1), date(2024, 9, 16)),
        ("YTD to 29 February", date(2024, 1, 1), date(2024, 3, 1)),
        ("YTD to Q3", date(2024, 1, 1), date(2024, 10, 1)),
        ("YTD to March 2024", date(2024, 1, 1), date(2024, 4, 1)),
        ("fiscal YTD to March", date(2024, 4, 1), date(2025, 4, 1)),
        ("fiscal YTD to May", date(2025, 4, 1), date(2025, 6, 1)),
        ("FYTD to March", date(2024, 4, 1), date(2025, 4, 1)),
    ],
)
def test_a_year_to_date_to_an_end_stops_at_the_latest_one_begun(text, start, end):
    assert only(text) == (start, end)


@pytest.mark.parametrize("lead", ["YTD", "fiscal YTD"])
@pytest.mark.parametrize("month", ["January", "March", "April", "June", "July", "December"])
@pytest.mark.parametrize("basis", list(Basis))
def test_ytd_to_a_month_is_ytd_through_it(lead, month, basis):
    config = WranglerConfig(bare_period_basis=basis)
    assert only(f"{lead} to {month}", config) == only(f"{lead} through {month}", config)


# What "to" means elsewhere is untouched: a day after the month belongs to it, and
# "compare A to B" is two periods.
def test_ytd_to_keeps_the_day_and_the_comparison():
    assert only("YTD to March 15") == (date(2025, 1, 1), date(2025, 3, 16))
    assert only("YTD to today") == (date(2025, 1, 1), date(2025, 6, 16))
    assert [t for t, _, _ in ranges("compare YTD to March")] == ["YTD", "March"]


# A year that was written is kept, even one still to come, and a year not yet begun has no
# year to date, so these stay plain spans from the start of this year.
@pytest.mark.parametrize(
    "text,end",
    [
        ("YTD to September this year", date(2025, 10, 1)),
        ("YTD to March next year", date(2026, 4, 1)),
        ("YTD to March 2027", date(2027, 4, 1)),
        ("YTD to 2027-03-15", date(2027, 3, 16)),
        ("YTD to Monday 15 September", date(2025, 9, 16)),  # a Monday in 2025, not in 2024
    ],
)
def test_a_year_to_date_keeps_the_year_its_end_was_given(text, end):
    assert only(text) == (date(2025, 1, 1), end)


def test_a_year_to_date_to_the_start_of_the_calendar_does_not_raise():
    fiscal = WranglerConfig(bare_period_basis=Basis.FISCAL)
    assert [t for t, _, _ in ranges("YTD to March 0001", fiscal)] == ["YTD", "March 0001"]
    assert parse("YTD to March", today=date(1, 6, 1), config=fiscal)


# A week number belongs to the ISO year, and 31 December 2025 is in week 1 of 2026: the
# latest week 40 is still 2025's, whichever basis the years are on.
@pytest.mark.parametrize("today", [date(2025, 12, 31), date(2025, 11, 1)])
@pytest.mark.parametrize("basis", list(Basis))
def test_a_year_to_date_to_a_week_takes_the_latest_one_begun(today, basis):
    config = WranglerConfig(bare_period_basis=basis)
    (match,) = parse("YTD to week 40", today=today, config=config)
    start = date(2025, 1, 1) if basis is Basis.CALENDAR else date(2025, 4, 1)
    assert (match.start, match.end) == (start, date(2025, 10, 6))


# The same year decides a span that has to move one end. REGRESSION: a fiscal label, or the
# calendar year on 31 December, was taken for the ISO year, and the span was a year out.
@pytest.mark.parametrize(
    "text,today,basis,start,end",
    [
        ("week 50 to week 2", TODAY, Basis.FISCAL, date(2025, 12, 8), date(2026, 1, 12)),
        ("week 40 to today", TODAY, Basis.FISCAL, date(2024, 9, 30), date(2025, 6, 16)),
        (
            "week 40 to today",
            date(2025, 12, 31),
            Basis.CALENDAR,
            date(2025, 9, 29),
            date(2026, 1, 1),
        ),
    ],
)
def test_a_span_ending_at_a_week_is_not_a_year_out(text, today, basis, start, end):
    (match,) = parse(text, today=today, config=WranglerConfig(bare_period_basis=basis))
    assert (match.start, match.end) == (start, end)
