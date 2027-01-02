//! A day of the calendar, and month and working-day arithmetic on it.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use crate::error::{Error, Result};

pub const MIN_YEAR: i64 = 1;
pub const MAX_YEAR: i64 = 9999;

/// A day from 1 January of year 1 to 31 December 9999, in the calendar used today.
///
/// It is written and read as `2026-03-01`, which the crates for dates and times read too.
///
/// ```
/// use date_wrangler::Date;
///
/// let day: Date = "2026-03-01".parse()?;
/// assert_eq!((day.year(), day.month(), day.day()), (2026, 3, 1));
/// assert_eq!(day.plus_days(-1).unwrap().to_string(), "2026-02-28");
/// # Ok::<(), date_wrangler::Error>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: i16,
    month: u8,
    day: u8,
}

fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

pub fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The days before `year` begins, counted from year 1.
fn days_before_year(year: i64) -> i64 {
    let y = year - 1;
    y * 365 + y / 4 - y / 100 + y / 400
}

impl Date {
    /// 1 January of year 1.
    pub const MIN: Date = Date { year: 1, month: 1, day: 1 };
    /// 31 December 9999.
    pub const MAX: Date = Date { year: 9999, month: 12, day: 31 };

    /// None if there is no such day.
    pub fn new(year: i64, month: i64, day: i64) -> Option<Date> {
        let known = (MIN_YEAR..=MAX_YEAR).contains(&year) && (1..=12).contains(&month);
        if !known || !(1..=days_in_month(year, month)).contains(&day) {
            return None;
        }
        Some(Date { year: year as i16, month: month as u8, day: day as u8 })
    }

    /// The year, from 1 to 9999.
    pub fn year(self) -> i64 {
        self.year.into()
    }

    /// The month, from 1 to 12.
    pub fn month(self) -> i64 {
        self.month.into()
    }

    /// The day of the month, from 1.
    pub fn day(self) -> i64 {
        self.day.into()
    }

    /// The number of the day, 1 January of year 1 being 1.
    pub(crate) fn ordinal(self) -> i64 {
        let (year, month) = (self.year(), self.month());
        let before: i64 = (1..month).map(|m| days_in_month(year, m)).sum();
        days_before_year(year) + before + self.day()
    }

    pub(crate) fn from_ordinal(ordinal: i64) -> Option<Date> {
        if !(1..=Date::MAX.ordinal()).contains(&ordinal) {
            return None;
        }
        // 400 years have 146,097 days, so this is the year or one of the two after it.
        let mut year = ordinal * 400 / 146_097 + 2;
        while days_before_year(year) >= ordinal {
            year -= 1;
        }
        let mut day = ordinal - days_before_year(year);
        let mut month = 1;
        while day > days_in_month(year, month) {
            day -= days_in_month(year, month);
            month += 1;
        }
        Date::new(year, month, day)
    }

    /// The day `days` later, or None past either end of the calendar.
    pub fn plus_days(self, days: i64) -> Option<Date> {
        Date::from_ordinal(self.ordinal().checked_add(days)?)
    }

    /// How many days later this is than `other`.
    pub fn days_since(self, other: Date) -> i64 {
        self.ordinal() - other.ordinal()
    }

    /// Monday is 0 and Sunday 6.
    pub fn weekday(self) -> i64 {
        (self.ordinal() + 6) % 7
    }
}

impl fmt::Display for Date {
    /// As ISO 8601 has it: `2026-03-01`.
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl fmt::Debug for Date {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl FromStr for Date {
    type Err = Error;

    fn from_str(text: &str) -> Result<Date> {
        let wrong = || Error::value(format!("not a date written as YYYY-MM-DD: {text:?}"));
        let bytes = text.as_bytes();
        let shape = |(i, b): (usize, &u8)| {
            if i == 4 || i == 7 {
                *b == b'-'
            } else {
                b.is_ascii_digit()
            }
        };
        if bytes.len() != 10 || !bytes.iter().enumerate().all(shape) {
            return Err(wrong());
        }
        let number = |part: &str| part.parse::<i64>().unwrap_or(0);
        Date::new(number(&text[..4]), number(&text[5..7]), number(&text[8..])).ok_or_else(wrong)
    }
}

/// `year`, if a date can have it, so that a typing error is told and does not get further.
pub fn check_year(year: i64, what: impl fmt::Display) -> Result<i64> {
    if (MIN_YEAR..=MAX_YEAR).contains(&year) {
        return Ok(year);
    }
    Err(Error::overflow(format!(
        "{what} resolves to year {year}, outside the supported range {MIN_YEAR}-{MAX_YEAR}"
    )))
}

/// `day` moved by `n` months, to the last day of a month that is too short.
pub fn add_months(day: Date, n: i64) -> Result<Date> {
    let total = day.month() - 1 + n;
    let (year, month) = (day.year() + total.div_euclid(12), total.rem_euclid(12) + 1);
    if !(MIN_YEAR..=MAX_YEAR).contains(&year) {
        check_year(year, format_args!("{day} + {n} months"))?;
    }
    let last = days_in_month(year, month);
    Ok(Date { year: year as i16, month: month as u8, day: day.day().min(last) as u8 })
}

/// Saturday and Sunday.
pub const DEFAULT_WEEKEND: [i64; 2] = [5, 6];

/// Whether `day` is a working day. Holidays are given and never guessed: which days are holidays
/// depends on a country, a region, an industry and sometimes one company.
pub fn is_business_day(day: Date, weekend: &[i64], holidays: &BTreeSet<Date>) -> bool {
    !weekend.contains(&day.weekday()) && !holidays.contains(&day)
}

/// `day` moved by `n` working days, landing on one. With 0 it goes on to the next one if `day` is
/// none, which is what "the next business day" means when asked on a Saturday.
pub fn add_business_days(
    day: Date,
    n: i64,
    weekend: &[i64],
    holidays: &BTreeSet<Date>,
) -> Result<Date> {
    let step = if n >= 0 { 1 } else { -1 };
    let mut left = n.abs();
    let mut now = day;
    if left == 0 {
        while !is_business_day(now, weekend, holidays) {
            now = on_the_calendar(now.plus_days(1))?;
        }
        return Ok(now);
    }
    while left > 0 {
        now = on_the_calendar(now.plus_days(step))?;
        if is_business_day(now, weekend, holidays) {
            left -= 1;
        }
    }
    Ok(now)
}

/// A weekend of all seven days would walk off the calendar otherwise.
fn on_the_calendar(day: Option<Date>) -> Result<Date> {
    let day = day.ok_or_else(|| Error::overflow("date value out of range"))?;
    if (MIN_YEAR + 1..MAX_YEAR).contains(&day.year()) {
        return Ok(day);
    }
    Err(Error::overflow(
        "business-day arithmetic ran off the supported calendar; check that `weekend` \
         leaves at least one working day",
    ))
}

/// The working days from `start` up to and without `end`, counted by whole weeks, so a decade
/// costs no more than a fortnight.
pub fn count_business_days(
    start: Date,
    end: Date,
    weekend: &[i64],
    holidays: &BTreeSet<Date>,
) -> i64 {
    if end <= start {
        return 0;
    }
    let days = end.days_since(start);
    let off: BTreeSet<i64> = weekend.iter().map(|d| d.rem_euclid(7)).collect();
    let mut total = days / 7 * (7 - off.len() as i64);
    for i in 0..days % 7 {
        if !weekend.contains(&((start.weekday() + i) % 7)) {
            total += 1;
        }
    }
    let lost = holidays.range(start..end).filter(|h| !weekend.contains(&h.weekday()));
    total - lost.count() as i64
}
