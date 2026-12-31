"""Which year a date of a list is in, and which two digits after a comma are a year."""

from __future__ import annotations

from datetime import date

import pytest

from date_wrangler import parse

TODAY = date(2026, 12, 29)


def _dates(text: str) -> list[tuple[str, str]]:
    return [(str(m.start), str(m.end)) for m in parse(text, today=TODAY)]


def _starts(text: str) -> list[str]:
    return [start for start, _ in _dates(text)]


@pytest.mark.parametrize("text", [
    "1-5 December, 24-26 December",
    "1-5 Dec, 24-26 Dec",
    "1-5 December, 24-26 December 2026",
    "1-5 December, 24-26 December, 2026",
    "Closed 1-5 December, 24 to 26 December",
])  # fmt: skip
def test_two_runs_of_days_are_two(text: str):
    """REGRESSION: "1-5 December, 24-26 December" was 1 to 26 December 2024, for certain."""
    assert _dates(text) == [("2026-12-01", "2026-12-06"), ("2026-12-24", "2026-12-27")]


@pytest.mark.parametrize("text, starts", [
    ("15 March, 20-22 April", ["2026-03-15", "2026-04-20"]),
    ("15 of March, 20-22 of April", ["2026-03-15", "2026-04-20"]),
    ("5 December, 24 and 25 December", ["2026-12-05", "2026-12-24", "2026-12-25"]),
    ("5 December, 24, 25 December", ["2026-12-05", "2026-12-24", "2026-12-25"]),
    ("1-5 December, 10-12 December, 24-26 December",
     ["2026-12-01", "2026-12-10", "2026-12-24"]),
    # Still a count.
    ("on 15 Mar, 24 and 25 more", ["2026-03-15"]),
    ("on 15 Mar, 24 orders shipped", ["2026-03-15"]),
])  # fmt: skip
def test_a_day_after_a_comma_is_no_year(text: str, starts: list[str]):
    assert _starts(text) == starts


@pytest.mark.parametrize("text, span", [
    ("15 Mar, 24 - 20 Apr, 24", ("2024-03-15", "2024-04-21")),
    ("15 Mar, 14 - 20 Apr, 14", ("2014-03-15", "2014-04-21")),
    ("15 Mar, 24 - 20 Apr", ("2024-03-15", "2024-04-21")),
    ("5 December, 24 - 6 January, 25", ("2024-12-05", "2025-01-07")),
    ("15 of March, 24 to 28 of April, 24", ("2024-03-15", "2024-04-29")),
])  # fmt: skip
def test_two_digits_after_a_comma_are_a_year_where_the_next_date_says_so(
    text: str, span: tuple[str, str]
):
    assert _dates(text) == [span]


@pytest.mark.parametrize("text, starts", [
    ("Nov & Dec 2026 & Jan 2027", ["2026-11-01", "2026-12-01", "2027-01-01"]),
    ("Q3 and Q4 2026 and Q1 2027", ["2026-07-01", "2026-10-01", "2027-01-01"]),
    ("24 December, 31 December 2026 and 1 January 2027",
     ["2026-12-24", "2026-12-31", "2027-01-01"]),
    ("Q1 and Q2 2025, Q1 and Q2 2026",
     ["2025-01-01", "2025-04-01", "2026-01-01", "2026-04-01"]),
    ("Jan, Feb 2025, Mar, Apr 2026", ["2025-01-01", "2025-02-01", "2026-03-01", "2026-04-01"]),
    ("March 2026, April and May 2027", ["2026-03-01", "2027-04-01", "2027-05-01"]),
    # After the last year written, that one.
    ("March and April 2026, May", ["2026-03-01", "2026-04-01", "2026-05-01"]),
    # With the years first, the one before.
    ("2024 Q1, Q2, 2025 Q1, Q2", ["2024-01-01", "2024-04-01", "2025-01-01", "2025-04-01"]),
    ("Q4, 2025 Q1", ["2024-10-01", "2025-01-01"]),
])  # fmt: skip
def test_each_date_of_a_list_takes_the_year_written_beside_it(text: str, starts: list[str]):
    """REGRESSION: each took the last year of the list: "Nov & Dec 2026 & Jan 2027" had a
    November of 2027."""
    assert _starts(text) == starts


JOINS = [" to ", " - ", "-", " till ", " until ", " through "]
AFTER = [
    "", ".", " inclusive", " (approved)", " at Goa", ", 2 nights", ", total", " was paid",
    "\t500", " | paid", "\nOpening balance 500", "- rent", ": closed", " orders",
]  # fmt: skip


@pytest.mark.parametrize("comma", [", ", " "])
@pytest.mark.parametrize("after", AFTER)
def test_a_span_with_two_digit_years_whatever_comes_after_it(after: str, comma: str):
    """REGRESSION: "1 Jan, 24 to 31 Jan, 24 Opening balance" was 1 January and the 24th to
    the 31st of this one: the last year was looked for at the end of a clause alone."""
    for join in JOINS:
        text = f"Statement period: 1 Jan, 24{join}31 Jan{comma}24{after}"
        assert _dates(text) == [("2024-01-01", "2024-02-01")], text
        text = f"valid 1 Apr, 24{join}31 March{comma}25{after}"
        assert _dates(text) == [("2024-04-01", "2025-04-01")], text


@pytest.mark.parametrize("after", ["", ".", " (shut)", ": closed", " for leave", "\nThanks"])
@pytest.mark.parametrize("join", ["-", " - ", " to "])
def test_two_runs_of_days_whatever_comes_after_them(join: str, after: str):
    for first, last in ((10, 12), (12, 24), (20, 31), (24, 26)):
        text = f"Closed 1{join}5 December, {first}{join}{last} December{after}"
        end = "2027-01-01" if last == 31 else f"2026-12-{last + 1}"
        assert _dates(text) == [("2026-12-01", "2026-12-06"), (f"2026-12-{first}", end)], text


def test_every_day_of_a_longer_list_after_a_comma():
    days = ["2026-12-05", "2026-12-24", "2026-12-25", "2026-12-26"]
    assert _starts("Closed 5 December, 24, 25 and 26 December") == days
    assert _starts("Closed 5 December, 24th, 25th and 26th December") == days
    assert _starts("5 December, 24, and 25 December") == days[:3]
