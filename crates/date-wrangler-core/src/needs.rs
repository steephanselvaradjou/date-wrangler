//! What every match of a pattern has: some letters, and a length. A text without them has no match,
//! which is known without an engine. Setting one up takes a hundred times as long as this does, and
//! most of the patterns that are tried on a short text cannot match there.

/// The most that is looked through for them. A longer text has nearly all letters.
const SHORT: usize = 200;

const DIGIT: u32 = 26;
const SPACE: u32 = 27;

/// One bit for each letter, without regard to capitals, and those of a digit and a space.
type Signs = u32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Needs {
    signs: Signs,
    /// How many characters it has at the least.
    length: usize,
}

fn sign(c: u8) -> Signs {
    match c {
        b'a'..=b'z' => 1 << (c - b'a'),
        b'A'..=b'Z' => 1 << (c - b'A'),
        b'0'..=b'9' => 1 << DIGIT,
        b'\t'..=b'\r' | b'\x1c'..=b' ' => 1 << SPACE,
        _ => 0,
    }
}

impl Needs {
    /// None if the pattern has something that this does not know.
    pub fn of(source: &str) -> Option<Needs> {
        let mut reader = Reader { rest: source.as_bytes() };
        let needs = reader.either()?;
        reader.rest.is_empty().then_some(needs)
    }

    /// Whether `text` may hold a match. It is not to have a Turkish `ı` or the like, which is a
    /// letter of ASCII where capitals do not count.
    pub fn may_be_in(self, text: &str) -> bool {
        if text.len() > SHORT {
            return true;
        }
        let has = |all, c: u8| {
            // Another script has digits and spaces too.
            all | if c.is_ascii() { sign(c) } else { 1 << DIGIT | 1 << SPACE }
        };
        text.len() >= self.length && text.bytes().fold(0, has) & self.signs == self.signs
    }

    fn then(self, next: Needs) -> Needs {
        Needs { signs: self.signs | next.signs, length: self.length + next.length }
    }

    fn or(self, other: Needs) -> Needs {
        Needs { signs: self.signs & other.signs, length: self.length.min(other.length) }
    }

    fn times(self, least: usize) -> Needs {
        if least == 0 {
            return Needs::default();
        }
        Needs { length: self.length * least, ..self }
    }
}

/// Reads a pattern as `tree` does, but for this alone.
struct Reader<'s> {
    rest: &'s [u8],
}

impl Reader<'_> {
    fn skip(&mut self, text: &str) -> bool {
        let rest = self.rest.strip_prefix(text.as_bytes());
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn next(&mut self) -> Option<u8> {
        let (&c, rest) = self.rest.split_first()?;
        self.rest = rest;
        Some(c)
    }

    /// One of several, up to the end of the group.
    fn either(&mut self) -> Option<Needs> {
        let mut least: Option<Needs> = None;
        let mut way = Needs::default();
        while !matches!(self.rest.first(), None | Some(b')')) {
            if self.skip("|") {
                least = Some(least.map_or(way, |l| l.or(way)));
                way = Needs::default();
            } else {
                let part = self.part()?;
                way = way.then(part.times(self.least()?));
            }
        }
        Some(least.map_or(way, |l| l.or(way)))
    }

    fn part(&mut self) -> Option<Needs> {
        let one = |signs| Some(Needs { signs, length: 1 });
        match self.next()? {
            b'(' => self.group(),
            b'[' => self.class(),
            b'.' => one(0),
            b'^' | b'$' => Some(Needs::default()),
            b'\\' => match self.next()? {
                b'b' | b'Z' => Some(Needs::default()),
                b'd' => one(1 << DIGIT),
                b's' => one(1 << SPACE),
                b'u' => {
                    self.rest = self.rest.get(4..)?;
                    one(0)
                }
                b'w' | b'W' | b'S' | b'D' | b'n' | b't' | b'r' | b'0' => one(0),
                c if c.is_ascii_punctuation() => one(0),
                _ => None,
            },
            b'*' | b'+' | b'?' | b'{' => None,
            // A character of several bytes is counted once.
            0x80..=0xbf => Some(Needs::default()),
            c => one(sign(c)),
        }
    }

    fn group(&mut self) -> Option<Needs> {
        let mut looks = false;
        if self.skip("?") {
            looks = ["=", "!", "<=", "<!"].into_iter().any(|l| self.skip(l));
            if !looks {
                if ["is)", "i)"].into_iter().any(|flag| self.skip(flag)) {
                    return Some(Needs::default());
                }
                if self.skip("P<") {
                    let end = self.rest.iter().position(|c| *c == b'>')?;
                    self.rest = &self.rest[end + 1..];
                } else if ![":", "i:", "-i:", ">"].into_iter().any(|kind| self.skip(kind)) {
                    return None;
                }
            }
        }
        let inside = self.either()?;
        // What is only looked at is not of the match.
        self.skip(")").then_some(if looks { Needs::default() } else { inside })
    }

    /// The rest of a class, such as `a-z]`. Only one of digits says something.
    fn class(&mut self) -> Option<Needs> {
        let mut digits = !self.rest.starts_with(b"^");
        loop {
            match self.next()? {
                b']' => break,
                b'\\' => digits &= self.next()? == b'd',
                c => digits &= c.is_ascii_digit() || c == b'-',
            }
        }
        Some(Needs { signs: if digits { 1 << DIGIT } else { 0 }, length: 1 })
    }

    /// How often the part before has to be there at the least.
    fn least(&mut self) -> Option<usize> {
        let least = match self.rest.first() {
            Some(b'*' | b'?') => {
                self.next();
                0
            }
            Some(b'+') => {
                self.next();
                1
            }
            Some(b'{') => {
                let end = self.rest.iter().position(|c| *c == b'}')?;
                let digits = self.rest[1..end].iter().take_while(|c| c.is_ascii_digit());
                let least = digits.fold(0, |n, c| n * 10 + usize::from(c - b'0'));
                self.rest = &self.rest[end + 1..];
                least
            }
            _ => return Some(1),
        };
        if !self.skip("?") {
            self.skip("+");
        }
        Some(least)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn needs(source: &str) -> (String, usize) {
        let needs = Needs::of(source).unwrap();
        let named = |c: &u8| needs.signs & sign(*c) != 0;
        let signs = b"abcdefghijklmnopqrstuvwxyz0 ".iter().filter(|c| named(c));
        (signs.map(|c| char::from(*c)).collect(), needs.length)
    }

    #[test]
    fn it_is_what_every_match_has() {
        for (source, signs, length) in [
            (r"\blast\s+month\b", "ahlmnost ", 10),
            (r"(?i)Q[1-4](?!\d)", "q0", 2),
            ("days?|weeks", "", 3),
            ("day|days", "ady", 3),
            (r"(?:of\s+)?\d{2,4}", "0", 2),
            (r"(?<=on )(?P<day>\d+)(?=th)", "0", 1),
            (r"[^\d]x*[a-z0-9][-\d]", "0", 3),
            (r"é\u2013\.{3}", "", 5),
            ("(?:ab|cab){2}", "ab", 4),
            ("", "", 0),
        ] {
            let (mut wanted, found) = (signs.to_string().into_bytes(), needs(source));
            wanted.sort_by_key(|c| (*c == b' ', *c == b'0', *c));
            assert_eq!(found, (String::from_utf8(wanted).unwrap(), length), "{source}");
        }
        assert_eq!(Needs::of("(?P=again)"), None);
        assert_eq!(Needs::of("(a"), None);
    }

    #[test]
    fn a_text_is_looked_through() {
        let month = Needs::of(r"last\s+month").unwrap();
        for text in ["LAST MONTH", "the last\tmonth", "last\u{a0}month"] {
            assert!(month.may_be_in(text), "{text}");
        }
        for text in ["", "last mont", "last day of it", "last-month"] {
            assert!(!month.may_be_in(text), "{text}");
        }
        assert!(month.may_be_in(&"x".repeat(SHORT + 1)));
    }
}
