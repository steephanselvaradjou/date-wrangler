//! Every rule reads what the Python rule reads. Not in CI: the answers come from a script.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::config::*;
use crate::connectors::{Notes, Raw};
use crate::prefilter::might_hold_a_date;
use crate::rules::parts::Reading;
use crate::rules::RULES;
use crate::scanning::{ordinal_lists, scan};
use crate::spec::Spec;
use crate::types::{Basis, Grain, Mod};

pub fn config(c: &Value) -> Config {
    let basis = |key: &str| c[key].as_str().and_then(Basis::from_name);
    let label = if c["label"] == 1 { YearLabel::StartYear } else { YearLabel::EndYear };
    Config {
        fiscal: FiscalCalendar::new(c["start"].as_i64().unwrap_or(4), label).unwrap(),
        year_basis: basis("year"),
        of_year_basis: basis("of"),
        bare_period_basis: basis("bare").unwrap_or(Basis::Calendar),
        date_order: match c["order"].as_str() {
            Some("mdy") => DateOrder::Mdy,
            Some("ymd") => DateOrder::Ymd,
            _ => DateOrder::Dmy,
        },
        month_number: if c["number"].is_null() { MonthNumber::Day } else { MonthNumber::Year },
        week_numbering: if c["numbering"].is_null() {
            WeekNumbering::Iso
        } else {
            WeekNumbering::January1
        },
        two_digit_pivot: c["pivot"].as_i64().unwrap_or(68),
        ..Config::default()
    }
}

pub fn show(s: &Spec) -> String {
    let mut out = format!("{:?}", s.kind);
    let mut say = |name: &str, value: Option<String>| {
        if let Some(value) = value {
            out += &format!(" {name}={value}");
        }
    };
    let n = |v: Option<i64>| v.map(|v| v.to_string());
    let two = |v: Option<(i64, i64)>| v.map(|(a, b)| format!("{a},{b}"));
    let yes = |v: bool| v.then(|| "true".to_string());
    let grain = |v: Option<Grain>| v.map(|g| g.name().to_string());
    say("year", n(s.year));
    say("month", n(s.month));
    say("day", n(s.day));
    say("index", n(s.index));
    say("count", n(s.count));
    say("unit", grain(s.unit));
    say("direction", (s.direction != -1).then(|| s.direction.to_string()));
    say("basis", s.basis.map(|b| b.name().into()));
    say("mod", s.modifier.map(|m: Mod| m.name().into()));
    say("confidence", (s.confidence != 1.0).then(|| s.confidence.to_string()));
    say("year_offset", n(s.year_offset));
    say("part", s.part.map(|p| format!("{p:?}")));
    say("day_of_period", n(s.day_of_period));
    say("nth_weekday", two(s.nth_weekday));
    say("whole_weekend", yes(s.whole_weekend));
    say("business", yes(s.business));
    say("pick_business_day", yes(s.pick_business_day));
    say("through_today", yes(s.through_today));
    say("day_span", two(s.day_span));
    say("sub_period", s.sub_period.map(|(a, b, g)| format!("{a},{b},{}", g.name())));
    say("within", grain(s.within));
    say("week_from", yes(s.week_from));
    say("weekday", n(s.weekday));
    say("shift", s.shift.map(|(a, g)| format!("{a},{}", g.name())));
    say("nearest", n(s.nearest));
    say("weekday_span", two(s.weekday_span));
    say("anchor", s.anchor.map(|a| a.name().into()));
    say("since", yes(s.since));
    out
}

fn answer(rule: &str, fragment: &str, cfg: &Config) -> String {
    let (_, reader) = RULES.iter().find(|r| r.name == rule).unwrap().read.as_ref().unwrap();
    match reader.read(fragment, cfg) {
        Err(e) => format!("ERR {e}"),
        Ok(None) => "None".into(),
        Ok(Some(Reading::One(one))) => show(&one),
        Ok(Some(Reading::Several(parts))) => {
            let each = parts.iter().map(|(s, lo, hi)| format!("{lo}-{hi} {}", show(s)));
            each.collect::<Vec<_>>().join(" ; ")
        }
    }
}

#[test]
fn every_rule_reads_what_the_python_rule_reads() {
    let Ok(path) = std::env::var("DW_READERS") else { return };
    let all: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let configs: Vec<Config> = all["configs"].as_array().unwrap().iter().map(config).collect();
    let (mut same, mut wrong) = (0, BTreeMap::<String, Vec<String>>::new());
    for row in all["rows"].as_array().unwrap() {
        let (rule, fragment) = (row[0].as_str().unwrap(), row[1].as_str().unwrap());
        for (i, cfg) in configs.iter().enumerate() {
            let want = row[2 + i].as_str().unwrap_or_else(|| row[2].as_str().unwrap());
            let got = std::panic::catch_unwind(|| answer(rule, fragment, cfg))
                .unwrap_or_else(|_| "PANIC".into());
            if got == want {
                same += 1;
            } else {
                let line = format!("[{i}] {fragment:?}\n      py {want}\n      rs {got}");
                wrong.entry(rule.into()).or_default().push(line);
            }
        }
    }
    println!("{same} the same");
    for (rule, lines) in &wrong {
        println!("{rule} {}:\n  {}", lines.len(), lines[..lines.len().min(4)].join("\n  "));
    }
    assert!(wrong.is_empty());
}

fn scanned(text: &str, cfg: &Config) -> String {
    let show_all = |raws: &[Raw]| -> Vec<String> {
        let one = |r: &Raw| format!("{} {}-{} {}", r.rule, r.start, r.end, show(&r.spec));
        raws.iter().map(one).collect()
    };
    let mut notes = Notes::kept();
    let raws = scan(text, cfg, &mut notes);
    let mut out = show_all(&raws);
    let listed = show_all(&ordinal_lists(raws, text, cfg));
    let listed = if listed == out { vec!["same".to_string()] } else { listed };
    out.push("|".into());
    out.extend(listed);
    out.push("|".into());
    out.extend(
        notes.all().iter().map(|d| format!("{} {}-{} {}", d.rule, d.span.0, d.span.1, d.reason)),
    );
    out.join(" ; ")
}

#[test]
fn every_scan_finds_what_the_python_scan_finds() {
    let Ok(path) = std::env::var("DW_SCAN") else { return };
    let all: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let configs: Vec<Config> = all["configs"].as_array().unwrap().iter().map(config).collect();
    let rows = all["rows"].as_array().unwrap();
    let mut wrong = vec![];
    let start = std::time::Instant::now();
    let texts: Vec<&str> = rows.iter().map(|row| row[0].as_str().unwrap()).collect();
    for _ in 0..2 {
        let found: usize =
            texts.iter().map(|text| scan(text, &configs[0], &mut Notes::dropped()).len()).sum();
        println!("{found} dates after {:?}", start.elapsed());
    }
    for row in rows {
        let text = row[0].as_str().unwrap();
        if row[1] != might_hold_a_date(text) {
            wrong.push(format!("{text:?} holds a date: py {}", row[1]));
        }
        for (i, cfg) in configs.iter().enumerate() {
            let want = row[2 + i].as_str().unwrap_or_else(|| row[2].as_str().unwrap());
            let got = std::panic::catch_unwind(|| scanned(text, cfg));
            let got = got.unwrap_or_else(|_| "PANIC".into());
            if got != want {
                wrong.push(format!("[{i}] {text:?}\n   py {want}\n   rs {got}"));
            }
        }
    }
    println!("{} texts, {} differ", rows.len(), wrong.len());
    println!("{}", wrong[..wrong.len().min(12)].join("\n"));
    assert!(wrong.is_empty());
}
