"""Counted weekdays ("two Fridays ago"), counts in words ("twenty-five days ago"), spans of
counts ("2 to 3 weeks ago"), ages ("older than 90 days") and shorthand ("L30D")."""

from __future__ import annotations

from datetime import date

import pytest

from date_wrangler import DateMatch, WranglerConfig, diagnose, parse

TODAY = date(2025, 6, 18)  # a Wednesday


def _show(found: list[DateMatch]) -> str:
    return "; ".join(f"{m.range.start or ''}..{m.range.end or ''}" for m in found)


def _read(text: str, today: date = TODAY) -> str:
    found = parse(text, today=today)
    assert all(text[slice(*m.span)] == m.text for m in found)
    assert all(m.confidence > 0.5 for m in found), text
    return _show(found)


def _flagged(text: str) -> str:
    (found,), notes = diagnose(text, today=TODAY)
    assert found.confidence == 0.5, text
    assert notes, text
    return _show([found])


# ---------------------------------------------------------------------------
# Counted weekdays
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        ("two Fridays ago", "2025-06-06..2025-06-07"),
        ("3 Mondays ago", "2025-06-02..2025-06-03"),
        ("one Friday ago", "2025-06-13..2025-06-14"),
        ("two weekends ago", "2025-06-07..2025-06-09"),
        ("three Sundays from now", "2025-07-06..2025-07-07"),
        ("two weekends from now", "2025-07-05..2025-07-07"),
    ],
)
def test_counted_weekdays(text: str, dates: str) -> None:
    assert _read(text) == dates


def test_two_fridays_ago_on_a_friday_is_a_fortnight_ago() -> None:
    assert _read("two Fridays ago", today=date(2025, 6, 20)) == "2025-06-06..2025-06-07"


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        ("the last 3 Mondays", "2025-06-02..2025-06-17"),
        ("last 2 weekends", "2025-06-07..2025-06-16"),
        ("the past two Fridays", "2025-06-06..2025-06-14"),
        ("next 3 Fridays", "2025-06-20..2025-07-05"),
    ],
)
def test_a_run_of_weekdays_is_its_whole_span_and_flagged(text: str, dates: str) -> None:
    assert _flagged(text) == dates


@pytest.mark.parametrize("text", ["last 3 Mondays in June", "last two Mondays of June"])
def test_some_of_a_months_weekdays_are_not_the_month(text: str) -> None:
    """REGRESSION: "last 3 Mondays in June" was the third Monday of June."""
    assert _flagged(text) == "2025-06-01..2025-07-01"


def test_the_third_monday_is_still_a_day() -> None:
    assert _read("3rd Monday of June 2025") == "2025-06-16..2025-06-17"


# ---------------------------------------------------------------------------
# Counts in words
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("words", "count"),
    [
        ("three", 3), ("thirteen", 13), ("twenty", 20), ("twenty-five", 25), ("ninety nine", 99),
        ("a hundred", 100), ("one hundred and eighty", 180), ("two hundred five", 205),
        ("twenty-a", None), ("hundred", None), ("one hundred and many", None), ("many", None),
    ],
)  # fmt: skip
def test_a_count_in_words(words: str, count: int | None) -> None:
    found = parse(f"{words} days ago", today=TODAY)
    whole = [m for m in found if m.text == f"{words} days ago"]
    assert [(TODAY - m.range.start).days for m in whole] == ([] if count is None else [count])


@pytest.mark.parametrize(
    ("words", "digits"),
    [
        ("twenty days ago", "20 days ago"),
        ("twenty-five days ago", "25 days ago"),
        ("one hundred and eighty days ago", "180 days ago"),
        ("last thirty days", "last 30 days"),
        ("next fifteen weeks", "next 15 weeks"),
        ("within ninety days", "within 90 days"),
        ("in forty-five days", "in 45 days"),
        ("twenty business days ago", "20 business days ago"),
        ("sixty days from 1 April 2025", "60 days from 1 April 2025"),
        ("twenty-one weeks after 1 January 2025", "21 weeks after 1 January 2025"),
        ("1 April 2025 + thirty days", "1 April 2025 + 30 days"),
        ("more than sixty days ago", "more than 60 days ago"),
    ],
)
def test_a_count_in_words_is_the_count(words: str, digits: str) -> None:
    assert _read(words) == _read(digits) != ""


# ---------------------------------------------------------------------------
# Spans of counts
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        ("2 to 3 weeks ago", "2025-05-26..2025-06-09"),
        ("2-3 weeks ago", "2025-05-26..2025-06-09"),
        ("2 - 3 weeks ago", "2025-05-26..2025-06-09"),
        ("two to three weeks ago", "2025-05-26..2025-06-09"),
        ("between 2 and 3 weeks ago", "2025-05-26..2025-06-09"),
        ("twenty to thirty days ago", "2025-05-19..2025-05-30"),
        ("3 to 5 business days ago", "2025-06-11..2025-06-14"),
        ("in 2-3 weeks", "2025-06-30..2025-07-14"),
        ("2 to 3 weeks from now", "2025-06-30..2025-07-14"),
        ("5 or 6 days ago", "2025-06-13..2025-06-14; 2025-06-12..2025-06-13"),
        # The first number is the chapter's.
        ("Chapter 2 - 3 weeks ago", "2025-05-26..2025-06-02"),
        ("Invoice 77 - 2 weeks ago", "2025-06-02..2025-06-09"),
    ],
)
def test_a_span_of_counts(text: str, dates: str) -> None:
    assert _read(text) == dates


def test_two_numbers_that_are_no_span_are_flagged() -> None:
    assert _flagged("room 12 or 3 weeks ago") == "2025-05-26..2025-06-02"


# ---------------------------------------------------------------------------
# Ages
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        ("older than 90 days", "..2025-03-20"),
        ("invoices older than 90 days", "..2025-03-20"),
        ("records older than 7 years", "..2018-06-18"),
        ("older than 7 years", "..2018-06-18"),
        ("newer than 30 days", "2025-05-20.."),
        ("more recent than 2 weeks", "2025-06-05.."),
        ("backups no older than 7 days", "2025-06-11.."),
        ("more than 90 days old", "..2025-03-20"),
        ("tickets at least 90 days old", "..2025-03-21"),
        ("newer than 1 March 2025", "2025-03-02.."),
        ("older than 1 March 2025", "..2025-03-01"),
    ],
)
def test_older_and_newer_than(text: str, dates: str) -> None:
    assert _read(text) == dates


@pytest.mark.parametrize(
    "text",
    [
        "my baby is older than 6 months", "you must be older than 18 years",
        "at least 18 years old", "over 65 years old", "patients older than 90 days",
        "the building is more than 100 years old",
    ],
)  # fmt: skip
def test_somebodys_age_is_no_date(text: str) -> None:
    found, notes = diagnose(text, today=TODAY)
    assert found == []
    assert "age" in notes[0].reason


@pytest.mark.parametrize(
    "text", ["backups that aren't older than 7 days", "not placed more than 30 days ago"]
)
def test_the_other_side_of_a_limit_is_flagged(text: str) -> None:
    _flagged(text)


# ---------------------------------------------------------------------------
# Shorthand
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("short", "words"),
    [
        ("L30D", "last 30 days"), ("L7D", "last 7 days"), ("T90D", "last 90 days"),
        ("L4W", "last 4 weeks"), ("L4Q", "last 4 quarters"), ("L5Y", "last 5 years"),
        ("L3M", "last 3 months"),
    ],
)  # fmt: skip
@pytest.mark.parametrize("basis", ["calendar", "fiscal"])
def test_trailing_shorthand(short: str, words: str, basis: str) -> None:
    cfg = WranglerConfig(year_basis=basis)
    got, want = (parse(t, today=TODAY, config=cfg) for t in (short, words))
    assert _show(got) == _show(want) != ""


@pytest.mark.parametrize("text", ["L1D cache", "L2D", "T10Y yield", "L0D", "Mississauga L4W 1S9"])
def test_other_codes_are_not_shorthand(text: str) -> None:
    assert parse(text, today=TODAY) == []


# ---------------------------------------------------------------------------
# The same words beside something that changes them
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        # REGRESSION: the count of the weekday was lost, and it was three days after last Monday.
        ("3 days after two Mondays ago", "2025-06-12..2025-06-13"),
        ("3 days after the Monday before last", "2025-06-12..2025-06-13"),
        ("the day before two Fridays ago", "2025-06-05..2025-06-06"),
        ("a week after two Mondays ago", "2025-06-16..2025-06-17"),
        ("2 days before 3 Fridays from now", "2025-07-02..2025-07-03"),
        ("3 business days after two Mondays ago", "2025-06-12..2025-06-13"),
        ("one hundred and eighty days from 1 April", "2025-09-28..2025-09-29"),
        ("records older than 2 weeks before 1 May", "..2025-04-17"),
        ("delete files older than 30 days from the server", "..2025-05-19"),
        ("sales from 2 to 3 weeks ago", "2025-05-26..2025-06-09"),
        ("it shipped 2-3 weeks ago", "2025-05-26..2025-06-09"),
        ("patient records older than 7 years", "..2018-06-18"),
        ("He deleted emails older than 30 days", "..2025-05-19"),
        ("Backups must be at least 30 days old", "..2025-05-20"),
        ("Older than 5 years.", "..2020-06-18"),
    ],
)
def test_what_is_beside_a_count_is_read_with_it(text: str, dates: str) -> None:
    assert _read(text) == dates


@pytest.mark.parametrize(
    ("text", "dates"),
    [
        ("since 2 to 3 weeks ago", "2025-05-26..2025-06-02"),
        ("more than 2-3 weeks ago", "2025-05-26..2025-06-02"),
        ("since two or three days ago", "2025-06-15..2025-06-16"),
        ("up to 5 or 6 days ago", "2025-06-12..2025-06-13"),
        ("Changed the retention from 30 to 90 days ago", "2025-03-20..2025-03-21"),
        ("Upgrade from version 2 to 3 days ago", "2025-06-15..2025-06-16"),
        ("I moved room 4 to 5 days ago", "2025-06-13..2025-06-14"),
        ("Gate 4 or 5 days ago", "2025-06-13..2025-06-14"),
        ("Table 7, 8 or 9 days ago", "2025-06-09..2025-06-10"),
        ("more than two Fridays ago", "2025-06-06..2025-06-07"),
        ("at least 3 Mondays ago", "2025-06-02..2025-06-03"),
        ("older than 90 days from 1 April", "2025-06-30..2025-07-01"),
    ],
)
def test_a_count_whose_other_words_are_not_read_is_flagged(text: str, dates: str) -> None:
    assert _flagged(text) == dates


@pytest.mark.parametrize(
    "text",
    [
        "Delete accounts of users older than 18 years",
        "Must be at least 8 weeks old before rehoming.",
        "I have 2 Fridays back to back",
        "I want my 2 Fridays back",
        "Part no. L30D is out of stock",
        "SKU-L30D",
        "Sensor L90D failed",
        "The L100D rating of the pallet",
        "Unit L4W in Mississauga",
        "12 King St, Mississauga ON L5Y",
        "L4W-1S9",
        "Use a L25W lamp",
        "orders for L30D brackets",
        "l3d printing",
    ],
)
def test_what_is_no_date_is_not_read(text: str) -> None:
    assert parse(text, today=TODAY) == []


@pytest.mark.parametrize(
    "text",
    ["revenue L30D", "Show me L30D revenue", "sales for L30D by region", "Revenue (L30D)",
     "active users over the L30D", "TTM vs L30D"],
)  # fmt: skip
def test_shorthand_beside_a_figure_is_read(text: str) -> None:
    assert _read(text).endswith("2025-05-19..2025-06-18")
