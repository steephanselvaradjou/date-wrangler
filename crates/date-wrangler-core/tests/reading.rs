//! What a program in Rust can rely on.

use std::collections::BTreeSet;

use date_wrangler::{
    calendars, describe, format_iso, format_range, parse, parse_one, period_of, substitute, Basis,
    Config, Date, DateRange, ErrorKind, FiscalCalendar, Folds, Formatter, Grain, Literal, Mod,
    Quoting, Rewrite, SqlDialect, Style, YearLabel, YEAR_GUESSED,
};

fn day(text: &str) -> Date {
    text.parse().unwrap()
}

fn range(text: &str) -> DateRange {
    parse_one(text, day("2026-10-08"), &Config::default()).unwrap().range
}

#[test]
fn places_are_in_bytes() {
    let text = "é😀 “Q1 FY25”,\u{a0}since March";
    let found = parse(text, day("2026-10-08"), &Config::default());
    let parts: Vec<&str> = found.iter().map(|m| &text[m.span.0..m.span.1]).collect();
    assert_eq!(parts, ["Q1 FY25", "since March"]);
    assert_eq!(found[1].range.modifier, Some(Mod::Since));
    assert_eq!(found[1].confidence, YEAR_GUESSED);
}

#[test]
fn what_cannot_be_is_an_error_of_its_kind() {
    let kinds = [
        ("2026-02-30".parse::<Date>().unwrap_err().kind(), ErrorKind::Value),
        ("2026-2-3".parse::<Date>().unwrap_err().kind(), ErrorKind::Value),
        (FiscalCalendar::new(13, YearLabel::EndYear).unwrap_err().kind(), ErrorKind::Value),
        (calendars::month_range(2026, 13).unwrap_err().kind(), ErrorKind::Value),
        (calendars::month_range(10_000, 1).unwrap_err().kind(), ErrorKind::Overflow),
        (calendars::iso_week_range(2025, 53).unwrap_err().kind(), ErrorKind::Overflow),
        (range("since March").previous().unwrap_err().kind(), ErrorKind::Value),
        (range("Q1").shift(i64::MAX / 400, None).unwrap_err().kind(), ErrorKind::Overflow),
        (range("2024").union(&range("2026")).unwrap_err().kind(), ErrorKind::Value),
        (
            SqlDialect::new("[", "", Literal::Plain, Folds::None, Quoting::Needed)
                .unwrap_err()
                .kind(),
            ErrorKind::Value,
        ),
    ];
    for (at, (kind, wanted)) in kinds.into_iter().enumerate() {
        assert_eq!(kind, wanted, "{at}");
    }
}

/// `check` tells of them. To read with them all the same must not stop the program.
#[test]
fn settings_that_cannot_be_are_told_and_stop_nothing() {
    let usual = Config::default;
    let wrong = [
        ("week_starts_on", Config { week_starts_on: 9, ..usual() }),
        ("week_starts_on", Config { week_starts_on: i64::MIN, ..usual() }),
        ("weekend", Config { weekend: (0..7).collect(), ..usual() }),
        ("weekend", Config { weekend: vec![-1, 8], ..usual() }),
        ("two_digit_pivot", Config { two_digit_pivot: i64::MAX, ..usual() }),
    ];
    for (name, config) in wrong {
        assert!(config.check().unwrap_err().message().contains(name), "{name}");
        for text in [
            "last week",
            "week 3 of 2025",
            "5 business days ago",
            "3/4/24",
            "this weekend",
            "Q1 FY25",
        ] {
            parse(text, day("2026-10-08"), &config);
        }
    }
}

#[test]
fn a_range_is_moved_cut_and_compared() {
    let q4 = range("Q4");
    assert_eq!(format_range(&q4), "October 2026 to December 2026");
    assert_eq!(format_iso(&q4), "2026-10-01/2027-01-01");
    let month = q4.split(Grain::Month).unwrap()[1];
    assert!(q4.covers(&month) && q4.contains(day("2026-12-31")) && !q4.contains(day("2027-01-01")));
    assert_eq!(q4.difference(&month).len(), 2);
    assert_eq!(q4.intersection(&month).days(), Some(30));
    let holidays = BTreeSet::from([day("2026-12-25")]);
    assert_eq!(q4.business_days(&[5, 6], &holidays), Some(65));
    assert_eq!(q4.iter_days().unwrap().count(), 92);
    let fiscal = Config { year_basis: Some(Basis::Fiscal), ..Config::default() };
    assert_eq!(
        period_of(day("2026-11-18"), Grain::Quarter, &fiscal, None).unwrap().start,
        q4.start
    );
    assert!(describe(&fiscal, day("2026-10-08")).starts_with("A year here is the fiscal year"));
}

#[test]
fn a_formatter_can_be_ones_own_and_can_fail() {
    let (today, config) = (day("2026-10-08"), Config::default());
    let style = Style { date_format: "%d/%m/%Y".into(), ..Style::default() };
    let formatter = Formatter::new(style).unwrap();
    let write = |r: &DateRange| Ok::<String, &str>(formatter.write(r));
    let text = substitute("sales in Q1 FY25, flat", today, &config, Rewrite::default(), write);
    assert_eq!(text.unwrap(), "sales in 01/04/2024 to 30/06/2024, flat");
    let fails = |_: &DateRange| Err("no");
    assert_eq!(substitute("Q1 FY25", today, &config, Rewrite::default(), fails), Err("no"));
    assert_eq!(
        substitute("nothing", today, &config, Rewrite::default(), fails).unwrap(),
        "nothing"
    );
}

#[test]
fn what_is_shared_between_threads_can_be() {
    fn shared<T: Send + Sync + 'static>() {}
    shared::<Config>();
    shared::<date_wrangler::DateMatch>();
    shared::<date_wrangler::Error>();
    shared::<Formatter>();
    let read = || range("last quarter");
    let all: Vec<DateRange> = std::thread::scope(|s| {
        (0..8)
            .map(|_| s.spawn(read))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|t| t.join().unwrap())
            .collect()
    });
    assert!(all.iter().all(|r| *r == all[0]));
}
