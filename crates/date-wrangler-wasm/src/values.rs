//! Between JSON and the core's values.

use std::collections::BTreeSet;

use date_wrangler as dw;
use serde_json::{json, Value};

/// Why there is no answer: the core's error, or a value of the wrong type.
pub enum Wrong {
    Core(dw::Error),
    Type(String),
    Value(String),
}

impl From<dw::Error> for Wrong {
    fn from(error: dw::Error) -> Wrong {
        Wrong::Core(error)
    }
}

pub type Result<T> = std::result::Result<T, Wrong>;

fn must(name: &str, what: &str, got: &Value) -> Wrong {
    Wrong::Type(format!("{name} must be {what}, got {got}"))
}

fn text<'a>(given: &'a Value, name: &str) -> Result<&'a str> {
    given[name].as_str().ok_or_else(|| must(name, "text", &given[name]))
}

/// True or false, and false if it is not given.
pub fn is(given: &Value, name: &str) -> Result<bool> {
    or(given, name, false, flag)
}

fn flag(given: &Value, name: &str) -> Result<bool> {
    given[name].as_bool().ok_or_else(|| must(name, "true or false", &given[name]))
}

pub fn number(given: &Value, name: &str, other: f64) -> Result<f64> {
    let read = |given: &Value, name: &str| {
        given[name].as_f64().ok_or_else(|| must(name, "a number", &given[name]))
    };
    or(given, name, other, read)
}

fn as_whole(value: &Value, name: &str) -> Result<i64> {
    value.as_i64().ok_or_else(|| must(name, "a whole number", value))
}

pub fn whole(given: &Value, name: &str) -> Result<i64> {
    as_whole(&given[name], name)
}

fn as_day(value: &Value, name: &str) -> Result<dw::Date> {
    let day = value.as_str().ok_or_else(|| must(name, "a day", value))?;
    day.parse().map_err(|why| Wrong::Value(format!("{name}: {why}")))
}

pub fn day(given: &Value, name: &str) -> Result<dw::Date> {
    as_day(&given[name], name)
}

pub fn maybe<'a, T>(
    given: &'a Value,
    name: &str,
    read: impl Fn(&'a Value, &str) -> Result<T>,
) -> Result<Option<T>> {
    (!given[name].is_null()).then(|| read(given, name)).transpose()
}

/// `given`'s own value, or `other` if it has none.
fn or<'a, T>(
    given: &'a Value,
    name: &str,
    other: T,
    read: impl Fn(&'a Value, &str) -> Result<T>,
) -> Result<T> {
    Ok(maybe(given, name, read)?.unwrap_or(other))
}

/// What the core has a name for.
trait Named: Copy + 'static {
    fn all() -> &'static [Self];
    fn of(self) -> &'static str;
}

macro_rules! named {
    ($($kind:ident)+) => {$(
        impl Named for dw::$kind {
            fn all() -> &'static [Self] {
                dw::$kind::ALL
            }

            fn of(self) -> &'static str {
                self.name()
            }
        }
    )+};
}
named!(Grain Basis Anchor Mod DateOrder MonthNumber WeekNumbering YearLabel Strictness);
named!(Literal Folds Quoting);

/// A value by its name, whatever its capitals are.
fn as_one<T: Named>(value: &Value, name: &str) -> Result<T> {
    let said = value.as_str().map(str::trim);
    let found = said.and_then(|said| T::all().iter().find(|v| v.of().eq_ignore_ascii_case(said)));
    found.copied().ok_or_else(|| {
        let names: Vec<String> = T::all().iter().map(|v| format!("\"{}\"", v.of())).collect();
        let message = format!("{name} must be one of {}, got {value}", names.join(", "));
        if value.is_string() {
            Wrong::Value(message)
        } else {
            Wrong::Type(message)
        }
    })
}

fn one<T: Named>(given: &Value, name: &str) -> Result<T> {
    as_one(&given[name], name)
}

pub fn grain(given: &Value, name: &str) -> Result<dw::Grain> {
    one(given, name)
}

pub fn basis(given: &Value, name: &str) -> Result<dw::Basis> {
    one(given, name)
}

/// A range is a list in this order, which is shorter than an object.
pub fn from_range(r: dw::DateRange) -> Value {
    let day = |day: Option<dw::Date>| day.map(|day| day.to_string());
    json!([
        day(r.start),
        day(r.end),
        r.grain.name(),
        r.basis.name(),
        r.modifier.map(dw::Mod::name),
        r.anchor.name(),
        r.counted_in_period,
    ])
}

pub fn range(given: &Value, name: &str) -> Result<dw::DateRange> {
    let r = &given[name];
    let day = |at: usize, name: &str| (!r[at].is_null()).then(|| as_day(&r[at], name)).transpose();
    let basis = if r[3].is_null() { dw::Basis::Calendar } else { as_one(&r[3], "basis")? };
    let made =
        dw::DateRange::new(day(0, "start")?, day(1, "end")?, as_one(&r[2], "grain")?, basis)?;
    Ok(dw::DateRange {
        modifier: (!r[4].is_null()).then(|| as_one(&r[4], "mod")).transpose()?,
        anchor: if r[5].is_null() { made.anchor } else { as_one(&r[5], "anchor")? },
        counted_in_period: r[6] == true,
        ..made
    })
}

fn list<'a>(given: &'a Value, name: &str) -> Result<&'a Vec<Value>> {
    given[name].as_array().ok_or_else(|| must(name, "a list", &given[name]))
}

/// Weekdays, Monday being 0. Saturday and Sunday if none are given.
pub fn weekend(given: &Value) -> Result<Vec<i64>> {
    let days = |given, name: &str| list(given, name)?.iter().map(|d| as_whole(d, name)).collect();
    or(given, "weekend", dw::calendars::DEFAULT_WEEKEND.to_vec(), days)
}

pub fn holidays(given: &Value) -> Result<BTreeSet<dw::Date>> {
    let days = |given, name: &str| list(given, name)?.iter().map(|d| as_day(d, name)).collect();
    or(given, "holidays", BTreeSet::new(), days)
}

pub fn fiscal(given: &Value) -> Result<dw::FiscalCalendar> {
    let (given, usual) = (&given["fiscal"], dw::FiscalCalendar::default());
    let start = or(given, "startMonth", usual.start_month(), whole)?;
    Ok(dw::FiscalCalendar::new(start, or(given, "labelBy", usual.label_by(), one)?)?)
}

/// A `WranglerConfig`. What it does not say is as usual.
pub fn config(given: &Value) -> Result<dw::Config> {
    let usual = dw::Config::default();
    let config = dw::Config {
        fiscal: fiscal(given)?,
        bare_period_basis: or(given, "barePeriodBasis", usual.bare_period_basis, one)?,
        of_year_basis: maybe(given, "ofYearBasis", one)?,
        year_basis: maybe(given, "yearBasis", one)?,
        anchor: or(given, "anchor", usual.anchor, one)?,
        date_order: or(given, "dateOrder", usual.date_order, one)?,
        month_number: or(given, "monthNumber", usual.month_number, one)?,
        two_digit_pivot: or(given, "twoDigitPivot", usual.two_digit_pivot, whole)?,
        week_starts_on: or(given, "weekStartsOn", usual.week_starts_on, whole)?,
        week_numbering: or(given, "weekNumbering", usual.week_numbering, one)?,
        weekend: weekend(given)?,
        holidays: holidays(given)?,
        strictness: or(given, "strictness", usual.strictness, one)?,
    };
    config.check()?;
    Ok(config)
}

/// All the settings, and the two bases that others can stand for.
pub fn from_config(config: &dw::Config) -> Value {
    json!({
        "fiscal": {
            "startMonth": config.fiscal.start_month(),
            "labelBy": config.fiscal.label_by().name(),
        },
        "barePeriodBasis": config.bare_period_basis.name(),
        "ofYearBasis": config.of_year_basis.map(dw::Basis::name),
        "yearBasis": config.year_basis.map(dw::Basis::name),
        "anchor": config.anchor.name(),
        "dateOrder": config.date_order.name(),
        "monthNumber": config.month_number.name(),
        "twoDigitPivot": config.two_digit_pivot,
        "weekStartsOn": config.week_starts_on,
        "weekNumbering": config.week_numbering.name(),
        "weekend": config.weekend,
        "holidays": config.holidays.iter().map(|day| day.to_string()).collect::<Vec<_>>(),
        "strictness": config.strictness.name(),
        "effectiveYearBasis": config.effective_year_basis().name(),
        "effectiveOfYearBasis": config.effective_of_year_basis().name(),
    })
}

pub fn strictness(given: &Value) -> Result<Option<dw::Strictness>> {
    maybe(given, "strictness", one)
}

/// A `SqlDialect`. What it does not say is as in the plain one.
pub fn dialect(given: &Value) -> Result<dw::SqlDialect> {
    let (d, usual) = (&given["dialect"], dw::SqlDialect::plain());
    let (open, close, literal, folds, quoting) = usual.parts();
    Ok(dw::SqlDialect::new(
        or(d, "quoteOpen", open, text)?,
        or(d, "quoteClose", close, text)?,
        or(d, "literal", literal, one)?,
        or(d, "folds", folds, one)?,
        or(d, "quoting", quoting, one)?,
    )?)
}

pub fn from_dialect(dialect: &dw::SqlDialect) -> Value {
    let (open, close, literal, folds, quoting) = dialect.parts();
    json!({
        "quoteOpen": open,
        "quoteClose": close,
        "literal": literal.name(),
        "folds": folds.name(),
        "quoting": quoting.name(),
    })
}

/// How a formatter writes. What it does not say is as usual.
pub fn style(given: &Value) -> Result<dw::Style> {
    let usual = dw::Style::default();
    let own = |name: &str, other: String| {
        or(given, name, other, |given, name| Ok(text(given, name)?.to_string()))
    };
    Ok(dw::Style {
        date_format: own("dateFormat", usual.date_format)?,
        closed: own("closed", usual.closed)?,
        single: own("single", usual.single)?,
        since: own("since", usual.since)?,
        until: own("until", usual.until)?,
        before: own("before", usual.before)?,
        after: own("after", usual.after)?,
        as_of: own("asOf", usual.as_of)?,
        unbounded: own("unbounded", usual.unbounded)?,
        inclusive_end: or(given, "inclusiveEnd", usual.inclusive_end, flag)?,
        // Null is a choice of its own here.
        day_format: match given.get("dayFormat") {
            None => usual.day_format,
            Some(_) => maybe(given, "dayFormat", text)?.map(String::from),
        },
    })
}

/// Where a place in the core's bytes is in a string of JavaScript. Fastest for places in order.
pub fn places(text: &str) -> impl FnMut((usize, usize)) -> [usize; 2] + '_ {
    let (mut bytes, mut units) = (0, 0);
    let mut place = move |at: usize| {
        if at < bytes {
            (bytes, units) = (0, 0);
        }
        units += text[bytes..at].encode_utf16().count();
        bytes = at;
        units
    };
    move |(start, end)| [place(start), place(end)]
}
