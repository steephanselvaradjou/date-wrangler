#![allow(unused_imports)] // until the readers are here
use crate::rules::parts::{BASIS_WORD, COUNTS_NOTHING, CY_WORD, DIRWORD, FY_WORD, LISTED_ALONE, MARKED_YEAR, MONTH, NUM, REL_YEAR, SEP, TAX_YEAR, UNIT, WEEKDAY_ALT, YEAR_NOT_A_COUNT, YEAR_SUFFIX};
use crate::rules::periods::{DASHED_YEAR};
use crate::vocab::{BUSINESS_DAY_WORD as BIZ_WORD};
use crate::rules::parts::BARE_YEAR;
use crate::text::Text;
use crate::text::{any_of, joined, pattern, text};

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
