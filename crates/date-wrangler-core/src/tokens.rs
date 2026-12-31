//! Reading dates in steps: split the text into pieces, name each piece, build dates from them.
//!
//! The dates written with month names -- days, months and the years beside them -- are read here;
//! `scanning.rs` takes turns with the patterns for every other rule. Each of those used to be one
//! pattern that had to spell out every way of writing every piece -- a full stop after "Sept", an
//! apostrophe before "18", a comma before the year -- and a spelling added to one rule was missing
//! from the next. Here a piece is recognised once, by looking the word up, and a date is a short
//! sequence of pieces in which the joining words are optional.
//!
//! ```text
//! "01may 2018"  ->  01 | may | 2018  ->  DAY(1) MONTH(5) YEAR(2018)  ->  1 May 2018
//! ```

use std::borrow::Cow;

use crate::config::{Config, MonthNumber};
use crate::error::{Error, Result};
use crate::fold::{digit, number};
use crate::pattern::is_word;
use crate::rules::parts::{fy_label_of_span, not_one_fiscal_year, parse_year_token, pivot_year};
use crate::rules::parts::{Parts, Reading};
use crate::spec::{Kind, Spec};
use crate::text::Text;
use crate::types::Basis;
use crate::vocab::{number_of, FUTURE_WORDS, MONTHS, MONTH_DISPLAY, ORDINALS, PAST_WORDS};

/// The months' names, the longest first.
pub static MONTH_ALT: Text = Text::new(|| {
    let mut names: Vec<&str> = MONTHS.iter().map(|m| m.0).collect();
    names.sort_by_key(|w| std::cmp::Reverse(w.len()));
    names.join("|")
});

pattern! {
    /// A number with its ordinal suffix ("1st", unless letters run on -- but a month name may:
    /// "15thMarch"), a number, a word, or one mark. The suffix is never optional in the first
    /// branch: an optional one let the number give back a digit, and "15MAR2024" came out as 1,
    /// 5, MAR. REGRESSION: "15thMarch 2024" was "15" and "thMarch", and nothing was read.
    LEX (i) = r"\d+(?:st|nd|rd|th)(?:(?![a-z])|(?=(?:{MONTH_ALT})(?![a-z])))|\d+|[a-z]+|\S"
}
pattern! {
    /// Every date of this family names a month -- "15 March", "Mar-24", "FY25 June", and the
    /// "MAR" of "15MAR2024", where digits touch it -- so text without one holds none, and is
    /// not split into tokens at all. Most questions with a date in them have no month name:
    /// "Q1 2024", "from 2012 to 2013".
    MAY_HOLD (i) = r"(?:(?<![a-z])|(?<=\d(?:st|nd|rd|th)))(?:{MONTH_ALT})(?:(?![a-z])|(?=[fc]y(?![a-z])))"
}

/// One word, number or mark, and where it stands in the text.
struct Token<'t> {
    text: &'t str,
    low: Cow<'t, str>,
    start: usize,
    end: usize,
    /// Touches the token before it, with no space between: the "june" of "13june2018".
    tight: bool,
}

impl<'t> Token<'t> {
    fn new(all: &'t str, start: usize, end: usize, tight: bool) -> Token<'t> {
        let text = &all[start..end];
        let as_is = text.bytes().all(|b| b.is_ascii() && !b.is_ascii_uppercase());
        let low = if as_is { Cow::Borrowed(text) } else { Cow::Owned(text.to_lowercase()) };
        Token { text, low, start, end, tight }
    }

    /// A hyphen, a slash or a full stop, which joins the pieces of a date.
    fn is_joint(&self) -> bool {
        matches!(self.text, "-" | "/" | ".")
    }

    /// The number of a token of `count` digits.
    fn digits(&self, count: usize) -> Option<i64> {
        number(&self.low).filter(|_| self.low.chars().count() == count)
    }

    fn is_number(&self) -> bool {
        self.low.chars().all(is_digit)
    }

    /// A year in two digits or in four.
    fn is_a_year(&self) -> bool {
        self.is_number() && matches!(self.low.chars().count(), 2 | 4)
    }

    fn opens_with_a_digit(&self) -> bool {
        self.low.starts_with(is_digit)
    }
}

/// A digit, or a sign that stands for one, such as one in a circle, which no number is made of.
fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
        || !c.is_ascii()
            && (digit(c).is_some()
                || matches!(
                    c,
                    '\u{1369}'..='\u{1371}'
                        | '\u{19da}'
                        | '\u{24f5}'..='\u{24fd}'
                        | '\u{24ff}'
                        | '\u{2776}'..='\u{277e}'
                        | '\u{2780}'..='\u{2788}'
                        | '\u{278a}'..='\u{2792}'
                        | '\u{10a40}'..='\u{10a43}'
                        | '\u{10e60}'..='\u{10e68}'
                        | '\u{11052}'..='\u{1105a}'
                ))
}

fn month_named(low: &str) -> Option<i64> {
    number_of(MONTHS, low)
}

fn tokenize(text: &str) -> Vec<Token<'_>> {
    let mut out: Vec<Token> = Vec::new();
    for found in LEX.all(text) {
        let (start, end) = (found.start(), found.end());
        let tight = out.last().is_some_and(|last| last.end == start);
        // A month name run into the FY or CY after it: "MarchFY24". REGRESSION: it was one word,
        // "marchfy", and nothing was read. Split here, word by word, rather than in the pattern,
        // which would try every month name at the start of every word.
        let word = &text[start..end];
        let year = word.len().checked_sub(2).and_then(|cut| Some((word.get(..cut)?, &word[cut..])));
        if let Some((month, mark)) = year.filter(|(month, _)| month.len() > 2) {
            let marked = mark.eq_ignore_ascii_case("fy") || mark.eq_ignore_ascii_case("cy");
            if marked && month_named(&month.to_lowercase()).is_some() {
                out.push(Token::new(text, start, end - 2, tight));
                out.push(Token::new(text, end - 2, end, true));
                continue;
            }
        }
        out.push(Token::new(text, start, end, tight));
    }
    out
}

/// How each month's name begins, in full or short.
const STEMS: [&str; 12] =
    ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

fn names_a_month(text: &str) -> bool {
    if text.is_ascii() {
        let stem = |w: &[u8]| STEMS.iter().any(|s| w.eq_ignore_ascii_case(s.as_bytes()));
        if !text.as_bytes().windows(3).any(stem) {
            return false;
        }
    }
    MAY_HOLD.is_in(text)
}

/// The words that place a year before or after this one, as the rules' direction words do: "June
/// last year", "June of the previous fiscal year", "June next FY".
fn year_direction(low: &str) -> Option<i64> {
    match low {
        "this" | "current" => Some(0),
        "trailing" | "rolling" | "prev." => None,
        _ if PAST_WORDS.contains(&low) => Some(-1),
        _ if FUTURE_WORDS.contains(&low) => Some(1),
        _ => None,
    }
}

/// What joins one date to the next: a run, a list or a comparison.
const DATE_JOINS: [&str; 11] =
    ["-", "to", "till", "until", "through", "thru", "and", "&", "or", "vs", "versus"];

/// Between the two days of a run: "15-20", "15 to 20", "15th through the 20th".
const RUN_JOINS: [&str; 6] = ["-", "to", "till", "until", "through", "thru"];

/// "first", in letters alone.
fn word_ordinal(low: &str) -> Option<i64> {
    number_of(ORDINALS, low).filter(|_| low.chars().all(char::is_alphabetic))
}

/// One or two digits with their ending: "15", "1st".
fn day_digits(low: &str) -> Option<(i64, usize, bool)> {
    let bare = ["st", "nd", "rd", "th"].iter().find_map(|end| low.strip_suffix(end));
    let digits = bare.unwrap_or(low);
    let count = digits.chars().count();
    number(digits).filter(|_| count <= 2).map(|n| (n, count, bare.is_some()))
}

fn is_full_month_name(low: &str) -> bool {
    MONTH_DISPLAY.iter().any(|name| name.eq_ignore_ascii_case(low))
}

/// Read, and refused with a reason: "June 2024-25" on a calendar basis. With the token the words end
/// before, so they are not read again as something else.
struct Declined {
    why: Error,
    end: usize,
}

type Step<T> = std::result::Result<Option<T>, Declined>;

/// How many years on the second year of "1 Apr, 24 to 31 Mar, 25 inclusive" may be.
const YEARS_A_SPAN_RUNS: i64 = 5;

/// A year as read after a month: the year, its basis, the years from this one, and the token it
/// ends before.
#[derive(Clone, Copy)]
struct YearRead {
    year: Option<i64>,
    basis: Option<Basis>,
    offset: Option<i64>,
    end: usize,
}

impl YearRead {
    fn of(year: i64, end: usize) -> YearRead {
        YearRead { year: Some(year), basis: None, offset: None, end }
    }

    fn none(end: usize) -> YearRead {
        YearRead { year: None, basis: None, offset: None, end }
    }

    fn day(&self, month: i64, day: i64) -> Spec {
        Spec { day: Some(day), ..self.dated(Kind::AbsDay, month) }
    }

    fn month(&self, month: i64) -> Spec {
        self.dated(Kind::AbsMonth, month)
    }

    fn run(&self, month: i64, first: i64, last: i64) -> Spec {
        Spec { day_span: Some((first, last)), ..self.month(month) }
    }

    fn dated(&self, kind: Kind, month: i64) -> Spec {
        let YearRead { year, basis, offset, .. } = *self;
        Spec { year, month: Some(month), basis, year_offset: offset, ..Spec::new(kind) }
    }
}

/// The tokens, with the small questions every rule asks of them.
struct Pieces<'t> {
    toks: Vec<Token<'t>>,
    months: Vec<Option<i64>>,
    days: Vec<Option<i64>>,
    /// Where a list of days ends, by each day in it: see `last_listed`.
    list_ends: Vec<Option<usize>>,
}

impl<'t> Pieces<'t> {
    fn new(toks: Vec<Token<'t>>) -> Pieces<'t> {
        let day = |t: &Token| {
            let (n, _, _) = day_digits(&t.low).filter(|_| t.opens_with_a_digit())?;
            Some(n).filter(|n| (1..=31).contains(n))
        };
        Pieces {
            months: toks.iter().map(|t| month_named(&t.low)).collect(),
            days: toks.iter().map(day).collect(),
            list_ends: vec![None; toks.len()],
            toks,
        }
    }

    fn at(&self, i: usize) -> Option<&Token<'t>> {
        self.toks.get(i)
    }

    fn month(&self, i: usize) -> Option<i64> {
        self.months.get(i).copied().flatten()
    }

    fn day(&self, i: usize) -> Option<i64> {
        self.days.get(i).copied().flatten()
    }

    fn is(&self, i: usize, words: &[&str]) -> bool {
        self.at(i).is_some_and(|t| words.contains(&&*t.low))
    }

    fn is_tight(&self, i: usize, words: &[&str]) -> bool {
        self.at(i).is_some_and(|t| t.tight && words.contains(&&*t.low))
    }

    /// The token after `i`, and after a word there that may be left out.
    fn past(&self, i: usize, word: &str) -> usize {
        if self.is(i, &[word]) {
            i + 1
        } else {
            i
        }
    }

    /// The token `i`, if it touches the one before it.
    fn touching(&self, i: usize) -> Option<&Token<'t>> {
        self.at(i).filter(|t| t.tight)
    }

    /// The year written after a month or a day, starting at token `i`: ", 2013", "of 2024", "'24",
    /// "' 2018", "FY25", "CY2024", "last year", "2024-25".
    ///
    /// A comma only before a year written as one -- "March, next year" is two things -- and after a
    /// comma never a year that a quarter follows: in "March, FY24 Q3" the FY24 is Q3's.
    /// `quarter_check` asks the same without a comma.
    fn year_after(&self, i: usize, cfg: &Config, quarter_check: bool) -> Step<YearRead> {
        if self.touching(i).is_some_and(Token::is_joint) {
            // "15 Mar-2024", "Mar 15/2024": a mark touching both. Spaced, a dash is a span -- "15
            // Mar - 2024" -- as after any label. REGRESSION: the span was read here too, from 15
            // March to the end of 2024.
            let digits = self.touching(i + 1);
            let digits = digits.filter(|t| t.low.starts_with("19") || t.low.starts_with("20"));
            if let Some(year) = digits.and_then(|t| t.digits(4)) {
                if !self.date_goes_on(i + 2) {
                    return Ok(Some(YearRead::of(year, i + 2)));
                }
            }
        }
        let comma = self.is(i, &[","]);
        let quarter_check = quarter_check || comma;
        let mut k = self.past(if comma { i + 1 } else { i }, "of");
        if self.is(k, &["the"]) && self.is(k + 1, &["year"]) {
            k += 1; // "March of the year 2013"
        }
        if self.is(k, &["year"]) {
            let j = self.past_dashes_and_mark(k + 1);
            let year = self.at(j).filter(|t| t.is_a_year());
            return Ok(year.map(|t| YearRead::of(pivot_year(&t.low, cfg), j + 1)));
        }
        let Some(t) = self.at(k) else { return Ok(None) };
        if t.text == "'" {
            let Some(next) = self.at(k + 1) else { return Ok(None) };
            let short = next.digits(2).filter(|_| next.tight);
            let short = short.map(|_| pivot_year(&next.low, cfg));
            return Ok(short.or(next.digits(4)).map(|year| YearRead::of(year, k + 2)));
        }
        if let Some(year) = t.digits(4) {
            return self.after_four_digits(k, year, cfg, quarter_check);
        }
        if let Some((year, basis, end)) = self.label_year(k, cfg, false)? {
            if quarter_check && self.quarter_follows(end) {
                return Ok(None);
            }
            return Ok(Some(YearRead { basis: Some(basis), ..YearRead::of(year, end) }));
        }
        Ok(if comma { None } else { self.year_from_this(k) })
    }

    /// The year of the four digits at token `k`, if they are not part of something else.
    fn after_four_digits(
        &self,
        k: usize,
        year: i64,
        cfg: &Config,
        quarter_check: bool,
    ) -> Step<YearRead> {
        if self.split_year_follows(k) {
            // "June 2024-25": year_basis decides, exactly as for "Q3 2024-25" -- a fiscal year on a
            // fiscal basis, and refused, with a reason, on a calendar one.
            let written = format!("{}-{}", self.toks[k].low, self.toks[k + 2].low);
            return match parse_year_token(&written, cfg) {
                Ok((year, basis)) => Ok(Some(YearRead { year, basis, offset: None, end: k + 3 })),
                Err(why) => Err(Declined { why, end: k + 3 }),
            };
        }
        if quarter_check && self.quarter_follows(k + 1) {
            return Ok(None);
        }
        let goes_on = self.touching(k + 1).is_some_and(Token::is_joint)
            && self.touching(k + 2).is_some_and(Token::is_number)
            && !self.day_of_a_month(k + 2);
        // the "2024" of "2024-03-15" begins a date of its own
        Ok((!goes_on).then(|| YearRead::of(year, k + 1)))
    }

    /// A year counted from this one at token `k`: "last year", "of the previous fiscal year".
    fn year_from_this(&self, k: usize) -> Option<YearRead> {
        let mut k = k;
        let mut low = &self.at(k)?.low;
        if low == "the" {
            if let Some(next) = self.at(k + 1).filter(|t| year_direction(&t.low).is_some()) {
                (k, low) = (k + 1, &next.low); // "June of the previous year"
            }
        }
        let the = low == "the";
        let offset = if the { Some(0) } else { Some(year_direction(low)?) };
        if !the && self.is(k + 1, &["year"]) {
            return Some(YearRead { offset, ..YearRead::none(k + 2) });
        }
        // "June last FY", "June of this fiscal year", "June of the financial year": the month inside
        // that fiscal year. REGRESSION: June was lost, and only the fiscal year read -- as with "June
        // previous year", only the year.
        let (basis, end) = self.year_word(k + 1)?;
        let named = YearRead { offset, basis: Some(basis), ..YearRead::none(end) };
        (!self.number_follows(end)).then_some(named)
    }

    fn past_dashes_and_mark(&self, mut j: usize) -> usize {
        while self.is(j, &["-"]) {
            j += 1; // "fy-24"
        }
        self.past(j, "'")
    }

    /// A two-digit year straight after a day's month, at token `j`, and the token after it: touching
    /// the month ("15 MAR24"), joined by a touching mark ("15 Mar-24", "15-March/24", "15.Mar.24"),
    /// or after a space ("15-Mar 24"), whatever joined the day to the month. Not after a comma -- "on
    /// 15 Mar, 24 orders shipped" is a count -- nor a spaced dash, which is a span, nor before more
    /// of a date or a time. REGRESSION: only the day's own mark or a space would do, so "15 Mar-24"
    /// was this year's 15 March, the year lost.
    ///
    /// Nor a day with its month after it, which begins the next date: REGRESSION -- "15 March-20 of
    /// April 2024" was 15 March 2020. But after a comma, a year where the next date follows, as no
    /// count is: "15 Mar, 24 - 20 Apr, 24". Unless it is a day that runs on to a later one:
    /// REGRESSION -- "1-5 December, 24-26 December" was one span, of 2024.
    fn two_digit_year(&self, j: usize, cfg: &Config) -> Option<YearRead> {
        let mut t = self.at(j)?;
        let mut k = j;
        if t.is_joint() && t.tight {
            k += 1;
            t = self.touching(k)?;
        } else if t.text == "," && self.next_date_joined(j + 2) && !self.runs_to_a_day(j + 1) {
            k += 1;
            t = self.at(k)?;
        }
        t.digits(2)?;
        if self.date_goes_on(k + 1) || self.is(k + 1, &[":"]) || self.day_of_a_month(k) {
            return None;
        }
        Some(YearRead::of(pivot_year(&t.low, cfg), k + 1))
    }

    /// A word saying which kind of year follows, at token `k`: "FY", "F.Y.", "fiscal year",
    /// "financial year", "tax year", "fiscal" before a number, "CY", "C.Y.", "calendar year". The
    /// basis, and the token after the word. A tax year is the fiscal year, as the rules read it.
    fn year_word(&self, k: usize) -> Option<(Basis, usize)> {
        let low = &*self.at(k)?.low;
        let named = matches!(low, "fiscal" | "financial" | "calendar" | "tax");
        let end = if matches!(low, "fy" | "cy") {
            k + 1
        } else if matches!(low, "f" | "c") && self.is(k + 1, &["."]) && self.is(k + 2, &["y"]) {
            self.past(k + 3, ".") // "F.Y.", "c.y"
        } else if named && self.is(k + 1, &["year"]) {
            k + 2
        } else if named && self.is(k + 1, &["-"]) && self.is(k + 2, &["year"]) {
            k + 3 // "fiscal-year 2024", "tax-year 2024", as the rules take them
        } else if matches!(low, "fiscal" | "financial") && self.number_follows(k + 1) {
            k + 1 // "fiscal 2024", as US filings write it
        } else {
            return None;
        };
        Some((if low.starts_with('c') { Basis::Calendar } else { Basis::Fiscal }, end))
    }

    /// A labelled year at token `k` -- "FY25", "FY 2024-25", "F.Y. 24", "fiscal year 2024", "CY2024"
    /// -- as the year it names, its basis, and the token after it.
    ///
    /// Both calendar years may be written: "FY2024-25" is the fiscal year that starts in 2024, which
    /// is not 2024 where years are named by their end. Unspaced, and not before a month, so "FY24 -
    /// 15 March" stays a range.
    fn label_year(
        &self,
        k: usize,
        cfg: &Config,
        month_may_follow: bool,
    ) -> Step<(i64, Basis, usize)> {
        let Some((basis, j)) = self.year_word(k) else { return Ok(None) };
        let j = self.past_dashes_and_mark(j);
        let Some(t) = self.at(j).filter(|t| t.is_a_year()) else { return Ok(None) };
        let end = j + 1;
        let q = self.past(end + 1, "'"); // the second year: "-25", "-'25"
        let dash = self.touching(end).is_some_and(|t| matches!(t.text, "-" | "/"));
        let two = self.touching(q).filter(|t| t.is_a_year());
        if let Some(two) = two.filter(|_| basis == Basis::Fiscal && dash) {
            let after = q + 1;
            let month_after = self.month(after).is_some()
                || self.is(after, &[",", "of"]) && self.month(after + 1).is_some();
            if month_may_follow || !month_after {
                let span = format!("{}-{}", t.low, two.low);
                let Some(label) = fy_label_of_span(&span, cfg) else {
                    let why = not_one_fiscal_year(&format!("FY{span}"));
                    return Err(Declined { why, end: after });
                };
                return Ok(Some((label, basis, after)));
            }
        }
        Ok(Some((pivot_year(&t.low, cfg), basis, end)))
    }

    /// A quarter or half label at token `k`, after an optional dash: "Q3", "- H1", "3Q".
    fn quarter_follows(&self, k: usize) -> bool {
        let k = self.past(k, "-");
        let (Some(t), Some(next)) = (self.at(k), self.touching(k + 1)) else { return false };
        match &*t.low {
            "q" | "h" => "1234".contains(&*next.low),
            "1" | "2" | "3" | "4" => matches!(&*next.low, "q" | "h"),
            _ => false,
        }
    }

    fn split_year_follows(&self, k: usize) -> bool {
        let after = self.at(k + 3);
        self.touching(k + 1).is_some_and(|t| matches!(t.text, "-" | "/"))
            && self.touching(k + 2).is_some_and(|t| t.digits(2).is_some())
            // Not the start of a longer date -- "2024-03-15" -- nor a range to a day or a month: "15
            // Mar 2024-15 Apr 2024".
            && !after.is_some_and(|t| t.tight && t.is_joint())
            && self.month(k + 3).is_none()
            && self.day(k + 3).is_none()
    }

    /// More of a date at token `i`: a time ("2024 14:30"), a mark and a number touching ("2024-03"),
    /// or a month ("2024 Apr"). Not a mark before a day that has a month of its own: in "15 Mar
    /// 24-20 Apr 24" the dash joins two dates.
    fn date_goes_on(&self, i: usize) -> bool {
        let Some(t) = self.at(i) else { return false };
        if t.text == ":" || self.month(i).is_some() {
            return true;
        }
        t.tight
            && t.is_joint()
            && self.touching(i + 1).is_some_and(Token::opens_with_a_digit)
            && !self.day_of_a_month(i + 1)
    }

    /// A word or mark joining another date at token `i` -- "- 20 April", "to the 20th of April",
    /// "and 20-Apr" -- which the date before it ends at.
    fn next_date_joined(&self, i: usize) -> bool {
        self.is(i, &DATE_JOINS) && self.day_of_a_month(self.past(i + 1, "the"))
    }

    /// Two digits at token `i`, joined to another date, that are a day before that one's: the 24 of
    /// "24-26 December" and "24 and 25 December". Not where that date has its year in two digits as
    /// well, "24 to 28 April, 24": at the end of a clause, or whatever comes after it if it is that
    /// year or one soon after, "24 to 31 Jan, 24 Opening balance".
    fn runs_to_a_day(&self, i: usize) -> bool {
        let j = self.past(i + 2, "the");
        let first = self.at(i).and_then(|t| t.digits(2));
        let (Some(first), Some(second)) = (first, self.day(j)) else { return false };
        if first >= second {
            return false;
        }
        let k = self.past(self.past_joint_or_of(j + 1) + 1, ","); // past the month
        let Some(year) = self.at(k).and_then(|t| t.digits(2)) else { return true };
        !(self.ends_clause(k + 1) || (0..=YEARS_A_SPAN_RUNS).contains(&(year - first)))
    }

    fn past_joint_or_of(&self, j: usize) -> usize {
        let joined = self.is_tight(j, &["-", "/", "."]) || self.is(j, &["of"]);
        if joined {
            j + 1
        } else {
            j
        }
    }

    /// A day at token `i` with its month straight after it -- "20 April", "20-Apr", "20th of April":
    /// the next date beginning, not a year or more of the one before.
    fn day_of_a_month(&self, i: usize) -> bool {
        self.day(i).is_some() && self.month(self.past_joint_or_of(i + 1)).is_some()
    }

    fn ends_clause(&self, i: usize) -> bool {
        self.at(i).is_none_or(|t| matches!(t.text, "." | ";" | ":" | "!" | "?" | ")"))
    }

    fn number_follows(&self, i: usize) -> bool {
        self.at(i).is_some_and(Token::opens_with_a_digit)
    }

    /// The token after the month at `i`, and after a full stop that is the month's: after a short
    /// name -- "Mar. 15", "Sept. 2013" -- or touching the number after it: "FEB.2018". After a full
    /// name and a space it ends a sentence. REGRESSION: "in March. 15 people came" was 15 March, and
    /// "in March. 2024 was good" March 2024.
    fn past_month(&self, i: usize) -> usize {
        let dot = self.is(i + 1, &["."])
            && (!is_full_month_name(&self.toks[i].low) || self.touching(i + 2).is_some());
        if dot {
            i + 2
        } else {
            i + 1
        }
    }

    /// The year after a day's month, at token `j`, however it is written -- ", 2024", "-24", " 24",
    /// "'24", "FY25", "last year". One reading for a day, a run of days and a list of them alike;
    /// none ends at `j`.
    fn year_of_day(&self, j: usize, cfg: &Config) -> std::result::Result<YearRead, Declined> {
        let after = self.year_after(j, cfg, false)?;
        Ok(after.or_else(|| self.two_digit_year(j, cfg)).unwrap_or(YearRead::none(j)))
    }

    /// More of a date at token `k` after days a month was written before -- a month of their own,
    /// "March 15 to 20 April", or a date going on, "March 1 to 03/04/2024".
    fn month_follows(&self, k: usize) -> bool {
        self.date_goes_on(k) || self.is(k, &["of"]) && self.month(k + 1).is_some()
    }

    /// The last day of a run whose join is at token `i` -- "- 20", "to the 20th", or after
    /// "between", "and 20" -- and the token after it.
    fn run_end(&self, i: usize, between: bool) -> Option<(i64, usize)> {
        let joins: &[&str] = if between { &["and"] } else { &RUN_JOINS };
        if !self.is(i, joins) {
            return None;
        }
        let j = self.past(i + 1, "the");
        self.day(j).map(|last| (last, j + 1))
    }

    /// The token after the mark or word that lists another day, at token `i`: ",", ", and", ", &",
    /// "and", "&", "vs", "versus".
    fn list_next(&self, i: usize) -> Option<usize> {
        match &*self.at(i)?.low {
            "," if self.is(i + 1, &["and", "&"]) => Some(i + 2),
            "vs" if self.is_tight(i + 1, &["."]) => Some(i + 2),
            "," | "vs" | "and" | "&" | "versus" => Some(i + 1),
            _ => None,
        }
    }

    /// The tokens of the days listed from token `j`: "15, 16 and 20", "1st & 15th".
    fn listed(&self, j: usize) -> Vec<usize> {
        let next = |&day: &usize| self.list_next(day + 1).filter(|&k| self.day(k).is_some());
        std::iter::successors(Some(j), next).collect()
    }

    /// The token of the last day listed from token `j`, which is the same from every day in the
    /// list. REGRESSION: each number of "1, 2, 1, 2, ..." walked to the end again, and a long column
    /// of them took quadratic time.
    fn last_listed(&mut self, j: usize) -> usize {
        if let Some(last) = self.list_ends[j] {
            return last;
        }
        let days = self.listed(j);
        let last = days[days.len() - 1];
        for day in days {
            self.list_ends[day] = Some(last);
        }
        last
    }

    /// Each listed day a date of its own, in the month and year written once for all.
    fn list_parts(&self, days: &[usize], month: i64, year: YearRead, sure: bool) -> Parts {
        let confidence = if sure { 1.0 } else { 0.8 };
        let last = days.len() - 1;
        let part = |(n, &d): (usize, &usize)| {
            let day = Spec { confidence, ..year.day(month, self.day(d).unwrap_or(0)) };
            (day, d, if n == last { year.end } else { d + 1 }) // month and year go with the last
        };
        days.iter().enumerate().map(part).collect()
    }
}

/// A date read: the rule it stands in for, what it is, with tokens for places, and the token it ends
/// before.
type Got = Step<(&'static str, Reading, usize)>;

fn one(rule: &'static str, spec: Spec, end: usize) -> Got {
    Ok(Some((rule, Reading::One(spec), end)))
}

/// Why a run of days that ends before it starts is refused: "15-1 March" is no run, and neither end
/// on its own is what was meant.
fn day_run(month: i64, first: i64, last: i64, year: YearRead) -> Got {
    if last < first {
        let why = Error::value(format!(
            "a run of days from the {first} back to the {last} ends before it starts"
        ));
        return Err(Declined { why, end: year.end });
    }
    one("day_span", year.run(month, first, last), year.end)
}

/// "15-Mar-2024", "15/Mar/2024", "15MAR2024", "13june2018", "15mar'24" -- all touching -- and a day
/// joined to its month by a mark, its year however it follows: "15-Mar 2024", "15/Mar, 2024", "15.Mar
/// 2024", or none: "15-Mar".
fn dashed_day(p: &mut Pieces, i: usize, cfg: &Config) -> Got {
    const RULE: &str = "dashed_day";
    let Some(day) = p.day(i) else { return Ok(None) };
    let sep = p.touching(i + 1).filter(|t| t.is_joint()).map(|t| t.text);
    let j = if sep.is_some() { i + 2 } else { i + 1 };
    let Some(month) = p.month(j).filter(|_| p.toks[j].tight) else { return Ok(None) };
    let j = j + 1;
    let k = if p.is_tight(j, &[sep.unwrap_or("'")]) { j + 1 } else { j };
    if k > j || sep.is_none() {
        let year = p.touching(k).filter(|t| t.is_a_year());
        if let Some(year) = year.filter(|_| !p.day_of_a_month(k)) {
            let year = YearRead::of(pivot_year(&year.low, cfg), k + 1); // not "15-Mar-20-Apr-2024"
            return one(RULE, year.day(month, day), year.end);
        }
    }
    let Some(sep) = sep else { return Ok(None) };
    let mut end = j;
    if p.is_tight(j, &[sep]) {
        if p.day_of_a_month(j + 1) {
            // "15-March-20-April-2024": the next date begins. REGRESSION: the 15th was lost, and
            // "March-20" read as March 2020.
            return one(RULE, YearRead::none(j).day(month, day), j);
        }
        // "15.Mar. 2024": the month's own full stop, the year after a space. Otherwise
        // "15-Mar-FY24" is not a day with something stranded after it.
        if sep != "." || p.at(j + 1).is_none_or(|t| t.tight) {
            return Ok(None);
        }
        end += 1;
    } else {
        end = p.past_month(j - 1); // "15-Mar. 2024"
    }
    // REGRESSION: "15-Mar 2024" was March 2024, the day lost, and "15-Mar" March alone.
    let year = p.year_of_day(end, cfg)?;
    one(RULE, year.day(month, day), year.end)
}

/// "Mar-15-2024", and "Mar-15 2024", "Mar-15, 2024": a year after it makes the 15 a day. Alone,
/// "Mar-15" is March 2015 -- the dash settles "jan 24" as a month. A slash or a full stop the same:
/// "March/15/2024", "March/15th, 2024", "March.15.24". REGRESSION: the first was nothing, the second
/// three dates, and the third this year's 15 March.
fn dashed_month_day(p: &mut Pieces, i: usize, cfg: &Config) -> Got {
    const RULE: &str = "dashed_month_day";
    let mark = p.touching(i + 1).filter(|t| t.is_joint()).map(|t| t.text);
    let (Some(month), Some(mark), Some(day)) = (p.month(i), mark, p.day(i + 2)) else {
        return Ok(None);
    };
    if let Some(t) = p.touching(i + 4).filter(|_| p.is_tight(i + 3, &[mark])) {
        if !t.is_a_year() {
            return Ok(None);
        }
        return one(RULE, YearRead::of(pivot_year(&t.low, cfg), i + 5).day(month, day), i + 5);
    }
    if !p.toks[i + 2].tight {
        return Ok(None);
    }
    // REGRESSION: "Mar-15 2024" was March 2015, and "Mar-15, 2024" that and 2024 apart.
    let after = p.year_after(i + 3, cfg, false)?;
    let plain = after
        .filter(|y| y.year.is_some() && y.basis.is_none() && p.toks[y.end - 1].digits(4).is_some());
    match plain {
        Some(year) => one(RULE, YearRead { offset: None, ..year }.day(month, day), year.end),
        None => Ok(None),
    }
}

/// "2024 March 15", and with one mark throughout: "2024-Mar-15", "2024/Mar/15". REGRESSION:
/// "2024-Mar-15" was 2024 and March 2015; "2024/Mar/15" nothing.
fn year_month_day(p: &mut Pieces, i: usize, _: &Config) -> Got {
    const RULE: &str = "year_month_day";
    let year = p.at(i).and_then(|t| t.digits(4)).filter(|y| (1900..2100).contains(y));
    let Some(year) = year else { return Ok(None) };
    let sep = p.touching(i + 1).filter(|t| t.is_joint()).map(|t| t.text);
    let mut j = if sep.is_some() { i + 2 } else { i + 1 };
    let month = p.month(j).filter(|_| sep.is_none() || p.toks[j].tight);
    let Some(month) = month else { return Ok(None) };
    j += 1;
    if let Some(sep) = sep {
        if p.is_tight(j, &[sep]) {
            j += 1;
            if p.touching(j).is_none() {
                return Ok(None);
            }
        } else if sep != "." || p.at(j).is_none_or(|t| t.tight) {
            return Ok(None); // "2024.Mar.15" reaches here as "2024.Mar 15": normalize ate the dot
        }
    } else if p.is_tight(j, &["."]) && p.touching(j + 1).is_some() {
        j += 1; // "2024Mar.15": the month's own full stop
    }
    let day = p.day(j);
    if day.is_none() && sep.is_none() && p.toks[j - 1].tight && !p.number_follows(j) {
        // "2024March", "2024Mar": the year and its month run together. REGRESSION: nothing was read,
        // where "2024 March" is March 2024.
        return one(RULE, YearRead::of(year, j).month(month), j);
    }
    let Some(day) = day else { return Ok(None) };
    if p.number_follows(j + 1) || p.is(j + 1, &[":"]) {
        return Ok(None);
    }
    if let Some((last, end)) = p.run_end(j + 1, false) {
        if last >= day && !p.month_follows(end) {
            // "2024 March 15-20". REGRESSION: only the 15th was read, and "2024 March 15th-20th" ran
            // from it to the 20th of this month.
            return one("day_span", YearRead::of(year, end).run(month, day, last), end);
        }
    }
    one(RULE, YearRead::of(year, j + 1).day(month, day), j + 1)
}

/// "15 March 2024", "15th March", "01may 2018", "12 March, 2014", "15 Mar 24".
fn day_month_year(p: &mut Pieces, i: usize, cfg: &Config) -> Got {
    let (Some(day), Some(month)) = (p.day(i), p.month(i + 1)) else { return Ok(None) };
    // "15 Mar. 2024", "15Mar. 24": the month's own full stop. REGRESSION: it stopped the year being
    // read -- and with no year, it was left out of the date, so "15 Mar. - 20 Apr. 2024" was two
    // dates. And "15 Mar 24": the day is filled, so a two-digit number after the month is its year.
    let year = p.year_of_day(p.past_month(i + 1), cfg)?;
    one("day_month_year", year.day(month, day), year.end)
}

/// Days running inside one month, the month written once after the last of them: "15-20 March 2024",
/// "15th to the 20th of March", "15-20Mar-24", "1-15 June FY25". The year is read exactly as a single
/// day's is.
///
/// REGRESSION: a pattern of its own read the year, and knew fewer ways of writing it: "15-20 Mar-24"
/// was this year's March, and "15-20 June FY25" June 2025, the FY dropped.
fn days_month(p: &mut Pieces, i: usize, cfg: &Config) -> Got {
    days_then_month(p, i, cfg, false)
}

fn days_then_month(p: &Pieces, i: usize, cfg: &Config, between: bool) -> Got {
    let Some(first) = p.day(i) else { return Ok(None) };
    let Some((last, k)) = p.run_end(i + 1, between) else { return Ok(None) };
    let k = p.past(k, "of");
    let Some(month) = p.month(k) else { return Ok(None) };
    day_run(month, first, last, p.year_of_day(p.past_month(k), cfg)?)
}

/// The month first, then the days running inside it: "March 15-20, 2024", "Mar. 15th to the 20th",
/// "March 15-20 '24". Not "March 15 to 20 April", which runs across two months and is the range
/// step's, nor "March 1 to 03/04/2024", where a date of its own goes on.
fn month_days(p: &mut Pieces, i: usize, cfg: &Config) -> Got {
    month_then_days(p, i, cfg, false)
}

fn month_then_days(p: &Pieces, i: usize, cfg: &Config, between: bool) -> Got {
    let Some(month) = p.month(i) else { return Ok(None) };
    let j = p.past(p.past_month(i), "the");
    let first = p.day(j).filter(|_| !p.toks[j].tight); // "Mar-15-20" is a day of 2020
    let Some(first) = first else { return Ok(None) };
    let Some((last, k)) = p.run_end(j + 1, between) else { return Ok(None) };
    if p.month_follows(k) {
        return Ok(None);
    }
    let after = p.year_after(k, cfg, true)?;
    if after.is_none() && (p.number_follows(k) || p.is(k, &[":"])) {
        return Ok(None); // "March 1-15 20" is nobody's
    }
    day_run(month, first, last, after.unwrap_or(YearRead::none(k)))
}

/// "between 15 and 20 March 2024", "between the 15th and the 20th of March", "between March 15 and
/// 20, 2024" -- the one place "and" joins two days into a run. REGRESSION: with "the" before each
/// day, only the 20th was read.
fn between_days(p: &mut Pieces, i: usize, cfg: &Config) -> Got {
    let j = p.past(i + 1, "the");
    Ok(match days_then_month(p, j, cfg, true)? {
        None => month_then_days(p, j, cfg, true)?,
        found => found,
    })
}

/// Days sharing the month written after the last of them: "15, 16 and 20 March 2024", "1st & 15th of
/// Mar-24". Each is a date of its own, its year read as a single day's is. A bare first number may be
/// a count -- "the top 3 and 15 March" -- where a suffix settles it. REGRESSION: a pattern of its own
/// read the year, and "15, 16 and 20 March-2024" made the 20th run to the end of 2024.
fn days_list(p: &mut Pieces, i: usize, cfg: &Config) -> Got {
    if p.day(i).is_none() {
        return Ok(None);
    }
    let last = p.last_listed(i);
    if last == i {
        return Ok(None);
    }
    let k = p.past(last + 1, "of");
    let Some(month) = p.month(k) else { return Ok(None) };
    let days = p.listed(i);
    if i >= 2 && p.is(i - 1, &[","]) && p.month(i - 2).is_some() {
        // After a month and a comma a number may be a count, "on 15 Mar, 24 and 2 April", but not
        // where the days run on in order: "5 December, 24, 25 and 26 December".
        if days.windows(2).any(|w| p.day(w[0]) >= p.day(w[1])) {
            return Ok(None);
        }
    }
    let year = p.year_of_day(p.past_month(k), cfg)?;
    let parts = p.list_parts(&days, month, year, !p.toks[i].is_number());
    Ok(Some(("day_list", Reading::Several(parts), year.end)))
}

/// The month first, then the days: "March 1, 5 and 9, 2024", "Mar 1 & 15". A bare last number only
/// before a year, a stop or the end -- in "March 1 and 15 customers" the 15 is a count -- and not
/// before a month: "March 1 and 15 April" lists two dates.
fn month_days_list(p: &mut Pieces, i: usize, cfg: &Config) -> Got {
    let Some(month) = p.month(i) else { return Ok(None) };
    let j = p.past_month(i);
    if p.day(j).is_none() || p.toks[j].tight {
        return Ok(None);
    }
    let days = p.listed(j);
    let last = days[days.len() - 1];
    let k = last + 1;
    if days.len() < 2 || p.month_follows(k) {
        return Ok(None);
    }
    let after = p.year_after(k, cfg, true)?;
    if after.is_none() && p.toks[last].is_number() && !(p.ends_clause(k) || p.is(k, &[","])) {
        return Ok(None);
    }
    let year = after.unwrap_or(YearRead::none(k));
    let mut parts = p.list_parts(&days, month, year, true);
    parts[0].1 = i; // the month is written with the first day
    Ok(Some(("day_list", Reading::Several(parts), year.end)))
}

/// "March 15, 2024", "March 15 2024", "March the 15th", "Jan 1st 2024", "jan 24".
fn month_day_year(p: &mut Pieces, i: usize, cfg: &Config) -> Got {
    const RULE: &str = "month_day_year";
    let Some(month) = p.month(i) else { return Ok(None) };
    let mut j = p.past_month(i); // "Mar. 15"
    if p.is(j, &["the"]) {
        j += 1;
        let nth = |t: &Token| ["st", "nd", "rd", "th"].iter().any(|e| t.low.ends_with(e));
        if !p.at(j).is_some_and(nth) {
            return Ok(None);
        }
    }
    let Some(token) = p.at(j) else { return Ok(None) };
    let Some((_, digits, ending)) = day_digits(&token.low) else { return Ok(None) };
    let bare_two = digits == 2 && !ending;
    let a_year = || YearRead::of(pivot_year(&token.low, cfg), j + 1).month(month);
    let more = p.number_follows(j + 1) || p.is(j + 1, &[":"]);
    let Some(day) = p.day(j) else {
        // "jan 87": above 31, a bare two-digit number after a month can only be its year.
        return if bare_two && !more { one(RULE, a_year(), j + 1) } else { Ok(None) };
    };
    if let Some(year) = p.year_after(j + 1, cfg, true)? {
        return one(RULE, year.day(month, day), year.end);
    }
    let alone = YearRead::none(j + 1).day(month, day);
    let hour = p.at(j + 1).is_some_and(|t| t.is_number() && t.low.chars().count() <= 2);
    if hour && p.is_tight(j + 2, &[":"]) && p.touching(j + 3).is_some_and(Token::is_number) {
        // "Mar 15 14:30:00", the start of every syslog line: the day, and the time is the
        // timestamp's own -- nothing left unread.
        return one("syslog", alone, j + 1);
    }
    if more {
        return Ok(None); // "March 1 15" is nobody's
    }
    if bare_two && cfg.month_number == MonthNumber::Year {
        return one(RULE, a_year(), j + 1);
    }
    one(RULE, alone, j + 1)
}

/// "January first, 2024" -- only before a year or the end of a clause.
fn month_ordinal_word(p: &mut Pieces, i: usize, cfg: &Config) -> Got {
    let Some(month) = p.month(i) else { return Ok(None) };
    let j = p.past(i + 1, "the");
    let Some(day) = p.at(j).and_then(|t| word_ordinal(&t.low)) else { return Ok(None) };
    let after = p.year_after(j + 1, cfg, false)?;
    let ends = p.ends_clause(j + 1) || p.is(j + 1, &[","]) && p.ends_clause(j + 2);
    if after.is_none() && !ends {
        return Ok(None);
    }
    let year = YearRead { basis: None, ..after.unwrap_or(YearRead::none(j + 1)) };
    one("month_ordinal_word", year.day(month, day), year.end)
}

/// "March 2024", "June, 2013", "March of 2024", "Mar'24", "June' 2018", "Mar-24", "Mar/24", "June
/// FY25", "March last year". A slash settles "Mar/24" as a month as a hyphen does: REGRESSION -- it
/// was nothing, where "Mar/2024" and "Q3/24" were read.
fn month_year(p: &mut Pieces, i: usize, cfg: &Config) -> Got {
    const RULE: &str = "month_year";
    let Some(month) = p.month(i) else { return Ok(None) };
    if p.is_tight(i + 1, &["-", "/"]) {
        let touching = p.touching(i + 2);
        if let Some(t) = touching.filter(|t| t.is_a_year()) {
            let year = YearRead::of(pivot_year(&t.low, cfg), i + 3);
            return one("dashed_month", year.month(month), year.end);
        }
        let label = p.label_year(i + 2, cfg, false)?.filter(|_| touching.is_some());
        if let Some((year, basis, end)) = label {
            // "Jun-FY25"
            let year = YearRead { basis: Some(basis), ..YearRead::of(year, end) };
            return one(RULE, year.month(month), end);
        }
    }
    let past = p.past_month(i);
    let j = if past == i + 2 && p.number_follows(past) { past } else { i + 1 }; // "FEB.2018"
    match p.year_after(j, cfg, false)? {
        Some(year) => one(RULE, year.month(month), year.end),
        None => Ok(None),
    }
}

fn month_alone(p: &mut Pieces, i: usize, _: &Config) -> Got {
    match p.month(i) {
        Some(month) => one("month", YearRead::none(i + 1).month(month), i + 1),
        None => Ok(None),
    }
}

/// "FY25 June", "FY2024-25 March" -- the fiscal year first, then the month inside it -- and the same
/// run together or with a calendar year: "FY24March", "FY2024-25March", "CY2024Mar". REGRESSION: run
/// together, the first was nothing and the second a span from FY2024 to the 25th of March. Not "may":
/// in "FY25 may see growth" it is a verb.
fn fy_month(p: &mut Pieces, i: usize, cfg: &Config) -> Got {
    let Some((year, basis, end)) = p.label_year(i, cfg, true)? else { return Ok(None) };
    let Some(month) = p.month(end).filter(|_| p.toks[end].low != "may") else { return Ok(None) };
    if basis == Basis::Calendar && !p.toks[end].tight {
        return Ok(None); // "CY2024 March", spaced, is the join step's, as "2024 March" is
    }
    let year = YearRead { basis: Some(basis), ..YearRead::of(year, end + 1) };
    one("fy_month", year.month(month), end + 1)
}

/// The rule that a reader reads for, and the reader. What it declines goes under that name too.
type Readers = &'static [(&'static str, fn(&mut Pieces, usize, &Config) -> Got)];

// In priority order, by what the date opens with -- only those readers are tried. A weekday in front
// -- "Friday, 15 March" -- is left to the join step, which already handles "last Friday, 15 March" as
// well.
const OPENING_WITH_A_NUMBER: Readers = &[
    ("day_span", days_month),
    ("day_list", days_list),
    ("dashed_day", dashed_day),
    ("year_month_day", year_month_day),
    ("day_month_year", day_month_year),
];
const OPENING_WITH_A_MONTH: Readers = &[
    ("day_span", month_days),
    ("day_list", month_days_list),
    ("dashed_month_day", dashed_month_day),
    ("month_day_year", month_day_year),
    ("month_ordinal_word", month_ordinal_word),
    ("month_year", month_year),
    ("month", month_alone),
];
const OPENING_WITH_A_YEAR_WORD: Readers = &[("fy_month", fy_month)];
const OPENING_WITH_BETWEEN: Readers = &[("day_span", between_days)];

/// A date found: the rule it stands in for, what it is or why it is declined, and where it is in the
/// text. A list of days is several specs, each with its own place in the text.
#[derive(Clone)]
pub struct Found {
    pub rule: &'static str,
    pub read: Result<Reading>,
    pub start: usize,
    pub end: usize,
}

/// The day-month-year dates of one text, asked for in order from any position.
///
/// The scanner for every other rule and this reader take turns, leftmost first, exactly as one
/// alternation would: so either has to be able to start again wherever the other stopped. What each
/// token opens is worked out once and kept.
pub struct Reader<'t> {
    p: Pieces<'t>,
    cfg: &'t Config,
    opens: Vec<Option<Option<Found>>>,
}

impl<'t> Reader<'t> {
    pub fn new(text: &'t str, cfg: &'t Config) -> Reader<'t> {
        // A text that names no month has nothing here to read.
        let toks = if names_a_month(text) { tokenize(text) } else { vec![] };
        Reader { opens: vec![None; toks.len()], p: Pieces::new(toks), cfg }
    }

    /// The first date that starts at or after `pos`.
    pub fn next_date(&mut self, pos: usize) -> Option<Found> {
        let first = self.p.toks.partition_point(|t| t.start < pos);
        for i in first..self.p.toks.len() {
            if self.opens[i].is_none() {
                self.opens[i] = Some(self.open(i));
            }
            if let Some(Some(found)) = &self.opens[i] {
                return Some(found.clone());
            }
        }
        None
    }

    fn open(&mut self, i: usize) -> Option<Found> {
        let p = &mut self.p;
        let t = &p.toks[i];
        // Only a number, a month or a fiscal-year word can open one of these dates; most words are
        // none of them.
        let readers = if t.opens_with_a_digit() {
            OPENING_WITH_A_NUMBER
        } else if p.months[i].is_some() {
            OPENING_WITH_A_MONTH
        } else {
            match &*t.low {
                "fy" | "f" | "fiscal" | "financial" | "tax" | "cy" | "c" | "calendar" => {
                    OPENING_WITH_A_YEAR_WORD
                }
                "between" => OPENING_WITH_BETWEEN,
                _ => return None,
            }
        };
        // A word boundary, as every rule opens with: not the "123" of "abc123".
        if t.tight && i > 0 && p.toks[i - 1].low.ends_with(|c| c != '_' && is_word(c)) {
            return None;
        }
        let start = t.start;
        for (rule, reader) in readers {
            match reader(p, i, self.cfg) {
                Ok(None) => {}
                Ok(Some((rule, read, end))) => {
                    let place = |&(_, lo, hi): &(Spec, usize, usize)| {
                        (p.toks[lo].start, p.toks[hi - 1].end)
                    };
                    let read = match read {
                        Reading::One(spec) => Reading::One(spec),
                        Reading::Several(parts) => {
                            let placed = parts.into_iter().map(|part| {
                                let (lo, hi) = place(&part);
                                (part.0, lo, hi)
                            });
                            Reading::Several(placed.collect())
                        }
                    };
                    return Some(Found { rule, read: Ok(read), start, end: p.toks[end - 1].end });
                }
                Err(no) => {
                    let end = p.toks[no.end - 1].end;
                    return Some(Found { rule, read: Err(no.why), start, end });
                }
            }
        }
        None
    }
}
