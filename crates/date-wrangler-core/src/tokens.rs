#![allow(unused_imports)] // until the readers are here
use crate::text::Text;
use crate::text::{any_of, joined, pattern, text};
use crate::vocab::MONTHS;

/// A number with its ordinal suffix ("1st", unless letters run on -- but a month name may:
/// "15thMarch"), a number, a word, or one mark. The suffix is never optional in the first
/// branch: an optional one let the number give back a digit, and "15MAR2024" came out as 1,
/// 5, MAR. REGRESSION: "15thMarch 2024" was "15" and "thMarch", and nothing was read.
/// The months' names, the longest first.
pub static MONTH_ALT: Text = Text::new(|| {
    let mut names: Vec<&str> = MONTHS.iter().map(|m| m.0).collect();
    names.sort_by_key(|w| std::cmp::Reverse(w.len()));
    names.join("|")
});

pattern! { LEX (i) = r"\d+(?:st|nd|rd|th)(?:(?![a-z])|(?=(?:{MONTH_ALT})(?![a-z])))|\d+|[a-z]+|\S" }
pattern! {
    /// Every date of this family names a month -- "15 March", "Mar-24", "FY25 June", and the
    /// "MAR" of "15MAR2024", where digits touch it -- so text without one holds none, and is
    /// not split into tokens at all. Most questions with a date in them have no month name:
    /// "Q1 2024", "from 2012 to 2013".
    MAY_HOLD (i) = r"(?:(?<![a-z])|(?<=\d(?:st|nd|rd|th)))(?:{MONTH_ALT})(?:(?![a-z])|(?=[fc]y(?![a-z])))"
}
pattern! { DAY = r"(\d{{1,2}})(st|nd|rd|th)?" }
