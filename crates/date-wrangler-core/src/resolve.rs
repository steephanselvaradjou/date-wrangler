//! From what was said to which days.
//!
//! Three distinctions carry most of the weight: "3 months ago" names one period and "last 3 months"
//! a span, a fiscal period with no stated year belongs to the current *fiscal* year rather than
//! today's, and "last YTD" shifts the window back a year instead of widening to all of the prior
//! year.

use crate::calendars::{
    calendar_year_of, day_range, fiscal_month_range, fiscal_year_of, fiscal_year_start, half_range,
    iso_week_range, month_range, numbered_week_range, quarter_range, week_range, year_range,
};
use crate::config::Config;
use crate::date::{add_business_days, add_months, Date, MAX_YEAR, MIN_YEAR};
use crate::error::{Error, Result};
use crate::slices::{
    pick_business_day, pick_day, pick_day_span, pick_sub_period, pick_weekday, pick_weekdays,
    shift_years, slice_decade, slice_part, through_today,
};
use crate::spec::{Kind, Spec};
use crate::types::{Anchor, Basis, DateRange, Grain, Mod};

/// The day that is meant by three numbers, which may be none.
pub fn a_date(year: i64, month: i64, day: i64) -> Result<Date> {
    if !(MIN_YEAR..=MAX_YEAR).contains(&year) {
        return Err(Error::value(format!("year {year} is out of range")));
    }
    if !(1..=12).contains(&month) {
        return Err(Error::value("month must be in 1..12"));
    }
    Date::new(year, month, day).ok_or_else(|| Error::value("day is out of range for month"))
}

pub fn plus(day: Date, days: i64) -> Result<Date> {
    day.plus_days(days).ok_or_else(|| Error::overflow("date value out of range"))
}

/// Both ends of a range, which nothing can be taken out of without.
pub fn ends_of(r: &DateRange, why: &str) -> Result<(Date, Date)> {
    r.start.zip(r.end).ok_or_else(|| Error::unresolvable(why))
}

pub fn range(start: Date, end: Date, grain: Grain, basis: Basis) -> Result<DateRange> {
    DateRange::new(Some(start), Some(end), grain, basis)
}

fn months_of(unit: Grain) -> Option<i64> {
    match unit {
        Grain::Month => Some(1),
        Grain::Quarter => Some(3),
        Grain::Half => Some(6),
        Grain::Year => Some(12),
        Grain::Day | Grain::Week => None,
    }
}

/// `start` moved by `n` whole units.
pub fn shift(start: Date, unit: Grain, n: i64) -> Result<Date> {
    match months_of(unit) {
        Some(months) => add_months(start, n * months),
        None => plus(start, if unit == Grain::Week { 7 * n } else { n }),
    }
}

/// Where the period of `unit` that `today` is in begins, on the grid of `basis`. The two grids meet
/// only for years that start in January, April, July or October.
fn period_start(today: Date, cfg: &Config, unit: Grain, basis: Basis) -> Result<Date> {
    let months = match unit {
        Grain::Day => return Ok(today),
        Grain::Week => {
            let week = week_range(today, cfg.week_starts_on)?;
            return Ok(week.start.unwrap_or(today));
        }
        Grain::Month => return a_date(today.year(), today.month(), 1),
        Grain::Quarter | Grain::Half | Grain::Year => months_of(unit).unwrap_or(12),
    };
    let year = if basis == Basis::Fiscal {
        fiscal_year_start(fiscal_year_of(today, &cfg.fiscal), &cfg.fiscal)?
    } else {
        a_date(today.year(), 1, 1)?
    };
    let elapsed = (today.year() - year.year()) * 12 + today.month() - year.month();
    add_months(year, elapsed.div_euclid(months) * months)
}

/// The whole period of `grain` that has `day` in it: its week, month, quarter, half or year.
///
/// The same rule the parser reads "the week of 5 October" and "the quarter of June" by, so a
/// report's axis and a parsed phrase never disagree on where a period starts. A quarter, half or
/// year is on the settings' basis unless `basis` says otherwise.
pub fn period_of(day: Date, grain: Grain, cfg: &Config, basis: Option<Basis>) -> Result<DateRange> {
    let basis = basis.unwrap_or_else(|| cfg.effective_year_basis());
    let whole = || {
        let start = period_start(day, cfg, grain, basis)?;
        range(start, shift(start, grain, 1)?, grain, basis)
    };
    whole().map_err(|e| {
        if e.message() != "date value out of range" {
            return e;
        }
        let grain = grain.name();
        Error::overflow(format!("the {grain} that holds {day} runs past the supported year range"))
    })
}

/// The calendar a period is measured on: what the phrase says, else the settings' basis.
///
/// One rule, with no per-phrase exceptions. "FY2024", "fiscal Q3" and "this fiscal year" say fiscal;
/// "CY2024" and "this calendar year" say calendar; everything else -- "2024", "Q4 2024", "Q1", "last
/// quarter", "this year", "YTD", "the second half of 2024" -- follows the settings.
fn basis_for(spec: &Spec, cfg: &Config) -> Basis {
    spec.basis.unwrap_or_else(|| cfg.effective_year_basis())
}

/// The year a bare period belongs to: the fiscal one in progress, not today's.
fn default_year(today: Date, cfg: &Config, basis: Basis) -> i64 {
    match basis {
        Basis::Fiscal => fiscal_year_of(today, &cfg.fiscal),
        Basis::Calendar => today.year(),
    }
}

/// The calendar year a month named without one falls in: the year in progress.
///
/// On the settings' basis, as "Q4" is: on a fiscal basis the fiscal year in progress, so with an
/// April year in November 2026 "January" is January 2027 -- inside the fiscal year whose Q4 it is --
/// and on the calendar, January 2026.
fn month_year(month: i64, today: Date, cfg: &Config, basis: Basis) -> Result<i64> {
    match basis {
        Basis::Fiscal => calendar_year_of(month, fiscal_year_of(today, &cfg.fiscal), &cfg.fiscal),
        Basis::Calendar => Ok(today.year()),
    }
}

/// The ISO year of a day, which is its Thursday's: 31 December 2025 is in week 1 of 2026.
fn iso_year(day: Date) -> i64 {
    day.plus_days(3 - day.weekday()).unwrap_or(day).year()
}

/// The year [`resolve`] would assume for `spec`, or None if it needs none.
///
/// A range uses this to retry an endpoint a year on. For a fiscal quarter the number is a fiscal
/// label, so it cannot be read back off the resolved dates.
pub fn default_year_for(spec: &Spec, today: Date, cfg: &Config) -> Option<i64> {
    if spec.is_relative() || spec.year.is_some() {
        return None;
    }
    match spec.kind {
        Kind::FiscalMonth => Some(fiscal_year_of(today, &cfg.fiscal)),
        Kind::AbsMonth | Kind::AbsDay => match spec.month {
            None => Some(today.year()),
            // A year on a month that says fiscal -- "June FY25", or "December" beside "last fiscal
            // quarter" -- is a fiscal label to resolve(), so give one.
            Some(_) if spec.basis == Some(Basis::Fiscal) => {
                Some(fiscal_year_of(today, &cfg.fiscal))
            }
            // None early in year 1, whose fiscal year starts in year 0.
            Some(month) => month_year(month, today, cfg, basis_for(spec, cfg)).ok(),
        },
        Kind::IsoWeek => Some(iso_year(today)),
        Kind::NumberedWeek => Some(today.year()),
        _ => Some(default_year(today, cfg, basis_for(spec, cfg))),
    }
}

/// The two ends of "YTD to September": the year to date as it stood at that end, and the end itself.
/// None when `to_date` is not a plain YTD, QTD, MTD or WTD, or `end` is not a date inside one.
///
/// With no year written, the end is the latest September begun, as "YTD September" has it, and the
/// year to date is that year's. A year that was written is kept -- "March next year", "Monday 15
/// September", whose weekday picks one -- and None comes back for a year not yet begun, which has no
/// year to date.
///
/// "2024 YTD to March" and "last YTD to March" say which year, so the March is that year's. "2024
/// MTD to March" is the March of 2024, and "last MTD to May", asked in June, last month's days to
/// its end; "last MTD to March" is neither, and None.
pub fn to_date_ending(
    to_date: &Spec,
    end: &Spec,
    today: Date,
    cfg: &Config,
) -> Option<(DateRange, DateRange)> {
    let unit = to_date.unit?;
    let plain = to_date.kind == Kind::ToDate
        && to_date.month.is_none()
        && to_date.modifier.is_none()
        && to_date.shift.is_none();
    if !plain || end.is_relative() || end.modifier.is_some() {
        return None;
    }
    let basis = basis_for(to_date, cfg);
    // An error is a fiscal year from before year 1, or a week past 9999.
    let within = period_of_to_date(to_date, unit, today, cfg, basis).ok()?;
    let last = match &within {
        None => latest_end(end, today, cfg),
        Some(within) => end_inside(end, within, today, cfg),
    }?;
    let last_end = last.end?;
    let start = match &within {
        Some(within) if within.grain == unit => within.start?,
        _ => period_start(last_end.plus_days(-1)?, cfg, unit, basis).ok()?,
    };
    let too_long = last.grain > unit || last.grain == unit && unit == Grain::Year;
    if within.is_none() && start > today || too_long {
        return None;
    }
    Some((range(start, last_end, unit, basis).ok()?, last))
}

/// `end` as written, or the latest one begun when no year was. A day counts as begun with its month:
/// in mid June "YTD to 30 June" is this June's, as "YTD to June" is.
fn latest_end(end: &Spec, today: Date, cfg: &Config) -> Option<DateRange> {
    let year_written = end.names_a_year() || end.kind == Kind::AbsDay && end.weekday.is_some();
    // None is 29 February, in a year without one.
    let last = resolve(end, today, cfg).ok();
    let begins = last.and_then(|last| {
        let start = last.start?;
        let day = last.grain == Grain::Day;
        Some(if day { Date::new(start.year(), start.month(), 1)? } else { start })
    });
    if !year_written && begins.is_none_or(|begins| begins > today) {
        return latest_begun(end, today, cfg).or(last);
    }
    last
}

/// The whole period the end must be in: the year of "2024 YTD", "2024 MTD" and "last year's MTD",
/// and the one before for "last YTD" and "last MTD". None when none is said.
fn period_of_to_date(
    to_date: &Spec,
    unit: Grain,
    today: Date,
    cfg: &Config,
    basis: Basis,
) -> Result<Option<DateRange>> {
    if let Some(year) = to_date.year {
        return year_range(year, &cfg.fiscal, basis).map(Some);
    }
    let (grain, back) = match to_date.year_offset {
        Some(offset) if offset != 0 => (Grain::Year, offset),
        _ => (unit, to_date.direction),
    };
    if back == 0 {
        return Ok(None);
    }
    let this = period_start(today, cfg, grain, basis)?;
    range(shift(this, grain, back)?, shift(this, grain, back + 1)?, grain, basis).map(Some)
}

/// `end` in the year, or other period, given, or None if it has none there.
///
/// The year `end` takes is a calendar year, a fiscal label or an ISO year, by its kind and basis, so
/// each that could fall in `period` is tried. Its middle day decides, as the Thursday of an ISO week
/// does.
fn end_inside(end: &Spec, period: &DateRange, today: Date, cfg: &Config) -> Option<DateRange> {
    let first = period.start?.year();
    let years = first.max(MIN_YEAR + 1) - 1..=(first + 2).min(MAX_YEAR);
    let tried: Vec<Spec> = if end.names_a_year() {
        vec![*end]
    } else {
        years.map(|year| Spec { year: Some(year), ..*end }).collect()
    };
    tried.iter().filter_map(|spec| resolve(spec, today, cfg).ok()).find(|found| {
        let middle = found.start.zip(found.days()).and_then(|(s, n)| s.plus_days((n - 1) / 2));
        middle.is_some_and(|middle| period.contains(middle))
    })
}

/// The days that `spec` means, asked on `today`. Every error is [`ErrorKind::Unresolvable`].
///
/// [`ErrorKind::Unresolvable`]: crate::error::ErrorKind::Unresolvable
pub fn resolve(spec: &Spec, today: Date, cfg: &Config) -> Result<DateRange> {
    let looks_back = looks_back(spec);
    let base = match resolve_named(spec, today, cfg) {
        Ok(base) => base,
        // "since 29 February" in a year without one: the latest year that has it.
        Err(e) if looks_back => return latest_begun(spec, today, cfg).ok_or(e),
        Err(e) => return Err(e),
    };
    if looks_back && base.start.is_some_and(|start| start > today) {
        if let Some(earlier) = latest_begun(spec, today, cfg) {
            return Ok(earlier);
        }
    }
    let mut out = apply_mod(base, spec.modifier, today)?;
    // Counted from the period's first day, not on the calendar's grid: "week 3 of FY25" a year
    // earlier is week 3 of FY24, where "W12" goes back 52 weeks.
    out.counted_in_period = spec.sub_period.is_some();
    Ok(out)
}

/// `spec` in the latest year before the one in progress that holds its month or day: a year back, or
/// as far back as 29 February needs. None when no such year resolves.
fn latest_begun(spec: &Spec, today: Date, cfg: &Config) -> Option<DateRange> {
    let year = default_year_for(spec, today, cfg)?;
    // A leap day can be eight years away, across 2100.
    (1..9).find_map(|back| resolve(&Spec { year: Some(year - back), ..*spec }, today, cfg).ok())
}

/// The period `spec` names, before any bound is put on it.
fn resolve_named(spec: &Spec, today: Date, cfg: &Config) -> Result<DateRange> {
    let named = || {
        let base = resolve_core(spec, today, cfg)?;
        let base = take_part(base, spec, today, cfg)?;
        move_whole(base, spec, cfg)
    };
    named().map_err(|e| Error::unresolvable(e.message()))
}

/// The part of `base` that `spec` picks out of it.
fn take_part(mut base: DateRange, spec: &Spec, today: Date, cfg: &Config) -> Result<DateRange> {
    // A numbered week takes its offset in its year, in `resolve_core`: week 3 of next year is not
    // this year's week 3 a year on.
    let numbered = matches!(spec.kind, Kind::IsoWeek | Kind::NumberedWeek);
    if let Some(offset) = spec.year_offset.filter(|offset| *offset != 0 && !numbered) {
        base = shift_years(base, offset)?;
    }
    if spec.through_today && spec.sub_period.is_none() {
        let back = may_go_back(spec) && base.start.is_some_and(|start| start > today);
        base = through_today(if back { shift_years(base, -1)? } else { base }, today)?;
    }
    if let Some((first, last)) = spec.day_span {
        base = pick_day_span(base, first, last)?;
    }
    if let Some(run) = spec.sub_period {
        let mut picked = pick_sub_period(&base, run)?;
        if spec.through_today {
            // "week 3 of FY25 to date" runs from that week to today.
            if picked.start.is_some_and(|start| start > today) && may_go_back(spec) {
                picked = pick_sub_period(&shift_years(base, -1)?, run)?;
            }
            picked = through_today(picked, today)?;
        }
        base = picked;
    }
    if let Some(part) = spec.part {
        let decade = spec.kind == Kind::Decade;
        base = if decade { slice_decade(base, part)? } else { slice_part(base, part)? };
    }
    if let Some((index, weekday)) = spec.nth_weekday {
        base = pick_weekday(base, index, weekday)?;
        if let Some(start) = base.start.filter(|_| spec.whole_weekend) {
            base = range(start, plus(start, 2)?, Grain::Day, Basis::Calendar)?;
        }
    }
    if let Some((first, last)) = spec.weekday_span {
        base = pick_weekdays(base, first, last)?;
    }
    match spec.day_of_period {
        Some(index) if spec.pick_business_day => pick_business_day(base, index, cfg),
        Some(index) => pick_day(base, index),
        None => Ok(base),
    }
}

/// The period around `base`, or `base` moved.
fn move_whole(mut base: DateRange, spec: &Spec, cfg: &Config) -> Result<DateRange> {
    if let Some((unit, start)) = spec.within.zip(base.start) {
        // "the week of 5 October": the week that holds it, on the configured week.
        let basis = basis_for(spec, cfg);
        let start = period_start(start, cfg, unit, basis)?;
        base = range(start, shift(start, unit, 1)?, unit, basis)?;
    }
    if let Some(start) = base.start.filter(|_| spec.week_from) {
        // "week commencing 5 October": seven days from it, whatever day it is.
        base = range(start, plus(start, 7)?, Grain::Week, Basis::Calendar)?;
    }
    let Some((n, unit)) = spec.shift else { return Ok(base) };
    // "3 days before 15 March", "a year after March 2024": the period, moved.
    let (first, after) = ends_of(&base, "cannot move an unbounded range")?;
    let one_day = after.days_since(first) == 1;
    if one_day && spec.business && unit == Grain::Day {
        // "3 business days before 15 March": working days, stepping over weekends and holidays.
        // Only from one day -- a period has no single day to count from.
        return day_range(add_business_days(first, n, &cfg.weekend, &cfg.holidays)?);
    }
    let moved = shift(first, unit, n)?;
    // One day stays one: the 30th and the 31st of March are both the 28th of February a month
    // before.
    let end = if one_day { plus(moved, 1)? } else { shift(after, unit, n)? };
    range(moved, end, base.grain, base.basis)
}

/// "since" and a month or day with no year: "since March", "since 15 March".
///
/// "Since" points to the past, so it takes the latest such month that has begun rather than the one
/// in the year in progress: asked in October on an April fiscal year, that year's March is still to
/// come, and "since March" means the one gone. Only "since": "from 1 March", "after 31 March", "on
/// or after", "not before" and "by March" may point ahead -- "the new price applies from 1 March" --
/// and keep the year in progress. A year written, or one counted from today ("since last March"), is
/// taken as it is.
fn looks_back(spec: &Spec) -> bool {
    spec.since
        && spec.modifier == Some(Mod::Since)
        && matches!(spec.kind, Kind::AbsMonth | Kind::AbsDay)
        && !spec.names_a_year()
        && !spec.is_relative()
}

/// With no year written, "December to date" in October means the December just gone, not the one
/// coming -- the same choice "YTD March" already makes. An explicit year is taken at its word, so
/// "FY28 to date" is still refused. A relative period is never moved: "next month to date" has
/// nothing to date yet.
fn may_go_back(spec: &Spec) -> bool {
    spec.year.is_none() && !spec.is_relative()
}

fn needed(number: Option<i64>, why: &str) -> Result<i64> {
    number.ok_or_else(|| Error::unresolvable(why))
}

fn resolve_core(spec: &Spec, today: Date, cfg: &Config) -> Result<DateRange> {
    let basis = basis_for(spec, cfg);
    let fiscal = &cfg.fiscal;
    let year = || spec.year.unwrap_or_else(|| default_year(today, cfg, basis));
    match spec.kind {
        Kind::AbsDay => {
            let both = spec.month.zip(spec.day);
            let why = "an absolute day needs a month and a day";
            let (month, day) = both.ok_or_else(|| Error::unresolvable(why))?;
            let year = match spec.year {
                Some(label) if spec.basis == Some(Basis::Fiscal) => {
                    calendar_year_of(month, label, fiscal)?
                }
                Some(year) => year,
                // "meeting on March 3" states no year: the year in progress.
                None => month_year(month, today, cfg, basis)?,
            };
            day_range(a_date(year, month, day)?)
        }
        Kind::AbsMonth => {
            let month = needed(spec.month, "a month spec needs a month")?;
            resolve_month(spec, month, today, cfg, basis)
        }
        Kind::AbsQuarter => {
            let index = needed(spec.index, "a quarter spec needs an index")?;
            quarter_range(year(), index, fiscal, basis)
        }
        Kind::AbsHalf => {
            let index = needed(spec.index, "a half spec needs an index")?;
            half_range(year(), index, fiscal, basis)
        }
        Kind::AbsYear => year_range(year(), fiscal, basis),
        Kind::FiscalMonth => {
            let index = needed(spec.index, "a fiscal month spec needs an index")?;
            let year = spec.year.unwrap_or_else(|| fiscal_year_of(today, fiscal));
            fiscal_month_range(year, index, fiscal)
        }
        Kind::DayKeyword => day_range(plus(today, spec.direction)?),
        Kind::ThisPeriod => {
            let unit = spec.unit.unwrap_or(Grain::Month);
            let start = period_start(today, cfg, unit, basis)?;
            range(start, shift(start, unit, 1)?, unit, basis)
        }
        Kind::Relative if spec.business => business_window(spec, today, cfg),
        Kind::Relative => resolve_relative(spec, today, cfg, basis),
        Kind::Ago if spec.business => business_day(spec, today, cfg),
        Kind::Ago => resolve_ago(spec, today, cfg, basis),
        Kind::ToDate => resolve_to_date(spec, today, cfg, basis),
        Kind::Weekday => run_of_weeks(resolve_weekday(spec, today, cfg)?, spec),
        Kind::Weekend => run_of_weeks(resolve_weekend(spec, today)?, spec),
        Kind::IsoWeek | Kind::NumberedWeek => {
            let week = needed(spec.index, "a week number spec needs a week")?;
            // A year named from this one -- "week 3 of next year" -- moves that year.
            let offset = spec.year_offset.unwrap_or(0);
            if spec.kind == Kind::NumberedWeek {
                let year = spec.year.unwrap_or(today.year()) + offset;
                return numbered_week_range(year, week, cfg.week_starts_on);
            }
            // The ISO year, not the calendar year: on 1 January 2027 the current week is still week
            // 53 of 2026.
            iso_week_range(spec.year.unwrap_or_else(|| iso_year(today)) + offset, week)
        }
        Kind::Decade => {
            let year = needed(spec.year, "a decade needs a year")?;
            range(a_date(year, 1, 1)?, a_date(year + 10, 1, 1)?, Grain::Year, Basis::Calendar)
        }
        Kind::PeriodEnding => resolve_period_ending(spec, today, cfg, basis),
    }
}

/// Months are calendar facts; only the *year* they land in is in question. With a fiscal label it is
/// the one inside that fiscal year: April-start "June FY25" is June 2024.
fn resolve_month(
    spec: &Spec,
    month: i64,
    today: Date,
    cfg: &Config,
    basis: Basis,
) -> Result<DateRange> {
    if spec.basis == Some(Basis::Fiscal) && spec.names_a_year() {
        // With no label, "June of this fiscal year" and "June last FY": the fiscal year in
        // progress, which the offset then moves.
        let label = spec.year.unwrap_or_else(|| fiscal_year_of(today, &cfg.fiscal));
        let index = (month - cfg.fiscal.start_month()).rem_euclid(12) + 1;
        return fiscal_month_range(label, index, &cfg.fiscal);
    }
    let year = match (spec.year, spec.nearest) {
        (Some(year), _) => year,
        // "last March" is the latest March before this month, "next March" the first after it --
        // counted from today, so the same on either basis.
        (None, Some(way)) if way < 0 => today.year() - i64::from(month >= today.month()),
        (None, Some(way)) if way > 0 => today.year() + i64::from(month <= today.month()),
        // "March", and "this March": the year in progress, either side of today.
        (None, _) => month_year(month, today, cfg, basis)?,
    };
    month_range(year, month)
}

/// "last Monday", "next Friday", "this Tuesday".
///
/// Past and future are strict -- on a Thursday, "last Thursday" is a week ago. "This Tuesday" is the
/// one in the current week, either side of today, so which week that is depends on the day that weeks
/// start on.
fn resolve_weekday(spec: &Spec, today: Date, cfg: &Config) -> Result<DateRange> {
    let weekday = needed(spec.index, "a weekday spec needs a weekday")?;
    if spec.direction == 0 {
        // The index counts from Monday and the week may not: on a Sunday-start week, Friday is five
        // days in, not four.
        let start = period_start(today, cfg, Grain::Week, Basis::Calendar)?;
        return day_range(plus(start, (weekday - cfg.week_starts_on).rem_euclid(7))?);
    }
    let delta = (weekday - today.weekday()).rem_euclid(7);
    // Two back is the one before last: "two Fridays ago".
    let more = 7 * (spec.direction.abs() - 1);
    if spec.direction < 0 {
        return day_range(plus(plus(today, if delta > 0 { delta - 7 } else { -7 })?, -more)?);
    }
    day_range(plus(plus(today, if delta > 0 { delta } else { 7 })?, more)?)
}

/// "the last 3 Mondays": from the furthest of them to the `nearest`.
fn run_of_weeks(nearest: DateRange, spec: &Spec) -> Result<DateRange> {
    let (Some(count), Some((start, end))) = (spec.count, nearest.start.zip(nearest.end)) else {
        return Ok(nearest);
    };
    let days = 7 * (count - 1);
    if spec.direction < 0 {
        return range(plus(start, -days)?, end, nearest.grain, nearest.basis);
    }
    range(start, plus(end, days)?, nearest.grain, nearest.basis)
}

/// Saturday and Sunday of the week meant.
///
/// Deliberately measured from a Monday week whatever the settings say. A weekend is the
/// Saturday-Sunday pair, and on a Sunday-start calendar that pair straddles the week boundary -- so
/// following the setting would split "this weekend" across two weeks. Anchoring on Monday means "this
/// weekend" is the one ahead of a weekday, and the one you are standing in if it is already Saturday.
fn resolve_weekend(spec: &Spec, today: Date) -> Result<DateRange> {
    let monday = week_range(today, 0)?.start.unwrap_or(today);
    let saturday = plus(monday, 5 + 7 * spec.direction)?;
    range(saturday, plus(saturday, 2)?, Grain::Day, Basis::Calendar)
}

/// "quarter ending June 2024", "six months to 30 June" -- pinned by its end.
///
/// The end is inclusive of the named month or day, and the period runs `count` units back from just
/// after it. With no year written, the most recent such end that has already happened is meant: a
/// report "for the six months to June" describes a June that is over.
fn resolve_period_ending(
    spec: &Spec,
    today: Date,
    cfg: &Config,
    basis: Basis,
) -> Result<DateRange> {
    let unit = spec.unit.unwrap_or(Grain::Quarter);
    let count = spec.count.unwrap_or(1);
    let latest = |month, day| match spec.year {
        Some(year) => Ok(year),
        None => latest_year(today, month, day),
    };
    let end = match (spec.month, spec.day, spec.year) {
        (Some(month), Some(day), _) => plus(a_date(latest(month, day)?, month, day)?, 1)?,
        (Some(month), None, _) => {
            let month = month_range(latest(month, 1)?, month)?;
            month.end.unwrap_or(today)
        }
        (None, _, Some(year)) => year_range(year, &cfg.fiscal, basis)?.end.unwrap_or(today),
        (None, _, None) => {
            let why = "a period-ending spec needs a month or a year to end at";
            return Err(Error::unresolvable(why));
        }
    };
    range(shift(end, unit, -count)?, end, unit, basis)
}

/// The latest year in which that day has come.
fn latest_year(today: Date, month: i64, day: i64) -> Result<i64> {
    let year = today.year();
    Ok(if a_date(year, month, day)? <= today { year } else { year - 1 })
}

/// "last 10 business days" -- the span holding that many working days.
///
/// The range is contiguous and includes any weekend *inside* it, because that is what a date filter
/// has to be; [`DateRange::business_days`] says how many of its days are working ones. Both ends sit
/// on a working day, though: asked on a Monday, "last business day" is Friday.
fn business_window(spec: &Spec, today: Date, cfg: &Config) -> Result<DateRange> {
    let n = spec.count.unwrap_or(1);
    if n < 1 {
        let why = format!("a business-day count must be at least 1, got {n}");
        return Err(Error::unresolvable(why));
    }
    let moved = |n| add_business_days(today, n, &cfg.weekend, &cfg.holidays);
    let (first, last) =
        if spec.direction < 0 { (moved(-n)?, moved(-1)?) } else { (moved(1)?, moved(n)?) };
    range(first, plus(last, 1)?, Grain::Day, Basis::Calendar)
}

/// "5 business days ago", "in 3 working days", "next business day" -- one day.
fn business_day(spec: &Spec, today: Date, cfg: &Config) -> Result<DateRange> {
    let n = spec.count.unwrap_or(1);
    if n < 0 {
        let why = format!("a business-day count cannot be negative, got {n}");
        return Err(Error::unresolvable(why));
    }
    day_range(add_business_days(today, n * spec.direction, &cfg.weekend, &cfg.holidays)?)
}

/// "last 3 months" -- `count` units back, either anchored or rolling.
///
/// Anchored counts whole units and excludes the current one: asked in September that is June, July
/// and August, because including a part-finished September would mix a complete period with an
/// incomplete one. Rolling measures from today instead, so the same phrase is 4 June to 3 September.
fn resolve_relative(spec: &Spec, today: Date, cfg: &Config, basis: Basis) -> Result<DateRange> {
    let unit = spec.unit.unwrap_or(Grain::Month);
    let n = spec.count.unwrap_or(1);
    if n < 1 {
        let why = format!("a period count must be at least 1, got {n}");
        return Err(Error::unresolvable(why));
    }
    let past = spec.direction < 0;
    let anchor = spec.anchor.unwrap_or(cfg.anchor);
    if anchor == Anchor::Rolling {
        let (start, end) =
            if past { (shift(today, unit, -n)?, today) } else { (today, shift(today, unit, n)?) };
        return Ok(DateRange { anchor, ..range(start, end, unit, basis)? });
    }
    let current = period_start(today, cfg, unit, basis)?;
    if past {
        return range(shift(current, unit, -n)?, current, unit, basis);
    }
    let start = shift(current, unit, 1)?;
    range(start, shift(start, unit, n)?, unit, basis)
}

/// "3 months ago" -- the single period `count` units away, one unit wide.
fn resolve_ago(spec: &Spec, today: Date, cfg: &Config, basis: Basis) -> Result<DateRange> {
    let unit = spec.unit.unwrap_or(Grain::Month);
    let n = spec.count.unwrap_or(1);
    if n < 0 {
        let why = format!("a period count cannot be negative, got {n}");
        return Err(Error::unresolvable(why));
    }
    let start = shift(period_start(today, cfg, unit, basis)?, unit, n * spec.direction)?;
    range(start, shift(start, unit, 1)?, unit, basis)
}

/// YTD / MTD / QTD / WTD: the current period so far, today included.
///
/// "Last YTD" shifts the whole window back a year, so both are the same length; "last MTD" back a
/// month, as LMTD means -- the same days of the month before -- and "last QTD" back a quarter.
fn resolve_to_date(spec: &Spec, today: Date, cfg: &Config, basis: Basis) -> Result<DateRange> {
    let unit = spec.unit.unwrap_or(Grain::Year);
    if let Some(month) = spec.month {
        return resolve_to_month(spec, month, unit, today, cfg, basis);
    }
    if let Some(year) = spec.year {
        let end = year_range(year, &cfg.fiscal, basis)?.end.unwrap_or(today);
        return range(period_start(plus(end, -1)?, cfg, unit, basis)?, end, unit, basis);
    }
    let start = period_start(today, cfg, unit, basis)?;
    let end = plus(today, 1)?;
    if spec.direction < 0 {
        return range(shift(start, unit, -1)?, shift(end, unit, -1)?, unit, basis);
    }
    range(start, end, unit, basis)
}

/// "YTD March", "March MTD".
fn resolve_to_month(
    spec: &Spec,
    month: i64,
    unit: Grain,
    today: Date,
    cfg: &Config,
    basis: Basis,
) -> Result<DateRange> {
    let year = if spec.year_offset.unwrap_or(0) != 0 {
        // "March MTD last year": this year's, moved back by the offset. The year is the one "March
        // last year" goes by.
        Some(month_year(month, today, cfg, basis)?)
    } else {
        spec.year
    };
    if year.is_none() && spec.direction < 0 && unit == Grain::Year {
        // "last YTD March", "YTD March last year": last year's.
        let basis = Some(Basis::Calendar);
        let named = Spec { month: Some(month), basis, ..Spec::new(Kind::AbsMonth) };
        if let Some(ends) = to_date_ending(&Spec { month: None, ..*spec }, &named, today, cfg) {
            return Ok(ends.0);
        }
    }
    // With no year, the most recent March that has begun.
    let year = year.map_or_else(|| latest_year(today, month, 1), Ok)?;
    let end = month_range(year, month)?.end.unwrap_or(today);
    let start = period_start(plus(end, -1)?, cfg, unit, basis)?;
    // "June MTD", in June, is June so far.
    let so_far = unit != Grain::Year && start <= today && today < end;
    range(start, if so_far { plus(today, 1)? } else { end }, unit, basis)
}

/// Reshape a closed range according to a modifier.
///
/// An open end stays open rather than quietly becoming today -- whether "since March" means "up to
/// now" or "for all time" is the caller's question, via [`DateRange::clamp`].
pub fn apply_mod(r: DateRange, modifier: Option<Mod>, today: Date) -> Result<DateRange> {
    let Some(bound) = modifier else { return Ok(r) };
    let (start, end, grain) = match bound {
        Mod::Since => (r.start, None, r.grain),
        Mod::After => (r.end, None, r.grain),
        Mod::Until => (None, r.end, r.grain),
        Mod::Before => (None, r.start, r.grain),
        Mod::AsOf => {
            // A snapshot, not a span: the last day of whatever period was named.
            let last = r.end_inclusive().unwrap_or(today);
            (Some(last), Some(plus(last, 1)?), Grain::Day)
        }
    };
    Ok(DateRange { modifier, ..DateRange::of(start, end, grain, r.basis) })
}
