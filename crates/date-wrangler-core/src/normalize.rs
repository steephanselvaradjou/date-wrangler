//! Typographic variants as they are typed, with a map back to the original text.
//!
//! Editors write `-` as an en dash and `'24` with a curly apostrophe, and spreadsheets paste spaces
//! that do not break. None of that should decide whether a date is read.

use std::borrow::Cow;

use crate::fold::fold;
use crate::text::Text;
use crate::text::{back, pattern};
use crate::vocab::UNIT_WORDS;
use crate::vocab::{ANY_OF_MONTHS, ANY_OF_UNIT_WORDS};

pattern! {
    /// The full stop of an abbreviated month before a number: "Sept. 2013", "Mar. 15",
    /// "FEB.2018". It becomes a space -- the same length, so every offset still holds -- and
    /// only before a number, so a month that ends a sentence keeps its full stop. Or before
    /// what joins it to the next date -- a comma, "&", a spaced dash, or a word in lower case,
    /// as no sentence opens: "Mar. - Apr. 2024", "15 of Mar. to 20 of Apr.". REGRESSION: the
    /// full stop parted them, and the first was this year's or lost. A dash touching it only
    /// before the next month or a day of it -- "Mar.-Apr.", "15 of Mar.-20 of Apr." -- since
    /// "Mar.-2024" is March 2024, and spaced it would be a span.
    ABBREV_DOT (i) =
        r"\b(jan|feb|mar|apr|jun|jul|aug|sept?|oct|nov|dec)\."
        r"(?=\s*,?\s*'?\d|\s*[,&]|\s+-|\s+(?-i:to|till|until|through|thru|and|or|vs|versus)\b"
        r"|-(?:\d{{1,2}}(?:st|nd|rd|th)?[\s-]*(?:of\s+)?)?{ANY_OF_MONTHS}\b)"
}
pattern! {
    /// A digit that touches a letter, or is a hyphen away: with none there is no such count, and
    /// this is much the quicker to look for.
    TOUCHES_A_LETTER = r"\d-?[A-Za-z]"
}
/// A count written against its unit -- "3months", "5days", "2wks" -- or joined to it by a
/// hyphen, as an adjective: "12-month", "3-day". Read as if spaced, so every rule that
/// counts reads them ("last 3months", "3mos ago", "trailing 12-month") without each one
/// spelling out the joint. Not "half": "2half" is nobody's, and "2 half" would be H2.
static COUNTED: Text = Text::new(|| {
    let units = UNIT_WORDS.iter().map(|u| u.0).filter(|w| !["half", "halves"].contains(w));
    let shorter = [
        "hours", "hour", "hrs", "hr", "minutes", "minute", "mins", "min", "seconds", "second",
        "secs", "sec",
    ];
    let mut all: Vec<&str> = units.chain(shorter).collect();
    all.sort_by_key(|w| std::cmp::Reverse(w.len()));
    all.join("|")
});
pattern! {
    /// A count written against its unit -- "3months", "5days", "2wks" -- or joined to it by a
    /// hyphen, as an adjective: "12-month", "3-day". Read as if spaced, so every rule that
    /// counts reads them ("last 3months", "3mos ago", "trailing 12-month") without each one
    /// spelling out the joint. Not "half": "2half" is nobody's, and "2 half" would be H2.
    COUNT_UNIT (i) = r"\b(\d{{1,4}})(-?)(?=(?:{COUNTED})\b)"
}

pattern! {
    /// A number that is a unit's own, not a count of the next one: the 3 of "week 3-week 5",
    /// whose hyphen runs to week 5. REGRESSION: it was read as "3 weeks", and the run split.
    /// The blanks after the optional "#" belong to it: "\s*(?:#)?\s*" tries every split of a run
    /// of blanks between the two, and so costs its length squared.
    NUMBERED_UNIT (i) = r"\b(?:{ANY_OF_UNIT_WORDS})s?\s*(?:(?:#|no\.?|num(?:ber)?\.?)\s*)?$"
}

/// A mark or a space as a date writes it. What cannot be seen is left out: it has no meaning here,
/// and would break a month's name in two.
fn plain(c: char) -> Option<&'static str> {
    Some(match c {
        // Hyphens, dashes and the minus sign: "Q1 \u{2013} Q2".
        '\u{2010}'..='\u{2015}' | '\u{2212}' => "-",
        // Curly quotes: "q1 \u{2019}24".
        '\u{2018}' | '\u{2019}' | '\u{201b}' => "'",
        '\u{a0}' | '\u{202f}' | '\u{2007}' => " ",
        '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{feff}' => "",
        _ => return None,
    })
}

/// The text that the rules read, and where each part of it stands in the text as it was given.
pub struct Normalized<'t> {
    pub text: Cow<'t, str>,
    pub original: &'t str,
    /// For each byte of `text`, where its character begins and ends in `original`. None if
    /// nothing has moved, as in most texts.
    places: Option<Vec<(usize, usize)>>,
}

impl Normalized<'_> {
    /// Where a part of `text` is in the original.
    pub fn to_original(&self, start: usize, end: usize) -> (usize, usize) {
        let Some(places) = &self.places else { return (start, end) };
        if places.is_empty() {
            return (0, 0);
        }
        let start = start.min(places.len());
        let end = end.min(places.len()).max(start);
        let Some(first) = places.get(start) else {
            return (self.original.len(), self.original.len());
        };
        (first.0, if end > start { places[end - 1].1 } else { first.0 })
    }

    /// The original text of a part of `text`.
    pub fn slice_original(&self, start: usize, end: usize) -> &str {
        let (start, end) = self.to_original(start, end);
        &self.original[start..end]
    }
}

/// `text` with the variants that editors and spreadsheets write as a date is typed: `-` for a
/// dash, `'24` for a curly quote, a space for one that does not break.
pub fn normalize(text: &str) -> Normalized<'_> {
    if text.is_ascii() {
        let body = undot(text);
        if !TOUCHES_A_LETTER.is_in(&body) || !COUNT_UNIT.is_in(&body) {
            return Normalized { text: body, original: text, places: None };
        }
        let places = (0..text.len()).map(|i| (i, i + 1)).collect();
        let (body, places) = space_counts(&body, places);
        return Normalized { text: Cow::Owned(body), original: text, places: Some(places) };
    }
    let mut body = String::with_capacity(text.len());
    let mut places = Vec::with_capacity(text.len());
    let mut folded = String::new();
    for (i, c) in text.char_indices() {
        match plain(c) {
            Some(plain) => body.push_str(plain),
            None => {
                folded.clear();
                fold(c, &mut folded);
                for c in folded.chars() {
                    match plain(c) {
                        Some(plain) => body.push_str(plain),
                        None => body.push(c),
                    }
                }
            }
        }
        places.resize(body.len(), (i, i + c.len_utf8()));
    }
    let (body, places) = space_counts(&undot(&body), places);
    Normalized { text: Cow::Owned(body), original: text, places: Some(places) }
}

/// The full stop of a short month's name as a space, which keeps every place.
fn undot(text: &str) -> Cow<'_, str> {
    if !text.contains('.') {
        return Cow::Borrowed(text);
    }
    ABBREV_DOT.replace_with(text, |found| format!("{} ", found.get(1).unwrap_or("")))
}

/// `text` with a space between each count and its unit. A hyphen becomes the space and keeps its
/// place; a space put in where there was none stands for no character of the original.
fn space_counts(text: &str, places: Vec<(usize, usize)>) -> (String, Vec<(usize, usize)>) {
    let mut out = String::with_capacity(text.len() + 8);
    let mut moved = Vec::with_capacity(text.len() + 8);
    let mut last = 0;
    for found in COUNT_UNIT.all(text) {
        let (hyphen, cut) = (found.get(2) == Some("-"), found.span(1).map_or(0, |s| s.1));
        // Only the words just before the number can make it a unit's own -- "fortnights no." is
        // the longest -- so only they are searched, or a long text costs the square of its length.
        let near = back(text, found.start(), 24);
        if hyphen && NUMBERED_UNIT.search(&text[..found.start()], near).is_some() {
            continue;
        }
        out.push_str(&text[last..cut]);
        moved.extend_from_slice(&places[last..cut]);
        out.push(' ');
        let (start, end) = places[cut];
        moved.push((start, if hyphen { end } else { start }));
        last = cut + usize::from(hyphen);
    }
    out.push_str(&text[last..]);
    moved.extend_from_slice(&places[last..]);
    (out, moved)
}
