use crate::config::Config;
use crate::error::Result;
use crate::fold::number;
use crate::rules::counted::{is_week_of, p_business_ago, week_kind};
use crate::rules::parts::*;
use crate::rules::periods::{p_ago, p_half, p_labelled_period};
use crate::rules::relative::p_in_future;
use crate::spec::{Kind, Spec};
use crate::text::{joined, strip, Text};
use crate::types::{Grain, Mod};
use crate::vocab::{number_of, word_to_int, WEEKDAYS};
use crate::vocab::{ANY_OF_MONTH_NAMES, ANY_OF_UNIT_SCALE, BUSINESS_DAYS, COUNT_WORDS};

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

pattern! { OLDER = r"\bolder(?=\s)" }
pattern! { NEWER_THEN = r"\b{NEWER}(?=\s)" }

/// "older than 90 days" is everything before the day 90 days ago, as "more than 90 days ago" is, and
/// "newer than 90 days" everything after it.
pub fn p_older_than(text: &str, cfg: &Config) -> Read {
    let Some(m) = OLDER_THAN_RE.at(text, 0) else { return Ok(None) };
    let limit = m.name("limit").unwrap_or("").to_lowercase();
    let limit = OLDER.replace_with(&limit, |_| "more".into());
    let limit = NEWER_THEN.replace_with(&limit, |_| "less".into());
    p_age_bound(&format!("{limit} {} ago", m.name("count").unwrap_or("")), cfg)
}

pattern! { LONGER = r"\b(?:more\s+than|over|least)$" }
pattern! { NEGATED = r"(?:no|not)\s" }

/// "more than 30 days ago" is everything before that day, "less than 30 days ago" everything after
/// it. REGRESSION: both were the one day, at full confidence.
///
/// Measured from today to the day, whatever the unit: more than 3 months ago is before the 18th of
/// March, not before the whole of it.
pub fn p_age_bound(text: &str, cfg: &Config) -> Read {
    let Some(m) = AGE_BOUND_RE.at(text, 0) else { return Ok(None) };
    let ago = p_ago(m.name("ago").unwrap_or(""), cfg)?;
    let Some((count, unit)) = ago.and_then(|a| Some((a.count?, a.unit?))) else {
        return Ok(None);
    };
    let limit = m.name("limit").unwrap_or("").to_lowercase();
    let longer = LONGER.is_in(&limit);
    let negated = NEGATED.starts(&limit);
    let modifier = if limit.ends_with("least") || limit.ends_with("most") || negated {
        // The day itself is in: "at least", "no less than"; "at most", "no more than".
        if longer != negated { Mod::Until } else { Mod::Since }
    } else if longer {
        Mod::Before
    } else {
        Mod::After
    };
    let (shift, modifier) = (Some((-count, unit)), Some(modifier));
    Ok(Some(Spec { direction: 0, shift, modifier, ..Spec::new(Kind::DayKeyword) }))
}

pattern! { WEEKEND_RE = "{WEEKEND}" }

/// The `count`-th last, or next, of a unit, a weekday or a weekend.
fn nth_named(word: &str, count: i64, direction: i64) -> Option<Spec> {
    let low = word.to_lowercase();
    let away = count * direction;
    if let Some(day) = number_of(WEEKDAYS, &low) {
        return Some(Spec { index: Some(day), direction: away, ..Spec::new(Kind::Weekday) });
    }
    if WEEKEND_RE.is_all(&low) {
        return Some(Spec { direction: away, ..Spec::new(Kind::Weekend) });
    }
    let unit = unit_of(&low).filter(|&u| u != Grain::Day);
    unit.map(|_| Spec { count: Some(count), unit, direction, ..Spec::new(Kind::Ago) })
}

pattern! { ONE_BUT (i) = r"\s*(last|next)\s+(\S+)\s+but\s+(\w+)" }

/// "last month but one", "next week but one", "last quarter but two". REGRESSION: "but one" was
/// dropped, and the answer was last month.
pub fn p_but_one(text: &str, _: &Config) -> Read {
    let Some(m) = ONE_BUT.at(text, 0) else { return Ok(None) };
    let Some(skipped) = m.get(3).and_then(word_to_int) else { return Ok(None) };
    let last = m.get(1).unwrap_or("").to_lowercase() == "last";
    Ok(nth_named(m.get(2).unwrap_or(""), skipped + 1, if last { -1 } else { 1 }))
}

pattern! { ONE_BEFORE (i) = r"\s*(?:the\s+)?(\S+)\s+(before|after)\b" }

/// "the weekend before last", "the Friday after next". REGRESSION: "the weekend before last" was the
/// one to come, at full confidence.
pub fn p_day_before_last(text: &str, _: &Config) -> Read {
    let Some(m) = ONE_BEFORE.at(text, 0) else { return Ok(None) };
    let before = m.get(2).unwrap_or("").to_lowercase() == "before";
    Ok(nth_named(m.get(1).unwrap_or(""), 2, if before { -1 } else { 1 }))
}

/// "two Fridays ago" is the Friday before last, "two weekends from now" the one after next.
pub fn p_days_ago(text: &str, _: &Config) -> Read {
    let Some(m) = DAYS_AGO_RE.at(text, 0) else { return Ok(None) };
    let count = m.name("count").and_then(word_to_int).filter(|&n| n != 0);
    let Some(count) = count else { return Ok(None) };
    let on = m.name("way").unwrap_or("").to_lowercase() == "from";
    Ok(nth_named(m.name("day").unwrap_or(""), count, if on { 1 } else { -1 }))
}

/// "the last 3 Mondays", from the first of them to the last. The days between are not meant, which
/// no one range can say, so the pipeline flags it.
pub fn p_last_days(text: &str, _: &Config) -> Read {
    let Some(m) = LAST_DAYS_RE.at(text, 0) else { return Ok(None) };
    let count = m.name("count").and_then(word_to_int).filter(|&n| n != 0);
    if count.is_none() {
        return Ok(None);
    }
    let way = direction_of(m.name("way").unwrap_or(""));
    Ok(nth_named(m.name("day").unwrap_or(""), 1, way).map(|nearest| Spec { count, ..nearest }))
}

pattern! { BUSINESS_DAYS_RE (i) = "{BUSINESS_DAYS}" }

/// "2 to 3 weeks ago" runs from three weeks ago to two; "5 or 6 days ago" is two days. REGRESSION:
/// the first number was dropped, and it was three weeks ago alone.
pub fn p_span_ago(text: &str, cfg: &Config) -> Result<Option<Parts>> {
    let Some(m) = SPAN_AGO_RE.at(text, 0) else { return Ok(None) };
    let count = |name: &str| m.name(name).and_then(word_to_int);
    let (Some(first), Some(second)) = (count("first"), count("second")) else { return Ok(None) };
    let unit = m.name("unit").unwrap_or("");
    let way = strip(m.name("way").unwrap_or("from now"));
    let read = |n: i64| {
        let phrase = format!("{n} {unit} {way}");
        if BUSINESS_DAYS_RE.is_all(unit) {
            p_business_ago(&phrase, cfg)
        } else if way.to_lowercase().ends_with("now") {
            p_in_future(&phrase, cfg)
        } else {
            p_ago(&phrase, cfg)
        }
    };
    let first_ends = m.name_span("first").map_or(0, |s| s.1);
    let second_at = m.name_span("second").map_or(0, |s| s.0);
    if first >= second {
        // "room 12 or 3 weeks ago": two numbers that are no span. The one with the unit is read.
        return Ok(read(second)?.map(|alone| vec![(alone, second_at, text.len())]));
    }
    let (Some(near), Some(far)) = (read(first)?, read(second)?) else { return Ok(None) };
    // A span runs from the longer ago.
    let either = m.name("gap").unwrap_or("").to_lowercase().contains("or");
    let as_written = either || way.to_lowercase().starts_with("from");
    let (one, other) = if as_written { (near, far) } else { (far, near) };
    Ok(Some(vec![(one, 0, first_ends), (other, second_at, text.len())]))
}

pattern! { EITHER_HALF_LIST_RE (i) = "{EITHER_HALF_LIST}" }

/// Both halves of "H1 and 2 of 2024". REGRESSION: "2 of 2024" was the 2nd of January.
pub fn p_half_list(text: &str, cfg: &Config) -> Result<Option<Parts>> {
    let Some(end) = EITHER_HALF_LIST_RE.end_at(text, 0) else { return Ok(None) };
    let of = &text[end..];
    let (first, second) = (p_half(&format!("H1 {of}"), cfg)?, p_half(&format!("H2 {of}"), cfg)?);
    let (Some(first), Some(second), Some(one)) = (first, second, text.find('1')) else {
        return Ok(None);
    };
    Ok(Some(vec![(first, 0, one + 1), (second, end - 1, text.len())]))
}

pattern! { EACH_NUMBER = r"\d{{1,2}}" }

/// Each period of "2025 Q2 and 3" and "2025 week 2 and 3". REGRESSION: the first was read and the
/// rest dropped, at full confidence.
pub fn p_year_then_list(text: &str, cfg: &Config) -> Result<Option<Parts>> {
    let Some(m) = LIST_AT_THE_END.search(text, 0) else { return Ok(None) };
    let year = strip(&text[..m.start()]);
    let unit = m.name("unit").unwrap_or("").to_lowercase();
    let (at, end) = m.name_span("numbers").unwrap_or((0, 0));
    let mut parts = Parts::new();
    for n in EACH_NUMBER.all(&text[at..end]) {
        let index = number(n.whole());
        let one = if unit.starts_with('w') {
            let kind = week_kind(text, cfg);
            let index = index.filter(|&i| is_week_of(kind, i));
            index.map(|_| Spec { year: number(year), index, ..Spec::new(kind) })
        } else {
            let letter = if unit.starts_with('h') { 'H' } else { 'Q' };
            p_labelled_period(&format!("{year} {letter}{}", index.unwrap_or(0)), cfg)?
        };
        let Some(one) = one else { return Ok(None) };
        parts.push((one, if parts.is_empty() { 0 } else { at + n.start() }, at + n.end()));
    }
    Ok(Some(parts))
}
