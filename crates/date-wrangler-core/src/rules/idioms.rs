#![allow(unused_imports)] // until the readers are here
use crate::rules::parts::{BARE_YEAR, CY_WORD, DIRWORD, FY_YEAR, LISTED_ALONE, QWORD, SEP, UNIT, WEEKDAY_ALT};
use crate::vocab::{ANY_OF_MONTH_NAMES, ANY_OF_UNIT_SCALE, BUSINESS_DAYS, COUNT_WORDS};
use crate::text::Text;
use crate::text::{any_of, joined, pattern, text};

/// Not straight after any of `words`. One lookbehind each, of a fixed width.
fn not_after(words: &[&str]) -> String {
    joined(words, "", |w| format!(r"(?<!{w}\s)"))
}

/// A period is what a figure is most often compared with: "we sold more than 2 years ago".
/// Only at the start, or after a word for something that happens once, is it a time.
const ONCE: [&str; 21] = [
    "joined", "registered", "updated", "modified", "expired", "started", "ended", "founded",
    "dated", "born", "left", "began", "happened", "occurred", "renewed", "moved", "arrived",
    "died", "married", "retired", "graduated",
];
/// These too, but not where someone may have done more of them: "we hired more than 2 years
/// ago".
const ONCE_EACH: [&str; 22] = [
    "placed", "created", "opened", "closed", "signed", "launched", "released", "published",
    "submitted", "issued", "logged", "sent", "hired", "completed", "cancelled", "canceled",
    "deployed", "merged", "installed", "posted", "filed", "uploaded",
];
/// What the two counts of "2 to 3 weeks ago" may follow. The first is as often something else's
/// -- "gate 4 or 5 days ago", "raised the limit from 30 to 90 days ago" -- or both have a word on
/// them that is not read here: "since 2 to 3 weeks ago". After any other word the second is read
/// alone, flagged.
const THINGS: [&str; 15] = [
    "sales", "orders", "revenue", "traffic", "signups", "tickets", "invoices", "records",
    "files", "data", "logs", "events", "errors", "payments", "emails",
];
const SAYS_WHEN: [&str; 28] = [
    "about", "around", "roughly", "approximately", "approx", "maybe", "perhaps", "probably",
    "some", "just", "only", "was", "were", "sent", "made", "came", "went", "left", "began",
    "met", "saw", "spoke", "bought", "paid", "broke", "won", "lost", "born",
];

/// After a quantity "than" plainly compares with the period -- "10% more than a year ago",
/// "way more than 2 years ago" -- and puts no bound on it.
/// After a quantity "than" plainly compares with the period -- "10% more than a year ago",
/// "way more than 2 years ago" -- and puts no bound on it.
pub static NO_QUANTITY_BEFORE: Text = Text::new(|| {
    not_after(&[
        "%", r"\d", r"\d[kmbx]", r"\bpercent", r"\bpct", r"\btimes", r"\bpoints", r"\bpts",
        r"\dbps", r"\sbps", r"\bmillion", r"\bbillion", r"\bthousand", r"\bmuch", r"\beven",
        r"\bfar", r"\bway", r"tly", r"bly", r"\bsomewhat", r"\blot", r"\bstill", r"\bmany",
    ])
});

pub static AFTER_ONCE: Text = Text::new(|| {
    let mut ways = vec![r"(?<![^\n])".to_string()];
    ways.extend(ONCE.iter().map(|w| format!(r"(?<=\b{w}\s)")));
    ways.extend(ONCE_EACH.iter().map(|w| {
        let not_theirs = joined(["we", "they", "i"], "", |who| format!(r"(?<!\b{who}\s{w}\s)"));
        format!(r"(?<=\b{w}\s){not_theirs}")
    }));
    ways.join("|")
});

text! {
    /// "over" is often a verb's -- "it started over 2 years ago" -- so after a word it is a bound
    /// only where another measures it; and "sales are just over a year ago" compares them.
    BARELY = r"(?:well|just|far|slightly|a\s+little|a\s+bit)\s+"
}
text! { OVER = r"(?:(?<![^\n])(?:{BARELY})?|(?:{AFTER_ONCE}){BARELY})(?:over|under)" }
text! { THAN = r"(?:(?:no|not)\s+)?(?:more|less|fewer)\s+than" }
text! { MANY = r"(?:\d{{1,4}}|{COUNT_WORDS})" }
text! {
    /// "more than 30 days ago", "at least 3 months ago", "just over a year ago".
    AGE_BOUND =
        r"(?:(?:{AFTER_ONCE}){THAN}|at\s+(?:least|most)|{OVER})\s+{MANY}"
        r"\s+{UNIT}\s+(?:ago|back)"
}
pattern! {
    AGE_BOUND_RE (i) = r"\s*(?P<limit>(?!\s).*?(?:than|least|most|over|under))\s+(?P<ago>.+)$"
}
text! {
    /// "older than 90 days", "newer than a week", "more than 90 days old".
    NEWER = r"(?:newer|younger|more\s+recent)"
}
text! {
    /// Counted from a date, and not from today: "older than 2 weeks before 1 May". But "delete
    /// files older than 30 days from the server" is.
    NOT_FROM_A_DATE =
        r"(?!\s+(?:before|after|prior\s+to|(?:from|since|past|following)\s+(?:the\s+)?"
        r"(?:\d|(?:{ANY_OF_MONTH_NAMES}|{WEEKDAY_ALT}|today|yesterday|tomorrow|now|last|next|this"
        r"|end|start|beginning)\b))\b)"
}
text! {
    OLDER_THAN =
        r"(?:(?:(?:no|not)\s+)?(?:older|{NEWER})\s+than\s+{MANY}\s+{UNIT}\b(?:\s+ago\b)?"
        "{NOT_FROM_A_DATE}"
        r"|(?:{THAN}|at\s+(?:least|most)|over|under)\s+{MANY}\s+{UNIT}\s+old)"
}
pattern! {
    OLDER_THAN_RE (i) = r"\s*(?P<limit>(?!\s).*?(?:than|least|most|over|under))\s+(?P<count>{MANY}\s+{UNIT})\b"
}
text! { WEEKEND = "(?:weekend|wknd)" }
text! {
    /// Only where "one" is plainly what is skipped: at the end, or before another period. "We
    /// were in last week but one or two were late", "but one, Sam, was sick" are last week. Not a
    /// fortnight or a decade, which are counted in weeks and years and would lose their length.
    BUT_ONE =
        r"(?:last|next)\s+(?!{ANY_OF_UNIT_SCALE}\b)(?:{UNIT}|{WEEKDAY_ALT}|{WEEKEND})"
        r"\s+but\s+(?:one|two|three)"
        r"(?=\s*(?:$|[\n\r;)\]?!]|\.(?!\d))|\s+(?:vs|versus|v/s|against|compared)\b"
        r"|\s+by\s+(?!one\b|two\b|three\b)\w"
        r"|\s*(?:,\s*(?:and\s+|or\s+)?|\s(?:and|or|to)\s+)(?:the\s+)?(?:last|this|next)\s+"
        r"(?:{UNIT}|{WEEKDAY_ALT}|{WEEKEND})\b)"
}
text! {
    /// What may follow "the weekend before last": not a word "last" may belong to, as in "the
    /// weekend before last Christmas".
    BEFORE_LAST_ENDS =
        r"(?:{LISTED_ALONE}|(?=\s*(?:['(]|-\s)|\s+(?:and|or|to|by|for|with|in|on|at|from|we|i"
        "|he|she|they|it|you|the|was|were|is|are|had|has|have|did|sales|revenue|figures"
        r"|numbers|results)\b))"
}
text! {
    DAY_BEFORE_LAST = r"(?:{WEEKDAY_ALT}|{WEEKEND})\s+(?:before\s+last|after\s+next){BEFORE_LAST_ENDS}"
}
text! { A_DAY_NAME = "(?:{WEEKDAY_ALT}|{WEEKEND})" }
text! { MORE_THAN_A = r"(?!an?\s+{A_DAY_NAME}){MANY}" }
text! {
    /// Not "back": "I have two Fridays back to back".
    DAYS_AGO = r"{MORE_THAN_A}\s+{A_DAY_NAME}s?\s+(?:ago|from\s+now)"
}
pattern! { DAYS_AGO_RE (i) = r"\s*(?P<count>{MANY})\s+(?P<day>{A_DAY_NAME})s?\s+(?P<way>\w+)" }
text! {
    /// Not "the last 3 Mondays of June", counted back from its end.
    LAST_DAYS = r"(?:the\s+)?{DIRWORD}\s+{MORE_THAN_A}\s+{A_DAY_NAME}s\b(?!\s+(?:of|in)\b)"
}
pattern! {
    LAST_DAYS_RE (i) = r"\s*(?:the\s+)?(?P<way>{DIRWORD})\s+(?P<count>{MANY})\s+(?P<day>{A_DAY_NAME})s\b"
}
text! {
    /// Not the dash of "twenty-five".
    OR_SO = r"(?:(?<!ty)[-\u2013]|\s+[-\u2013]\s+|\s+(?:to|or)\s+)"
}
text! { TWO_COUNTS = r"{MANY}{OR_SO}{MANY}\s+(?:{UNIT}|{BUSINESS_DAYS})" }
pub static FREE_BEFORE: Text = Text::new(|| {
    let mut ways: Vec<String> = [
        r"(?<![^\n])",
        r"(?<=(?<![^\n])from\s)",
        r"(?<=[a-z)][,.;:!?]\s)",
        r"(?<=[a-z][a-z][a-df-z]ed\s)", // "shipped", "created", not "speed" or "bed"
    ]
    .map(String::from)
    .into();
    let when = SAYS_WHEN.iter().chain(&THINGS);
    ways.extend(when.map(|w| format!(r"(?<=\b{w}\s)")));
    ways.extend(THINGS.iter().map(|w| format!(r"(?<=\b{w}\sfrom\s)")));
    format!("(?:{})", ways.join("|"))
});

text! {
    /// "2 to 3 weeks ago", "5 or 6 days ago", "between 2 and 3 weeks ago", "in 2-3 weeks".
    SPAN_AGO =
        r"(?:{FREE_BEFORE}{TWO_COUNTS}\s+(?:ago|back|from\s+now)|in\s+{TWO_COUNTS}"
        r"|(?<=\bbetween\s){MANY}\s+and\s+{MANY}\s+(?:{UNIT}|{BUSINESS_DAYS})"
        r"\s+(?:ago|back|from\s+now))"
}
pattern! {
    SPAN_AGO_RE (i) =
        r"(?P<lead>in\s+)?(?P<first>{MANY})(?P<gap>{OR_SO}|\s+and\s+)"
        r"(?P<second>{MANY})\s+(?P<unit>{UNIT}|{BUSINESS_DAYS})(?P<way>\s+(?:ago|back|from\s+now))?$"
}
text! { LIST_AND = r"\s*(?:,\s*(?:and\s+|or\s+|&\s*)?|and\s+|or\s+|&\s*)" }
text! {
    /// "H1 and 2", with the year that follows given by the rule.
    HALF_LIST = r"(?:h|half|halves)\s*1\s*(?:,\s*)?(?:and\s+|or\s+|&\s*)2\b"
}
text! {
    /// The same with only a comma, which the rule reads where nothing is counted after it.
    HALF_COMMA = r"(?:h|half|halves)\s*1\s*,\s*2\b"
}
text! { EITHER_HALF_LIST = "(?:{HALF_LIST}|{HALF_COMMA})" }
text! {
    /// "2025 Q2 and 3", "FY25 H1 and 2", "2025 week 2 and 3": the year first, so nothing may
    /// follow that the last number could count.
    YEAR_THEN_LIST =
        r"(?:{FY_YEAR}|{CY_WORD}{SEP}'?\d{{2,4}}|{BARE_YEAR})\s+"
        r"(?:{QWORD}\s*[1-4](?:\s*,\s*[1-4]\b)*{LIST_AND}[1-4]\b|{EITHER_HALF_LIST}){LISTED_ALONE}"
        r"|(?:19|20)\d{{2}}\s+weeks?\s+\d{{1,2}}(?:\s*,\s*\d{{1,2}}\b)*{LIST_AND}\d{{1,2}}\b"
        "{LISTED_ALONE}"
}
pattern! {
    /// The list alone; the year is what stands before it.
    LIST_AT_THE_END (i) =
        r"(?<=\s)(?P<unit>{QWORD}|h|half|halves|weeks?)\s*"
        r"(?P<numbers>\d{{1,2}}(?:\s*(?:,|and\b|or\b|&)\s*)+\d.*)$"
}
