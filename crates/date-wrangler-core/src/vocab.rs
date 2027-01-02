//! The words that dates are written with, and the numbers that go with them.
//!
//! Cardinals and ordinals are lists of their own on purpose, and [`find_month`] matches whole
//! words only.

use crate::fold::{digit, number};
use crate::text::Text;
use crate::text::{any_of, joined};
use crate::types::Grain;

/// Words with a number each, in the order in which they are written here.
pub type Numbers = &'static [(&'static str, i64)];

/// The number of `word` in `list`.
pub fn number_of(list: Numbers, word: &str) -> Option<i64> {
    list.iter().find(|(w, _)| *w == word).map(|(_, n)| *n)
}

fn names(list: Numbers) -> impl Iterator<Item = &'static str> {
    list.iter().map(|(word, _)| *word)
}

pub static MONTHS: Numbers = &[
    ("january", 1),
    ("jan", 1),
    ("february", 2),
    ("feb", 2),
    ("march", 3),
    ("mar", 3),
    ("april", 4),
    ("apr", 4),
    ("may", 5),
    ("june", 6),
    ("jun", 6),
    ("july", 7),
    ("jul", 7),
    ("august", 8),
    ("aug", 8),
    ("september", 9),
    ("sept", 9),
    ("sep", 9),
    ("october", 10),
    ("oct", 10),
    ("november", 11),
    ("nov", 11),
    ("december", 12),
    ("dec", 12),
];

/// Month names for output.
pub static MONTH_DISPLAY: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

pub static CARDINALS: Numbers = &[
    ("one", 1),
    ("two", 2),
    ("three", 3),
    ("four", 4),
    ("five", 5),
    ("six", 6),
    ("seven", 7),
    ("eight", 8),
    ("nine", 9),
    ("ten", 10),
    ("eleven", 11),
    ("twelve", 12),
    // "a month ago" is one month ago. Nobody writes "one month ago" out loud.
    ("a", 1),
    ("an", 1),
];
static TEENS: Numbers = &[
    ("thirteen", 13),
    ("fourteen", 14),
    ("fifteen", 15),
    ("sixteen", 16),
    ("seventeen", 17),
    ("eighteen", 18),
    ("nineteen", 19),
];
static TENS: Numbers = &[
    ("twenty", 20),
    ("thirty", 30),
    ("forty", 40),
    ("fifty", 50),
    ("sixty", 60),
    ("seventy", 70),
    ("eighty", 80),
    ("ninety", 90),
];

pub static ORDINALS: Numbers = &[
    ("first", 1),
    ("1st", 1),
    ("second", 2),
    ("2nd", 2),
    ("third", 3),
    ("3rd", 3),
    ("fourth", 4),
    ("4th", 4),
    ("fifth", 5),
    ("5th", 5),
    ("sixth", 6),
    ("6th", 6),
    ("seventh", 7),
    ("7th", 7),
    ("eighth", 8),
    ("8th", 8),
    ("ninth", 9),
    ("9th", 9),
    ("tenth", 10),
    ("10th", 10),
    ("eleventh", 11),
    ("11th", 11),
    ("twelfth", 12),
    ("12th", 12),
    // Days of a month, written out: "January first", "the twenty-first of March".
    ("thirteenth", 13),
    ("fourteenth", 14),
    ("fifteenth", 15),
    ("sixteenth", 16),
    ("seventeenth", 17),
    ("eighteenth", 18),
    ("nineteenth", 19),
    ("twentieth", 20),
    ("twenty-first", 21),
    ("twenty-second", 22),
    ("twenty-third", 23),
    ("twenty-fourth", 24),
    ("twenty-fifth", 25),
    ("twenty-sixth", 26),
    ("twenty-seventh", 27),
    ("twenty-eighth", 28),
    ("twenty-ninth", 29),
    ("thirtieth", 30),
    ("thirty-first", 31),
];

/// Decades by name. Not "the twenties" or "the teens": both now mean two different decades.
pub static DECADE_WORDS: Numbers = &[
    ("noughties", 2000),
    ("thirties", 1930),
    ("forties", 1940),
    ("fifties", 1950),
    ("sixties", 1960),
    ("seventies", 1970),
    ("eighties", 1980),
    ("nineties", 1990),
];

/// Weekday names, Monday being 0.
pub static WEEKDAYS: Numbers = &[
    ("monday", 0),
    ("mon", 0),
    ("tuesday", 1),
    ("tue", 1),
    ("tues", 1),
    ("wednesday", 2),
    ("wed", 2),
    ("weds", 2),
    ("thursday", 3),
    ("thu", 3),
    ("thur", 3),
    ("thurs", 3),
    ("friday", 4),
    ("fri", 4),
    ("saturday", 5),
    ("sat", 5),
    ("sunday", 6),
    ("sun", 6),
];

/// For display, Monday first.
pub static WEEKDAY_DISPLAY: [&str; 7] =
    ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/// Words that name how long a period is.
pub static UNIT_WORDS: &[(&str, Grain)] = &[
    ("day", Grain::Day),
    ("days", Grain::Day),
    ("week", Grain::Week),
    ("weeks", Grain::Week),
    ("wk", Grain::Week),
    ("wks", Grain::Week),
    ("fortnight", Grain::Week),
    ("fortnights", Grain::Week),
    ("month", Grain::Month),
    ("months", Grain::Month),
    ("mo", Grain::Month),
    ("mos", Grain::Month),
    ("mth", Grain::Month),
    ("mths", Grain::Month),
    ("mnth", Grain::Month),
    ("mnths", Grain::Month),
    ("dys", Grain::Day),
    ("quarter", Grain::Quarter),
    ("quarters", Grain::Quarter),
    ("qtr", Grain::Quarter),
    ("qtrs", Grain::Quarter),
    ("half", Grain::Half),
    ("halves", Grain::Half),
    ("year", Grain::Year),
    ("years", Grain::Year),
    ("yr", Grain::Year),
    ("yrs", Grain::Year),
    ("decade", Grain::Year),
    ("decades", Grain::Year),
];

/// Units that are several of the grain they stand for, so "a fortnight" is two weeks without
/// being a grain of its own. "the past decade" is the last ten years, as "the past 10 years" is.
pub static UNIT_SCALE: Numbers =
    &[("fortnight", 2), ("fortnights", 2), ("decade", 10), ("decades", 10)];

pub static PAST_WORDS: &[&str] =
    &["preceding", "previous", "trailing", "rolling", "prior", "prev.", "past", "prev", "last"];
pub static FUTURE_WORDS: &[&str] = &["forthcoming", "following", "upcoming", "coming", "next"];

pub static ANY_OF_MONTHS: Text = Text::new(|| any_of(names(MONTHS)));
pub static ANY_OF_MONTH_NAMES: Text = Text::new(|| any_of(names(MONTHS)));
pub static ANY_OF_ORDINALS: Text = Text::new(|| any_of(names(ORDINALS)));
pub static ANY_OF_DECADE_WORDS: Text = Text::new(|| any_of(names(DECADE_WORDS)));
pub static ANY_OF_WEEKDAYS: Text = Text::new(|| any_of(names(WEEKDAYS)));
pub static ANY_OF_WEEKDAY_NAMES: Text = Text::new(|| any_of(names(WEEKDAYS)));
pub static ANY_OF_UNIT_WORDS: Text = Text::new(|| any_of(UNIT_WORDS.iter().map(|u| u.0)));
pub static ANY_OF_UNIT_SCALE: Text = Text::new(|| any_of(names(UNIT_SCALE)));
pub static ANY_OF_PAST_WORDS: Text = Text::new(|| any_of(PAST_WORDS.iter().copied()));
pub static ANY_OF_FUTURE_WORDS: Text = Text::new(|| any_of(FUTURE_WORDS.iter().copied()));

static TENS_WORDS: Text = Text::new(|| joined(names(TENS), "|", String::from));
static TEENS_WORDS: Text = Text::new(|| joined(names(TEENS), "|", String::from));

text! { DIGITS = "(?:one|two|three|four|five|six|seven|eight|nine)" }
text! {
    UNDER_A_HUNDRED =
        r"(?:(?:{TENS_WORDS})(?:[\s-]{DIGITS}\b)?|{TEENS_WORDS}|ten|eleven|twelve|{DIGITS})"
}

text! {
    /// A count in words: "three", "fifteen", "twenty-five", "a hundred", "one hundred and eighty".
    COUNT_WORDS = r"(?:(?:an?|{DIGITS})\s+hundred(?:\s+(?:and\s+)?{UNDER_A_HUNDRED}\b)?|{UNDER_A_HUNDRED}|an?)"
}
text! {
    /// "business day", "working days", "trading day". Weekend and holidays come from config.
    BUSINESS_DAY_WORD = "(?:business|working|trading|work|biz)"
}
text! {
    /// "business days", "working days", "biz days", "business-days", "workdays", "bus. days".
    BUSINESS_DAYS = r"(?:{BUSINESS_DAY_WORD}[\s-]+days?|workdays?|bus\.\s*days?)"
}
pattern! {
    /// "a couple of weeks ago": two, as it is read in practice; "a few" stays vague. Kept out
    /// of CARDINALS, which open a dozen rules: in it, every word starting with "c" -- in every
    /// text -- became a place each of them had to be tried.
    COUPLE (i) = r"(?:a\s+)?couple\s+of"
}
pattern! { MONTH_RE (i) = r"\b{ANY_OF_MONTH_NAMES}\b" }

/// The month named in `text` as a whole word: "maybe" has no May in it.
pub fn find_month(text: &str) -> Option<i64> {
    let found = MONTH_RE.search(text, 0)?;
    number_of(MONTHS, &found.whole().to_lowercase())
}

/// A count: "three", "3", "twenty-five".
pub fn word_to_int(text: &str) -> Option<i64> {
    let low = text.trim().to_lowercase();
    if let Some(number) = number_of(CARDINALS, &low).or_else(|| number(&low)) {
        return Some(number);
    }
    if COUPLE.is_all(&low) {
        return Some(2);
    }
    sum_of_words(&low)
}

/// "twenty-five" is 25, and "one hundred and eighty" 180. None for anything else.
fn sum_of_words(low: &str) -> Option<i64> {
    if let Some((hundreds, rest)) = low.split_once("hundred") {
        let count = number_of(CARDINALS, hundreds.trim())?;
        let rest = rest.trim();
        let rest = rest.strip_prefix("and ").unwrap_or(rest).trim();
        let below = if rest.is_empty() { 0 } else { word_to_int(rest)? };
        return Some(count * 100 + below);
    }
    if let Some(teen) = number_of(TEENS, low) {
        return Some(teen);
    }
    let spaced = low.replace('-', " ");
    let (tens, ones) = spaced.split_once(' ').unwrap_or((&spaced, ""));
    let tens = number_of(TENS, tens)?;
    match ones {
        "" => Some(tens),
        "a" | "an" => None,
        ones => Some(tens + number_of(CARDINALS, ones)?),
    }
}

/// A place in an order: "third", "3rd" or "3".
pub fn ordinal_to_int(text: &str) -> Option<i64> {
    let low = text.trim().to_lowercase();
    number_of(ORDINALS, &low).or_else(|| {
        let ending = ["st", "nd", "rd", "th"].iter().find_map(|e| low.strip_suffix(e));
        number(ending.filter(|n| n.ends_with(|c| digit(c).is_some())).unwrap_or(&low))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_is_read_in_words() {
        for (words, count) in [
            ("three", 3),
            ("thirteen", 13),
            ("twenty-five", 25),
            ("ninety nine", 99),
            ("a hundred", 100),
            ("one hundred and eighty", 180),
            ("two hundred five", 205),
        ] {
            assert_eq!(word_to_int(words), Some(count), "{words}");
        }
        for words in ["twenty-a", "hundred", "one hundred and many", "many"] {
            assert_eq!(word_to_int(words), None, "{words}");
        }
    }
}
