//! The library as one tool that an AI agent can call: a schema, a function and one answer.
//!
//! A model is poor at the arithmetic of dates, and good at knowing when it needs some. The answer
//! has all it takes to judge it: the first and the last day of each date, which settings were
//! assumed *and changed an answer*, and why words that look like a date were not read. What is
//! around the tool -- its definition for a model, the MCP server, the command line -- passes
//! arguments in and the answer out, and decides nothing.

mod assumed;
mod schema;
mod settings;

use std::collections::BTreeSet;

use serde_json::{json, Map, Value};

pub use self::schema::{definition, input_schema, output_schema, DESCRIPTION, NAME};

use self::assumed::{relative, Answered, Reads};
use self::settings::{get, iso_day, kind, shown, with, SETTINGS};
use crate::config::{Config, Strictness};
use crate::connectors::Diagnostic;
use crate::date::Date;
use crate::error::{Error, Result};
use crate::format::{format_iso, format_range};
use crate::pipeline::YEAR_GUESSED;
use crate::text::{quoted, strip};
use crate::types::{DateMatch, DateRange};
use crate::wrangler::diagnose;

const TEXT: &str = "text";
const TODAY: &str = "today";
const TIMEZONE: &str = "timezone";

/// What day it is now in a time zone, or where the program runs if none is given. The library has
/// no clock of its own: a browser, Python and Rust each have theirs.
pub type Clock<'a> = &'a dyn Fn(Option<&str>) -> std::result::Result<Date, NoZone>;

/// There is no time zone of that name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoZone {
    /// The one that differs by its capitals alone.
    pub near: Option<String>,
}

/// What the places in a text are counted in, so that they fit the strings of a language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    /// Those of Python, and the ones that a reader would count.
    #[default]
    Characters,
    /// Rust.
    Bytes,
    /// JavaScript.
    Utf16,
}

/// What the program that has the tool decides, and not the model.
#[derive(Clone, Copy)]
pub struct Host<'a> {
    pub clock: Clock<'a>,
    /// The organisation's settings, each of which an argument can override for one call. All of
    /// them count as chosen, so none is reported as assumed.
    pub config: Option<&'a Config>,
    /// Which of those nobody chose, by the names of their arguments: they are defaults, and are
    /// reported if they changed an answer.
    pub assumed: &'a [&'a str],
    /// In place of the settings' own.
    pub strictness: Option<Strictness>,
    /// Matches below this are left out. The diagnostics stay.
    pub min_confidence: f64,
    /// Whether each match has the periods it is usually set beside: the one before it and the same
    /// one a year earlier.
    pub comparisons: bool,
    pub unit: Unit,
}

impl<'a> Host<'a> {
    pub fn new(clock: Clock<'a>) -> Host<'a> {
        Host {
            clock,
            config: None,
            assumed: &[],
            strictness: None,
            min_confidence: 0.0,
            comparisons: false,
            unit: Unit::default(),
        }
    }

    /// The settings nobody chose, of those that no argument gave.
    fn left_out(&self, given: &BTreeSet<&str>) -> Result<BTreeSet<&'a str>> {
        let mut unknown: Vec<&str> =
            self.assumed.iter().copied().filter(|name| !SETTINGS.contains(name)).collect();
        if !unknown.is_empty() {
            unknown.sort_unstable();
            unknown.dedup();
            return Err(Error::value(format!(
                "assumed holds {}; the settings are {}",
                all_quoted(&unknown),
                SETTINGS.join(", ")
            )));
        }
        if self.config.is_none() && !self.assumed.is_empty() {
            return Err(Error::value("assumed names settings of config, and there is no config"));
        }
        let all = if self.config.is_none() { &SETTINGS[..] } else { self.assumed };
        Ok(all.iter().copied().filter(|name| !given.contains(name)).collect())
    }
}

/// Run the tool on arguments as a model sent them.
///
/// Each is checked, as those of a model are not those of a programmer. The message of an
/// [`ErrorKind::Argument`](crate::error::ErrorKind::Argument) is written for the model: given back
/// as the tool's result, it says how to correct the call. Null counts as left out.
///
/// A setting that is left out is *assumed*: the text is read again with its other values, and where
/// that changes the days of a date the answer says so, with what they would be. If `assumptions` is
/// empty, nothing that was left out made a difference.
pub fn call(arguments: &Value, host: &Host) -> Result<Value> {
    let given = given(arguments)?;
    let text = match given.get(TEXT) {
        None => return Err(Error::argument("text is required: the words that hold the dates")),
        Some(Value::String(text)) => text.as_str(),
        Some(other) => {
            return Err(Error::argument(format!("text must be a string, got {}", kind(other))));
        }
    };
    let (zone, day) = day_of(&given, host.clock)?;
    let base = host.config.cloned().unwrap_or_default();
    base.check()?;
    let mut cfg = Config {
        year_basis: Some(base.effective_year_basis()),
        strictness: host.strictness.unwrap_or(base.strictness),
        ..base
    };
    let mut chosen = BTreeSet::new();
    for name in SETTINGS {
        if let Some(value) = given.get(name) {
            cfg = with(&cfg, name, value)?;
            chosen.insert(name);
        }
    }
    let left_out = host.left_out(&chosen)?;

    let (mut found, notes) = diagnose(text, day, &cfg);
    found.retain(|m| m.confidence >= host.min_confidence);
    let relative = relative(text, day, &cfg, &found);
    let places = Places::new(text, host.unit);
    let asked = Answered {
        text,
        cfg: &cfg,
        found: &found,
        relative: &relative,
        left_out: &left_out,
        places: &places,
    };
    let mut assumptions = vec![];
    if !given.contains_key(TODAY) && relative.contains(&true) {
        assumptions.push(today_assumed(day, zone, &asked));
    }
    assumptions.extend(asked.assumptions(&mut Reads::new(text, day)));

    let mut settings: Map<String, Value> =
        SETTINGS.iter().map(|name| (name.to_string(), get(&cfg, name))).collect();
    settings.insert("of_year_basis".into(), json!(cfg.effective_of_year_basis().name()));
    settings.insert(TIMEZONE.into(), json!(zone));
    let one = |(m, moves)| one_match(m, &notes, moves, host.comparisons, &places);
    Ok(json!({
        "text": text,
        "today": day.to_string(),
        "settings": settings,
        "matches": found.iter().zip(relative.iter().copied()).map(one).collect::<Vec<Value>>(),
        "assumptions": assumptions,
        "diagnostics": notes.iter().map(|note| diagnostic(note, &places)).collect::<Vec<Value>>(),
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

/// The arguments that are not null, all of which the tool has.
fn given(arguments: &Value) -> Result<Map<String, Value>> {
    let Value::Object(all) = arguments else {
        let kind = kind(arguments);
        return Err(Error::argument(format!("the arguments must be an object, got {kind}")));
    };
    let known = [TEXT, TODAY, TIMEZONE].into_iter().chain(SETTINGS);
    let known: Vec<&str> = known.collect();
    let mut unknown: Vec<&str> =
        all.keys().map(String::as_str).filter(|name| !known.contains(name)).collect();
    if !unknown.is_empty() {
        unknown.sort_unstable();
        return Err(Error::argument(format!(
            "unknown argument{} {}; the arguments are {}",
            if unknown.len() > 1 { "s" } else { "" },
            all_quoted(&unknown),
            known.join(", ")
        )));
    }
    let given = all.iter().filter(|(_, value)| !value.is_null());
    Ok(given.map(|(name, value)| (name.clone(), value.clone())).collect())
}

fn all_quoted(names: &[&str]) -> String {
    names.iter().map(|name| quoted(name)).collect::<Vec<_>>().join(", ")
}

/// The time zone, if there is one, and the day that is today.
fn day_of<'a>(given: &'a Map<String, Value>, clock: Clock) -> Result<(Option<&'a str>, Date)> {
    let zone = match given.get(TIMEZONE) {
        None => None,
        Some(value) => {
            let name = value.as_str().map(strip).filter(|name| !name.is_empty());
            Some((value, name.ok_or_else(|| no_zone(value, None))?))
        }
    };
    // A zone that is not there is a mistake even if the day is given.
    let there =
        zone.map(|(value, name)| clock(Some(name)).map_err(|none| no_zone(value, none.near)));
    let day = match (there.transpose()?, given.get(TODAY)) {
        (_, Some(day)) => iso_day(day, TODAY)?,
        (Some(there), None) => there,
        (None, None) => {
            clock(None).map_err(|_| Error::value("there is no clock here: pass today"))?
        }
    };
    Ok((zone.map(|zone| zone.1), day))
}

fn no_zone(value: &Value, near: Option<String>) -> Error {
    let value = shown(value);
    Error::argument(match near {
        Some(near) => format!("timezone {value} is not an IANA name; it is {}", quoted(&near)),
        None => format!("timezone must be an IANA name such as 'Asia/Kolkata', got {value}"),
    })
}

fn today_assumed(day: Date, zone: Option<&str>, asked: &Answered) -> Value {
    let clock = zone
        .map_or_else(|| "the clock where this runs".into(), |zone| format!("the clock in {zone}"));
    let matches = asked.found.iter().zip(asked.relative).filter(|(_, moves)| **moves);
    json!({
        "setting": TODAY,
        "assumed": day.to_string(),
        "note": format!(
            "Relative dates count from today, taken as {day} from {clock}. Pass today as the \
             user's date to be sure."
        ),
        "matches": matches.map(|(m, _)| asked.place(m)).collect::<Vec<Value>>(),
    })
}

/// A match for a reader that is a model: first its days, the last of them included, and then all
/// else, where `range.end` is the day after.
///
/// `notes` are the diagnostics about its own words, and that its year is not written, which the
/// confidence alone says. Where a lower confidence has no note, it is a date of numbers alone, a
/// bare year or the like, whose other reading is in `assumptions` if a setting decides it.
fn one_match(
    m: &DateMatch,
    diagnostics: &[Diagnostic],
    relative: bool,
    comparisons: bool,
    places: &Places,
) -> Value {
    let within = |d: &&Diagnostic| m.span.0 <= d.span.0 && d.span.1 <= m.span.1;
    let mut notes: Vec<&str> =
        diagnostics.iter().filter(within).map(|d| d.reason.as_str()).collect();
    if m.confidence == YEAR_GUESSED {
        notes.push("The year is not written, so it is taken from today.");
    }
    let mut out = json!({ "text": m.text, "span": places.of(m.span) });
    days(&m.range, &mut out);
    out["confidence"] = json!(m.confidence);
    out["notes"] = json!(notes);
    out["relative_to_today"] = json!(relative);
    if let Value::Object(rest) = m.to_json() {
        for (key, value) in rest {
            if out.get(&key).is_none() {
                out[key] = value;
            }
        }
    }
    out["iso"] = json!(format_iso(&m.range));
    if comparisons {
        out["comparisons"] = json!({
            "previous": other_days(m.range.previous()),
            "year_earlier": other_days(m.range.year_earlier()),
        });
    }
    out
}

/// The days of a period, or null for one that is not: of a range without an end, or before the
/// year 1.
fn other_days(range: Result<DateRange>) -> Value {
    let Ok(range) = range else { return Value::Null };
    let mut out = json!({});
    days(&range, &mut out);
    out
}

/// A range in words, and its first and last day, in `out`.
fn days(range: &DateRange, out: &mut Value) {
    out["reads_as"] = json!(format_range(range));
    out["first_day"] = json!(range.start.map(|day| day.to_string()));
    out["last_day"] = json!(range.end_inclusive().map(|day| day.to_string()));
}

fn diagnostic(d: &Diagnostic, places: &Places) -> Value {
    json!({ "text": d.text, "span": places.of(d.span), "rule": d.rule, "reason": d.reason })
}

/// The places in a text, counted in a [`Unit`]. None where those are the bytes.
struct Places(Option<Vec<usize>>);

impl Places {
    fn new(text: &str, unit: Unit) -> Places {
        if unit == Unit::Bytes || text.is_ascii() {
            return Places(None);
        }
        let mut before = Vec::with_capacity(text.len() + 1);
        let mut count = 0;
        for c in text.chars() {
            before.extend(std::iter::repeat_n(count, c.len_utf8()));
            count += if unit == Unit::Utf16 { c.len_utf16() } else { 1 };
        }
        before.push(count);
        Places(Some(before))
    }

    fn of(&self, span: (usize, usize)) -> [usize; 2] {
        let at = |byte: usize| self.0.as_ref().map_or(byte, |before| before[byte]);
        [at(span.0), at(span.1)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;

    fn clock(zone: Option<&str>) -> std::result::Result<Date, NoZone> {
        match zone {
            None => Ok("2026-11-16".parse().unwrap()),
            Some("Asia/Kolkata") => Ok("2026-11-17".parse().unwrap()),
            Some("asia/kolkata") => Err(NoZone { near: Some("Asia/Kolkata".into()) }),
            Some(_) => Err(NoZone::default()),
        }
    }

    fn answer(arguments: Value) -> Value {
        call(&arguments, &Host::new(&clock)).unwrap()
    }

    fn assumed(answer: &Value) -> Vec<&str> {
        let all = answer["assumptions"].as_array().unwrap();
        all.iter().map(|one| one["setting"].as_str().unwrap()).collect()
    }

    #[test]
    fn a_date_has_its_first_and_last_day() {
        let answer = answer(json!({"text": "Revenue for Q3 FY24", "today": "2026-11-16"}));
        let one = &answer["matches"][0];
        assert_eq!((&one["text"], &one["span"]), (&json!("Q3 FY24"), &json!([12, 19])));
        assert_eq!(
            (&one["first_day"], &one["last_day"]),
            (&json!("2023-10-01"), &json!("2023-12-31"))
        );
        assert_eq!(assumed(&answer), ["fiscal_start_month", "fiscal_year_label"]);
    }

    #[test]
    fn only_what_changed_an_answer_is_assumed() {
        assert!(assumed(&answer(json!({"text": "15 March 2024"}))).is_empty());
        let numbers = answer(json!({"text": "03/04/2024"}));
        assert_eq!(assumed(&numbers), ["date_order"]);
        assert_eq!(
            numbers["assumptions"][0]["matches"][0]["otherwise"][0]["first_day"],
            "2024-03-04"
        );
        assert!(assumed(&answer(json!({"text": "03/04/2024", "date_order": "mdy"}))).is_empty());
        let work = answer(json!({"text": "5 business days ago", "timezone": " Asia/Kolkata "}));
        assert_eq!(assumed(&work), ["today", "weekend", "holidays"]);
        assert_eq!(
            (&work["today"], &work["settings"]["timezone"]),
            (&json!("2026-11-17"), &json!("Asia/Kolkata"))
        );
    }

    #[test]
    fn the_programs_own_settings_are_not_assumed_unless_it_says_so() {
        let config = Config { date_order: crate::config::DateOrder::Mdy, ..Config::default() };
        let host = Host { config: Some(&config), ..Host::new(&clock) };
        let text = json!({"text": "03/04/2024"});
        let chosen = call(&text, &host).unwrap();
        assert_eq!(chosen["matches"][0]["first_day"], "2024-03-04");
        assert!(assumed(&chosen).is_empty());
        let host = Host { assumed: &["date_order"], ..host };
        assert_eq!(assumed(&call(&text, &host).unwrap()), ["date_order"]);
        for host in [Host { config: None, ..host }, Host { assumed: &["order"], ..host }] {
            assert_eq!(call(&text, &host).unwrap_err().kind(), ErrorKind::Value);
        }
    }

    #[test]
    fn a_wrong_call_is_told_how_to_be_right() {
        for (arguments, says) in [
            (json!(["Q1"]), "the arguments must be an object, got a list"),
            (json!({"text": "Q1", "year": 4}), "unknown argument 'year'; the arguments are text, "),
            (json!({"text": null}), "text is required"),
            (json!({"text": 2024}), "text must be a string, got a number"),
            (json!({"text": "Q1", "fiscal_start_month": true}), "a month number, 1-12, got true"),
            (json!({"text": "Q1", "fiscal_start_month": 7.5}), "1-12, got 7.5"),
            (json!({"text": "Q1", "date_order": "DYM"}), "one of 'DMY', 'MDY', 'YMD', got 'DYM'"),
            (json!({"text": "Q1", "week_starts_on": "su"}), "monday to sunday, got 'su'"),
            (json!({"text": "Q1", "weekend": WEEK}), "at least one working day"),
            (json!({"text": "Q1", "weekend": {"sat": 1}}), "weekend must be a list, got an object"),
            (json!({"text": "Q1", "holidays": ["25/12/2026"]}), "each holiday must be a date"),
            (json!({"text": "Q1", "today": "20261116"}), "YYYY-MM-DD, got '20261116'"),
            (json!({"text": "Q1", "today": "2026-02-30"}), "is not a date in the calendar"),
            (json!({"text": "Q1", "timezone": "asia/kolkata"}), "it is 'Asia/Kolkata'"),
            (json!({"text": "Q1", "timezone": "IST", "today": "2026-11-16"}), "IANA name such as"),
        ] {
            let wrong = call(&arguments, &Host::new(&clock)).unwrap_err();
            assert_eq!(wrong.kind(), ErrorKind::Argument);
            assert!(wrong.message().contains(says), "{arguments}: {wrong}");
        }
    }

    const WEEK: &str = "mon,tue,wed,thu,fri,sat,sun";

    #[test]
    fn a_place_is_counted_as_the_language_counts() {
        let text = json!({"text": "😀é May 2024"});
        for (unit, span) in
            [(Unit::Characters, [3, 11]), (Unit::Utf16, [4, 12]), (Unit::Bytes, [7, 15])]
        {
            let answer = call(&text, &Host { unit, ..Host::new(&clock) }).unwrap();
            assert_eq!(answer["matches"][0]["span"], json!(span));
        }
    }

    #[test]
    fn every_key_of_an_answer_is_in_the_schema() {
        fn holds(value: &Value, schema: &Value) {
            match value {
                Value::Object(all) => {
                    for name in schema["required"].as_array().into_iter().flatten() {
                        assert!(all.contains_key(name.as_str().unwrap()), "{name}");
                    }
                    for (key, value) in all {
                        assert!(schema["properties"].get(key).is_some(), "{key}");
                        holds(value, &schema["properties"][key]);
                    }
                }
                Value::Array(all) if schema.get("items").is_some() => {
                    all.iter().for_each(|one| holds(one, &schema["items"]));
                }
                _ => {
                    let allowed = schema["enum"].as_array();
                    assert!(allowed.is_none_or(|all| all.contains(value)), "{value}");
                }
            }
        }
        let host = Host { comparisons: true, ..Host::new(&clock) };
        for text in
            ["Q1 and Q3", "from May to June", "since 03/04/2024", "last week of 30 February"]
        {
            holds(&call(&json!({ "text": text }), &host).unwrap(), &output_schema());
        }
    }
}
