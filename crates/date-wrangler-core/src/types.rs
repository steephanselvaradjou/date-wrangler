//! The answer: a range of days, and where in the text it came from.
//!
//! A range is half-open: `end` is the first day *outside* of it. So periods tile exactly, a
//! condition in SQL is right for a column with times, and no end means what it says.

use std::collections::BTreeSet;
use std::fmt;

use crate::date::{add_months, count_business_days, days_in_month, Date};
use crate::error::{Error, Result};

/// An enum whose values have a name in JSON and in the other languages.
macro_rules! named {
    ($(#[$doc:meta])* $name:ident { $($(#[$one:meta])* $value:ident = $text:literal,)+ }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name { $($(#[$one])* $value),+ }

        impl $name {
            /// Every one of them, in order.
            pub const ALL: &'static [$name] = &[$($name::$value),+];

            /// Its name in JSON, and in the other languages.
            pub fn name(self) -> &'static str {
                match self { $($name::$value => $text),+ }
            }

            /// The one with this [`name`](Self::name).
            pub fn from_name(name: &str) -> Option<$name> {
                $name::ALL.iter().copied().find(|v| v.name() == name)
            }
        }
    };
}

named! {
    /// How fine the period was named, from the finest to the coarsest.
    Grain {
        /// A day, or some days that are no whole units: "last 10 days", "3-9 March".
        Day = "day",
        /// Seven days, starting on the day that the settings say.
        Week = "week",
        /// A month of the calendar.
        Month = "month",
        /// Three months, of a calendar or a fiscal year.
        Quarter = "quarter",
        /// Six months, of a calendar or a fiscal year.
        Half = "half",
        /// A calendar or a fiscal year.
        Year = "year",
    }
}
named! {
    /// Which calendar a period was measured against.
    Basis {
        /// The fiscal year of the settings.
        Fiscal = "fiscal",
        /// January to December.
        Calendar = "calendar",
    }
}
named! {
    /// Where the edges of a *relative* period are. Anchored ones are whole units: asked on 4
    /// September, "last month" is 1-31 August. Rolling ones are counted back from today.
    Anchor {
        /// On whole units.
        Anchored = "anchored",
        /// Counted back or on from today.
        Rolling = "rolling",
    }
}
named! {
    /// Which side of the named period is meant. `Until` has the period in it, and `Before` does
    /// not: "until March" ends with March, and "before March" with February.
    Mod {
        /// From its first day on: "since March".
        Since = "since",
        /// Up to its last day: "until March".
        Until = "until",
        /// Up to the day before it: "before March".
        Before = "before",
        /// From the day after it: "after March".
        After = "after",
        /// The state on one day: "as of 31 March".
        AsOf = "as_of",
    }
}

named! {
    /// How a match is joined to the one before it in its group. A `Range` is a span that could not
    /// be made, which the diagnostics explain.
    JoinedBy {
        /// "Q1 and Q3", "May, June".
        List = "list",
        /// "2019 versus 2020".
        Compare = "compare",
        /// "Q1 to last week", where the two make no span.
        Range = "range",
    }
}

/// A range of days, and where in the text it came from.
#[derive(Clone, Debug, PartialEq)]
pub struct DateMatch {
    /// The days it means.
    pub range: DateRange,
    /// The words, as they were given.
    pub text: String,
    /// Where `text` begins and ends in what was given, in bytes.
    pub span: (usize, usize),
    /// From 0 to 1: how sure the reading is. A period without its year has
    /// [`YEAR_GUESSED`](crate::YEAR_GUESSED), and what was read only in part is below
    /// [`MIN_CONFIDENCE`](crate::MIN_CONFIDENCE).
    pub confidence: f64,
    /// Dates named together share a group: "Q1 and Q3", "2019 versus 2020". Groups are numbered from
    /// 0 in the order they appear, and a date on its own has one to itself.
    pub group: usize,
    /// None for the first in a group.
    pub joined_by: Option<JoinedBy>,
    /// The two periods a span was made from, each as it reads on its own: "from 2012 to 2013" is
    /// 2012 and 2013, "1-15 March" the 1st and the 15th. None for anything else.
    pub endpoints: Option<(DateRange, DateRange)>,
}

impl Grain {
    /// How many months one has. None for a week and a day.
    fn months(self) -> Option<i64> {
        match self {
            Grain::Year => Some(12),
            Grain::Half => Some(6),
            Grain::Quarter => Some(3),
            Grain::Month => Some(1),
            Grain::Week | Grain::Day => None,
        }
    }
}

/// `day` moved by `periods` whole units. Quarters move by three months, not by 90 days.
pub(crate) fn advance(day: Date, grain: Grain, periods: i64) -> Result<Date> {
    if let Some(months) = grain.months() {
        return add_months(day, months * periods);
    }
    let days: i64 = if grain == Grain::Week { 7 } else { 1 };
    days.checked_mul(periods).and_then(|d| day.plus_days(d)).ok_or_else(|| {
        Error::overflow(format!(
            "{day} {periods:+} {}(s) falls outside the supported year range",
            grain.name()
        ))
    })
}

/// How many units from `start` it takes to reach `end`, counted and not built.
fn units(start: Date, end: Date, grain: Grain) -> i64 {
    let Some(per) = grain.months() else {
        let days = if grain == Grain::Week { 7 } else { 1 };
        return (end.days_since(start) + days - 1).div_euclid(days);
    };
    let reach = |n| advance(start, grain, n).unwrap_or(Date::MAX);
    let months = (end.year() - start.year()) * 12 + end.month() - start.month();
    let mut n = (months.div_euclid(per)).max(1);
    while n > 1 && reach(n - 1) >= end {
        n -= 1;
    }
    while reach(n) < end {
        n += 1;
    }
    n
}

fn is_last_of_month(day: Date) -> bool {
    day.day() == days_in_month(day.year(), day.month())
}

/// The last day of a range from `first` to `last`, moved back. In a range of whole months a
/// month's last day stays a month's last day, so February 2025 a year back is all of February
/// 2024. 22-28 February 2025 gives 22-28 February 2024, not the 29th as well.
fn last_back(first: Date, last: Date, grain: Grain, periods: i64) -> Result<Date> {
    let moved = advance(last, grain, -periods)?;
    if grain.months().is_some() && first.day() == 1 && is_last_of_month(last) {
        let (year, month) = (moved.year(), moved.month());
        return Ok(Date::new(year, month, days_in_month(year, month)).unwrap_or(moved));
    }
    Ok(moved)
}

/// The days from `start` up to and without `end`, either of which may be open.
#[derive(Clone, Copy, Debug)]
pub struct DateRange {
    /// The first day, or None if it has no beginning.
    pub start: Option<Date>,
    /// The first day *after* it, or None if it has no end.
    pub end: Option<Date>,
    /// How fine the period was named.
    pub grain: Grain,
    /// Which calendar it was measured against.
    pub basis: Basis,
    /// Which side of a named period it is, if it is one: "since March".
    pub modifier: Option<Mod>,
    /// Says something for a relative period only: "March 2024" names its own edges.
    pub anchor: Anchor,
    /// Whether its units are counted from the first day of a period, "week 3 of FY25", and not on
    /// the calendar's own grid, as "last week" is. The two part a year earlier: see
    /// [`DateRange::year_earlier`]. Left out when two ranges are compared.
    pub counted_in_period: bool,
}

impl PartialEq for DateRange {
    fn eq(&self, other: &DateRange) -> bool {
        let of = |r: &DateRange| (r.start, r.end, r.grain, r.basis, r.modifier, r.anchor);
        of(self) == of(other)
    }
}

impl DateRange {
    /// An error if it ends before it starts.
    pub fn new(
        start: Option<Date>,
        end: Option<Date>,
        grain: Grain,
        basis: Basis,
    ) -> Result<DateRange> {
        if let (Some(s), Some(e)) = (start, end) {
            if e < s {
                return Err(Error::value(format!(
                    "end {e} precedes start {s}; a DateRange must not be inverted"
                )));
            }
        }
        Ok(DateRange::of(start, end, grain, basis))
    }

    /// The same for days that are known to be in order.
    pub(crate) fn of(
        start: Option<Date>,
        end: Option<Date>,
        grain: Grain,
        basis: Basis,
    ) -> DateRange {
        let anchor = Anchor::Anchored;
        DateRange { start, end, grain, basis, modifier: None, anchor, counted_in_period: false }
    }

    /// The same settings with other days, which must be in order.
    pub(crate) fn between(self, start: Option<Date>, end: Option<Date>) -> Result<DateRange> {
        DateRange::new(start, end, self.grain, self.basis)?;
        Ok(DateRange { start, end, ..self })
    }

    fn bounds(&self) -> Option<(Date, Date)> {
        self.start.zip(self.end)
    }

    /// Whether both ends are known.
    pub fn is_bounded(&self) -> bool {
        self.bounds().is_some()
    }

    /// Whether it has no day at all.
    pub fn is_empty(&self) -> bool {
        self.bounds().is_some_and(|(start, end)| start == end)
    }

    /// The last day *inside* of the range, for display. None if it has no end.
    pub fn end_inclusive(&self) -> Option<Date> {
        self.end.and_then(|end| end.plus_days(-1))
    }

    /// How many days it has. None if either end is open.
    pub fn days(&self) -> Option<i64> {
        self.bounds().map(|(start, end)| end.days_since(start))
    }

    /// How many working days it has, with the weekend and the holidays that you parsed with.
    pub fn business_days(&self, weekend: &[i64], holidays: &BTreeSet<Date>) -> Option<i64> {
        self.bounds().map(|(start, end)| count_business_days(start, end, weekend, holidays))
    }

    /// Every day in it. An error if either end is open.
    pub fn iter_days(&self) -> Result<impl Iterator<Item = Date>> {
        let Some((start, end)) = self.bounds() else {
            return Err(Error::value("cannot iterate an unbounded DateRange; clamp() it first"));
        };
        let days = std::iter::successors(Some(start), |day| day.plus_days(1));
        Ok(days.take_while(move |day| *day < end))
    }

    /// Whether `day` is in it. For a whole range there is [`DateRange::covers`].
    pub fn contains(&self, day: Date) -> bool {
        self.start.is_none_or(|s| day >= s) && self.end.is_none_or(|e| day < e)
    }

    /// Close off open ends with days that you choose. What is closed gets narrower and never
    /// wider.
    pub fn clamp(&self, lo: Option<Date>, hi: Option<Date>) -> DateRange {
        let start = self.start.max(lo);
        let mut end = earlier(self.end, hi);
        if let (Some(s), Some(e)) = (start, end) {
            end = Some(e.max(s));
        }
        DateRange { start, end, ..*self }
    }

    /// What a range made of two has: the finer grain, and the plain one where they do not agree.
    fn with(&self, other: &DateRange, start: Option<Date>, end: Option<Date>) -> DateRange {
        let basis = if self.basis == other.basis { self.basis } else { Basis::Calendar };
        let anchor = if self.anchor == other.anchor { self.anchor } else { Anchor::Anchored };
        let made = DateRange::of(start, end, self.grain.min(other.grain), basis);
        DateRange { anchor, ..made }
    }

    /// Whether the two have a day in common.
    pub fn overlaps(&self, other: &DateRange) -> bool {
        let before = |a: Option<Date>, b: Option<Date>| a.zip(b).is_none_or(|(a, b)| a < b);
        !self.is_empty()
            && !other.is_empty()
            && before(self.start, other.end)
            && before(other.start, self.end)
    }

    /// Whether every day of `other` is in this range.
    pub fn covers(&self, other: &DateRange) -> bool {
        other.is_empty()
            || (self.start.is_none_or(|s| other.start.is_some_and(|o| o >= s))
                && self.end.is_none_or(|e| other.end.is_some_and(|o| o <= e)))
    }

    /// The days in both. If there are none the range is empty, which is no error.
    pub fn intersection(&self, other: &DateRange) -> DateRange {
        let start = self.start.max(other.start);
        let mut end = earlier(self.end, other.end);
        if let (Some(s), Some(e)) = (start, end) {
            end = Some(e.max(s));
        }
        self.with(other, start, end)
    }

    /// The smallest range with both in it, and the gap between them.
    pub fn hull(&self, other: &DateRange) -> DateRange {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let start = self.start.zip(other.start).map(|(a, b)| a.min(b));
        let end = self.end.zip(other.end).map(|(a, b)| a.max(b));
        self.with(other, start, end)
    }

    /// The two as one range. An error if there is a day between them: see [`DateRange::hull`].
    pub fn union(&self, other: &DateRange) -> Result<DateRange> {
        if self.is_empty() || other.is_empty() {
            return Ok(self.hull(other));
        }
        let touch = (self.end.is_some() && self.end == other.start)
            || (other.end.is_some() && other.end == self.start);
        if !touch && !self.overlaps(other) {
            return Err(Error::value(format!(
                "{self} and {other} do not meet, so their union is not a single range; \
                 use hull() to widen over the gap"
            )));
        }
        Ok(self.hull(other))
    }

    /// The days that are in this range and not in `other`: none, one range, or two when `other`
    /// takes a piece out of the middle.
    pub fn difference(&self, other: &DateRange) -> Vec<DateRange> {
        if self.is_empty() {
            return vec![];
        }
        if !self.overlaps(other) {
            return vec![*self];
        }
        let mut pieces = vec![];
        if other.start.is_some_and(|o| self.start.is_none_or(|s| s < o)) {
            pieces.push(self.with(other, self.start, other.start));
        }
        if other.end.is_some_and(|o| self.end.is_none_or(|e| o < e)) {
            pieces.push(self.with(other, other.end, self.end));
        }
        pieces
    }

    /// This range moved by whole units, its own unless you name others. The same period a year
    /// earlier is `shift(-1, Some(Grain::Year))`.
    pub fn shift(&self, periods: i64, grain: Option<Grain>) -> Result<DateRange> {
        let step = grain.unwrap_or(self.grain);
        let moved = |day: Option<Date>| day.map(|d| advance(d, step, periods)).transpose();
        self.between(moved(self.start)?, moved(self.end)?)
    }

    /// The period just before this one, as long. Whole units step back by their own length: Q1
    /// FY26 gives Q4 FY25. One cut short gives the same stretch of the one before: 1-17 November
    /// gives 1-17 October. Anything else gives as many days again.
    pub fn previous(&self) -> Result<DateRange> {
        let Some((start, end)) = self.bounds() else {
            return Err(Error::value(
                "an open-ended DateRange has no period before it; clamp() it first",
            ));
        };
        if start >= end {
            return Err(Error::value("an empty DateRange has no period before it"));
        }
        let count = units(start, end, self.grain);
        if advance(start, self.grain, count).ok() == Some(end) {
            return self.between(Some(advance(start, self.grain, -count)?), Some(start));
        }
        if count == 1 {
            let first = advance(start, self.grain, -1)?;
            let last = last_back(start, end.plus_days(-1).unwrap_or(start), self.grain, 1)?;
            return self.between(Some(first), last.plus_days(1));
        }
        let days = end.days_since(start);
        let first = start.plus_days(-days).ok_or_else(|| {
            Error::overflow(format!(
                "the {days} days before {start} start outside the supported year range"
            ))
        })?;
        let made = self.between(Some(first), Some(start))?;
        Ok(DateRange { grain: Grain::Day, ..made })
    }

    /// The same period a year before. A week on the calendar's grid goes back 52 weeks, so that it
    /// is still a week; all else takes the same days, and a month's last day stays one.
    pub fn year_earlier(&self) -> Result<DateRange> {
        let Some((start, end)) = self.bounds() else {
            return Err(Error::value(
                "an open-ended DateRange has no year-earlier period; clamp() it first",
            ));
        };
        let on_the_grid = self.anchor == Anchor::Anchored && !self.counted_in_period;
        if self.grain == Grain::Week && on_the_grid {
            return self.shift(-52, Some(Grain::Week));
        }
        if start >= end {
            return self.shift(-1, Some(Grain::Year));
        }
        let last = last_back(start, end.plus_days(-1).unwrap_or(start), Grain::Year, 1)?;
        self.between(Some(advance(start, Grain::Year, -1)?), last.plus_days(1))
    }

    /// This range cut into buckets of `grain`, from its start on. They tile exactly, and only the
    /// last can be short.
    pub fn split(&self, grain: Grain) -> Result<Vec<DateRange>> {
        let Some((start, end)) = self.bounds() else {
            return Err(Error::value("cannot split an unbounded DateRange; clamp() it first"));
        };
        let mut buckets = vec![];
        let (mut now, mut count) = (start, 1);
        while now < end {
            let edge = advance(start, grain, count).unwrap_or(end).min(end);
            let made = DateRange::of(Some(now), Some(edge), grain, self.basis);
            buckets.push(DateRange { anchor: self.anchor, ..made });
            (now, count) = (edge, count + 1);
        }
        Ok(buckets)
    }
}

/// The earlier of two ends, where None is never.
fn earlier(a: Option<Date>, b: Option<Date>) -> Option<Date> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

impl fmt::Display for DateRange {
    /// As a person reads it, with the last day *inside* of it.
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match (self.start, self.end_inclusive()) {
            (Some(start), _) if self.is_empty() => write!(f, "empty at {start}"),
            (None, None) => f.write_str("any date"),
            (None, Some(last)) => write!(f, "up to {last}"),
            (Some(start), None) => write!(f, "{start} onwards"),
            (Some(start), Some(last)) if start == last => write!(f, "{start} (1 day)"),
            (Some(start), Some(last)) => {
                write!(f, "{start} .. {last} ({} days)", self.days().unwrap_or(0))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_are_counted_as_split_cuts_them() {
        let grains =
            [Grain::Year, Grain::Half, Grain::Quarter, Grain::Month, Grain::Week, Grain::Day];
        for (year, month, day) in [(2024, 1, 31), (2024, 2, 29), (2025, 3, 15), (2025, 12, 1)] {
            let start = Date::new(year, month, day).unwrap();
            for length in [1, 27, 28, 29, 31, 59, 90, 92, 181, 366, 400, 800] {
                let end = start.plus_days(length).unwrap();
                for grain in grains {
                    let range =
                        DateRange::new(Some(start), Some(end), grain, Basis::Calendar).unwrap();
                    let cut = range.split(grain).unwrap().len();
                    assert_eq!(units(start, end, grain), cut as i64, "{range} {grain:?}");
                }
            }
        }
    }
}
