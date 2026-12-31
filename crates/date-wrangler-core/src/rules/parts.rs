//! The pieces the rules are written in: shared parts of patterns, and a year in its many
//! spellings.

use crate::calendars::fiscal_year_of;
use crate::config::Config;
use crate::date::Date;
use crate::error::{Error, Result};
use crate::fold::number;
use crate::spec::Spec;
use crate::text::{quoted, strip};
use crate::types::{Basis, Grain};
use crate::vocab::{number_of, FUTURE_WORDS, UNIT_SCALE, UNIT_WORDS};
use crate::vocab::{ANY_OF_FUTURE_WORDS, ANY_OF_MONTH_NAMES, ANY_OF_ORDINALS, ANY_OF_PAST_WORDS, ANY_OF_UNIT_WORDS, ANY_OF_WEEKDAY_NAMES, COUNT_WORDS};
use crate::text::Text;

/// Words a year goes with, before a period it may not be the year of. "vs last year Q1" is last
/// year's where nothing follows it; "compared to last year Q1 showed growth" is about this
/// year's Q1, as is every such sentence, so only `ENDS_THERE` tells them apart.
pub const GO_WITH_A_YEAR: [&str; 17] = [
    "to", "with", "vs", "versus", "than", "over", "from", "against", "on", "like", "unlike",
    "since", "until", "till", "before", "after", "by",
];

text! { MONTH = "{ANY_OF_MONTH_NAMES}" }
text! { ORD = r"(?:{ANY_OF_ORDINALS}|\d{{1,2}}(?:st|nd|rd|th)?)" }
text! { NUM = r"(?:\d{{1,4}}|{COUNT_WORDS})" }
text! {
    /// Not a count put on a day: "1 month from today" is a month on, not fiscal month 1, and
    /// "1 quarter from Friday" is not Q1. REGRESSION: both were read as the period, and "from
    /// today" as a second answer, open-ended.
    NOT_COUNTED_ON = r"(?!\s+(?:from|following|past)\s)"
}
/// Not how many quarters or halves: "3 quarters" is three of them, as "3 months" is, where
/// "3rd quarter" and "3 quarter 2025" are the third. But the 2 of "1 and 2 quarters of 2025"
/// is a number in a list. REGRESSION: "sales fell 3 quarters in a row" was the third quarter.
pub static NOT_HOW_MANY: Text = Text::new(|| {
    let mut before = vec![];
    for (number, joins) in [
        (r"\b[1-3]", &[" and ", " & ", ", ", ", and "][..]),
        (r"\b(?:q[1-3]|h1)", &[" and ", " & ", ", and "]),
        (r"\b(?:1st|2nd|3rd)", &[" and ", " & ", ", ", ", and "]),
    ] {
        before.extend(joins.iter().map(|join| format!("(?<={number}{join})")));
    }
    format!(r"(?:{}|(?!\d{{1,2}}\s*(?:quarters|qtrs|halves)\b))", before.join("|"))
});

text! {
    /// A count where "a couple of" may stand for one: "a couple of weeks ago", "the last couple
    /// of months", "in a couple of days". Only in those rules -- see vocab.COUPLE.
    COUNT = r"(?:{NUM}|(?:a\s+)?couple\s+of)"
}
text! { UNIT = "{ANY_OF_UNIT_WORDS}" }
text! { PAST = "{ANY_OF_PAST_WORDS}" }
text! { FUTURE = "{ANY_OF_FUTURE_WORDS}" }
text! { DIRWORD = "(?:{PAST}|{FUTURE})" }
text! {
    /// `f\.?y\.?` also covers "F.Y." and "FY."; the separator allows "fy-24" and "FY 24".
    /// A tax year is the fiscal year on the configured calendar, as an assessment year is the
    /// one after it: "tax year 2024-25" is FY2024-25. REGRESSION: "tax" was dropped, and "tax
    /// year 2024", "tax year start 2024" and "this tax year" were read on the calendar year.
    TAX_YEAR = r"tax[\s-]+year"
}
text! {
    /// Hyphened too, as an adjective is: "fiscal-year 2024". REGRESSION: that was the calendar
    /// year 2024, "fiscal" dropped.
    FY_WORD = r"(?:f\.?y\.?|(?:financial|fiscal)[\s-]+year|{TAX_YEAR})"
}
text! {
    /// "fiscal 2024", as US filings write it: the word alone, straight before its year.
    FY_BARE = r"(?:fiscal|financial)(?=\s+'?\d)"
}
text! { CY_WORD = r"(?:c\.?y\.?|calendar[\s-]+year)" }
text! { YEAR_WORD = "(?:{FY_WORD}|{FY_BARE}|{CY_WORD}|year|yr)" }
text! {
    /// A basis said outright in front of a unit: "this fiscal year", "last calendar quarter".
    /// "tax" only in front of a year: "this tax year" is the fiscal year, but a tax day or a tax
    /// quarter is not a fiscal one.
    BASIS_WORD = r"(?:fiscal|financial|calendar|tax(?=[\s-]+(?:years?|yrs?)\b))"
}
text! { SEP = r"[\s-]*" }
text! {
    /// A fiscal year, which may be written with both its calendar years: "FY24", "FY2024-25",
    /// "FY23/24". REGRESSION: the second year was not read after a quarter, so "Q1 FY2024-25"
    /// stopped at FY2024 and came back a year early. Unspaced, and not before a month, so
    /// "FY24 - 15 March" stays a range.
    FY_YEAR =
        r"(?:{FY_WORD}|{FY_BARE}){SEP}'?\d{{2,4}}"
        r"(?:[-/]'?\d{{2,4}}(?![\d/])(?![\s,]+(?:of\s+)?{MONTH}\b))?"
}
text! {
    /// A bare two-digit number is never a year -- that is how a day-of-month becomes one.
    MARKED_YEAR = r"(?:{FY_YEAR}|{CY_WORD}{SEP}'?\d{{2,4}})"
}
text! {
    /// A split year with no FY in front: "Q3 2024-25". year_basis decides what it is -- see
    /// parse_year_token. Not before a day or a month, so "15 Mar 2024-15 Apr 2024" stays a range.
    SPLIT_YEAR =
        r"(?:19|20)\d{{2}}[-/]\d{{2}}(?![\d/-])"
        r"(?![\s,]+(?:\d{{1,2}}(?:st|nd|rd|th)?\s+)?(?:of\s+)?{MONTH}\b)"
}
text! {
    /// A year where nothing else can be meant -- after a month, quarter or half. Any four
    /// digits, since "January 2100" is unambiguous. Restricting this to 19xx/20xx meant we
    /// could not read back our own output, and substitute() grew the text on every pass.
    YEAR = r"(?:{FY_YEAR}|(?:{CY_WORD}|year){SEP}'?\d{{2,4}}|'\d{{2}}|{SPLIT_YEAR}|\d{{4}})"
}
text! {
    /// A year or a run of two -- "2015", "2015-16", "2015/2016" -- as a season is named by.
    YEAR_RUN = r"(?:19|20)\d{{2}}(?:\s*[-/]\s*(?:19|20)?\d{{2}})?"
}
text! {
    /// Words that make the years before or after them a name: "the 2015-16 season".
    SEASON_WORD = r"(?:season|academic\s+year|school\s+year|session)"
}
text! {
    /// Up to two words naming whose season it is -- "the 2015-16 NBA season", "the 2015-16 flu
    /// season" -- but not a word that ties the years to something else: "2015-16 sales by
    /// season" is two years of sales. REGRESSION: the league's season was two calendar years.
    SEASON_OWNER =
        "(?:(?!(?:by|per|and|or|of|in|for|the|a|an|to|vs|versus|with|each|every|this|that"
        r"|than|from|over|across|on|at|since|until|till|through|between|last|next)\b)[a-z]+\s+)"
        "{{0,2}}"
}
text! {
    /// A year standing alone. Here the century is all that separates a date from a
    /// quantity, so "5000" stays a number.
    BARE_YEAR = r"(?:19|20|21)\d{{2}}"
}
text! {
    /// Where a number that could count things counts nothing: at the end, a stop, or a "vs".
    LISTED_ALONE = r"(?=\s*(?:$|[\n\r;)\]?!]|[.,](?!\d))|\s+(?:vs|versus|v/s|against|compared)\b)"
}
text! {
    /// The same, or before a note on it or the end of a span: "vs last year Q1 (audited)", "from
    /// last year Q1 to this year Q1".
    ENDS_THERE = r"(?:{LISTED_ALONE}|(?=\s*[:(]|\s+to\s))"
}
text! {
    /// As `_LISTED_ALONE`, or before words that cannot be counted: "by", "was", "sales".
    COUNTS_NOTHING =
        r"(?:{LISTED_ALONE}|(?=\s*(?:[(:|&]|/(?!\d))|\s+[-\u2013]\s"
        r"|\s+(?:and|or|by|for|with|than|to|through|until|till|onwards?|as|in|on|at|across|from"
        "|is|was|were|has|had|rose|fell|grew|dropped|only|summary|sales|revenues?|profits?|data|figures"
        "|numbers|results|performance|growth|spend|costs?|budget|forecast|actuals|earnings"
        r"|totals?)\b))"
}
text! {
    /// A bare year where digits could count what follows them: only where nothing does, or what
    /// does cannot be counted. "March MTD 2024 sales", but not "March MTD 2000 units".
    YEAR_NOT_A_COUNT = r"{BARE_YEAR}(?![-/.]?\d){COUNTS_NOTHING}"
}
text! {
    /// "last year", "next year", "this year" -- a year named by offset rather than by number.
    /// Without this "Q1 last year" scans as two separate matches and the Q1 keeps the current
    /// year, which is silently wrong rather than merely unrecognised.
    ///
    /// And a fiscal or calendar one: "Q1 last FY", "June of this fiscal year", "H2 of the
    /// financial year". REGRESSION: each was the calendar period with the fiscal year a second,
    /// unrelated date, and "June of this fiscal year" lost June altogether.
    FC_Y = r"[fc]\.?y\.?(?![\w'])(?!\s*(?:-\s*)?'?\d)"
}
text! {
    REL_YEAR =
        r"(?:(?:the\s+)?(?:{DIRWORD}|this|current)\s+(?:(?:{BASIS_WORD}\s+)?year|{FC_Y})"
        r"|the\s+(?:{BASIS_WORD}\s+year|{FC_Y}))"
}
text! {
    /// "the" before a year that is written: "the year 2024", "the financial year 2024-25",
    /// "the calendar year 2024". REGRESSION: only "the year" was taken, and "Q1 of the financial
    /// year 2024-25" was this fiscal year's Q1 beside two calendar years.
    THE_YEAR = r"the\s+(?=year\b|{MARKED_YEAR})"
}
text! {
    /// A marked year may abut ("Q1FY24"); an unmarked one may not, or "Q12024" splits. An
    /// apostrophe may stand in for the space: "may'18", and "June' 2018" as statements write it.
    YEAR_SUFFIX =
        r"(?:\s*{MARKED_YEAR}|\s+(?:of\s+)?(?:{THE_YEAR})?{YEAR}"
        r"|'\s*\d{{4}}\b|'\d{{2}}(?!\d)|\s+(?:of\s+)?{REL_YEAR})?"
}
text! { QWORD = r"(?:quarters?|qtrs?\.?|q)" }
text! { HWORD = "(?:halves|half|h)" }
text! {
    /// Words placing a count relative to now: "3 months ago", "5 years after". Defined once
    /// because the scanning pattern and the parse function have to agree.
    AGO_WORDS = "ago|back|earlier|prior|before|later|hence|after|ahead|out"
}
pattern! {
    /// Patterns a parse function runs on every match it is handed. Built once here rather than
    /// interpolated per call: the f-string is rebuilt and rehashed for the module cache each
    /// time, and these are the innermost loop of scanning.
    WEEKDAY_RE = r"\b({ANY_OF_WEEKDAY_NAMES})\b"
}
pattern! { PAST_RE = r"\s*{PAST}\b" }
pattern! { FUTURE_RE = r"\s*{FUTURE}\b" }
pattern! {
    /// Each run of blanks belongs to the word before it: "'?\s*" after "\s*" tries every split of
    /// the run between the two, and so costs its length squared.
    YEAR_TAIL_RE (i) = r"\s*(?:of\s+)?(?:'\s*)?({YEAR})\s*$"
}
pattern! {
    /// The same, read back: the direction word, and the basis the year states.
    REL_YEAR_TAIL_RE (i) =
        r"\s*(?:of\s+)?(?:(?:the\s+)?(?P<dir>{DIRWORD}|this|current)\s+"
        r"(?:(?P<basis>{BASIS_WORD})\s+)?year"
        r"|(?:(?:the\s+)?(?P<dir2>{DIRWORD}|this|current)|the)\s+"
        r"(?:(?P<basis2>{BASIS_WORD})\s+year|(?P<fc>[fc])\.?y\.?))\s*$"
}
pattern! { OF_RE (i) = r"\bof\b" }
pattern! { YEAR_DIGITS = r"'?(\d{{2,4}})" }
pattern! { SPAN_DIGITS = r"\d\s*[-/]\s*'?\d" }
pattern! {
    /// "2024-25" with nothing in front of it.
    PLAIN_SPLIT = r"(?<![\w'])(?:19|20)\d{{2}}[-/]\d{{2}}(?![\d/-])"
}
text! { WEEKDAY_ALT = "{ANY_OF_WEEKDAY_NAMES}" }

/// What a rule read from a fragment: one period, several with where each stands in it, or nothing.
/// An error says why the words are refused.
pub type Read = Result<Option<Spec>>;
pub type Parts = Vec<(Spec, usize, usize)>;

#[derive(Clone)]
#[allow(clippy::large_enum_variant)] // made once for each match, and never kept
pub enum Reading {
    One(Spec),
    Several(Parts),
}

/// The basis that a word such as "fiscal", "financial", "calendar" or "tax" names.
pub fn basis_of(word: Option<&str>) -> Option<Basis> {
    word.map(|w| if starts_with_c(w) { Basis::Calendar } else { Basis::Fiscal })
}

/// "calendar" and "CY", where the others are fiscal.
pub fn starts_with_c(word: &str) -> bool {
    word.starts_with(['c', 'C'])
}

/// A written year. Two digits are a year of this century or the last, as the pivot says.
pub fn pivot_year(digits: &str, cfg: &Config) -> i64 {
    let value = number(digits).unwrap_or(0);
    if digits.trim_start_matches('0').chars().count() <= 2 && value < 100 {
        return value + if value <= cfg.two_digit_pivot { 2000 } else { 1900 };
    }
    value
}

pattern! {
    /// No `\b` at the end: "cy2024" has none between the mark and the digits, and asking for one
    /// drops the CY that the writer went out of their way to give.
    SAYS_CALENDAR = r"\bc\.?y\.?(?={SEP}'?\d)|\bcalendar[\s-]+year\b"
}
pattern! {
    SAYS_FISCAL_YEAR =
        r"\bf\.?y\.?(?={SEP}'?\d)|\b(?:fiscal|financial)(?:[\s-]+year\b|(?=\s+'?\d))"
        r"|\b{TAX_YEAR}\b"
}

/// The basis that a year declares -- "FY24", "CY2024", "fiscal year" -- if any.
pub fn stated_basis(token: &str) -> Option<Basis> {
    let low = token.to_lowercase();
    if SAYS_CALENDAR.is_in(&low) {
        return Some(Basis::Calendar);
    }
    SAYS_FISCAL_YEAR.is_in(&low).then_some(Basis::Fiscal)
}

/// A year, and the basis it declares.
///
/// A fiscal year written with both its calendar years -- "FY2024-25" -- is the label the calendar
/// gives it, which is not the first number when years are named by their end.
///
/// Without the FY, "2024-25" is what `year_basis` says, as any other year is: the fiscal year
/// 2024-25 on a fiscal basis, and on a calendar one two years -- of which a quarter or a month is
/// not one period, so it is refused with what to write instead.
pub fn parse_year_token(token: &str, cfg: &Config) -> Result<(Option<i64>, Option<Basis>)> {
    let basis = stated_basis(token);
    let written = strip(token);
    let split = basis.is_none() && PLAIN_SPLIT.is_all(written);
    if split && cfg.effective_year_basis() != Basis::Fiscal {
        return Err(Error::value(format!(
            "{} is two calendar years with year_basis='calendar', so a period of it is not one \
             period: write FY{written} for the fiscal year, or set year_basis='fiscal'",
            quoted(written)
        )));
    }
    if split || (basis == Some(Basis::Fiscal) && SPAN_DIGITS.is_in(token)) {
        let label = fy_label_of_span(token, cfg).ok_or_else(|| not_one_fiscal_year(token))?;
        return Ok((Some(label), Some(Basis::Fiscal)));
    }
    let low = token.to_lowercase();
    let found = YEAR_DIGITS.search(&low, 0);
    Ok((found.and_then(|m| m.get(1)).map(|digits| pivot_year(digits, cfg)), basis))
}

/// The basis of the year written after a month or a day.
///
/// A plain year leaves a month on the calendar: "June 2025" is June 2025. FY makes it a label --
/// "June FY25" is the June inside FY25 -- and so does a split year read as a fiscal year: on a
/// fiscal basis "June 2024-25" is June 2024.
pub fn month_year_basis(text: &str) -> Option<Basis> {
    stated_basis(text).or_else(|| PLAIN_SPLIT.is_in(text).then_some(Basis::Fiscal))
}

pub fn not_one_fiscal_year(text: &str) -> Error {
    Error::value(format!(
        "{} is not one fiscal year: the second year has to follow the first, as in FY2024-25; \
         for several years write FY22 to FY24",
        quoted(strip(text))
    ))
}

pattern! { TWO_YEARS = r"'?(\d{{2,4}})\s*[-/]\s*'?(\d{{2,4}})" }

/// The fiscal year "2024-25" names: the one that starts in 2024. Its label is 2025 when years are
/// named by their end, and 2024 when by their start.
///
/// None unless the second year is the one after the first. "FY24 - 2023" or "FY24 - 15 March" is
/// not one fiscal year, and reading it as one was confidently wrong.
pub fn fy_label_of_span(text: &str, cfg: &Config) -> Option<i64> {
    let m = TWO_YEARS.search(text, 0)?;
    let (first, second) = (pivot_year(m.get(1)?, cfg), pivot_year(m.get(2)?, cfg));
    if (first + 1) % 100 != second % 100 {
        return None;
    }
    Some(fiscal_year_of(Date::new(first, cfg.fiscal.start_month(), 1)?, &cfg.fiscal))
}

/// The year at the end of a period phrase, if one is there, and its basis.
pub fn year_from_suffix(text: &str, cfg: &Config) -> Result<(Option<i64>, Option<Basis>)> {
    let Some(m) = YEAR_TAIL_RE.search(text, 0) else { return Ok((None, None)) };
    let (year, mut basis) = parse_year_token(m.get(1).unwrap_or(""), cfg)?;
    if basis.is_none() && OF_RE.is_in(text) {
        basis = Some(cfg.effective_of_year_basis());
    }
    Ok((year, basis))
}

/// "Q1 last year" is a year back, and "Q3 of the fiscal year" 0 years and fiscal. None when no
/// such year is named.
pub fn relative_year_of_suffix(text: &str) -> Option<(i64, Option<Basis>)> {
    let m = REL_YEAR_TAIL_RE.search(text, 0)?;
    let word = m.first(&["dir", "dir2"]).unwrap_or("this").to_lowercase();
    let offset = if word == "this" || word == "current" { 0 } else { direction_of(&word) };
    Some((offset, basis_of(m.first(&["basis", "basis2", "fc"]))))
}

/// The year, the basis and the years from this one at the end of a period phrase. A year counted
/// from this one keeps the basis it states: "Q1 last FY" is a fiscal quarter.
pub fn period_suffix(
    text: &str,
    cfg: &Config,
) -> Result<(Option<i64>, Option<Basis>, Option<i64>)> {
    let (year, basis) = year_from_suffix(text, cfg)?;
    if year.is_some() {
        return Ok((year, basis, None));
    }
    Ok(match relative_year_of_suffix(text) {
        None => (None, basis, None),
        Some((offset, said)) => (None, said.or(basis), Some(offset)),
    })
}

pub fn unit_of(word: &str) -> Option<Grain> {
    let word = word.to_lowercase();
    let word = word.trim_end_matches('.');
    UNIT_WORDS.iter().find(|u| u.0 == word).map(|u| u.1)
}

/// How many of the grain the word means: a fortnight is two weeks.
pub fn scale_of(word: &str) -> i64 {
    let word = word.to_lowercase();
    number_of(UNIT_SCALE, word.trim_end_matches('.')).unwrap_or(1)
}

pub fn direction_of(word: &str) -> i64 {
    if FUTURE_WORDS.contains(&word.to_lowercase().as_str()) { 1 } else { -1 }
}

pub const AGO_FUTURE: [&str; 5] = ["later", "hence", "after", "ahead", "out"];
