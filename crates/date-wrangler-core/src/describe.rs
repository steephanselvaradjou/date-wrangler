//! Settings in plain words, for the prompt of a model.
//!
//! Told nothing, a model takes "2024" for the calendar year and "08/04/2026" as in the US. Every
//! example here is read when the words are written, so they cannot part from the answers.

use crate::config::{Config, DateOrder, MonthNumber, WeekNumbering, YearLabel};
use crate::date::{Date, MAX_YEAR};
use crate::format::format_range;
use crate::types::{Anchor, Basis, DateRange};
use crate::vocab::{MONTH_DISPLAY, WEEKDAY_DISPLAY};
use crate::wrangler::parse_one;

/// How dates are read with `cfg`, in one paragraph: what a year is, a month without one, dates of
/// numbers alone, weeks, "last 3 months" and business days, each with an example as it is read on
/// `today`.
pub fn describe(cfg: &Config, today: Date) -> String {
    let said = Examples { cfg, today };
    let parts = [
        years(&said),
        of_a_year(&said),
        months(&said),
        numbers(&said),
        weeks(&said),
        relative(&said),
        business(cfg),
    ];
    parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Phrases as they are read with these settings on this day.
struct Examples<'a> {
    cfg: &'a Config,
    today: Date,
}

impl Examples<'_> {
    fn range(&self, text: &str) -> Option<DateRange> {
        parse_one(text, self.today, self.cfg).filter(|m| m.text == text).map(|m| m.range)
    }

    /// `"2024" is ...`, or None if it is not read whole: a bare month, where those are not.
    fn of(&self, text: &str) -> Option<String> {
        self.range(text).map(|r| format!("\"{text}\" is {}", format_range(&r)))
    }

    /// `text` as a sentence, with those of the examples that are read after a colon.
    fn sentence<const N: usize>(&self, text: &str, examples: [&str; N]) -> String {
        sentence(text, examples.map(|example| self.of(example)))
    }
}

fn sentence<const N: usize>(text: &str, examples: [Option<String>; N]) -> String {
    let shown: Vec<String> = examples.into_iter().flatten().collect();
    if shown.is_empty() {
        return format!("{text}.");
    }
    format!("{text}: {}.", shown.join(" and "))
}

fn month_name(month: i64) -> &'static str {
    MONTH_DISPLAY[month as usize - 1]
}

fn years(said: &Examples) -> String {
    let fiscal = &said.cfg.fiscal;
    let named = if fiscal.label_by() == YearLabel::EndYear { "ends" } else { "starts" };
    let runs =
        format!("{} to {}", month_name(fiscal.start_month()), month_name(fiscal.end_month()));
    if said.cfg.effective_year_basis() == Basis::Calendar {
        let mut out = said.sentence("A year here is the calendar year", ["2024"]);
        out +=
            " \"This year\", \"Q1\" and \"YTD\" are calendar periods unless the question says fiscal.";
        if !fiscal.is_calendar_aligned() {
            let text = format!(" A fiscal year runs {runs} and is named by the year it {named} in");
            out += &said.sentence(&text, ["FY2024"]);
        }
        return out;
    }
    if fiscal.is_calendar_aligned() {
        let text = "A year here is the fiscal year, which is the calendar year";
        let out = said.sentence(text, ["2024"]);
        return out + " \"This year\", \"Q1\" and \"YTD\" are periods of it.";
    }
    let same = match (said.of("2024"), said.of("FY2024")) {
        (Some(bare), Some(_)) => Some(format!("{bare}, as \"FY2024\" is")),
        (bare, fiscal) => bare.or(fiscal),
    };
    let text = format!("A year here is the fiscal year, {runs}, named by the year it {named} in");
    let rest = " So \"this year\", \"Q1\" and \"YTD\" are fiscal periods unless the question says \
                calendar";
    sentence(&text, [same]) + &said.sentence(rest, ["CY2024"])
}

fn of_a_year(said: &Examples) -> String {
    let basis = said.cfg.effective_of_year_basis();
    if basis == said.cfg.effective_year_basis() {
        return String::new();
    }
    let text = format!("A half or quarter \"of\" a year is the {} one", basis.name());
    said.sentence(&text, ["H1 of 2025"])
}

fn months(said: &Examples) -> String {
    let (cfg, today) = (said.cfg, said.today);
    let fiscal = cfg.effective_year_basis() == Basis::Fiscal && !cfg.fiscal.is_calendar_aligned();
    let year = if fiscal { "fiscal year" } else { "year" };
    let mut out = format!("A month with no year is in the {year} in progress");
    let shown: Vec<String> = ["January", "December"].iter().filter_map(|m| said.of(m)).collect();
    if !shown.is_empty() {
        let weekday = WEEKDAY_DISPLAY[today.weekday() as usize];
        let day = format!("{} {} {}", today.day(), month_name(today.month()), today.year());
        out += &format!(": on {weekday} {day}, {}", shown.join(" and "));
    }
    out.push('.');
    // "Since" looks back, which shows on the next month while that is still in the year in progress.
    let next = today.month() % 12 + 1;
    if today.month() == 12 && today.year() == MAX_YEAR {
        return out;
    }
    let after = Date::new(today.year() + today.month() / 12, next, 1);
    let ends = said.range("this year").and_then(|year| year.end);
    if after.zip(ends).is_some_and(|(after, end)| after < end) {
        if let Some(since) = said.of(&format!("since {}", month_name(next))) {
            out += &format!(" \"Since\" looks back to the latest one begun: {since}.");
        }
    }
    out
}

fn numbers(said: &Examples) -> String {
    let year = said.today.year();
    let (order, example) = match said.cfg.date_order {
        DateOrder::Dmy => ("day first", format!("08/04/{year}")),
        DateOrder::Mdy => ("month first", format!("08/04/{year}")),
        DateOrder::Ymd => ("year first", format!("{year}/08/04")),
    };
    let which = if said.cfg.month_number == MonthNumber::Day { "a day" } else { "a year" };
    let mut out = said.sentence(&format!("All-number dates are {order}"), [&example]);
    out += &said.sentence(&format!(" Two digits after a month name are {which}"), ["Jan 24"]);
    let pivot = said.cfg.two_digit_pivot;
    if pivot < 99 {
        let text = format!(" A two-digit year up to '{pivot:02} is 20xx and after it 19xx");
        let (low, high) = (format!("Jan '{pivot:02}"), format!("Jan '{:02}", pivot + 1));
        out += &said.sentence(&text, [&low, &high]);
    }
    out
}

fn weeks(said: &Examples) -> String {
    let first = WEEKDAY_DISPLAY[said.cfg.week_starts_on as usize];
    let numbers = match said.cfg.week_numbering {
        WeekNumbering::Iso => "Week numbers (\"W12\") are ISO weeks.".to_string(),
        WeekNumbering::January1 => {
            said.sentence("Weeks are numbered from the one that holds 1 January", ["week 12"])
        }
    };
    let counted = "A week of a month or a fiscal year counts seven days from its first day";
    [
        said.sentence(&format!("Weeks start on {first}"), ["this week"]),
        numbers,
        said.sentence(counted, ["the 2nd week of January 2026"]),
    ]
    .join(" ")
}

fn relative(said: &Examples) -> String {
    let text = match said.cfg.anchor {
        Anchor::Anchored => {
            "\"Last 3 months\" and \"last quarter\" are whole periods before the current one"
        }
        Anchor::Rolling => "\"Last 3 months\" counts back from today",
    };
    let days = said.sentence(" Days count back from today", ["last 30 days"]);
    said.sentence(text, ["last 3 months"]) + &days
}

fn business(cfg: &Config) -> String {
    let mut weekend = cfg.weekend.clone();
    weekend.sort_unstable();
    let days: Vec<&str> = weekend.iter().map(|day| WEEKDAY_DISPLAY[*day as usize]).collect();
    let days = if days.is_empty() { "no weekday".into() } else { days.join(" and ") };
    let holidays = match cfg.holidays.len() {
        0 => String::new(),
        1 => ", and 1 holiday".into(),
        count => format!(", and {count} holidays"),
    };
    format!("Business days skip {days}{holidays}.")
}
