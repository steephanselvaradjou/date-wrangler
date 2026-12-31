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

/// `text[from..to]`, or nothing where that would end before it begins.
pub fn part(text: &str, from: usize, to: usize) -> &str {
    if from < to {
        &text[from..to]
    } else {
        ""
    }
}

/// The last `count` characters before `at`.
pub fn before(text: &str, at: usize, count: usize) -> &str {
    &text[back(text, at, count)..at]
}

/// The next `count` characters from `at` on.
pub fn after(text: &str, at: usize, count: usize) -> &str {
    &text[at..ahead(text, at, count)]
}

/// Where the line that `at` is in begins.
pub fn line_of(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |i| i + 1)
}

/// Whether `text` ends with one of `words`, which are in small letters, whatever its own are.
pub fn ends_with_any(text: &str, words: &[&str]) -> bool {
    let low = text.to_lowercase();
    words.iter().any(|w| low.ends_with(w))
}

/// White space, with the four separators of ASCII, as in Python.
pub fn is_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}')
}

/// `text` without the white space around it.
pub fn strip(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// `text` with each run of white space as one space, and none around it.
pub fn one_spaced(text: &str) -> String {
    text.split(is_space).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// `text` in quotes, as the messages show it, with what cannot be seen written as `\xa0`.
pub fn quoted(text: &str) -> String {
    let mark = if text.contains('\'') && !text.contains('"') { '"' } else { '\'' };
    let mut out = String::with_capacity(text.len() + 2);
    out.push(mark);
    for c in text.chars() {
        match c {
            '\\' => out.push_str(r"\\"),
            '\n' => out.push_str(r"\n"),
            '\r' => out.push_str(r"\r"),
            '\t' => out.push_str(r"\t"),
            _ if c == mark => out.extend(['\\', c]),
            _ if unseen(c) => {
                let number = c as u32;
                out.push_str(&match number {
                    0..=0xff => format!("\\x{number:02x}"),
                    0x100..=0xffff => format!("\\u{number:04x}"),
                    _ => format!("\\U{number:08x}"),
                });
            }
            _ => out.push(c),
        }
    }
    out.push(mark);
    out
}

fn unseen(c: char) -> bool {
    c.is_control()
        || (c.is_whitespace() && c != ' ')
        || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e000}'..='\u{f8ff}')
}
