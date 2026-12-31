//! Every text gives the dates and the diagnostics that it gives in Python. Not in CI: the answers
//! come from a script.

use serde_json::Value;

use crate::config::*;
use crate::date::Date;
use crate::resolve::period_of;
use crate::same_readers::config;
use crate::types::{Anchor, Basis, DateRange, Grain, Mod};
use crate::wrangler::{diagnose, parse};

pub fn whole_config(c: &Value) -> Config {
    let days = |key: &str| c[key].as_array().map(|days| days.iter().filter_map(Value::as_i64));
    let holidays = c["holidays"].as_array().into_iter().flatten();
    Config {
        strictness: match c["strictness"].as_str() {
            Some("strict") => Strictness::Strict,
            Some("greedy") => Strictness::Greedy,
            _ => Strictness::Balanced,
        },
        anchor: if c["rolling"].is_null() { Anchor::Anchored } else { Anchor::Rolling },
        week_starts_on: c["week"].as_i64().unwrap_or(0),
        weekend: days("weekend").map_or_else(|| vec![5, 6], Iterator::collect),
        holidays: holidays.map(|day| day.as_str().unwrap().parse().unwrap()).collect(),
        ..config(c)
    }
}

fn show(r: &DateRange) -> String {
    let day = |d: Option<Date>| d.map_or("-".into(), |d| d.to_string());
    let modifier = r.modifier.map_or("", Mod::name);
    let (grain, basis, anchor) = (r.grain.name(), r.basis.name(), r.anchor.name());
    let counted = if r.counted_in_period { " counted" } else { "" };
    format!("{}..{} {grain} {basis} {anchor} {modifier}{counted}", day(r.start), day(r.end))
}

fn answer(text: &str, day: Date, cfg: &Config) -> String {
    let (found, diags) = diagnose(text, day, cfg);
    let mut out: Vec<String> = vec![];
    for m in &found {
        assert_eq!(m.text, &text[m.span.0..m.span.1]);
        let (lo, hi) = m.span;
        let joined = m.joined_by.map_or("", |j| j.name());
        let mut one = format!("{lo}-{hi} {} {} {joined} {}", m.confidence, m.group, show(&m.range));
        if let Some((a, b)) = &m.endpoints {
            one += &format!(" [{} | {}]", show(a), show(b));
        }
        out.push(one);
    }
    out.extend(diags.iter().map(|d| {
        assert_eq!(d.text, &text[d.span.0..d.span.1]);
        format!("! {}-{} {} {}", d.span.0, d.span.1, d.rule, d.reason)
    }));
    out.join("\n")
}

#[test]
fn every_text_is_read_as_the_python_code_reads_it() {
    let Ok(path) = std::env::var("DW_PARSE") else { return };
    let all: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let configs: Vec<Config> =
        all["configs"].as_array().unwrap().iter().map(whole_config).collect();
    let rows = all["rows"].as_array().unwrap();
    let day: Date = "2026-10-09".parse().unwrap();
    for _ in 0..2 {
        let start = std::time::Instant::now();
        let texts = rows.iter().map(|row| row[0].as_str().unwrap());
        let found: usize = texts.map(|text| parse(text, day, &configs[0]).len()).sum();
        println!("{found} dates in {:?}", start.elapsed() / rows.len() as u32);
    }
    let mut wrong = vec![];
    for row in rows {
        let text = row[0].as_str().unwrap();
        for one in row[1].as_array().unwrap() {
            let (day, which) = (one[0].as_str().unwrap(), one[1].as_u64().unwrap() as usize);
            let want = one[2].as_str().unwrap();
            let got =
                std::panic::catch_unwind(|| answer(text, day.parse().unwrap(), &configs[which]));
            let got = got.unwrap_or_else(|_| "PANIC".into());
            if got != want {
                wrong.push(format!("{text:?} {day} [{which}]\n--py\n{want}\n--rs\n{got}\n"));
            }
        }
    }
    for one in all["periods"].as_array().into_iter().flatten() {
        let said: Vec<&str> = (0..4).map(|i| one[i].as_str().unwrap_or("")).collect();
        let grain = Grain::from_name(said[1]).unwrap();
        let cfg = &configs[one[3].as_u64().unwrap() as usize];
        let got = period_of(said[0].parse().unwrap(), grain, cfg, Basis::from_name(said[2]));
        let got = got.map_or_else(|e| e.message().to_string(), |r| show(&r));
        if got != one[4].as_str().unwrap() {
            wrong.push(format!("{one} {got}"));
        }
    }
    println!("{} texts, {} answers differ", rows.len(), wrong.len());
    println!("{}", wrong[..wrong.len().min(14)].join("\n"));
    assert!(wrong.is_empty());
}
