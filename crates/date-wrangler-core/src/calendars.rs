//! The days of every period, on the calendar and in the fiscal year.
//!
//! The *label* of a fiscal year and a calendar year are different kinds of number, and are never
//! taken for each other here: that is how a bare "Q1" ends up in the wrong year.

use crate::config::{FiscalCalendar, YearLabel};
pub use crate::date::{
    add_business_days, add_months, count_business_days, is_business_day, DEFAULT_WEEKEND,
};
use crate::date::{check_year, Date};
use crate::error::{Error, Result};
use crate::types::{Basis, DateRange, Grain};

/// How far the label of a fiscal year is ahead of the year in which it starts.
fn label_offset(cal: &FiscalCalendar) -> i64 {
    i64::from(!cal.is_calendar_aligned() && cal.label_by() == YearLabel::EndYear)
}

fn first_of(year: i64, month: i64) -> Date {
    Date::new(year, month, 1).expect("a year and a month that were checked")
}

/// The first day of the fiscal year named `label`.
pub fn fiscal_year_start(label: i64, cal: &FiscalCalendar) -> Result<Date> {
    let year = check_year(label - label_offset(cal), format_args!("fiscal year {label}"))?;
    Ok(first_of(year, cal.start_month()))
}

/// The label of the fiscal year that `day` is in.
pub fn fiscal_year_of(day: Date, cal: &FiscalCalendar) -> i64 {
    day.year() - i64::from(day.month() < cal.start_month()) + label_offset(cal)
}

/// The calendar year in which `month` of the fiscal year named `label` is.
pub fn calendar_year_of(month: i64, label: i64, cal: &FiscalCalendar) -> Result<i64> {
    let start = fiscal_year_start(label, cal)?;
    Ok(start.year() + i64::from(month < start.month()))
}

fn months_from(start: Date, months: i64, grain: Grain, basis: Basis) -> Result<DateRange> {
    Ok(DateRange::of(Some(start), Some(add_months(start, months)?), grain, basis))
}

fn start_of_year(label: i64, cal: &FiscalCalendar, basis: Basis) -> Result<Date> {
    if basis == Basis::Fiscal {
        return fiscal_year_start(label, cal);
    }
    Ok(first_of(check_year(label, format_args!("year {label}"))?, 1))
}

/// The year named `label`.
pub fn year_range(label: i64, cal: &FiscalCalendar, basis: Basis) -> Result<DateRange> {
    months_from(start_of_year(label, cal, basis)?, 12, Grain::Year, basis)
}

/// Half 1 or 2 of the year named `label`.
pub fn half_range(label: i64, half: i64, cal: &FiscalCalendar, basis: Basis) -> Result<DateRange> {
    if !(1..=2).contains(&half) {
        return Err(Error::value(format!("half must be 1 or 2, got {half}")));
    }
    // The whole year is on the calendar, or none of it is.
    let year = year_range(label, cal, basis)?;
    let start = add_months(year.start.unwrap_or(Date::MIN), 6 * (half - 1))?;
    months_from(start, 6, Grain::Half, basis)
}

/// Q1 to Q4, counted from the start of the year: with a start in April, Q1 is April to June.
pub fn quarter_range(
    label: i64,
    quarter: i64,
    cal: &FiscalCalendar,
    basis: Basis,
) -> Result<DateRange> {
    if !(1..=4).contains(&quarter) {
        return Err(Error::value(format!("quarter must be 1-4, got {quarter}")));
    }
    let year = year_range(label, cal, basis)?;
    let start = add_months(year.start.unwrap_or(Date::MIN), 3 * (quarter - 1))?;
    months_from(start, 3, Grain::Quarter, basis)
}

/// A month of the calendar. There is no fiscal one.
pub fn month_range(year: i64, month: i64) -> Result<DateRange> {
    if !(1..=12).contains(&month) {
        return Err(Error::value(format!("month must be 1-12, got {month}")));
    }
    check_year(year, format_args!("{year}-{month:02}"))?;
    months_from(first_of(year, month), 1, Grain::Month, Basis::Calendar)
}

/// The month at `index` of a fiscal year: with a start in April, the 12th of FY2026 is March 2026.
pub fn fiscal_month_range(label: i64, index: i64, cal: &FiscalCalendar) -> Result<DateRange> {
    if !(1..=12).contains(&index) {
        return Err(Error::value(format!("fiscal month index must be 1-12, got {index}")));
    }
    let start = add_months(fiscal_year_start(label, cal)?, index - 1)?;
    months_from(start, 1, Grain::Month, Basis::Fiscal)
}

fn off_the_calendar() -> Error {
    Error::overflow("date value out of range")
}

fn days_from(start: Date, days: i64, grain: Grain) -> Result<DateRange> {
    let end = start.plus_days(days).ok_or_else(off_the_calendar)?;
    Ok(DateRange::of(Some(start), Some(end), grain, Basis::Calendar))
}

/// The week that `day` is in. Weeks start on a Monday with 0, and on a Sunday with 6.
pub fn week_range(day: Date, week_starts_on: i64) -> Result<DateRange> {
    if !(0..=6).contains(&week_starts_on) {
        return Err(Error::value(format!("week_starts_on must be 0-6, got {week_starts_on}")));
    }
    let back = (day.weekday() - week_starts_on).rem_euclid(7);
    days_from(day.plus_days(-back).ok_or_else(off_the_calendar)?, 7, Grain::Week)
}

/// A week by its number in ISO 8601, which runs from Monday to Sunday whatever weeks start on
/// elsewhere. Its year is not the calendar's: 2026-W01 begins on 29 December 2025, and some years
/// have a week 53. A week that a year has not is refused.
pub fn iso_week_range(iso_year: i64, week: i64) -> Result<DateRange> {
    if !(1..=53).contains(&week) {
        return Err(Error::value(format!("ISO week must be 1-53, got {week}")));
    }
    check_year(iso_year, format_args!("{iso_year}-W{week:02}"))?;
    let none = || Error::overflow(format!("{iso_year} has no week {week}"));
    let first = monday_of_week_1(iso_year);
    let start = first + 7 * (week - 1);
    if week == 53 && start >= monday_of_week_1(iso_year + 1) {
        return Err(none());
    }
    days_from(Date::from_ordinal(start).ok_or_else(none)?, 7, Grain::Week)
}

/// Its number among all days. The 4th of January is always in week 1.
fn monday_of_week_1(year: i64) -> i64 {
    let before = |y: i64| (y - 1) * 365 + (y - 1) / 4 - (y - 1) / 100 + (y - 1) / 400;
    let fourth = before(year) + 4;
    fourth - (fourth + 6) % 7
}

/// Week `week` of `year`, where week 1 is the one with 1 January. A week that would open in the
/// next year is refused.
pub fn numbered_week_range(year: i64, week: i64, week_starts_on: i64) -> Result<DateRange> {
    if !(1..=54).contains(&week) {
        return Err(Error::value(format!("week must be 1-54, got {week}")));
    }
    check_year(year, format_args!("week {week} of {year}"))?;
    let off = || Error::overflow(format!("week {week} of {year} is off the calendar"));
    let first = match week_range(first_of(year, 1), week_starts_on) {
        Err(e) if e.kind() == crate::error::ErrorKind::Overflow => return Err(off()),
        other => other?.start.unwrap_or(Date::MIN),
    };
    let start = first.plus_days(7 * (week - 1)).ok_or_else(off)?;
    if start.year() > year {
        return Err(Error::overflow(format!("{year} has no week {week}")));
    }
    days_from(start, 7, Grain::Week).map_err(|_| off())
}

/// One day.
pub fn day_range(day: Date) -> Result<DateRange> {
    days_from(day, 1, Grain::Day)
}
