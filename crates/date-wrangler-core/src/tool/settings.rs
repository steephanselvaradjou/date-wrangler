//! The settings of a call: read from its arguments, whose mistakes are told in words that a model
//! can act on, and written back into the answer.

use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::config::{Config, DateOrder, FiscalCalendar, MonthNumber, WeekNumbering, YearLabel};
use crate::date::Date;
use crate::error::{Error, Result};
use crate::fold::number;
use crate::text::{quoted, strip};
use crate::types::{Anchor, Basis};

pub const WEEKDAYS: [&str; 7] =
    ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
/// Calendar first, as that is what is meant if nothing is said.
pub const BASES: &[Basis] = &[Basis::Calendar, Basis::Fiscal];

pub const FISCAL_START_MONTH: &str = "fiscal_start_month";
pub const FISCAL_YEAR_LABEL: &str = "fiscal_year_label";
pub const YEAR_BASIS: &str = "year_basis";
pub const DATE_ORDER: &str = "date_order";
pub const MONTH_NUMBER: &str = "month_number";
pub const TWO_DIGIT_PIVOT: &str = "two_digit_pivot";
pub const WEEK_STARTS_ON: &str = "week_starts_on";
pub const WEEK_NUMBERING: &str = "week_numbering";
pub const ANCHOR: &str = "anchor";
pub const WEEKEND: &str = "weekend";
pub const HOLIDAYS: &str = "holidays";

/// The arguments that are settings of [`Config`].
pub const SETTINGS: [&str; 11] = [
    FISCAL_START_MONTH,
    FISCAL_YEAR_LABEL,
    YEAR_BASIS,
    DATE_ORDER,
    MONTH_NUMBER,
    TWO_DIGIT_PIVOT,
    WEEK_STARTS_ON,
    WEEK_NUMBERING,
    ANCHOR,
    WEEKEND,
    HOLIDAYS,
];

/// The setting `name` of `cfg`, as the schema has it.
pub fn get(cfg: &Config, name: &str) -> Value {
    match name {
        FISCAL_START_MONTH => json!(cfg.fiscal.start_month()),
        FISCAL_YEAR_LABEL => json!(cfg.fiscal.label_by().name()),
        YEAR_BASIS => json!(cfg.effective_year_basis().name()),
        DATE_ORDER => json!(cfg.date_order.name()),
        MONTH_NUMBER => json!(cfg.month_number.name()),
        TWO_DIGIT_PIVOT => json!(cfg.two_digit_pivot),
        WEEK_STARTS_ON => json!(WEEKDAYS[cfg.week_starts_on as usize]),
        WEEK_NUMBERING => json!(cfg.week_numbering.name()),
        ANCHOR => json!(cfg.anchor.name()),
        WEEKEND => {
            let days: BTreeSet<i64> = cfg.weekend.iter().copied().collect();
            days.into_iter().map(|day| WEEKDAYS[day as usize]).collect()
        }
        HOLIDAYS => cfg.holidays.iter().map(Date::to_string).collect(),
        _ => Value::Null,
    }
}

/// `cfg` with the setting `name` as `value` says.
pub fn with(cfg: &Config, name: &str, value: &Value) -> Result<Config> {
    let mut cfg = cfg.clone();
    match name {
        FISCAL_START_MONTH => {
            let month = whole(value).filter(|month| (1..=12).contains(month));
            let month = month.ok_or_else(|| wrong(name, "a month number, 1-12", value))?;
            cfg.fiscal = FiscalCalendar::new(month, cfg.fiscal.label_by())?;
        }
        FISCAL_YEAR_LABEL => {
            let label = one_of(name, value, YearLabel::ALL, YearLabel::name)?;
            cfg.fiscal = FiscalCalendar::new(cfg.fiscal.start_month(), label)?;
        }
        YEAR_BASIS => cfg.year_basis = Some(one_of(name, value, BASES, Basis::name)?),
        DATE_ORDER => cfg.date_order = one_of(name, value, DateOrder::ALL, DateOrder::name)?,
        MONTH_NUMBER => {
            cfg.month_number = one_of(name, value, MonthNumber::ALL, MonthNumber::name)?;
        }
        TWO_DIGIT_PIVOT => {
            let pivot = whole(value).filter(|pivot| (0..=99).contains(pivot));
            cfg.two_digit_pivot =
                pivot.ok_or_else(|| wrong(name, "a whole number, 0-99", value))?;
        }
        WEEK_STARTS_ON => cfg.week_starts_on = weekday(value, name)?,
        WEEK_NUMBERING => {
            cfg.week_numbering = one_of(name, value, WeekNumbering::ALL, WeekNumbering::name)?;
        }
        ANCHOR => cfg.anchor = one_of(name, value, Anchor::ALL, Anchor::name)?,
        WEEKEND => {
            let days = listed(value, name)?;
            let days = days.iter().map(|day| weekday(day, "each day of weekend"));
            let days = days.collect::<Result<BTreeSet<i64>>>()?;
            if days.len() == WEEKDAYS.len() {
                return Err(Error::argument("weekend must leave at least one working day"));
            }
            cfg.weekend = days.into_iter().collect();
        }
        HOLIDAYS => {
            let days = listed(value, name)?;
            let days = days.iter().map(|day| iso_day(day, "each holiday"));
            cfg.holidays = days.collect::<Result<_>>()?;
        }
        _ => return Err(Error::argument(format!("{} is not a setting", quoted(name)))),
    }
    Ok(cfg)
}

/// A date written year-month-day: "2026-11-16" or "2026-1-5", and in no other way.
pub fn iso_day(value: &Value, name: &str) -> Result<Date> {
    let text = value.as_str().map_or("", strip);
    let parts: Vec<&str> = text.split('-').collect();
    let part = |at: usize, sizes: std::ops::RangeInclusive<usize>| {
        parts.get(at).filter(|part| sizes.contains(&part.chars().count())).and_then(|p| number(p))
    };
    let written = part(0, 4..=4).zip(part(1, 1..=2)).zip(part(2, 1..=2));
    let Some(((year, month), day)) = written.filter(|_| parts.len() == 3) else {
        return Err(wrong(name, "a date written YYYY-MM-DD", value));
    };
    Date::new(year, month, day).ok_or_else(|| {
        Error::argument(format!("{name} {} is not a date in the calendar", shown(value)))
    })
}

/// A day of the week, Monday being 0: its name or the first three letters or more, or its number.
fn weekday(value: &Value, name: &str) -> Result<i64> {
    let number = whole(value);
    if let Some(day) = number.filter(|day| (0..=6).contains(day)) {
        return Ok(day);
    }
    let wanted = value.as_str().map_or(String::new(), |text| strip(text).to_lowercase());
    let day = WEEKDAYS.iter().position(|day| wanted.len() >= 3 && day.starts_with(&wanted));
    day.map(|day| day as i64).ok_or_else(|| {
        let value = number.map_or_else(|| value.clone(), Value::from);
        wrong(name, "a day of the week, monday to sunday", &value)
    })
}

/// A list, which can also be one text with commas: "sat,sun".
fn listed(value: &Value, name: &str) -> Result<Vec<Value>> {
    match value {
        Value::Array(all) => Ok(all.clone()),
        Value::String(text) => {
            Ok(text.split(',').filter(|part| !strip(part).is_empty()).map(Value::from).collect())
        }
        _ => Err(Error::argument(format!("{name} must be a list, got {}", kind(value)))),
    }
}

/// One of the values of a setting, whatever its capitals.
fn one_of<T: Copy>(
    name: &str,
    value: &Value,
    all: &[T],
    name_of: fn(T) -> &'static str,
) -> Result<T> {
    let wanted = value.as_str().map(|text| strip(text).to_lowercase());
    let found = all.iter().find(|one| Some(name_of(**one).to_lowercase()) == wanted);
    found.copied().ok_or_else(|| {
        let names: Vec<String> = all.iter().map(|one| quoted(name_of(*one))).collect();
        wrong(name, &format!("one of {}", names.join(", ")), value)
    })
}

/// A whole number, also as "7" or 7.0.
fn whole(value: &Value) -> Option<i64> {
    match value {
        Value::String(text) => number(strip(text)),
        Value::Number(n) => n.as_i64().or_else(|| {
            let n = n.as_f64().filter(|n| n.fract() == 0.0 && n.abs() < 1e15)?;
            Some(n as i64)
        }),
        _ => None,
    }
}

fn wrong(name: &str, what: &str, value: &Value) -> Error {
    Error::argument(format!("{name} must be {what}, got {}", shown(value)))
}

/// `value` as a message shows it.
pub fn shown(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), quoted)
}

/// What sort of value it is, in words.
pub fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "true or false",
        Value::Number(_) => "a number",
        Value::String(_) => "a text",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}
