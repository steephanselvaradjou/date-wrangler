//! Finding dates in text.
//!
//! ```text
//! prefilter -> normalise -> scan -> link -> merge ranges -> modifiers -> resolve
//! ```
//!
//! Ranges are assembled after scanning rather than during it, by looking at the gap between two
//! matches. That keeps the patterns small, makes a new connector a one-line addition, and lets an
//! explicit year on one endpoint reach the other before either is resolved.

use std::collections::{BTreeMap, BTreeSet};

use crate::beside::{months_with_a_year_beside, weeks_beside_months};
use crate::config::Config;
use crate::connectors::{is_weak, looks_like_a_person, Diagnostic, Notes, Raw};
use crate::date::Date;
use crate::linking::{
    demote_lists, iso_weeks_together, link_kinds, month_years_at_the_end, propagate_year, Link,
};
use crate::modifiers::{apply_modifier, Free};
use crate::normalize::normalize;
use crate::pattern::Hay;
use crate::pipeline::{
    anchors, diagnostics_to_original, flag_unread_qualifiers, is_same_period, number_groups,
    periods_moved_back, short_years_back, take_article, to_dates_with_an_end, Asked,
};
use crate::prefilter::might_hold_a_date;
use crate::qualifiers::{
    counts_from_something_unread, is_a_part_number, is_someones_age, years_from_what_is_beside,
};
use crate::scanning::{join_one_date, ordinal_lists, passes_strictness, scan};
use crate::text::{ends_with_any, quoted, strip};
use crate::types::{DateMatch, JoinedBy};

/// Every date expression in `text`, with its days as they are when asked on `today`.
pub fn parse(text: &str, today: Date, cfg: &Config) -> Vec<DateMatch> {
    read(text, today, cfg, &mut Notes::dropped())
}

/// The first date expression in `text`.
pub fn parse_one(text: &str, today: Date, cfg: &Config) -> Option<DateMatch> {
    parse(text, today, cfg).into_iter().next()
}

/// [`parse`], with the fragments beside it that looked like dates but would not resolve. That is
/// what tells "nothing there" from "could not read it".
pub fn diagnose(text: &str, today: Date, cfg: &Config) -> (Vec<DateMatch>, Vec<Diagnostic>) {
    let mut notes = Notes::kept();
    let found = read(text, today, cfg, &mut notes);
    (found, notes.all())
}

fn read(text: &str, today: Date, cfg: &Config, notes: &mut Notes) -> Vec<DateMatch> {
    if !might_hold_a_date(text) {
        return vec![];
    }
    let norm = normalize(text);
    let body = Hay::from(&norm.text);
    let asked = Asked { day: today, cfg, body, norm: &norm };
    let (mut found, groups) = asked.matches(notes);
    diagnostics_to_original(notes, &norm);
    flag_unread_qualifiers(&mut found, text, notes);
    take_article(&mut found, text);
    number_groups(&mut found, &groups);
    found
}

/// The fragments of a text, and what is known of each.
struct Linked {
    raws: Vec<Raw>,
    /// Between each and the next.
    links: Vec<Option<Link>>,
    /// The day that a relative one counts from, where that is not today.
    anchors: BTreeMap<usize, Date>,
    /// Whether it is a date at all.
    dates: Vec<bool>,
}

/// The run of fragments that each match is of, and how it is joined to the one before it.
type Groups = Vec<(usize, Option<JoinedBy>)>;

impl Asked<'_> {
    fn matches(&self, notes: &mut Notes) -> (Vec<DateMatch>, Groups) {
        let Linked { raws, links, anchors, dates } = self.linked(notes);
        let runs = runs_of(&links, raws.len());
        let kept = self.kept(&raws, &links, &dates, &runs);
        let mut matches = vec![];
        let mut groups: Groups = vec![];
        let mut started = BTreeSet::new(); // runs that have a match already
        let mut floor = 0; // where the previous match ended, so modifiers cannot reach over it
        let last_of_span = ends_of_spans(&links, &kept);
        let mut suspect = None;
        let mut i = 0;
        while i < raws.len() {
            if !kept[i] {
                if !dates[i] {
                    // "3 weeks after last month": the "after" is the count's, not last month's.
                    floor = floor.max(raws[i].end);
                }
                i += 1;
                continue;
            }
            if raws[i].start < floor {
                i += 1; // the date before has its words
                continue;
            }
            let last = last_of_span[i];
            let free = Free { from: floor, to: self.words_from(&raws, &kept, &last_of_span, last) };
            let mut done = i;
            let mut found = None;
            if last > i {
                found = self.merge(&raws[i..=last], free, &mut suspect, notes);
                if found.is_some() {
                    done = last;
                    floor = raws[last].end;
                }
            }
            if found.is_none() {
                let day = anchors.get(&i).copied().unwrap_or(self.day);
                let free = if last > i { Free { to: raws[i + 1].start, ..free } } else { free };
                let raw = apply_modifier(&raws[i], &self.body, free);
                found = self.single(&raw, day, notes);
                if found.is_some() {
                    floor = floor.max(raw.end);
                }
            }
            if let Some(one) = found {
                let link = if i > 0 { links[i - 1] } else { None };
                let first = started.insert(runs[i].0);
                groups.push((runs[i].0, link.filter(|_| !first).map(joined_by)));
                matches.push(one);
            }
            i = done + 1;
        }
        (matches, groups)
    }

    /// Where the words of the date after `raws[at]` begin, with those that say which side of it is
    /// meant. The end of the text if there is none.
    fn words_from(&self, raws: &[Raw], kept: &[bool], last_of_span: &[usize], at: usize) -> usize {
        // A dropped one takes no words: the "may" of "2024 and later may be". And the two weeks of "15
        // March plus 2 weeks later" are counted from the 15th.
        let later = |next: &Raw| {
            matches!(next.rule, "ago" | "business_ago")
                && ends_with_any(&self.body[next.start..next.end], &["later"])
                && matches!(
                    strip(&self.body[raws[at].end..next.start]).to_lowercase().as_str(),
                    "plus" | "+"
                )
        };
        let Some(next) = (at + 1..raws.len()).find(|next| kept[*next] && !later(&raws[*next]))
        else {
            return self.body.len();
        };
        if last_of_span[next] > next {
            return raws[next].start;
        }
        let free = Free { from: raws[at].end, to: self.body.len() };
        apply_modifier(&raws[next], &self.body, free).start
    }

    /// Every fragment, joined to those beside it, with the year that they share.
    fn linked(&self, notes: &mut Notes) -> Linked {
        let (body, cfg) = (self.body, self.cfg);
        let raws = weeks_beside_months(scan(&body, cfg, notes), body, cfg);
        let raws = join_one_date(ordinal_lists(raws, &body, cfg), body, cfg);
        let mut raws = short_years_back(raws, body);
        let mut links = link_kinds(&raws, body);
        demote_lists(&mut links);
        iso_weeks_together(&mut raws, &links);
        to_dates_with_an_end(&raws, &mut links, body, self.day, cfg);
        month_years_at_the_end(&mut raws, &links, &body, cfg);
        years_from_what_is_beside(&mut raws, &body, |raw| {
            passes_strictness(raw, body, cfg, (raw.start, raw.end))
        });
        propagate_year(&mut raws, &links, body);
        let moved_back = periods_moved_back(&mut raws, &links, &body);
        let anchors = anchors(&raws, &links, &body, self.day, cfg, &moved_back);
        let mut dates = Vec::with_capacity(raws.len());
        for (i, raw) in raws.iter().enumerate() {
            let why = why_not_a_date(raw, &body, anchors.contains_key(&i), moved_back[i]);
            dates.push(why.is_none());
            if let Some(why) = why {
                notes.add(|| {
                    let said = quoted(&body[raw.start..raw.end]);
                    Diagnostic::new(&body, raw.start, raw.end, raw.rule, format!("{said} {why}"))
                });
            }
        }
        Linked { raws, links, anchors, dates }
    }

    /// Which of the fragments are taken for dates, each judged with the run it is in.
    fn kept(
        &self,
        raws: &[Raw],
        links: &[Option<Link>],
        dates: &[bool],
        runs: &[(usize, usize)],
    ) -> Vec<bool> {
        let (body, cfg) = (self.body, self.cfg);
        let mut kept: Vec<bool> = (0..raws.len())
            .map(|i| {
                let chain = (raws[runs[i].0].start, raws[runs[i].1].end);
                dates[i] && passes_strictness(&raws[i], body, cfg, chain)
            })
            .collect();
        months_with_a_year_beside(raws, links, body, cfg, &mut kept, dates);
        // A weak date inside a span, between two dates that stand -- the March of "Q1 to March to
        // Q3" -- is no more on its own than the span is. A name stays dropped: it is not a date at
        // all.
        let standing: Vec<usize> = (0..raws.len()).filter(|&i| kept[i]).collect();
        for pair in standing.windows(2) {
            let (lo, hi) = (pair[0], pair[1]);
            let inside = |i: usize| {
                let raw = &raws[i];
                dates[i]
                    && is_weak(raw.rule)
                    && !(raw.rule == "month" && looks_like_a_person(&body, raw.start, raw.end))
            };
            let one_span = links[lo..hi].iter().all(|link| *link == Some(Link::Range));
            if one_span && (lo + 1..hi).all(inside) {
                kept[lo + 1..hi].fill(true);
            }
        }
        kept
    }
}

/// Why a fragment that was read names no date, said after its words.
fn why_not_a_date(raw: &Raw, body: &str, anchored: bool, moved_back: bool) -> Option<&'static str> {
    if is_someones_age(raw, body) {
        return Some("may be somebody's age, not a date");
    }
    if is_a_part_number(raw, body) {
        return Some("may be a part number, not a period");
    }
    if raw.rule == "unit_before" && !anchored || counts_from_something_unread(raw, body) {
        // "the year before the merger", "2 days before the launch": a date not given.
        return Some("counts from a date, and none is given beside it");
    }
    // "the same period last year" on its own: the same as which period?
    (!moved_back && is_same_period(raw))
        .then_some("is the period it is compared with, a year back, and none is given beside it")
}

/// The first and the last fragment of the run that each is in.
fn runs_of(links: &[Option<Link>], count: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::with_capacity(count);
    while out.len() < count {
        let first = out.len();
        let last = first + links[first..].iter().take_while(|link| link.is_some()).count();
        out.resize(last + 1, (first, last));
    }
    out
}

/// The last fragment of the span that could begin at each.
fn ends_of_spans(links: &[Option<Link>], kept: &[bool]) -> Vec<usize> {
    let mut ends: Vec<usize> = (0..kept.len()).collect();
    for i in (0..links.len()).rev() {
        if links[i] == Some(Link::Range) && kept[i + 1] {
            ends[i] = ends[i + 1];
        }
    }
    ends
}

fn joined_by(link: Link) -> JoinedBy {
    match link {
        Link::Range => JoinedBy::Range,
        Link::Compare => JoinedBy::Compare,
        _ => JoinedBy::List,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern::certain;

    /// What is read in `text` on 9 October 2026, a Friday, one line for each.
    fn read(text: &str) -> Vec<String> {
        let today = Date::new(2026, 10, 9).unwrap();
        let found = parse(text, today, &Config::default());
        found.iter().map(|m| format!("{}: {}", m.text, m.range)).collect()
    }

    #[test]
    fn a_span_shares_its_year() {
        assert_eq!(
            read("sales from Jan to Mar 2024"),
            ["from Jan to Mar 2024: 2024-01-01 .. 2024-03-31 (91 days)"]
        );
    }

    #[test]
    fn a_span_across_the_new_year_is_the_latest_one_begun() {
        assert_eq!(
            read("November to January"),
            ["November to January: 2025-11-01 .. 2026-01-31 (92 days)"]
        );
    }

    #[test]
    fn a_word_is_of_one_date_only() {
        for (text, dates) in [
            ("May or prior YTD", ["May", "prior YTD"]),
            ("CY2024 and prior YTD", ["CY2024", "prior YTD"]),
            ("May 2024 or later than June 2025", ["May 2024", "later than June 2025"]),
            ("March and before Friday", ["March", "before Friday"]),
            ("Q1 and prior to Q2", ["Q1", "prior to Q2"]),
            ("15 March plus 2 weeks ago", ["15 March", "2 weeks ago"]),
            ("FY25 plus 2 weeks after 1 March", ["FY25", "2 weeks after 1 March"]),
        ] {
            let today = Date::new(2026, 10, 9).unwrap();
            let (found, notes) = diagnose(text, today, &Config::default());
            assert_eq!(found.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), dates);
            assert!(notes.is_empty(), "{notes:?}");
        }
    }

    #[test]
    fn a_count_that_is_added_is_from_the_date_before() {
        assert_eq!(
            read("15 March plus 2 weeks later"),
            ["15 March plus 2 weeks: 2026-03-29 (1 day)"]
        );
        assert_eq!(read("15 March, 2 weeks later").len(), 2);
    }

    #[test]
    fn a_date_keeps_the_words_that_no_other_has() {
        for text in ["2024 and later", "Q1 2024 and prior", "15 March plus 2 weeks", "2024 onwards"]
        {
            let found = read(&format!("{text}; 5 May 2025"));
            assert_eq!(found.len(), 2);
            assert!(found[0].starts_with(&format!("{text}:")), "{found:?}");
        }
    }

    #[test]
    fn dates_in_a_list_come_back_one_by_one_in_one_group() {
        let today = Date::new(2026, 10, 9).unwrap();
        let found = parse("Q1 and Q3 2024, then 5 May 2025.", today, &Config::default());
        let joined: Vec<_> = found.iter().map(|m| (m.group, m.joined_by)).collect();
        assert_eq!(joined[..2], [(0, None), (0, Some(JoinedBy::List))]);
        assert_eq!(found[0].range.to_string(), "2024-01-01 .. 2024-03-31 (91 days)");
    }

    #[test]
    fn spans_are_places_in_the_text_that_was_given() {
        let today = Date::new(2026, 10, 9).unwrap();
        let text = "café \u{2013} Q\u{a0}3 2024 é";
        for found in parse(text, today, &Config::default()) {
            assert_eq!(found.text, text[found.span.0..found.span.1]);
        }
    }

    #[test]
    fn a_date_that_does_not_exist_is_said_and_not_guessed() {
        let today = Date::new(2026, 10, 9).unwrap();
        let (found, diags) = diagnose("due 31 April 2026", today, &Config::default());
        assert!(found.is_empty(), "{found:?}");
        assert_eq!(diags[0].text, "31 April 2026");
    }

    /// A step that looked at the rest of the text for each date in it would take minutes here.
    #[test]
    fn a_long_text_takes_no_longer_for_its_length() {
        // Code that is not optimised is some 15 times slower.
        const LONG: usize = if cfg!(debug_assertions) { 1_000 } else { 10_000 };
        let today = Date::new(2026, 10, 9).unwrap();
        // The last date but one is what stops every span that ends in the last.
        let spoiled = format!("2010 to {}2035 to 2020", "2011 to ".repeat(LONG));
        let texts = [
            "Q1, ",
            "Q1 to ",
            "Q1 to 2024 to 2023 to ",
            "2025 to 2024 to ",
            "Mar 24, ",
            "week 3\n",
            "- March 2027: week 1\n",
            "15 March and ",
            "the 3rd, ",
            "Jan-Feb, ",
            "last year vs ",
            "a week after ",
            "YTD to ",
            "2024 ",
            "May. ",
        ];
        for text in texts.map(|one| one.repeat(LONG)).iter().chain([&spoiled]) {
            let start = std::time::Instant::now();
            parse(text, today, &Config::default());
            let took = start.elapsed();
            println!("{:?} {took:?}", &text[..12]);
            assert!(took.as_secs() < 60, "{:?} took {took:?}", &text[..12]);
        }
    }

    #[test]
    fn text_without_a_date_gives_nothing() {
        assert!(read("").is_empty());
        assert!(read("nothing to see here").is_empty());
    }

    /// An engine that gives up finds nothing where there may be something, and nobody would know.
    /// Each phrase has each of its gaps made long, as in a text from a PDF, and other things beside it.
    #[test]
    fn no_text_is_too_hard_for_the_patterns() {
        const LONG: usize = 2000;
        let snapshot = include_str!("../../../python/tests/snapshots/answers.txt");
        let phrases: BTreeSet<&str> =
            snapshot.lines().filter_map(|line| line.split(" | ").nth(1)).collect();
        assert!(phrases.len() > 3800, "{}", phrases.len());
        let phrases: Vec<&str> = phrases.into_iter().collect();
        let others = ["\n", "-", ", ", "1", "a", "(", "the ", "1, ", "and "];
        let texts = |at: usize| {
            let phrase = phrases[at];
            let blank = if at % 4 == 0 { "\t" } else { " " }.repeat(LONG);
            let gaps = phrase.match_indices(' ');
            let other = others[at % others.len()];
            let other = other.repeat(LONG / other.len());
            gaps.map(|(gap, _)| format!("{}{blank}{}", &phrase[..gap], &phrase[gap..]))
                .chain([format!("{phrase}{other}"), format!("{other}{phrase}")])
                .collect::<Vec<String>>()
        };
        let today = Date::new(2026, 10, 8).unwrap();
        let hard = |part: usize| {
            let cfg = Config::default();
            let mine = (part..phrases.len()).step_by(4);
            let bad = |text: &String| certain(|| diagnose(text, today, &cfg)).is_none();
            mine.filter(|at| texts(*at).iter().any(bad)).map(|at| phrases[at]).collect()
        };
        let hard: Vec<&str> = std::thread::scope(|scope| {
            let parts: Vec<_> = (0..4)
                .map(|part| {
                    scope.spawn({
                        let hard = &hard;
                        move || -> Vec<&str> { hard(part) }
                    })
                })
                .collect();
            parts.into_iter().flat_map(|part| part.join().unwrap()).collect()
        });
        assert!(hard.is_empty(), "{} {:?}", hard.len(), &hard[..hard.len().min(40)]);
    }

    /// One date at the end of half a megabyte, and a hundred kilobytes of nothing but dates.
    #[test]
    fn no_document_is_too_long_for_the_patterns() {
        let prose = "The committee met and the results were as good as they had hoped for. ";
        let last = format!("{}in March 2024", prose.repeat(7000));
        let snapshot = include_str!("../../../python/tests/snapshots/answers.txt");
        let phrases = snapshot.lines().filter_map(|line| line.split(" | ").nth(1));
        let dates = phrases.collect::<Vec<&str>>().join(" and then we saw, in ");
        let found = certain(|| read(&last)).expect("a long document is read to its end");
        assert_eq!(found, ["March 2024: 2024-03-01 .. 2024-03-31 (31 days)"]);
        assert!(certain(|| read(&dates)).is_some_and(|found| found.len() > 4000));
    }

    #[test]
    fn a_long_gap_changes_no_year() {
        for gap in [1, 100, 500, 3000] {
            let found = read(&format!("second{}quarter of 2025", " ".repeat(gap)));
            assert!(found[0].ends_with(": 2025-04-01 .. 2025-06-30 (91 days)"), "{gap}: {found:?}");
        }
    }

    /// REGRESSION: "sales (before March)" was March itself.
    #[test]
    fn a_bounding_word_counts_after_any_sign() {
        let bounds = [
            ("since March", "2026-03-01 onwards"),
            ("before March", "up to 2026-02-28"),
            ("until March", "up to 2026-03-31"),
            ("after 1 April", "2026-04-02 onwards"),
            ("by 31 March", "up to 2026-03-31"),
            ("on or after 1 April", "2026-04-01 onwards"),
            ("on/after 1 April", "2026-04-01 onwards"),
            ("on/before 31 March", "up to 2026-03-31"),
            ("w.e.f. 1 April", "2026-04-01 onwards"),
            ("wef 1 April", "2026-04-01 onwards"),
            ("pre-2012", "up to 2011-12-31"),
        ];
        for (phrase, range) in bounds {
            for lead in [
                "", "(", "sales (", "[", "\"", "“", "'", "‘", "*", "`", "- ", "- -", "due:",
                "due,", "x;", "<b>",
            ] {
                let found = read(&format!("{lead}{phrase})"));
                assert_eq!(found, [format!("{phrase}: {range}")], "{lead}{phrase}");
            }
        }
    }

    #[test]
    fn a_dash_may_stand_before_since() {
        assert_eq!(read("sales—since March"), ["since March: 2026-03-01 onwards"]);
        assert_eq!(read("sales–before March"), ["before March: up to 2026-02-28"]);
    }

    /// A word with a hyphen or a stroke in it is another word.
    #[test]
    fn a_part_of_a_word_bounds_nothing() {
        for lead in [
            "stand-by",
            "follow-through",
            "before/after",
            "before-after",
            "before-and-after",
            "lay_by",
            "hereafter",
            "Goodby",
        ] {
            let found = read(&format!("the {lead} March 2024 sales"));
            assert_eq!(found, ["March 2024: 2024-03-01 .. 2024-03-31 (31 days)"], "{lead}");
        }
    }
}
