//! The steps [`parse`](crate::wrangler::parse) takes after scanning: years shared and moved back,
//! the day each relative period counts from, one match or a span resolved into ranges, and the
//! diagnostics and confidence that go with them.

use std::collections::BTreeMap;

use crate::config::Config;
use crate::connectors::{
    Diagnostic, Notes, Raw, ARTICLE, COMPARISON_LEAD, ENDS_IN_LAST_TO_DATE, ENDS_IN_MONTH_TO_DATE,
    ENDS_IN_WEEKDAY, GAP_WORDS, NTH_LEAD, NTH_TAIL, ORDINAL_THEN, QUALIFIER_AFTER,
    QUALIFIER_BEFORE, SPLIT_YEAR_TAIL, THEN_A_MONTH, THEN_A_YEAR, UNIT_OF, WEEKDAY_THEN_WEEK,
    WEEKS_ON,
};
use crate::date::Date;
use crate::linking::{unify, Link};
use crate::normalize::Normalized;
use crate::pattern::{Groups, Hay};
use crate::qualifiers::{shares_its_lead, unread_beside, Beside, REACH};
use crate::resolve::{default_year_for, resolve, to_date_ending};
use crate::rules::dates::{TD_A_FIGURE, TD_DAY_ENDS};
use crate::spec::{Kind, Spec};
use crate::text::{after, ahead, back, before, ends_with_any, part, quoted, strip};
use crate::types::{DateMatch, DateRange, Grain, JoinedBy};
use crate::vocab::{ANY_OF_MONTH_NAMES, ANY_OF_WEEKDAY_NAMES, MONTH_DISPLAY, WEEKDAY_DISPLAY};

pattern! {
    /// A relative period that counts from whatever was just named: "the previous month", "the
    /// same quarter last year", "prior year", "the year before".
    COUNTS_FROM_NAMED (i) =
        r"^(?:the\s+)?(?:previous|prior|preceding|same)\b"
        r"|^(?:the\s+)?(?:day|week|fortnight|month|quarter|half|year)\s+(?:before|after)\b"
}
pattern! {
    /// "vs LY", "against PY": the finance shorthand for the same period last year. Read only
    /// straight after a comparison word -- on its own "PY" is as likely a file extension.
    SHORT_YEAR_BACK (i) =
        r"\s*{GAP_WORDS}(?:vs\.?|v/s|versus|against|compared\s+(?:to|with)|as\s+against"
        r"|(with|to|and))\s+(ly|py)\b"
}
pattern! { A_YEAR_BEFORE = r"\b(?:19|20)\d{{2}}[\s-]{{1,3}}$" }
pattern! { LY_OR_PY = r"\b[LlPp][Yy]\b" }
pattern! {
    /// "a year earlier", "3 months before": a count back from whatever was just named.
    EARLIER (i) = r"\b(?:earlier|before|prior)\s*$"
}
pattern! {
    /// Matches that can describe a noun -- "the March figures", "the Q1 numbers", "the 15 March
    /// meeting" -- and so leave "the" to the noun. An ordinal is not one: "the 15th of March".
    DESCRIBES (i) =
        r"(?:{ANY_OF_MONTH_NAMES}|{ANY_OF_WEEKDAY_NAMES}|today|yesterday|tomorrow)\b"
        r"|'|\d(?!\d*(?:st|nd|rd|th)\b)|[qh]\s*\d|[fc]\.?y\.?\s*'?\d"
}
pattern! {
    /// Between a to-date and the month or day it ends at, written straight after it on the same
    /// line: "FYTD March", "YTD 15 March", "YTD as of 15 March 2024".
    TO_DATE_END (i) = r"[^\S\r\n]+(as\s+(?:of|at|on)[^\S\r\n]+|end(?:ing|ed)[^\S\r\n]+)?"
}
pattern! { A_DAY_LED (i) = "(?!{TD_A_FIGURE})" }
pattern! { A_DAY_ENDS (i) = "(?!{TD_A_FIGURE}){TD_DAY_ENDS}" }

/// Add "LY" and "PY" where a comparison ends in one: "Q1 2024 vs LY", "Q1 FY25 claims vs PY",
/// "compare Q1 2024 with LY".
pub fn short_years_back(raws: Vec<Raw>, text: Hay) -> Vec<Raw> {
    if !text.contains(['y', 'Y']) || !LY_OR_PY.is_in(text) {
        return raws;
    }
    let mut out = Vec::with_capacity(raws.len() + 1);
    for (i, raw) in raws.iter().enumerate() {
        out.push(*raw);
        let Some(m) = SHORT_YEAR_BACK.at(text, raw.end) else { continue };
        if raws.get(i + 1).is_some_and(|next| m.end() > next.start) {
            continue;
        }
        // "with", "to" and "and" compare only after a word that says so, as between dates.
        if m.get(1).is_some() && !COMPARISON_LEAD.is_in(before(&text, raw.start, 40)) {
            continue;
        }
        let spec = Spec { year_offset: Some(-1), ..Spec::new(Kind::ThisPeriod) };
        out.extend(m.span(2).map(|(start, end)| Raw::new("same_period", spec, start, end)));
    }
    out
}

/// "the same period last year", "LY": a period with no unit of its own.
pub fn is_same_period(raw: &Raw) -> bool {
    raw.rule == "same_period" && raw.spec.kind == Kind::ThisPeriod && raw.spec.unit.is_none()
}

/// The links over which the second date may be told by the first: a list or a comparison.
fn is_beside(link: Option<Link>) -> bool {
    link.is_some_and(|link| link != Link::Range)
}

/// Make a period named only as another moved back into that period, moved back.
///
/// "Q1 2024 vs the same period last year" is Q1 2023, "YTD vs LY" last year's year to date, "March
/// 2024 vs a year earlier" March 2023 and "vs 3 months earlier" December 2023. Returns where that was
/// done; the spec there is now its partner's, moved.
pub fn periods_moved_back(raws: &mut [Raw], links: &[Option<Link>], text: &str) -> Vec<bool> {
    let mut out = vec![false; raws.len()];
    for k in (0..links.len()).filter(|&k| is_beside(links[k])) {
        let (a, b) = (raws[k].spec, raws[k + 1]);
        let years_back =
            |years| Spec { year_offset: Some(a.year_offset.unwrap_or(0) + years), ..a };
        let moved = if is_same_period(&b) {
            years_back(b.spec.year_offset.filter(|years| *years != 0).unwrap_or(-1))
        } else {
            let count = b.spec.count.filter(|count| *count != 0);
            let (Some(unit), Some(count)) = (b.spec.unit, count) else { continue };
            if b.rule != "ago" || a.shift.is_some() || !EARLIER.is_in(&text[b.start..b.end]) {
                continue;
            }
            match unit {
                Grain::Year => years_back(-count),
                _ => Spec { shift: Some((-count, unit)), ..a },
            }
        };
        raws[k + 1].spec = moved;
        out[k + 1] = true;
    }
    out
}

/// The day each relative period counts from, when it is not today.
///
/// "March 2024 compared to the previous month" is February 2024, not the month before today; "2024
/// vs prior year" is 2023. A period already moved back from its partner is its partner's, and counts
/// from where it does.
pub fn anchors(
    raws: &[Raw],
    links: &[Option<Link>],
    text: &str,
    day: Date,
    cfg: &Config,
    moved_back: &[bool],
) -> BTreeMap<usize, Date> {
    let mut out = BTreeMap::new();
    for k in (0..links.len()).filter(|&k| is_beside(links[k]) && !moved_back[k + 1]) {
        let (a, b) = (&raws[k], &raws[k + 1]);
        if a.spec.is_relative()
            || !b.spec.is_relative()
            || !COUNTS_FROM_NAMED.starts(&text[b.start..b.end])
        {
            continue;
        }
        if let Some(start) = start_beside(raws, links, k, day, cfg) {
            out.insert(k + 1, start);
        }
    }
    out
}

/// Where the period at `k` starts, for the one that counts from it. The March of "2024 MTD to March
/// vs the month before" is 2024's.
fn start_beside(
    raws: &[Raw],
    links: &[Option<Link>],
    k: usize,
    day: Date,
    cfg: &Config,
) -> Option<Date> {
    if k > 0 && links[k - 1] == Some(Link::Range) {
        let (a, b) = unify(raws[k - 1].spec, raws[k].spec, false);
        if let Some(ends) = to_date_ending(&a, &b, day, cfg) {
            return ends.1.start;
        }
    }
    resolve(&raws[k].spec, day, cfg).ok()?.start
}

/// Give each match its group, numbered 0, 1, 2... in the order they appear.
///
/// Inside [`parse`](crate::wrangler::parse) a group is known by the index of its first scanned
/// fragment, which counts fragments that never became a match.
pub fn number_groups(matches: &mut [DateMatch], groups: &[(usize, Option<JoinedBy>)]) {
    let mut number = BTreeMap::new();
    for (one, (run, joined)) in matches.iter_mut().zip(groups) {
        let next = number.len();
        one.group = *number.entry(*run).or_insert(next);
        one.joined_by = *joined;
    }
}

/// Join a to-date to the month or day written straight after it, as "to" and "through" join them.
/// Only where that is an end it can have: "last MTD March" and "MTD March next year" stay two.
pub fn to_dates_with_an_end(
    raws: &[Raw],
    links: &mut [Option<Link>],
    text: Hay,
    day: Date,
    cfg: &Config,
) {
    for k in 0..links.len() {
        let (a, b) = (&raws[k], &raws[k + 1]);
        if links[k].is_some()
            || a.spec.kind != Kind::ToDate
            || !matches!(b.spec.kind, Kind::AbsMonth | Kind::AbsDay)
            || b.spec.day_span.is_some()
        {
            continue;
        }
        let Some(gap) = TO_DATE_END.whole(part(&text, a.end, b.start)) else { continue };
        // "MTD 1 March to 15 March" is a span beside an MTD, not where the MTD ends.
        let near = k.saturating_sub(1)..links.len().min(k + 2);
        if links[near].contains(&Some(Link::Range)) {
            continue;
        }
        let day_ends = || A_DAY_ENDS.at(text, b.end).is_some();
        let no_year = b.spec.year.is_none();
        let in_words = text[b.start..].starts_with(char::is_alphabetic);
        if b.spec.kind == Kind::AbsDay && in_words && no_year {
            // "FYTD March 12 deals": the 12 is not a day of March, or may not be.
            let led = gap.get(1).is_some();
            if !(if led { A_DAY_LED.at(text, b.end).is_some() } else { day_ends() }) {
                continue;
            }
        } else if &text[b.start..b.end] == "may" && !day_ends() {
            continue; // "sales MTD may differ"
        } else if no_year
            && A_YEAR_BEFORE.search(text.part(0, a.start), back(&text, a.start, 8)).is_some()
        {
            continue; // "2024 MTD May orders": a year no rule took, so which May is not known
        }
        let (a, b) = unify(a.spec, b.spec, false);
        if to_date_ending(&a, &b, day, cfg).is_some() {
            links[k] = Some(Link::Range);
        }
    }
}

/// Give "the" to the phrase it belongs to: "the year 2013", "the last quarter".
///
/// A match that can describe a noun -- "the March figures" -- leaves it alone, since there the
/// article is the noun's: "the March 2026 figures" is the right rewrite.
pub fn take_article(matches: &mut [DateMatch], text: &str) {
    let text: Hay = text.into();
    let mut floor = 0;
    for m in matches {
        let (lo, hi) = m.span;
        let start = back(&text, lo, 12).max(floor);
        // Most matches have no "the" in front, and are soon told.
        let any = part(&text, start, lo).to_ascii_lowercase().contains("the");
        let article = any.then(|| ARTICLE.search(text.part(0, lo), start)).flatten();
        if let Some(article) = article.filter(|_| !DESCRIBES.starts(&m.text)) {
            m.span = (article.start(), hi);
            m.text = text[article.start()..hi].to_string();
        }
        floor = m.span.1;
    }
}

/// Re-point diagnostics found in the normalised text, where "¼" is three characters, at the caller's
/// string.
pub fn diagnostics_to_original(notes: &mut Notes, norm: &Normalized) {
    for d in notes.each() {
        d.span = norm.to_original(d.span.0, d.span.1);
        d.text = norm.original[d.span.0..d.span.1].to_string();
    }
}

/// Lower confidence where a meaning-changing word next to a match went unread.
///
/// The rules cover the combinations people actually write, but not every one. When a qualifier is
/// left over the honest answer is "I read part of this", not a confident range -- so the match
/// survives with reduced confidence and an explanation naming the words that were dropped.
pub fn flag_unread_qualifiers(matches: &mut [DateMatch], text: &str, notes: &mut Notes) {
    let spans: Vec<(usize, usize)> = matches.iter().map(|m| m.span).collect();
    let ends: Vec<usize> = spans.iter().map(|span| span.1).collect();
    let gap = |i: usize| part(text, if i > 0 { ends[i - 1] } else { 0 }, spans[i].0);
    let gaps: Vec<&str> = (0..spans.len()).map(gap).collect();
    let shared = shares_its_lead(&gaps, text, &ends);
    let near = |gap| before(gap, gap.len(), REACH);
    let mut lead = "";
    for i in 0..matches.len() {
        let (lo, hi) = spans[i];
        if !shared[i] {
            lead = near(gaps[i]);
        }
        let next = spans.get(i + 1).copied();
        let words = dropped(text, gaps[i], (lo, hi), next, matches[i].range.grain);
        let words = words.map(|words| strip(words).to_string()).or_else(|| {
            let touches = i > 0 && strip(gaps[i]).is_empty();
            let beside = Beside {
                before: near(gaps[i]),
                after: after(text, hi, REACH),
                lead,
                day_before: touches.then(|| matches[i - 1].text.as_str()),
                then_a_date: next.is_some_and(|next| strip(part(text, hi, next.0)).is_empty()),
            };
            unread_beside(&text[lo..hi], &beside)
        });
        let Some(words) = words else { continue };
        notes.add(|| {
            let (said, words) = (quoted(&text[lo..hi]), quoted(&words));
            let reason = format!("read {said} but not {words}, which changes the period");
            Diagnostic::new(text, lo, hi, "partial", reason)
        });
        matches[i].confidence = matches[i].confidence.min(DOUBTFUL);
    }
}

/// The words of a known shape straight before or after the match at `lo..hi` that make it another
/// period.
fn dropped<'t>(
    text: &'t str,
    gap: &'t str,
    (lo, hi): (usize, usize),
    next: Option<(usize, usize)>,
    grain: Grain,
) -> Option<&'t str> {
    let said = &text[lo..hi];
    let after = after(text, hi, 24);
    let before = before(gap, gap.len(), 24);
    let words = |found: Groups<'t>| found.whole();
    // "May 2024 or later than June": the "later" is of the next date.
    let of_the_next = |found: &Groups| {
        ends_with_any(found.whole(), &["later", "earlier"])
            && next.is_some_and(|next| next.0 < hi + found.end())
    };
    let qualifier = QUALIFIER_AFTER.at(after, 0).filter(|found| !of_the_next(found));
    if let Some(found) = qualifier.or_else(|| QUALIFIER_BEFORE.search(before, 0)) {
        return Some(words(found));
    }
    let four = &text[back(text, hi, 4)..hi];
    if four.chars().filter(|c| c.is_numeric()).count() == 4 {
        // "Q3 2024-25": the second year of a split year, left behind.
        if let Some(found) = SPLIT_YEAR_TAIL.at(after, 0) {
            return Some(words(found));
        }
    }
    // In each of these the words beside the match are looked at first: most often there are none,
    // and they are read much sooner than the match is.
    let tail = NTH_TAIL.at(after, 0).filter(|_| NTH_LEAD.starts(said));
    if let Some(found) = tail {
        return Some(words(found));
    }
    let weeks = WEEKDAY_THEN_WEEK.at(after, 0).or_else(|| WEEKS_ON.search(before, 0));
    if let Some(found) = weeks.filter(|_| ENDS_IN_WEEKDAY.is_in(said)) {
        return Some(words(found));
    }
    let read_next = next.is_some_and(|next| next.0 < ahead(text, hi, 24));
    let month = (!read_next).then(|| THEN_A_MONTH.at(after, 0)).flatten();
    if let Some(found) = month.filter(|_| ENDS_IN_LAST_TO_DATE.starts(said)) {
        return Some(words(found));
    }
    let year = THEN_A_YEAR.at(after, 0).filter(|_| ENDS_IN_MONTH_TO_DATE.is_in(said));
    if let Some(year) = year {
        // Unless the number opens a date of its own: "March YTD 2024 Q1". The year read by itself is
        // still one that may be this month's.
        let end = hi + year.end();
        if !next.is_some_and(|(opens, ends)| opens < end && end < ends) {
            return Some(words(year));
        }
    }
    if said.to_lowercase().starts_with("last ") {
        if let Some(found) = ORDINAL_THEN.search(before, 0) {
            return Some(words(found));
        }
    }
    // "the quarter of <something not read as a month>": a bigger period that holds the date. "the
    // month of March" is March, so only a coarser unit counts.
    let unit = UNIT_OF.search(before, 0)?;
    let named = Grain::from_name(&unit.get(1)?.to_lowercase())?;
    (named > grain).then(|| words(unit))
}

pub fn emit(
    range: DateRange,
    (start, end): (usize, usize),
    norm: &Normalized,
    confidence: f64,
    endpoints: Option<(DateRange, DateRange)>,
) -> DateMatch {
    let span = norm.to_original(start, end);
    let text = norm.original[span.0..span.1].to_string();
    DateMatch { range, text, span, confidence, endpoints, group: 0, joined_by: None }
}

/// The first and last day of "1-15 March", read as one fragment rather than two.
fn day_span_ends(spec: &Spec, r: &DateRange) -> Option<(DateRange, DateRange)> {
    if spec.day_span.is_none() || spec.modifier.is_some() {
        return None;
    }
    let (start, end) = r.start.zip(r.end)?;
    let day = |from, to| DateRange::of(Some(from), Some(to), Grain::Day, r.basis);
    Some((day(start, start.plus_days(1)?), day(end.plus_days(-1)?, end)))
}

/// The confidence of a period whose year was not written, and was taken from today: "September",
/// "Q1", "15 March". The period is certain; the year is a guess.
pub const YEAR_GUESSED: f64 = 0.7;
/// And of one that was read only in part.
pub const DOUBTFUL: f64 = 0.5;

/// What is asked of a text, on which day and with which settings.
pub struct Asked<'a> {
    pub day: Date,
    pub cfg: &'a Config,
    pub body: Hay<'a>,
    pub norm: &'a Normalized<'a>,
}

impl Asked<'_> {
    /// One fragment, with the modifier it has, as a match counted from `day`.
    pub fn single(&self, raw: &Raw, day: Date, notes: &mut Notes) -> Option<DateMatch> {
        let body = &*self.body;
        let mut say = |why: String| {
            notes.add(|| Diagnostic::new(body, raw.start, raw.end, raw.rule, why));
        };
        let range = match resolve(&raw.spec, day, self.cfg) {
            Ok(range) => range,
            Err(why) => {
                say(why.message().to_string());
                return None;
            }
        };
        // A range with no day is not an answer: it reads as a valid result and quietly matches no
        // rows.
        if range.is_empty() {
            say("resolved to an empty period".to_string());
            return None;
        }
        let mut confidence = raw.spec.confidence;
        if self.year_guessed(&raw.spec, day) {
            confidence = confidence.min(YEAR_GUESSED);
        }
        let doubt = weekday_clash(&raw.spec, &range)
            .or_else(|| shift_doubt(raw, &range))
            .or_else(|| part_of_day(raw, body));
        if let Some(doubt) = doubt {
            confidence = confidence.min(DOUBTFUL);
            say(doubt);
        }
        let ends = day_span_ends(&raw.spec, &range);
        Some(emit(range, (raw.start, raw.end), self.norm, confidence, ends))
    }

    /// Whether resolving `spec` takes its year from today because none was written.
    ///
    /// "last March" and "Q1 last year" say which year, relative to today; "Q3 to date" says it is the
    /// current one. "September" does not say at all.
    pub fn year_guessed(&self, spec: &Spec, day: Date) -> bool {
        !spec.names_a_year()
            && !spec.through_today
            && default_year_for(spec, day, self.cfg).is_some()
    }
}

/// "Monday, 15 March 2024" -- when the weekday written is not the date's.
pub fn weekday_clash(spec: &Spec, r: &DateRange) -> Option<String> {
    let (written, start) = spec.weekday.zip(r.start).filter(|_| r.days() == Some(1))?;
    let actual = start.weekday();
    (actual != written).then(|| {
        let (day, month) = (start.day(), MONTH_DISPLAY[start.month() as usize - 1]);
        let (actual, written) =
            (WEEKDAY_DISPLAY[actual as usize], WEEKDAY_DISPLAY[written as usize]);
        let year = start.year();
        format!(
            "{day:02} {month} {year:04} is a {actual}, not a {written}, so one of the two is wrong"
        )
    })
}

/// A count from a date that may not mean what it is read as.
fn shift_doubt(raw: &Raw, r: &DateRange) -> Option<String> {
    let (_, unit) = raw.spec.shift?;
    let (moved, by) = (r.grain.name(), unit.name());
    if raw.rule == "shift_the" && unit > r.grain {
        // "the week before 15 March": the 8th, or the whole week before it?
        return Some(format!(
            "read as the {moved} a {by} away; it may mean the whole {by} before or after instead"
        ));
    }
    (raw.rule == "shift" && unit < r.grain)
        .then(|| format!("moved a {moved} by {by}s, which does not land on whole ones"))
}

fn part_of_day(raw: &Raw, body: &str) -> Option<String> {
    let text = quoted(&body[raw.start..raw.end]);
    match raw.rule {
        "within_of" => Some(format!(
            "read {text} as the date alone: the window may run either side of it, or only after it"
        )),
        "last_days" if raw.spec.count != Some(1) => {
            Some(format!("read {text} as all the days from the first of them to the last"))
        }
        "part_of_day" => Some(format!("read {text} as today: date-wrangler answers in whole days")),
        _ => None,
    }
}
