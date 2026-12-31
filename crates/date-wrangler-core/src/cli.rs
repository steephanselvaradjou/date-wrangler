//! `date-wrangler "q1 fy25"`: what a phrase means, without a program to write.
//!
//! The table and `--json` are both the answer of [`tool::call`], so an agent that runs this command
//! gets what one that calls the tool gets.

use serde_json::{json, Map, Value};

use crate::config::{DateOrder, MonthNumber, Strictness, WeekNumbering, YearLabel};
use crate::error::Result;
use crate::sql::SqlDialect;
use crate::text::quoted;
use crate::tool::{self, Clock, Host};
use crate::types::{Anchor, Basis, DateRange, Mod};

/// What the program prints, and its exit code: 0 for an answer, 1 if there is no date in the text,
/// and 2 for a wrong option.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub out: String,
    pub err: String,
    pub code: u8,
}

const USAGE: &str = "usage: date-wrangler [-h] [--today YYYY-MM-DD] [--tz ZONE] [--fiscal-start M]
                     [--label-by {end_year,start_year}]
                     [--basis {fiscal,calendar}]
                     [--year-basis {fiscal,calendar}]
                     [--anchor {anchored,rolling}] [--date-order {DMY,MDY,YMD}]
                     [--month-number {day,year}] [--two-digit-pivot N]
                     [--strictness {strict,balanced,greedy}]
                     [--week-starts-on D] [--week-numbering {iso,january_1}]
                     [--weekend DAYS] [--holidays DATES] [--min-confidence C]
                     [--json] [--version]
                     text [text ...]
";
const HELP: &str = "
Wrangles messy human dates into clean ranges.

positional arguments:
  text                  text to parse

options:
  -h, --help            show this help message and exit
  --today YYYY-MM-DD    resolve relative dates as of this day
  --tz ZONE             take today's date in this timezone, e.g. Asia/Kolkata
  --fiscal-start M      fiscal year start month (default 4)
  --label-by {end_year,start_year}
                        which year names a fiscal year (default end_year)
  --basis {fiscal,calendar}
                        default for --year-basis (default calendar)
  --year-basis {fiscal,calendar}
                        how every year and period that does not say fiscal or
                        calendar is read (default: follow --basis)
  --anchor {anchored,rolling}
                        what 'last month' means (default anchored)
  --date-order {DMY,MDY,YMD}
                        how 03/04/2024 is read (default DMY)
  --month-number {day,year}
                        what two digits after a month name are: 'jan 24'
                        (default day)
  --two-digit-pivot N   two-digit years at or below N are 20xx, above it 19xx
                        (default 68)
  --strictness {strict,balanced,greedy}
  --week-starts-on D    0=Monday (default) through 6=Sunday, or the day's name
  --week-numbering {iso,january_1}
                        which week is week 1: the ISO one, or the one that holds
                        1 January (default iso)
  --weekend DAYS        non-working days for business-day phrases, comma-
                        separated, e.g. fri,sat (default sat,sun)
  --holidays DATES      non-working dates, comma-separated YYYY-MM-DD (default
                        none)
  --min-confidence C    drop matches below this, e.g. 0.9 to exclude flagged
                        reads
  --json                emit JSON instead of a table: the matches with their
                        first and last days, the settings assumed that changed
                        an answer, and diagnostics
  --version             show program's version number and exit
";

/// What an option takes.
#[derive(Clone, Copy)]
enum Takes {
    /// Nothing: it is there or not.
    Nothing,
    /// A text, which the tool checks.
    Text,
    Number,
    One(fn() -> Vec<&'static str>),
}

/// The options, each with the argument of the tool that it is. Those of the program have none.
const OPTIONS: [(&str, &str, Takes); 19] = [
    ("--help", "", Takes::Nothing),
    ("--today", "today", Takes::Text),
    ("--tz", "timezone", Takes::Text),
    ("--fiscal-start", "fiscal_start_month", Takes::Text),
    ("--label-by", "fiscal_year_label", Takes::One(|| names(YearLabel::ALL, YearLabel::name))),
    ("--basis", BASIS, Takes::One(|| names(Basis::ALL, Basis::name))),
    ("--year-basis", "year_basis", Takes::One(|| names(Basis::ALL, Basis::name))),
    ("--anchor", "anchor", Takes::One(|| names(Anchor::ALL, Anchor::name))),
    ("--date-order", "date_order", Takes::One(|| names(DateOrder::ALL, DateOrder::name))),
    ("--month-number", "month_number", Takes::One(|| names(MonthNumber::ALL, MonthNumber::name))),
    ("--two-digit-pivot", "two_digit_pivot", Takes::Text),
    ("--strictness", STRICTNESS, Takes::One(|| names(Strictness::ALL, Strictness::name))),
    ("--week-starts-on", "week_starts_on", Takes::Text),
    (
        "--week-numbering",
        "week_numbering",
        Takes::One(|| names(WeekNumbering::ALL, WeekNumbering::name)),
    ),
    ("--weekend", "weekend", Takes::Text),
    ("--holidays", "holidays", Takes::Text),
    ("--min-confidence", MIN_CONFIDENCE, Takes::Number),
    ("--json", "", Takes::Nothing),
    ("--version", "", Takes::Nothing),
];
// These are of the program and not arguments of the tool.
const BASIS: &str = "basis";
const STRICTNESS: &str = "strictness";
const MIN_CONFIDENCE: &str = "min_confidence";

fn names<T: Copy>(all: &[T], name: fn(T) -> &'static str) -> Vec<&'static str> {
    all.iter().map(|value| name(*value)).collect()
}

/// Run the program on its arguments, without the name of the program itself.
pub fn run(arguments: &[String], clock: Clock) -> Outcome {
    let options = match read_options(arguments) {
        Ok(options) => options,
        Err(outcome) => return outcome,
    };
    options.run(clock).unwrap_or_else(|error| Outcome {
        err: format!("error: {error}\n"),
        code: 2,
        ..Outcome::default()
    })
}

/// [`run`] by the clock of the machine.
#[cfg(feature = "cli")]
pub fn main(arguments: &[String]) -> Outcome {
    run(arguments, &crate::clock::today)
}

#[derive(Default)]
struct Options {
    words: Vec<String>,
    /// By the names that the tool has for them.
    settings: Map<String, Value>,
    json: bool,
}

fn wrong(message: &str) -> Outcome {
    let err = format!("{USAGE}date-wrangler: error: {message}\n");
    Outcome { err, code: 2, ..Outcome::default() }
}

fn printed(out: String) -> Outcome {
    Outcome { out, ..Outcome::default() }
}

fn read_options(arguments: &[String]) -> std::result::Result<Options, Outcome> {
    let mut options = Options::default();
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        if argument == "--" {
            options.words.extend(rest.by_ref().cloned()); // all that is left is text
            break;
        }
        if is_text(argument) {
            options.words.push(argument.clone());
            continue;
        }
        let (name, value) = match argument.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
            _ => (argument.as_str(), None),
        };
        let (name, key, takes) = option_of(name, argument)?;
        if let Takes::Nothing = takes {
            if value.is_some() {
                return Err(wrong(&format!("argument {name}: takes no value")));
            }
            match name {
                "--help" => return Err(printed(format!("{USAGE}{HELP}"))),
                "--version" => {
                    return Err(printed(format!("date-wrangler {}\n", env!("CARGO_PKG_VERSION"))));
                }
                _ => options.json = true,
            }
            continue;
        }
        let next = || rest.next().filter(|next| is_text(next)).cloned();
        let Some(value) = value.or_else(next) else {
            return Err(wrong(&format!("argument {name}: expected one argument")));
        };
        let value = checked(&value, takes)
            .map_err(|message| wrong(&format!("argument {name}: {message}")))?;
        options.settings.insert(key.into(), value);
    }
    if options.words.is_empty() {
        return Err(wrong("the following arguments are required: text"));
    }
    Ok(options)
}

/// Whether an argument is text and not an option: "-5 days" and "- 3 May" are.
fn is_text(argument: &str) -> bool {
    let Some(rest) = argument.strip_prefix('-') else { return true };
    let number = rest.starts_with(|c: char| c.is_ascii_digit() || c == '.');
    rest.is_empty() || number || (argument.contains(' ') && !argument.contains('='))
}

/// The option that `name` is, or that alone begins with it.
fn option_of(
    name: &str,
    argument: &str,
) -> std::result::Result<(&'static str, &'static str, Takes), Outcome> {
    let name = if name == "-h" { "--help" } else { name };
    if let Some(found) = OPTIONS.iter().find(|option| option.0 == name) {
        return Ok(*found);
    }
    let begun = |option: &&(&str, &str, Takes)| name.len() > 2 && option.0.starts_with(name);
    let found: Vec<_> = OPTIONS.iter().filter(begun).collect();
    match found[..] {
        [one] => Ok(*one),
        [] => Err(wrong(&format!("unrecognized arguments: {argument}"))),
        _ => {
            let names: Vec<&str> = found.iter().map(|option| option.0).collect();
            Err(wrong(&format!("ambiguous option: {name} could match {}", names.join(", "))))
        }
    }
}

fn checked(value: &str, takes: Takes) -> std::result::Result<Value, String> {
    let invalid = |what: &str| format!("invalid {what}: {}", quoted(value));
    match takes {
        Takes::Number => {
            let number = value.trim().parse::<f64>().ok().filter(|number| number.is_finite());
            number.map(|number| json!(number)).ok_or_else(|| invalid("number"))
        }
        Takes::One(allowed) => {
            let allowed = allowed();
            if allowed.contains(&value) {
                return Ok(json!(value));
            }
            let allowed: Vec<String> = allowed.into_iter().map(quoted).collect();
            Err(format!("{} (choose from {})", invalid("choice"), allowed.join(", ")))
        }
        Takes::Text | Takes::Nothing => Ok(json!(value)),
    }
}

impl Options {
    fn run(mut self, clock: Clock) -> Result<Outcome> {
        let strictness = self.settings.shift_remove(STRICTNESS);
        let min_confidence = self.settings.shift_remove(MIN_CONFIDENCE);
        if let Some(basis) = self.settings.shift_remove(BASIS) {
            self.settings.entry("year_basis").or_insert(basis);
        }
        let host = Host {
            strictness: strictness.as_ref().and_then(Value::as_str).and_then(Strictness::from_name),
            // Here and not on the matches, so that the reasons are still told.
            min_confidence: min_confidence.and_then(|c| c.as_f64()).unwrap_or(0.0),
            ..Host::new(clock)
        };
        self.settings.insert("text".into(), json!(self.words.join(" ")));
        let answer = tool::call(&self.settings.into(), &host)?;
        if self.json {
            return Ok(printed(ascii(&format!("{answer:#}\n"))));
        }
        table(&answer)
    }
}

/// JSON with what is not of ASCII written as `\u00e9`, which every terminal shows and every program
/// reads.
fn ascii(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        if c <= '~' {
            out.push(c);
            continue;
        }
        for unit in c.encode_utf16(&mut [0; 2]) {
            out.push_str(&format!("\\u{unit:04x}"));
        }
    }
    out
}

/// The answer for a person. What was not read, and what was assumed, is on the side of the errors.
fn table(answer: &Value) -> Result<Outcome> {
    let list = |key: &str| answer[key].as_array().map_or(&[][..], Vec::as_slice);
    let text = |of: &Value, key: &str| of[key].as_str().unwrap_or_default().to_string();
    let (mut out, mut err) = (String::new(), String::new());
    if list("matches").is_empty() && list("diagnostics").is_empty() {
        return Ok(Outcome { out: "no dates found\n".into(), code: 1, err });
    }
    for m in list("matches") {
        let range = DateRange::from_json(&m["range"])?;
        let side = range.modifier.map_or(String::new(), |side| format!(" mod={}", Mod::name(side)));
        out += &format!(
            "{}\n   {}\n   {}   grain={} basis={}{side} confidence={}\n   SQL: {}\n",
            quoted(&text(m, "text")),
            text(m, "reads_as"),
            text(m, "iso"),
            range.grain.name(),
            range.basis.name(),
            m["confidence"].as_f64().unwrap_or(1.0),
            range.sql("d", false, &SqlDialect::default()),
        );
    }
    for d in list("diagnostics") {
        let (words, rule, reason) = (quoted(&text(d, "text")), text(d, "rule"), text(d, "reason"));
        err += &format!("?? {words} ({rule}): {reason}\n");
    }
    // Today is not told of: at a terminal it is plainly the clock, and every "last month" would say
    // it again.
    for a in list("assumptions").iter().filter(|a| a["setting"] != "today") {
        let assumed = match &a["assumed"] {
            Value::Array(days) if days.is_empty() => "none".into(),
            // As the option takes them.
            Value::Array(days) => {
                days.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(",")
            }
            Value::String(value) => value.clone(),
            other => other.to_string(),
        };
        err += &format!("assumed {}={assumed}: {}\n", text(a, "setting"), text(a, "note"));
    }
    Ok(Outcome { out, err, code: 0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::Date;
    use crate::tool::NoZone;

    fn clock(_: Option<&str>) -> std::result::Result<Date, NoZone> {
        Ok("2026-11-16".parse().unwrap())
    }

    fn run(arguments: &str) -> Outcome {
        let arguments: Vec<String> = arguments.split('|').map(String::from).collect();
        super::run(&arguments, &clock)
    }

    #[test]
    fn a_phrase_is_told_with_its_condition() {
        let done = run("--today|2026-11-16|03/04/2024");
        assert_eq!(done.code, 0);
        let sql = "SQL: d >= '2024-04-03' AND d < '2024-04-04'";
        assert!(done.out.starts_with("'03/04/2024'\n") && done.out.contains(sql), "{}", done.out);
        assert!(done.err.starts_with("assumed date_order=DMY: "), "{}", done.err);
        assert!(run("5 business days ago").err.contains("assumed holidays=none: "));
        assert!(!run("since March").err.contains("today="));
    }

    #[test]
    fn json_is_the_answer_of_the_tool() {
        let done = run("--json|--fiscal-start=7|--basis|fiscal|Q3|and|é");
        let answer: Value = serde_json::from_str(&done.out).unwrap();
        let call = json!({"text": "Q3 and é", "fiscal_start_month": 7, "year_basis": "fiscal"});
        assert_eq!(answer, tool::call(&call, &Host::new(&clock)).unwrap());
        assert!(done.out.is_ascii() && done.out.contains("\\u00e9"));
    }

    #[test]
    fn a_wrong_option_is_told() {
        for (arguments, says) in [
            ("--fiscal-start|x|Q1", "error: fiscal_start_month must be a month number, 1-12"),
            ("--min-confidence|x|Q1", "argument --min-confidence: invalid number: 'x'"),
            ("--label-by|end|Q1", "invalid choice: 'end' (choose from 'end_year', 'start_year')"),
            ("--week|1|Q1", "--week could match --week-starts-on, --week-numbering, --weekend"),
            ("--nope|Q1", "unrecognized arguments: --nope"),
            ("--json=1|Q1", "argument --json: takes no value"),
            ("Q1|--today", "argument --today: expected one argument"),
            ("--today|--json|Q1", "argument --today: expected one argument"),
            ("--json", "the following arguments are required: text"),
        ] {
            let done = run(arguments);
            assert_eq!((done.code, done.out.as_str()), (2, ""), "{arguments}");
            assert!(done.err.contains(says), "{arguments}: {}", done.err);
        }
        assert_eq!((run("no dates").code, run("no dates").out.as_str()), (1, "no dates found\n"));
    }

    #[test]
    fn text_can_begin_with_a_dash() {
        for text in ["- 3 May 2024", "-5 days from 3 May 2024", "--|3 May 2024", "--js|3 May 2024"]
        {
            assert_eq!(run(text).code, 0, "{text}");
        }
        assert!(run("-h").out.starts_with("usage: date-wrangler") && run("--version").code == 0);
    }
}
