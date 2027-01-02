//! The rules: a pattern each, and what reads what it found.

pub mod counted;
pub mod dates;
pub mod idioms;
pub mod parts;
pub mod periods;
pub mod relative;

use crate::rules::counted::{COUNTED_IN, EDGE_BIZ, EDGE_DIR, FISCAL_WEEK_WORD, FY_M, FY_MONTHS, FY_MONTH_LIST, FY_WEEKS, FY_WEEK_LIST, LIST_IN, MONTH_LIST, MONTH_RUN, MONTH_THEN_WEEKS, MONTH_WEEK_LIST, NO_BASIS_BEFORE, ONE_DAY, ONE_MONTH, QUANTITY, SUB_DAY, SUB_DAY_COUNT, THEN_A_COUNT, WEEKEND_WORD, WEEKS_LISTED, WEEKS_THEN_MONTH, WEEK_JOIN, WEEK_LIST, WEEK_NO, WEEK_RUN, WEEK_WORD, WEEK_YEAR_SUFFIX, YEAR_END_AFTER, YEAR_WEEK};
use crate::rules::dates::{MAY_THE_VERB, TD_BASIS, TD_CORE, TD_MONTH, TD_MONTH_TAIL, TD_MQTD, TD_NOT_A_DAY, TD_NOT_A_DAY_LED, TD_PAST, TD_TAIL, TD_TARGET, TD_UNTIL, TD_YTD, TO_DATE, TRAILING};
use crate::rules::idioms::{AGE_BOUND, BUT_ONE, DAYS_AGO, DAY_BEFORE_LAST, HALF_COMMA, HALF_LIST, LAST_DAYS, OLDER_THAN, SPAN_AGO, YEAR_THEN_LIST};
use crate::rules::parts::{AGO_WORDS, BARE_YEAR, BASIS_WORD, COUNT, CY_WORD, DIRWORD, FY_WORD, FY_YEAR, HWORD, MARKED_YEAR, MONTH, NOT_COUNTED_ON, NOT_HOW_MANY, NUM, ORD, QWORD, SEASON_OWNER, SEASON_WORD, SEP, TAX_YEAR, UNIT, WEEKDAY_ALT, YEAR, YEAR_RUN, YEAR_SUFFIX, YEAR_WORD};
use crate::rules::periods::{AY_WORD, BASIS_TAG, COMMAS_OF, ENDING_AT, H_FY, NOT_ENDING, NTH, NTH_OF, NTH_TARGET, OF, PART_ALT, PART_TARGET, QH, QUARTERS_OF, QUARTER_COMMAS, QUARTER_LIST};
use crate::rules::relative::{ANY_OF_DAY_WORDS, BACK_UNIT, END_UNIT, FROM_THE_END, NTH_STRICT, PART_OF_NAMED, QUARTER_OF_HALF, TOMORROW, UNITS_BACK, UNITS_BACK_END, YESTERDAY};
use crate::vocab::{ANY_OF_DECADE_WORDS, ANY_OF_WEEKDAY_NAMES, BUSINESS_DAYS as BIZ};
use crate::pattern::Pattern;
use crate::text::{joined, quoted, strip};
use crate::config::Config;
use crate::error::{Error, Result};
use crate::rules::parts::{Parts, Read, Reading};

/// A rule, whose place in the table is its priority.
pub struct Rule {
    pub name: &'static str,
    /// What finds it, and what reads the words found. None for those that `tokens.rs` reads.
    pub read: Option<(Pattern, Reader)>,
}

/// What reads the words that a rule found.
pub enum Reader {
    One(fn(&str, &Config) -> Read),
    Several(fn(&str, &Config) -> Result<Option<Parts>>),
    Either(fn(&str, &Config) -> Result<Option<Reading>>),
    /// A rule read only to say why it gives no answer.
    Decline(&'static str),
}

use Reader::{Decline, Either, One, Several};

impl Reader {
    pub fn read(&self, text: &str, cfg: &Config) -> Result<Option<Reading>> {
        match self {
            One(read) => Ok(read(text, cfg)?.map(Reading::One)),
            Several(read) => Ok(read(text, cfg)?.map(Reading::Several)),
            Either(read) => read(text, cfg),
            Decline(why) => Err(Error::value(why.replace("{text}", &quoted(strip(text))))),
        }
    }
}

macro_rules! rules {
    (@one $name:literal from tokens) => {
        Rule { name: $name, read: None }
    };
    (@one $name:literal => $($line:literal)+; $reader:expr) => {
        Rule {
            name: $name,
            read: Some((Pattern::new(|| [$(format!($line)),+].concat(), ""), $reader)),
        }
    };
    (@all [$($done:expr,)*]) => { [$($done),*] };
    (@all [$($done:expr,)*] $name:literal from tokens; $($rest:tt)*) => {
        rules!(@all [$($done,)* rules!(@one $name from tokens),] $($rest)*)
    };
    (@all [$($done:expr,)*] $name:literal => $($line:literal)+; $reader:expr; $($rest:tt)*) => {
        rules!(@all [$($done,)* rules!(@one $name => $($line)+; $reader),] $($rest)*)
    };
}

/// "day 3 of 2024", "day number 3", "day #3": a lookbehind each, of a fixed width.
static AFTER_DAY: crate::text::Text = crate::text::Text::new(|| {
    let leads = [
        r"day\s", r"days\s", r"day\s\s", r"day-", r"day:\s", r"day\s#", r"day\snumber\s",
        r"day\sno\s", r"day\sno\.\s", r"day\snum\s",
    ];
    joined(leads, "|", |lead| format!(r"(?<=\b{lead})"))
});
/// Not the number of a week or a month: "week 3 of the year".
static NOT_A_UNITS: crate::text::Text = crate::text::Text::new(|| {
    joined(["week", "weeks", "wk", "month", "months", "mth"], "", |w| format!("(?<!{w} )"))
});

// The table. Order is priority: specific before general.
#[rustfmt::skip]
pub static RULES: [Rule; 98] = rules! { @all []
    // No trailing \b: an ISO timestamp runs the date straight into the time with a "T",
    // and a word boundary between "5" and "T" does not exist -- so every ISO 8601 instant
    // in a log line was being skipped.
    "iso" =>
        r"\b\d{{4}}-\d{{1,2}}-\d{{1,2}}(?!\d)"
        ; One(dates::p_iso);
    // "the 2015-2016 season", "season 2015/16", "the 2015-16 academic year": a name, not
    // dates. A season runs over months of its own, so 2015 to 2016 overstates it by a year
    // and the calendar cannot say which months. REGRESSION: read as Jan 2015 to Dec 2016,
    // where the data held it as a label. Ahead of every rule that would take the years.
    // "the 2015-16 campaign" and "the 2015-16 term" as well, and "SY 2015-16" for a school
    // year. REGRESSION: each was two calendar years.
    // And a season's edges: "academic year start", "the school year end 2024", "2024
    // academic year end" -- the start of an academic year is no January. REGRESSION: they
    // were the calendar year's start or end.
    "season_label" =>
        r"\b(?:the\s+)?{YEAR_RUN}\s+{SEASON_OWNER}(?:{SEASON_WORD}|campaign|term)s?\b"
        r"|\b(?:{SEASON_WORD}|sy)\s+(?:of\s+)?{YEAR_RUN}\b"
        r"|\b(?:the\s+)?(?:{YEAR_RUN}\s+)?(?:academic|school)\s+year[-\s]+"
        r"(?:end|start|beginning|close)(?:\s+(?:of\s+)?{YEAR_RUN})?\b"
        ; Decline("{text} names a season, which runs over months of its own -- a sport's, a school's -- so it is read as a label, not as dates");
    "assessment_year" =>
        r"\b{AY_WORD}{SEP}'?\d{{2,4}}(?:[-/]'?\d{{2,4}})?(?![\d/])"
        ; One(periods::p_assessment_year);
    // "2023-24 financial year": the fiscal year written before its name.
    "fy_range_after" =>
        r"\b\d{{2,4}}\s*[-/]\s*'?\d{{2,4}}\s+(?:financial\s+year|fiscal\s+year|{TAX_YEAR})\b"
        ; One(dates::p_fy_range);
    // A month in numbers -- "2024-03", "03/2024", "03-2024" -- and not the start of a longer
    // date, nor a quarter or half: REGRESSION -- "2024-3Q" was March 2024 and "2024-1H"
    // January. Not with a dot: "2024.03" and "3.2024" are amounts as often as months.
    "numeric_month" =>
        r"\b(?:(?:19|20)\d{{2}}[-/](?:0?[1-9]|1[0-2])|(?:0?[1-9]|1[0-2])[-/](?:19|20)\d{{2}})"
        r"(?![\d/.-]|[qh](?![a-z]))"
        ; One(dates::p_numeric_month);
    // "2024-25" with nothing to say whether it is one fiscal year or two years: declined.
    // Not a year and then a day of the next date: REGRESSION -- in "15 of March, 2024-20
    // of April, 2024" the "2024-20" was refused as a split year, and the first year lost.
    "split_year" =>
        r"\b(?:19|20)\d{{2}}(?:[-/]\d{{2}}|/(?:19|20)\d{{2}})(?![\d/.-])"
        r"(?!(?:st|nd|rd|th)?[\s,]*(?:of\s+)?{MONTH}\b)"
        ; Either(dates::p_split_year);
    // Days, months and years written with month names are read from tokens -- see
    // tokens.py -- and these entries hold their places in the order. "15-Mar-2024",
    // "15MAR2024", "13june2018".
    "dashed_day" from tokens;
    // A fiscal year and then a month inside it, ahead of fy_range and year, which would
    // each take the year and leave the month behind: "FY25 June", "FY2024-25 March".
    "fy_month" from tokens;
    // Not when a month follows: in "FY24 - 15 March 2024" the 15 is a day. Not when a
    // quarter does: "FY2024-25 Q3" is a quarter of that year, for labelled_period. Nor
    // numbered weeks or months the counted rules take with it -- "FY2024-25 week 3",
    // "FY2024-25 M3" -- and only those: "FY2024-25 week 3 of Q2" keeps its year here.
    // REGRESSION: any number after "week" turned this rule away, and that one was FY2024
    // with "-25" left over.
    "fy_range" =>
        r"\b{FY_WORD}\s*'?\d{{2,4}}\s*[-/]\s*'?\d{{2,4}}\b(?![\s,]+{MONTH}\b)"
        r"(?!\s*(?:-\s*)?{QH}(?!\w))(?!{FY_WEEKS}|{FY_MONTHS}|{FY_M}|{YEAR_END_AFTER})"
        ; One(dates::p_fy_range);
    // "9M 2024", "9M FY24": the first months of a year, as results are reported.
    "months_of_year" =>
        r"\b(?:1[0-2]|[1-9])\s*m\s*(?:{MARKED_YEAR}|(?:19|20)\d{{2}}\b|'?\d{{2}}(?!\d))(?!\w)"
        ; One(relative::p_months_of_year);
    // "2025 Q2 and 3": ahead of the rule that takes "2025 Q2" and leaves the 3.
    "year_then_list" =>
        r"\b(?:{YEAR_THEN_LIST})"
        ; Several(idioms::p_year_then_list);
    // Ahead of the year, quarter and half rules, which start at the same place and would
    // each take one piece: "FY24" out of "FY24 Q3", "2024" out of "2024-Q3", "Q3" out of
    // "Q3'24". (?!\w) rather than \b, because "Q3'24" ends on a digit after a quote.
    "labelled_period" =>
        r"\b(?:{BASIS_TAG}\s+{QH}{YEAR_SUFFIX}"
        r"|{QH}\s+(?:fiscal|financial|calendar)\b"
        r"|{QH}\s+(?:fy|cy)\b(?!\s*(?:-\s*)?'?\d)"
        r"|{QH}['/-]\d{{2}}(?:\d{{2}})?(?!\d)"
        // Not when the quarter has a year of its own: "FY24 - Q3" is a label, "2023 - H2
        // 2024" a range from 2023 to H2 2024.
        r"|(?:19|20)\d{{2}}\s*(?:-\s*)?{QH}(?!\s*'?\d)"
        r"|(?:{FY_WORD}|{CY_WORD})[\s-]*'?\d{{2,4}}(?:[-/]'?\d{{2,4}})?\s*(?:-\s*)?{QH}(?!\s*'?\d)"
        r"|(?:[1-4]\s*q|[12]\s*h)\s*'?\d{{2,4}})(?!\w)"
        ; One(periods::p_labelled_period);
    // One separator throughout, and a year of two or four digits: "15/03/2024",
    // "13.06.18", "01-04-2018". Mixed or odd shapes -- "4.5/5", "1.5.3" -- are ratings
    // and version numbers, not dates.
    "numeric" =>
        r"\b(?:\d{{4}}/\d{{1,2}}/\d{{1,2}}|\d{{4}}\.\d{{1,2}}\.\d{{1,2}}"
        r"|\d{{1,2}}/\d{{1,2}}/(?:\d{{4}}|\d{{2}})|\d{{1,2}}\.\d{{1,2}}\.(?:\d{{4}}|\d{{2}})"
        r"|\d{{1,2}}-\d{{1,2}}-(?:\d{{4}}|\d{{2}}))\b"
        ; One(dates::p_numeric);
    "ytd_period" =>
        r"\b(?:(?:{TD_PAST}\s+)?(?:{TD_BASIS}[\s-]*)?{TD_YTD}\s+"
        r"(?:{TD_UNTIL}\s+{TD_MONTH}\b{TD_NOT_A_DAY_LED}|{TD_MONTH}\b{TD_NOT_A_DAY})"
        // "March MTD 2024", "March YTD last year". REGRESSION: the year was dropped.
        r"|{MONTH}\s+(?:{TD_YTD}|{TD_MQTD}){TD_MONTH_TAIL}"
        r"|{TD_MONTH}\s+(?:{TD_YTD}|{TD_MQTD}))\b"
        ; One(dates::p_to_date);
    "to_date" =>
        r"\b(?:{TD_PAST}\s+)?{TD_CORE}{TD_TAIL}?\b"
        ; One(dates::p_to_date);
    "year_ytd" =>
        r"\b(?:(?:19|20)\d{{2}}|{MARKED_YEAR})(?:\s+|-)(?:{TD_YTD}"
        // Only with its end: "2024 MTD" alone names no month.
        r"|{TD_MQTD}(?=[^\S\r\n]+(?:(?:to|{TD_UNTIL})\s+)?"
        // Nor before the verb "may", or a month with a year of its own.
        r"(?:(?:0?[1-9]|[12]\d|3[01])(?:st|nd|rd|th)?\s+|(?!{MAY_THE_VERB})){MONTH}\b"
        r"(?!(?:\s+\d{{1,2}}(?:st|nd|rd|th)?)?\s*(?:,\s*)?\d{{4}})))\b"
        ; One(dates::p_to_date);
    // After to_date, so "year to date" and "last year to date" keep their YTD reading, and
    // ahead of every plain period rule, which would otherwise claim "this year" or "Q3"
    // from the same position and leave "to date" behind.
    "period_to_date" =>
        r"\b{TD_TARGET}{TO_DATE}\b"
        ; One(periods::p_period_to_date);
    "period_ending" =>
        r"\b(?:(?:(?:the\s+)?(?:{NUM}\s+)?(?:half[\s-]?years?|{FY_WORD}|{CY_WORD}|{UNIT})"
        r"(?:\s+period)?(?:\s+|-)(?:end(?:ing|ed|s)?|close|to)|w/e|w\.e\.|q/?e|y/?e|f\.?y\.?e\.?"
        r"|(?:the\s+)?\d{{1,2}}\s*m\s+(?:to|ended|ending))\s+{ENDING_AT}"
        r"|(?:(?:19|20)\d{{2}}|{FY_YEAR}){YEAR_END_AFTER}"
        r"|f\.?y\.?e\.?\s*[:-]\s*(?:(?:19|20)\d{{2}}|'\d{{2}})(?![\d/.-])"
        // A fiscal year's end, then its year after a comma or "of": "fiscal year end, 2024",
        // "fiscal year end of 2024", "FYE in 2024", "FYE of FY24". REGRESSION: these were the
        // calendar year's end, or this fiscal year's, beside the year.
        r"|(?:f\.?y\.?e\.?|(?:the\s+)?{FY_WORD}[\s-]*(?:end(?:ing|ed|s)?|close))"
        r"(?:\s*,\s*|\s+(?:of|in|for)\s+(?:the\s+)?)(?:(?:19|20)\d{{2}}(?![\d/.-])|{FY_YEAR})"
        // Two digits after a fiscal year's end are its year -- unless a unit or a measure
        // follows them: "FYE 12 months", "FYE 90 days", "fiscal year end 24 hours later".
        r"|(?:f\.?y\.?e\.?|(?:the\s+)?{FY_WORD}[\s-]*end(?:ing|ed|s)?)\s+\d{{2}}(?![\d/.-])"
        r"(?!{QUANTITY}))\b"
        ; One(dates::p_period_ending);
    "trailing_months" =>
        r"\b{TRAILING}\b"
        ; One(dates::p_trailing_months);
    // Before "half" and "quarter": "first half of March" opens with something the half
    // rule will happily claim as fiscal H1, throwing the month away.
    // Hours, minutes and seconds: matched only to be declined with a reason.
    "sub_day" =>
        r"\b(?:(?:within|in|over|during)\s+)?(?:the\s+)?"
        r"{DIRWORD}\s+(?:{SUB_DAY_COUNT}\s+)?{SUB_DAY}\b"
        r"|\b{SUB_DAY_COUNT}\s+{SUB_DAY}\s+(?:ago|from\s+now|later|earlier|back)\b"
        r"|\b(?:in|within)\s+{SUB_DAY_COUNT}\s+{SUB_DAY}\b"
        ; One(counted::p_sub_day);
    // The period that holds a date: ahead of period_edge, which reads "week beginning" as
    // the start of this week, and week_number, which starts at the same "week". A week or
    // month holds a day; a quarter, half or year may hold a month too.
    "within" =>
        r"\b(?:the\s+)?(?:(?:week|wk|month|mth)\s+of\s+(?:the\s+)?{ONE_DAY}"
        r"|(?:quarter|half|year)\s+of\s+(?:the\s+)?(?:{ONE_DAY}|{ONE_MONTH})"
        r"|(?:(?:week|wk)\s+(?:commencing|beginning|starting)|w/c|w\.c\.?|wc)\s+(?:the\s+)?"
        r"(?:{WEEKDAY_ALT},?\s+)?{ONE_DAY})\b"
        ; One(relative::p_within);
    // Before "part_of": "month end" is an edge of the current period, and part_of would
    // read the bare unit as the whole of it. The forms that say a basis -- "fiscal year
    // end", "FYE", "CY end" -- take nothing that follows them as a year or a date: those are
    // period_ending's ("fiscal quarter end June 2024"), and part_of's ("CY end 2024"), as
    // they were before the basis was read here. REGRESSION: they were all this year's end.
    // A year's start may take its year: "year start 2024", "fiscal year start FY24".
    "period_edge" =>
        r"\b(?:e\.?o\.?[mqyw]"
        r"|(?:the\s+)?(?:{BASIS_WORD}[\s-]+)?(?:year|yr|{FY_WORD}|{CY_WORD})"
        r"[-\s](?:start|beginning)\s+(?:of\s+)?{YEAR}(?![-/.]\d)"
        r"|(?:19|20)\d{{2}}\s+(?:the\s+)?(?:{BASIS_WORD}[\s-]+)?(?:year|yr|{FY_WORD}|{CY_WORD})"
        r"[-\s](?:start|beginning)"
        // A direction word before the edge is its: "last FYE" is the end of last fiscal year,
        // and "this month end" of this month. Nothing that follows as a year or a date --
        // "FYE-2024", "FYE: 2024", "FYE of FY24", "FYE in 2024" -- is left behind.
        // REGRESSION: "since last FYE" was this fiscal year's end, in the future, and "FYE of
        // FY24" this fiscal year's end beside FY24.
        r"|{EDGE_DIR}(?:f\.?y\.?e\.?|(?:the\s+)?(?:{BASIS_WORD}[\s-]+{UNIT}|{FY_WORD}"
        r"|{CY_WORD})[-\s](?:end|start|beginning|close))"
        // A number that is a quantity is not its year: "fiscal year end 24 hours later".
        r"(?![\s,:-]*(?:(?:of|in|for)\s+)?(?:'?\d(?!\d*{QUANTITY})|{MONTH}\b|[fc]\.?y))"
        r"|{EDGE_DIR}(?:the\s+)?{NO_BASIS_BEFORE}{UNIT}[-\s](?:end|start|beginning|close))\b"
        ; One(relative::p_period_edge);
    "part_of" =>
        r"\b(?:the\s+)?(?:{PART_ALT}){OF}{PART_TARGET}\b"
        ; One(periods::p_part_of);
    // Ahead of weekend, relative and weekday_rel, which take "last month" and "the weekend"
    // and leave the rest.
    "but_one" =>
        r"\b{BUT_ONE}"
        ; One(idioms::p_but_one);
    "day_before_last" =>
        r"\b(?:the\s+)?{DAY_BEFORE_LAST}"
        ; One(idioms::p_day_before_last);
    "days_ago" =>
        r"\b{DAYS_AGO}\b"
        ; One(idioms::p_days_ago);
    "last_days" =>
        r"\b{LAST_DAYS}"
        ; One(idioms::p_last_days);
    // "the last weekend of March" is not last weekend.
    "nth_weekend" =>
        r"\b(?:the\s+)?{NTH_STRICT}\s+{WEEKEND_WORD}{NTH_OF}{NTH_TARGET}\b{NOT_ENDING}"
        ; One(counted::p_nth_weekend);
    "weekend" =>
        r"\b(?:(?:this|{DIRWORD})\s+)?(?:weekend|wknd)\b"
        ; One(relative::p_weekend);
    // Ahead of the rules that take a count alone, and would drop the first of the two.
    "span_ago" =>
        r"\b{SPAN_AGO}\b"
        ; Several(idioms::p_span_ago);
    "in_future" =>
        // Not a year with "year" after it, which no one counts in: in "in 2024 year end",
        // 2024 is the year. REGRESSION: it was 2,024 years from now, the year 4050.
        r"\b(?:(?:in|after|within)\s+(?!(?:19|20|21)\d{{2}}\s+(?:year|yr)\b(?!s)){COUNT}"
        r"\s+{UNIT}|{COUNT}\s+{UNIT}\s+from\s+now)\b"
        ; One(relative::p_in_future);
    "same_period" =>
        r"\b(?:the\s+)?(?:same\s+(?:{BASIS_WORD}\s+)?(?:{UNIT}|period)\s+(?:of\s+)?"
        r"(?:(?:the\s+)?{DIRWORD}\s+(?:(?:{BASIS_WORD}\s+)?year|f\.?y)"
        r"|a\s+year\s+ago|ly|py)|this\s+time\s+{DIRWORD}\s+year)\b"
        ; One(relative::p_same_period);
    "rolling" =>
        r"\b(?:the\s+)?(?:rolling|moving|sliding)\s+{NUM}\s+{UNIT}\b"
        ; One(relative::p_rolling);
    // Before "fiscal_month" and "day_month_year", both of which open with a number.
    // Before "iso", whose \d{4}-\d{1,2} opening would otherwise claim "2026-W42" as far
    // as the dash and leave "W42" behind. The week date first, or "2024-W11-5" is the week.
    "iso_week_day" =>
        r"\b(?:19|20)\d{{2}}-?w\d{{2}}-?[1-7]\b"
        ; One(dates::p_iso_week_day);
    "iso_week_compact" =>
        r"\b{YEAR_WEEK}"
        ; One(counted::p_iso_week_compact);
    // Ahead of week_number, which would take "week 11" and leave "-12".
    // Before week_span and week_number, which would take "week 3" and leave "fiscal"; and
    // before "year", which would take "FY25" and leave "week 3".
    // Weeks counted into a period -- "fiscal week 3", "FY25 weeks 3-5", "week 3 of FY25",
    // "week 3 of January" -- before week_span and week_number, which would take "week 3"
    // and leave "fiscal" or "of January", and before "year", which would take "FY25". The
    // fiscal-year-first form takes nothing after it: "FY24 week 3 of Q2" is not FY24's.
    "week_counted" =>
        r"\b(?:(?:the\s+)?{FISCAL_WEEK_WORD}{WEEK_LIST}{LIST_IN}{NTH_TARGET}\b{NOT_ENDING}"
        r"|(?:the\s+)?{FISCAL_WEEK_WORD}{WEEK_RUN}"
        r"(?:{COUNTED_IN}{NTH_TARGET}\b{NOT_ENDING}|{WEEK_YEAR_SUFFIX})"
        "|{FY_YEAR}(?:{FY_WEEK_LIST}|{FY_WEEKS})"
        r"|(?:week|wk){MONTH_WEEK_LIST}\s+of\s+{MONTH}{YEAR_SUFFIX}\b{NOT_ENDING}"
        // "week 3 to fiscal week 5": a run of fiscal weeks, the fiscal word at its end.
        r"|(?:week|wk){WEEK_NO}\d{{1,2}}\b{WEEK_JOIN}{FISCAL_WEEK_WORD}{WEEK_NO}\d{{1,2}}\b"
        r"(?:{COUNTED_IN}{NTH_TARGET}\b{NOT_ENDING}|{WEEK_YEAR_SUFFIX})"
        // "week 3 of January", "weeks 3 and 4 FY25". Not a calendar week, an ISO week.
        "|(?:week|wk){WEEK_LIST}"
        r"(?:{LIST_IN}{NTH_TARGET}\b{NOT_ENDING}|\s+{MARKED_YEAR}(?![-/.]\d))"
        "|(?:week|wk){WEEK_RUN}"
        r"(?:{COUNTED_IN}{NTH_TARGET}\b{NOT_ENDING}|\s+{MARKED_YEAR}(?![-/.]\d)))\b"
        ; Either(counted::p_week_counted);
    // "March 2027, week 2" and "week 2, March 2027": the month's, before "month_year" and
    // week_number take one each.
    "month_then_weeks" =>
        r"\b{MONTH_THEN_WEEKS}"
        ; Either(counted::p_month_then_weeks);
    "weeks_then_month" =>
        r"\b{WEEKS_THEN_MONTH}"
        ; Either(counted::p_week_counted);
    // "KW 10 and 12 of 2027", "weeks 10 and 12": before week_number, which takes the first.
    "week_list" =>
        r"\b{WEEKS_LISTED}"
        ; Several(counted::p_week_list);
    "week_span" =>
        r"\b{WEEK_WORD}(?:s{WEEK_NO}\d{{1,2}}|{WEEK_NO}\d{{1,2}}(?!{THEN_A_COUNT}))"
        r"{WEEK_JOIN}\d{{1,2}}\b{WEEK_YEAR_SUFFIX}"
        ; Several(counted::p_week_span);
    "week_number" =>
        r"\b{WEEK_WORD}{WEEK_NO}\d{{1,2}}\b{WEEK_YEAR_SUFFIX}"
        ; One(counted::p_week_number);
    // Days running inside one month -- "1-15 March", "March 1-15", "between 1 and 15 March"
    // -- and days sharing one, listed: "1st and 15th March", "March 1, 5 and 9". Read from
    // tokens, so the month and the year are read as a single day's are. Ahead of the rules
    // that would take one day out of them from the same place.
    "day_span" from tokens;
    "day_list" from tokens;
    // Both must precede "relative" and the weekday rules, which otherwise claim the
    // opening words from the same position and win the alternation: "last day" scans as
    // "last 1 day" and "last Friday" as the weekday on its own.
    // Ahead of all of them: "the second last Monday of June" is not its last Monday.
    "from_the_end" =>
        r"\b(?:the\s+)?{FROM_THE_END}\s+(?:{END_UNIT}){NTH_OF}{NTH_TARGET}\b{NOT_ENDING}"
        ; One(relative::p_from_the_end);
    "edge_day" =>
        r"\b(?:the\s+)?(?:first|1st|last|final)\s+(?:{EDGE_BIZ})?(?:day|date){NTH_OF}"
        r"{NTH_TARGET}\b"
        ; One(counted::p_edge_day);
    // After edge_day, so "the last business day of the month" is a day inside the month
    // and not the window of one business day before today.
    "business_relative" =>
        r"\b{DIRWORD}\s+(?:{NUM}\s+)?{BIZ}\b"
        ; One(counted::p_business_relative);
    "business_ago" =>
        r"\b(?:in\s+{NUM}\s+{BIZ}|{NUM}\s+{BIZ}\s+(?:from\s+(?:now|today)|{AGO_WORDS}))\b"
        ; One(counted::p_business_ago);
    "nth_weekday" =>
        // "Mondays" too, for a list of them: "the 2nd and 3rd Mondays of March".
        // But "3 Mondays in June" is how many. REGRESSION: it was the third.
        r"\b(?:the\s+)?(?!\d+\s+(?:{WEEKDAY_ALT})s\b){NTH}\s+(?:{WEEKDAY_ALT})s?\.?"
        r"{NTH_OF}{NTH_TARGET}\b"
        ; One(counted::p_nth_weekday);
    // After edge_day, which keeps "the last day of", and ahead of relative, fiscal_month
    // and month -- "the last week of March" otherwise scans as "last week" and a stray
    // March, and "the third month of the quarter" as the third month of the fiscal year.
    // Quarters only as "last"/"final": an ordinal quarter belongs to the quarter rule, and
    // claiming it here as well left "the first quarter of 2024" matched by this rule and
    // resolved by none.
    // "month 3 of FY24": ahead of nth_of, which would read "3 of FY24" as a day, and of
    // "year", which would take "FY24" from "FY24 month 3". It needs a fiscal word or a
    // period after it: "month 3" alone says nothing about which year's month.
    "month_counted" =>
        r"\b(?:(?:the\s+)?(?:fiscal|financial|tax)\s+(?:month|mth){MONTH_LIST}"
        r"{LIST_IN}{NTH_TARGET}\b{NOT_ENDING}"
        r"|(?:the\s+)?(?:fiscal|financial|tax)\s+(?:month|mth){MONTH_RUN}"
        r"(?:{COUNTED_IN}{NTH_TARGET}\b{NOT_ENDING}|{YEAR_SUFFIX})"
        "|{FY_YEAR}(?:{FY_MONTH_LIST}|{FY_MONTHS}|{FY_M})"
        // A year after a plain "month 3" only when it is marked as one: "month 3 FY24".
        // REGRESSION: any four digits were, and "In month 3, 2000 customers churned" was
        // March 2000.
        r"|(?:the\s+)?(?:month|mth){MONTH_LIST}"
        r"(?:{LIST_IN}{NTH_TARGET}\b{NOT_ENDING}|\s+{MARKED_YEAR}(?![-/.]\d))"
        r"|(?:the\s+)?(?:month|mth){MONTH_RUN}"
        r"(?:{COUNTED_IN}{NTH_TARGET}\b{NOT_ENDING}|(?:\s*,)?\s+{MARKED_YEAR}(?![-/.]\d)))\b"
        ; Either(counted::p_month_counted);
    "quarter_of_half" =>
        "{QUARTER_OF_HALF}"
        ; One(relative::p_quarter_of_half);
    "sub_period" =>
        r"\b(?:the\s+)?(?:{NTH_STRICT}\s+(?:{NUM}\s+)?"
        "(?:days?|weeks?|wks?|fortnights?|months?|mths?|mnths?|mos?)"
        r"|(?:first|1st|last|final)\s+{NUM}\s+(?:quarters|qtrs)"
        r"|(?:last|final)\s+(?:quarter|qtr)){NTH_OF}{NTH_TARGET}\b{NOT_ENDING}"
        ; One(relative::p_sub_period);
    "part_of_named" =>
        "{PART_OF_NAMED}"
        ; One(relative::p_part_of_named);
    "final_quarter" =>
        r"\bthe\s+final\s+(?:quarter|qtr)\b(?!\s+(?:of|in)\b)"
        ; One(relative::p_final_quarter);
    // Not a week's or a month's number: "month 3 of FY24" is never its 3rd day.
    "nth_of" =>
        r"\b"
        "{NOT_A_UNITS}"
        // Nor a plain number of a year, "3 of FY25", unless "day" is before it. REGRESSION: "In
        // Q2, 3 of 2024" had the 3rd of January in it.
        r"(?:{AFTER_DAY}|(?!\d{{1,2}}\s+of\s+(?:the\s+)?"
        r"(?:{YEAR_WORD}{SEP}'?\d|(?:19|20)\d{{2}}\b)))"
        r"(?:the\s+)?{ORD}\s+of\s+{PART_TARGET}\b"
        ; One(relative::p_nth_of);
    // "15 March 2024", "01may 2018", "15 Mar 24"; "Mar 15 14:30:00" (syslog); "March 15
    // 2024", "March the 15th"; "2024 March 15"; "January first, 2024". After the rules that
    // take a day out of something larger: "1-15 March", "15th of March", "first Monday of".
    "day_month_year" from tokens;
    "syslog" from tokens;
    "month_day_year" from tokens;
    "year_month_day" from tokens;
    "month_ordinal_word" from tokens;
    // Before "fiscal_month": both open with a bare number, and "3 months ago" would
    // otherwise read as "the 3rd month".
    "older_than" =>
        r"\b{OLDER_THAN}\b"
        ; One(idioms::p_older_than);
    "age_bound" =>
        r"\b{AGE_BOUND}\b"
        ; One(idioms::p_age_bound);
    "ago" =>
        r"\b{COUNT}\s+{UNIT}\s+(?:{AGO_WORDS})\b"
        ; One(periods::p_ago);
    // Singular "month" only: an ordinal position is "the third month", never "months".
    "fiscal_month" =>
        r"\b(?:the\s+)?{ORD}\s+month\b{NOT_COUNTED_ON}{YEAR_SUFFIX}"
        ; One(periods::p_fiscal_month);
    "relative_fy" =>
        r"\b{DIRWORD}\s+(?:{NUM}\s+)?(?:{FY_WORD}|{CY_WORD})\b"
        ; One(periods::p_relative_fy);
    "relative" =>
        r"\b{DIRWORD}\s+(?:{COUNT}\s+)?(?:{BASIS_WORD}\s+)?{UNIT}\b"
        ; One(periods::p_relative);
    "this_period" =>
        r"\b(?:this|current|present)\s+(?:(?:{BASIS_WORD}\s+)?{UNIT}|{FY_WORD}|{CY_WORD})\b"
        ; One(periods::p_this);
    // "till date", "as on date": today, as statements are asked for. Before day_keyword.
    "till_now" =>
        r"\b(?:(?:up\s*)?(?:till|until)\s+(?:the\s+present|date|dated|dt|now|present)"
        r"|upto\s+(?:date|dated|dt|now)|up\s+to\s+now"
        r"|as\s+(?:on|of|at)\s+(?:date|dated|dt)|as\s+(?:of|at)\s+now)\b"
        ; One(relative::p_till_now);
    // "to present", "to now", "-present", "to date": today, but only as the end of the date
    // before it -- "we want to present the results" is not one.
    "to_now" =>
        r"\b(?:to|through|thru)\s+(?:the\s+)?(?:present|now)\b"
        r"(?!\s+(?:the|a|an|our|your|their|this|that|these|those|it|them|you|we|us)\b)"
        // "up to date" only here, as the end of a date: on its own it is an adjective.
        r"|\bto(?:\s+|\s*-\s*)date\b|\bup\s+to\s+date\b|\bto\s+this\s+day\b"
        r"|\b(?:(?<=-)|(?<=-\s))(?:present|now|date)\b"
        ; One(relative::p_till_now);
    "day_keyword" =>
        r"\b(?:(?:the\s+)?day\s+(?:before\s+{YESTERDAY}|after\s+{TOMORROW})"
        r"|{ANY_OF_DAY_WORDS})\b"
        ; One(relative::p_day_keyword);
    "units_back" =>
        r"\b{UNITS_BACK}\s+{BACK_UNIT}\b{UNITS_BACK_END}"
        ; One(relative::p_units_back);
    "unit_before_last" =>
        r"\b(?:the\s+)?{UNIT}\s+(?:before\s+last|after\s+next)\b"
        ; One(relative::p_unit_before_last);
    // After day_keyword, which keeps "the day before yesterday" whole.
    "unit_before" =>
        r"\b(?:the\s+)?(?:day|week|fortnight|month|quarter|half|year)\s+(?:before|after)\b"
        r"(?!\s+(?:last|next|yesterday|tomorrow)\b)"
        ; One(relative::p_unit_before);
    "part_of_day" =>
        r"\b(?:this\s+(?:morning|afternoon|evening)|tonight)\b"
        ; One(relative::p_part_of_day);
    // Read only to say why there is no answer.
    // "the past few weeks", "in recent months", "a few weeks from now" as well: no answer
    // either way, but now a reason.
    "vague" =>
        r"\b(?:recently|lately|the\s+other\s+day|some\s*time\s+(?:ago|back)"
        r"|a\s+(?:little\s+)?while\s+(?:ago|back)|(?:not\s+)?long\s+ago|ages\s+ago"
        r"|a\s+long\s+time\s+ago"
        r"|(?:a\s+)?(?:few|several|some|many|number\s+of)\s+(?:days?|weeks?|months?|years?)"
        r"\s+(?:ago|back|from\s+now)"
        r"|(?:in\s+)?recent\s+(?:days|weeks|months|years)"
        r"|(?:(?:over|in|during)\s+)?(?:the\s+)?(?:past|last|previous|next|coming)"
        r"\s+(?:few|several|many)\s+(?:days|weeks|months|quarters|years)"
        r"|in\s+(?:a\s+)?(?:few|several)\s+(?:days|weeks|months|years))\b"
        ; Decline("{text} is too vague to answer: it names no period");
    // "every first Monday of the month" as well. REGRESSION: it was this month's first
    // Monday.
    "recurrence" =>
        r"\b(?:every\s+(?:other\s+)?(?:(?:{NTH}\s+)?{WEEKDAY_ALT}|day|week|fortnight|month"
        r"|quarter|year|weekday|weekend|{NUM}\s+{UNIT})"
        r"|(?:every|each)\s+{FROM_THE_END}\s+(?:{END_UNIT}))\b"
        ; Decline("{text} recurs; it is not one period, so it is not resolved");
    // "the summer months of 2024" and "summer-2024" as well. REGRESSION: the first was the
    // whole of 2024.
    "season" =>
        r"\b(?:(?:last|this|next|past|coming|the)\s+)?(?:spring|summer|autumn|fall|winter)"
        r"(?:\s+months)?(?:\s+(?:of\s+)?|-)(?:(?:19|20)\d{{2}}(?:\s*/\s*\d{{2,4}})?|'\d{{2}})\b"
        r"|\b(?:last|this|next|past|coming)\s+(?:spring|summer|autumn|fall|winter)\b"
        ; Decline("{text}: seasons fall in different months north and south of the equator, so this is not resolved; name the months");
    // Before weekday_rel and weekday, which take the weekday and leave the week behind.
    "weekday_of_week" =>
        r"\b{WEEKDAY_ALT}(?:\s*(?:-|to|through|thru|till|until)\s*{WEEKDAY_ALT})?"
        r"\s+(?:of\s+)?(?:the\s+)?(?:last|previous|prior|this|next|following|coming)\s+week\b"
        ; One(dates::p_weekday_of_week);
    "weekday_rel" =>
        r"\b(?:{DIRWORD}|this)\s+{ANY_OF_WEEKDAY_NAMES}\b"
        ; One(dates::p_weekday);
    "quarter_list" =>
        r"\b(?:{QUARTER_LIST}{QUARTERS_OF}|{QUARTER_COMMAS}{COMMAS_OF})\b"
        ; Several(periods::p_quarter_list);
    "half_list" =>
        r"\b(?:{HALF_LIST}{QUARTERS_OF}|{HALF_COMMA}{COMMAS_OF})\b"
        ; Several(idioms::p_half_list);
    "quarter" =>
        // "Q1-end 2024" is Q1 2024, as "year-end 2024" is the year. REGRESSION: it was a
        // span from Q1 to the end of 2024.
        r"\b(?:{QWORD}\s*[1-4](?!\d)|{NOT_HOW_MANY}{ORD}\s*{QWORD}{NOT_COUNTED_ON})(?:-end\b)?"
        r"{YEAR_SUFFIX}\b"
        ; One(periods::p_quarter);
    "half" =>
        // "1HFY24": the FY may touch the H, as it may the Q of "3QFY24".
        r"\b(?:h\s*[12](?!\d)|half\s*[12](?!\d)|[12]\s*h(?:\b|{H_FY})|{NOT_HOW_MANY}{ORD}\s+{HWORD})"
        r"{YEAR_SUFFIX}\b"
        ; One(periods::p_half);
    // Read only to say why there is no answer.
    "how_many_quarters" =>
        r"\b\d{{1,2}}\s*(?:quarters|qtrs|halves)\b{NOT_COUNTED_ON}"
        ; Decline("{text} is how many, not which; for one of them write 'Q3' or 'H2'");
    "dashed_month_day" from tokens;
    "dashed_month" from tokens;
    "decade" =>
        r"\b(?:the\s+)?(?:(?:1[89]|20)\d0'?s|{ANY_OF_DECADE_WORDS})\b|\bthe\s+'?\d0s\b"
        ; One(dates::p_decade);
    // "the March quarter 2024": the quarter that ends in March. Ahead of the month rules.
    "month_quarter" =>
        r"\b(?:the\s+)?{MONTH}\s+(?:quarter|qtr)\b{YEAR_SUFFIX}"
        ; One(relative::p_month_quarter);
    "cob" =>
        r"\b(?:eod|cob|eob)(?:\s+(?:on\s+)?"
        "{ANY_OF_WEEKDAY_NAMES}"
        r")?\b"
        ; One(dates::p_close_of_business);
    // "March 2024", "June, 2013", "March of the year 2013", "Mar'24", "June' 2018", "June FY
    // 2024-25", "Jun-FY25", "March last year" -- where "June - FY25", spaced, is a range.
    // REGRESSION: a rule that took "Jun FY25 - 15" as one fiscal year failed on it and lost
    // both ends.
    "month_year" from tokens;
    // "last March", "this March", "next March": the nearest one, as "last Monday" is.
    "month_nearest" =>
        r"\b(?:last|this|next|previous|coming)\s+{MONTH}\b(?!\s*(?:\d|'))"
        ; One(periods::p_month_nearest);
    "year" =>
        r"\b{YEAR_WORD}{SEP}'?\d{{2,4}}\b"
        ; One(periods::p_year);
    "month" from tokens;
    // "Monday next" -- British for next Monday. Not "Monday next week", read above.
    "weekday_next" =>
        r"\b{ANY_OF_WEEKDAY_NAMES}\s+next\b(?!\s+{UNIT})"
        ; One(dates::p_weekday);
    "weekday" =>
        r"\b{ANY_OF_WEEKDAY_NAMES}\b"
        ; One(dates::p_weekday);
    // Weak, like a bare month: "W42" is as likely a part number as a week, so in balanced
    // mode it needs a cue. The explicit forms above never do.
    "week_bare" =>
        r"\bw\s*\d{{1,2}}\b{WEEK_YEAR_SUFFIX}"
        ; One(counted::p_week_bare);
    "bare_year" =>
        r"\b{BARE_YEAR}\b"
        ; One(periods::p_bare_year);
    // "in '24": weak, like a bare year. The apostrophe is outside the match -- no word
    // boundary comes before it -- so the wrangler widens the span over it.
    "quoted_year" =>
        r"\b(?<=[\s(]')\d{{2}}(?![\d'])\b"
        ; One(relative::p_quoted_year);
    // Last, and starting at the digit rather than at "the": the scanner takes the leftmost
    // match, so swallowing the article would beat the quarter rule to "the 5th quarter"
    // whatever the order here says. The cue check allows the article instead.
    // ...and only at the end of a clause. "on the 15th" is a date; "on the 3rd floor",
    // "the 2nd round", "for the 3rd time" are not, and a following noun is what tells them
    // apart. "the 15th of March" is the nth_of rule's job, not this one's.
    "ordinal_day" =>
        r"\b\d{{1,2}}(?:st|nd|rd|th)\b(?!\s*\w)"
        ; One(dates::p_ordinal_day);
};
