#![allow(unused_imports)] // until the readers are here
use crate::text::{any_of, joined, pattern, text};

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
/// "Apr. 5", but not "March 2027 to April. 3 teams take part".
pattern! {
    /// "Apr. 5", but not "March 2027 to April. 3 teams take part".
    DOT_THEN_A_DAY (i) = r"\.[ \t]+\d{{1,2}}(?:st|nd|rd|th)?(?!\w)"
}
