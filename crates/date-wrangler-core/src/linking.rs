//! Linking adjacent dates -- spans, lists, comparisons -- and attaching the modifiers and counts
//! written around a date.

use std::collections::HashMap;

use crate::config::Config;
use crate::connectors::{
    Raw, BETWEEN_LEAD, COMPARISON_GAP, COMPARISON_LEAD, FROM_PREFIX, LED_LINK, LIST_LINK,
    SLASH_LINK, STRONG_LINK, WEAK_LINK,
};
use crate::date::days_in_month;
use crate::pattern::Hay;
use crate::rules::parts::pivot_year;
use crate::spec::{Kind, Spec};
use crate::text::{before, line_of, part, strip};
use crate::types::{Basis, Grain};
use crate::vocab::{word_to_int, ANY_OF_MONTH_NAMES};

pattern! {
    /// A dash that opens a line, "March 2027" and then "- week 1: design".
    DASH_OPENS_A_LINE = r"[^\S\n]*\n\s*[-\u2013\u2014][ \t]+"
}
pattern! { A_BLANK_LINE = r"\n[ \t]*\n" }
pattern! { OPENS_WITH_A_BULLET = r"[ \t]*[-*\u2022\u2013\u2014][ \t]" }
pattern! { MORE_ON_THE_LINE = r"[ \t]*(?:[.,;:)][ \t]*)?[^\s.,;:)]" }
pattern! { A_NOTE_ON_IT = r"[ \t]*(?::|[-\u2013\u2014][ \t])" }
pattern! {
    /// A bare "to" between two periods, which after "compare" may be the comparison itself.
    BARE_TO (i) = r"^\s*to\s*$"
}
pattern! {
    /// A month and two bare digits: "Mar 24" -- the 24th, or March 2024.
    MONTH_TWO_DIGITS (i) = r"(?:{ANY_OF_MONTH_NAMES})\.?\s+(\d{{2}})"
}
pattern! {
    /// A year that counts from the one named beside it, where "last year" counts from today.
    FROM_THE_ONE_NAMED (i) = r"\b(?:previous|prior|preceding|following)\s+(?:\w+\s+)?(?:year|[fc]\.?y)\b"
}
pattern! {
    /// A period with its year first: "2024 Q1", "FY24 June".
    YEAR_FIRST (i) = r"(?:(?:19|20)\d{{2}}|[fc]\.?y\.?\s*'?\d{{2,4}})\b(?![-/.]\d)"
}

/// How a date is joined to the one before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Range,
    List,
    /// Listed with "and".
    And,
    Compare,
    /// A "to" after "compare", which may be the comparison itself. Settled with the rest of its run.
    LedTo,
    /// And such an "and".
    LedAnd,
}
use Link::{And, Compare, LedAnd, LedTo, List, Range};

pub type Links = Vec<Option<Link>>;

/// Classify the gap between each adjacent pair: range, list, comparison or nothing.
pub fn link_kinds(raws: &[Raw], text: Hay) -> Links {
    let mut links: Links = raws.windows(2).map(|w| link_of(&w[0], &w[1], text)).collect();
    settle_led_links(&mut links);
    links
}

fn link_of(a: &Raw, b: &Raw, text: Hay) -> Option<Link> {
    let gap = part(&text, a.end, b.start);
    let led = || COMPARISON_LEAD.is_in(lead(&text, a.start));
    // A plain "to" or "and" first: most gaps are one, and neither can be a comparison, a slash or a
    // list, so the longer patterns need not be tried.
    let strong = STRONG_LINK.starts(gap);
    if strong && is_a_bullet(text, a, b) {
        return None;
    }
    if a.rule == "split_year" && b.rule == "split_year" && matches!(strip(gap), "-" | "/") {
        return Some(Range); // "2024-25" on a calendar basis: 2024 to 2025
    }
    if strong {
        // Only "to" and "and" can carry a comparison: a dash or "through" after "compare" is still
        // a span.
        return Some(if BARE_TO.starts(gap) && led() { LedTo } else { Range });
    }
    if WEAK_LINK.starts(gap) {
        // "and" lists periods; only "between ... and" makes a span. "Q1 and Q3" is two quarters --
        // one range for both would hold Q2, which nobody named.
        let lead = lead(&text, a.start);
        let between = || BETWEEN_LEAD.is_in(before(lead, lead.len(), 24));
        return Some(if led() {
            LedAnd
        } else if between() {
            Range
        } else {
            And
        });
    }
    if COMPARISON_GAP.starts(gap) {
        return Some(Compare);
    }
    if SLASH_LINK.starts(gap) {
        // Two dated days either side of a slash are an ISO 8601 interval.
        let dated = |spec: &Spec| spec.kind == Kind::AbsDay && spec.year.is_some();
        return Some(if dated(&a.spec) && dated(&b.spec) { Range } else { List });
    }
    if LIST_LINK.starts(gap) {
        return Some(List);
    }
    (LED_LINK.starts(gap) && led()).then_some(Compare)
}

/// A week of a year, or of a month.
fn is_a_week(spec: &Spec) -> bool {
    spec.sub_period.is_some_and(|(_, _, unit)| unit == Grain::Week)
        || matches!(spec.kind, Kind::IsoWeek | Kind::NumberedWeek)
}

/// Periods written with no day of their own: a month, a quarter, a half, a year.
fn is_dayless(spec: &Spec) -> bool {
    matches!(spec.kind, Kind::AbsMonth | Kind::AbsQuarter | Kind::AbsHalf | Kind::AbsYear)
}

/// Whether the dash between two dates opens an item of a list, rather than joining them.
///
/// A span may be broken before its dash -- "1 March 2027\n- 5 March 2027 only" is one -- so
/// something must show a list: a blank line, a note on the date, "- 5 March: party", another bullet
/// on the line before or after, or a day or a week under a whole month.
fn is_a_bullet(text: Hay, a: &Raw, b: &Raw) -> bool {
    let gap = part(&text, a.end, b.start);
    if !gap.contains('\n')
        || !DASH_OPENS_A_LINE.is_all(gap)
        || FROM_PREFIX.is_in(before(&text, a.start, 12))
    {
        return false;
    }
    let bullet = |line| OPENS_WITH_A_BULLET.end_at(text, line).is_some();
    A_BLANK_LINE.is_in(gap)
        || A_NOTE_ON_IT.end_at(text, b.end).is_some()
        || is_a_week(&b.spec) && !is_a_week(&a.spec)
        || is_dayless(&a.spec)
            && !is_dayless(&b.spec)
            && MORE_ON_THE_LINE.end_at(text, b.end).is_some()
        || bullet(line_of(&text, a.start))
        || text[b.end..].find('\n').is_some_and(|n| bullet(b.end + n + 1))
}

/// After "compare", which "to" or "and" compares, run by run.
///
/// Whichever word says it most plainly does: "with", "vs" or "against" over "and", and "and" over
/// "to"; the weaker words are then the spans or lists they are elsewhere. So "compare 2023 to 2024"
/// compares, and in "compare Jan to Mar 2024 with Apr to Jun 2024" each "to" is a span.
fn settle_led_links(links: &mut Links) {
    if !links.iter().any(|k| matches!(k, Some(LedTo | LedAnd))) {
        return;
    }
    for (lo, hi) in runs(links, |_| true) {
        let run = &mut links[lo..hi];
        let (to, and) = if run.contains(&Some(Compare)) {
            (Range, And)
        } else if run.contains(&Some(LedAnd)) {
            (Range, Compare)
        } else {
            (Compare, And)
        };
        for link in run.iter_mut().flatten() {
            match *link {
                LedTo => *link = to,
                LedAnd => *link = and,
                _ => {}
            }
        }
    }
}

/// The words before a period that may say a comparison is coming.
fn lead(text: &str, start: usize) -> &str {
    let lead = before(text, start, 40);
    match lead.rfind('(') {
        // Inside brackets, a "compare" outside them does not reach in: in "compare Q1 2024 (January
        // 2024 to March 2024) to Q1 2025" the bracket is one span.
        Some(open) if Some(open) > lead.rfind(')') => &lead[open + 1..],
        _ => lead,
    }
}

/// A comma anywhere in a run makes every "and" in it a list too.
///
/// "Q1, Q2 and Q3" is three quarters. A span stays a span: "2015 to 2016, 2016 to 2017" is two.
pub fn demote_lists(links: &mut Links) {
    for (lo, hi) in runs(links, |_| true) {
        if links[lo..hi].contains(&Some(List)) {
            for link in links[lo..hi].iter_mut().flatten().filter(|link| **link == And) {
                *link = List;
            }
        }
    }
}

/// Two digits after the last month of a span or list of months are its year: "Jan-Mar 24", "Jan to
/// Mar 24", "Jan, Feb and Mar 24" are of 2024, as "Jan-Mar 2024" is.
///
/// On its own "Mar 24" stays what the settings say, the 24th by default. Beside a period with no
/// day, a span from a whole month to the 24th of another is nobody's, and a year written once at the
/// end is how a span of months is written.
///
/// Not where the partner has a day -- "Jan 15 - Mar 24", "15 Jan - Mar 24" -- nor a month written
/// first, "Mar 24 to June", nor the month's last day: "Jan-Mar 31" ends where March does, and 2031
/// was never meant.
pub fn month_years_at_the_end(raws: &mut [Raw], links: &[Option<Link>], text: &str, cfg: &Config) {
    for (i, link) in links.iter().enumerate() {
        let (raw, before) = (raws[i + 1], raws[i].spec);
        // Inside a list its year is written once, at the end.
        let last = matches!(links.get(i + 1), None | Some(None | Some(Compare)));
        if raw.rule != "month_day_year"
            || !(*link == Some(Range) || link.is_some() && last)
            || raw.spec.kind != Kind::AbsDay
            || raw.spec.names_a_year()
            || !is_dayless(&before)
            || before.day_span.is_some()
            || before.day_of_period.is_some()
        {
            continue;
        }
        let digits = MONTH_TWO_DIGITS.whole(&text[raw.start..raw.end]);
        let digits = digits.as_ref().and_then(|m| m.get(1));
        let (Some(month), Some(digits)) = (raw.spec.month, digits) else { continue };
        if word_to_int(digits).is_some_and(|day| !ends_the_month(month, day)) {
            let year = Some(pivot_year(digits, cfg));
            raws[i + 1].spec = Spec { kind: Kind::AbsMonth, day: None, year, ..raw.spec };
        }
    }
}

/// Whether `day` is the month's last, in some year: the 28th or 29th of February.
fn ends_the_month(month: i64, day: i64) -> bool {
    day >= if month == 2 { 28 } else { days_in_month(2001, month) }
}

/// Share one stated year across a list, or across a comparison.
///
/// "Jan, Feb, Mar 2024" is three months of the same year, and comparing "Q1 versus Q2 2024" across
/// two different years defeats the point. The year's basis travels with it: in "Q1, Q2 and Q3 of
/// FY25" all three are fiscal quarters, not just the last.
///
/// A list may hold spans of its own -- "Jan to Mar and Jul to Sep 2024" -- so the year reaches every
/// period in it, spans included. Each side of a comparison shares its own year first, and only a
/// side with none left takes one from across it. A span that states a year keeps it, for its start
/// as well as its end.
pub fn propagate_year(raws: &mut [Raw], links: &[Option<Link>], text: Hay) {
    years_from_the_one_named(raws, links, &text);
    if !links.iter().any(|k| matches!(k, Some(And | List | Compare))) {
        return;
    }
    let written: Vec<bool> = raws.iter().map(|raw| raw.spec.names_a_year()).collect();
    share_a_year_from_now(raws, links, &text);
    let links = pairs_apart(raws, links);
    let mut own = spans_with_a_year(raws, &links);
    for (lo, hi) in runs(&links, |link| link != Compare) {
        if links[lo..hi].iter().any(|k| matches!(k, Some(And | List))) {
            share_year(raws, &links, lo, hi, &own, text);
        }
    }
    for (lo, hi) in runs(&links, |_| true) {
        if links[lo..hi].contains(&Some(Compare)) {
            let alike = alike_but_for_the_year(raws, &links, lo, hi);
            for i in &alike {
                own[*i] = true;
            }
            share_year(raws, &links, lo, hi, &own, text);
        }
    }
    over_the_turn_of_the_year(raws, &links, &text, &written);
}

/// Where a list goes from a December straight to a January, or from a fourth quarter to a first, put
/// the two in two years: "December and January 2027" is December 2026, and "December 2026 and
/// January" January 2027. With each goes what runs up to it or on from it in order: "Oct, Dec and
/// Jan 2027", "24, 25 December and 1 January 2027", "Oct to Dec 2026 and Jan to Mar".
///
/// Not over a "vs", which may set two ends of one year against each other, nor where both have their
/// year `written`, nor in "Q4 and Q1 this year", which says that both are. A fiscal year's December
/// and January follow each other as they stand.
fn over_the_turn_of_the_year(
    raws: &mut [Raw],
    links: &[Option<Link>],
    text: &str,
    written: &[bool],
) {
    let joined: Vec<bool> = (0..links.len())
        .map(|k| links[k] == Some(Range) || is_listed(raws, links, text, k))
        .collect();
    let places: Vec<Option<Place>> = raws.iter().map(|raw| place_in_year(&raw.spec)).collect();
    let turns: Vec<usize> = (0..links.len())
        .filter(|&k| {
            let ends = (places[k], places[k + 1]);
            let turn = matches!(
                ends,
                (Some(Place::Month(12)), Some(Place::Month(1)))
                    | (Some(Place::Quarter(4)), Some(Place::Quarter(1)))
            );
            joined[k] && links[k] != Some(Range) && turn
        })
        .collect();
    if turns.is_empty() {
        return;
    }
    // Whether a period with its year is written further on in the list, or before: not a year by
    // itself, which is all the list's, "In 2027, December and January were slow".
    let mut later = vec![false; raws.len()];
    for k in (0..links.len()).rev() {
        let next = if written[k + 1] { places[k + 1].is_some() } else { later[k + 1] };
        later[k] = joined[k] && next;
    }
    let mut earlier: Vec<bool> =
        (0..raws.len()).map(|k| written[k] && places[k].is_some()).collect();
    for k in 1..raws.len() {
        earlier[k] = earlier[k] || !written[k] && joined[k - 1] && earlier[k - 1];
    }
    let list = Joined { links, joined: &joined, places: &places, written };
    for &k in turns.iter().rev() {
        if later[k] && !written[k] {
            // A span's year stands at its end, "Jan to Mar 2027", until its two ends are read.
            let mut said = k + 1;
            while !raws[said].spec.names_a_year() && links.get(said) == Some(&Some(Range)) {
                said += 1;
            }
            if raws[said].spec.names_another_year() {
                let year = years_on(raws[said].spec, -1);
                list.carry(raws, k, -1, &year);
            }
        }
    }
    for &k in &turns {
        if earlier[k] && !later[k] && raws[k].spec.names_another_year() {
            let year = years_on(raws[k].spec, 1);
            list.carry(raws, k + 1, 1, &year);
        }
    }
}

struct Joined<'a> {
    links: &'a [Option<Link>],
    joined: &'a [bool],
    places: &'a [Option<Place>],
    written: &'a [bool],
}

impl Joined<'_> {
    /// Give `year` to the period at `at` and those that run on from it, `step` by `step`.
    fn carry(&self, raws: &mut [Raw], mut at: usize, step: isize, year: &Spec) {
        while !self.written[at] {
            if raws[at].spec.names_a_year() {
                raws[at].spec.year = year.year;
                raws[at].spec.year_offset = year.year_offset;
            } else if self.links.get(at) != Some(&Some(Range)) {
                return;
            }
            let Some(next) = at.checked_add_signed(step) else { return };
            let link = at.min(next);
            if !self.joined.get(link).is_some_and(|joined| *joined) {
                return;
            }
            let on = match (self.places[link], self.places[link + 1]) {
                (Some(Place::Month(a)), Some(Place::Month(b))) => a <= b,
                (Some(Place::Quarter(a)), Some(Place::Quarter(b))) => a <= b,
                _ => false,
            };
            if !on {
                return;
            }
            at = next;
        }
    }
}

/// Where a period stands in its year.
#[derive(Clone, Copy)]
enum Place {
    Month(i64),
    Quarter(i64),
}

fn place_in_year(spec: &Spec) -> Option<Place> {
    match spec.kind {
        Kind::AbsMonth | Kind::AbsDay if spec.basis != Some(Basis::Fiscal) => {
            spec.month.map(Place::Month)
        }
        Kind::AbsQuarter => spec.index.map(Place::Quarter),
        _ => None,
    }
}

fn years_on(spec: Spec, years: i64) -> Spec {
    match spec.year {
        Some(year) => Spec { year: Some(year + years), ..spec },
        None => Spec { year_offset: Some(spec.year_offset.unwrap_or(0) + years), ..spec },
    }
}

/// Whether what follows `raws[k]` is the next of a list: after a comma or "and", even in "compare Q1
/// and Q2 last year".
fn is_listed(raws: &[Raw], links: &[Option<Link>], text: &str, k: usize) -> bool {
    match links[k] {
        Some(And | List) => true,
        Some(Compare) => WEAK_LINK.starts(part(text, raws[k].end, raws[k + 1].start)),
        _ => false,
    }
}

/// Count "the previous year" from the year written beside it: "Q1 2024 vs Q1 the previous year" is
/// 2024 and 2023, and "Q1 2024 vs previous year's Q1" too. "Q1 last year" is last year's beside any
/// other.
fn years_from_the_one_named(raws: &mut [Raw], links: &[Option<Link>], text: &str) {
    if !raws.iter().any(|raw| raw.spec.year_offset.unwrap_or(0) != 0) {
        return;
    }
    for (lo, hi) in runs(links, |_| true) {
        let run = &mut raws[lo..=hi];
        // The year written before it, or else the first after.
        let Some(first) = run.iter().find(|r| r.spec.year.is_some()) else { continue };
        let mut named = first.spec;
        for raw in run {
            let spec = raw.spec;
            if spec.year.is_some() {
                named = spec;
            } else if spec.names_another_year()
                && !spec.is_relative()
                && FROM_THE_ONE_NAMED.is_in(&text[raw.start..raw.end])
            {
                raw.spec = Spec { year: named.year, basis: spec.basis.or(named.basis), ..spec };
            }
        }
    }
}

/// Share a year counted from this one across the list it ends: "January and March last year" is two
/// months of last year, as "January and March 2024" is of 2024. And across the list it opens: "last
/// year's Q1 and Q3".
///
/// Only that way round, where a written year goes both: "December last year and January" is this
/// January. Nor over a "vs", which as often sets this year against last -- "Q2 vs Q1 last year" --
/// though "compare Q1 and Q2 last year" is a list. Nor to a list that names the same period twice,
/// which is this year's and last year's: "Q1 and Q1 last year".
fn share_a_year_from_now(raws: &mut [Raw], links: &[Option<Link>], text: &str) {
    let given: Vec<usize> =
        (0..raws.len()).filter(|&i| raws[i].spec.year_offset.is_some()).collect();
    for i in given {
        let source = raws[i];
        if source.spec.is_relative() {
            continue;
        }
        let on = source.rule == "year_first";
        let mut taking = vec![];
        let mut k = i;
        loop {
            let next = if on { Some(k + 1) } else { k.checked_sub(1) };
            let Some(next) = next.filter(|next| *next < raws.len()) else { break };
            let link = k.min(next);
            if links[link] != Some(Range) && !is_listed(raws, links, text, link) {
                break;
            }
            k = next;
            if raws[k].spec.is_relative() || raws[k].spec.names_a_year() {
                break;
            }
            // The start of a span takes its year from its end, in the range step.
            let opens = links.get(k) == Some(&Some(Range));
            if !opens && !(on && links[link] == Some(Range) && link == i) {
                taking.push(k);
            }
        }
        let bare = yearless(&source.spec);
        if taking.iter().any(|&k| yearless(&raws[k].spec) == bare) {
            continue;
        }
        for k in taking {
            // With the year it counts from, where that is written: "the previous year".
            let Spec { year, year_offset, .. } = source.spec;
            let basis = raws[k].spec.basis.or(source.spec.basis);
            raws[k].spec = Spec { year, year_offset, basis, ..raws[k].spec };
        }
    }
}

/// Number every week of a span, list or comparison the ISO way where one of them says ISO: in
/// "2026-W10 to W12" so is W12. (With weeks numbered the ISO way they all are.)
pub fn iso_weeks_together(raws: &mut [Raw], links: &[Option<Link>]) {
    if !raws.iter().any(|raw| raw.spec.kind == Kind::NumberedWeek) {
        return;
    }
    for (lo, hi) in runs(links, |_| true) {
        let run = &mut raws[lo..=hi];
        if run.iter().any(|raw| raw.spec.kind == Kind::IsoWeek) {
            for raw in run.iter_mut().filter(|raw| raw.spec.kind == Kind::NumberedWeek) {
                raw.spec.kind = Kind::IsoWeek;
            }
        }
    }
}

/// `links` with the "and" between two comparisons taken out: "Q1 vs Q1 2024 and Q2 vs Q2 2024"
/// compares each quarter with its own twin.
fn pairs_apart(raws: &[Raw], links: &[Option<Link>]) -> Links {
    let mut out = links.to_vec();
    let mut last: Option<usize> = None; // where the last comparison of twins ends
    for k in (0..links.len()).filter(|&k| links[k] == Some(Compare)) {
        let is_range = |link: &&Option<Link>| **link == Some(Range);
        let lo = k - links[..k].iter().rev().take_while(is_range).count();
        let hi = k + 1 + links[k + 1..].iter().take_while(is_range).count();
        if !are_twins(&raws[lo..=k], &raws[k + 1..=hi]) {
            continue;
        }
        if let Some(end) = last.filter(|end| lo == end + 1) {
            if matches!(links[end], Some(And | List)) {
                out[end] = None;
            }
        }
        last = Some(hi);
    }
    out
}

/// Whether two periods are the same but for the year, which only one of them has.
fn are_twins(a: &[Raw], b: &[Raw]) -> bool {
    let dated = |period: &[Raw]| period.iter().any(|raw| raw.spec.year.is_some());
    let bare = |period: &[Raw]| period.iter().map(|r| yearless(&r.spec)).collect::<Vec<_>>();
    dated(a) != dated(b) && bare(a) == bare(b)
}

fn yearless(spec: &Spec) -> Spec {
    Spec { year: None, year_offset: None, basis: None, ..*spec }
}

/// Each side with no year that names a period another side does but for the year: "Q1 vs Q1 2024",
/// "Q1 and Q2 vs Q1 2024". Given the 2024 it would be compared with itself, so it stays the one in
/// progress, on the other's basis: "Q1 vs Q1 FY25" is two fiscal quarters.
fn alike_but_for_the_year(
    raws: &mut [Raw],
    links: &[Option<Link>],
    lo: usize,
    hi: usize,
) -> Vec<usize> {
    // Each side a list of periods, and each period the matches of a span, or one: the first and the
    // last.
    let mut sides = vec![vec![(lo, lo)]];
    for (k, link) in links.iter().enumerate().take(hi).skip(lo) {
        let side = sides.last_mut().expect("there is a side");
        match link {
            Some(Range) => side.last_mut().expect("it has a period").1 = k + 1,
            Some(Compare) => sides.push(vec![(k + 1, k + 1)]),
            _ => side.push((k + 1, k + 1)),
        }
    }
    let name = |raws: &[Raw], (first, last): (usize, usize)| -> Vec<Spec> {
        raws[first..=last].iter().map(|raw| yearless(&raw.spec)).collect()
    };
    let has_a_year = |raws: &[Raw], (first, last): (usize, usize)| {
        raws[first..=last].iter().any(|raw| raw.spec.year.is_some())
    };
    // The first period with a year of each name, looked up rather than compared pair by pair: "over
    // 3 days ago over 3 days ago ..." is a comparison of thousands.
    let mut dated: HashMap<Vec<Spec>, (usize, usize)> = HashMap::new();
    for &period in sides.iter().flatten().filter(|period| has_a_year(raws, **period)) {
        dated.entry(name(raws, period)).or_insert(period);
    }
    let mut alike = vec![];
    if dated.is_empty() {
        return alike;
    }
    for side in &sides {
        let (first, last) = (side[0].0, side[side.len() - 1].1);
        if has_a_year(raws, (first, last)) {
            continue;
        }
        let twins = side.iter().filter_map(|period| dated.get(&name(raws, *period)));
        let Some(&(from, to)) = twins.min() else { continue };
        let basis = raws[from..=to].iter().find_map(|raw| raw.spec.basis);
        for (i, raw) in raws.iter_mut().enumerate().take(last + 1).skip(first) {
            alike.push(i);
            // A month or a day is the same on either basis.
            if matches!(raw.spec.kind, Kind::AbsQuarter | Kind::AbsHalf) {
                raw.spec.basis = raw.spec.basis.or(basis);
            }
        }
    }
    alike
}

/// Whether each match is of a span that states a year, "Jan-Mar 2024". The range step gives the
/// start that year; a list or comparison around it must not.
///
/// And of every to-date with an end: "YTD to March vs 2024" is this year's against 2024, as "YTD
/// March vs 2024" is.
fn spans_with_a_year(raws: &[Raw], links: &[Option<Link>]) -> Vec<bool> {
    let mut own = vec![false; raws.len()];
    for (lo, hi) in runs(links, |link| link == Range) {
        let to_date = raws[lo].spec.kind == Kind::ToDate;
        if to_date || raws[lo..=hi].iter().any(|raw| raw.spec.names_a_year()) {
            own[lo..=hi].fill(true);
        }
    }
    own
}

/// Each longest run of links that are `linked`, from its first to past its last. It joins the
/// matches from the first up to and with the last.
fn runs(links: &[Option<Link>], linked: impl Fn(Link) -> bool) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut start = None;
    for (i, link) in links.iter().enumerate() {
        if link.is_some_and(&linked) {
            start = start.or(Some(i));
        } else if let Some(lo) = start.take() {
            out.push((lo, i));
        }
    }
    out.extend(start.map(|lo| (lo, links.len())));
    out
}

/// Give each of the matches from `lo` to `hi` with no year the next one stated after it, or else the
/// last before it, and its basis -- but not a span's start whose span states a year of its own
/// (`own`).
///
/// A span with none takes it at its end only, as if written there: the range step then gives it to
/// the start, and moves the start back a year if the span would run backwards. "Dec to Feb and Jul
/// 2024" is December 2023 to February 2024, as "Dec to Feb 2024" is.
fn share_year(
    raws: &mut [Raw],
    links: &[Option<Link>],
    lo: usize,
    hi: usize,
    own: &[bool],
    text: Hay,
) {
    let Some(last) = raws[lo..=hi].iter().rfind(|raw| raw.spec.year.is_some()) else { return };
    // Where years are written first, "2024 Q1, Q2, 2025 Q1, Q2", the one before is its own.
    let (mut source, mut first) = (last.spec, false);
    let mut led: Vec<Option<Spec>> = Vec::with_capacity(hi + 1 - lo);
    for raw in &raws[lo..=hi] {
        led.push(if raw.spec.year.is_none() {
            led.last().copied().flatten()
        } else {
            YEAR_FIRST.end_at(text, raw.start).map(|_| raw.spec)
        });
    }
    for i in (lo..=hi).rev() {
        let spec = raws[i].spec;
        if spec.year.is_some() {
            (source, first) = (spec, led[i - lo].is_some());
            continue;
        }
        if i < hi && links[i] == Some(Range) || own[i] {
            continue;
        }
        if !spec.names_a_year() && !spec.is_relative() {
            let given = led[i - lo].filter(|_| first).unwrap_or(source);
            raws[i].spec = Spec { year: given.year, basis: spec.basis.or(given.basis), ..spec };
        }
    }
}

/// Make both endpoints agree on year and basis before resolving.
///
/// Otherwise "Q1 to Q2 of 2024" resolves one end fiscally, the other on the calendar.
///
/// A month or day with a plain year of its own keeps the calendar: "March 2024" is March 2024, and
/// joining it to "FY24" must not turn it into the March of fiscal 2024.
///
/// A year counted from this one reaches back from the end -- "Q1 to Q3 last year" -- and on from the
/// start only where it is written first, `year_first`: "last year's Q1 to Q3". "March last year to
/// May" may well run to this May.
pub fn unify(mut a: Spec, mut b: Spec, year_first: bool) -> (Spec, Spec) {
    // A month or day that names its own year is a calendar fact, whatever it is joined to.
    let is_dated = |s: &Spec| matches!(s.kind, Kind::AbsMonth | Kind::AbsDay) && s.year.is_some();
    let (a_dated, b_dated) = (is_dated(&a), is_dated(&b));
    if !a.is_relative() && !b.is_relative() {
        if b.year.is_some() && !a.names_a_year() {
            a.year = b.year;
        } else if a.year.is_some() && !b.names_a_year() {
            b.year = a.year;
        }
        if b.year_offset.is_some() && !a.names_a_year() {
            a.year_offset = b.year_offset;
        } else if year_first && !b.names_a_year() {
            b.year_offset = a.year_offset;
        }
    }
    let basis = a.basis.or(b.basis);
    if !a_dated {
        a.basis = a.basis.or(basis);
    }
    if !b_dated {
        b.basis = b.basis.or(basis);
    }
    (a, b)
}
