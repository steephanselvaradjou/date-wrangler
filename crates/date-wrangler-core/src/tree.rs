//! From the text of a pattern straight to what `regex-automata` builds its engines of.
//!
//! `regex-syntax` could read them too, but looks up each letter in the capitals of all scripts,
//! and lists all of Unicode wherever a pattern says "not a digit". That took half of the time
//! that a pattern needs before its first use. A reader that knows which characters the text can
//! have leaves out the others: what a pattern says of them does not matter.

use regex_syntax::hir::{
    Capture, Class, ClassBytes, ClassBytesRange, ClassUnicode, ClassUnicodeRange, Hir, Look,
    Repetition,
};

use crate::pattern::Words;

/// What a pattern is read for.
#[derive(Clone, Copy, PartialEq)]
pub enum For {
    /// Texts of one kind, which is `Words::Letters` at the most.
    Texts(Words),
    /// A hint, which matches wherever the pattern does, and more often: it has no word boundaries
    /// and does not look around. What is looked for at the very end can stay, as a part of the
    /// match, and so can what is at the start if that may be `anywhere`. One for texts of ASCII
    /// alone (`plain`) is much smaller.
    Hint { anywhere: bool, plain: bool },
}

/// The pattern as a tree. None if it has something that this does not know.
pub fn tree(source: &str, reads: For) -> Option<Hir> {
    let mut reader = Reader { rest: source, reads, ignores: false, groups: 0, lines: false };
    let tree = reader.either(0)?;
    reader.rest.is_empty().then_some(tree)
}

/// The same for the whole text only.
pub fn whole(tree: Hir) -> Hir {
    Hir::concat(vec![Hir::look(Look::Start), tree, Hir::look(Look::End)])
}

const LAST: char = char::MAX;

fn class(ranges: &[(char, char)]) -> ClassUnicode {
    ClassUnicode::new(ranges.iter().map(|&(start, end)| ClassUnicodeRange::new(start, end)))
}

fn bytes(ranges: &[(u8, u8)]) -> Hir {
    let ranges = ranges.iter().map(|&(start, end)| ClassBytesRange::new(start, end));
    Hir::class(Class::Bytes(ClassBytes::new(ranges)))
}

/// The characters beyond ASCII that a text of this kind can have: see `Words::of`.
const ASCII_HAS: &[(char, char)] = &[
    ('\u{80}', '\u{84}'),
    ('\u{86}', '\u{a9}'),
    ('\u{ab}', '\u{b1}'),
    ('\u{b4}', '\u{b4}'),
    ('\u{b6}', '\u{b8}'),
    ('\u{bb}', '\u{bb}'),
    ('\u{bf}', '\u{bf}'),
    ('\u{d7}', '\u{d7}'),
    ('\u{f7}', '\u{f7}'),
    ('\u{2000}', '\u{200b}'),
    ('\u{200e}', '\u{2027}'),
    ('\u{202a}', '\u{203e}'),
    ('\u{2041}', '\u{2053}'),
    ('\u{2055}', '\u{205e}'),
    ('\u{2060}', '\u{206f}'),
    ('\u{20a0}', '\u{20cf}'),
    ('\u{2190}', '\u{23ff}'),
    ('\u{3001}', '\u{3003}'),
    ('\u{3008}', '\u{3020}'),
    ('\u{ff01}', '\u{ff0f}'),
];
const LATIN_HAS: &[(char, char)] = &[
    ('\u{80}', '\u{84}'),
    ('\u{86}', '\u{b1}'),
    ('\u{b4}', '\u{b8}'),
    ('\u{ba}', '\u{bb}'),
    ('\u{bf}', '\u{12f}'),
    ('\u{132}', '\u{17e}'),
    ('\u{180}', '\u{24f}'),
    ('\u{2000}', '\u{200b}'),
    ('\u{200e}', '\u{2027}'),
    ('\u{202a}', '\u{203e}'),
    ('\u{2041}', '\u{2053}'),
    ('\u{2055}', '\u{205e}'),
    ('\u{2060}', '\u{206f}'),
    ('\u{20a0}', '\u{20cf}'),
    ('\u{2190}', '\u{23ff}'),
    ('\u{3001}', '\u{3003}'),
    ('\u{3008}', '\u{3020}'),
    ('\u{ff01}', '\u{ff0f}'),
];

/// The letters of other scripts that a text of `Words::Letters` can have.
const OTHER_LETTERS: &[(char, char)] = &[
    ('\u{250}', '\u{2af}'),
    ('\u{391}', '\u{3a1}'),
    ('\u{3a3}', '\u{3f5}'),
    ('\u{400}', '\u{481}'),
    ('\u{48a}', '\u{52f}'),
    ('\u{1e00}', '\u{1eff}'),
    ('\u{3041}', '\u{3096}'),
    ('\u{30a1}', '\u{30fa}'),
    ('\u{30fc}', '\u{30fe}'),
    ('\u{4e00}', '\u{9fff}'),
    ('\u{ac00}', '\u{d7a3}'),
];
const RARE_SPACES: &[(char, char)] = &[
    ('\u{85}', '\u{85}'),
    ('\u{2028}', '\u{2029}'),
    ('\u{205f}', '\u{205f}'),
    ('\u{3000}', '\u{3000}'),
];

/// All of them, as several lists. Each list is in order.
fn beyond_ascii(words: Words) -> &'static [&'static [(char, char)]] {
    match words {
        Words::Plain => &[],
        Words::Ascii => &[ASCII_HAS],
        Words::Latin => &[LATIN_HAS],
        _ => &[LATIN_HAS, OTHER_LETTERS, RARE_SPACES],
    }
}

struct Reader<'s> {
    rest: &'s str,
    reads: For,
    /// Whether capitals do not count.
    ignores: bool,
    groups: u32,
    /// Whether a dot is a line break too.
    lines: bool,
}

impl Reader<'_> {
    fn skip(&mut self, text: &str) -> bool {
        let rest = self.rest.strip_prefix(text);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.rest.chars().next()?;
        self.rest = &self.rest[c.len_utf8()..];
        Some(c)
    }

    fn is_hint(&self) -> bool {
        matches!(self.reads, For::Hint { .. })
    }

    /// Whether a character beyond ASCII may be a letter or a digit, or not.
    fn is_unsure(&self) -> bool {
        matches!(self.reads, For::Hint { plain: false, .. })
    }

    fn is_plain(&self) -> bool {
        matches!(self.reads, For::Texts(Words::Plain) | For::Hint { plain: true, .. })
    }

    /// One of several, up to the end of the group.
    fn either(&mut self, depth: usize) -> Option<Hir> {
        let mut ways = Vec::new();
        let mut parts = Vec::new();
        while !self.rest.is_empty() && !self.rest.starts_with(')') {
            if self.skip("|") {
                ways.push(Hir::concat(std::mem::take(&mut parts)));
            } else if let Some(letters) = self.letters() {
                parts.push(Hir::literal(letters.as_bytes().to_vec()));
            } else if let Some(part) = self.part(depth, parts.is_empty())? {
                parts.push(self.repeated(part)?);
            }
        }
        ways.push(Hir::concat(parts));
        Some(Hir::alternation(ways))
    }

    /// The letters up to the next sign that means something. A last one that is repeated is not of
    /// them. None if there are not two, or if each may be a capital too.
    fn letters(&mut self) -> Option<&str> {
        if self.ignores {
            return None;
        }
        let signs = ['\\', '[', ']', '(', ')', '.', '^', '$', '|', '*', '+', '?', '{', '}'];
        let mut end = self.rest.find(signs).unwrap_or(self.rest.len());
        if self.rest[end..].starts_with(['*', '+', '?', '{']) {
            end = self.rest[..end].char_indices().next_back()?.0;
        }
        let (letters, rest) = self.rest.split_at(end);
        if letters.len() < 2 {
            return None;
        }
        self.rest = rest;
        Some(letters)
    }

    /// The next part, unless it is one that matches no characters and can be left out.
    fn part(&mut self, depth: usize, first: bool) -> Option<Option<Hir>> {
        let part = match self.next()? {
            '(' => return self.group(depth, first),
            '[' => self.class()?,
            '.' if self.lines => self.any_of(class(&[('\0', LAST)])),
            '.' => self.any_of(class(&[('\0', '\t'), ('\x0b', LAST)])),
            '^' => Hir::look(Look::Start),
            '$' if self.is_hint() => {
                // Also before a last line break: the hint allows it everywhere.
                let line = Hir::repetition(Repetition {
                    min: 0,
                    max: Some(1),
                    greedy: true,
                    sub: Box::new(Hir::literal(*b"\n")),
                });
                Hir::concat(vec![line, Hir::look(Look::End)])
            }
            '$' => Hir::look(Look::End),
            '\\' => match self.next()? {
                'b' => match self.reads {
                    For::Hint { .. } => return Some(None),
                    For::Texts(Words::Plain | Words::Ascii) => Hir::look(Look::WordAscii),
                    For::Texts(_) => Hir::look(Look::WordUnicode),
                },
                'Z' => Hir::look(Look::End),
                's' if self.is_unsure() => space_perhaps(),
                c @ ('w' | 'W' | 's' | 'S' | 'd') => {
                    let set = self.set(c)?;
                    self.any_of(set)
                }
                c => {
                    let c = self.escaped(c)?;
                    self.letter(c)
                }
            },
            '*' | '+' | '?' | '{' => return None,
            c => self.letter(c),
        };
        Some(Some(part))
    }

    fn letter(&self, c: char) -> Hir {
        if self.ignores && c.is_ascii_alphabetic() {
            let (small, large) = (c.to_ascii_lowercase(), c.to_ascii_uppercase());
            return Hir::class(Class::Unicode(class(&[(large, large), (small, small)])));
        }
        if self.ignores && !c.is_ascii() {
            let mut both = class(&[(c, c)]);
            both.case_fold_simple();
            return Hir::class(Class::Unicode(both));
        }
        Hir::literal(c.encode_utf8(&mut [0; 4]).as_bytes().to_vec())
    }

    fn group(&mut self, depth: usize, first: bool) -> Option<Option<Hir>> {
        let ignored = self.ignores;
        let mut name = None;
        if self.skip("?") {
            let looks = ["=", "!", "<=", "<!"].into_iter().find(|l| self.skip(l));
            if let Some(looks) = looks {
                let For::Hint { anywhere, .. } = self.reads else { return None };
                let (source, after) = self.rest.split_at(group_end(self.rest)?);
                let last = after == ")" || after.starts_with(")|");
                if depth == 0 && ((looks == "=" && last) || (looks == "<=" && first && anywhere)) {
                    let inside = self.either(depth)?;
                    self.close(ignored)?;
                    return Some(Some(inside));
                }
                self.rest = after;
                self.close(ignored)?;
                if depth > 0 {
                    return Some(None);
                }
                if looks == "<!" && first && anywhere && one_class(source) {
                    let mut reader = Reader {
                        rest: &source[1..],
                        reads: self.reads,
                        ignores: ignored,
                        groups: 0,
                        lines: self.lines,
                    };
                    let others = reader.listed(true)?;
                    let others = self.any_of(others);
                    return Some(Some(Hir::alternation(vec![Hir::look(Look::Start), others])));
                }
                return Some(None);
            }
            if self.skip("is)") {
                (self.ignores, self.lines) = (true, true);
                return Some(None);
            } else if self.skip("i)") {
                self.ignores = true;
                return Some(None);
            } else if self.skip("i:") {
                self.ignores = true;
            } else if self.skip("-i:") {
                self.ignores = false;
            } else if self.skip("P<") {
                let end = self.rest.find('>')?;
                name = Some(self.rest[..end].into());
                self.rest = &self.rest[end + 1..];
            } else if !(self.skip(":") || (self.is_hint() && self.skip(">"))) {
                return None;
            }
            if name.is_none() {
                let inside = self.either(depth + 1)?;
                self.close(ignored)?;
                return Some(Some(inside));
            }
        }
        self.groups += 1;
        let index = self.groups;
        let inside = self.either(depth + 1)?;
        self.close(ignored)?;
        Some(Some(if self.is_hint() {
            inside
        } else {
            Hir::capture(Capture { index, name, sub: Box::new(inside) })
        }))
    }

    fn close(&mut self, ignored: bool) -> Option<()> {
        self.ignores = ignored;
        self.skip(")").then_some(())
    }

    /// `part` as often as what follows says.
    fn repeated(&mut self, part: Hir) -> Option<Hir> {
        let (min, max) = if self.skip("*") {
            (0, None)
        } else if self.skip("+") {
            (1, None)
        } else if self.skip("?") {
            (0, Some(1))
        } else if self.skip("{") {
            let end = self.rest.find('}')?;
            let (min, max) = self.rest[..end].split_once(',').unwrap_or((&self.rest[..end], "="));
            self.rest = &self.rest[end + 1..];
            let min = if min.is_empty() { 0 } else { min.parse().ok()? };
            let max = match max {
                "=" => Some(min),
                "" => None,
                max => Some(max.parse().ok()?),
            };
            (min, max)
        } else {
            return Some(part);
        };
        let greedy = !self.skip("?");
        if self.rest.starts_with(['*', '+', '?', '{']) {
            return None;
        }
        Some(Hir::repetition(Repetition { min, max, greedy, sub: Box::new(part) }))
    }

    /// What a backslash with this after it stands for, if that is one character.
    fn escaped(&mut self, c: char) -> Option<char> {
        match c {
            'n' => Some('\n'),
            't' => Some('\t'),
            'r' => Some('\r'),
            '0' => Some('\0'),
            'u' => {
                let (code, rest) = self.rest.split_at_checked(4)?;
                self.rest = rest;
                char::from_u32(u32::from_str_radix(code, 16).ok()?)
            }
            c if c.is_ascii_punctuation() => Some(c),
            _ => None,
        }
    }

    /// `\w` and the like. What Python takes for each is in `pattern::written_out`.
    fn set(&self, c: char) -> Option<ClassUnicode> {
        let mut set = match c {
            'd' | 'D' => class(&[('0', '9')]),
            's' | 'S' => class(&[
                ('\t', '\r'),
                ('\x1c', ' '),
                ('\u{85}', '\u{85}'),
                ('\u{a0}', '\u{a0}'),
                ('\u{1680}', '\u{1680}'),
                ('\u{2000}', '\u{200a}'),
                ('\u{2028}', '\u{2029}'),
                ('\u{202f}', '\u{202f}'),
                ('\u{205f}', '\u{205f}'),
                ('\u{3000}', '\u{3000}'),
            ]),
            'w' | 'W' => {
                let ascii = [('0', '9'), ('A', 'Z'), ('_', '_'), ('a', 'z')];
                let mut set = class(&ascii);
                if matches!(self.reads, For::Texts(Words::Latin | Words::Letters)) {
                    set.union(&class(&[
                        ('ª', 'ª'),
                        ('µ', 'µ'),
                        ('º', 'º'),
                        ('À', 'Ö'),
                        ('Ø', 'ö'),
                        ('ø', '\u{24f}'),
                    ]));
                }
                if self.reads == For::Texts(Words::Letters) {
                    set.union(&class(OTHER_LETTERS));
                }
                set
            }
            _ => return None,
        };
        if c.is_ascii_uppercase() {
            set.negate();
        }
        if self.is_unsure() && matches!(c, 'w' | 'W' | 'd' | 'D') {
            // It may be a letter or not: the hint does not tell.
            set.push(ClassUnicodeRange::new('\u{80}', LAST));
        }
        Some(set)
    }

    /// The rest of a class, such as `a-z]`.
    fn class(&mut self) -> Option<Hir> {
        let set = self.listed(false)?;
        Some(self.any_of(set))
    }

    /// The characters of it, or with `others` all that are not.
    fn listed(&mut self, others: bool) -> Option<ClassUnicode> {
        let not = self.skip("^") != others;
        let mut all = ClassUnicode::empty();
        let mut single = Vec::new();
        loop {
            let start = match self.next()? {
                ']' => break,
                '\\' => match self.next()? {
                    c @ ('w' | 'W' | 's' | 'S' | 'd' | 'D') => {
                        let mut set = self.set(c)?;
                        if not && self.is_unsure() && matches!(c, 'w' | 'W' | 'd' | 'D') {
                            // What a hint does not know is in the class, also in this one.
                            set.intersect(&class(&[('\0', '\x7f')]));
                        }
                        all.union(&set);
                        continue;
                    }
                    c => self.escaped(c)?,
                },
                c => c,
            };
            let mut end = start;
            if self.rest.starts_with('-') && !self.rest.starts_with("-]") {
                self.next();
                end = match self.next()? {
                    '\\' => {
                        let c = self.next()?;
                        self.escaped(c)?
                    }
                    c => c,
                };
            }
            if end < start {
                return None;
            }
            single.push((start, end));
        }
        let mut single = class(&single);
        if self.ignores {
            if single.is_ascii() {
                let mut other = Vec::new();
                for r in single.iter() {
                    for (first, last, by) in [('A', 'Z', 32), ('a', 'z', -32)] {
                        let (start, end) = (r.start().max(first), r.end().min(last));
                        if start <= end {
                            let turned = |c: char| char::from((c as u8).wrapping_add_signed(by));
                            other.push((turned(start), turned(end)));
                        }
                    }
                }
                single.union(&class(&other));
            } else {
                single.case_fold_simple();
            }
        }
        all.union(&single);
        if not {
            all.negate();
        }
        Some(all)
    }

    /// One character of a class.
    fn any_of(&self, mut set: ClassUnicode) -> Hir {
        if set.is_ascii() {
            return Hir::class(Class::Unicode(set));
        }
        if self.is_plain() {
            set.intersect(&class(&[('\0', '\x7f')]));
            return Hir::class(Class::Unicode(set));
        }
        let all = match self.reads {
            For::Texts(words) => beyond_ascii(words).iter().all(|list| {
                let mut ranges = set.iter().peekable();
                list.iter().all(|&(start, end)| {
                    while ranges.next_if(|r| r.end() < start).is_some() {}
                    ranges.peek().is_some_and(|r| r.start() <= start && end <= r.end())
                })
            }),
            // Any class that has many.
            For::Hint { .. } => set.iter().any(|r| r.end() as u32 - r.start() as u32 > 1000),
        };
        if !all {
            if let For::Texts(words) = self.reads {
                let known = beyond_ascii(words);
                set = ClassUnicode::new(set.iter().copied().filter(|r| {
                    r.start().is_ascii()
                        || known
                            .iter()
                            .copied()
                            .flatten()
                            .any(|&(start, end)| r.start() <= end && start <= r.end())
                }));
            }
            return Hir::class(Class::Unicode(set));
        }
        let ascii = set.iter().filter(|r| r.start().is_ascii());
        let ascii: Vec<_> =
            ascii.map(|r| (r.start() as u8, (r.end() as u32).min(127) as u8)).collect();
        // The first byte of a character, and all others that it has.
        let more = Box::new(bytes(&[(0x80, 0xbf)]));
        let more = Hir::repetition(Repetition { min: 1, max: None, greedy: true, sub: more });
        Hir::alternation(vec![bytes(&ascii), Hir::concat(vec![bytes(&[(0xc2, 0xf4)]), more])])
    }
}

/// All that Python takes for a space, and a few more: that is smaller.
fn space_perhaps() -> Hir {
    Hir::alternation(vec![
        bytes(&[(b'\t', b'\r'), (0x1c, b' ')]),
        Hir::concat(vec![bytes(&[(0xc2, 0xc2)]), bytes(&[(0x85, 0x85), (0xa0, 0xa0)])]),
        Hir::concat(vec![
            bytes(&[(0xe1, 0xe3)]),
            bytes(&[(0x80, 0x81), (0x9a, 0x9a)]),
            bytes(&[(0x80, 0x8a), (0x9f, 0x9f), (0xa8, 0xa9), (0xaf, 0xaf)]),
        ]),
    ])
}

/// Where the bracket is that ends the group whose inside `text` begins with.
fn group_end(text: &str) -> Option<usize> {
    let (mut open, mut in_class, mut escaped) = (0, false, false);
    for (at, c) in text.bytes().enumerate() {
        match c {
            _ if escaped => escaped = false,
            b'\\' => escaped = true,
            b'[' => in_class = true,
            b']' => in_class = false,
            _ if in_class => {}
            b'(' => open += 1,
            b')' if open == 0 => return Some(at),
            b')' => open -= 1,
            _ => {}
        }
    }
    None
}

/// Whether this is a class and nothing else, and says what is in it and not what is not.
fn one_class(source: &str) -> bool {
    source.starts_with('[') && !source.starts_with("[^") && {
        let mut escaped = false;
        let end = source.find(|c| {
            let ends = c == ']' && !escaped;
            escaped = c == '\\' && !escaped;
            ends
        });
        end == Some(source.len() - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_say_what_texts_have() {
        for words in [Words::Plain, Words::Ascii, Words::Latin, Words::Letters] {
            let listed = class(&beyond_ascii(words).concat());
            for c in '\u{80}'..=LAST {
                let has = listed.iter().any(|r| r.start() <= c && c <= r.end());
                assert_eq!(has, Words::one(c) <= words, "{c:?}");
            }
        }
    }
}
