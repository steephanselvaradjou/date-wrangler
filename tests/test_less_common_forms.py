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
