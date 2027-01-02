//! Whether it mattered that a setting was left out: the text is read again with its other values,
//! and a date that is then of other days depends on it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use serde_json::{json, Value};

use super::settings::{
    get, with, ANCHOR, DATE_ORDER, FISCAL_START_MONTH, FISCAL_YEAR_LABEL, HOLIDAYS, MONTH_NUMBER,
    SETTINGS, TWO_DIGIT_PIVOT, WEEKDAYS, WEEKEND, WEEK_NUMBERING, WEEK_STARTS_ON, YEAR_BASIS,
};
use super::{days, Places};
use crate::config::{Config, DateOrder, MonthNumber, WeekNumbering, YearLabel};
use crate::date::Date;
use crate::normalize::normalize;
use crate::types::{Anchor, Basis, DateMatch, DateRange};
use crate::vocab::{MONTH_DISPLAY, WEEKDAY_DISPLAY};
use crate::wrangler::parse;

/// How far today is moved to see which dates count from it: over a year, so that a week, a month,
/// a quarter and a year are all others then, and so is the year of a date that has none written.
const LATER: i64 = 400;

pattern! {
    /// Digits on both sides of a dash, slash or dot, without which no date is of numbers alone.
    NUMERIC_DATE = r"\d\s*[-/.]\s*\d"
}
pattern! {
    /// What may be before the number of a week. "CW" and "KW" are of ISO weeks.
    WEEK (i) = r"(?<![a-z])w(?:eek|k|\s*\d)"
}

type Span = (usize, usize);
type Readings = BTreeMap<Span, DateRange>;

/// A text read with other settings, once with each: two questions can need the same reading.
pub struct Reads<'a> {
    text: &'a str,
    day: Date,
    seen: HashMap<Config, Rc<Readings>>,
}

impl<'a> Reads<'a> {
    pub fn new(text: &'a str, day: Date) -> Reads<'a> {
        Reads { text, day, seen: HashMap::new() }
    }

    fn with(&mut self, cfg: Config) -> Rc<Readings> {
        let (text, day) = (self.text, self.day);
        let new = |cfg: &Config| Rc::new(readings(text, day, cfg));
        Rc::clone(self.seen.entry(cfg).or_insert_with_key(new))
    }
}

fn readings(text: &str, day: Date, cfg: &Config) -> Readings {
    parse(text, day, cfg).into_iter().map(|m| (m.span, m.range)).collect()
}

/// What the words of `m` are in another reading, where that is other days. Words that are no date
/// there have the one reading only.
fn moved(m: &DateMatch, other: &Readings) -> Option<DateRange> {
    other.get(&m.span).copied().filter(|o| (o.start, o.end) != (m.range.start, m.range.end))
}

/// Which of the dates count from today: those that the same words are not a year on.
pub fn relative(text: &str, day: Date, cfg: &Config, found: &[DateMatch]) -> Vec<bool> {
    if found.is_empty() {
        return vec![];
    }
    // Near the end of the calendar it is a year back.
    let later = day.plus_days(LATER).or_else(|| day.plus_days(-LATER)).unwrap_or(day);
    let other = readings(text, later, cfg);
    found.iter().map(|m| !other.contains_key(&m.span) || moved(m, &other).is_some()).collect()
}

/// Which dates a setting can change. It only saves work: where there are none the setting is not
/// tried, and otherwise it is tried on all.
#[derive(Clone, Copy)]
enum Reach {
    All,
    /// Those that count from today.
    Relative,
    /// Those of numbers alone.
    Numeric,
    /// Those with a digit.
    Digit,
    /// Any, if the text may number a week. "Weeks 8 and 10 to 12" says it once for all.
    WeekNumber,
}

impl Reach {
    fn of<'m>(self, found: &'m [DateMatch], relative: &[bool], text: &str) -> Vec<&'m DateMatch> {
        let those = |test: &dyn Fn(&DateMatch) -> bool| found.iter().filter(|m| test(m)).collect();
        match self {
            Reach::All => found.iter().collect(),
            Reach::Relative => {
                found.iter().zip(relative).filter(|(_, moves)| **moves).map(|(m, _)| m).collect()
            }
            Reach::Numeric => those(&|m| NUMERIC_DATE.is_in(&normalize(&m.text).text)),
            Reach::Digit => those(&|m| m.text.contains(char::is_numeric)),
            Reach::WeekNumber => {
                let norm = normalize(text);
                let numbered = norm.text.contains(char::is_numeric) && WEEK.is_in(&norm.text);
                those(&|_| numbered)
            }
        }
    }
}

/// A setting that was left out, and what to try in its place.
struct Tried {
    name: &'static str,
    others: Vec<Value>,
    /// Whether the dates are given under each other value. Not for the month that the fiscal year
    /// starts in: eleven readings would hide that the answer depends on it.
    shown: bool,
    reach: Reach,
    note: String,
    /// Another setting that changes what the other values of this one read, to be tried with them
    /// if it was left out too, and what the note says where only that finds a date.
    together: Option<(&'static str, Vec<Value>, &'static str)>,
}

/// The days that a week starts on somewhere: in most of the world, in the US and Japan, and in
/// parts of the Middle East.
const WEEK_STARTS: [&str; 3] = ["monday", "sunday", "saturday"];

impl Tried {
    fn new(cfg: &Config, name: &'static str, values: Vec<Value>, reach: Reach) -> Tried {
        let chosen = get(cfg, name);
        let others = values.into_iter().filter(|value| *value != chosen).collect();
        Tried { name, others, shown: true, reach, note: String::new(), together: None }
    }

    fn note(self, note: String) -> Tried {
        Tried { note, ..self }
    }
}

fn names<T: Copy>(all: &[T], name: fn(T) -> &'static str) -> Vec<Value> {
    all.iter().map(|value| json!(name(*value))).collect()
}

/// Every setting that is tried at other values. The words go by what is chosen, as that can be the
/// program's own default and not the library's.
fn all_tried(cfg: &Config) -> [Tried; 9] {
    [
        fiscal_start(cfg),
        fiscal_label(cfg),
        year_basis(cfg),
        date_order(cfg),
        month_number(cfg),
        pivot(cfg),
        week_start(cfg),
        week_numbering(cfg),
        anchor(cfg),
    ]
}

/// Tried at every month, as one can miss: "October of this fiscal year" is another only if it
/// starts in November. The answer does not say whether the fiscal year is in it: "15-20 June FY25"
/// is days of the calendar, in a year that the fiscal one chose.
fn fiscal_start(cfg: &Config) -> Tried {
    let month = MONTH_DISPLAY[cfg.fiscal.start_month() as usize - 1];
    let tried = Tried::new(cfg, FISCAL_START_MONTH, months(), Reach::All).note(format!(
        "The fiscal year is taken to start in {month}. Pass fiscal_start_month if the \
         organisation's starts in another month."
    ));
    Tried { shown: false, ..tried }
}

fn months() -> Vec<Value> {
    (1..=12).map(Value::from).collect()
}

fn fiscal_label(cfg: &Config) -> Tried {
    let (does, other, does_other) = match cfg.fiscal.label_by() {
        YearLabel::EndYear => ("ends", "start_year", "starts"),
        YearLabel::StartYear => ("starts", "end_year", "ends"),
    };
    let values = names(YearLabel::ALL, YearLabel::name);
    Tried::new(cfg, FISCAL_YEAR_LABEL, values, Reach::All).note(format!(
        "A fiscal year is taken to be named by the calendar year it {does} in. Pass \
         fiscal_year_label '{other}' if it is named by the year it {does_other} in."
    ))
}

/// Tried with the fiscal year starting in every month, if that was left out too: the last quarter
/// of one that starts in April is the calendar's, and of one that starts in February it is not.
fn year_basis(cfg: &Config) -> Tried {
    let (read, other) = match cfg.effective_year_basis() {
        Basis::Calendar => ("calendar", "fiscal"),
        Basis::Fiscal => ("fiscal", "calendar"),
    };
    let values = names(Basis::ALL, Basis::name);
    let tried = Tried::new(cfg, YEAR_BASIS, values, Reach::All).note(format!(
        "A year or period that does not say fiscal or calendar is read on the {read} year. Pass \
         year_basis '{other}' if it means the {other} year."
    ));
    let note = " Read on the fiscal year, it would also depend on the month that year starts in: \
                pass fiscal_start_month as well.";
    let together = (read == "calendar").then(|| (FISCAL_START_MONTH, months(), note));
    Tried { together, ..tried }
}

fn date_order(cfg: &Config) -> Tried {
    let words = |order: DateOrder| match order {
        DateOrder::Dmy => ("day", "they are written day first"),
        DateOrder::Mdy => ("month", "they are written month first, as in the US"),
        DateOrder::Ymd => ("year", "year first"),
    };
    let order = cfg.date_order;
    let others = DateOrder::ALL.iter().filter(|other| **other != order);
    let others: Vec<String> =
        others.map(|other| format!("'{}' if {}", other.name(), words(*other).1)).collect();
    let values = names(DateOrder::ALL, DateOrder::name);
    Tried::new(cfg, DATE_ORDER, values, Reach::Numeric).note(format!(
        "All-number dates are read {} first ({}). Pass date_order {}.",
        words(order).0,
        order.name(),
        others.join(", or ")
    ))
}

fn month_number(cfg: &Config) -> Tried {
    let (read, example, other) = match cfg.month_number {
        MonthNumber::Day => ("day", "24 January", "year"),
        MonthNumber::Year => ("year", "January 2024", "day"),
    };
    let values = names(MonthNumber::ALL, MonthNumber::name);
    Tried::new(cfg, MONTH_NUMBER, values, Reach::Digit).note(format!(
        "Two digits after a month name are read as a {read}: 'jan 24' is {example}. Pass \
         month_number '{other}' if they are a {other}."
    ))
}

/// Only at the other convention that many use, of Windows and Excel. It differs from that of POSIX
/// for '30 to '68, whose century is in doubt, and "FY24" is not offered as 1924.
fn pivot(cfg: &Config) -> Tried {
    const POSIX: i64 = 68;
    const WINDOWS: i64 = 29;
    let pivot = cfg.two_digit_pivot;
    let (other, who) = if pivot == WINDOWS {
        (POSIX, "POSIX reads them as 1969 to 2068")
    } else {
        (WINDOWS, "Windows and Excel read them as 1930 to 2029")
    };
    let (from, to) = (1901 + pivot, 2000 + pivot);
    Tried::new(cfg, TWO_DIGIT_PIVOT, vec![json!(other)], Reach::Digit).note(format!(
        "Two-digit years are read as {from} to {to}; {who}. Pass two_digit_pivot to choose, or \
         write the year in full."
    ))
}

fn week_start(cfg: &Config) -> Tried {
    let day = WEEKDAY_DISPLAY[cfg.week_starts_on as usize];
    Tried::new(cfg, WEEK_STARTS_ON, WEEK_STARTS.map(Value::from).into(), Reach::All).note(format!(
        "Weeks are taken to start on {day}. Pass week_starts_on if they start on another day."
    ))
}

/// Tried with the week starting on each day, if that was left out too: counted from 1 January in
/// weeks from Monday, week 10 of 2026 is the ISO one, and in weeks from Sunday it is not.
fn week_numbering(cfg: &Config) -> Tried {
    let iso = cfg.week_numbering == WeekNumbering::Iso;
    let note = if iso {
        "Numbered weeks are ISO weeks, Monday to Sunday. Pass week_numbering 'january_1' if week 1 \
         is the one that holds 1 January, as in the US and Excel."
    } else {
        "Weeks are numbered from the one that holds 1 January. Pass week_numbering 'iso' if they \
         are ISO weeks."
    };
    let more = " Counted from 1 January, they would also depend on the day a week starts: pass \
                week_starts_on as well.";
    let together = iso.then(|| (WEEK_STARTS_ON, WEEK_STARTS.map(Value::from).into(), more));
    let values = names(WeekNumbering::ALL, WeekNumbering::name);
    let tried = Tried::new(cfg, WEEK_NUMBERING, values, Reach::WeekNumber).note(note.into());
    Tried { together, ..tried }
}

fn anchor(cfg: &Config) -> Tried {
    let note = match cfg.anchor {
        Anchor::Anchored => {
            "'Last month' and the like are read as whole calendar periods before the current one. \
             Pass anchor 'rolling' to count back from today instead."
        }
        Anchor::Rolling => {
            "'Last month' and the like are counted back from today. Pass anchor 'anchored' for \
             whole calendar periods before the current one."
        }
    };
    let values = names(Anchor::ALL, Anchor::name);
    Tried::new(cfg, ANCHOR, values, Reach::Relative).note(note.into())
}

/// A call as it was read, and what is asked of it.
pub struct Answered<'a> {
    pub text: &'a str,
    pub cfg: &'a Config,
    pub found: &'a [DateMatch],
    pub relative: &'a [bool],
    /// The settings that nobody chose.
    pub left_out: &'a BTreeSet<&'a str>,
    pub places: &'a Places,
}

impl Answered<'_> {
    /// Each setting that was left out and changed an answer, with what the dates would be
    /// otherwise.
    pub fn assumptions(&self, read: &mut Reads) -> Vec<Value> {
        let mut out = vec![];
        if self.left_out.is_empty() || self.found.is_empty() {
            return out;
        }
        for tried in all_tried(self.cfg) {
            if !self.left_out.contains(tried.name) {
                continue;
            }
            let (changed, only_together) = self.changed_by(&tried, read);
            if changed.is_empty() {
                continue;
            }
            let more = tried.together.as_ref().filter(|_| only_together).map_or("", |t| t.2);
            out.push(self.assumption(tried.name, format!("{}{more}", tried.note), changed));
        }
        out.extend(self.business_days(read));
        out
    }

    fn assumption(&self, name: &str, note: String, matches: Vec<Value>) -> Value {
        json!({ "setting": name, "assumed": get(self.cfg, name), "note": note, "matches": matches })
    }

    /// The dates that depend on a setting, each with its other readings, and whether one was found
    /// only with `together`.
    ///
    /// Another reading changes the one setting and keeps the rest. "Last quarter" is then the same
    /// on a fiscal year from April, so the start of that year is tried with it. Such a date is
    /// given without another reading, as that depends on two settings, which the note says.
    fn changed_by(&self, tried: &Tried, read: &mut Reads) -> (Vec<Value>, bool) {
        let reached = tried.reach.of(self.found, self.relative, self.text);
        if reached.is_empty() {
            return (vec![], false);
        }
        let mut pending: BTreeSet<Span> = reached.iter().map(|m| m.span).collect();
        let mut otherwise: BTreeMap<Span, Vec<Value>> = BTreeMap::new();
        for value in &tried.others {
            let other = read.with(set(self.cfg, tried.name, value));
            for m in self.found {
                if let Some(range) = moved(m, &other) {
                    otherwise.entry(m.span).or_default().push(one_reading(value, &range));
                    pending.remove(&m.span);
                }
            }
            if !tried.shown && pending.is_empty() {
                break; // the rest could show nothing that is told
            }
        }
        let together = self.moved_together(tried, read, pending);
        let mut out = vec![];
        for m in self.found {
            let others = otherwise.remove(&m.span);
            if others.is_none() && !together.contains(&m.span) {
                continue;
            }
            let mut entry = self.place(m);
            if let Some(others) = others.filter(|_| tried.shown) {
                entry["otherwise"] = others.into();
            }
            out.push(entry);
        }
        (out, !together.is_empty())
    }

    /// Those of `pending` that the setting changes when the other one of `together` is changed too.
    ///
    /// Two readings with the same other value are compared, and not one with the answer: "FY24 Q1"
    /// moves with the month that the year starts in alone, which is not of this setting.
    fn moved_together(
        &self,
        tried: &Tried,
        read: &mut Reads,
        mut pending: BTreeSet<Span>,
    ) -> BTreeSet<Span> {
        let mut found = BTreeSet::new();
        let Some((name, values, _)) = &tried.together else { return found };
        if !self.left_out.contains(name) {
            return found;
        }
        let chosen = get(self.cfg, name);
        for value in values.iter().filter(|value| **value != chosen) {
            if pending.is_empty() {
                break;
            }
            let beside = set(self.cfg, name, value);
            let base = read.with(beside.clone());
            for own in &tried.others {
                let other = read.with(set(&beside, tried.name, own));
                pending.retain(|span| {
                    let pair = other.get(span).zip(base.get(span));
                    let moves = pair.is_some_and(|(o, b)| (o.start, o.end) != (b.start, b.end));
                    if moves {
                        found.insert(*span);
                    }
                    !moves
                });
            }
        }
        found
    }

    /// What is said of the weekend and the holidays, where a date is counted in days of work.
    fn business_days(&self, read: &mut Reads) -> Vec<Value> {
        let mut out = vec![];
        let asked = |name: &str| self.left_out.contains(name);
        if !asked(WEEKEND) && !asked(HOLIDAYS) {
            return out;
        }
        let business = self.counted_in_work(read);
        if business.is_empty() {
            return out;
        }
        if asked(WEEKEND) {
            let (other, note) = weekend(self.cfg);
            let otherwise = read.with(set(self.cfg, WEEKEND, &other));
            let entry = |m: &&DateMatch| {
                let mut entry = self.place(m);
                if let Some(range) = moved(m, &otherwise) {
                    entry["otherwise"] = json!([one_reading(&other, &range)]);
                }
                entry
            };
            out.push(self.assumption(WEEKEND, note, business.iter().map(entry).collect()));
        }
        if asked(HOLIDAYS) {
            let places = business.iter().map(|m| self.place(m)).collect();
            out.push(self.assumption(HOLIDAYS, holidays_note(self.cfg), places));
        }
        out
    }

    /// The dates that are counted in days of work, found with a weekend that no calendar has: every
    /// day but one that is not worked. Such a date is then on that day, where the answer cannot be,
    /// and the weekend changes no other. If all days are worked two are tried, as no answer is on
    /// both.
    fn counted_in_work(&self, read: &mut Reads) -> Vec<&DateMatch> {
        let resting = self.cfg.weekend.iter().min();
        let tried = resting.map_or_else(|| vec![6, 2], |day| vec![*day]);
        let mut hits: BTreeSet<Span> = BTreeSet::new();
        for only_working in tried {
            let weekend = (0..7).filter(|day| *day != only_working).collect();
            let other = read.with(Config { weekend, ..self.cfg.clone() });
            let moves = |m: &&DateMatch| !other.contains_key(&m.span) || moved(m, &other).is_some();
            hits.extend(self.found.iter().filter(moves).map(|m| m.span));
        }
        self.found.iter().filter(|m| hits.contains(&m.span)).collect()
    }

    pub fn place(&self, m: &DateMatch) -> Value {
        json!({ "text": m.text, "span": self.places.of(m.span) })
    }
}

/// `cfg` with a value that is one of the setting's own.
fn set(cfg: &Config, name: &str, value: &Value) -> Config {
    debug_assert!(SETTINGS.contains(&name));
    with(cfg, name, value).unwrap_or_else(|_| cfg.clone())
}

fn one_reading(value: &Value, range: &DateRange) -> Value {
    let mut out = json!({ "value": value });
    days(range, &mut out);
    out
}

/// The weekend that is tried in place of the one chosen, and what to say. Friday and Saturday are
/// the other one that much of the world has.
fn weekend(cfg: &Config) -> (Value, String) {
    let usual = json!([WEEKDAYS[5], WEEKDAYS[6]]);
    let other = json!([WEEKDAYS[4], WEEKDAYS[5]]);
    let chosen: BTreeSet<i64> = cfg.weekend.iter().copied().collect();
    let chosen: Vec<&str> = chosen.into_iter().map(|day| WEEKDAY_DISPLAY[day as usize]).collect();
    let days = match &chosen[..] {
        [] => "no day".into(),
        [one] => one.to_string(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    };
    let other = if get(cfg, WEEKEND) == usual { other } else { usual };
    let note = format!(
        "Business days are counted with {days} as the weekend. Pass weekend if the organisation's \
         falls on other days."
    );
    (other, note)
}

fn holidays_note(cfg: &Config) -> String {
    let counted = match cfg.holidays.len() {
        0 => "no holidays".into(),
        1 => "one holiday".into(),
        count => format!("{count} holidays"),
    };
    format!(
        "Business days are counted with {counted}. Pass holidays, the organisation's non-working \
         dates, to skip them."
    )
}

#[cfg(test)]
mod tests {
    use super::super::Unit;
    use super::*;

    /// Texts where the shortcut could go wrong: each kind of setting, beside dates that it cannot
    /// change, in spans, lists and comparisons.
    const HARD: [&str; 33] = [
        "Q3 FY24 and 15 March 2024",
        "June of this fiscal year",
        "15-20 June FY25",
        "from April 2023 to the end of FY24",
        "15 March to FY25",
        "15 June 2024-25",
        "03/04/2024 vs 13/04/2024",
        "March and 24/03/04",
        "jan, feb 24",
        "jan 24 to mar 24",
        "last week vs Saturday last week",
        "last month and 15 March 2024",
        "since March",
        "5 business days ago and last week",
        "Q1-Q3 FY24 vs Q1-Q3 FY23",
        "YTD vs FYTD",
        "the last month of the fiscal year",
        "H1 2025 vs H1 2024",
        "w.e.f. 1 April 2024",
        "03–04–2024 and 03／04／2024",
        "12/31/68 vs Q1 '85",
        "the last day of FY2024",
        "this fiscal quarter and fiscal QTD",
        "this Friday and Monday through Friday",
        "fiscal week 3 and month 3 of FY24",
        "FYE 2024 vs fiscal year end",
        "week 3 of jan",
        "weeks 8 and 10 to 12",
        "CW 12 2027 and last week",
        "3 weeks ago, week 2",
        "1/2/45 or March 24",
        "last quarter and 2024-Q3",
        "yesterday, 15.03.24 and FY25",
    ];

    #[test]
    fn trying_a_setting_on_every_date_changes_no_answer() {
        let day = Date::new(2026, 11, 16).unwrap();
        let left_out: BTreeSet<&str> = SETTINGS.into_iter().collect();
        let us = Config { date_order: DateOrder::Mdy, ..Config::default() };
        let fiscal = Config { year_basis: Some(Basis::Fiscal), ..Config::default() };
        for cfg in [Config::default(), us, fiscal] {
            for text in HARD {
                let found = parse(text, day, &cfg);
                let relative = relative(text, day, &cfg, &found);
                let answered = Answered {
                    text,
                    cfg: &cfg,
                    found: &found,
                    relative: &relative,
                    left_out: &left_out,
                    places: &Places::new(text, Unit::Bytes),
                };
                let mut read = Reads::new(text, day);
                for tried in all_tried(&cfg) {
                    let short = answered.changed_by(&tried, &mut read);
                    let on_all = Tried { reach: Reach::All, ..tried };
                    let long = answered.changed_by(&on_all, &mut read);
                    assert_eq!(short, long, "{text}: {}", on_all.name);
                }
            }
        }
    }
}
