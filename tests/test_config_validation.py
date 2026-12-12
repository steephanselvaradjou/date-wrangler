"""A configuration refuses what it cannot use when it is made, naming the setting.

Settings often arrive from a form, a file or another service. A bad one should fail here,
by name, not on the first request that happens to need it.
"""

from __future__ import annotations

import pytest

from date_wrangler import (
    Anchor,
    Basis,
    DateOrder,
    FiscalCalendar,
    MonthNumber,
    WranglerConfig,
    YearLabel,
)


@pytest.mark.parametrize("month", ["4", 4.0, True, None])
def test_fiscal_start_month_must_be_an_int(month):
    with pytest.raises(TypeError, match="start_month must be an int"):
        FiscalCalendar(month)


@pytest.mark.parametrize("month", [0, 13, -1])
def test_fiscal_start_month_must_be_a_month(month):
    with pytest.raises(ValueError, match="start_month must be 1-12"):
        FiscalCalendar(month)


def test_fiscal_label_must_be_a_year_label():
    with pytest.raises(TypeError, match="label_by must be a YearLabel"):
        FiscalCalendar(4, "end_year")  # type: ignore[arg-type]


@pytest.mark.parametrize(
    "preset,start",
    [
        (FiscalCalendar.india, 4),
        (FiscalCalendar.uk, 4),
        (FiscalCalendar.australia, 7),
        (FiscalCalendar.us_federal, 10),
        (FiscalCalendar.calendar, 1),
    ],
)
def test_fiscal_presets_start_where_they_say(preset, start):
    cal = preset()
    assert cal.start_month == start and cal.label_by is YearLabel.END_YEAR


@pytest.mark.parametrize(
    "field,value,message",
    [
        ("fiscal", 4, "fiscal must be a FiscalCalendar"),
        ("date_order", "dmy", "date_order must be a DateOrder"),
        ("anchor", "rolling", "anchor must be an Anchor"),
        ("month_number", 3, "month_number must be a MonthNumber"),
    ],
)
def test_config_refuses_a_setting_of_the_wrong_type(field, value, message):
    with pytest.raises(TypeError, match=message):
        WranglerConfig(**{field: value})


def test_config_needs_a_basis_for_bare_periods():
    with pytest.raises(ValueError, match="bare_period_basis cannot be None"):
        WranglerConfig(bare_period_basis=None)


@pytest.mark.parametrize("pivot", [-1, 100])
def test_config_two_digit_pivot_is_0_to_99(pivot):
    with pytest.raises(ValueError, match="two_digit_pivot must be 0-99"):
        WranglerConfig(two_digit_pivot=pivot)


@pytest.mark.parametrize("pivot", [0, 99])
def test_config_two_digit_pivot_takes_both_ends(pivot):
    assert WranglerConfig(two_digit_pivot=pivot).two_digit_pivot == pivot


@pytest.mark.parametrize("level", ["Strict", "loose", ""])
def test_config_strictness_is_one_of_three(level):
    with pytest.raises(ValueError, match="strictness must be strict/balanced/greedy"):
        WranglerConfig(strictness=level)


def test_config_takes_the_right_types():
    cfg = WranglerConfig(
        fiscal=FiscalCalendar(7), date_order=DateOrder.MDY, anchor=Anchor.ROLLING,
        month_number=MonthNumber.YEAR, bare_period_basis=Basis.FISCAL, strictness="strict",
    )
    assert cfg.fiscal.start_month == 7 and cfg.strictness == "strict"
