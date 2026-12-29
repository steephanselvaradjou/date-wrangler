"""A list that goes on from the end of one year into the next: "December and January 2027"."""

from __future__ import annotations

from datetime import date

import pytest

from date_wrangler import WranglerConfig, parse

TODAY = date(2026, 12, 29)


def _starts(text: str) -> list[str]:
    return [f"{m.start:%Y-%m-%d}" for m in parse(text, today=TODAY)]


@pytest.mark.parametrize("text, starts", [
    ("sales in December and January 2027", ["2026-12-01", "2027-01-01"]),
    ("Closed December and January 2027", ["2026-12-01", "2027-01-01"]),
    ("sales in December or January 2027", ["2026-12-01", "2027-01-01"]),
    ("Dec/Jan 2027", ["2026-12-01", "2027-01-01"]),
    ("compare December and January 2027", ["2026-12-01", "2027-01-01"]),
    ("31 December and 1 January 2027", ["2026-12-31", "2027-01-01"]),
    ("sales in Q4 and Q1 2027", ["2026-10-01", "2027-01-01"]),
    ("Q4 and Q1 last year", ["2024-10-01", "2025-01-01"]),
    ("Q4 and Q1 of FY27", ["2026-01-01", "2026-04-01"]),
    # What leads up to it, and what follows.
    ("Nov, Dec, Jan and Feb 2027", ["2026-11-01", "2026-12-01", "2027-01-01", "2027-02-01"]),
    ("October, December and January 2027", ["2026-10-01", "2026-12-01", "2027-01-01"]),
    ("24, 25, 31 December and 1 January 2027",
     ["2026-12-24", "2026-12-25", "2026-12-31", "2027-01-01"]),
    ("30, 31 December and 1, 2 January 2027",
     ["2026-12-30", "2026-12-31", "2027-01-01", "2027-01-02"]),
    ("26 January, 15 August, 25 December and 1 January 2027",
     ["2026-01-26", "2026-08-15", "2026-12-25", "2027-01-01"]),
    ("Q3, Q4 and Q1 2027", ["2026-07-01", "2026-10-01", "2027-01-01"]),
    ("Oct to Dec and Jan to Mar 2027", ["2026-10-01", "2027-01-01"]),
    ("Q3-Q4 and Q1 2027", ["2026-07-01", "2027-01-01"]),
    # Each side of a comparison by its own year.
    ("Dec and Jan 2026 vs Dec and Jan 2027",
     ["2025-12-01", "2026-01-01", "2026-12-01", "2027-01-01"]),
])  # fmt: skip
def test_the_december_before_a_january_is_in_the_year_before(text: str, starts: list[str]):
    """REGRESSION: "sales in December and January 2027" was December 2027."""
    assert _starts(text) == starts


@pytest.mark.parametrize("text, starts", [
    ("sales in December 2026 and January", ["2026-12-01", "2027-01-01"]),
    ("sales in December 2026, January and February", ["2026-12-01", "2027-01-01", "2027-02-01"]),
    ("sales in Q4 2026 and Q1", ["2026-10-01", "2027-01-01"]),
    ("sales in December 2026, January and March", ["2026-12-01", "2027-01-01", "2027-03-01"]),
    ("31 December 2026, 1 January and 26 January", ["2026-12-31", "2027-01-01", "2027-01-26"]),
    ("December 2026, January, December, January",
     ["2026-12-01", "2027-01-01", "2027-12-01", "2028-01-01"]),
    ("Q4 2026, Q1 and Q2", ["2026-10-01", "2027-01-01", "2027-04-01"]),
    ("Q4 FY26 and Q1", ["2026-01-01", "2026-04-01"]),
    ("last year's Q4 and Q1", ["2025-10-01", "2026-01-01"]),
    ("In 2027, December 2026 and January", ["2027-01-01", "2026-12-01", "2027-01-01"]),
    ("2027 December and January", ["2027-12-01", "2028-01-01"]),
    ("31 December 2026 and 1 January", ["2026-12-31", "2027-01-01"]),
    ("Oct to Dec 2026 and Jan to Mar", ["2026-10-01", "2027-01-01"]),
    ("compare December 2026 and January", ["2026-12-01", "2027-01-01"]),
    ("Nov 2026, Dec and Jan", ["2026-11-01", "2026-12-01", "2027-01-01"]),
    ("Nov 2026, Dec, Jan and Feb 2027",
     ["2026-11-01", "2026-12-01", "2027-01-01", "2027-02-01"]),
    ("Q4 2026, Q1, Q2, Q3, Q4 and Q1",
     ["2026-10-01", "2027-01-01", "2027-04-01", "2027-07-01", "2027-10-01", "2028-01-01"]),
])  # fmt: skip
def test_the_january_after_a_december_is_in_the_year_after(text: str, starts: list[str]):
    """REGRESSION: "sales in December 2026 and January" was January 2026."""
    assert _starts(text) == starts


@pytest.mark.parametrize("text, starts", [
    # A year said of the whole list is the year of all of it.
    ("In 2027, December and January were slow", ["2027-01-01", "2027-12-01", "2027-01-01"]),
    ("For 2027, Q4 and Q1 targets are set", ["2027-01-01", "2027-10-01", "2027-01-01"]),
    ("Compare Q4 and Q1 this year", ["2026-10-01", "2026-01-01"]),
    ("December and January this year", ["2026-12-01", "2026-01-01"]),
    ("this year's Q4 and Q1", ["2026-10-01", "2026-01-01"]),
    ("Dec 2026 vs Jan", ["2026-12-01", "2026-01-01"]),
    ("December 2026 and March", ["2026-12-01", "2026-03-01"]),
    ("December 2026 and January 2026", ["2026-12-01", "2026-01-01"]),
    ("sales in December vs January 2027", ["2027-12-01", "2027-01-01"]),
    ("Q4 vs Q1 2027", ["2027-10-01", "2027-01-01"]),
    ("December 2027 and January 2027", ["2027-12-01", "2027-01-01"]),
    ("January and December 2027", ["2027-01-01", "2027-12-01"]),
    ("sales in November and January 2027", ["2027-11-01", "2027-01-01"]),
    ("Q1, Q2, Q3 and Q4 2027", ["2027-01-01", "2027-04-01", "2027-07-01", "2027-10-01"]),
    # A fiscal year's follow each other as they stand; spans had it right.
    ("Dec and Jan FY27", ["2026-12-01", "2027-01-01"]),
    ("December to January 2027", ["2026-12-01"]),
])  # fmt: skip
def test_what_stays_in_the_year_written(text: str, starts: list[str]):
    assert _starts(text) == starts


def test_on_a_fiscal_basis_the_months_are_still_the_calendar_years():
    fiscal = WranglerConfig(year_basis="fiscal")
    got = parse("December and January 2027", today=TODAY, config=fiscal)
    assert [str(m.start) for m in got] == ["2026-12-01", "2027-01-01"]
