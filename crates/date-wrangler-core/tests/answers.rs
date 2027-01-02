//! The answers that python/tests/snapshots pins, which all the packages share.

use std::fmt::Write;

use date_wrangler::{
    diagnose, Basis, Config, Date, DateOrder, DateRange, FiscalCalendar, YearLabel,
};

fn config(name: &str) -> Config {
    let usual = Config::default();
    match name {
        "fiscal" => Config { year_basis: Some(Basis::Fiscal), ..usual },
        "us" => Config {
            fiscal: FiscalCalendar::new(10, YearLabel::StartYear).unwrap(),
            date_order: DateOrder::Mdy,
            week_starts_on: 6,
            ..usual
        },
        "default" | "join" => usual,
        other => panic!("no settings {other}"),
    }
}

/// A text as Python shows it.
fn quoted(text: &str) -> String {
    if text.contains('\'') && !text.contains('"') {
        return format!("\"{text}\"");
    }
    format!("'{}'", text.replace('\'', "\\'"))
}

fn days(r: &DateRange) -> String {
    let day = |day: Option<Date>| day.map_or("...".into(), |day| day.to_string());
    format!("{}..{}", day(r.start), day(r.end_inclusive()))
}

fn answer(name: &str, today: &str, phrase: &str) -> String {
    let (found, notes) = diagnose(phrase, today.parse().unwrap(), &config(name));
    let mut out = String::new();
    for (at, m) in found.iter().enumerate() {
        let r = &m.range;
        if at > 0 && m.group == found[at - 1].group {
            write!(out, " +{}+ ", m.joined_by.unwrap().name()).unwrap();
        } else if at > 0 {
            out += " ; ";
        }
        write!(out, "{} {} {} {}", quoted(&m.text), days(r), r.grain.name(), r.basis.name())
            .unwrap();
        if let Some(modifier) = r.modifier {
            write!(out, " {}", modifier.name()).unwrap();
        }
        write!(out, " c={}", m.confidence).unwrap();
        if let Some((a, b)) = &m.endpoints {
            write!(out, " ends {}|{}", days(a), days(b)).unwrap();
        }
    }
    if out.is_empty() {
        out += "(none)";
    }
    for (at, note) in notes.iter().enumerate() {
        out += if at == 0 { " !! " } else { " ; " };
        out += &note.reason;
    }
    format!("{name} {today} | {phrase} | {out}")
}

#[test]
fn every_answer_is_the_one_that_all_packages_give() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../python/tests/snapshots/answers.txt");
    let wanted = std::fs::read_to_string(path).unwrap();
    assert!(wanted.lines().count() > 5900);
    let mut wrong = vec![];
    for line in wanted.lines() {
        let mut parts = line.split(" | ");
        let (name, today) = parts.next().unwrap().split_once(' ').unwrap();
        let given = answer(name, today, parts.next().unwrap());
        if given != line {
            wrong.push(format!("{line}\n  not {given}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} are wrong:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(10)].join("\n")
    );
}
