//! What a rule recognised, before any dates are worked out.
//!
//! That happens in `resolve.rs`, once today and the settings are known. Keeping the two apart lets
//! both ends of a span agree on a year and a basis first.

use std::hash::{Hash, Hasher};

use crate::types::{Anchor, Basis, Grain, Mod};

/// A slice of a period: "first half of March", "late 2024". Early, mid and late are thirds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Early,
    Mid,
    Late,
    FirstHalf,
    SecondHalf,
}

/// What sort of thing a rule recognised.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// 2024-03-15, 15 Jan 2024
    AbsDay,
    /// March 2024, March
    AbsMonth,
    /// Q1 2024, first quarter
    AbsQuarter,
    /// H1 FY25
    AbsHalf,
    /// FY24, CY2024, 2024
    AbsYear,
    /// "the third month of FY24"
    FiscalMonth,
    /// last 3 months, next 2 quarters
    Relative,
    /// "3 months ago": one period, not a span of three
    Ago,
    /// this month, current quarter
    ThisPeriod,
    /// today, yesterday, tomorrow
    DayKeyword,
    /// YTD, MTD, QTD
    ToDate,
    /// last Monday, next Friday
    Weekday,
    /// "quarter ending June 2024": a period fixed by its end
    PeriodEnding,
    /// this weekend, next weekend
    Weekend,
    /// the 1990s
    Decade,
    /// 2026-W42, week 42
    IsoWeek,
    /// week 42, counted from the week that holds 1 January
    NumberedWeek,
}

/// A recognised period. None in `year` or `basis` means "not stated": a later stage fills it in
/// from the other end of a span, or from the settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spec {
    pub kind: Kind,
    pub year: Option<i64>,
    pub month: Option<i64>,
    pub day: Option<i64>,
    /// Quarter 1-4, half 1-2, fiscal month 1-12.
    pub index: Option<i64>,
    /// The 3 of "last 3 months".
    pub count: Option<i64>,
    pub unit: Option<Grain>,
    /// -1 past, 1 future.
    pub direction: i64,
    pub basis: Option<Basis>,
    pub modifier: Option<Mod>,
    pub confidence: f64,
    /// Whole years to shift the resolved period by: "Q1 last year" is -1. Kept apart from `year`
    /// because a fiscal quarter's year is a *label*, not a number to subtract from.
    pub year_offset: Option<i64>,
    /// A slice of the period and not all of it: "first half of March".
    pub part: Option<Part>,
    /// One day inside the period: "1st of next month". Below 0 it counts back from the end.
    pub day_of_period: Option<i64>,
    /// "third Thursday of November" is `(3, 3)`, and "last Friday of the month" `(-1, 4)`.
    pub nth_weekday: Option<(i64, i64)>,
    /// The Saturday picked by `nth_weekday` and the Sunday after it: "the first weekend of March".
    pub whole_weekend: bool,
    /// Count working days and not calendar days: "5 business days ago".
    pub business: bool,
    /// Land on a working day when picking one out of a period: "the last business day of the
    /// month". Apart from `business`, since the period here can itself be relative, and one flag
    /// read both ways turned "first working day of next month" into the next working day.
    pub pick_business_day: bool,
    /// "this year to date", "Q3 to date": from the start of the period up to and with today.
    pub through_today: bool,
    /// The first and last day of a run inside a month: "1-15 March".
    pub day_span: Option<(i64, i64)>,
    /// A run of whole units inside the period: "the first week of April" is `(1, 1, Week)`, and
    /// "the last 3 months of the year" `(-1, 3, Month)`.
    pub sub_period: Option<(i64, i64, Grain)>,
    /// The period of this grain that holds the date: "the week of 5 October".
    pub within: Option<Grain>,
    /// The seven days from the date: "week commencing 5 October".
    pub week_from: bool,
    /// A weekday written with the date, "Friday, 15 March 2024", to check it with.
    pub weekday: Option<i64>,
    /// Move the resolved period by whole units: "3 days before 15 March" is `(-3, Day)`.
    pub shift: Option<(i64, Grain)>,
    /// The nearest such month to today: -1 the last one, 0 this year's, 1 the next one.
    pub nearest: Option<i64>,
    /// The first and last weekday of a run inside a week: "Monday to Friday last week".
    pub weekday_span: Option<(i64, i64)>,
    /// None takes the settings. Only relative periods can roll.
    pub anchor: Option<Anchor>,
    /// Bounded by "since", which points to the past: with no year written, the latest such month
    /// or day that has begun. "from", "after" and the rest may point either way.
    pub since: bool,
}

/// A confidence is always a number.
impl Eq for Spec {}

impl Hash for Spec {
    /// Of what tells one period from another, most often.
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.kind, self.year, self.month, self.day, self.index).hash(state);
        (self.count, self.unit, self.direction, self.year_offset).hash(state);
    }
}

impl Spec {
    pub fn new(kind: Kind) -> Spec {
        Spec {
            kind,
            year: None,
            month: None,
            day: None,
            index: None,
            count: None,
            unit: None,
            direction: -1,
            basis: None,
            modifier: None,
            confidence: 1.0,
            year_offset: None,
            part: None,
            day_of_period: None,
            nth_weekday: None,
            whole_weekend: false,
            business: false,
            pick_business_day: false,
            through_today: false,
            day_span: None,
            sub_period: None,
            within: None,
            week_from: false,
            weekday: None,
            shift: None,
            nearest: None,
            weekday_span: None,
            anchor: None,
            since: false,
        }
    }

    /// Whether it says which year it is in: "Q1 2024", or "Q1 last year".
    pub fn names_a_year(&self) -> bool {
        self.year.is_some() || self.year_offset.is_some()
    }

    /// The same, but for "this year", which says no more than leaving the year out does.
    pub fn names_another_year(&self) -> bool {
        self.year.is_some() || self.year_offset.unwrap_or(0) != 0
    }

    /// Whether the period moves with today, and so cannot take a year.
    pub fn is_relative(&self) -> bool {
        self.nearest.is_some()
            || matches!(
                self.kind,
                Kind::Relative
                    | Kind::Ago
                    | Kind::ThisPeriod
                    | Kind::DayKeyword
                    | Kind::ToDate
                    | Kind::Weekday
                    | Kind::Weekend
            )
    }
}
