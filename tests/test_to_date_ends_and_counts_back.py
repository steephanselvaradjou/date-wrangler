"""Phrases that lost a word, or took it for something else, and answered with confidence.

- A to-date with the month or day it ends at: "FYTD March", "YTD through March 15", "MTD to
  March", "2024 YTD to March", "last YTD to March".
- A count back from the end: "the second last Monday of June" was the last one, and "the
  second to last" a span from the second to the last.
- "week 2 and 3 of FY25", whose "3 of FY25" was the 3rd of April.
- "Q1 vs Q1 2024", which compared 2024 with itself.
"""

from __future__ import annotations

import time
from datetime import date

import pytest

from date_wrangler import Basis, FiscalCalendar, WranglerConfig, diagnose, parse, substitute

TODAY = date(2025, 6, 15)  # a Sunday; the default fiscal year starts in April


def read(text: str, config: WranglerConfig | None = None) -> list[tuple[str, date, date]]:
    found = parse(text, today=TODAY, config=config or WranglerConfig())
    return [(m.text, m.start, m.end) for m in found]  # type: ignore[misc]


@pytest.mark.parametrize(
    "text,start,end",
    [
        # The day after the month is the end, however it is written.
        ("YTD through March 15", date(2025, 1, 1), date(2025, 3, 16)),
        ("YTD March 15", date(2025, 1, 1), date(2025, 3, 16)),
        ("YTD 15 March", date(2025, 1, 1), date(2025, 3, 16)),
        ("YTD as of 15 March 2024", date(2024, 1, 1), date(2024, 3, 16)),
        ("YTD through March 15, 2024", date(2024, 1, 1), date(2024, 3, 16)),
        # FYTD and CYTD take a month as YTD does.
        ("FYTD March", date(2024, 4, 1), date(2025, 4, 1)),
        ("FYTD March 2024", date(2023, 4, 1), date(2024, 4, 1)),
        ("CYTD March", date(2025, 1, 1), date(2025, 4, 1)),
        ("year so far March", date(2025, 1, 1), date(2025, 4, 1)),
        # A year on the YTD is the end's year too.
        ("2024 YTD to March", date(2024, 1, 1), date(2024, 4, 1)),
        ("2024 YTD March", date(2024, 1, 1), date(2024, 4, 1)),
        ("YTD 2024 through March", date(2024, 1, 1), date(2024, 4, 1)),
        ("FY24 YTD to September", date(2023, 4, 1), date(2023, 10, 1)),
        ("FY24 YTD to March", date(2023, 4, 1), date(2024, 4, 1)),
        # And so is the one before.
        ("last YTD to March", date(2024, 1, 1), date(2024, 4, 1)),
        ("last YTD to September", date(2024, 1, 1), date(2024, 10, 1)),
        ("last YTD March", date(2024, 1, 1), date(2024, 4, 1)),
        ("YTD through March last year", date(2024, 1, 1), date(2024, 4, 1)),
        ("last YTD to 29 February", date(2024, 1, 1), date(2024, 3, 1)),
        # A month or quarter to date is that of its end.
        ("MTD to March", date(2025, 3, 1), date(2025, 4, 1)),
        ("MTD to 15 March", date(2025, 3, 1), date(2025, 3, 16)),
        ("MTD to 10 June", date(2025, 6, 1), date(2025, 6, 11)),
        ("QTD to March", date(2025, 1, 1), date(2025, 4, 1)),
        ("QTD to May", date(2025, 4, 1), date(2025, 6, 1)),
        ("QTD to September", date(2024, 7, 1), date(2024, 10, 1)),
        # The shorter to-dates with a year, or the period before.
        ("2024 MTD to March", date(2024, 3, 1), date(2024, 4, 1)),
        ("MTD 2024 to March", date(2024, 3, 1), date(2024, 4, 1)),
        ("FY24 QTD to December", date(2023, 10, 1), date(2024, 1, 1)),
        ("last year's MTD to 15 March", date(2024, 3, 1), date(2024, 3, 16)),
        ("last QTD March", date(2025, 1, 1), date(2025, 4, 1)),
        ("last MTD to 10 May", date(2025, 5, 1), date(2025, 5, 11)),
        ("March MTD", date(2025, 3, 1), date(2025, 4, 1)),
        ("March 2024 QTD", date(2024, 1, 1), date(2024, 4, 1)),
        ("June MTD", date(2025, 6, 1), date(2025, 6, 16)),
        ("MTD June 2025", date(2025, 6, 1), date(2025, 6, 16)),
        # A year after the pair is theirs.
        ("March MTD 2024", date(2024, 3, 1), date(2024, 4, 1)),
        ("March YTD 2024", date(2024, 1, 1), date(2024, 4, 1)),
        ("March MTD last year", date(2024, 3, 1), date(2024, 4, 1)),
        ("December MTD last year", date(2024, 12, 1), date(2025, 1, 1)),
        ("June MTD last year", date(2024, 6, 1), date(2024, 6, 16)),
        ("March YTD last year", date(2024, 1, 1), date(2024, 4, 1)),
        # A fiscal year's December is in the calendar year before it.
        ("December MTD FY24", date(2023, 12, 1), date(2024, 1, 1)),
        ("YTD December FY24", date(2023, 4, 1), date(2024, 1, 1)),
        ("March MTD FY24", date(2024, 3, 1), date(2024, 4, 1)),
        # A day later this month is this year's, as the month itself is.
        ("YTD to 30 June", date(2025, 1, 1), date(2025, 7, 1)),
        ("YTD through June 30", date(2025, 1, 1), date(2025, 7, 1)),
        ("MTD to 20 June", date(2025, 6, 1), date(2025, 6, 21)),
        ("YTD to last Monday of June", date(2025, 1, 1), date(2025, 7, 1)),
        ("YTD to 1 July", date(2024, 1, 1), date(2024, 7, 2)),
    ],
)
def test_a_to_date_runs_to_the_end_written_with_it(text, start, end):
    assert read(text) == [(text, start, end)]


@pytest.mark.parametrize(
    "text,found",
    [
        # A year on either side of the to-date is its month's.
        ("December FY24 MTD", [("December FY24 MTD", date(2023, 12, 1), date(2024, 1, 1))]),
        ("December FY23 YTD", [("December FY23 YTD", date(2022, 4, 1), date(2023, 1, 1))]),
        ("December of 2023 MTD", [("December of 2023 MTD", date(2023, 12, 1), date(2024, 1, 1))]),
        ("March YTD LY", [("March YTD LY", date(2024, 1, 1), date(2024, 4, 1))]),
        ("March MTD 2024 sales", [("March MTD 2024", date(2024, 3, 1), date(2024, 4, 1))]),
        ("March MTD 2024: 120", [("March MTD 2024", date(2024, 3, 1), date(2024, 4, 1))]),
        ("March MTD 2024 rose", [("March MTD 2024", date(2024, 3, 1), date(2024, 4, 1))]),
        ("March MTD 2024 onwards", [("March MTD 2024 onwards", date(2024, 3, 1), None)]),
        ("March MTD 2024 & April MTD 2023", [
            ("March MTD 2024", date(2024, 3, 1), date(2024, 4, 1)),
            ("April MTD 2023", date(2023, 4, 1), date(2023, 5, 1)),
        ]),
        # Two calendar years after a month: the first is its own, as before.
        ("March 2024-25 YTD", [("March 2024-25 YTD", date(2024, 1, 1), date(2024, 4, 1))]),
        ("Dec 2023/24 MTD", [("Dec 2023/24 MTD", date(2023, 12, 1), date(2024, 1, 1))]),
        # What does not name one year is not taken for it.
        ("March MTD last month", [
            ("March MTD", date(2025, 3, 1), date(2025, 4, 1)),
            ("last month", date(2025, 5, 1), date(2025, 6, 1)),
        ]),
        ("March YTD last quarter", [
            ("March YTD", date(2025, 1, 1), date(2025, 4, 1)),
            ("last quarter", date(2025, 1, 1), date(2025, 4, 1)),
        ]),
        ("March YTD 2024-25", [
            ("March YTD", date(2025, 1, 1), date(2025, 4, 1)),
            ("2024-25", date(2024, 1, 1), date(2026, 1, 1)),
        ]),
        ("March YTD 2024-03-31", [
            ("March YTD", date(2025, 1, 1), date(2025, 4, 1)),
            ("2024-03-31", date(2024, 3, 31), date(2024, 4, 1)),
        ]),
        ("March YTD 1999 customers", [("March YTD", date(2025, 1, 1), date(2025, 4, 1))]),
        ("March MTD 2000 units", [("March MTD", date(2025, 3, 1), date(2025, 4, 1))]),
        # "May" the month, and "may" the verb.
        ("2024 MTD May sales", [("2024 MTD May", date(2024, 5, 1), date(2024, 6, 1))]),
        ("2024 MTD 1 May we", [("2024 MTD 1 May", date(2024, 5, 1), date(2024, 5, 2))]),
        ("2024 MTD may differ", [("MTD", date(2025, 6, 1), date(2025, 6, 16))]),
        # Which May the year left over means is not known, so it is not this year's.
        ("2024 MTD May orders", [("MTD", date(2025, 6, 1), date(2025, 6, 16))]),
        # Quarters of a year, whatever is measured in it; not a count of customers.
        ("Q1 and 2 2024 sales", [
            ("Q1", date(2024, 1, 1), date(2024, 4, 1)),
            ("2 2024", date(2024, 4, 1), date(2024, 7, 1)),
        ]),
        ("Q1 and 2 2000 customers churned", [("Q1", date(2025, 1, 1), date(2025, 4, 1))]),
    ],
)
def test_what_is_written_beside_a_month_to_date_is_its_year_or_left_alone(text, found):
    assert read(text) == found


@pytest.mark.parametrize("month", ["March", "December"])
@pytest.mark.parametrize("basis", list(Basis))
@pytest.mark.parametrize("start_month", [1, 4, 7, 10])
@pytest.mark.parametrize("today", [date(2026, 10, 8), date(2026, 5, 20), date(2026, 1, 2)])
def test_a_finished_month_to_date_last_year_is_that_month_last_year(
    month, basis, start_month, today
):
    config = WranglerConfig(fiscal=FiscalCalendar(start_month=start_month), year_basis=basis)
    (whole,) = parse(f"{month} last year", today=today, config=config)
    for text in (f"{month} MTD last year", f"{month} last year MTD"):
        (found,) = parse(text, today=today, config=config)
        assert (found.start, found.end) == (whole.start, whole.end), text


@pytest.mark.parametrize("text", [
    "March MTD 2024 orders",
    "March YTD 2000 customers",
    "March MTD 2024 report",
    "March MTD 2024 = 5",
])
def test_a_number_that_may_be_the_year_of_a_month_to_date_is_flagged(text):
    (found, *_), notes = diagnose(text, today=TODAY)
    assert found.confidence == 0.5
    assert len(notes) == 1 and "but not" in notes[0].reason


@pytest.mark.parametrize("head,tail", [
    ("2024 MTD March", "x"),
    ("2024 MTD 5 March", "x"),
    ("March MTD", "2024 x"),
    ("March FY24", "MTD"),
])
def test_a_long_run_of_blanks_beside_a_month_to_date_takes_linear_time(head, tail):
    parse("2024 MTD March", today=TODAY)
    start = time.perf_counter()
    parse(head + " " * 16_000 + tail, today=TODAY)
    assert time.perf_counter() - start < 2.0


@pytest.mark.parametrize(
    "text,start,end",
    [
        # A plain year is the month's own, whatever a year is by default ...
        ("YTD as of March 2024", date(2023, 7, 1), date(2024, 4, 1)),
        ("YTD to December 2024", date(2024, 7, 1), date(2025, 1, 1)),
        ("December MTD 2024", date(2024, 12, 1), date(2025, 1, 1)),
        # ... and a fiscal one is the year the month is in.
        ("YTD December 2024-25", date(2024, 7, 1), date(2025, 1, 1)),
    ],
)
def test_a_month_to_date_keeps_a_plain_year_on_a_fiscal_basis(text, start, end):
    config = WranglerConfig(fiscal=FiscalCalendar(start_month=7), year_basis=Basis.FISCAL)
    (found,) = parse(text, today=TODAY, config=config)
    assert (found.start, found.end) == (start, end)


@pytest.mark.parametrize(
    "text,read_as",
    [
        ("YTD 2024 to March 2025", ["YTD 2024 to March 2025"]),  # an end outside its year
        ("MTD 1 March to 15 March", ["MTD", "1 March to 15 March"]),
        ("YTD, March", ["YTD", "March"]),
        ("YTD vs March", ["YTD", "March"]),
        ("YTD sales March", ["YTD", "March"]),
        ("YTD March 5% growth", ["YTD March"]),
        ("YTD March 2.5 million", ["YTD March"]),
        ("QTD may be late", ["QTD"]),
        # A number after the month that counts something else.
        ("YTD March 12 deals", ["YTD March"]),
        ("YTD March 2 days ago", ["YTD March", "2 days ago"]),
        ("YTD through March 2 weeks ago", ["YTD through March", "2 weeks ago"]),
        ("YTD March 1st quarter", ["YTD March", "1st quarter"]),
        ("YTD March 5 000 units", ["YTD March"]),
        ("YTD March 15:00", ["YTD March"]),
        ("YTD March 15-20", ["YTD March"]),
        ("FYTD March 12 deals", ["FYTD", "March 12"]),
        ("YTD through March 12 million", ["YTD through March"]),
        ("YTD through March 25 percent", ["YTD through March"]),
        ("YTD through March 2 qtrs", ["YTD through March", "2 qtrs"]),
        ("YTD through March 3rd party sales", ["YTD through March"]),
        ("YTD through March 3/4", ["YTD through March"]),
        ("YTD March 3 and 4 sales", ["YTD March"]),
        ("YTD March 12, 000 units", ["YTD March"]),
        ("sales MTD may differ", ["MTD"]),
        ("last MTD to March", ["last MTD", "March"]),
        ("last QTD to May", ["last QTD to May"]),
        ("2024 MTD may differ", ["MTD"]),
        ("2024 MTD to March 2025", ["MTD to March 2025"]),
        ("MTD June and May", ["MTD June", "May"]),
        ("2024 MTD\nMarch 15", ["MTD", "March 15"]),
        # An end it cannot have, and one on the next line.
        ("last month to date 15 March", ["last month to date", "15 March"]),
        ("MTD March next year", ["MTD", "March next year"]),
        ("QTD September 2025", ["QTD", "September 2025"]),
        ("Sales MTD\nMarch 15 update", ["MTD", "March 15"]),
    ],
)
def test_what_only_stands_near_a_to_date_does_not_end_it(text, read_as):
    assert [t for t, _, _ in read(text)] == read_as


@pytest.mark.parametrize(
    "ytd,start,end",
    [
        ("YTD March 31", date(2025, 1, 1), date(2025, 4, 1)),
        ("YTD to March", date(2025, 1, 1), date(2025, 4, 1)),
        ("FYTD March", date(2024, 4, 1), date(2025, 4, 1)),
        ("QTD 15 March", date(2025, 1, 1), date(2025, 3, 16)),
    ],
)
def test_a_word_before_a_to_date_and_its_end_is_kept(ytd, start, end):
    """REGRESSION: "before YTD to March" was the year to date, its "before" dropped."""
    for lead, expected in [
        ("before", (None, start)),
        ("since", (start, None)),
        ("by", (None, end)),
        ("after", (end, None)),
    ]:
        assert read(f"{lead} {ytd}") == [(f"{lead} {ytd}", *expected)]


@pytest.mark.parametrize("text", ["WTD 27 December 9999", "WTD to 31 December 9999"])
def test_a_week_past_the_last_year_is_no_error(text):
    parse(text, today=TODAY)
    parse(text, today=date(9999, 12, 31))


# June 2025 has Mondays on the 2nd, 9th, 16th, 23rd and 30th.
@pytest.mark.parametrize(
    "text,start,end",
    [
        ("the 2nd last Monday of June 2025", date(2025, 6, 23), date(2025, 6, 24)),
        ("the second last Monday of June 2025", date(2025, 6, 23), date(2025, 6, 24)),
        ("the second-last Monday of June 2025", date(2025, 6, 23), date(2025, 6, 24)),
        ("the second to last Monday of June 2025", date(2025, 6, 23), date(2025, 6, 24)),
        ("next to last Monday of June 2025", date(2025, 6, 23), date(2025, 6, 24)),
        ("the penultimate Monday of June 2025", date(2025, 6, 23), date(2025, 6, 24)),
        ("the third to last Monday of June 2025", date(2025, 6, 16), date(2025, 6, 17)),
        ("the 5th last Monday of June 2025", date(2025, 6, 2), date(2025, 6, 3)),
        ("the second last day of June 2025", date(2025, 6, 29), date(2025, 6, 30)),
        ("the 2nd last business day of June 2025", date(2025, 6, 27), date(2025, 6, 28)),
        ("the penultimate week of June 2025", date(2025, 6, 17), date(2025, 6, 24)),
        ("the second last month of FY25", date(2025, 2, 1), date(2025, 3, 1)),
        ("the second last quarter of 2024", date(2024, 7, 1), date(2024, 10, 1)),
    ],
)
def test_a_count_back_from_the_end(text, start, end):
    assert read(text) == [(text, start, end)]


@pytest.mark.parametrize(
    "text",
    ["from the 2nd to last Monday of June 2025", "the 2nd to the last Monday of June 2025"],
)
def test_from_the_second_to_the_last_is_still_a_span(text):
    assert read(text) == [(text, date(2025, 6, 9), date(2025, 7, 1))]


@pytest.mark.parametrize(
    "text,start,end",
    [
        ("from  the 2nd to last Monday of June 2025", date(2025, 6, 9), date(2025, 7, 1)),
        ("the 10th to last day of June 2025", date(2025, 6, 10), date(2025, 7, 1)),
        ("30th to last day of January 2025", date(2025, 1, 30), date(2025, 2, 1)),
    ],
)
def test_a_span_to_the_last_is_not_a_count_back(text, start, end):
    assert read(text) == [(text, start, end)]


def test_two_counts_back_said_once_are_flagged():
    _, diags = diagnose("the 1st and 2nd last Monday of June 2025", today=TODAY)
    assert len(diags) == 1


@pytest.mark.parametrize("nth", ["penultimate", "second last", "second to last", "next to last"])
@pytest.mark.parametrize("each", ["every", "each"])
def test_a_count_back_that_recurs_is_refused(each, nth):
    found, diags = diagnose(f"{each} {nth} Friday of the month", today=TODAY)
    assert found == [] and "recurs" in diags[0].reason


def test_a_count_back_past_the_start_is_refused():
    found, diags = diagnose("the 5th last Friday of June 2025", today=TODAY)  # it has four
    assert found == [] and len(diags) == 1


@pytest.mark.parametrize("joiner", [" and ", " & ", ", and ", " or "])
def test_a_list_of_weeks_with_the_unit_said_once(joiner):
    assert [(s, e) for _, s, e in read(f"week 2{joiner}3 of FY25")] == [
        (date(2024, 4, 8), date(2024, 4, 15)),
        (date(2024, 4, 15), date(2024, 4, 22)),
    ]
    assert [(s, e) for _, s, e in read(f"month 2{joiner}3 of FY25")] == [
        (date(2024, 5, 1), date(2024, 6, 1)),
        (date(2024, 6, 1), date(2024, 7, 1)),
    ]


def test_a_number_after_a_week_is_not_one_without_something_to_count_in():
    assert [t for t, _, _ in read("week 3 and 5 people")] == ["week 3"]
    assert [t for t, _, _ in read("fiscal week 3 and 5 people")] == ["fiscal week 3"]


@pytest.mark.parametrize(
    "text,read_as",
    [
        ("In week 2, 15 in March", ["week 2,", "March"]),
        ("In week 3, 5 in March were hired", ["week 3,", "March"]),
        ("week 2 and 30 of March", ["week 2", "30 of March"]),
        ("week 2 and 3 of the 2024 cohort", ["week 2", "2024"]),
    ],
)
def test_a_number_that_may_not_be_a_week_is_not_listed(text, read_as):
    assert [t for t, _, _ in read(text)] == read_as


@pytest.mark.parametrize(
    "side", ["Q1", "March", "15 March", "Jan to Mar", "YTD to March", "Q1 and Q2"]
)
@pytest.mark.parametrize("basis", list(Basis))
def test_a_period_is_not_compared_with_itself(side, basis):
    config = WranglerConfig(bare_period_basis=basis)
    found = read(f"{side} vs {side} 2024", config)
    half = len(found) // 2
    alone = [(s, e) for _, s, e in read(side, config)]
    assert [(s, e) for _, s, e in found[:half]] == alone
    assert [(s, e) for _, s, e in found[half:]] != alone


def test_different_periods_compared_still_share_the_year():
    assert [s for _, s, _ in read("Q1 vs Q2 2024")] == [date(2024, 1, 1), date(2024, 4, 1)]


@pytest.mark.parametrize("text", ["Q1 vs Q2 vs Q1 2024", "Q1 vs Q1 2024 vs Q2"])
def test_only_the_period_with_a_twin_keeps_its_own_year(text):
    starts = {t: s for t, s, _ in read(text)}
    assert starts == {
        "Q1": date(2025, 1, 1),
        "Q2": date(2024, 4, 1),
        "Q1 2024": date(2024, 1, 1),
    }


@pytest.mark.parametrize("text", ["Q1 vs Q1 FY25", "Q1 FY25 vs Q1"])
def test_a_period_is_compared_on_the_basis_of_its_twin(text):
    assert {t: s for t, s, _ in read(text)} == {
        "Q1": date(2025, 4, 1),
        "Q1 FY25": date(2024, 4, 1),
    }


@pytest.mark.parametrize(
    "ytd", ["YTD March", "YTD to March", "YTD through March", "YTD to March 31", "YTD March 31"]
)
@pytest.mark.parametrize("other", ["2024", "FY24", "April 2024", "YTD to April 2024"])
def test_a_year_to_date_takes_no_year_from_what_it_is_compared_with(ytd, other):
    this_years = (ytd, date(2025, 1, 1), date(2025, 4, 1))
    assert read(f"{ytd} vs {other}")[0] == this_years
    assert read(f"{other} vs {ytd}")[-1] == this_years


@pytest.mark.parametrize("ytd", ["MTD", "QTD", "FYTD"])
def test_the_month_in_progress_named_after_a_to_date_adds_nothing(ytd):
    assert [m[1:] for m in read(f"{ytd} June")] == [m[1:] for m in read(ytd)]


@pytest.mark.parametrize("text", ["last MTD March", "LMTD March"])
def test_a_month_that_is_not_in_the_last_to_date_is_flagged(text):
    found, diags = diagnose(text, today=TODAY)
    assert [m.confidence for m in found] == [0.5] and "'March'" in diags[0].reason


@pytest.mark.parametrize(
    "text,start,end",
    [
        ("the second last month", date(2025, 4, 1), date(2025, 5, 1)),
        ("second last month", date(2025, 4, 1), date(2025, 5, 1)),
        ("second-last week", date(2025, 5, 26), date(2025, 6, 2)),
        ("second to last quarter", date(2024, 10, 1), date(2025, 1, 1)),
        ("the third last quarter", date(2024, 7, 1), date(2024, 10, 1)),
        ("the 2nd last year", date(2023, 1, 1), date(2024, 1, 1)),
    ],
)
def test_the_second_last_month_is_the_month_before_last(text, start, end):
    assert read(text) == [(text, start, end)]


@pytest.mark.parametrize(
    "text,read_as",
    [
        ("she finished second last month", "last month"),
        ("placed next to last month's report", "last month"),
        ("from the 2nd to last week", "last week"),
        ("we came second to last year's champion", "last year"),
        ("placed second to last year", "last year"),
    ],
)
def test_a_word_beside_last_month_is_not_always_a_count(text, read_as):
    assert [t for t, _, _ in read(text)] == [read_as]


@pytest.mark.parametrize(
    "text",
    ["the second last Friday", "the second last month-end", "we were the second last year"],
)
def test_a_count_back_that_may_be_something_else_is_flagged(text):
    found, diags = diagnose(text, today=TODAY)
    assert [m.confidence for m in found] == [0.5] and len(diags) == 1


@pytest.mark.parametrize(
    "text",
    [
        "Q1 vs Q1 2024 and Q2 vs Q2 2024",
        "Q1 2024 vs Q1 and Q2 2024 vs Q2",
        "March vs March 2024, April vs April 2024",
        "Jan to Mar vs Jan to Mar 2024 and Apr to Jun vs Apr to Jun 2024",
        "Q1 and Q2 vs Q1 and Q2 2024",
    ],
)
def test_each_pair_compares_this_year_with_2024(text):
    years = [s.year for _, s, _ in read(text)]
    assert sorted(years) == [2024, 2024, 2025, 2025]


@pytest.mark.parametrize("text", ["Q1 and Q2 vs Q1 2024", "Q1 2024 vs Q1 and Q2"])
def test_a_side_that_names_the_other_keeps_this_year_throughout(text):
    assert {t: s.year for t, s, _ in read(text)} == {"Q1": 2025, "Q2": 2025, "Q1 2024": 2024}


@pytest.mark.parametrize(
    "text",
    ["Q2 and 3 of FY25", "quarters 2 and 3 of FY25", "Q2 & 3 FY25", "quarter 2 or 3 of FY25"],
)
def test_a_list_of_quarters_with_the_q_said_once(text):
    quarters = [(date(2024, 7, 1), date(2024, 10, 1)), (date(2024, 10, 1), date(2025, 1, 1))]
    assert [(s, e) for _, s, e in read(text)] == quarters


def test_a_number_after_a_quarter_needs_a_year_to_be_one():
    assert [t for t, _, _ in read("Q2 and 3 people")] == ["Q2"]
    assert [t for t, _, _ in read("Q1 and 2 2000 customers churned")] == ["Q1"]
    assert [s.year for _, s, _ in read("Q1 and 2 2024")] == [2024, 2024]


@pytest.mark.parametrize("unit,first", [("week", date(2024, 4, 8)), ("month", date(2024, 5, 1))])
def test_a_list_after_a_fiscal_year(unit, first):
    assert [s for _, s, _ in read(f"FY25 {unit} 2 and 3")][0] == first
    assert len(read(f"FY25 {unit} 2 and 3")) == 2
    assert len(read(f"FY25 {unit} 2 and 3 people")) == 1


def test_weeks_two_and_three_of_a_month():
    assert [(s, e) for _, s, e in read("week 2 and 3 of June")] == [
        (date(2025, 6, 8), date(2025, 6, 15)),
        (date(2025, 6, 15), date(2025, 6, 22)),
    ]


def test_dates_already_written_after_an_anchored_period_are_not_written_again():
    """REGRESSION: "the quarter before" is a date only beside the Q1 it counts from, and the
    Q1's own brackets came between them, so every pass added another pair."""
    for text, dates in [("Q1 vs the quarter before", 2), ("week 2, 3 and 4 of May", 3)]:
        once = substitute(text, today=TODAY, keep_text=True)
        assert once.count("(") == dates
        assert substitute(once, today=TODAY, keep_text=True) == once


def test_the_month_before_counts_from_the_end_of_a_dated_to_date():
    found = read("2024 MTD to March vs the month before")
    assert [s for _, s, _ in found] == [date(2024, 3, 1), date(2024, 2, 1)]


def test_a_long_run_of_blanks_before_a_to_date_costs_no_more_than_its_length():
    """REGRESSION: 4,000 blanks in "March    YTD" took over ten seconds."""
    parse("March YTD", today=TODAY)
    began = time.perf_counter()
    for to_date in ("YTD", "MTD", "QTD"):
        parse("March" + " " * 8000 + to_date, today=TODAY)
    assert time.perf_counter() - began < 2
