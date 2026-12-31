//! What stands beside a month: the weeks of "March 2027, week 2 and week 3", and the year of
//! "January to December 2025".

use crate::config::{Config, Strictness};
use crate::connectors::{is_weak, looks_like_a_person, opens_with_a_capital, Notes, Raw, CUE};
use crate::linking::Link;
use crate::pattern::Hay;
use crate::scanning::{
    in_a_year, is_a_full_month, is_a_year, opens_a_line, scan, takes_a_year, year_from_now, BLANKS,
    THEN_ISO,
};
use crate::spec::{Kind, Spec};
use crate::text::{before, is_space, line_of, part, strip};
use crate::types::Grain;

pattern! {
    /// Between the two ends of a span: "January to March".
    TO_THE_END (i) = r"\s*(?:-|\u2013|\u2014|\b(?:to|through|thru|until|till)\b)\s*$"
}
pattern! { AND_THE_END (i) = r"\s+and\s+$" }
pattern! { BETWEEN (i) = r"\bbetween\s+$" }
pattern! { THEN_WEEKS (i) = r"[\s,:(-]+(?=(?:week|wk))" }
pattern! { MORE_WEEKS (i) = r"\d|(?:week|wk)" }
pattern! { A_PLAIN_WEEK (i) = r"(?:week|wk)\s*0?([1-5]),?" }
pattern! {
    /// Just before a week that is not the month's: "fiscal week 3" is another rule's, but "ISO
    /// week 3" opens at "week", and "3 days a week 4 hours each" names no week.
    ANOTHER_WEEK (i) =
        r"(?:\b(?:a|an|per|each|every|this|next|last|days?|hours?|project|sprint|gestation(?:al)?"
        r"|pregnancy|course|training|season)[ \t-]*"
        r"|\biso(?:[ \t-]*8601)?[ \t-]+)\Z"
}
pattern! {
    /// Just after one that is counted from something else: "week 5 of employment", "week 4 after
    /// delivery".
    OF_ANOTHER (i) = r"[ \t]+(?:of|after|before|post|since)\b"
}
pattern! {
    /// Between two weeks of one month: a few words that join them, whatever they are -- "to",
    /// "as well as", "instead of" -- or any at all where the next opens an item of the line, "week
    /// 1 - kickoff with everybody, week 2 - build". REGRESSION: only "to", "and" and a few were
    /// taken, and "March 2027, week 1 through week 3" ran to week 3 of 2028.
    JOINS_WEEKS (i) = r"[^.!?\n]{{1,20}}|[^\n]*(?:[^\w\s]|\b(?:and|or|then|to))[ \t]*"
}
pattern! {
    /// How near a week is to the "week 3, March 2027" it is listed with.
    JUST_BEFORE (i) = r"(?:[^.:\n]|\bvs\.){{1,20}}"
}
pattern! { QUOTED_YEAR_GAP = r"[ \t]*(?:,[ \t]*)?'$" }
pattern! { THEN_ITS_YEAR = r"[\s,(]*$" }
pattern! {
    /// A line that ends with its month, "March 2027:", "## Plan for March 2027".
    /// Never two runs of blanks side by side: each way of sharing them out would be tried.
    ENDS_THE_LINE = r"[ \t]*(?:(?:\*\*|__)[ \t]*)?(?::[ \t]*)?(?:(?:\*\*|__)[ \t]*)?\r?\n"
}
pattern! {
    /// The start of an item listed below it: "- ", "* ", "1. ", or a week at the start of a line.
    ITEM (i) = r"[ \t]*(?:(?:[-*+\u2022\u2013\u2014]|\d{{1,2}}[.)])[ \t]+|(?=(?:week|wk)s?\b))"
}
pattern! { WEEK_THEN_A_WORD (i) = r"[ \t]*(?:week|wk)s?\s*\d{{1,2}}[ \t]+\w" }
pattern! { A_WEEK_NEXT (i) = r"\s*(?:week|wk)s?\s*\d" }
pattern! { HASHES = r"[ \t]*(#*)" }
pattern! { SAYS_WEEK (i) = r"(?:week|wk)s?\s*\d|\d" }
pattern! { WORD (i) = "[a-z]+" }
pattern! {
    /// A word with a capital just before one of them, "Theresa May and June 2027": a first name,
    /// unless it is a word that opens a sentence about the months.
    A_FIRST_NAME = r"\b(?!(?:Both|Only|The|All|Either|And|Or)\b)[A-Z][a-z]+[ \t]+$"
}
pattern! { THEN_A_DAY (i) = r"[ \t]+\d{{1,2}}(?:st|nd|rd|th)?(?!\w)" }
pattern! {
    /// "Apr. 5", but not "March 2027 to April. 3 teams take part".
    DOT_THEN_A_DAY (i) = r"\.[ \t]+\d{{1,2}}(?:st|nd|rd|th)?(?!\w)"
}

/// Whether a match is a week by its number: "week 1", and each end of "week 1-2".
fn is_a_week_number(raw: &Raw) -> bool {
    matches!(raw.rule, "week_number" | "week_span")
}

fn with_week(month: &Spec, week: i64) -> Spec {
    Spec { sub_period: Some((week, 1, Grain::Week)), ..*month }
}

/// The weeks of a list under a month: "March 2027" and below it "- week 1: design", "- week 2:
/// build". With a week past five among them they are the year's, all of them. A day of that month,
/// "- 5 March", is of its year.
fn weeks_under_a_month(raws: Vec<Raw>, text: Hay) -> Vec<Raw> {
    if !text.contains('\n') {
        return raws;
    }
    let mut out = raws.clone();
    for (i, heading) in raws.iter().enumerate() {
        if !is_a_heading(heading, text)
            // "January to March 2027".
            || i > 0 && !part(&text, raws[i - 1].end, heading.start).contains('\n')
        {
            continue;
        }
        let mut below: Vec<usize> = vec![];
        let mut read = text[heading.end..].find('\n').map_or(0, |n| heading.end + n + 1);
        let level = depth(text, line_of(&text, heading.start));
        for (at, raw) in raws.iter().enumerate().skip(i + 1) {
            let line = line_of(&text, raw.start);
            let last = below.last().and_then(|k| raws[*k].spec.index);
            let goes_on = last.is_some_and(|last| raw.spec.index == Some(last + 1));
            if is_a_heading(raw, text)
                || ITEM.end_at(text, line).is_none()
                || the_list_ends(text, read, line, level, goes_on)
            {
                break;
            }
            read = read.max(line);
            if is_a_week_number(raw) && SAYS_WEEK.end_at(text, raw.start).is_some() {
                below.push(at);
            } else if raw.spec.kind == Kind::AbsDay
                && raw.spec.month == heading.spec.month
                && takes_a_year(&raw.spec)
                && heading.spec.year.is_some()
                && heading.spec.basis.is_none()
            {
                out[at].spec.year = heading.spec.year;
            }
        }
        if below.iter().any(|at| raws[*at].spec.index.unwrap_or(0) > 5) {
            continue;
        }
        for at in below {
            let raw = &raws[at];
            let Some(week) = raw.spec.index.filter(|_| !raw.spec.names_a_year()) else { continue };
            if !says_another_week(raw, text) && !then_a_year(&raws, at, &text) {
                let spec = with_week(&heading.spec, week);
                out[at] = Raw::new("month_then_weeks", spec, raw.start, raw.end);
            }
        }
    }
    out
}

/// Whether the list below a month ends between `start` and the item at `line`, both the start of a
/// line: at a paragraph of its own, "Hello team," after a blank line, or where the item itself is
/// one, "Week 2 saw growth." Not at an indented line, which goes on with the item above it, nor at
/// a heading below the month's, `level` "#" deep; nor at a paragraph where the item `goes_on` from
/// the week before it, as "Week 2: b" does.
fn the_list_ends(text: Hay, start: usize, line: usize, level: usize, goes_on: bool) -> bool {
    let mut blank = false;
    let mut pos = start;
    while pos < line {
        let end = text[pos..].find('\n').map_or(text.len(), |n| pos + n);
        let row = &text[pos..end];
        if row.chars().all(is_space) {
            blank = true;
        } else if blank
            && !row.starts_with([' ', '\t'])
            && ITEM.end_at(text, pos).is_none()
            && !(0 < level && level < depth(text, pos))
            && (!goes_on || depth(text, pos) > 0)
        {
            return true;
        } else {
            blank = false;
        }
        pos = end + 1;
    }
    blank && !goes_on && is_a_sentence(text, line)
}

/// Whether the week at `line` opens a sentence, "Week 2 saw growth.", and not an item: "Week 2
/// build", or "Week 1 is for design." with "Week 2 is for build." below it. The sentence may run
/// over several lines.
fn is_a_sentence(text: Hay, line: usize) -> bool {
    if WEEK_THEN_A_WORD.end_at(text, line).is_none() {
        return false;
    }
    let mut last = "";
    let mut pos = line;
    while pos < text.len() {
        let end = text[pos..].find('\n').map_or(text.len(), |n| pos + n);
        let row = strip(&text[pos..end]);
        if pos > line && (row.is_empty() || ITEM.end_at(text, pos).is_some()) {
            break;
        }
        last = row;
        pos = end + 1;
    }
    let next = pos <= text.len() && A_WEEK_NEXT.end_at(text, pos).is_some();
    last.ends_with(['.', '!', '?']) && !next
}

fn depth(text: Hay, line: usize) -> usize {
    let line = &text[line..];
    let marks = line.trim_start_matches([' ', '\t']);
    marks.len() - marks.trim_start_matches('#').len()
}

/// A whole month at the end of its line.
fn is_a_heading(raw: &Raw, text: Hay) -> bool {
    let spec = raw.spec;
    if spec.kind != Kind::AbsMonth || ENDS_THE_LINE.end_at(text, raw.end).is_none() {
        return false;
    }
    let Spec { year, month, basis, year_offset, confidence, .. } = spec;
    spec == Spec { year, month, basis, year_offset, confidence, ..Spec::new(Kind::AbsMonth) }
}

/// What the text around "March 2027, week 2" says of it.
///
/// After "January to", March ends a span and the week stands alone: "January to March 2027, week 2"
/// is not a span to the middle of March. And a later week on the same line is that month's too:
/// "March 2027: week 1 - design, week 2 - build".
pub fn weeks_beside_months(raws: Vec<Raw>, text: Hay, cfg: &Config) -> Vec<Raw> {
    if !raws.iter().any(|raw| matches!(raw.rule, "month_then_weeks" | "weeks_then_month")) {
        return weeks_under_a_month(raws, text);
    }
    let mut out: Vec<Raw> = Vec::with_capacity(raws.len());
    let mut month: Option<Spec> = None;
    let mut i = 0;
    while i < raws.len() {
        let mut raw = raws[i];
        let at = i;
        i += 1;
        let gap = out.last().map_or("", |last| part(&text, last.end, raw.start));
        if raw.rule == "month_then_weeks" {
            if ends_a_span(&out, gap, &text) || is_a_verb(&raw, text) {
                // With the rest of a list, "March, weeks 2 and 3": each begins with a number.
                let more = |next: &&Raw| {
                    next.rule == raw.rule && MORE_WEEKS.end_at(text, next.start).is_some()
                };
                i += raws[i..].iter().take_while(more).count();
                month = None;
                out.extend(month_and_weeks(raw.start, raws[i - 1].end, text, cfg));
                continue;
            }
            if let Some(year) = out.last().copied() {
                let led = is_a_year(&year.spec) && BLANKS.starts(gap);
                if raw.spec.year.is_none() && led {
                    // "2027 March: week 1", whose year is joined to it only later.
                    out.pop();
                    let basis = raw.spec.basis.or(year.spec.basis);
                    raw.spec = Spec { year: year.spec.year, basis, ..raw.spec };
                    raw.start = year.start;
                }
            }
            if raw.spec.year.is_none() {
                let dated = raws.get(i).and_then(|next| with_the_year_after(&raw, next, &text));
                if let Some(dated) = dated {
                    raw = dated;
                    i += 1;
                }
            }
            month = Some(raw.spec);
        } else if let Some(week) = month
            .filter(|_| JOINS_WEEKS.is_all(gap) && !then_a_year(&raws, at, &text))
            .and_then(|month| in_the_month(&raw, &month, text))
        {
            out.push(week);
            continue;
        } else if raw.rule == "weeks_then_month" {
            // "week 1 vs week 3, March 2027": the one before is that month's too.
            month = Some(raw.spec);
            let mut start = raw.start;
            for near in out.iter_mut().rev() {
                let listed = is_just_before(text, near.end, start);
                let week = listed.then(|| in_the_month(near, &raw.spec, text)).flatten();
                let Some(week) = week else { break };
                (*near, start) = (week, week.start);
            }
        } else {
            month = None;
        }
        out.push(raw);
    }
    let out = out.into_iter().map(|raw| with_whole_brackets(raw, &text)).collect();
    weeks_under_a_month(out, text)
}

/// Whether what stands between a week and the next one is short, and no sentence ends in it.
fn is_just_before(text: Hay, from: usize, to: usize) -> bool {
    if from >= to {
        return false;
    }
    // The pattern does not see what stands before `from`, so it would take "vs." for a word of its
    // own in "week 1vs. week 3".
    let gap = text.part(from, to);
    let cut = text[..from].ends_with(crate::pattern::is_word)
        && gap.get(..3).is_some_and(|w| w.eq_ignore_ascii_case("vs."));
    !cut && JUST_BEFORE.is_all(gap)
}

/// The first and the last of "March 2027 (weeks 1 and 3)" without the bracket each has one half of,
/// so that what is written in their place leaves the brackets whole.
fn with_whole_brackets(raw: Raw, text: &str) -> Raw {
    if raw.rule != "month_then_weeks" {
        return raw;
    }
    let said = &text[raw.start..raw.end];
    match (said.find('('), said.find(')')) {
        (Some(open), None) => {
            let inside = &text[raw.start + open + 1..];
            let start = text.len() - inside.trim_start_matches(is_space).len();
            Raw { start, ..raw }
        }
        (None, Some(close)) => {
            let end = raw.start + said[..close].trim_end_matches(is_space).len();
            Raw { end, ..raw }
        }
        _ => raw,
    }
}

/// "week 3" as that month's week, or None where it says it is another.
fn in_the_month(raw: &Raw, month: &Spec, text: Hay) -> Option<Raw> {
    if raw.rule != "week_number" || says_another_week(raw, text) {
        return None;
    }
    let week = A_PLAIN_WEEK.whole(text.part(raw.start, raw.end))?;
    let spec = with_week(month, week.get(1)?.parse().ok()?);
    Some(Raw::new("month_then_weeks", spec, raw.start, raw.start + week.span(1)?.1))
}

fn says_another_week(raw: &Raw, text: Hay) -> bool {
    ANOTHER_WEEK.is_in(before(&text, raw.start, 16))
        || THEN_ISO.end_at(text, raw.end).is_some()
        || OF_ANOTHER.end_at(text, raw.end).is_some()
}

/// "March week 2 last year" and "March week 2 '27", as "week 2 of March last year" is; None where
/// what comes next is not its year.
fn with_the_year_after(raw: &Raw, then: &Raw, text: &str) -> Option<Raw> {
    let gap = part(text, raw.end, then.start);
    let spec = if then.rule == "quoted_year" && QUOTED_YEAR_GAP.is_all(gap) {
        Spec { year: then.spec.year, ..raw.spec }
    } else {
        in_a_year(raw.spec, year_from_now(&then.spec).filter(|_| BLANKS.starts(gap))?)
    };
    Some(Raw::new(raw.rule, spec, raw.start, then.end))
}

/// Months that are ordinary words in small letters.
const ALSO_WORDS: [&str; 6] = ["march", "may", "mar", "sun", "sat", "dec"];
/// Months that are also names.
const ALSO_NAMES: [&str; 5] = ["april", "may", "june", "august", "jan"];

/// The "may" of "You may week 1 only", and the "march" of "They march week 2": in small letters,
/// with no year, and nothing before to say that a date comes next.
fn is_a_verb(raw: &Raw, text: Hay) -> bool {
    let Some(word) = WORD.at(text, raw.start) else { return false };
    let before = before(&text, raw.start, 32);
    ALSO_WORDS.contains(&word.whole())
        && raw.spec.year.is_none()
        && !opens_a_line(before, raw.start)
        && !CUE.is_in(before)
}

/// Whether the week has a year of its own after it: "week 3 last year", "wk 3 (FY26)".
fn then_a_year(raws: &[Raw], i: usize, text: &str) -> bool {
    raws.get(i + 1).is_some_and(|next| {
        THEN_ITS_YEAR.starts(part(text, raws[i].end, next.start))
            && (is_a_year(&next.spec) || year_from_now(&next.spec).is_some())
    })
}

/// Whether a span from a month or a quarter, not from a week, ends in what comes next.
fn ends_a_span(done: &[Raw], gap: &str, text: &str) -> bool {
    let Some(last) = done.last().filter(|last| last.spec.sub_period.is_none()) else {
        return false;
    };
    TO_THE_END.starts(gap) || AND_THE_END.starts(gap) && BETWEEN.is_in(before(text, last.start, 12))
}

/// The month and the weeks of "March 2027, weeks 2 and 3", each read alone.
fn month_and_weeks(start: usize, end: usize, text: Hay, cfg: &Config) -> Vec<Raw> {
    let between = THEN_WEEKS.search(text.part(0, end), start);
    let between = between.expect("the rule has a week after the month");
    let mut out = vec![];
    for (start, end) in [(start, between.start()), (between.end(), end)] {
        let alone = scan(&text[start..end], cfg, &mut Notes::dropped());
        out.extend(alone.iter().map(|r| Raw { start: start + r.start, end: start + r.end, ..*r }));
    }
    out
}

fn is_the_month_before(first: &Spec, second: &Spec) -> bool {
    let next = first.month.map(|month| month % 12 + 1);
    second.kind == Kind::AbsMonth && next.is_some() && next == second.month
}

/// Months with no cue of their own, joined to a date that has its year written: the January of "The
/// year ran January to December 2025." They are added to those `kept`, and `dates` says which are
/// dates at all.
///
/// In a list a month that is a name too must be the one before the next: "April and May 2027 were
/// good", but not "We met April and March 2027 was cold".
pub fn months_with_a_year_beside(
    raws: &[Raw],
    links: &[Option<Link>],
    text: Hay,
    cfg: &Config,
    kept: &mut [bool],
    dates: &[bool],
) {
    if kept.iter().all(|kept| *kept) {
        return;
    }
    let dated = |(raw, kept): (&Raw, &bool)| *kept && !is_weak(raw.rule) && raw.spec.year.is_some();
    let mut found: Vec<bool> = raws.iter().zip(&*kept).map(dated).collect();
    let back = (0..links.len()).rev().map(|k| (k + 1, k, k));
    for (near, far, link) in back.chain((0..links.len()).map(|k| (k, k + 1, k))) {
        if kept[far] || !found[near] || !dates[far] || raws[far].rule != "month" {
            continue;
        }
        let Some(link) = links[link] else { continue };
        found[far] = found[far] || goes_with_a_year(&raws[far], &raws[near], link, text, cfg);
    }
    for (kept, found) in kept.iter_mut().zip(found) {
        *kept |= found;
    }
}

fn goes_with_a_year(raw: &Raw, near: &Raw, link: Link, text: Hay, cfg: &Config) -> bool {
    let word = text[raw.start..raw.end].to_lowercase();
    let word = word.trim_end_matches('.');
    // The March of "March vs March 2024" is this year's, a guess strict mode leaves.
    if cfg.strictness == Strictness::Strict && link != Link::Range && raw.spec.year.is_none() {
        return false;
    }
    if matches!(link, Link::List | Link::And)
        && ALSO_NAMES.contains(&word)
        && (!is_the_month_before(&raw.spec, &near.spec)
            || A_FIRST_NAME.is_in(before(&text, raw.start, 24)))
    {
        return false;
    }
    // "- May 5: lunch" below "March 2027" is a day, though not one that is read.
    let then_a_day = THEN_A_DAY.end_at(text, raw.end).is_some()
        || !is_a_full_month(word) && DOT_THEN_A_DAY.end_at(text, raw.end).is_some();
    let is_a_word = ALSO_WORDS.contains(&word) && !opens_with_a_capital(&text[raw.start..]);
    !then_a_day && !is_a_word && !looks_like_a_person(&text, raw.start, raw.end)
}
