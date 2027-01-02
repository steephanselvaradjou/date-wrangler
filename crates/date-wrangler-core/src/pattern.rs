//! The patterns, which are written for Python's `re`, on Rust's engines.
//!
//! Most of them look around ("not after a letter"), which `regex-automata` cannot do and
//! `fancy-regex` can, more slowly. So each such pattern gets a hint: the same pattern without
//! what makes it slow, which matches wherever the pattern does, and more often. Where the hint
//! finds nothing, the pattern cannot either.

use std::borrow::Cow;
use std::cell::Cell;
use std::ops::Deref;
use std::panic::{RefUnwindSafe, UnwindSafe};
use std::sync::{Arc, OnceLock};

use fancy_regex::RegexInput;
use regex_automata::hybrid::dfa::{Cache, DFA};
use regex_automata::nfa::thompson::{self, WhichCaptures};
use regex_automata::util::{captures, pool::Pool, prefilter::Prefilter, syntax};
use regex_automata::{meta, Anchored, Input, MatchKind};
use regex_syntax::hir::Hir;

use crate::needs::Needs;
use crate::tree::{tree, whole, For};

/// How many steps a search may take before `fancy-regex` gives up. It would then find nothing where
/// there may be something, as at the end of a long document, and nobody would know: so it never does.
/// The tests have a limit, which shows a pattern that takes too many. One that cannot be lifted is
/// that of its stack: a phrase with over a million blanks in it may be read in part.
const STEPS: usize = if cfg!(test) { 10_000_000 } else { usize::MAX };

thread_local! {
    /// Whether an engine has given up since `certain` began.
    static GAVE_UP: Cell<bool> = const { Cell::new(false) };
}

/// What `work` answers. None if an engine gave up meanwhile.
#[cfg(test)]
pub fn certain<T>(work: impl FnOnce() -> T) -> Option<T> {
    GAVE_UP.set(false);
    let answer = work();
    (!GAVE_UP.get()).then_some(answer)
}

fn known<T: Default>(found: Result<T, fancy_regex::Error>) -> T {
    found.unwrap_or_else(|_| {
        GAVE_UP.set(true);
        T::default()
    })
}

#[derive(Clone, Copy, PartialEq)]
pub enum How {
    /// Anywhere: Python's `search`, `sub` and `finditer`.
    Search,
    /// From one place on: `match`.
    Here,
    /// The whole text: `fullmatch`.
    Whole,
}

/// Which characters a text has that are part of a word, not counting those of ASCII. A pattern
/// that only has to know the Latin ones is a hundred times smaller, and much faster to set up.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub enum Words {
    /// None, and nothing else that is not ASCII either.
    Plain,
    /// None, but there are dashes, quotation marks, spaces or other signs.
    Ascii,
    Latin,
    /// Letters of other scripts, which Python and Rust agree on, and rare spaces.
    Letters,
    /// Accents on their own, raised digits and others that they do not agree on.
    Any,
    /// The Turkish `ı` and `İ`, which Python takes for an `i` where capitals do not count, and the
    /// two others that are an `s` and a `k` then.
    Dotted,
}

impl Words {
    const KINDS: usize = Words::Dotted as usize + 1;

    fn of(text: &str) -> Words {
        if text.is_ascii() {
            return Words::Plain;
        }
        let mut words = Words::Ascii;
        if text.contains(['ı', 'İ', 'ſ', '\u{212a}']) {
            return Words::Dotted;
        }
        for c in text.chars().filter(|c| !c.is_ascii()) {
            match c {
                'ª' | 'µ' | 'º' | 'À'..='Ö' | 'Ø'..='ö' | 'ø'..='\u{24f}' => {
                    if words == Words::Ascii {
                        words = Words::Latin;
                    }
                }
                // Greek, Cyrillic, Vietnamese, Japanese, Chinese and Korean.
                '\u{250}'..='\u{2af}'
                | '\u{391}'..='\u{3a1}'
                | '\u{3a3}'..='\u{3f5}'
                | '\u{400}'..='\u{481}'
                | '\u{48a}'..='\u{52f}'
                | '\u{1e00}'..='\u{1eff}'
                | '\u{3041}'..='\u{3096}'
                | '\u{30a1}'..='\u{30fa}'
                | '\u{30fc}'..='\u{30fe}'
                | '\u{4e00}'..='\u{9fff}'
                | '\u{ac00}'..='\u{d7a3}'
                // Rare spaces.
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{205f}'
                | '\u{3000}' => words = Words::Letters,
                '²' | '³' | '¹' | '¼'..='¾' => return Words::Any,
                // Joiners, underscores and raised digits.
                '\u{200c}' | '\u{200d}' | '‿' | '⁀' | '⁔' => return Words::Any,
                '\u{80}'..='\u{ff}'
                | '\u{2000}'..='\u{206f}'
                | '\u{20a0}'..='\u{20cf}'
                | '\u{2190}'..='\u{23ff}'
                | '\u{3000}'..='\u{3003}'
                | '\u{3008}'..='\u{3020}'
                | '\u{ff01}'..='\u{ff0f}' => {}
                _ => return Words::Any,
            }
        }
        words
    }

    /// The kind of a text of this character.
    pub fn one(c: char) -> Words {
        Words::of(c.encode_utf8(&mut [0; 4]))
    }

    /// Whether a character that is not one of ASCII is part of a word. None if that has to be
    /// looked up.
    pub fn has(c: char) -> Option<bool> {
        match Words::one(c) {
            _ if c.is_whitespace() => Some(false),
            Words::Plain | Words::Ascii => Some(false),
            Words::Latin | Words::Letters | Words::Dotted => Some(true),
            Words::Any => None,
        }
    }
}

pattern! { WORD = r"\w" }

/// Whether `c` can be part of a word: a letter, a digit or `_`.
pub fn is_word(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphanumeric() || c == '_';
    }
    Words::has(c).unwrap_or_else(|| WORD.is_in(&*c.encode_utf8(&mut [0; 4])))
}

/// A text to search, which has been looked at once.
#[derive(Clone, Copy)]
pub struct Hay<'t> {
    text: &'t str,
    words: Words,
}

impl<'t> Hay<'t> {
    /// A part of it, for a pattern that is not to see the rest.
    pub fn part(&self, start: usize, end: usize) -> Hay<'t> {
        Hay { text: &self.text[start..end], words: self.words }
    }
}

impl<'t> From<&'t str> for Hay<'t> {
    fn from(text: &'t str) -> Hay<'t> {
        Hay { text, words: Words::of(text) }
    }
}

impl<'t> From<&'t String> for Hay<'t> {
    fn from(text: &'t String) -> Hay<'t> {
        text.as_str().into()
    }
}

impl<'t> From<&'t Cow<'_, str>> for Hay<'t> {
    fn from(text: &'t Cow<str>) -> Hay<'t> {
        (**text).into()
    }
}

impl Deref for Hay<'_> {
    type Target = str;

    fn deref(&self) -> &str {
        self.text
    }
}

const AROUND: [&str; 4] = ["(?=", "(?!", "(?<=", "(?<!"];

enum Engine {
    Plain(meta::Regex),
    LooksAround(Box<fancy_regex::Regex>),
}

/// A pattern as Python writes it, put together and compiled when it is first used.
pub struct Pattern {
    make: fn() -> String,
    flags: &'static str,
    source: OnceLock<Source>,
    needs: OnceLock<Option<Needs>>,
    /// One for each kind of `Words`, and then one each for a text that ends in a line break: `$`
    /// also matches before that one. And the same again for matches of the whole text.
    engines: [OnceLock<Engine>; 4 * Words::KINDS],
    /// For a search, a match from one place, and one of the whole text, and the same for a text of
    /// ASCII alone.
    hints: [OnceLock<Option<Quick>>; 6],
}

struct Source {
    text: String,
    looks_around: bool,
    has_end: bool,
}

/// Where a pattern matched, with its groups.
pub enum Groups<'t> {
    Plain(&'t str, captures::Captures),
    LooksAround(fancy_regex::Captures<'t, str>),
}

impl<'t> Groups<'t> {
    pub fn span(&self, group: usize) -> Option<(usize, usize)> {
        match self {
            Groups::Plain(_, found) => found.get_group(group).map(|s| (s.start, s.end)),
            Groups::LooksAround(found) => found.get(group).map(|m| (m.start(), m.end())),
        }
    }

    pub fn get(&self, group: usize) -> Option<&'t str> {
        match self {
            Groups::Plain(text, found) => found.get_group(group).map(|s| &text[s.start..s.end]),
            Groups::LooksAround(found) => found.get(group).map(|m| m.as_str()),
        }
    }

    pub fn name(&self, name: &str) -> Option<&'t str> {
        match self {
            Groups::Plain(text, found) => {
                found.get_group_by_name(name).map(|s| &text[s.start..s.end])
            }
            Groups::LooksAround(found) => found.name(name).map(|m| m.as_str()),
        }
    }

    pub fn name_span(&self, name: &str) -> Option<(usize, usize)> {
        match self {
            Groups::Plain(_, found) => found.get_group_by_name(name).map(|s| (s.start, s.end)),
            Groups::LooksAround(found) => found.name(name).map(|m| (m.start(), m.end())),
        }
    }

    pub fn start(&self) -> usize {
        self.span(0).map_or(0, |s| s.0)
    }

    pub fn end(&self) -> usize {
        self.span(0).map_or(0, |s| s.1)
    }

    pub fn whole(&self) -> &'t str {
        self.get(0).unwrap_or("")
    }

    /// The first of the named groups that took part in the match.
    pub fn first(&self, names: &[&str]) -> Option<&'t str> {
        names.iter().find_map(|name| self.name(name))
    }
}

impl Pattern {
    pub const fn new(make: fn() -> String, flags: &'static str) -> Pattern {
        let engines = [const { OnceLock::new() }; 4 * Words::KINDS];
        let hints = [const { OnceLock::new() }; 6];
        Pattern { make, flags, source: OnceLock::new(), needs: OnceLock::new(), engines, hints }
    }

    fn source(&self) -> &Source {
        self.source.get_or_init(|| {
            let mut text = (self.make)();
            if !self.flags.is_empty() {
                text = format!("(?{}){text}", self.flags);
            }
            let looks_around = AROUND.iter().any(|a| text.contains(a));
            let has_end = text.contains('$');
            Source { text, looks_around, has_end }
        })
    }

    /// The pattern without its flags, to compare it with the Python one.
    #[cfg(test)]
    pub fn written(&self) -> (String, &'static str) {
        ((self.make)(), self.flags)
    }

    /// Where its engine for such a text is.
    fn engine_place(&self, hay: Hay, how: How) -> usize {
        let ends = self.source().has_end && hay.text.ends_with('\n');
        let kind = usize::from(ends) + if how == How::Whole { 2 } else { 0 };
        hay.words as usize + kind * Words::KINDS
    }

    fn engine(&self, hay: Hay, how: How) -> &Engine {
        let source = self.source();
        let ends = source.has_end && hay.text.ends_with('\n');
        let place = self.engine_place(hay, how);
        self.engines[place].get_or_init(|| compile(source, how, hay.words, ends))
    }

    /// Whether a quick look says that there is no match.
    fn surely_not(&self, hay: Hay, at: usize, how: How) -> bool {
        // What the hint takes in may begin before `at`, so a search from there on has none.
        let hinted = (at == 0 || how != How::Search)
            && (self.source().looks_around || hay.words >= Words::Letters);
        hay.words != Words::Dotted
            && (self.lacks_what_it_needs(hay, at, how, hinted)
                || (hinted
                    && self.hint(hay, how).is_some_and(|h| !h.may_match(input(hay.text, at, how)))))
    }

    /// Whether `hay` cannot match, as far as is known without an engine. Asked only as long as the
    /// one that would tell is not set up: that one is faster then.
    fn lacks_what_it_needs(&self, hay: Hay, at: usize, how: How, hinted: bool) -> bool {
        let is_set_up = if hinted {
            self.hints[hint_place(hay, how)].get().is_some()
        } else {
            self.engines[self.engine_place(hay, how)].get().is_some()
        };
        // The tests ask every time, to have more to compare.
        if is_set_up && !cfg!(test) {
            return false;
        }
        let needs = self.needs.get_or_init(|| Needs::of(&self.source().text));
        needs.is_some_and(|needs| !needs.may_be_in(&hay.text[at..]))
    }

    fn hint(&self, hay: Hay, how: How) -> Option<&Quick> {
        let new = || hint(&self.source().text, how, hay.words == Words::Plain);
        self.hints[hint_place(hay, how)].get_or_init(new).as_ref()
    }

    /// That neither a quick look nor what is left out for a text of ASCII changes an answer: here
    /// is what the engine says that knows other texts too. All the tests go through this.
    #[cfg(test)]
    fn check(&self, hay: Hay, at: usize, how: How, found: Option<(usize, usize)>) {
        const SHORT: usize = 300; // or the tests of the time that a long text takes would fail
        if hay.text.len() > SHORT {
            return;
        }
        let hay =
            Hay { words: if hay.words == Words::Plain { Words::Ascii } else { hay.words }, ..hay };
        let slow = match self.engine(hay, how) {
            Engine::Plain(regex) => {
                regex.search(&input(hay.text, at, how)).map(|m| (m.start(), m.end()))
            }
            Engine::LooksAround(regex) => match regex.find_input(around(hay.text, at, how)) {
                Ok(found) => found.map(|m| (m.start(), m.end())),
                Err(_) => return, // it gave up
            },
        };
        assert_eq!(found, slow, "{} in {:?} from {at}", self.source().text, hay.text);
    }

    fn run<'t>(&self, hay: Hay<'t>, at: usize, how: How) -> Option<Groups<'t>> {
        let found = self.groups(hay, at, how);
        #[cfg(test)]
        self.check(hay, at, how, found.as_ref().and_then(|found| found.span(0)));
        found
    }

    fn groups<'t>(&self, hay: Hay<'t>, at: usize, how: How) -> Option<Groups<'t>> {
        if self.surely_not(hay, at, how) {
            return None;
        }
        match self.engine(hay, how) {
            Engine::Plain(regex) => {
                let mut found = regex.create_captures();
                regex.search_captures(&input(hay.text, at, how), &mut found);
                found.is_match().then_some(Groups::Plain(hay.text, found))
            }
            Engine::LooksAround(regex) => {
                known(regex.captures_input(around(hay.text, at, how))).map(Groups::LooksAround)
            }
        }
    }

    /// Like `run`, for when only the place matters.
    fn place(&self, hay: Hay, at: usize, how: How) -> Option<(usize, usize)> {
        let found = self.span(hay, at, how);
        #[cfg(test)]
        self.check(hay, at, how, found);
        found
    }

    fn span(&self, hay: Hay, at: usize, how: How) -> Option<(usize, usize)> {
        if self.surely_not(hay, at, how) {
            return None;
        }
        match self.engine(hay, how) {
            Engine::Plain(regex) => {
                regex.search(&input(hay.text, at, how)).map(|m| (m.start(), m.end()))
            }
            Engine::LooksAround(regex) => {
                known(regex.find_input(around(hay.text, at, how))).map(|m| (m.start(), m.end()))
            }
        }
    }

    /// The first match from `at` on: Python's `search`. What stands before `at` is seen by what
    /// looks behind.
    pub fn search<'t>(&self, text: impl Into<Hay<'t>>, at: usize) -> Option<Groups<'t>> {
        self.run(text.into(), at, How::Search)
    }

    /// The match that begins at `at`: `match`.
    pub fn at<'t>(&self, text: impl Into<Hay<'t>>, at: usize) -> Option<Groups<'t>> {
        self.run(text.into(), at, How::Here)
    }

    /// The match of the whole text: `fullmatch`.
    pub fn whole<'t>(&self, text: impl Into<Hay<'t>>) -> Option<Groups<'t>> {
        self.run(text.into(), 0, How::Whole)
    }

    /// Where the match at `at` ends.
    pub fn end_at<'t>(&self, text: impl Into<Hay<'t>>, at: usize) -> Option<usize> {
        self.place(text.into(), at, How::Here).map(|found| found.1)
    }

    /// Where the first match from `at` on is.
    pub fn find<'t>(&self, text: impl Into<Hay<'t>>, at: usize) -> Option<(usize, usize)> {
        self.place(text.into(), at, How::Search)
    }

    /// Whether it matches at the start.
    pub fn starts<'t>(&self, text: impl Into<Hay<'t>>) -> bool {
        self.place(text.into(), 0, How::Here).is_some()
    }

    /// Whether it matches anywhere.
    pub fn is_in<'t>(&self, text: impl Into<Hay<'t>>) -> bool {
        self.place(text.into(), 0, How::Search).is_some()
    }

    /// Whether it matches the whole text.
    pub fn is_all<'t>(&self, text: impl Into<Hay<'t>>) -> bool {
        self.place(text.into(), 0, How::Whole).is_some()
    }

    /// Every match, from left to right.
    pub fn all<'t>(&self, text: impl Into<Hay<'t>>) -> Vec<Groups<'t>> {
        let hay: Hay = text.into();
        let text = hay.text;
        let mut out = Vec::new();
        let mut at = 0;
        while at <= text.len() {
            let Some(found) = self.search(hay, at) else { break };
            let (start, end) = (found.start(), found.end());
            // None of the patterns used here is meant to match nothing.
            at = if end > start { end } else { next_char(text, end) };
            if end > start {
                out.push(found);
            }
        }
        out
    }

    /// `text` without what the pattern matches at its start.
    pub fn off<'t>(&self, text: &'t str) -> &'t str {
        &text[self.end_at(text, 0).unwrap_or(0)..]
    }

    /// `text` with every match replaced by what `new` makes of it.
    pub fn replace_with<'t>(
        &self,
        text: &'t str,
        mut new: impl FnMut(&Groups) -> String,
    ) -> Cow<'t, str> {
        let mut out = String::new();
        let mut last = 0;
        for found in self.all(text) {
            out.push_str(&text[last..found.start()]);
            out.push_str(&new(&found));
            last = found.end();
        }
        if last == 0 {
            return Cow::Borrowed(text);
        }
        out.push_str(&text[last..]);
        Cow::Owned(out)
    }
}

/// Where the hint for such a text is.
fn hint_place(hay: Hay, how: How) -> usize {
    how as usize + if hay.words == Words::Plain { 3 } else { 0 }
}

fn input(text: &str, at: usize, how: How) -> Input<'_> {
    let anchored = if how == How::Here { Anchored::Yes } else { Anchored::No };
    Input::new(text).span(at..text.len()).anchored(anchored)
}

fn around(text: &str, at: usize, how: How) -> RegexInput<'_, str> {
    RegexInput::new(text).from_pos(at).anchored(how == How::Here)
}

fn compile(source: &Source, how: How, words: Words, ends: bool) -> Engine {
    if words <= Words::Letters && !ends && !source.looks_around {
        let tree = tree(&source.text, For::Texts(words));
        let tree = tree.map(|t| if how == How::Whole { whole(t) } else { t });
        if let Some(engine) = tree.and_then(|t| build(&t).ok()) {
            return Engine::Plain(engine);
        }
    }
    compile_from_text(source, how, words, ends)
}

/// The same for any pattern and text, but slower.
fn compile_from_text(source: &Source, how: How, words: Words, ends: bool) -> Engine {
    let mut text = translated(&source.text, words, ends);
    if how == How::Whole {
        text = format!(r"\A(?:{text})\z");
    }
    let engine = if AROUND.iter().any(|a| text.contains(a)) {
        fancy_regex::RegexBuilder::new(&text)
            .backtrack_limit(STEPS)
            .build()
            .map(|regex| Engine::LooksAround(Box::new(regex)))
            .map_err(|e| e.to_string())
    } else {
        let tree = syntax::parse(&text).map_err(|e| e.to_string());
        tree.and_then(|t| build(&t)).map(Engine::Plain)
    };
    engine.unwrap_or_else(|e| panic!("the pattern {text} is wrong: {e}"))
}

pub fn next_char(text: &str, at: usize) -> usize {
    text[at..].chars().next().map_or(text.len() + 1, |c| at + c.len_utf8())
}

fn build(tree: &Hir) -> Result<meta::Regex, String> {
    // The one-pass engine is slow to set up, and texts are short.
    let config = meta::Config::new().onepass(false);
    let mut builder = meta::Builder::new();
    builder.configure(config).build_from_hir(tree).map_err(|e| e.to_string())
}

/// Tells whether a pattern matches somewhere, or may do so. It runs forwards only, and does not
/// know where: that takes a third of the time to set up.
struct Quick {
    dfa: Arc<DFA>,
    caches: Pool<Cache, Box<dyn Fn() -> Cache + Send + Sync + UnwindSafe + RefUnwindSafe>>,
}

impl Quick {
    fn new(tree: &Hir) -> Option<Quick> {
        let config = thompson::Config::new().utf8(false).which_captures(WhichCaptures::None);
        let nfa = thompson::Compiler::new().configure(config).build_from_hir(tree).ok()?;
        let first = Prefilter::from_hir_prefix(MatchKind::LeftmostFirst, tree);
        let config = DFA::config()
            .prefilter(first.filter(Prefilter::is_fast))
            .minimum_cache_clear_count(Some(3))
            .minimum_bytes_per_state(Some(10));
        let dfa = Arc::new(DFA::builder().configure(config).build_from_nfa(nfa).ok()?);
        let same = dfa.clone();
        Some(Quick { dfa, caches: Pool::new(Box::new(move || same.create_cache())) })
    }

    fn may_match(&self, input: Input) -> bool {
        let found = self.dfa.try_search_fwd(&mut self.caches.get(), &input.earliest(true));
        !matches!(found, Ok(None))
    }
}

const SPACE: &str =
    r"\t-\r\x1c-\x20\x{85}\x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}";
/// Without those that make a text one of `Words::Letters`.
const SPACES: &str = r"\t-\r\x1c-\x20\x{a0}\x{2000}-\x{200a}\x{202f}";
const LATIN: &str = r"A-Za-zªµºÀ-ÖØ-öø-\x{24f}";
const LETTERS: &str = r"\p{L}\p{Nl}\p{No}";

/// The pattern with what differs between Python and Rust written out.
///
/// - `\w` is any letter or number and "_"; Rust's has accents on their own, and no "²".
/// - `\s` has the four separators of ASCII too.
/// - `$` is at the end, or before a line break that ends the text (`ends`).
fn translated(source: &str, words: Words, ends: bool) -> String {
    if words >= Words::Letters {
        let source = if words == Words::Dotted { with_dotted(source) } else { source.into() };
        written_out(&source, words, ends, LETTERS, r"\p{Nd}")
    } else {
        let letters = if words <= Words::Ascii { "A-Za-z" } else { LATIN };
        written_out(source, words, ends, letters, "0-9")
    }
}

/// Every `i` for which capitals do not count, with the Turkish ones beside it.
fn with_dotted(source: &str) -> String {
    let mut out = String::with_capacity(source.len() * 2);
    // Whether capitals do not count, in each of the groups that are open.
    let mut open = vec![source.starts_with("(?i")];
    let mut i = 0;
    while let Some(c) = source[i..].chars().next() {
        let rest = &source[i..];
        let ignores = open.last().copied().unwrap_or(false);
        let mut step = c.len_utf8();
        match c {
            '\\' => step += rest[1..].chars().next().map_or(0, char::len_utf8),
            '[' => step = class_end(rest),
            '(' => {
                open.push(if rest.starts_with("(?i:") {
                    true
                } else {
                    !rest.starts_with("(?-i:") && ignores
                });
                if rest.starts_with("(?") {
                    // Up to the end of `(?:`, `(?i:`, `(?=`, `(?P<name>`.
                    step = match rest.find([':', '=', '!', '>', ')']) {
                        Some(end) if rest[..=end].ends_with(')') => {
                            open.pop();
                            end + 1
                        }
                        Some(end) => end + 1,
                        None => 1,
                    };
                }
            }
            ')' => {
                open.pop();
            }
            _ => {}
        }
        let part = &rest[..step];
        match c {
            'i' | 'I' if ignores => out.push_str("[iıİ]"),
            '[' if ignores
                && (part.contains(['i', 'I']) || part.contains("a-z") || part.contains("A-Z")) =>
            {
                out.push_str(&part[..step - 1]);
                out.push_str("ıİ]");
            }
            _ => out.push_str(part),
        }
        i += step;
    }
    out
}

fn written_out(source: &str, words: Words, ends: bool, letters: &str, digits: &str) -> String {
    let space = match words {
        Words::Plain => r"\t-\r\x1c-\x20",
        Words::Ascii | Words::Latin => SPACES,
        _ => SPACE,
    };
    let source = source
        .replace(r"[^\W\d_]", &format!("[{letters}]"))
        .replace(r"[^\W_]", &format!("[{letters}{digits}]"))
        .replace(r"[^\S\n]", &format!("[{}]", space.replace(r"\t-\r", r"\t\x0b-\r")))
        .replace(r"[^\S\r\n]", &format!("[{}]", space.replace(r"\t-\r", r"\t\x0b\x0c")));
    let mut out = String::with_capacity(source.len() + 64);
    let mut in_class = false;
    let mut chars = source.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let next = chars.next().unwrap_or('\\');
                let word = || format!("{letters}{digits}_");
                match (next, in_class) {
                    ('w', true) => out.push_str(&word()),
                    ('w', false) => out.push_str(&format!("[{}]", word())),
                    ('W', false) => out.push_str(&format!("[^{}]", word())),
                    ('s', true) => out.push_str(space),
                    ('s', false) => out.push_str(&format!("[{space}]")),
                    ('S', false) => out.push_str(&format!("[^{space}]")),
                    ('b', false) => out.push_str(&match words {
                        Words::Plain | Words::Ascii | Words::Latin | Words::Letters => {
                            r"\b".to_string()
                        }
                        Words::Any | Words::Dotted => {
                            let w = word();
                            format!("(?:(?<=[{w}])(?![{w}])|(?<![{w}])(?=[{w}]))")
                        }
                    }),
                    ('Z', false) => out.push_str(r"\z"),
                    ('0', _) => out.push_str(r"\x00"),
                    _ => out.extend(['\\', next]),
                }
            }
            '[' if in_class => out.push_str(r"\["),
            '$' if ends && !in_class => out.push_str(r"(?=\n?\z)"),
            _ => {
                in_class = (in_class || c == '[') && c != ']';
                out.push(c);
            }
        }
    }
    out
}

/// A quick pattern that matches wherever `source` does. None if there is no such.
fn hint(source: &str, how: How, plain: bool) -> Option<Quick> {
    let all = tree(source, For::Hint { anywhere: how == How::Search, plain })?;
    Quick::new(&if how == How::Whole { whole(all) } else { all })
}

/// How long the class is that `text` starts with, such as `[a-z]`.
fn class_end(text: &str) -> usize {
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        if c == ']' && !escaped {
            return i + 1;
        }
        escaped = c == '\\' && !escaped;
    }
    text.len()
}
