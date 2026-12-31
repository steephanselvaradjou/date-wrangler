//! Scanning text for date fragments, and joining fragments that are one date: "March" and "2024", "3
//! days before" and "15 March".

use crate::config::{Config, Strictness, WeekNumbering};
use crate::connectors::{
    a_day_from_today, is_weak, looks_like_a_person, names_a_day, operator_before, prefix_mod,
    suffix_mod, Diagnostic, Notes, Raw, CUE, TRAILING_CUE, VERSION_LEAD,
};
use crate::error::{Error, Result};
use crate::pattern::Hay;
use crate::prefilter::Lowered;
use crate::qualifiers::{leaves_some_out, REACH};
use crate::rules::parts::GO_WITH_A_YEAR;
use crate::rules::parts::{Reading, ENDS_THERE, MARKED_YEAR, REL_YEAR};
use crate::rules::relative::NTH_STRICT;
use crate::rules::RULES;
use crate::spec::{Kind, Spec};
use crate::text::{after, back, before, ends_with_any, is_space, joined, part, strip, Text};
use crate::tokens::Reader;
use crate::types::{Anchor, Basis, Grain};
use crate::vocab::{ANY_OF_WEEKDAY_NAMES, MONTH_DISPLAY};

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
pub fn scan(text: &str, cfg: &Config, notes: &mut Notes) -> Vec<Raw> {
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
                // The rule said why; that reason alone, not a second, vaguer one beside it.
                notes.add(|| Diagnostic::new(text, start, pos, name, why.message()));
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
    let mut alone = scan(&phrase, cfg, &mut Notes::dropped());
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

/// Whether nothing but blanks stands between `start` and the start of its line. `before` is the
/// text just ahead of it.
pub fn opens_a_line(before: &str, start: usize) -> bool {
    let said = before.trim_end_matches([' ', '\t']);
    said.ends_with('\n') || said.is_empty() && start == before.len()
}

/// Whether a weak match survives the configured strictness, standing in the run of joined dates
/// `chain`.
///
/// Bare month names in prose -- "the march on Washington" -- are the dominant false positive here,
/// and no amount of extra patterns fixes it; a nearby cue does. The cue is looked for before the
/// whole chain, so "from Jan to Mar" passes on its "from". Being joined is not enough on its own:
/// "a may-december romance" is two month names either side of a dash.
///
/// A name beats every cue. "sales by June Patel" has a perfectly good cue in "by", and is still a
/// person, so [`looks_like_a_person`] is asked first.
pub fn passes_strictness(raw: &Raw, text: Hay, cfg: &Config, chain: (usize, usize)) -> bool {
    if raw.rule == "numeric" && VERSION_LEAD.is_in(before(&text, raw.start, 16)) {
        return false;
    }
    if cfg.strictness == Strictness::Greedy || !is_weak(raw.rule) {
        return true;
    }
    if cfg.strictness == Strictness::Strict
        || raw.rule == "month" && looks_like_a_person(&text, raw.start, raw.end)
    {
        return false;
    }
    let (start, end) = chain;
    if start == 0 && text[end..].trim_end_matches(is_space).is_empty() {
        return true; // the whole input is the date
    }
    let before = before(&text, start, 32);
    // "2026 except Q1", but not "we sold 2000 except in March". And a word that bounds the period
    // is a cue too: "prior to 2012", "2012 onwards".
    if CUE.is_in(before)
        || opens_a_line(before, start) && leaves_some_out(after(&text, end, REACH))
        || prefix_mod(before).is_some()
        || operator_before(before).is_some()
        || suffix_mod(after(&text, end, 24)).is_some()
    {
        return true;
    }
    // "the March figures", "the 1998's figures" -- no cue in front, but the noun behind settles
    // it. Capitalised only, so "it may report a loss" stays a modal verb.
    let opens = |c: char| c.is_uppercase() || c.is_numeric();
    text[start..].starts_with(opens) && TRAILING_CUE.starts(text.part(end, text.len()))
}

/// Join fragments the scanner found apart that name one date between them.
///
/// - A year after a comma is the year of the period before it: "June, 2013", "Q1, 2024".
/// - A quarter, half or month and a year beside it are one period: "Q3 in 2024", "1H-FY24",
///   "Q3/FY24", "FY 2024 Qtr 3", "2024 - third quarter", "June/2024", "Mar. FY24", "2024 March". A
///   spaced dash after the label is still a span -- "June - FY25" -- and one before it is not:
///   "FY24 - Q3" is a label.
/// - So are a period and a year counted from this one: "last year's Q1", "Q1 two years ago".
/// - A weekday belongs to the date it introduces: "Friday, 15 March 2024".
/// - "till date", "to present" end the date before them: "01/06/2018 to till date".
/// - A count before a date counts from it: "3 days before 15 March", not from today.
pub fn join_one_date(raws: Vec<Raw>, text: Hay, cfg: &Config) -> Vec<Raw> {
    let mut out: Vec<Raw> = Vec::with_capacity(raws.len());
    for raw in raws {
        match out.last().and_then(|prev| one_date(prev, &raw, text, cfg)) {
            Some(one) => *out.last_mut().expect("there is one before it") = one,
            None => out.push(raw),
        }
    }
    // "to present" with no date before it: "we want to present the results".
    out.retain(|raw| raw.rule != "to_now");
    for raw in out.iter_mut().filter(|raw| raw.rule == "quoted_year") {
        raw.start -= 1; // take the apostrophe
    }
    out
}

/// `prev` and `raw` as one fragment, or None if they are two.
fn one_date(prev: &Raw, raw: &Raw, text: Hay, cfg: &Config) -> Option<Raw> {
    let mut gap = part(&text, prev.end, raw.start);
    if gap.starts_with('.') && is_abbreviated_month(prev, &text) {
        gap = &gap[1..]; // "Mar. FY24", "Mar., FY24"; but "in March. 2024 was" is two sentences
    }
    with_a_year(prev, raw, gap, &text, cfg)
        .or_else(|| with_a_year_from_now(prev, raw, gap, text))
        .or_else(|| with_a_weekday(prev, raw, gap))
        .or_else(|| counted_from_a_date(prev, raw, gap, &text))
}

fn with_a_year(prev: &Raw, raw: &Raw, gap: &str, text: &str, cfg: &Config) -> Option<Raw> {
    let (a, b) = (prev.spec, raw.spec);
    let made = |rule, spec| Some(Raw::new(rule, spec, prev.start, raw.end));
    if takes_a_year(&a) && is_a_year(&b) && COMMA_GAP.starts(gap) {
        return made("comma_year", Spec { year: b.year, basis: a.basis.or(b.basis), ..a });
    }
    // A year cut in two on a calendar basis -- "2024-25" as 2024 to 2025 -- is not one year.
    if prev.rule == "split_year" || raw.rule == "split_year" {
        return None;
    }
    if is_a_label(prev, text) && is_a_year(&b) && LABEL_YEAR_GAP.starts(gap) {
        // "Q1 in 2024" reads as "Q1 of 2024". Not a month: a plain year beside one is the calendar
        // year it falls in, whatever the basis -- "June in 2025" is June 2025.
        let word = strip(gap).to_lowercase();
        let of = a.kind != Kind::AbsMonth && (word.starts_with("in") || word.starts_with("of"));
        let basis = a.basis.or(b.basis).or_else(|| of.then(|| cfg.effective_of_year_basis()));
        return made("label_year", Spec { year: b.year, basis, ..a });
    }
    if is_a_year(&a) && is_a_label(raw, text) && YEAR_LABEL_GAP.starts(gap) {
        return made("label_year", Spec { year: a.year, basis: b.basis.or(a.basis), ..b });
    }
    None
}

/// A weekday with the week it falls in, either way round, or with the date it introduces. And
/// "till date" with the date it ends.
fn with_a_weekday(prev: &Raw, raw: &Raw, gap: &str) -> Option<Raw> {
    let (a, b) = (prev.spec, raw.spec);
    let made = |rule, spec| Some(Raw::new(rule, spec, prev.start, raw.end));
    if prev.rule == "weekday" && is_one_week(raw) && WEEKDAY_WEEK_GAP.starts(gap) {
        return made("weekday_of_week", on_weekday(b, a));
    }
    if raw.rule == "weekday" && is_one_week(prev) && WEEK_WEEKDAY_GAP.starts(gap) {
        return made("weekday_of_week", on_weekday(a, b));
    }
    let introduces =
        a.kind == Kind::Weekday && a.weekday_span.is_none() && a.count.is_none() && names_a_day(&b);
    if introduces && !b.is_relative() && WEEKDAY_GAP.starts(gap) {
        return made(raw.rule, Spec { weekday: a.index, ..b });
    }
    let till_now = |rule| matches!(rule, "till_now" | "to_now");
    if till_now(raw.rule) && !till_now(prev.rule) && TILL_GAP.starts(gap) {
        return made(prev.rule, Spec { through_today: true, ..a });
    }
    None
}

/// "3 days before 15 March", "a week ago today", "within 30 days of 15 March".
fn counted_from_a_date(prev: &Raw, raw: &Raw, gap: &str, text: &str) -> Option<Raw> {
    let (a, b) = (prev.spec, raw.spec);
    let said = &text[prev.start..prev.end];
    let made = |rule, spec| Some(Raw::new(rule, spec, prev.start, raw.end));
    if prev.rule == "in_future"
        && !b.is_relative()
        && said.to_lowercase().starts_with("within")
        && OF_GAP.starts(gap)
    {
        // "within 30 days of 15 March": either side of the date, or only after it? Kept as the
        // date, flagged -- and not as thirty days from today.
        return made("within_of", b);
    }
    let unit = a.unit.filter(|_| a.kind == Kind::Ago)?;
    let count = a.count.filter(|n| *n != 0).unwrap_or(1);
    if !a.business && b.kind == Kind::DayKeyword && strip(gap).is_empty() && AGO_DAY.is_in(said) {
        // "a week ago today", "a year ago yesterday": the day, counted back.
        return made("shift", Spec { shift: Some((-count, unit)), ..b });
    }
    if a.business && !names_a_day(&b) || b.is_relative() && !a_day_from_today(&b) {
        return None;
    }
    let counted = COUNTS_FROM.search(said, 0).filter(|_| FROM_DATE_GAP.starts(gap))?;
    // Each word takes only its own gap: "prior to", "earlier/later than", "ahead of".
    let word = strip(counted.whole()).to_lowercase();
    let takes = match word.as_str() {
        "prior" => "to",
        "earlier" | "later" => "than",
        "ahead" => "of",
        _ => "",
    };
    let joiner = strip(gap).to_lowercase();
    if !joiner.is_empty() && joiner != takes {
        return None;
    }
    // "3 days ahead of 15 March" is three days before it, whatever "3 days ahead" means alone.
    let direction = if AHEAD_OF.is_in(said) { -1 } else { a.direction };
    let rule = if prev.rule == "unit_before" { "shift_the" } else { "shift" };
    // "3 business days before 15 March" steps over weekends and holidays.
    made(rule, Spec { shift: Some((direction * count, unit)), business: a.business, ..b })
}

/// A period and the year beside it, counted from this one, as one period: "last year's Q1", "last
/// year Q1", "Q1 two years ago". ("Q1 last year" is one rule's.)
///
/// With no "'s", only a quarter or a half: "Last year May joined us" is somebody's name, or a verb,
/// as often as a month.
fn with_a_year_from_now(prev: &Raw, raw: &Raw, gap: &str, text: Hay) -> Option<Raw> {
    let led = before(&text, prev.start, 16);
    if matches!(prev.spec.kind, Kind::Relative | Kind::ThisPeriod) {
        let year = year_from_now(&prev.spec)?;
        let joins = if YEARS_OWN.starts(gap) {
            takes_a_year_from_now(raw, &text) && A_MARCH.end_at(text, raw.start).is_none()
        } else {
            BLANKS.starts(gap)
                && matches!(raw.spec.kind, Kind::AbsQuarter | Kind::AbsHalf)
                && takes_a_year(&raw.spec)
                && THE_OR_PAST.end_at(text, prev.start).is_none()
                && !AFTER_THE.is_in(led)
                && !(TAKES_THE_YEAR.is_in(led)
                    && NOTHING_NEXT.at(text, raw.end).is_none()
                    && !SET_AGAINST.is_in(before(&text, prev.start, 60)))
        };
        return joins
            .then(|| Raw::new("year_first", in_a_year(raw.spec, year), prev.start, raw.end));
    }
    if !matches!(raw.rule, "ago" | "unit_before_last")
        || !THEN_YEARS_AGO.starts(gap)
        // "a year earlier" counts from whatever was named before it, not from today.
        || !ends_with_any(&text[raw.start..raw.end], &["ago", "last"])
    {
        return None;
    }
    let year = year_from_now(&raw.spec)?;
    let takes = match &text[prev.start..prev.end] {
        "march" | "may" => IN_A_MONTH.is_in(led),
        _ => takes_a_year_from_now(prev, &text),
    };
    takes.then(|| Raw::new("label_year", in_a_year(prev.spec, year), prev.start, raw.end))
}

/// How many years from this one, and the basis they are counted on.
pub type YearFromNow = (i64, Option<Basis>);

pub fn in_a_year(spec: Spec, (offset, basis): YearFromNow) -> Spec {
    Spec { year_offset: Some(offset), basis: spec.basis.or(basis), ..spec }
}

/// How many years from this one "last year", "this fiscal year" or "two years ago" is, and its
/// basis; None for anything else, and for a run of years.
pub fn year_from_now(spec: &Spec) -> Option<YearFromNow> {
    let counts = matches!(spec.kind, Kind::Relative | Kind::Ago | Kind::ThisPeriod);
    let plain = Spec { count: None, basis: None, direction: -1, ..*spec };
    if !counts || plain != (Spec { unit: Some(Grain::Year), ..Spec::new(spec.kind) }) {
        return None;
    }
    let count = spec.count.unwrap_or(1);
    match spec.kind {
        Kind::ThisPeriod => Some((0, spec.basis)),
        Kind::Relative if count != 1 => None,
        _ => Some((count * spec.direction, spec.basis)),
    }
}

fn takes_a_year_from_now(raw: &Raw, text: &str) -> bool {
    match raw.spec.kind {
        Kind::IsoWeek | Kind::NumberedWeek => !raw.spec.names_a_year(),
        Kind::AbsMonth => is_a_label(raw, text),
        _ => takes_a_year(&raw.spec),
    }
}

/// A period that names no year and could have one: "June", "Q1", "the end of March".
pub fn takes_a_year(spec: &Spec) -> bool {
    let named = matches!(
        spec.kind,
        Kind::AbsDay | Kind::AbsMonth | Kind::AbsQuarter | Kind::AbsHalf | Kind::PeriodEnding
    );
    named && !spec.names_a_year() && !spec.is_relative()
}

/// A quarter, half or month that names no year: "Q3", "1H", "fiscal Q3", "March". Not a lower-case
/// "may", which is the verb: "2024 may see growth".
fn is_a_label(raw: &Raw, text: &str) -> bool {
    let label = match raw.spec.kind {
        Kind::AbsMonth => &text[raw.start..raw.end] != "may",
        kind => matches!(kind, Kind::AbsQuarter | Kind::AbsHalf),
    };
    label && takes_a_year(&raw.spec)
}

/// "last week", "this week", "next week": one whole week, nothing more said of it.
fn is_one_week(raw: &Raw) -> bool {
    let spec = &raw.spec;
    matches!(raw.rule, "relative" | "this_period")
        && spec.unit == Some(Grain::Week)
        && matches!(spec.kind, Kind::Relative | Kind::ThisPeriod)
        && matches!(spec.count, None | Some(0 | 1))
        && spec.weekday_span.is_none()
        && !spec.business
        && !spec.through_today
}

/// The day of `week` that `weekday` names, as "Friday last week" reads: the week taken whole,
/// Monday to Sunday, whatever anchoring is configured.
fn on_weekday(week: Spec, weekday: Spec) -> Spec {
    let anchored = week.kind == Kind::Relative;
    let anchor = if anchored { Some(Anchor::Anchored) } else { week.anchor };
    Spec { weekday_span: weekday.index.map(|day| (day, day)), anchor, ..week }
}

/// A month written short, so a full stop after it is the abbreviation's: "Mar.", "Sept.".
fn is_abbreviated_month(raw: &Raw, text: &str) -> bool {
    let word = text[raw.start..raw.end].to_lowercase();
    raw.spec.kind == Kind::AbsMonth
        && !is_a_full_month(&word)
        && word.chars().all(char::is_alphabetic)
}

/// Whether `word`, in small letters, is the name of a month and not a short form of it.
pub fn is_a_full_month(word: &str) -> bool {
    MONTH_DISPLAY.iter().any(|name| name.eq_ignore_ascii_case(word))
}

/// A year and nothing more: "2013", "FY25", "CY2024".
pub fn is_a_year(spec: &Spec) -> bool {
    spec.kind == Kind::AbsYear
        && spec.year.is_some()
        && spec.part.is_none()
        && spec.sub_period.is_none()
        && spec.day_of_period.is_none()
        && spec.nth_weekday.is_none()
        && spec.within.is_none()
        && !spec.through_today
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
                let raws = scan(&text, &cfg, &mut Notes::dropped());
                ordinal_lists(raws, &text, &cfg);
                let took = start.elapsed();
                assert!(took < Duration::from_secs(20), "{run:?} took {took:?}");
            }
        }
    }
}
