use crate::config::{Config, WeekNumbering};
use crate::error::{Error, Result};
use crate::fold::number;
use crate::pattern::Pattern;
use crate::rules::parts::*;
use crate::rules::periods::{target_spec, DASHED_YEAR, NTH, NTH_OF};
use crate::spec::{Kind, Spec};
use crate::text::{is_space, joined, strip, Text};
use crate::types::{Basis, Grain};
use crate::vocab::BUSINESS_DAY_WORD as BIZ_WORD;
use crate::vocab::{number_of, ordinal_to_int, word_to_int, BUSINESS_DAYS, WEEKDAYS};

/// The unit said again before a later number, with a fiscal word or without: "week 5",
/// "weeks 5", "fiscal week 5" -- "week 3 to fiscal week 5" is one run of fiscal weeks, as
/// "fiscal week 3 to week 5" is. REGRESSION: it joined an ISO week to a fiscal one.
fn said(unit: &str) -> String {
    format!(r"(?:{FISCAL_LEAD}[\s-]*)?{unit}s?{WEEK_NO}")
}

/// The numbers after a unit word: "3", "s 3-5", " 3 to week 5", "s 3, 4 and 5", " 3
/// and week 5". A list needs the unit plural or said again -- "week 3 and 5 people" is
/// one week -- and a run joins two.
fn run(unit: &str) -> String {
    let one = format!(r"{WEEK_NO}\d{{1,2}}\b");
    let said = said(unit);
    let span = format!(r"{WEEK_JOIN}(?:{said})?\d{{1,2}}\b");
    format!(
        "(?:s{one}(?:{span}|(?:{LIST_JOIN}(?:{said})?\\d{{1,2}}\\b){ONE_OR_MORE})?\
         |{one}(?:(?!{THEN_A_COUNT}){span}|(?:{LIST_JOIN}{said}\\d{{1,2}}\\b){ONE_OR_MORE})?)"
    )
}

/// A list after a unit said once and not in the plural: " 2 and 3" of "week 2 and 3 of
/// FY25". Only where something they are counted in follows, which "week 3 and 5 people"
/// has not, and only with a word before the last: "in week 2, 3 of the team" lists nothing.
/// REGRESSION: it was week 2 of this year, and "3 of FY25" the 3rd of April.
fn list(unit: &str, number: &str) -> String {
    let more = format!(r"(?:{})?{number}\b", said(unit));
    format!(
        r"{WEEK_NO}{number}\b(?:\s*,\s*{more}){MORE}\s*(?:,\s*)?(?:and\s+|or\s+|&\s*){more}"
    )
}

/// The same numbers, where nothing may follow them: never a shorter run than is there.
/// Taken one number short, "FY25 weeks 3-5 of Q2" was week 3 of FY25 to the 5th day of Q2,
/// and "FY25 weeks 3 and 5 of Q2" week 3 and that day.
///
/// And only numbers a year holds: past them the fiscal year is read alone, as "FY24 M13"
/// is. REGRESSION: "FY24 month 13", an ERP's adjustment period, and "FY24 week 0" lost
/// FY24 to a refusal.
fn whole_run(unit: &str, number: &str) -> String {
    let one = format!(r"{WEEK_NO}{number}\b");
    let said = said(unit);
    let span = format!(r"{WEEK_JOIN}(?:{said})?{number}\b");
    let any_span = format!(r"{WEEK_JOIN}(?:{said})?\d");
    let bare = format!(r"{LIST_JOIN}(?:{said})?{number}\b");
    let any_bare = format!(r"{LIST_JOIN}(?:{said})?\d");
    let again = format!(r"{LIST_JOIN}{said}{number}\b");
    let any_again = format!(r"{LIST_JOIN}{said}\d");
    format!(
        "(?:s{one}(?:{span}|(?:{bare}){ONE_OR_MORE})?(?!{any_span}|{any_bare})\
         |{one}(?:(?!{THEN_A_COUNT}){span}|(?:{again}){ONE_OR_MORE})?\
         (?!(?!{THEN_A_COUNT}){any_span}|{any_again}))"
    )
}

const WEEK: &str = "(?:week|wk)";
const A_MONTH: &str = "(?:month|mth)";

text! {
    /// What people write in front of a week number. "cw"/"kw" are the German and Scandinavian
    /// abbreviations, which turn up in any supply chain that touches Europe.
    WEEK_WORD = r"(?:calendar\s+week|cal\s+week|week|wk|cw|kw)"
}
text! {
    /// The words that say a week is a calendar -- ISO -- week, whatever year follows: "KW3
    /// FY25" is ISO week 3 of 2025, never the fiscal year's third. REGRESSION: it was.
    CALENDAR_WEEK = r"(?:calendar\s+week|cal\s+week|cw|kw)"
}
text! {
    /// "week 42, 2026" is how a spreadsheet heading reads; the comma is not the
    /// period's, so it is allowed here and stripped before the year is read. A tight dash or
    /// slash joins the year as it does a quarter's: REGRESSION -- "W11-2024" and "week 11-2024"
    /// ran from the week to the end of 2024.
    WEEK_YEAR_SUFFIX = r"(?:[-/](?:19|20)\d{{2}}(?!\d)|(?:\s*,)?{YEAR_SUFFIX})"
}
text! {
    /// "week 11", "week #11", "week no. 11", "week number 11". REGRESSION: "week number 11 of
    /// 2024" was the 11th of January.
    WEEK_NO = r"\s*(?:\.\s*)?(?:(?:#|no\.?|num(?:ber)?\.?)\s*)?"
}
text! {
    /// "2024-W11", and the year in front of a week written out: "2024wk11", "2024 week 11".
    /// REGRESSION: "2024 week 11" was week 11 of this year, and "2024-wk11" ran from the
    /// start of 2024 to the week.
    YEAR_WEEK = r"((?:19|20)\d{{2}})\s*(?:-\s*)?(?:w|wk|week)\s*(\d{{1,2}})\b"
}
pattern! {
    /// Forms that say ISO themselves: the standard's own, "2026-W42" and "2026W42", and the
    /// German and Scandinavian "KW" and "CW".
    ISO_FORM (i) = r"\s*(?:(?:19|20)\d{{2}}-?w\d|[ck]w(?![a-z]))"
}
pattern! {
    /// A fiscal year said outright: "fiscal", "financial", "FY", "F.Y.", "tax year".
    SAYS_FISCAL (i) = r"\b(?:fiscal|financial)\b|\bf\.?y\.?(?![a-z])|\b{TAX_YEAR}\b"
}
text! {
    /// The words that make a numbered week or month the fiscal year's: "fiscal week 3", "FY
    /// week 3", "tax week 3" -- a tax year's week, as payroll counts them.
    FISCAL_LEAD = r"(?:fiscal|financial|tax|f\.?y\.?)"
}
text! {
    /// "fiscal week", "FY week", "financial wk", "tax week": a week counted in a fiscal year.
    FISCAL_WEEK_WORD = r"{FISCAL_LEAD}[\s-]*(?:week|wk)"
}
text! {
    /// Between the two numbers of a run of weeks: "week 11-12", "weeks 11 to 12".
    WEEK_JOIN = r"\s*(?:-|to|through|thru|till|until)\s*"
}
text! {
    /// Between numbers listed: "3, 4 and 5", "3 & 5", "3 or 5".
    LIST_JOIN = r"\s*(?:,\s*(?:and\s+|or\s+|&\s*)?|and\s+|or\s+|&\s*)"
}
pattern! {
    /// Between the two ends of a run: "3-5", "3 to 5".
    SPAN_WORDS (i) = r"-|\b(?:to|through|thru|till|until)\b"
}
text! {
    /// The most numbers read as one list, more than the weeks of a year. With no end to it a
    /// list of thousands was read through again from each of its numbers.
    MORE = "{{0,60}}"
}
text! { ONE_OR_MORE = "{{1,60}}" }
text! {
    /// "week 2 - 5 engineers on leave", "week 3 - 5% growth", "week 1 - 12 people joined": after
    /// one week and a spaced dash, a number of something, not the week it runs to. Only where
    /// the words say so: "week 10 - 12 sales" and "weeks 2 - 5 engineers on leave" are runs.
    /// REGRESSION: the first ran to week 5.
    THEN_A_COUNT =
        r"[ \t]+-[ \t]+\d{{1,3}}(?:[ \t]*%|[ \t]+(?:people|staff|men|women)\b"
        r"|[ \t]+[a-z]{{2,}}s[ \t]+(?:on|off|out|away|sick|open|closed|done|due|left|pending|remaining"
        r"|needed|missing|short|free|joined|joining|leaving|shipped|completed|were|are|have)\b)"
}
pub static WEEK_RUN: Text = Text::new(|| run(WEEK));

pub static MONTH_RUN: Text = Text::new(|| run(A_MONTH));

text! {
    /// The numbers a fiscal year holds: weeks 1 to 53, months 1 to 12.
    WEEK_NUMBER = r"(?:0?[1-9]|[1-4]\d|5[0-3])"
}
text! { MONTH_NUMBER = "(?:0?[1-9]|1[0-2])" }
pub static WEEK_LIST: Text = Text::new(|| list(WEEK, &WEEK_NUMBER));

pub static MONTH_LIST: Text = Text::new(|| list(A_MONTH, &MONTH_NUMBER));

text! {
    /// What such a list may be counted in: a year, a quarter. Not a month, whose days the
    /// numbers may be -- "week 2 and 30 of March" -- nor "the 2024 cohort".
    LIST_IN = r"\s+of\s+(?!(?:the\s+)?{MONTH}\b|the\s+\d)(?:the\s+)?"
}
/// Numbered weeks or months straight after a fiscal year -- "FY25 week 3", "FY24 months
/// 3-5" -- and counted in nothing else: "FY24 week 3 of Q2" is Q2's week, not FY24's.
static WEEKS_ALONE: Text = Text::new(|| whole_run(WEEK, &WEEK_NUMBER));
text! {
    /// Numbered weeks or months straight after a fiscal year -- "FY25 week 3", "FY24 months
    /// 3-5" -- and counted in nothing else: "FY24 week 3 of Q2" is Q2's week, not FY24's.
    FY_WEEKS =
        r"\s*(?:(?:fiscal|financial|tax)\s+)?(?:week|wk)"
        r"{WEEKS_ALONE}(?!\s*(?:of|in)\b)"
}

static MONTHS_ALONE: Text = Text::new(|| whole_run(A_MONTH, &MONTH_NUMBER));
text! {
    FY_MONTHS =
        r"\s*(?:(?:fiscal|financial|tax)\s+)?(?:month|mth)"
        r"{MONTHS_ALONE}(?!\s*(?:of|in)\b)"
}

text! {
    /// A fiscal year's month by its number, as reports head a column: "FY24 M3", "FY24-M03",
    /// runs "FY24 M3-M5" and "FY24 M3 to 5", lists "FY24 M3 and M5". Only after the fiscal
    /// year and only 1 to 12: before one -- "BMW M3 FY24", "500 m3 FY24" -- or past twelve --
    /// "FY24 M25 widening" -- it is a model, a measure or a road, and the fiscal year is read
    /// alone. Nor cut short: "FY24 M3-M15" is not month 3 with "-M15" left over.
    M_NUMBER = r"(?:0?[1-9]|1[0-2])(?!\w)"
}
text! {
    M_RUN =
        "m{M_NUMBER}(?:{WEEK_JOIN}m?{M_NUMBER}|(?:{LIST_JOIN}m{M_NUMBER})+)?"
        r"(?!{WEEK_JOIN}m?\d|{LIST_JOIN}m\d)"
}
text! {
    /// After the fiscal year, as the month_counted rule takes it: not counted in something
    /// else, since "FY24 M3 of Q2" is not FY24's.
    FY_M = r"\s*(?:-\s*)?{M_RUN}(?!\s*(?:of|in)\b)"
}
text! {
    /// What numbered weeks or months are counted in: "of FY25", "in January", "of the fiscal
    /// year", "of next quarter".
    COUNTED_IN = r"\s+(?:of|in)\s+(?:the\s+)?"
}
text! {
    /// After a fiscal year a list may leave the unit out, "FY25 week 2 and 3", if nothing it
    /// could count follows: "FY25 week 2 and 3 people" is one week.
    FY_WEEK_LIST = r"\s*(?:week|wk){WEEK_LIST}{LISTED_ALONE}"
}
text! { FY_MONTH_LIST = r"\s*(?:month|mth){MONTH_LIST}{LISTED_ALONE}" }
/// "week 2 and 3 of June": a month has five weeks at most, and "the 3rd of June" is how its
/// day is written. "week 2 and 30 of March" is a week and a day.
/// "week 2 and 3 of June": a month has five weeks at most, and "the 3rd of June" is how its
/// day is written. "week 2 and 30 of March" is a week and a day.
pub static MONTH_WEEK_LIST: Text = Text::new(|| list(WEEK, "[1-5]"));

/// Weeks one to five beside the month they are in: "March 2027, week 2", "March weeks 2-3",
/// "week 2, March 2027". After the week the month needs its year: "week 2, March 8" is a day,
/// and "in week 2 March sales fell" is about March, and "the week 5 March 2027" is that of the
/// 5th. REGRESSION: "March 2027, week 2" was the
/// second week of January 2027, at full confidence.
static WEEKS_OF_A_MONTH: Text = Text::new(|| whole_run(WEEK, "0?[1-5]"));
text! {
    /// Weeks one to five beside the month they are in: "March 2027, week 2", "March weeks 2-3",
    /// "week 2, March 2027". After the week the month needs its year: "week 2, March 8" is a day,
    /// and "in week 2 March sales fell" is about March, and "the week 5 March 2027" is that of the
    /// 5th. REGRESSION: "March 2027, week 2" was the second week of January 2027, at full confidence.
    MONTHS_WEEKS =
        r"(?:week|wk)(?:{MONTH_WEEK_LIST}{LISTED_ALONE}"
        r"|{WEEKS_OF_A_MONTH})"
}

text! {
    /// After the month, with no brackets, only what says "week" once. One that says it again,
    /// "week 2 and week 3", is read by itself, and _weeks_beside_months looks at the words
    /// around it: "week 2 and fiscal week 3" and "week 2 and week 3 last year" are not both the
    /// month's. Nothing at all before a number no month has: "March 2027, week 4 to week 6" is no
    /// span of its weeks.
    ONE_WEEK_NO = r"{WEEK_NO}0?[1-5]\b"
}
text! { PAST_THE_MONTH = r"(?:weeks?\s*|wks?\s*)?(?!0?[1-5]\b)\d" }
text! { NO_FURTHER = r"(?!{WEEK_JOIN}(?:\d|{PAST_THE_MONTH}))" }
static NUMBERS_LISTED: Text = Text::new(|| list("(?!)", "[1-5]"));
text! {
    WEEKS_SAID_ONCE =
        r"(?:week|wk)(?:{NUMBERS_LISTED}{LISTED_ALONE}"
        r"|(?:s{ONE_WEEK_NO}(?:{WEEK_JOIN}0?[1-5]\b|(?:{LIST_JOIN}0?[1-5]\b){MORE})"
        r"(?!{LIST_JOIN}\d){NO_FURTHER}"
        r"|{ONE_WEEK_NO}(?:(?={THEN_A_COUNT})|(?:{WEEK_JOIN}0?[1-5]\b)?{NO_FURTHER}))"
        r"(?!{LIST_JOIN}(?:week|wk)s?\s*(?!0?[1-5]\b)\d))"
}

text! { MONTH_MAYBE_YEAR = "{MONTH}(?:{DASHED_YEAR}|{YEAR_SUFFIX})" }
text! {
    MONTH_THEN_WEEKS =
        r"{MONTH_MAYBE_YEAR}(?:[ \t]*\([ \t]*(?:{MONTHS_WEEKS}[ \t]*\)"
        // "(week 1 vs week 3)", "(week 1: design, week 2: build)": the first, where another follows.
        r"|(?:week|wk)\s*0?[1-5]\b(?=[^()\n]{{1,80}}\b(?:week|wk)\s*0?[1-5]\b[^()\n]{{0,80}}\)))"
        r"|(?:[ \t]*[,:][ \t]*|[ \t]+-[ \t]+|[ \t]+){WEEKS_SAID_ONCE}(?!\s*(?:of|in)\b|[:.]\d))"
}
/// Not after a word that says whose week it is.
static NO_KIND_BEFORE: Text = Text::new(|| {
    joined(["iso", "fiscal", "financial", "tax", "fy", "cw", "the"], "", |word| {
        joined([" ", "  ", "-"], "", |gap| format!(r"(?<!\b{word}{gap})"))
    })
});
text! {
    WEEKS_THEN_MONTH =
        "{NO_KIND_BEFORE}"
        r"{MONTHS_WEEKS}(?:,[ \t]*|[ \t]+){MONTH}"
        r"(?:[ \t]+(?:{MARKED_YEAR}|{BARE_YEAR}|'\d{{2}})\b|{DASHED_YEAR})"
        r"(?![-/.]\d)"
}

text! {
    /// "the first weekend of March": the first Saturday in it, and the Sunday after.
    WEEKEND_WORD = "(?:weekend|wknd)s?"
}
text! {
    PAST_FIVE =
        r"(?!0?[1-5]\b){WEEK_NUMBER}\b(?!{WEEK_JOIN}\d|:\d)"
        r"(?![ \t(,:;-]*(?:in\s+|of\s+)?(?:19|20)\d{{2}}\b)"
}
text! {
    WEEKS_NAMED =
        r"{WEEK_NO}{WEEK_NUMBER}\b(?:{LIST_JOIN}{WEEK_NUMBER}\b){MORE}"
        r"\s*(?:,\s*)?(?:and\s+|or\s+|&\s*)"
}
text! {
    /// Weeks with the word said once: "KW 10 and 12 of 2027", "weeks 10, 11 and 12". With no year,
    /// only where the last number counts nothing -- "KW 10 and 12 people" is one week, and so is
    /// "week 10 and 12 by the team" -- and is past five: "weeks 2 and 3, March 2027" are March's.
    /// Nor beside a year not joined to it, "weeks 10 and 12 (2027)", which are not this year's.
    WEEKS_LISTED =
        r"(?:{WEEK_WORD}s?{WEEKS_NAMED}{WEEK_NUMBER}\b(?!{WEEK_JOIN}\d|:\d)"
        r"(?:[-/](?:19|20)\d{{2}}(?!\d)|,?[ \t]+(?:{MARKED_YEAR}|{YEAR_NOT_A_COUNT})"
        r"|[ \t]+of[ \t]+(?:the\s+year\s+)?(?:19|20)\d{{2}}\b(?![-/.]\d)"
        r"|[ \t]+(?:of[ \t]+)?{REL_YEAR}\b)"
        "|{WEEK_WORD}(?:s{WEEKS_NAMED}{PAST_FIVE}{COUNTS_NOTHING}"
        "|{WEEKS_NAMED}{PAST_FIVE}{LISTED_ALONE}))"
}
text! {
    /// The business-day words before "day" in "the last business day of": "business day",
    /// "working day", "workday", "biz day", "bus. day".
    EDGE_BIZ = r"(?:{BIZ_WORD}|bus\.)[\s-]*"
}
text! {
    /// Units finer than a day, and how many of them: "last 3 hours", "half an hour ago".
    SUB_DAY = "(?:hours?|hrs?|minutes?|mins?|seconds?|secs?)"
}
text! { SUB_DAY_COUNT = r"(?:{NUM}|an?|half\s+an?|a\s+few|few|several|(?:a\s+)?couple\s+of)" }
text! {
    /// What makes a number a quantity, not a year, when it follows: "12 months", "90 days", "24
    /// hours", "15 percent", "15%".
    QUANTITY = r"\s*(?:%|(?:{UNIT}|{SUB_DAY}|percent|per\s*cent|pct|bps|basis\s+points?|times)\b)"
}
text! {
    /// The direction a period's edge is named from: "last FYE", "next quarter end", "this month
    /// end".
    EDGE_DIR = r"(?:(?:the\s+)?(?:{DIRWORD}|this|current)\s+)?"
}
text! {
    /// A year's end after the year: "2024 year end", "2024 fiscal year close", "FY24 FYE".
    YEAR_END_AFTER =
        r"\s+(?:(?:(?:{BASIS_WORD}\s+)?year|{FY_WORD}|{CY_WORD})[\s-]+(?:end(?:ing|ed)?|close)"
        r"|f\.?y\.?e)\b"
}
/// Not straight after a basis word, whose own form reads the unit: "fiscal year end 6/30"
/// is not the calendar year's end with "fiscal" dropped. REGRESSION: it was.
/// Not straight after a basis word, whose own form reads the unit: "fiscal year end 6/30"
/// is not the calendar year's end with "fiscal" dropped. REGRESSION: it was.
pub static NO_BASIS_BEFORE: Text = Text::new(|| {
    joined(["fiscal", "financial", "calendar", "tax"], "", |word| {
        format!("(?<!{word} )(?<!{word}-)")
    })
});

text! {
    /// A single day in the forms people write after "the week of".
    ONE_DAY =
        r"(?:\d{{4}}-\d{{1,2}}-\d{{1,2}}"
        r"|\d{{1,2}}[/.]\d{{1,2}}[/.]\d{{2,4}}"
        r"|\d{{1,2}}(?:st|nd|rd|th)?\s+(?:of\s+)?{MONTH}(?:,?\s+\d{{4}})?"
        r"|{MONTH}\s+\d{{1,2}}(?:st|nd|rd|th)?(?!\d)(?:,?\s*\d{{4}})?"
        r"|\d{{1,2}}(?:st|nd|rd|th)(?!\s*\w))"
}
text! { ONE_MONTH = r"{MONTH}(?:\s+(?:of\s+)?(?:{FY_WORD}{SEP}'?\d{{2,4}}|\d{{4}}))?" }
pattern! {
    WITHIN_HEAD (i) =
        r"\s*(?:the\s+)?(?:(?P<unit>week|wk|month|mth|quarter|half|year)\s+of"
        r"|(?P<from>(?:week|wk)\s+(?:commencing|beginning|starting)|w/c|w\.c\.?|wc))\s+(?:the\s+)?"
        r"(?:{WEEKDAY_ALT},?\s+)?"
}

fn spec(kind: Kind) -> Spec {
    Spec::new(kind)
}

/// An ordinal as a signed index. "last" and "final" count back from the end.
pub fn nth_index(word: &str) -> Option<i64> {
    match word.to_lowercase().as_str() {
        "last" | "final" => Some(-1),
        _ => ordinal_to_int(word),
    }
}

pattern! { THE_BEFORE (i) = r"\s*the\s+" }

/// The period an nth-of phrase indexes into. The article is ours, not the period's.
pub fn nth_target(tail: &str, cfg: &Config) -> Read {
    target_spec(THE_BEFORE.off(tail), cfg)
}

/// A month holds at most five of any weekday, and a year fifty-three; beyond five this is not a
/// date phrase.
pub const MOST_WEEKDAYS: i64 = 5;
pub const SATURDAY: i64 = 5;

pattern! {
    NTH_WEEKDAY (i) = r"\s*(?:the\s+)?({NTH})\s+({WEEKDAY_ALT})s?\.?{NTH_OF}(.+)$"
}

/// "third Thursday of November", "last Friday of the month".
///
/// Before this the weekday and the period were separate matches and the period won, so "first
/// Monday of March" answered with all 31 days of March -- confidently, since nothing was left over
/// for the safety net to notice. "last Friday of the month" was worse: the weekday rule read it as
/// the last Friday *before today* and dropped the month, giving a date three weeks out.
pub fn p_nth_weekday(text: &str, cfg: &Config) -> Read {
    let Some(m) = NTH_WEEKDAY.at(text, 0) else { return Ok(None) };
    let index = m.get(1).and_then(nth_index).filter(|&i| i != 0 && i <= MOST_WEEKDAYS);
    let day = number_of(WEEKDAYS, &m.get(2).unwrap_or("").to_lowercase());
    let (Some(index), Some(day)) = (index, day) else { return Ok(None) };
    let target = nth_target(m.get(3).unwrap_or(""), cfg)?;
    Ok(target.map(|t| Spec { nth_weekday: Some((index, day)), ..t }))
}

pattern! {
    EDGE_DAY (i) =
        r"\s*(?:the\s+)?(first|1st|last|final)\s+({EDGE_BIZ})?(?:day|date){NTH_OF}(.+)$"
}

/// "the last day of the month", "first day of next quarter".
///
/// "last day" on its own was read as "last 1 day" -- yesterday -- and the period it belonged to was
/// discarded, so the answer was not a rounding of the right date but a different one entirely.
pub fn p_edge_day(text: &str, cfg: &Config) -> Read {
    let Some(m) = EDGE_DAY.at(text, 0) else { return Ok(None) };
    let Some(target) = nth_target(m.get(3).unwrap_or(""), cfg)? else { return Ok(None) };
    let first = matches!(m.get(1).unwrap_or("").to_lowercase().as_str(), "first" | "1st");
    // "the last business day of the month" is the close date, and the calendar last day is wrong for
    // it whenever that lands on a weekend.
    Ok(Some(Spec {
        day_of_period: Some(if first { 1 } else { -1 }),
        pick_business_day: m.get(2).is_some(),
        ..target
    }))
}

pattern! { YEAR_WEEK_FIRST (i) = r"\s*{YEAR_WEEK}" }

/// "2026-W42", "2026W42" -- the ISO 8601 form, which carries its own year.
pub fn p_iso_week_compact(text: &str, cfg: &Config) -> Read {
    let Some(m) = YEAR_WEEK_FIRST.at(text, 0) else { return Ok(None) };
    let (kind, week) = (week_kind(text, cfg), m.get(2).and_then(number).unwrap_or(0));
    let year = m.get(1).and_then(number);
    Ok(is_week_of(kind, week).then(|| Spec { year, index: Some(week), ..spec(kind) }))
}

/// Whether the week `text` opens with is counted the ISO way or from 1 January.
pub fn week_kind(text: &str, cfg: &Config) -> Kind {
    if cfg.week_numbering == WeekNumbering::Iso || ISO_FORM.starts(text) {
        Kind::IsoWeek
    } else {
        Kind::NumberedWeek
    }
}

/// Whether some year has a week `week`. An ISO year stops at 53; counted from 1 January, a leap
/// year that opens on the last day of a week has a 54th: 31 December 2028, in weeks from Sunday.
pub fn is_week_of(kind: Kind, week: i64) -> bool {
    (1..=if kind == Kind::NumberedWeek { 54 } else { 53 }).contains(&week)
}

pattern! { WEEK_THEN_TAIL (i) = r"\s*({WEEK_WORD}){WEEK_NO}(\d{{1,2}})\b(.*)$" }

/// "week 42", "wk 42", "CW42", "week 42 2026" -- and "week 3 FY25", a fiscal week.
///
/// A week number is one of the calendar year's, whatever `year_basis` says, unless the year after it
/// is a fiscal one: then it is that year's third week, as "the third week of FY25" is. Weeks counted
/// "of" or "in" something -- "week 3 of FY25", "week 3 of January" -- are the counted rule's, which
/// comes first.
pub fn p_week_number(text: &str, cfg: &Config) -> Read {
    let Some(m) = WEEK_THEN_TAIL.at(text, 0) else { return Ok(None) };
    let (week, tail) = (m.get(2).and_then(number).unwrap_or(0), m.get(3).unwrap_or(""));
    if SAYS_FISCAL.is_in(tail) && !says_calendar_week(m.get(1).unwrap_or("")) {
        if !(1..=53).contains(&week) {
            return Ok(None);
        }
        return Ok(fiscal_year_of_tail(tail, cfg)?.map(|t| nth_unit(t, week, Grain::Week)));
    }
    let of_year = week_of(tail, cfg, text)?;
    Ok(is_week_of(of_year.kind, week).then_some(Spec { index: Some(week), ..of_year }))
}

/// The `n`-th `unit` of `period`.
fn nth_unit(period: Spec, n: i64, unit: Grain) -> Spec {
    Spec { sub_period: Some((n, 1, unit)), ..period }
}

pattern! { CALENDAR_WEEK_RE (i) = "{CALENDAR_WEEK}" }

fn says_calendar_week(word: &str) -> bool {
    CALENDAR_WEEK_RE.is_all(strip(word))
}

/// A week, with no number yet, in the year the words after its number name -- written, "week 3
/// 2025"; named from this one, "week 3 of next year"; or neither, this year. An ISO week, unless
/// `week_numbering` and the words that open `text` say otherwise. REGRESSION: "week 3 of next year"
/// and "week 3 last year" were this year's week 3.
fn week_of(tail: &str, cfg: &Config, text: &str) -> Result<Spec> {
    let (year, _) = year_from_suffix(tail.trim_start_matches([' ', ',', '-', '/']), cfg)?;
    let from_this = if year.is_none() { relative_year_of_suffix(tail) } else { None };
    Ok(Spec { year, year_offset: from_this.map(|r| r.0), ..spec(week_kind(text, cfg)) })
}

pub fn is_year(spec: &Spec) -> bool {
    spec.kind == Kind::AbsYear || spec.unit == Some(Grain::Year)
}

fn is_quarter(spec: &Spec) -> bool {
    spec.kind == Kind::AbsQuarter || spec.unit == Some(Grain::Quarter)
}

fn is_half(spec: &Spec) -> bool {
    spec.kind == Kind::AbsHalf || spec.unit == Some(Grain::Half)
}

pattern! { OF_BEFORE (i) = r"[\s,/-]*(?:(?:of|in)\s+)?" }
pattern! { SAYS_CALENDAR_YEAR (i) = r"\b(?:calendar|c\.?y\.?)(?![a-z])" }

/// The fiscal year a numbered week or month is counted in, from the words after it.
///
/// "FY25" and, after "fiscal week", a plain "2025" are that fiscal year; "the fiscal year", "FY" and
/// "last FY" the one in progress and the one before it; nothing at all the one in progress, its year
/// unwritten -- so a guess, as "week 3" is. A calendar year is no fiscal year to count in, and gives
/// None, as anything not a year does.
///
/// Read off the words, not through `year_basis`: after "fiscal week" they have said which kind of
/// year already.
fn fiscal_year_of_tail(tail: &str, cfg: &Config) -> Read {
    let rest = strip(OF_BEFORE.off(tail));
    let basis = Some(Basis::Fiscal);
    if rest.is_empty() {
        return Ok(Some(Spec { basis, ..spec(Kind::AbsYear) }));
    }
    if SAYS_CALENDAR_YEAR.is_in(rest) {
        return Ok(None);
    }
    Ok(nth_target(rest, cfg)?.filter(is_year).map(|t| Spec { basis, ..t }))
}

/// The most seven-day weeks, counted from its first day, a period can start: five in a month,
/// fourteen in a quarter, 27 in a half, 53 in a year -- the last of each cut short where the period
/// ends.
pub fn weeks_in(target: &Spec) -> i64 {
    match target {
        t if is_year(t) => 53,
        t if is_quarter(t) => 14,
        t if is_half(t) => 27,
        _ => 5,
    }
}

/// How many of `unit` the period holds, and what to call it in a refusal. Weeks are seven days from
/// its first day, as "the 3rd week of January" counts them.
fn count_limit(unit: Grain, target: &Spec) -> (i64, &'static str) {
    let (holder, months) = match target {
        t if is_year(t) => ("a year", 12),
        t if is_quarter(t) => ("a quarter", 3),
        t if is_half(t) => ("a half", 6),
        _ => ("a month", 0),
    };
    (if unit == Grain::Week { weeks_in(target) } else { months }, holder)
}

/// What numbered weeks or months are counted in.
enum Holder {
    Period(Spec),
    /// A calendar year: a week of it, with no number yet, numbered as `week_numbering` and the
    /// words that open the text say.
    Year(Spec),
}

/// What the words name to count weeks or months in, if anything.
///
/// "fiscal week 3 of January" and "week 3 of Q1" are the period's own weeks; "week 3 of FY25" and
/// "fiscal week 3 2025" the fiscal year's. "week 3 of 2025", with nothing fiscal about it, is the
/// calendar year's -- whatever `year_basis` says, as week numbers always are.
fn counted_in(
    tail: &str,
    cfg: &Config,
    unit: Grain,
    fiscal: bool,
    text: &str,
) -> Result<Option<Holder>> {
    let rest = strip(OF_BEFORE.off(tail));
    let period = if rest.is_empty() { None } else { nth_target(rest, cfg)? };
    // A year named by where it ends -- "the year ending March 2025" -- is no calendar year with ISO
    // weeks: it holds its own weeks and months, as a quarter does.
    let own = period.as_ref().is_some_and(|p| !is_year(p) || p.kind == Kind::PeriodEnding);
    let period = match period {
        Some(period) if own => return Ok(Some(Holder::Period(period))),
        None if !fiscal => return Ok(None),
        Some(period) if !fiscal && unit == Grain::Month => {
            return Ok(Some(Holder::Period(period)));
        }
        _ if fiscal || SAYS_FISCAL.is_in(rest) => fiscal_year_of_tail(tail, cfg)?,
        _ => return Ok(Some(Holder::Year(week_of(rest, cfg, text)?))),
    };
    Ok(period.map(Holder::Period))
}

/// The words "week 3" is said in, and what is counted: "fiscal week 3 to week 5 of FY25".
fn counted(unit: &str, listed: &str, run: &str) -> String {
    format!(
        r"\s*(?:(?P<fy>{FY_YEAR})\s*(?:(?:fiscal|financial|tax)\s+)?{unit}|(?:the\s+)?(?P<fiscal>{FISCAL_LEAD}[\s-]*)?{unit})(?P<run>{listed}|{run})(?P<tail>.*)$"
    )
}

// A calendar week -- "CW 3", "KW3", "calendar week 3" -- is an ISO week, and is read by
// `p_week_number` whatever follows it.
static WEEKS_COUNTED: Pattern = Pattern::new(|| counted(WEEK, &WEEK_LIST, &WEEK_RUN), "i");
static MONTHS_COUNTED: Pattern = Pattern::new(|| counted(A_MONTH, &MONTH_LIST, &MONTH_RUN), "i");
pattern! { FY_M_COUNTED (i) = r"\s*(?P<fy>{FY_YEAR})\s*(?:-\s*)?(?P<run>{M_RUN})\s*" }
// The unit said again before a later number, where that number's date starts.
static WEEK_AGAIN: Pattern = Pattern::new(|| format!("{}$", said(WEEK)), "i");
static MONTH_AGAIN: Pattern = Pattern::new(|| format!("{}$", said(A_MONTH)), "i");
pattern! { M_AGAIN (i) = "m$" }
static FISCAL_WEEK_IN: Pattern = Pattern::new(|| format!(r"{FISCAL_LEAD}[\s-]*{WEEK}"), "i");
static FISCAL_MONTH_IN: Pattern = Pattern::new(|| format!(r"{FISCAL_LEAD}[\s-]*{A_MONTH}"), "i");
pattern! { ONE_OR_TWO_DIGITS = r"\d{{1,2}}" }

/// "M3" might be a money-supply measure -- "FY24 M3 growth" -- so it is read a little below certain,
/// as a bare "2024" is.
const M_CONFIDENCE: f64 = 0.8;

/// A number of a list, and where it stands.
type Listed = (i64, usize, usize);

/// Each number of one or two digits in `run`, which begins at `base`.
fn numbers_in(run: &str, base: usize) -> Vec<Listed> {
    let found = ONE_OR_TWO_DIGITS.all(run).into_iter();
    found.filter_map(|n| Some((number(n.whole())?, base + n.start(), base + n.end()))).collect()
}

/// Weeks or months numbered into a period: "fiscal week 3", "week 3 of FY25", "FY25 weeks 3-5",
/// "month 3 of FY24", "months 3-5 of FY24", "week 3 and week 5 of FY25".
///
/// Each is read exactly as "the 3rd week of FY25" or "the 3rd month of FY24" already was -- a fiscal
/// week is seven days counted from the fiscal year's first day -- and a run or a list is read whole,
/// every number in the same period. REGRESSION: "fiscal week 3" was ISO week 3 of the calendar year,
/// "week 3 of FY25" of calendar 2025, "month 3 of FY24" the 3rd *day* of FY24, and "week 3 of
/// January" ISO week 3 beside all of January.
///
/// "FY24 M3" is "month 3 of FY24" too, a little below certain: see `M_CONFIDENCE`. REGRESSION: it
/// was FY24, M3 left over.
fn p_counted(text: &str, cfg: &Config, unit: Grain) -> Result<Option<Reading>> {
    let (pattern, fiscal_in, mut again) = match unit {
        Grain::Week => (&WEEKS_COUNTED, &FISCAL_WEEK_IN, &WEEK_AGAIN),
        _ => (&MONTHS_COUNTED, &FISCAL_MONTH_IN, &MONTH_AGAIN),
    };
    let mut confidence = 1.0;
    let mut found = pattern.at(text, 0);
    if found.is_none() && unit == Grain::Month {
        found = FY_M_COUNTED.whole(text);
        (again, confidence) = (&M_AGAIN, M_CONFIDENCE);
    }
    let Some(m) = found else { return Ok(None) };
    let (run_at, run_end) = m.name_span("run").unwrap_or((0, 0));
    let run = &text[run_at..run_end];
    // Fiscal when a fiscal word leads, or stands at either end of a run: "week 3 to fiscal week 5"
    // as well as "fiscal week 3 to week 5".
    let fiscal = m.name("fiscal").is_some() || fiscal_in.is_in(run);
    let numbers = numbers_in(run, run_at);
    let holder = match m.name("fy") {
        Some(fy) => fiscal_year_named(fy, cfg)?,
        None => counted_in_tail(m.name("tail").unwrap_or(""), cfg, unit, fiscal, text)?,
    };
    let Some(holder) = holder else { return Ok(None) };
    // A run has two ends, the first before the last.
    if let [first, second, rest @ ..] = &numbers[..] {
        if SPAN_WORDS.is_in(&text[first.2..second.1]) {
            if !rest.is_empty() {
                return Ok(None);
            }
            if first.0 >= second.0 {
                return Err(runs_back(unit, first.0, second.0));
            }
        }
    }
    let mut specs = Vec::with_capacity(numbers.len());
    for &(n, _, _) in &numbers {
        let Some(one) = numbered(&holder, n, unit)? else { return Ok(None) };
        let sure = matches!(holder, Holder::Year(_));
        specs.push(if sure { one } else { Spec { confidence, ..one } });
    }
    Ok(Some(each_from_its_number(specs, &numbers, text, again)))
}

fn fiscal_year_named(fy: &str, cfg: &Config) -> Result<Option<Holder>> {
    let (year, basis) = parse_year_token(fy, cfg)?;
    let basis = basis.or(Some(Basis::Fiscal));
    Ok(year.map(|_| Holder::Period(Spec { year, basis, ..spec(Kind::AbsYear) })))
}

fn counted_in_tail(
    tail: &str,
    cfg: &Config,
    unit: Grain,
    fiscal: bool,
    text: &str,
) -> Result<Option<Holder>> {
    let holder = counted_in(tail, cfg, unit, fiscal, text)?;
    if holder.is_none() && fiscal && SAYS_CALENDAR_YEAR.is_in(tail) {
        return Err(Error::value(format!(
            "a fiscal {} is counted in a fiscal year, not a calendar one",
            unit.name()
        )));
    }
    Ok(holder)
}

/// Week or month `n` of what holds it. None for a week that no calendar year has, and refused where
/// the period is too short.
fn numbered(holder: &Holder, n: i64, unit: Grain) -> Read {
    let period = match holder {
        Holder::Period(period) => period,
        Holder::Year(week) => {
            let has = is_week_of(week.kind, n);
            return Ok(has.then(|| Spec { index: Some(n), ..week.clone() }));
        }
    };
    let (limit, name) = count_limit(unit, period);
    if (1..=limit).contains(&n) {
        return Ok(Some(nth_unit(period.clone(), n, unit)));
    }
    Err(Error::value(if unit == Grain::Month && name == "a year" {
        format!("a year has twelve months, and no month {n}")
    } else {
        format!("{name} has no {} {n} in it", unit.name())
    }))
}

fn runs_back(unit: Grain, first: i64, last: i64) -> Error {
    Error::value(format!(
        "a run of {}s goes from the earlier to the later, and {first} is not before {last}",
        unit.name()
    ))
}

/// `text` without the white space after it: how long it is.
fn end_of(text: &str) -> usize {
    text.trim_end_matches(is_space).len()
}

/// Each its own date, joined as "weeks 11-12" or "Q1 and Q3" are: the first from the start of the
/// words, the last to their end, the rest the number alone -- with its unit when that is said again,
/// so that only "to" or "and" lies between: "month 3 to month 5" joins as "month 3" to "month 5 of
/// FY24".
fn each_from_its_number(
    mut specs: Vec<Spec>,
    numbers: &[Listed],
    text: &str,
    again: &Pattern,
) -> Reading {
    if specs.len() == 1 {
        return Reading::One(specs.remove(0));
    }
    let last = specs.len() - 1;
    let parts = specs.into_iter().zip(numbers).enumerate().map(|(i, (one, &(_, lo, hi)))| {
        let start = match i {
            0 => 0,
            _ => again.find(&text[..lo], 0).map_or(lo, |f| f.0),
        };
        (one, start, if i == last { end_of(text) } else { hi })
    });
    Reading::Several(parts.collect())
}

pattern! {
    MONTH_WITH_WEEKS (i) = r"\s*({MONTH_MAYBE_YEAR})[\s,:(-]+(?:week|wk)(.+)"
}

/// "March 2027, week 2", read as "week 2 of March 2027" is.
pub fn p_month_then_weeks(text: &str, cfg: &Config) -> Result<Option<Reading>> {
    let Some(m) = MONTH_WITH_WEEKS.whole(text) else { return Ok(None) };
    let Some(period) = nth_target(m.get(1).unwrap_or(""), cfg)? else { return Ok(None) };
    let (at, end) = m.span(2).unwrap_or((0, 0));
    let numbers = numbers_in(&text[at..end], at);
    let (Some(first), Some(last)) = (numbers.first(), numbers.last()) else { return Ok(None) };
    if first.0 >= last.0 && SPAN_WORDS.is_in(&text[at..end]) {
        return Err(runs_back(Grain::Week, first.0, last.0));
    }
    let specs = numbers.iter().map(|n| nth_unit(period.clone(), n.0, Grain::Week)).collect();
    Ok(Some(each_from_its_number(specs, &numbers, text, &WEEK_AGAIN)))
}

pattern! { NTH_WEEKEND (i) = r"\s*(?:the\s+)?({NTH})\s+{WEEKEND_WORD}{NTH_OF}(.+)" }

/// REGRESSION: "the first weekend of March" was this weekend, beside all of March.
pub fn p_nth_weekend(text: &str, cfg: &Config) -> Read {
    let Some(m) = NTH_WEEKEND.whole(text) else { return Ok(None) };
    let index = m.get(1).and_then(nth_index).filter(|&i| i != 0 && i <= MOST_WEEKDAYS);
    let Some(index) = index else { return Ok(None) };
    let target = nth_target(m.get(2).unwrap_or(""), cfg)?;
    let nth_weekday = Some((index, SATURDAY));
    Ok(target.map(|t| Spec { nth_weekday, whole_weekend: true, ..t }))
}

pub fn p_week_counted(text: &str, cfg: &Config) -> Result<Option<Reading>> {
    p_counted(text, cfg, Grain::Week)
}

pub fn p_month_counted(text: &str, cfg: &Config) -> Result<Option<Reading>> {
    p_counted(text, cfg, Grain::Month)
}

pattern! {
    WEEK_SPAN (i) = r"\s*({WEEK_WORD})s?{WEEK_NO}(\d{{1,2}}){WEEK_JOIN}(\d{{1,2}})\b(.*)$"
}

/// "week 11-12", "weeks 11 to 12 2024": both ends, each its own, joined as a span.
///
/// REGRESSION: "week 11-12" was week 11 alone, and "weeks 11-12" nothing.
pub fn p_week_span(text: &str, cfg: &Config) -> Result<Option<Parts>> {
    let Some(m) = WEEK_SPAN.at(text, 0) else { return Ok(None) };
    let end = |group: usize| {
        let (lo, hi) = m.span(group)?;
        Some((number(&text[lo..hi])?, lo, hi))
    };
    let (Some((first, _, first_ends)), Some((last, last_at, _))) = (end(2), end(3)) else {
        return Ok(None);
    };
    if !(1 <= first && first < last) {
        return Ok(None);
    }
    let tail = m.get(4).unwrap_or("");
    let ends = |one: Spec, other: Spec| {
        Some(vec![(one, 0, first_ends), (other, last_at, end_of(text))])
    };
    if SAYS_FISCAL.is_in(tail) && !says_calendar_week(m.get(1).unwrap_or("")) {
        // "weeks 3-5 of FY25": fiscal weeks, as "week 3 of FY25" is one.
        if last > 53 {
            return Ok(None);
        }
        let Some(year) = fiscal_year_of_tail(tail, cfg)? else { return Ok(None) };
        let one = nth_unit(year.clone(), first, Grain::Week);
        return Ok(ends(one, nth_unit(year, last, Grain::Week)));
    }
    let of_year = week_of(tail, cfg, text)?;
    if !is_week_of(of_year.kind, last) {
        return Ok(None);
    }
    let one = Spec { index: Some(first), ..of_year.clone() };
    Ok(ends(one, Spec { index: Some(last), ..of_year }))
}

pattern! {
    WEEKS_IN_A_LIST (i) =
        r"({WEEK_WORD})s?({WEEK_NO}\d{{1,2}}\b(?:{LIST_JOIN}\d{{1,2}}\b)+)(.*)$"
}

/// Each week of "KW 10 and 12 of 2027", read as "KW 12 of 2027" is. REGRESSION: it was this year's
/// week 10, and all of 2027; "weeks 10 and 12" was nothing.
pub fn p_week_list(text: &str, cfg: &Config) -> Result<Option<Parts>> {
    let Some(m) = WEEKS_IN_A_LIST.at(text, 0) else { return Ok(None) };
    let (word, tail) = (m.get(1).unwrap_or(""), m.get(3).unwrap_or(""));
    let (at, end) = m.span(2).unwrap_or((0, 0));
    let mut parts = Parts::new();
    for n in ONE_OR_TWO_DIGITS.all(&text[at..end]) {
        let one = p_week_number(&format!("{word} {}{tail}", n.whole()), cfg)?;
        let Some(one) = one else { return Ok(None) };
        parts.push((one, if parts.is_empty() { 0 } else { at + n.start() }, at + n.end()));
    }
    if let Some(last) = parts.last_mut() {
        last.2 = end_of(text);
    }
    Ok(Some(parts))
}

pattern! { W_THEN_NUMBER = r"\s*W\s*(\d{{1,2}})\b(.*)$" }

/// "W42" with nothing to say it is a week.
///
/// Weak on purpose: an uppercase W and two digits is just as likely to be a part number, a room or a
/// bus route, so in balanced mode this needs a cue the way a bare month does. The text is lowered
/// before the rules see it, but the fragment here has the writer's capitals.
pub fn p_week_bare(text: &str, cfg: &Config) -> Read {
    let Some(m) = W_THEN_NUMBER.at(text, 0) else { return Ok(None) };
    let week = m.get(1).and_then(number).unwrap_or(0);
    let of_year = week_of(m.get(2).unwrap_or(""), cfg, text)?;
    Ok(is_week_of(of_year.kind, week).then_some(Spec { index: Some(week), ..of_year }))
}

pattern! { DIRECTION_BUSINESS (i) = r"\s*({DIRWORD})\s+(?:({NUM})\s+)?{BUSINESS_DAYS}\b" }

fn business_days(kind: Kind, count: i64, direction: i64) -> Spec {
    let (count, unit) = (Some(count), Some(Grain::Day));
    Spec { count, unit, direction, business: true, ..spec(kind) }
}

/// "last 10 business days", "next business day".
pub fn p_business_relative(text: &str, _: &Config) -> Read {
    let Some(m) = DIRECTION_BUSINESS.at(text, 0) else { return Ok(None) };
    let direction = direction_of(m.get(1).unwrap_or(""));
    let count = m.get(2).map_or(Some(1), word_to_int);
    Ok(count.map(|n| business_days(Kind::Relative, n, direction)))
}

pattern! { IN_BUSINESS_DAYS (i) = r"\s*in\s+({NUM})\s+{BUSINESS_DAYS}\b" }
pattern! {
    BUSINESS_DAYS_AGO (i) =
        r"\s*({NUM})\s+{BUSINESS_DAYS}\s+(from\s+(?:now|today)|{AGO_WORDS})\b"
}

/// "5 business days ago", "3 working days from now", "in 2 business days".
pub fn p_business_ago(text: &str, _: &Config) -> Read {
    let found = IN_BUSINESS_DAYS.at(text, 0).or_else(|| BUSINESS_DAYS_AGO.at(text, 0));
    let Some(m) = found else { return Ok(None) };
    let way = m.get(2).map(str::to_lowercase);
    let ahead = way.is_none_or(|w| w.starts_with("from") || AGO_FUTURE.contains(&w.as_str()));
    let count = m.get(1).and_then(word_to_int);
    Ok(count.map(|n| business_days(Kind::Ago, n, if ahead { 1 } else { -1 })))
}

/// "last 3 hours", "in 30 minutes", "2 hours ago" -- read only to say why not.
///
/// The library answers in whole days, so a period of hours is not resolved. It used to vanish
/// without a word, which looks exactly like text that holds no date; reading it to decline gives the
/// caller the reason instead.
pub fn p_sub_day(_: &str, _: &Config) -> Read {
    Err(Error::value(
        "shorter than a day: date-wrangler answers in whole days, not hours, minutes or seconds, so \
         this is not resolved",
    ))
}
