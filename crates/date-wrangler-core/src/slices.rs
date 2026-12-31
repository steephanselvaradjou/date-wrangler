//! A part of a period: its third week, second half, last Friday, first five days.

use crate::calendars::day_range;
use crate::config::Config;
use crate::date::{add_months, is_business_day, Date};
use crate::error::{Error, Result};
use crate::resolve::{a_date, ends_of, plus, range, shift};
use crate::spec::Part;
use crate::types::{Basis, DateRange, Grain};
use crate::vocab::{MONTH_DISPLAY, WEEKDAY_DISPLAY};

/// Days `first` to `last` of a month, both included. "1-15 March".
pub fn pick_day_span(r: DateRange, first: i64, last: i64) -> Result<DateRange> {
    let (from, to) = ends_of(&r, "cannot take days out of an unbounded range")?;
    let (start, end) = (plus(from, first - 1)?, plus(from, last)?);
    if end > to {
        let month = MONTH_DISPLAY[from.month() as usize - 1];
        let year = from.year();
        return Err(Error::unresolvable(format!("{month} {year:04} has no day {last}")));
    }
    range(start, end, Grain::Day, Basis::Calendar)
}

/// A run of whole units inside a period: "the first week of April", "the last 3 months of the year".
///
/// Counted from the start for a positive index and from the end for a negative one, so "the last
/// week of March" is its final seven days, 25-31 March, and needs no idea of which day a week begins
/// on. A run that would start outside the period is refused; one that only runs past its end is cut
/// there, as the fifth week of a 30-day month is.
pub fn pick_sub_period(
    r: &DateRange,
    (index, count, unit): (i64, i64, Grain),
) -> Result<DateRange> {
    let (from, to) = ends_of(r, "cannot take part of an unbounded range")?;
    if unit == Grain::Year {
        return Err(Error::unresolvable("cannot take a year out of a period"));
    }
    let (start, end) = if index > 0 {
        let start = shift(from, unit, index - 1)?;
        (start, shift(start, unit, count)?)
    } else {
        let end = shift(to, unit, index + 1)?;
        (shift(end, unit, -count)?, end)
    };
    if !(from <= start && start < to) {
        let unit = unit.name();
        return Err(Error::unresolvable(format!("{from}..{to} does not have that {unit}")));
    }
    range(start, end.min(to), unit, r.basis)
}

/// A period "to date": from its start up to and including today.
///
/// For the current period that is the period so far. For one that has already ended it runs on to
/// today, because that is what "to date" says: "revenue from March 2024 to date" is everything since
/// March 2024, not March 2024 alone. A period that has not started yet has nothing to date, and is
/// refused.
pub fn through_today(r: DateRange, today: Date) -> Result<DateRange> {
    let start = r.start.ok_or_else(|| {
        Error::unresolvable("a period with no start has nothing to count to date from")
    })?;
    if start > today {
        return Err(Error::unresolvable(format!(
            "the period starts on {start}, after today, so there is nothing to date yet"
        )));
    }
    r.between(Some(start), Some(plus(today, 1)?))
}

/// The same period, `offset` whole years away. "Q1 last year".
pub fn shift_years(r: DateRange, offset: i64) -> Result<DateRange> {
    let (start, end) = ends_of(&r, "cannot shift an unbounded range by a year")?;
    r.between(Some(add_months(start, 12 * offset)?), Some(add_months(end, 12 * offset)?))
}

/// How many whole months there are from `start` to `end`, or None if it is not a whole number.
fn whole_months(start: Date, end: Date) -> Option<i64> {
    let months = (end.year() - start.year()) * 12 + end.month() - start.month();
    (months > 0 && add_months(start, months).ok() == Some(end)).then_some(months)
}

/// A half or a third of a resolved period.
///
/// Divided by months where that comes out even, otherwise by days: "early 2024" should be January to
/// April, not the first 122 days, while "first half of March" has to be days because half a month is
/// not a month. Remainders go to the last piece, so the parts tile the period exactly rather than
/// leaving a day unaccounted for.
pub fn slice_part(r: DateRange, part: Part) -> Result<DateRange> {
    let (start, end) = ends_of(&r, "cannot take part of an unbounded range")?;
    let days = end.days_since(start);
    if days < 2 {
        return Err(Error::unresolvable("period is too short to divide"));
    }
    let (which, pieces) = match part {
        Part::FirstHalf => (0, 2),
        Part::SecondHalf => (1, 2),
        Part::Early => (0, 3),
        Part::Mid => (1, 3),
        Part::Late => (2, 3),
    };
    // A slice is no longer the grain it came out of: a third of a year is four months, so a month
    // is the bucket to group it by, not a year.
    let (grain, step) = match whole_months(start, end).filter(|months| months % pieces == 0) {
        Some(months) => (Grain::Month, months / pieces),
        None => (Grain::Day, days / pieces),
    };
    let cut = |n: i64| if n == pieces { Ok(end) } else { shift(start, grain, n * step) };
    range(cut(which)?, cut(which + 1)?, grain, r.basis)
}

/// "the early 1990s", "mid-1990s", "the late 90s". Early, mid and late are read as 0-3, 4-6 and 7-9
/// -- how "the early 1990s" is meant -- not as thirds of 3,652 days.
pub fn slice_decade(r: DateRange, part: Part) -> Result<DateRange> {
    let start = r.start;
    let start =
        start.ok_or_else(|| Error::unresolvable("cannot take part of an unbounded range"))?;
    let (first, last) = match part {
        Part::Early => (0, 4),
        Part::Mid => (4, 7),
        Part::Late => (7, 10),
        Part::FirstHalf => (0, 5),
        Part::SecondHalf => (5, 10),
    };
    let year = start.year();
    range(a_date(year + first, 1, 1)?, a_date(year + last, 1, 1)?, Grain::Year, r.basis)
}

/// From one weekday to another inside a week: "Monday to Friday last week".
pub fn pick_weekdays(r: DateRange, first: i64, last: i64) -> Result<DateRange> {
    let (from, to) = ends_of(&r, "cannot pick weekdays out of an unbounded range")?;
    let inside = |day: Option<Date>| day.filter(|day| *day >= from && *day < to);
    let start = inside(from.plus_days((first - from.weekday()).rem_euclid(7)));
    let end = to.plus_days(-1).and_then(|day| day.plus_days(-(day.weekday() - last).rem_euclid(7)));
    match (start, inside(end)) {
        (Some(start), Some(end)) if start <= end => {
            range(start, plus(end, 1)?, Grain::Day, Basis::Calendar)
        }
        _ => Err(Error::unresolvable(format!(
            "{} to {} does not run forward inside {from}..{to}",
            WEEKDAY_DISPLAY[first as usize], WEEKDAY_DISPLAY[last as usize]
        ))),
    }
}

/// One day inside a period. "1st of next month", "the last day of the month".
///
/// Positive counts from the start, negative from the end, matching the way people index in both
/// directions. There is no day zero.
pub fn pick_day(r: DateRange, index: i64) -> Result<DateRange> {
    let (from, to) = ends_of(&r, "cannot index into an unbounded range")?;
    if index == 0 {
        return Err(Error::unresolvable("there is no day 0 of a period; days count from 1"));
    }
    let target = if index > 0 { plus(from, index - 1)? } else { plus(to, index)? };
    if !(from <= target && target < to) {
        let why = format!("day {index} falls outside the period {from}..{to}");
        return Err(Error::unresolvable(why));
    }
    day_range(target)
}

/// The nth working day of a period. "the last business day of the month".
///
/// Month-end close, payroll cut-off and settlement dates are all phrased this way, and the calendar
/// last day is wrong for every one of them whenever it lands on a weekend.
pub fn pick_business_day(r: DateRange, index: i64, cfg: &Config) -> Result<DateRange> {
    let (from, to) = ends_of(&r, "cannot index into an unbounded range")?;
    if index == 0 {
        return Err(Error::unresolvable("there is no 0th business day of a period"));
    }
    let nth = index.unsigned_abs() as usize;
    let works = |day: &Date| is_business_day(*day, &cfg.weekend, &cfg.holidays);
    let days: Vec<Date> =
        (0..to.days_since(from)).filter_map(|n| from.plus_days(n)).filter(works).collect();
    if nth > days.len() {
        let has = days.len();
        let why = format!("{from}..{to} has {has} business days, not {nth}");
        return Err(Error::unresolvable(why));
    }
    day_range(if index > 0 { days[nth - 1] } else { days[days.len() - nth] })
}

/// The nth weekday of a period. "third Thursday of November", "last Friday".
///
/// `index` counts forward from 1 and backward from -1, like [`pick_day`]. Counting from the correct
/// end matters: a month holds four or five of any given weekday, so the last one is not the fourth.
pub fn pick_weekday(r: DateRange, index: i64, weekday: i64) -> Result<DateRange> {
    let (from, to) = ends_of(&r, "cannot index into an unbounded range")?;
    let target = match index {
        0 => return Err(Error::unresolvable("there is no 0th weekday of a period")),
        1.. => plus(plus(from, (weekday - from.weekday()).rem_euclid(7))?, 7 * (index - 1))?,
        _ => {
            let last = plus(to, -1)?;
            plus(plus(last, -(last.weekday() - weekday).rem_euclid(7))?, 7 * (index + 1))?
        }
    };
    if !(from <= target && target < to) {
        let nth = match index {
            -1 => "last".to_string(),
            1 => "1st".to_string(),
            2 => "2nd".to_string(),
            3 => "3rd".to_string(),
            0.. => format!("{index}th"),
            _ => format!("{}th-from-last", -index),
        };
        let name = WEEKDAY_DISPLAY[weekday as usize];
        return Err(Error::unresolvable(format!("there is no {nth} {name} in {from}..{to}")));
    }
    day_range(target)
}
