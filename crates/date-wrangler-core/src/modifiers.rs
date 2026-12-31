//! The modifiers and the counts written around a date: "since March", "two weeks from 1 April".

use crate::connectors::{
    a_day_from_today, names_a_day, operator_before, prefix_mod, suffix_mod, Raw, ARTICLE, COUNT_ON,
    COUNT_ON_HINT, DURATION_FROM, END_OF, FROM_FORWARD, FROM_PREFIX, PLUS_COUNT,
};
use crate::rules::parts::{scale_of, unit_of};
use crate::spec::{Part, Spec};
use crate::text::{after, back, is_space, part};
use crate::types::{Grain, Mod};
use crate::vocab::word_to_int;

/// Enough for "one hundred and seventy-seven business days following".
const COUNT_REACH: usize = 64;

/// The part of the text that a date may take words from, so that no word is in two dates.
#[derive(Clone, Copy, Debug)]
pub struct Free {
    /// Where the date before ends. In "0 MONTH BEFORE 1Q" the "before" is of the count on its left.
    pub from: usize,
    /// Where the words of the next date begin. In "May or prior YTD" the "prior" is of the YTD.
    pub to: usize,
}

/// The date moved by a count written around it: "two weeks from 1 April", "1 April + 2 weeks", "15
/// March minus 3 days". None when there is no such count.
fn counted_on(raw: &Raw, text: &str, free: Free) -> Option<Raw> {
    let spec = raw.spec;
    let relative = spec.is_relative() && !a_day_from_today(&spec);
    if spec.shift.is_some() || spec.modifier.is_some() || relative {
        return None;
    }
    // The patterns only where they could match: most dates have neither.
    let tail = after(text, raw.end, COUNT_REACH);
    let may_add = tail.trim_start_matches(is_space).starts_with(['+', 'p', 'P', 'm', 'M']);
    let (sign, found, start, end);
    let added = may_add.then(|| PLUS_COUNT.at(tail, 0)).flatten();
    if let Some(after) = added.filter(|after| raw.end + after.end() <= free.to) {
        let minus = after.get(1)?.eq_ignore_ascii_case("minus");
        sign = if minus { -1 } else { 1 };
        (start, end) = (raw.start, raw.end + after.end());
        found = (after.get(2)?, after.get(3)?);
    } else {
        // Counted on from a single day only: "two weeks from 1 April" is the 15th, but "a year from
        // March" may as well be the twelve months starting in March, and is left flagged as unread
        // rather than guessed.
        let window = back(text, raw.start, COUNT_REACH).max(free.from);
        let head = part(text, window, raw.start);
        if !names_a_day(&spec) || !COUNT_ON_HINT.is_in(head) {
            return None;
        }
        let before = COUNT_ON.search(head, 0)?;
        sign = 1;
        (start, end) = (window + before.start(), raw.end);
        found = (before.get(1)?, before.get(2)?);
    }
    let (count, unit) = found;
    let one = count.eq_ignore_ascii_case("a") || count.eq_ignore_ascii_case("an");
    let count = if one { 1 } else { word_to_int(count)? };
    // A unit that is not one is a business day's: the patterns take nothing else.
    let named = unit_of(unit);
    if named.is_none() && !names_a_day(&spec) {
        return None; // "March 2024 + 3 business days": from which day of it?
    }
    let shift = Some((count * scale_of(unit) * sign, named.unwrap_or(Grain::Day)));
    Some(Raw::new(raw.rule, Spec { shift, business: named.is_none(), ..spec }, start, end))
}

/// Attach a leading or trailing modifier, extending the span over it.
pub fn apply_modifier(raw: &Raw, text: &str, free: Free) -> Raw {
    if let Some(moved) = counted_on(raw, text, free) {
        return moved;
    }
    let spec = raw.spec;
    let next = after(text, raw.end, 24);
    if let Some((modifier, end)) = suffix_mod(next).filter(|(_, end)| raw.end + end <= free.to) {
        let spec = Spec { modifier: Some(modifier), ..spec };
        return Raw { spec, end: raw.end + end, ..*raw };
    }
    let window = back(text, raw.start, 28).max(free.from);
    let mut before = part(text, window, raw.start);
    // Past a "the": "since the last quarter" is open-ended.
    if let Some(article) = ARTICLE.search(before, 0) {
        before = &before[..article.start()];
    }
    let bounded = |modifier, start| {
        let spec = Spec { modifier: Some(modifier), ..spec };
        Raw { spec, start: window + start, ..*raw }
    };
    if let Some((modifier, start)) = operator_before(before).filter(|_| !spec.through_today) {
        return bounded(modifier, start);
    }
    // "since 1 June 2018 till date" says where it ends: today.
    let ends = |modifier| modifier == Mod::Since && spec.through_today;
    if let Some(bound) = prefix_mod(before).filter(|bound| !ends(bound.modifier)) {
        let mut out = bounded(bound.modifier, bound.start);
        // "since" alone points to the past; "from", "starting", "on or after" may not.
        out.spec.since = bound.modifier == Mod::Since
            && bound.words.trim_start_matches(is_space).to_lowercase().starts_with("since");
        // "before / by / until the end of March" means by the close of March, and not before its
        // last third.
        if matches!(bound.modifier, Mod::Before | Mod::Until)
            && spec.part == Some(Part::Late)
            && END_OF.starts(&text[raw.start..raw.end])
        {
            out.spec.part = None;
            out.spec.modifier = Some(Mod::Until);
        }
        return out;
    }
    if spec.modifier.is_some() || spec.through_today {
        return *raw;
    }
    // "from 15 March" runs onwards -- unless it says where it stops.
    let Some(from) = FROM_PREFIX.search(before, 0) else { return *raw };
    if let Some(on) = FROM_FORWARD.end_at(next, 0).filter(|on| raw.end + on <= free.to) {
        return Raw { end: raw.end + on, ..bounded(Mod::Since, from.start()) };
    }
    if names_a_day(&spec) && !DURATION_FROM.is_in(before) {
        return bounded(Mod::Since, from.start());
    }
    *raw
}
