"""Texts that once raised, and declines that are told under the name of a rule."""

from __future__ import annotations

from datetime import date, datetime

import pytest

from date_wrangler import DateRange, Grain, WranglerConfig, diagnose, parse, substitute
from date_wrangler.config import FiscalCalendar


def test_a_declined_day_run_beside_a_rule_does_not_raise():
    cfg = WranglerConfig(fiscal=FiscalCalendar(1), bare_period_basis="fiscal",
                         two_digit_pivot=0, strictness="strict")  # fmt: skip
    for text in [" '02 TO1MAR", "'02 TO1MAR", " '02 to1mar"]:
        parse(text, today=date(2000, 1, 1), config=cfg)  # raised KeyError: 'days_month'


def test_a_declined_day_run_is_reported_under_its_rule():
    """The reason it was declined still reaches the caller, named for the rule."""
    found, diags = diagnose("15-1 March 2024", today=date(2026, 11, 16))
    assert not found
    assert [d.rule for d in diags] == ["day_span"]


def test_a_kelvin_sign_in_a_word_before_a_date_does_not_raise() -> None:
    """REGRESSION: "week of", its k a Kelvin sign, was looked up as written: KeyError."""
    assert [m.confidence for m in parse("the wee\u212a of last Monday")] == [
        m.confidence for m in parse("the week of last Monday")
    ]


@pytest.mark.parametrize("keep_text", [False, True])
def test_half_a_surrogate_pair_stays_as_it_was(keep_text: bool) -> None:
    """Text cut in the middle of an emoji holds one. The core cannot, and must not change it."""
    today, whole = date(2026, 11, 16), "\u00e9 \U0001f600 last week, \U0001f600"
    broken = whole.replace("\U0001f600", "\ud83d")
    for text in (whole, broken):
        (found,) = parse(text, today=today)
        assert text[slice(*found.span)] == "last week"
        after = "last week (WEEK)" if keep_text else "WEEK"
        assert substitute(
            text, today=today, keep_text=keep_text, formatter=lambda _: "WEEK"
        ) == text.replace("last week", after)


def test_a_moment_is_not_looked_for_in_days() -> None:
    """Its time would be left out without a word."""
    week = DateRange(date(2026, 11, 16), date(2026, 11, 23), Grain.WEEK)
    with pytest.raises(TypeError, match="date\\(\\)"):
        datetime(2026, 11, 16, 9) in week  # noqa: B015
