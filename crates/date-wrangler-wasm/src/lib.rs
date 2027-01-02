//! The Rust core for JavaScript.
//!
//! The rules are in the crate `date-wrangler`. Questions and answers are JSON, since both sides read
//! that fast. What people call, with its types and documentation, is in `javascript/src`.

mod values;

use std::cell::RefCell;
use std::rc::Rc;

use date_wrangler as dw;
use dw::calendars as c;
use dw::tool::{Host, NoZone, Unit};
use serde_json::{json, Value};
use wasm_bindgen::prelude::*;

use crate::values::*;

#[wasm_bindgen]
extern "C" {
    /// What the core cannot do by itself: `javascript/src/core.ts` has it.
    pub type Program;

    /// The day it is in a time zone, or here. "~" and a name if that one was meant, and nothing if
    /// there is no such zone.
    #[wasm_bindgen(method)]
    fn today(this: &Program, zone: Option<String>) -> Option<String>;

    /// What the formatter of this call makes of a range. Nothing if it failed.
    #[wasm_bindgen(method)]
    fn write(this: &Program, range: &str) -> Option<String>;
}

thread_local! {
    static PROGRAM: RefCell<Option<Rc<Program>>> = const { RefCell::new(None) };
    /// The settings of the last call as they were written: most calls have the same.
    static LAST: RefCell<Option<(String, Rc<dw::Config>)>> = const { RefCell::new(None) };
}

/// Say who is asking, before the first question.
#[wasm_bindgen]
pub fn connect(program: Program) {
    PROGRAM.set(Some(Rc::new(program)));
}

fn program() -> Option<Rc<Program>> {
    PROGRAM.with_borrow(Clone::clone)
}

/// The day it is, by JavaScript's clock.
fn clock(zone: Option<&str>) -> std::result::Result<dw::Date, NoZone> {
    let said = program().and_then(|program| program.today(zone.map(String::from)));
    let said = said.ok_or_else(NoZone::default)?;
    match said.strip_prefix('~') {
        Some(near) => Err(NoZone { near: Some(near.into()) }),
        None => said.parse().map_err(|_| NoZone::default()),
    }
}

/// The settings in `written`, or the default ones.
fn settings(written: &str) -> Result<Rc<dw::Config>> {
    let known = LAST.with_borrow(|last| match last {
        Some((text, config)) if text == written => Some(config.clone()),
        _ => None,
    });
    if let Some(config) = known {
        return Ok(config);
    }
    let made = if written.is_empty() { dw::Config::default() } else { config(&parsed(written)?)? };
    let made = Rc::new(made);
    LAST.set(Some((written.into(), made.clone())));
    Ok(made)
}

fn parsed(written: &str) -> Result<Value> {
    if written.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(written).map_err(|why| Wrong::Type(why.to_string()))
}

/// Answer `question` about `text`. `given` and `config` are JSON, or nothing.
///
/// The answer is JSON too, `{"error": ...}` if there is none.
#[wasm_bindgen]
pub fn ask(question: &str, text: &str, given: &str, config: &str) -> String {
    let answer = parsed(given).and_then(|given| answer(question, text, &given, config));
    let (kind, message) = match answer {
        Ok(answer) => return answer.to_string(),
        Err(Wrong::Type(message)) => ("type", message),
        Err(Wrong::Value(message)) => ("value", message),
        Err(Wrong::Core(error)) => {
            let kind = match error.kind() {
                dw::ErrorKind::Unresolvable => "unresolvable",
                dw::ErrorKind::Overflow => "overflow",
                dw::ErrorKind::Argument => "argument",
                _ => "value",
            };
            (kind, error.to_string())
        }
    };
    json!({"error": {"kind": kind, "message": message}}).to_string()
}

fn answer(question: &str, text: &str, given: &Value, config: &str) -> Result<Value> {
    Ok(match question {
        "parse" => found(text, dw::parse(text, day(given, "today")?, &*settings(config)?)),
        "parse one" => {
            let one = dw::parse_one(text, day(given, "today")?, &*settings(config)?);
            found(text, one.into_iter().collect())
        }
        "diagnose" => {
            let (matches, notes) = dw::diagnose(text, day(given, "today")?, &*settings(config)?);
            let mut place = places(text);
            let one = |d: dw::Diagnostic| json!([d.text, place(d.span), d.rule, d.reason]);
            json!([found(text, matches), notes.into_iter().map(one).collect::<Vec<_>>()])
        }
        "edits" => edits(text, given, &*settings(config)?)?,
        "describe" => dw::describe(&*settings(config)?, day(given, "today")?).into(),
        "periodOf" => {
            let basis = maybe(given, "basis", basis)?;
            let (day, grain) = (day(given, "day")?, grain(given, "grain")?);
            from_range(dw::period_of(day, grain, &*settings(config)?, basis)?)
        }
        "config" => from_config(&*settings(config)?),
        "constants" => json!([env!("CARGO_PKG_VERSION"), dw::YEAR_GUESSED, dw::MIN_CONFIDENCE]),
        "tool" => tool(given, config)?,
        "tool definition" => dw::tool::definition(),
        "tool output" => dw::tool::output_schema(),
        "command line" => {
            let words = given.as_array().into_iter().flatten().filter_map(Value::as_str);
            let words: Vec<String> = words.map(String::from).collect();
            let done = dw::cli::run(&words, &clock);
            json!([done.out, done.err, done.code])
        }
        "mcp" => {
            let server = dw::mcp::Server::new(Host::new(&clock));
            let mut server = server.resume(given["opened"].as_str().unwrap_or_default());
            json!([server.answer(text), server.opened()])
        }
        _ if given["range"].is_array() => of_range(question, text, given)?,
        _ => of_calendar(question, text, given)?,
    })
}

/// The matches of a text, each a list in the order of `RawMatch` in `javascript/src/match.ts`.
fn found(text: &str, matches: Vec<dw::DateMatch>) -> Value {
    let mut place = places(text);
    let one = |m: dw::DateMatch| {
        json!([
            from_range(m.range),
            m.text,
            place(m.span),
            m.confidence,
            m.group,
            m.joined_by.map(dw::JoinedBy::name),
            m.endpoints.map(|(a, b)| [from_range(a), from_range(b)]),
        ])
    };
    matches.into_iter().map(one).collect()
}

/// Which places of the text to change, and to what: JavaScript cuts them from its own text, so what
/// is not changed is not touched.
fn edits(text: &str, given: &Value, config: &dw::Config) -> Result<Value> {
    let how = dw::Rewrite {
        min_confidence: number(given, "minConfidence", dw::MIN_CONFIDENCE)?,
        keep_text: is(given, "keepText")?,
    };
    let today = day(given, "today")?;
    let own = |r: &dw::DateRange| {
        let written = program().and_then(|program| program.write(&from_range(*r).to_string()));
        written.ok_or_else(|| Wrong::Type("the formatter failed".into()))
    };
    let edits = if is(given, "formatter")? {
        dw::edits(text, today, config, how, own)?
    } else {
        dw::edits(text, today, config, how, |r| Ok::<_, Wrong>(dw::format_range(r)))?
    };
    let mut place = places(text);
    Ok(edits.into_iter().map(|edit| json!([place(edit.span), edit.dates])).collect())
}

fn tool(given: &Value, written: &str) -> Result<Value> {
    let config = (!written.is_empty()).then(|| settings(written)).transpose()?;
    let assumed = given["assumed"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let assumed: Vec<&str> = assumed.collect();
    let host = Host {
        config: config.as_deref(),
        assumed: &assumed,
        strictness: strictness(given)?,
        min_confidence: number(given, "minConfidence", 0.0)?,
        comparisons: is(given, "comparisons")?,
        unit: Unit::Utf16,
        ..Host::new(&clock)
    };
    Ok(dw::tool::call(&given["arguments"], &host)?)
}

fn ranges(all: impl IntoIterator<Item = dw::DateRange>) -> Value {
    all.into_iter().map(from_range).collect()
}

/// What a range can do.
fn of_range(question: &str, text: &str, given: &Value) -> Result<Value> {
    /// How many days `iterDays` gets at once.
    const DAYS: usize = 1000;
    let r = range(given, "range")?;
    let other = || range(given, "other");
    Ok(match question {
        "check" => from_range(r),
        "endInclusive" => json!(r.end_inclusive().map(|day| day.to_string())),
        "days" => json!(r.days()),
        "businessDays" => json!(r.business_days(&weekend(given)?, &holidays(given)?)),
        "contains" => r.contains(day(given, "day")?).into(),
        "clamp" => from_range(r.clamp(maybe(given, "lo", day)?, maybe(given, "hi", day)?)),
        "overlaps" => r.overlaps(&other()?).into(),
        "covers" => r.covers(&other()?).into(),
        "intersection" => from_range(r.intersection(&other()?)),
        "hull" => from_range(r.hull(&other()?)),
        "union" => from_range(r.union(&other()?)?),
        "difference" => ranges(r.difference(&other()?)),
        "shift" => from_range(r.shift(whole(given, "periods")?, maybe(given, "grain", grain)?)?),
        "previous" => from_range(r.previous()?),
        "yearEarlier" => from_range(r.year_earlier()?),
        "split" => ranges(r.split(grain(given, "grain")?)?),
        "iterDays" => r.iter_days()?.take(DAYS).map(|day| day.to_string()).collect(),
        "sql" => r.sql(text, is(given, "inclusive")?, &dialect(given)?).into(),
        "toString" => r.to_string().into(),
        "toJSON" => r.to_json(),
        "formatIso" => dw::format_iso(&r).into(),
        "formatRange" => dw::format_range(&r).into(),
        "write" => dw::Formatter::new(style(&given["style"])?)?.write(&r).into(),
        _ => return Err(Wrong::Type(format!("no such question: {question}"))),
    })
}

/// The arithmetic of `calendars`, and what is made without a range.
fn of_calendar(question: &str, text: &str, given: &Value) -> Result<Value> {
    let number = |name: &str| whole(given, name);
    let starts_on = || Ok::<_, Wrong>(maybe(given, "weekStartsOn", whole)?.unwrap_or(0));
    let to_text = |day: dw::Date| Value::from(day.to_string());
    Ok(match question {
        "range from JSON" => from_range(dw::DateRange::from_json(given)?),
        "match from JSON" => {
            let m = dw::DateMatch::from_json(given)?;
            // Its place is in JavaScript's units already.
            let (start, end) = m.span;
            let mut found = found("", vec![dw::DateMatch { span: (0, 0), ..m }]);
            found[0][2] = json!([start, end]);
            found
        }
        "check style" => dw::Formatter::new(style(given)?).map(|_| Value::Null)?,
        "dialect" if text.is_empty() => from_dialect(&dialect(given)?),
        "dialect" => from_dialect(&preset(text)?),
        "identifier" => dialect(given)?.identifier(text).into(),
        "dateLiteral" => dialect(given)?.date_literal(day(given, "day")?).into(),
        "calendar" => {
            let made = match text {
                "" => fiscal(given)?,
                "india" => dw::FiscalCalendar::india(),
                "uk" => dw::FiscalCalendar::uk(),
                "australia" => dw::FiscalCalendar::australia(),
                "usFederal" => dw::FiscalCalendar::us_federal(),
                _ => dw::FiscalCalendar::calendar(),
            };
            let (start, end, label) = (made.start_month(), made.end_month(), made.label_by());
            json!([start, label.name(), end, made.is_calendar_aligned(), made.to_string()])
        }
        "addMonths" => to_text(c::add_months(day(given, "day")?, number("n")?)?),
        "isBusinessDay" => {
            c::is_business_day(day(given, "day")?, &weekend(given)?, &holidays(given)?).into()
        }
        "addBusinessDays" => {
            let (weekend, holidays) = (weekend(given)?, holidays(given)?);
            to_text(c::add_business_days(day(given, "day")?, number("n")?, &weekend, &holidays)?)
        }
        "countBusinessDays" => {
            let (start, end) = (day(given, "start")?, day(given, "end")?);
            c::count_business_days(start, end, &weekend(given)?, &holidays(given)?).into()
        }
        "fiscalYearStart" => to_text(c::fiscal_year_start(number("label")?, &fiscal(given)?)?),
        "fiscalYearOf" => c::fiscal_year_of(day(given, "day")?, &fiscal(given)?).into(),
        "yearRange" => {
            from_range(c::year_range(number("label")?, &fiscal(given)?, basis(given, "basis")?)?)
        }
        "halfRange" => {
            let (label, half) = (number("label")?, number("half")?);
            from_range(c::half_range(label, half, &fiscal(given)?, basis(given, "basis")?)?)
        }
        "quarterRange" => {
            let (label, quarter) = (number("label")?, number("quarter")?);
            from_range(c::quarter_range(label, quarter, &fiscal(given)?, basis(given, "basis")?)?)
        }
        "monthRange" => from_range(c::month_range(number("year")?, number("month")?)?),
        "fiscalMonthRange" => {
            let (label, index) = (number("label")?, number("index")?);
            from_range(c::fiscal_month_range(label, index, &fiscal(given)?)?)
        }
        "weekRange" => from_range(c::week_range(day(given, "day")?, starts_on()?)?),
        "isoWeekRange" => from_range(c::iso_week_range(number("year")?, number("week")?)?),
        "numberedWeekRange" => {
            let (year, week) = (number("year")?, number("week")?);
            from_range(c::numbered_week_range(year, week, starts_on()?)?)
        }
        "dayRange" => from_range(c::day_range(day(given, "day")?)?),
        _ => return Err(Wrong::Type(format!("no such question: {question}"))),
    })
}

/// The dialect of a database.
fn preset(name: &str) -> Result<dw::SqlDialect> {
    use dw::SqlDialect as D;
    Ok(match name {
        "plain" => D::plain(),
        "ansi" => D::ansi(),
        "postgres" => D::postgres(),
        "oracle" => D::oracle(),
        "snowflake" => D::snowflake(),
        "redshift" => D::redshift(),
        "tsql" => D::tsql(),
        "fabric" => D::fabric(),
        "mysql" => D::mysql(),
        "bigquery" => D::bigquery(),
        "databricks" => D::databricks(),
        "hana" => D::hana(),
        "sqlite" => D::sqlite(),
        _ => return Err(Wrong::Value(format!("no dialect is called {name:?}"))),
    })
}
