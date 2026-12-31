//! Texts that are put together from others, as the patterns are.

use std::fmt;
use std::ops::Deref;
use std::sync::OnceLock;

/// A text made when it is first used, which others can have in them: `r"{MONTH}\s+{YEAR}"`.
pub struct Text {
    make: fn() -> String,
    text: OnceLock<String>,
}

impl Text {
    pub const fn new(make: fn() -> String) -> Text {
        Text { make, text: OnceLock::new() }
    }
}

impl Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        self.text.get_or_init(self.make)
    }
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self)
    }
}

/// A part of patterns: `text! { NAME = r"..." r"..." }`. Each line is formatted, so a brace that
/// is meant as one is written twice.
macro_rules! text {
    ($(#[$doc:meta])* $name:ident = $($line:literal)+) => {
        $(#[$doc])*
        pub static $name: $crate::text::Text =
            $crate::text::Text::new(|| [$(format!($line)),+].concat());
    };
}

/// A pattern of its own: `pattern! { NAME (i) = r"..." }`, where `i` says that capitals do not
/// count and `s` that a dot is a line break too.
macro_rules! pattern {
    ($(#[$doc:meta])* $name:ident $(($flags:ident))? = $($line:literal)+) => {
        $(#[$doc])*
        pub static $name: $crate::pattern::Pattern = $crate::pattern::Pattern::new(
            || [$(format!($line)),+].concat(),
            concat!($(stringify!($flags))?),
        );
    };
}

pub(crate) use {pattern, text};

/// One of `words`, the longest first, or "sep" would be found in "september".
pub fn any_of<'w>(words: impl IntoIterator<Item = &'w str>) -> String {
    let mut words: Vec<&str> = words.into_iter().collect();
    words.sort_by_key(|w| std::cmp::Reverse(w.chars().count()));
    let words: Vec<String> = words.into_iter().map(escaped).collect();
    format!("(?:{})", words.join("|"))
}

/// `word` with what means something in a pattern escaped, as Python's `re.escape` does.
fn escaped(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    for c in word.chars() {
        if "()[]{}?*+-|^$\\.&~# \t\n\r\x0b\x0c".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `each` made of every word, one after the other: what stands before a rule, such as
/// `(?<!\bmy )(?<!\byour )`.
pub fn joined<T>(
    words: impl IntoIterator<Item = T>,
    mark: &str,
    each: impl Fn(T) -> String,
) -> String {
    words.into_iter().map(each).collect::<Vec<_>>().join(mark)
}

/// Where the last `count` characters before `at` begin.
pub fn back(text: &str, at: usize, count: usize) -> usize {
    text[..at].char_indices().rev().nth(count - 1).map_or(0, |(i, _)| i)
}

/// Where the next `count` characters from `at` on end.
pub fn ahead(text: &str, at: usize, count: usize) -> usize {
    text[at..].char_indices().nth(count).map_or(text.len(), |(i, _)| at + i)
}
