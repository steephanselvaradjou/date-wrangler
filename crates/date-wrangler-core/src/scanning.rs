//! Scanning text for date fragments, and joining fragments that are one date: "March" and "2024", "3
//! days before" and "15 March".

use crate::config::{Config, WeekNumbering};
use crate::connectors::{Diagnostic, Raw};
use crate::error::{Error, Result};
use crate::prefilter::Lowered;
use crate::rules::parts::GO_WITH_A_YEAR;
use crate::rules::parts::{Reading, ENDS_THERE, MARKED_YEAR, REL_YEAR};
use crate::rules::relative::NTH_STRICT;
use crate::rules::RULES;
use crate::spec::{Kind, Spec};
use crate::text::{back, joined, Text};
use crate::tokens::Reader;
use crate::vocab::ANY_OF_WEEKDAY_NAMES;

text! {
    /// A unit or weekday an ordinal counts: what follows the "3rd" of "3rd weeks of January".
    COUNTED_UNIT =
        "(?:days?|weeks?|wks?|fortnights?|months?|mths?|mnths?|quarters?|qtrs?|halves|halfs?"
        "|weekends?|wknds?|{ANY_OF_WEEKDAY_NAMES}s?)"
}
pattern! {
    /// A match that opens with an ordinal and its unit: "3rd weeks of January", "the second
    /// quarter of 2024", "last Mondays of March". The ordinal's place, and what follows it.
    ORDINAL_LED (is) = r"(?:the\s+)?({NTH_STRICT})(\s+({COUNTED_UNIT})\b.*)$"
}
pattern! {
    /// An ordinal listed just before one: "the 2nd and ", "first, ", "the 2nd week and the ",
    /// "the 2nd to ".
    ORDINAL_BEFORE (i) =
        r"(?<!\w)(?:the\s+)?({NTH_STRICT})(?:\s+({COUNTED_UNIT}))?"
        r"(\s*(?:,\s*(?:and\s+|&\s*)?|and\s+|&\s*|-\s*|(?:to|through|thru|till|until)\s+)"
        r"(?:the\s+)?)$"
}
pattern! {
    /// "ISO week 10", "ISO 8601 week 10": said just before the match, which opens at "week".
    SAYS_ISO (i) = r"\biso(?:[\s-]*8601)?[\s-]+$"
}
pattern! {
    /// "week 10 (ISO)", "week 10 ISO" and no more; "week 10 ISO 27001 audit" is not one.
    THEN_ISO (i) = r"\s*(?:\(\s*)?iso(?:[\s-]*8601)?\s*(?:[).,;:?!]|$)"
}
pattern! {
    /// Between a period and the year that is its own: "June, 2013", "Q1, 2024".
    COMMA_GAP = r"^\s*,\s*$"
}
pattern! {
    /// Between a weekday and the date it names: "Friday, 15 March", "Friday 15 March".
    WEEKDAY_GAP = r"^\s*(?:,\s*)?$"
}
pattern! {
    /// Before "till date", "to present": "01/06/2018 to till date", "10th June 2018-to till date".
    TILL_GAP (i) = r"^\s*(?:onwards\s+)?(?:-\s*)?(?:to\s*)?$"
}
pattern! {
    /// Between a count and the date it counts from: "3 days before 15 March", "prior to",
    /// "earlier than", "later than", "ahead of".
    FROM_DATE_GAP (i) = r"^\s*(?:(?:to|than|of)\s+)?$"
}
pattern! {
    /// A count that points at a date after it: "3 days before", "a year after", "two weeks
    /// later than". REGRESSION: "3 days earlier than 15 March" and "two weeks later than 1
    /// April" counted from today, the date beside them a second answer.
    COUNTS_FROM (i) = r"\b(?:before|after|prior|earlier|later|ahead)\s*$"
}
pattern! {
    /// A count back that names the day it counts from straight after: "a week ago today".
    AGO_DAY (i) = r"\bago\s*$"
}
pattern! {
    /// "3 days ahead of 15 March" is three days before it, whatever "3 days ahead" means alone.
    AHEAD_OF (i) = r"\bahead\s*$"
}
pattern! { OF_GAP (i) = r"^\s+of\s+(?:the\s+)?$" }
pattern! {
    /// Between a quarter, half or month and the year after it: "Q3 in 2024", "H1-FY25",
    /// "Q3/FY24", "June/2024". A dash or slash only touching both: "June - FY25" is how a range
    /// is written, from June to the end of FY25.
    LABEL_YEAR_GAP (i) = r"^(?:[-/]|\s*|\s+(?:in|of)\s+(?:the\s+)?)$"
}
pattern! {
    /// Between a year and the quarter, half or month after it: "FY 2024 Qtr 3", "2024 - third
    /// quarter", "2024 March". Not a comma, which may list them: "2023, Q3 and Q4".
    YEAR_LABEL_GAP = r"^\s*(?:[-/]\s*)?$"
}
pattern! {
    /// Between a weekday and its week: "Fri. last week", "Fri. of last week".
    WEEKDAY_WEEK_GAP (i) = r"^\.?\s+(?:of\s+)?(?:the\s+)?$"
}
pattern! {
    /// Between a week and its weekday: "last week Friday", "last week's Friday", "this week on
    /// Monday".
    WEEK_WEEKDAY_GAP (i) = r"^(?:'s)?\s+(?:on\s+)?$"
}
pattern! {
    /// Between a year counted from this one and a period of it: "last year's Q1". Never over a
    /// line's end, which parts them: "Plans for last year", and under it "Q1 targets".
    YEARS_OWN (i) = r"^'s[ \t]+$"
}
pattern! { BLANKS = r"^[ \t]+$" }
pattern! {
    /// Between a period and "two years ago": "Q1 two years ago", "Q1 of the year before last".
    THEN_YEARS_AGO (i) = r"^[ \t]+(?:of[ \t]+)?$"
}
/// Before "last year Q1", words that take the year alone: "compared to last year Q1 is up",
/// "in the past year Q1 was our best".
static YEARS_WORDS: Text = Text::new(|| joined(GO_WITH_A_YEAR.iter(), "|", |w| w.to_string()));
pattern! {
    /// Before "last year Q1", words that take the year alone: "compared to last year Q1 is up",
    /// "in the past year Q1 was our best".
    TAKES_THE_YEAR (i) = r"\b(?:{YEARS_WORDS}|vs\.)\s+$"
}

pattern! { AFTER_THE (i) = r"\bthe\s+$" }
pattern! { NOTHING_NEXT (i) = "{ENDS_THERE}" }
text! {
    /// Before "last year Q1 sales", the same kind of period set against it: "this year Q1 vs".
    A_QUARTER = r"(?:q\s*[1-4]|[1-4]\s*q|h\s*[12]|[12]\s*h|(?:1st|2nd|3rd|4th)\s+(?:quarter|half))"
}
pattern! {
    SET_AGAINST (i) =
        r"\b(?:(?:{REL_YEAR}|{MARKED_YEAR}|(?:19|20)\d{{2}})(?:'s)?\s+{A_QUARTER}"
        r"|{A_QUARTER}\s+(?:of\s+)?(?:{REL_YEAR}|{MARKED_YEAR}|(?:19|20)\d{{2}}))"
        r"(?:\s+[a-z]+){{0,3}}\s+(?:vs\.?|versus|against|over|than|to|with)\s+$"
}
pattern! { THE_OR_PAST (i) = r"(?:the|past)\b" }
pattern! {
    /// "last year's march on the capital" is a protest.
    A_MARCH = r"march\s+(?:on|against|for|through|past)\b"
}
pattern! {
    /// Before "march" or "may" in small letters, a word that makes it the month: "in march two
    /// years ago", but not "they began to march two years ago".
    IN_A_MONTH (i) = r"\b(?:in|during|since|of|for|until|till)\s+$"
}

/// Find every date fragment in `text`, left to right.
///
/// Two readers take turns: the rules that have a pattern, and the token reader (`tokens.rs`) for the
/// dates written with month names. Whichever finds the next date first takes it, and of two starting
/// at the same place the one whose rule comes first in `RULES` -- exactly what one alternation over
/// every rule does.
///
/// The text is lowered once, and at each word only the rules that can open the way it does are
/// tried. The *fragment* is a slice of the original, so the rules still see the writer's capitals.
///
/// The rules stop where a date read from tokens opens and no rule matches there, rather than working
/// on through it: a hop. It means no rule matches before that date, so the date comes first: it is
/// taken, and scanning resumes after it.
pub fn scan(text: &str, cfg: &Config, mut diags: Option<&mut Vec<Diagnostic>>) -> Vec<Raw> {
    let mut reader = Reader::new(text, cfg);
    let target = Lowered::new(text);
    let mut out = Vec::new();
    let mut date = reader.next_date(0);
    let mut rule = target.next_rule(0, date.as_ref().map(|d| d.start));
    loop {
        let date_first = match (&date, &rule) {
            (None, None) => return out,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (Some(d), Some(r)) => {
                let earlier = || r.rule.is_none_or(|k| place_of(d.rule) < k);
                d.start < r.start || d.start == r.start && earlier()
            }
        };
        let found = match (&mut date, &rule) {
            (Some(d), _) if date_first => {
                let read = std::mem::replace(&mut d.read, Ok(Reading::Several(vec![])));
                let read = read.map(|got| match got {
                    Reading::One(spec) => vec![Raw::new(d.rule, spec, d.start, d.end)],
                    Reading::Several(parts) => raws(d.rule, parts, 0),
                });
                (d.rule, read, d.start, d.end)
            }
            (_, Some(r)) => {
                let Some(k) = r.rule else { unreachable!("a hop is to a date") };
                (RULES[k].name, read_match(k, r.start, r.end, text, cfg), r.start, r.end)
            }
            _ => unreachable!("one of the two was found"),
        };
        let (name, read, start, pos) = found;
        match read {
            Ok(read) => out.extend(read),
            Err(why) => {
                if let Some(diags) = &mut diags {
                    // The rule said why; that reason alone, not a second, vaguer one beside it.
                    diags.push(Diagnostic::new(text, start, pos, name, why.message()));
                }
            }
        }
        if date.as_ref().is_some_and(|d| d.start < pos) {
            date = reader.next_date(pos);
        }
        if rule.as_ref().is_some_and(|r| r.start < pos) {
            rule = target.next_rule(pos, date.as_ref().map(|d| d.start));
        }
    }
}

fn place_of(rule: &str) -> usize {
    RULES.iter().position(|r| r.name == rule).unwrap_or(RULES.len())
}

/// Several dates in one fragment -- "1st and 15th March" -- each with its own place, so they link as
/// a list like any other.
fn raws(rule: &'static str, parts: Vec<(Spec, usize, usize)>, from: usize) -> Vec<Raw> {
    parts.into_iter().map(|(spec, lo, hi)| Raw::new(rule, spec, from + lo, from + hi)).collect()
}

/// Hand the match of one rule, `text[start..end]`, to the rule, and keep what it reads.
fn read_match(k: usize, start: usize, end: usize, text: &str, cfg: &Config) -> Result<Vec<Raw>> {
    let rule = &RULES[k];
    let Some((_, reader)) = &rule.read else { return Ok(vec![]) };
    let Some(read) = reader.read(&text[start..end], cfg)? else {
        return Err(Error::value("matched but could not be read"));
    };
    let mut out = match read {
        Reading::One(spec) => vec![Raw::new(rule.name, spec, start, end)],
        Reading::Several(parts) => raws(rule.name, parts, start),
    };
    let numbered = out.iter().any(|raw| raw.spec.kind == Kind::NumberedWeek);
    if numbered && cfg.week_numbering != WeekNumbering::Iso {
        let said = SAYS_ISO.is_in(&text[back(text, start, 16)..start]);
        if said || THEN_ISO.end_at(text, end).is_some() {
            for raw in out.iter_mut().filter(|raw| raw.spec.kind == Kind::NumberedWeek) {
                raw.spec.kind = Kind::IsoWeek;
            }
        }
    }
    Ok(out)
}

/// How far before a date the ordinals listed with it are looked for, in characters.
const ORDINALS_REACH: usize = 48;

/// Ordinals listed or run before one that names its unit: "the 2nd and 3rd weeks of January", "the
/// first, second and third quarters of 2024", "the 2nd to 4th weeks of January", "the 2nd week and
/// the 3rd week of January", "the 2nd and 3rd Mondays of March".
///
/// Each is read exactly as its own phrase would be -- "the 2nd weeks of January" -- by reading those
/// words, and then joins its neighbours as any two dates do: a list after "and" or a comma, a span
/// after "to". REGRESSION: only the last was read, "3rd weeks of January", confidently and with
/// nothing to say the 2nd had been dropped.
pub fn ordinal_lists(raws: Vec<Raw>, text: &str, cfg: &Config) -> Vec<Raw> {
    let mut out: Vec<Raw> = Vec::with_capacity(raws.len());
    for raw in raws {
        let phrase = &text[raw.start..raw.end];
        let led = ORDINAL_LED.at(phrase, 0).filter(|m| m.end() == phrase.len());
        let Some(led) = led else {
            out.push(raw);
            continue;
        };
        let rest = led.get(2).unwrap_or(""); // " weeks of January"
        let after_unit = &phrase[led.span(3).map_or(0, |s| s.1)..];
        // Never over a date already read -- except an ordinal taken for a day of the month, the "2nd"
        // of "the 2nd, 3rd and 4th weeks", which is this list's.
        let near = back(text, raw.start, ORDINALS_REACH);
        let theirs = |r: &&Raw| r.rule == "ordinal_day" && r.end > near;
        let keep = out.len() - out.iter().rev().take_while(theirs).count();
        let floor = if keep > 0 { out[keep - 1].end } else { 0 };
        let mut before = Vec::new();
        let mut pos = raw.start;
        while let Some((one, start)) = listed_before(text, floor, pos, rest, after_unit, cfg) {
            before.push(one);
            pos = start;
        }
        if let Some(first) = before.last().map(|r| r.start) {
            let mut taken = out.split_off(keep);
            taken.retain(|r| r.end <= first);
            out.append(&mut taken);
        }
        out.extend(before.into_iter().rev());
        out.push(raw);
    }
    out
}

/// The ordinal that is listed just before `pos`, read with the unit after it, and where its words
/// begin.
fn listed_before(
    text: &str,
    floor: usize,
    pos: usize,
    rest: &str,
    after_unit: &str,
    cfg: &Config,
) -> Option<(Raw, usize)> {
    let from = if pos > 0 { back(text, pos, ORDINALS_REACH).max(floor) } else { floor };
    if from > pos {
        return None;
    }
    let m = ORDINAL_BEFORE.search(&text[..pos], from).filter(|m| m.end() == pos)?;
    // With its own unit when it says one: "the 2nd Monday and the 3rd week of March" is the 2nd
    // Monday of March.
    let nth = m.get(1)?;
    let phrase = match m.get(2) {
        Some(own) => format!("the {nth} {own}{after_unit}"),
        None => format!("the {nth}{rest}"),
    };
    let mut alone = scan(&phrase, cfg, None);
    // Read whole, with "the" or from the ordinal: "the 2nd week of January" is read with it, "first
    // quarter of 2024" without.
    if alone.len() != 1 || alone[0].end != phrase.len() || !matches!(alone[0].start, 0 | 4) {
        return None;
    }
    let one = alone.remove(0);
    // The ordinal, and its unit when it says one: "the 2nd", "the 2nd week".
    let start = if one.start == 0 { m.start() } else { m.span(1)?.0 };
    Some((Raw::new(one.rule, one.spec, start, m.span(3)?.0), m.start()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// The time a text takes grows with its length, not with its square.
    #[test]
    fn a_long_run_of_the_same_words_is_scanned_at_once() {
        let runs = [
            "1, 2, ",
            "15 and ",
            "the 2nd and ",
            "March ",
            "2024-",
            "Mar 1, ",
            "week 3, ",
            " ",
            "\n",
            "- ",
            "the ",
            "fy ",
            "1 to ",
            "May 5 vs ",
            "a",
            "'",
            "Q1 ",
            "\u{130} ",
            "between 1 and ",
        ];
        let cfg = Config::default();
        for run in runs {
            for text in [run.repeat(8_000 / run.len()), format!("5 March {}x", run.repeat(1000))] {
                let start = Instant::now();
                let raws = scan(&text, &cfg, None);
                ordinal_lists(raws, &text, &cfg);
                let took = start.elapsed();
                assert!(took < Duration::from_secs(20), "{run:?} took {took:?}");
            }
        }
    }
}
