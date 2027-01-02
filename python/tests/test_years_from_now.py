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
        ("November to December to January last year", "2024-11-01", "2025-02-01", 0.7),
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
    ("text", "same"),
    [
        ("Q1 2024 vs Q1 the previous year", "Q1 2024 vs Q1 2023"),
        ("March 2024 vs March of the preceding year", "March 2024 vs March 2023"),
        ("Q1 2024 and Q2 the previous year", "Q1 2024 and Q2 2023"),
        ("Q1 2024 vs previous year's Q1", "Q1 2024 vs Q1 2023"),
        ("compare March 2022 with previous year's March", "compare March 2022 with March 2021"),
        ("Q1 and Q2 2024 vs Q1 and Q2 the previous year", "Q1 and Q2 2024 vs Q1 and Q2 2023"),
        ("Q1 2024 vs Q1 the following year", "Q1 2024 vs Q1 2025"),
        ("Q1 2024 to Q3 the following year", "Q1 2024 to Q3 2025"),
        ("FY24 vs prior year's Q4", "FY24 vs Q4 FY23"),
        ("Q1 2024 vs Q1 last year", "Q1 2024 vs Q1 2025"),  # last year's, beside any other
        ("Q1 the previous year", "Q1 2025"),  # with none named, from this one
    ],
)
def test_the_previous_year_counts_from_the_year_named(text, same):
    assert read(text) == read(same)


@pytest.mark.parametrize(
    ("text", "start", "end"),
    [
        ("Q1 2024 to Q3 last year", "2024-01-01", "2025-10-01"),
        ("1 March 2024 to 5 May last year", "2024-03-01", "2025-05-06"),
        ("2022 to Q3 last year", "2022-01-01", "2025-10-01"),
        ("Q3 2025 to Q1 this year", "2025-07-01", "2026-04-01"),
        ("last year's Q1 to Q3 2025", "2025-01-01", "2025-10-01"),
    ],
)
def test_a_span_may_run_from_a_written_year_to_a_counted_one(text, start, end):
    assert [r[:2] for r in read(text)] == [(start, end)]


@pytest.mark.parametrize(
    ("today", "start"), [(date(2026, 12, 26), "2026-11-01"), (date(2026, 6, 18), "2025-11-01")]
)
def test_this_year_says_no_more_than_no_year_over_the_years_end(today, start):
    (m,) = parse("November to January this year", today=today)
    assert (str(m.start), m.confidence) == (start, 0.7)


@pytest.mark.parametrize(
    "text",
    [
        "Revenue for Q1\n\nTwo years ago we started", "Sales last year\nQ1: 500",
        "Plans for last year\n\nQ1 targets are new", "In the past year Q1 was our best",
        "during the last year Q3 lagged",
    ],
)  # fmt: skip
def test_a_year_and_a_period_that_are_two_things(text):
    assert len(read(text)) == 2


@pytest.mark.parametrize(
    ("text", "year"),
    [
        ("Last year May joined us", 2025), ("next year May be better", 2027),
        ("They raised money a year ago May we ask how much?", 2025),
        ("We saw the troops march a year ago", 2025),
        ("Protesters began to march two years ago", 2024),
        ("we may two years ago", 2024), ("last year's march on the capital", 2025),
    ],
)  # fmt: skip
def test_may_and_march_the_verbs_leave_the_year_whole(text, year):
    assert (f"{year}-01-01", f"{year + 1}-01-01", 1.0) in read(text)


def test_march_in_small_letters_is_the_month_where_a_word_says_so():
    assert read("sales in march two years ago") == read("sales in March 2024")


def test_the_year_before_a_period_stays_flagged():
    """The quarter a year before, or the twelve months before it."""
    assert [r[2] for r in read("revenue in the year before Q1")] == [0.5]


def test_a_run_of_years_and_a_year_ago_are_not_the_periods_year():
    assert len(read("Q1 last 2 years")) == 2
    assert read("Q1 vs a year ago")[0][:2] == ("2026-01-01", "2026-04-01")
