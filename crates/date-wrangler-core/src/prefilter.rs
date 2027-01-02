//! A cheap test of whether text may hold a date at all, so most text never reaches the rules, and
//! the scanner the rules are run through.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::LazyLock;

use crate::fold::digit;
use crate::openings::{Openings, AFTER_THE, OPENINGS};
use crate::pattern::{is_word, Hay};
use crate::rules::relative::DAY_WORDS;
use crate::rules::RULES;
use crate::text::is_space;
use crate::vocab::{DECADE_WORDS, FUTURE_WORDS, MONTHS, PAST_WORDS, UNIT_WORDS, WEEKDAYS};

pattern! {
    /// Dates no trigger word finds: "Y-T-D", "M.T.D.", split into words, are single letters,
    /// which would let every "don't" through; "as of now" has only "now", in every text; and
    /// "a while back" only words as common. Looked for whole instead. REGRESSION: "a while
    /// back" and "some time back" never reached the rule that says why they are not answered.
    UNTRIGGERED (i) =
        r"\b[ymqw][.-]t[.-]?d\b|\bas\s+(?:of|at)\s+now\b|\bup\s+to\s+now\b|\be\.o\.[mqyw]\b"
        r"|\bf\.y\.e\b"
        r"|\b(?:a\s+(?:little\s+)?while|some\s*time)\s+back\b"
}

/// Words that say a date may follow, besides those of `vocab.rs`.
#[rustfmt::skip]
const MORE_TRIGGERS: &[&str] = &[
    "q", "qtr", "qtrs", "h", "fy", "cy", "ytd", "mtd", "qtd", "this", "current", "present",
    "today", "yesterday", "tomorrow", "fiscal", "financial", "calendar", "since", "until", "till",
    "onwards", "ttm", "ltm", "ending", "ended", "ends",
    // "two Fridays from now"
    "mondays", "tuesdays", "wednesdays", "thursdays", "fridays", "saturdays", "sundays",
    // Phrases whose only trigger is the word itself: a bare "weekend" or "EOM" carries no digit and
    // no unit word, so without these it never reaches the scanner at all.
    "weekend", "weekends", "eom", "eoq", "eoy", "eow", "eod", "cob", "eob", "fye", "wk", "cw", "kw",
    "beginning", "start", "early", "mid", "middle", "late", "end", "close",
    // Read only to say why they are not answered: "an hour ago" has no other trigger.
    "hour", "hours", "hr", "hrs", "minute", "minutes", "min", "mins", "second", "seconds", "sec",
    "secs", "recently", "lately", "ago", "every",
    // "as on date", "till date": today, as statements are asked for.
    "date", "dated", "tonight", "wknd", "workday", "workdays", "biz", "wtd", "lytd", "pytd", "lmtd",
    "lqtd", "fytd", "cytd", "dt", "upto", "uptill",
];

/// Every rule needs a digit or one of these words, so text with neither cannot hold a date. Rejects
/// most real traffic for one cheap scan.
///
/// Splitting into words and looking each up beats one pattern of 116 ways by roughly ten times on
/// text with no date in it, which is the case that has to be cheap.
static TRIGGERS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    let numbered = [MONTHS, WEEKDAYS, DECADE_WORDS, DAY_WORDS].into_iter().flatten().map(|w| w.0);
    let units = UNIT_WORDS.iter().map(|w| w.0);
    let listed = [PAST_WORDS, FUTURE_WORDS, MORE_TRIGGERS].into_iter().flatten().copied();
    numbered.chain(units).chain(listed).collect()
});

pub fn might_hold_a_date(text: &str) -> bool {
    if text.chars().any(|c| digit(c).is_some()) {
        return true;
    }
    let low = if text.is_ascii() { text.to_ascii_lowercase() } else { text.to_lowercase() };
    let mut words = low.split(|c: char| !c.is_ascii_lowercase());
    words.any(|word| TRIGGERS.contains(word)) || UNTRIGGERED.is_in(text)
}

// A character beyond ASCII, as the tables of openings know it: `\u{a0}` is a SPACE.
const DIGIT: usize = 0x80;
const SPACE: usize = 0x81;
const OTHER: usize = 0x82;
const KINDS: usize = 0x83;
const BLANKS: &str = "\t\n\x0b\x0c\r\x1c\x1d\x1e\x1f ";

fn kind_of(c: char) -> usize {
    match c {
        _ if c.is_ascii() => c as usize,
        _ if digit(c).is_some() => DIGIT,
        _ if is_space(c) => SPACE,
        _ => OTHER,
    }
}

/// Which rules to try, by their place in `RULES`, where a word opens with two characters of these
/// kinds; the last column is for a word of one character that ends the text.
struct Tries {
    lists: Vec<Box<[u8]>>,
    by_opening: Vec<u16>,
}

const COLUMNS: usize = KINDS + 1;

impl Tries {
    /// Each list in the order of `RULES`, so of two rules matching at one place the earlier wins, as
    /// in one alternation over them all.
    fn new(table: Openings) -> Tries {
        let mut lists = vec![Vec::new(); KINDS * COLUMNS];
        for (k, rule) in RULES.iter().enumerate() {
            let openings = table.iter().find(|row| row.0 == rule.name).map_or(&[][..], |row| row.1);
            for (firsts, seconds) in openings {
                for first in kinds_in(firsts) {
                    // With none, a match may end there, so whatever follows.
                    let seconds = kinds_in(seconds);
                    let any = if seconds.is_empty() { 0..COLUMNS } else { 0..0 };
                    for second in any.chain(seconds) {
                        let list: &mut Vec<u8> = &mut lists[first * COLUMNS + second];
                        if list.last() != Some(&(k as u8)) {
                            list.push(k as u8);
                        }
                    }
                }
            }
        }
        let mut kept: Vec<Box<[u8]>> = Vec::new();
        let mut place = |list: Vec<u8>| {
            let list = list.into_boxed_slice();
            let known = kept.iter().position(|l| *l == list);
            known.unwrap_or_else(|| {
                kept.push(list);
                kept.len() - 1
            }) as u16
        };
        let by_opening = lists.into_iter().map(&mut place).collect();
        Tries { lists: kept, by_opening }
    }

    fn at(&self, opening: &str) -> &[u8] {
        let mut kinds = opening.chars().map(kind_of);
        let Some(first) = kinds.next() else { return &[] };
        let list = self.by_opening[first * COLUMNS + kinds.next().unwrap_or(KINDS)];
        &self.lists[usize::from(list)]
    }
}

fn kinds_in(listed: &str) -> Vec<usize> {
    let kinds = |c: char| match c {
        ' ' => BLANKS.bytes().map(usize::from).collect(),
        _ => vec![c as usize],
    };
    listed.chars().flat_map(kinds).collect()
}

/// The rules to try at a word, and at one after "the ": 45 can open with "th", and 8 with "the la".
static AT_A_WORD: LazyLock<Tries> = LazyLock::new(|| Tries::new(OPENINGS));
static PAST_THE: LazyLock<Tries> = LazyLock::new(|| Tries::new(AFTER_THE));

/// Where a rule matches next. None for the rule is a hop: nothing matches before the place where
/// the token reader's next date opens.
pub struct Next {
    pub start: usize,
    pub end: usize,
    pub rule: Option<usize>,
}

/// A text as the rules, written in small letters, are matched against it.
pub struct Lowered<'t> {
    low: Cow<'t, str>,
    /// Where a letter became one of fewer bytes, and how many fewer: the Turkish i's, the long s and
    /// the Kelvin sign match an ASCII letter without regard to case.
    shorter: Vec<(usize, usize)>,
}

impl<'t> Lowered<'t> {
    pub fn new(text: &'t str) -> Lowered<'t> {
        let small = |c: char| match c {
            '\u{130}' | '\u{131}' => 'i',
            '\u{17f}' => 's',
            '\u{212a}' => 'k',
            c => c.to_ascii_lowercase(),
        };
        if text.chars().all(|c| small(c) == c) {
            return Lowered { low: Cow::Borrowed(text), shorter: vec![] };
        }
        let mut low = String::with_capacity(text.len());
        let mut shorter = vec![];
        for c in text.chars() {
            low.push(small(c));
            if small(c).len_utf8() < c.len_utf8() {
                shorter.push((low.len(), c.len_utf8() - small(c).len_utf8()));
            }
        }
        Lowered { low: Cow::Owned(low), shorter }
    }

    /// The place in the text of `at` here.
    fn there(&self, at: usize) -> usize {
        at + self.shorter.iter().take_while(|s| s.0 <= at).map(|s| s.1).sum::<usize>()
    }

    /// The place here of `at` in the text.
    fn here(&self, at: usize) -> usize {
        let before = |fewer: usize, s: &(usize, usize)| {
            if s.0 + fewer + s.1 <= at {
                fewer + s.1
            } else {
                fewer
            }
        };
        at - self.shorter.iter().fold(0, before)
    }

    /// The first rule that matches at or after `pos`, or a hop to `stop`, where the token reader's
    /// next date opens, for that date comes first.
    ///
    /// Only the rules that can open the way a word does are tried there. One alternation over every
    /// rule tried each at every word, and most words open none.
    pub fn next_rule(&self, pos: usize, stop: Option<usize>) -> Option<Next> {
        let hop = stop.map(|at| Next { start: at, end: at, rule: None });
        let stop = stop.map_or(usize::MAX, |at| self.here(at));
        let hay = Hay::from(&*self.low);
        let from = self.here(pos);
        let mut after_word = self.low[..from].chars().next_back().is_some_and(is_word);
        for (i, c) in self.low[from..].char_indices() {
            let in_word = is_word(c);
            // Every rule begins at a word boundary: where a word starts, or where one ends if an
            // apostrophe follows, "FY'24"; beyond ASCII, wherever a word starts or ends.
            let opens = in_word != after_word && (in_word || c == '\'' || !c.is_ascii());
            after_word = in_word;
            if !opens {
                continue;
            }
            let at = from + i;
            if at > stop {
                return hop;
            }
            let rest = &self.low[at..];
            let past_the = rest.strip_prefix("the ").filter(|r| !r.starts_with(is_space));
            let tries = match past_the {
                Some(rest) => PAST_THE.at(rest),
                None => AT_A_WORD.at(rest),
            };
            for &k in tries {
                let Some((pattern, _)) = &RULES[usize::from(k)].read else { continue };
                if let Some(end) = pattern.end_at(hay, at) {
                    let (start, end) = (self.there(at), self.there(end));
                    return Some(Next { start, end, rule: Some(usize::from(k)) });
                }
            }
        }
        hop
    }
}
