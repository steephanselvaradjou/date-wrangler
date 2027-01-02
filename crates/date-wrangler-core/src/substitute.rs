//! Dates written into the text that they were read from.

use std::collections::{HashMap, HashSet};

use crate::config::Config;
use crate::date::Date;
use crate::pattern::{is_word, Hay};
use crate::text::{back, is_space};
use crate::types::{DateMatch, DateRange};
use crate::wrangler::parse;

/// A match below this is left as it was typed, unless you say otherwise: one read only in part.
pub const MIN_CONFIDENCE: f64 = 0.6;

/// Matches of the text and what is asked for of them.
#[derive(Clone, Copy, Debug)]
pub struct Rewrite {
    /// A match below this stays as it was typed. 0 rewrites all, 0.75 leaves a period without a year
    /// alone, and 0.9 a bare year too.
    pub min_confidence: f64,
    /// Keep the phrase and put its dates after it in brackets: "Q4 (October 2026 to December 2026)".
    /// A phrase that says what the brackets would is left alone, and so is one with dates in brackets
    /// after it already, so that doing it again adds nothing.
    pub keep_text: bool,
}

impl Default for Rewrite {
    fn default() -> Rewrite {
        Rewrite { min_confidence: MIN_CONFIDENCE, keep_text: false }
    }
}

/// `text` with each date in it written by `render`, such as
/// [`format_range`](crate::format_range). Nothing else changes. An error of `render` ends it.
pub fn substitute<E>(
    text: &str,
    today: Date,
    cfg: &Config,
    how: Rewrite,
    render: impl Fn(&DateRange) -> Result<String, E>,
) -> Result<String, E> {
    let mut out = String::with_capacity(text.len() * 2);
    let mut at = 0;
    for edit in edits(text, today, cfg, how, render)? {
        out.push_str(&text[at..edit.span.0]);
        out.push_str(&edit.dates);
        at = edit.span.1;
    }
    out.push_str(&text[at..]);
    Ok(out)
}

/// Dates to be written in place of a part of a text, which is empty where they are only added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// The part that they stand in place of, in bytes.
    pub span: (usize, usize),
    /// The dates, written.
    pub dates: String,
}

/// What [`substitute`] changes, in order. It is for a text of another language, which may hold what
/// Rust's text cannot, such as half a surrogate pair: with these all the rest of it stays as it is.
pub fn edits<E>(
    text: &str,
    today: Date,
    cfg: &Config,
    how: Rewrite,
    render: impl Fn(&DateRange) -> Result<String, E>,
) -> Result<Vec<Edit>, E> {
    let read = |text: &str| parse(text, today, cfg);
    if how.keep_text {
        return annotate(text, how.min_confidence, &render, &read);
    }
    let sure = read(text).into_iter().filter(|m| m.confidence >= how.min_confidence);
    sure.map(|m| Ok(Edit { span: m.span, dates: render(&m.range)? })).collect()
}

/// Brackets that have a phrase's dates in them already are put aside, and the rest is read without
/// them. That way it is read as it was the first time: with the brackets in, a bare year could take
/// the dates beside it for a sign that it is one.
fn annotate<E>(
    text: &str,
    min_confidence: f64,
    render: &impl Fn(&DateRange) -> Result<String, E>,
    read: &impl Fn(&str) -> Vec<DateMatch>,
) -> Result<Vec<Edit>, E> {
    let removed = annotations_in(text, render, read)?;
    // Where each was, in the text without them, and how long they are up to there.
    let mut gone = 0;
    let places: Vec<(usize, usize)> = removed
        .iter()
        .map(|(lo, hi)| {
            let place = lo - gone;
            gone += hi - lo;
            (place, gone)
        })
        .collect();
    let annotated: HashSet<usize> = places.iter().map(|place| place.0).collect();
    let mut out = vec![];
    for found in read(&without(text, &removed)) {
        // "week 2," has its comma, and the brackets go before it.
        let end = found.span.0 + found.text.trim_end_matches([' ', '\t', ',']).len();
        if annotated.contains(&end) || found.confidence < min_confidence {
            continue;
        }
        let dates = render(&found.range)?;
        if same_words(&found.text, &dates) {
            continue;
        }
        let before = places.partition_point(|place| place.0 < end);
        let end = end + before.checked_sub(1).map_or(0, |last| places[last].1);
        out.push(Edit { span: (end, end), dates: format!(" ({dates})") });
    }
    Ok(out)
}

pattern! {
    /// Only from where a run of blanks begins: from each blank of a long one it would go through the
    /// rest again.
    BRACKETS = r"(?<![ \t])[ \t]*\([ \t]*([^()]*?)[ \t]*\)"
}

/// The brackets that have the dates of a phrase in them, in order.
///
/// That is: a date ends right before them, and in them are dates and nothing else, or just what
/// `render` writes for that date. "revenue (Q1 2024) grew" has none, since "revenue" is no date. Only
/// those few words are looked at and never what is around them, so brackets put in elsewhere cannot
/// change the answer.
fn annotations_in<E>(
    text: &str,
    render: &impl Fn(&DateRange) -> Result<String, E>,
    read: &impl Fn(&str) -> Vec<DateMatch>,
) -> Result<Vec<(usize, usize)>, E> {
    // The same phrases come again and again in a document, and are read once.
    let mut seen: HashMap<String, Vec<DateMatch>> = HashMap::new();
    let mut once = |text: &str| match seen.get(text) {
        Some(found) => found.clone(),
        None => seen.entry(text.to_string()).or_insert(read(text)).clone(),
    };
    let mut out: Vec<(usize, usize)> = vec![];
    for found in BRACKETS.all(Hay::from(text)) {
        let inner = found.get(1).unwrap_or("");
        if inner.is_empty() {
            continue;
        }
        let head = words_before(text, found.start(), &out);
        let dates = only_dates(inner, &once(inner));
        // What does not read back as a date has a number in it all the same.
        if !dates && !inner.contains(char::is_numeric) {
            continue;
        }
        for from in last_words(&head) {
            let words = &head[from..];
            let Some(date) = once(words).pop().filter(|date| date.span.1 == words.len()) else {
                continue;
            };
            if dates || same_words(inner, &render(&date.range)?) {
                out.push((found.start(), found.end()));
                break;
            }
        }
    }
    Ok(out)
}

pattern! {
    /// What may be between dates or around them: "1 April to 30 June", "up to ...".
    DATE_GLUE (i) = r"\b(?:to|and|through|until|till|from|since|onwards|before|after|as\s+of|up\s+to)\b"
}

/// Whether `text`, in which `found` was read, is dates and what joins them, and nothing else.
fn only_dates(text: &str, found: &[DateMatch]) -> bool {
    if found.is_empty() {
        return false;
    }
    let mut rest = String::new();
    let mut at = 0;
    for date in found {
        rest.push_str(&text[at..date.span.0]);
        rest.push(' ');
        at = date.span.1;
    }
    rest.push_str(&text[at..]);
    let left = DATE_GLUE.replace_with(&rest, |_| " ".into());
    !left.contains(|c| is_word(c) && c != '_')
}

/// How far back the words before a pair of brackets are looked at.
const REACH: usize = 400;
const LAST: usize = 200;

/// The words before `at`, without the brackets that were put aside. "the quarter before" is a date
/// only beside the one it counts from, and in "Q1 (January 2025 to March 2025) vs the quarter before
/// (...)" there is a bracket between the two.
fn words_before(text: &str, at: usize, removed: &[(usize, usize)]) -> String {
    let start = back(text, at, REACH);
    let near = removed.partition_point(|(_, hi)| *hi <= start);
    let near: Vec<(usize, usize)> =
        removed[near..].iter().map(|(lo, hi)| (lo.saturating_sub(start), hi - start)).collect();
    let words = without(&text[start..at], &near);
    words[back(&words, words.len(), LAST)..].to_string()
}

/// Where each of the last six words of `head` begins, the last one first.
fn last_words(head: &str) -> impl Iterator<Item = usize> + '_ {
    const COUNT: usize = 6;
    let begins = |at: &usize| head[..*at].chars().next_back().is_none_or(is_space);
    let words = head.char_indices().rev().filter(|(_, c)| !is_space(*c)).map(|(at, _)| at);
    words.filter(begins).take(COUNT)
}

/// `text` without the parts that `removed` has, in order.
fn without(text: &str, removed: &[(usize, usize)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (lo, hi) in removed {
        out.push_str(&text[at..*lo]);
        at = *hi;
    }
    out.push_str(&text[at..]);
    out
}

/// Whether the brackets would only say the phrase again: "March 2024 (March 2024)".
fn same_words(typed: &str, dates: &str) -> bool {
    let words = |text: &str| {
        let each = text.split(is_space).filter(|word| !word.is_empty());
        each.map(without_case).collect::<Vec<_>>()
    };
    words(typed) == words(dates)
}

/// A word whose capitals do not count: "ß" is "SS", and the two sigmas are one.
fn without_case(word: &str) -> String {
    let capital = |c: char| (c != 'ı').then(|| c.to_uppercase()).into_iter().flatten();
    word.chars().flat_map(|c| capital(c).chain((c == 'ı').then_some(c))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::as_phrase;

    fn rewrite(text: &str, keep_text: bool) -> String {
        let (today, cfg) = (Date::new(2026, 10, 9).unwrap(), Config::default());
        let how = Rewrite { keep_text, ..Rewrite::default() };
        let Ok(out) = substitute(text, today, &cfg, how, as_phrase);
        out
    }

    #[test]
    fn a_phrase_becomes_its_dates_and_the_rest_stays() {
        assert_eq!(
            rewrite("sales of Q4, café", false),
            "sales of October 2026 to December 2026, café"
        );
    }

    #[test]
    fn a_guess_stays_as_it_was_typed() {
        assert_eq!(rewrite("calls tomorrow morning", false), "calls tomorrow morning");
    }

    #[test]
    fn dates_in_brackets_are_added_once() {
        let once = rewrite("Q4 vs the quarter before", true);
        assert_eq!(
            once,
            "Q4 (October 2026 to December 2026) vs the quarter before (July 2026 to September 2026)"
        );
        assert_eq!(rewrite(&once, true), once);
    }

    #[test]
    fn a_word_is_not_written_over_twice() {
        let out = rewrite("May 2024 and later than June 2025", false);
        assert_eq!(out, "May 2024 and July 2025 onwards");
    }

    #[test]
    fn an_error_of_the_formatter_is_handed_on() {
        let today = Date::new(2026, 10, 9).unwrap();
        let fails = |_: &DateRange| Err::<String, _>("no");
        let out = substitute("Q4", today, &Config::default(), Rewrite::default(), fails);
        assert_eq!(out, Err("no"));
    }

    #[test]
    fn a_long_text_takes_no_longer_for_its_length() {
        const LONG: usize = if cfg!(debug_assertions) { 500 } else { 10_000 };
        for one in ["Q1 (January 2026 to March 2026) ", "Q1 (1) ", "( ", "  ", "a (Q1) ", "Q1, "] {
            let start = std::time::Instant::now();
            rewrite(&one.repeat(LONG), true);
            println!("{one:?} {:?}", start.elapsed());
            assert!(start.elapsed().as_secs() < 60, "{one:?}");
        }
    }
}
