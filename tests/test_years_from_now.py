"""A year counted from this one -- "last year", "two years ago" -- belongs to the period
beside it, and to the rest of the list or span it is written with, as "2025" does.

REGRESSION: "January and March last year" was this January and last March, "Q1 to Q3 last
year" this year's, and "last year's Q1" all of last year, at full confidence.
"""

from __future__ import annotations

from datetime import date

import pytest

from date_wrangler import FiscalCalendar, WranglerConfig, parse

TODAY = date(2026, 6, 18)
FISCAL = WranglerConfig(fiscal=FiscalCalendar(4), year_basis="fiscal")
CALENDAR = WranglerConfig()

#: Read exactly as the same words with 2025 written: the same days, at the same confidence.
AS_WRITTEN = [
    "January and March {}", "January, February and March {}", "Q1 and Q3 {}", "Q1 & Q3 of {}",
    "Q1 to Q3 {}", "from January to March {}", "between January and March {}", "Jan-Mar {}",
    "Jan to Mar and Jul to Sep {}", "15 January and 3 March {}", "15 January to 3 March {}",
    "1-15 March and 1-15 April {}", "week 3 to week 5 {}", "H1 and H2 {}", "Q1, Q2 or Q4 {}",
    "compare Q1 and Q2 {}", "the difference between Q1 and Q2 {}", "Q1 {} vs Q1 2024",
    "Q1 {} and Q3 2024", "Q1 and Q2 vs Q1 and Q2 {}", "Q1 vs Q1 {}",
]  # fmt: skip


def read(text: str, config: WranglerConfig = CALENDAR) -> list[tuple[str, str, float]]:
    return [
        (str(m.start), str(m.end), m.confidence) for m in parse(text, today=TODAY, config=config)
    ]


@pytest.mark.parametrize("text", AS_WRITTEN)
def test_last_year_is_read_as_the_year_written(text):
    found = read(text.format("last year"))
    assert found
    assert found == read(text.format("2025"))


@pytest.mark.parametrize(
    ("said", "year"),
    [("next year", 2027), ("this year", 2026), ("the previous year", 2025),
     ("two years ago", 2024), ("the year before last", 2024)],
)  # fmt: skip
@pytest.mark.parametrize("text", ["Q1 {}", "Q1 and Q3 {}", "Q1 to Q3 {}", "15 March {}"])
def test_so_is_any_year_counted_from_this_one(text, said, year):
    assert read(text.format(said)) == read(text.format(year))


@pytest.mark.parametrize(
    "period",
    ["Q1", "March", "first quarter", "15 March", "second half", "week 3", "Q1 and Q3", "Q1 to Q3",
     "Jan to Mar and Jul to Sep"],
)  # fmt: skip
def test_a_year_may_come_first(period):
    assert read(f"last year's {period}") == read(f"{period} 2025")
    assert read(f"sales in last year\u2019s {period}") == read(f"sales in {period} 2025")


def test_a_year_may_come_first_with_no_apostrophe():
    assert read("last year Q1") == read("Q1 2025")
    assert read("last year Q1 to Q3") == read("Q1 to Q3 2025")
    # Where the words before take the year alone, the quarter is this year's.
    assert len(read("compared to last year Q1 is up")) == 2


def test_the_fiscal_year_travels_with_it():
    quarters = [("2025-04-01", "2025-07-01", 1.0), ("2025-10-01", "2026-01-01", 1.0)]
    assert read("Q1 and Q3 last fiscal year") == quarters
    assert read("last fiscal year's Q1 and Q3") == quarters
    assert read("Q1 and Q3 last year", FISCAL) == quarters
    assert read("Q1 to Q3 last year", FISCAL) == [("2025-04-01", "2026-01-01", 1.0)]


@pytest.mark.parametrize(
    ("text", "start", "end", "confidence"),
    [
        # The one that ended then, as "November to January 2025" is; it may be the next one.
        ("November to January last year", "2024-11-01", "2025-02-01", 0.7),
        ("November to January next year", "2026-11-01", "2027-02-01", 0.7),
        # Written first, it is where the span begins.
        ("last year's November to January", "2025-11-01", "2026-02-01", 1.0),
        # And here only the start is last year's.
        ("January last year to March", "2025-01-01", "2026-04-01", 0.7),
    ],
)
def test_a_span_over_the_years_end(text, start, end, confidence):
    assert read(text) == [(start, end, confidence)]


@pytest.mark.parametrize(
    ("text", "starts"),
    [
        ("Q1 vs Q2 last year", ["2026-01-01", "2025-04-01"]),
        ("Q1 and Q1 last year", ["2026-01-01", "2025-01-01"]),
        ("compare March and March last year", ["2026-03-01", "2025-03-01"]),
        ("December last year and January", ["2025-12-01", "2026-01-01"]),
        ("yesterday and March last year", ["2026-06-17", "2025-03-01"]),
        ("Q1 2024, Q2 and Q3 last year", ["2024-01-01", "2025-04-01", "2025-07-01"]),
        ("Q1 vs Q1 last year and Q2 vs Q2 last year",
         ["2026-01-01", "2025-01-01", "2026-04-01", "2025-04-01"]),
        ("this year's Q1 vs last year's Q1", ["2026-01-01", "2025-01-01"]),
    ],
)  # fmt: skip
def test_where_the_others_keep_their_own_year(text, starts):
    assert [start for start, _, _ in read(text)] == starts


@pytest.mark.parametrize(
    "text", ["last year's march on the capital", "we may two years ago", "Q1 last 2 years",
             "Q1 vs a year ago"],
)  # fmt: skip
def test_words_that_only_look_like_a_period_and_its_year(text):
    assert all(end[:4] > start[:4] or start[:4] == "2026" for start, end, _ in read(text))
