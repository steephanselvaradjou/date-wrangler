#![allow(unused_imports)] // until the readers are here
use crate::text::{any_of, joined, pattern, text};

pattern! {
    /// Tokenising and intersecting a set beats a 116-way alternation by roughly ten times on
    /// text with no date in it, which is the case that has to be cheap: the alternation retries
    /// every branch at every position and only stops when one finally matches, so its cost
    /// grows with the length of text it is about to reject. Splitting into words is a single
    /// character-class pass, and the set does the rest.
    WORDS = "[a-z]+"
}
pattern! { DIGIT = r"\d" }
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
pattern! {
    /// Every place a rule can open: each begins with \b, so where a word starts, or where one
    /// ends if an apostrophe follows, "FY'24"; beyond ASCII, wherever a word starts or ends.
    BOUNDARY = r"\b(?=[\w'\x80-\U0010ffff])"
}
text! { BLANKS = "\t\n\x0b\x0c\r\x1c\x1d\x1e\x1f " }
