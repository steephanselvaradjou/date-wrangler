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


def test_config_weekend_given_as_a_list_is_kept_as_a_tuple():
    """REGRESSION: a list was kept as it came, so the configuration could not be hashed and
    was unequal to the same one given a tuple."""
    cfg = WranglerConfig(weekend=[4, 5])
    assert cfg.weekend == (4, 5) and cfg == WranglerConfig(weekend=(4, 5))
    assert hash(cfg) == hash(WranglerConfig(weekend=(4, 5)))


@pytest.mark.parametrize("field,value", [("weekend", 5), ("holidays", 5), ("holidays", None)])
def test_config_names_a_collection_that_is_not_one(field, value):
    with pytest.raises(TypeError, match=field):
        WranglerConfig(**{field: value})


@pytest.mark.parametrize("weekend", [(True,), (5, 6.0), ("sat",)])
def test_config_weekend_holds_weekday_numbers_only(weekend):
    with pytest.raises(ValueError, match="weekend must be weekdays 0-6"):
        WranglerConfig(weekend=weekend)


@pytest.mark.parametrize("pivot", ["68", None, 1.5, True])
def test_config_two_digit_pivot_must_be_a_whole_number(pivot):
    with pytest.raises(TypeError, match="two_digit_pivot must be an int"):
        WranglerConfig(two_digit_pivot=pivot)


@pytest.mark.parametrize("numbering", ["january_1", 1, None])
def test_config_week_numbering_must_be_one_of_its_values(numbering):
    with pytest.raises(TypeError, match="week_numbering must be a WeekNumbering"):
        WranglerConfig(week_numbering=numbering)


def test_config_week_start_is_not_a_bool():
    with pytest.raises(ValueError, match="week_starts_on must be 0-6"):
        WranglerConfig(week_starts_on=True)


@pytest.mark.parametrize("config", [{}, "fiscal", 4])
def test_parse_names_a_config_that_is_not_one(config):
    from date_wrangler import parse

    with pytest.raises(TypeError, match="config must be a WranglerConfig"):
        parse("Q1 2025", config=config)


def test_parse_takes_no_config_as_the_default():
    from datetime import date

    from date_wrangler import parse

    day = date(2026, 12, 12)
    assert parse("Q1 2025", today=day, config=None) == parse("Q1 2025", today=day)
