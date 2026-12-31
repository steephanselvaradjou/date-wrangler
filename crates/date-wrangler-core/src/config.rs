//! Everything that is a choice and not a fact: which month a fiscal year starts in, how
//! `03/04/2024` is read, which days are a weekend.

use std::collections::BTreeSet;
use std::fmt;

use crate::date::{Date, DEFAULT_WEEKEND};
use crate::error::{Error, Result};
use crate::types::{Anchor, Basis};
use crate::vocab::MONTH_DISPLAY;

named! {
    /// How to read a date of numbers alone, such as `03/04/2024`: 3 April to most of the world and
    /// 4 March in the US. What can only be read one way -- ISO, or a part above 12 -- is read so.
    #[derive(Default)]
    DateOrder {
        #[default]
        Dmy = "DMY",
        Mdy = "MDY",
        Ymd = "YMD",
    }
}

named! {
    /// What two digits after a month's name are, as in `jan 24`: the day in prose, and the year in a
    /// list such as "jan 24, feb 24, mar 24". One digit or an ending (`jan 24th`) is always a day, and
    /// an apostrophe, four digits or anything above 31 a year.
    #[derive(Default)]
    MonthNumber {
        #[default]
        Day = "day",
        Year = "year",
    }
}

named! {
    /// Which week is week 1: `week 10 of 2026`.
    ///
    /// ISO weeks run from Monday to Sunday, and week 1 has the year's first Thursday. Otherwise it is
    /// the one with 1 January, and weeks start on `week_starts_on`, as in the US and in Excel's
    /// `WEEKNUM`. `2026-W10`, `CW10`, `KW 10` and `ISO week 10` are ISO weeks under either.
    #[derive(Default)]
    WeekNumbering {
        #[default]
        Iso = "iso",
        January1 = "january_1",
    }
}

named! {
    /// Which calendar year a fiscal year is named after. With a start in April, FY2024 is April 2023
    /// to March 2024 by its end (India, the UK, Australia), and begins in 2024 by its start.
    #[derive(Default)]
    YearLabel {
        #[default]
        EndYear = "end_year",
        StartYear = "start_year",
    }
}

named! {
    /// How eagerly the bare name of a month is taken for one: "strict" needs a year or another sign
    /// of a period, and "greedy" takes any.
    #[derive(Default)]
    Strictness {
        Strict = "strict",
        #[default]
        Balanced = "balanced",
        Greedy = "greedy",
    }
}

/// The fiscal year: when it starts, and which year names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FiscalCalendar {
    start_month: i64,
    label_by: YearLabel,
}

impl Default for FiscalCalendar {
    fn default() -> FiscalCalendar {
        FiscalCalendar { start_month: 4, label_by: YearLabel::EndYear }
    }
}

impl FiscalCalendar {
    pub fn new(start_month: i64, label_by: YearLabel) -> Result<FiscalCalendar> {
        if !(1..=12).contains(&start_month) {
            return Err(Error::value(format!(
                "FiscalCalendar.start_month must be 1-12, got {start_month}"
            )));
        }
        Ok(FiscalCalendar { start_month, label_by })
    }

    /// April to March, named by its end, as in the UK.
    pub fn india() -> FiscalCalendar {
        FiscalCalendar::default()
    }

    pub fn uk() -> FiscalCalendar {
        FiscalCalendar::default()
    }

    /// July to June.
    pub fn australia() -> FiscalCalendar {
        FiscalCalendar { start_month: 7, ..FiscalCalendar::default() }
    }

    /// October to September.
    pub fn us_federal() -> FiscalCalendar {
        FiscalCalendar { start_month: 10, ..FiscalCalendar::default() }
    }

    pub fn calendar() -> FiscalCalendar {
        FiscalCalendar { start_month: 1, ..FiscalCalendar::default() }
    }

    pub fn start_month(&self) -> i64 {
        self.start_month
    }

    pub fn label_by(&self) -> YearLabel {
        self.label_by
    }

    /// Whether the fiscal year is the calendar year.
    pub fn is_calendar_aligned(&self) -> bool {
        self.start_month == 1
    }

    pub fn end_month(&self) -> i64 {
        if self.start_month == 1 {
            12
        } else {
            self.start_month - 1
        }
    }
}

impl fmt::Display for FiscalCalendar {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let month = &MONTH_DISPLAY[self.start_month as usize - 1][..3];
        write!(f, "FY starts {month}, labelled by {}", self.label_by.name())
    }
}

/// How dates are read. Passed with each call, so that one program can serve several companies.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Config {
    pub fiscal: FiscalCalendar,
    /// What `year_basis` is where that is not set.
    pub bare_period_basis: Basis,
    /// For a period "of" a year alone, "Q1 of 2024": None takes `year_basis`.
    pub of_year_basis: Option<Basis>,
    /// **The** setting for all that does not say fiscal or calendar: "2024", "Q4 2024", "Q1",
    /// "last quarter", "YTD". "FY2024" and "fiscal Q3" are fiscal, and "CY2024" is not, whatever
    /// this is.
    pub year_basis: Option<Basis>,
    /// Where the edges of "last month" are, if the words do not say.
    pub anchor: Anchor,
    pub date_order: DateOrder,
    pub month_number: MonthNumber,
    /// Two digits up to this are a year 20xx, and above it 19xx.
    pub two_digit_pivot: i64,
    /// Monday is 0 and Sunday 6.
    pub week_starts_on: i64,
    pub week_numbering: WeekNumbering,
    /// The days that are not worked, Monday being 0.
    pub weekend: Vec<i64>,
    /// Given and never guessed: see `is_business_day`.
    pub holidays: BTreeSet<Date>,
    pub strictness: Strictness,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            fiscal: FiscalCalendar::default(),
            bare_period_basis: Basis::Calendar,
            of_year_basis: None,
            year_basis: None,
            anchor: Anchor::Anchored,
            date_order: DateOrder::Dmy,
            month_number: MonthNumber::Day,
            two_digit_pivot: 68,
            week_starts_on: 0,
            week_numbering: WeekNumbering::Iso,
            weekend: DEFAULT_WEEKEND.to_vec(),
            holidays: BTreeSet::new(),
            strictness: Strictness::Balanced,
        }
    }
}

impl Config {
    /// Whether every setting can be, by name if one cannot.
    pub fn check(&self) -> Result<()> {
        if !(0..=6).contains(&self.week_starts_on) {
            return Err(Error::value(format!(
                "WranglerConfig.week_starts_on must be 0-6 (0=Monday), got {}",
                self.week_starts_on
            )));
        }
        if !self.weekend.iter().all(|d| (0..=6).contains(d)) {
            return Err(Error::value(format!(
                "WranglerConfig.weekend must be weekdays 0-6, got {:?}",
                self.weekend
            )));
        }
        if self.weekend.iter().collect::<BTreeSet<_>>().len() >= 7 {
            return Err(Error::value("WranglerConfig.weekend must leave at least one working day"));
        }
        if !(0..=99).contains(&self.two_digit_pivot) {
            return Err(Error::value(format!(
                "WranglerConfig.two_digit_pivot must be 0-99, got {}",
                self.two_digit_pivot
            )));
        }
        Ok(())
    }

    /// `year_basis`, or what stands for it.
    pub fn effective_year_basis(&self) -> Basis {
        self.year_basis.unwrap_or(self.bare_period_basis)
    }

    /// `of_year_basis`, or what stands for it.
    pub fn effective_of_year_basis(&self) -> Basis {
        self.of_year_basis.unwrap_or_else(|| self.effective_year_basis())
    }
}
