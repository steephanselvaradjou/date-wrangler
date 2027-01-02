//! Words beside a date that make its answer another period, where no rule reads them: a limit
//! ("more than 2 weeks from now"), an exclusion ("2025 except December"), some of its days
//! ("Mondays in March"), and a count from something unread ("2 days before the launch").

use crate::connectors::Raw;
use crate::pattern::{Groups, Pattern};
use crate::rules::idioms::NO_QUANTITY_BEFORE;
use crate::spec::{Kind, Spec};
use crate::text::{after, back, before, joined, one_spaced, part, strip, Text};
use crate::types::Grain;
use crate::vocab::{
    ANY_OF_MONTH_NAMES, ANY_OF_UNIT_WORDS, ANY_OF_WEEKDAYS, BUSINESS_DAYS as BIZ, COUNT_WORDS,
};
use crate::vocab::{CARDINALS, WEEKDAY_DISPLAY};

text! { COUNT = r"(?:\d{{1,4}}|{COUNT_WORDS})" }
pub static DAY_NAMES: Text =
    Text::new(|| joined(WEEKDAY_DISPLAY, "|", |day| day.to_ascii_lowercase()));

text! {
    /// Days picked out of a period: "Mondays", "weekdays", "business days".
    SOME_DAYS = "(?:(?:{DAY_NAMES}|weekday|weekend)s|{BIZ})"
}
text! {
    /// After "3 months before", words that carry the sentence on and are not what it counts from.
    GOES_ON =
        "(?:and|or|vs|versus|v/s|was|were|is|are|had|has|have|but|to|in|on|at|for|than|with|by"
        r"|compared|against|as|now|also|too|again|so|then|only)\b"
}
pattern! {
    COUNTS_FROM_SOMETHING (i) =
        r#"(?:\b(?:before|after)\0[^\S\r\n]+(?!{GOES_ON})['\"\u201c\u2018(]?[a-z\d]"#
        r"|\bprior\0\s+to\s+[a-z]|\b(?:earlier|later)\0\s+than\s+[a-z]|\bahead\0\s+of\s+[a-z])"
}
pattern! {
    /// Near one of these an age is a living thing's, in any unit.
    YOUNG (i) =
        r"\b(?:bab(?:y|ies)|infants?|newborns?|toddlers?|kids?|child(?:ren)?|pupp(?:y|ies)|pups?"
        r"|kittens?|cal(?:f|ves)|lambs?|animals?|patients?|he|she|son|daughter)\b"
}
pattern! {
    /// "Must be at least 8 weeks old": of whom, it does not say.
    MUST_BE (i) = r"\b(?:must|should|has\s+to|have\s+to)\s+be\s$"
}
pattern! {
    /// And near one of these, in years.
    PEOPLE (i) =
        r"\b(?:(?:user|customer|client|member|person|employee|student|applicant|candidate|driver"
        "|visitor|guest|player|adult|teenager|voter|resident|parent|boy|girl)s?"
        r"|people|men|women|man|woman|anyone|everyone|someone|those|who)\b"
}
pattern! {
    /// In years it is most often somebody's age, unless it is said of something kept.
    KEPT (i) =
        r"\b(?:(?:record|file|document|doc|invoice|order|ticket|account|log|backup|email|message|post"
        "|transaction|payment|loan|lead|contract|row|item|asset|case|claim|job|build|commit|issue"
        "|photo|image|snapshot|statement|receipt|bill|debt|balance|report|version|archive"
        "|session|subscription|partition|table|event|request|note)s?"
        r"|data|documentation|entry|entries|policy|policies|branch(?:es)?|anything|everything|created|dated|delete|remove|purge)\b"
}
text! {
    A_FIGURE =
        "(?:sales|revenue|turnover|profit|margin|income|expenses?|spend(?:ing)?|costs?|bookings"
        r"|billings|refunds|returns|arr|mrr|gmv|dau|wau|mau|(?:active\s+)?(?:users|customers)|active"
        "|sign-?ups|churn|retention|engagement|traffic|sessions|visits|(?:page)?views|impressions"
        "|clicks|conversions?|installs|downloads|transactions|orders|tickets|leads|deals|growth"
        "|usage|volume|demand|uptime|latency|errors|incidents|average|avg|mean|total|sum|count|rate"
        "|trend|performance|rolling|trailing)"
}
text! { A_CODE = r"(?:ttm|ltm|[tl]\d{{1,3}}[dwmqy])" }
text! { VERSUS = r"(?:vs\.?|versus|against|compared\s+(?:to|with))" }
pattern! {
    FIGURE_BEFORE (i) =
        r"\b(?:{A_FIGURE}\s?[\s(,:]\s?(?:(?:in|for|over|during|of|by)\s)?(?:the\s)?(?:last\s)?"
        r"|{A_CODE}\s{VERSUS}\s)$"
}
pattern! { FIGURE_AFTER (i) = r"\s(?:{A_FIGURE}|{VERSUS}\s{A_CODE})\b" }
pattern! {
    /// And no name of a thing next: "orders for L30D brackets".
    NO_THING_AFTER (i) =
        r"\s*(?:$|[^\w\s-]|\n|(?:and|or|by|for|in|from|to|per|with|where|only|is|was|are|were"
        r"|{VERSUS})(?!\w))"
}
pattern! {
    /// A match that is a count: "3 weeks ago", "2 weeks from now", "3 days before 15 March".
    IS_A_COUNT (i) =
        r"{COUNT}\s+(?:(?:{ANY_OF_UNIT_WORDS}|{BIZ})\b"
        r"|(?:{ANY_OF_WEEKDAYS}|weekend|wknd)s?\s+(?:ago|from\s+now)\b)"
}
/// "over" after these is the verb's: "she took over 2 years ago".
pub static VERBS_OVER: Text = Text::new(|| {
    let verbs = [
        "took", "taken", "take", "handed", "turned", "moved", "carried", "passed", "changed",
        "switched", "crossed", "went", "came", "got", "ran", "run", "rolled", "signed", "pulled",
        "fell", "won", "knocked", "started", "was", "is", "were", "all", "game", "gone", "brought",
        "bought", "left", "left it", "going", "it",
    ];
    joined(verbs, "", |w| format!(r"(?<!\b{w}\s)"))
});

pattern! {
    LIMIT_BEFORE (i) =
        r"\b(?:{NO_QUANTITY_BEFORE}(?:more|less|fewer)\s+than|at\s+least|at\s+most"
        r"|(?:older|newer|younger|more\s+recent)\s+than"
        r"|{VERBS_OVER}(?:over|under))\s$"
}
text! {
    /// "2 to 3 weeks from 1 April", "5 or 6 days after it": the first number was dropped. And the
    /// thousand of "a thousand and five days ago", which was five.
    NUMBER = r"(?:\d{{1,3}}|(?!an?\b){COUNT_WORDS})"
}
pattern! {
    FIRST_OF_TWO (i) =
        // Not "invoice 77 - 2 weeks ago", nor "he is 45 and 2 years ago he moved".
        r"(?:\b{NUMBER}(?:[-\u2013]|\s(?:to|or)\s)|^\s*{NUMBER}\s[-\u2013]\s)$"
        r"|\b(?:hundred|thousand)(?:\s+and)?\s$"
}
pattern! {
    /// "within 5 business days from 3 March", "the 2 weeks from 1 April": all of the days up to
    /// the one it was read as.
    A_STRETCH_BEFORE (i) = r"\b(?:within|up\s+to|the|first|next|last)\s$"
}
pattern! {
    A_STRETCH (i) = r"{COUNT}\s+\S+(?:\s+\S+)?\s+(?:from|following|past|before|after)\s+(?!now\b|today\b)"
}
pattern! { WITHIN_BEFORE (i) = r"\b(?:within|up\s+to)\s$" }
pattern! {
    /// "aren't older than 90 days", "not placed more than 30 days ago": the other side of it.
    IS_A_LIMIT (i) = r"(?:more|less|fewer|older|newer|younger|over|under|well|just|slightly|at\s+(?:least|most))\b"
}
pattern! { NOT_BEFORE (i) = r"(?:\b(?:not|never|cannot)|n['\u2019]t)\s(?:\w+\s)?$" }
text! {
    /// "sales excluding March", "every month but March", "all but Q1".
    LEAVES_OUT = r"(?:excluding|excl\.?|except(?:ing)?|apart\s+from|aside\s+from|other\s+than)"
}
pattern! {
    LEFT_OUT_BEFORE (i) =
        // "outside in March" is where they were, not what is left out.
        r"\b(?:outside(?:\s+of)?\s|(?:{LEAVES_OUT}(?:\s+for)?|without"
        r"|(?:everything|anything|all|(?:every|any)\s+[a-z]+)\s+but|but\s+not)"
        r"\s(?:(?:in|for|on|during)\s)?)(?:the\s)?$"
}
pattern! {
    /// "but not until June", "except since March": a bound, not what is left out.
    IS_BOUNDED (i) = r"(?:until|till|since|before|after|by|from)\b"
}
pattern! {
    /// "last month except Monday", "2025 excluding December": some of the period is taken out of
    /// it. Not "2025 excluding VAT", which takes out no days.
    LEAVES_OUT_AFTER (i) =
        r"[\s,(]{{0,3}}{LEAVES_OUT}\s+(?:(?:for|in|on|the|all|public|bank)\s+){{0,3}}"
        "(?:(?:{ANY_OF_MONTH_NAMES}|(?:{DAY_NAMES}|weekend|weekday)s?|holidays|today|yesterday"
        r"|[qh]\s*[1-4]|(?:19|20)\d{{2}})\b(?!\s+(?:pay|rates?)\b)"
        // A day, not "3rd-party sales" or "1st line support".
        r"|\d{{1,2}}(?:st|nd|rd|th)(?=\s*(?:$|[.,;:)!?&])"
        r"|\s+(?:of|and|or|to|{ANY_OF_MONTH_NAMES})\b)"
        r"|(?:first|last|this)\s+(?:\w+\s+)?(?:day|week|month|quarter)s?\b)"
}
pattern! { LEAVES_OUT_GAP (i) = r"[\s,(]{{0,3}}{LEAVES_OUT}\s+(?:(?:for|in|the)\s+){{0,2}}$" }
pub static NOT_COUNTED: Text = Text::new(|| {
    let words =
        [r"how\smany", r"number\sof", r"count\sof", r"couple\sof", "total", "few", "several"];
    let numbers = CARDINALS.iter().map(|c| c.0).filter(|w| !["a", "an"].contains(w));
    let not = joined(words.into_iter().chain(numbers), "", |w| format!(r"(?<!\b{w}\s)"));
    format!(r"(?<!\d\s){not}")
});

pattern! {
    /// "Mondays in March", "weekdays last week", "every Monday in March": not all of March. But
    /// "how many Mondays in March" asks about all of it, and "took 5 business days in March".
    SOME_DAYS_BEFORE (i) =
        r"\b(?:{NOT_COUNTED}{SOME_DAYS}"
        r"|(?:every|each)\s+(?:other\s+)?(?:{DAY_NAMES}|weekday|weekend|{BIZ})"
        r"|(?:first|last|final)\s+{COUNT}\s+(?:{DAY_NAMES}|weekend)s)"
        r"\s(?:(?:in|of|during|for|over|from|throughout)\s)?(?:the\s)?$"
}
pattern! { SOME_DAYS_AFTER (i) = r"(?:'s)?\s+(?:on\s+)?{SOME_DAYS}\b" }
text! {
    /// "3 quarters of 2025", "last year 3 quarters": some of the year, and it does not say which.
    SOME_QUARTERS = r"\b\d{{1,2}}\s*(?:quarters|qtrs|halves)"
}
pattern! { SOME_QUARTERS_BEFORE (i) = r"{SOME_QUARTERS}\s(?:(?:in|of|during)\s)?(?:the\s)?$" }
pattern! { SOME_QUARTERS_AFTER (i) = r"(?:'s)?\s+{SOME_QUARTERS}\b" }
text! {
    A_YEAR = r"(?:(?:19|20)\d{{2}}(?:[-/]\d{{2,4}})?|(?:\w+\s+){{0,3}}year|(?:\w+\s+)?[fc]\.?y\.?[\s'\d/-]*)"
}
pattern! {
    /// Or a bound the count is measured to, "3 quarters up to March 2025".
    OPENS_WITH_A_YEAR (i) = r"(?:{A_YEAR}|up\s+to|through|thru|until|till)(?!\w)"
}
pattern! { ENDS_WITH_A_YEAR (i) = r"\b{A_YEAR}$" }
pattern! {
    /// "3 weeks after last month", "5 business days from March 2026": moved by a count that
    /// could not be put on it.
    COUNT_BEFORE (i) =
        r"\b{COUNT}\s+(?:(?:{ANY_OF_UNIT_WORDS}|{BIZ}|weekdays?)\s+)"
        r"(?:before|after|from|following|prior\s+to)\s(?:the\s)?$"
}
pattern! { COUNT_THEN_A_BOUND (i) = r"\b{COUNT}\s+(?:(?:{ANY_OF_UNIT_WORDS}|weekday)s?|{BIZ})\s$" }
pattern! {
    /// "5 business days from 3 March to 10 March": the dates say it all.
    /// And "within 2 weeks from today", "last 30 days before today" are counted from it as it is.
    HAS_AN_END (is) = r"\w+\s+(?:today|now)$|from\b.*?(?:\b(?:to|until|till|through|thru)\b|[-\u2013])"
}
pattern! { STARTS_AS_A_BOUND (i) = r"(?:before|after|from|prior\s+to)\b" }
pattern! {
    /// "the weekend before the launch", "weekend of the wedding": which weekend, it does not say.
    A_WEEKEND (i) = r"(?:the\s+)?(?:weekend|wknd)"
}
pattern! { NAMED_FROM (i) = r#"\s+(?:before|after|following|of)\s+['\"]?[a-z\d]\w*"# }
text! {
    /// "the Monday before 15 March": a day found from a date, and no bound.
    A_DAY_OR_WEEKEND = "(?:{DAY_NAMES}|weekend|wknd)"
}
pattern! { ENDS_IN_A_DAY (i) = r"\b(?<!last\s)(?<!next\s)(?<!this\s){A_DAY_OR_WEEKEND}\s$" }
pattern! { IS_A_DAY (i) = r"(?:the\s+)?{A_DAY_OR_WEEKEND}$" }
pattern! { THEN_A_DATE (i) = r"\s+(?:before|after)\s+" }
pattern! {
    /// "last week but one of the term", "last fortnight but one": not the last one, or it may not
    /// be. "Last week but one or two were late" is.
    LAST_ONE (i) = r"(?:the\s+)?(?:(?:last|next|previous|prior|past|coming)\s|\w+\s+before\s+last$)"
}
pattern! {
    BUT_ONE_AFTER (i) =
        r"\s+but\s+(?:one|two|three)(?:\s+(?:of|in|for|from|at|on|with|and|is|was)\b"
        r"|'s\b|\s*(?:$|[\n.,;:!?)]))"
}
pattern! {
    /// "We closed every ticket last week but one": skipped by "one" may be a ticket.
    ENDS_BUT_ONE (i) = r"\bbut\s+(?:one|two|three)$"
}
pattern! {
    ALL_OF_THEM (i) = r"\b(?:all|each|every(?:one|body|thing)?|any(?:one|body|thing)?|none|nobody|nothing)\b"
}
pattern! {
    /// "within 2 weeks after the launch", "the last 2 weeks before the launch": counted from the
    /// launch, not from today.
    A_WINDOW (i) = r"within\s|(?:the\s+)?(?:last|next)\s+{COUNT}\s"
}
pattern! { WINDOW_FROM (i) = r"\s+(?:before|after|from)\s+(?:the|our|my|your|their)\b" }
pattern! { WINDOW_FROM_A_DATE (i) = r"\s+(?:before|after|from)\s+(?!today\b|now\b)" }
pattern! {
    /// Between the members of a list, which share the words before it: "excluding March and
    /// April", "Mondays in March, April and May".
    LISTED (i) = r"\s*(?:,\s*(?:(?:and|or)\s)?|(?:and|or)\s|&\s)\s*(?:the\s)?"
}
pattern! {
    /// "Excluding March, April beat it": opening the sentence, it is done at the comma, where
    /// more words follow. "Excluding March, April." is a list.
    OPENS_LEFT_OUT (i) = r"(?:^|[\n.;:!?]\s*){LEAVES_OUT}\s[^,]*$"
}
pattern! { MORE_WORDS (i) = r"\s+[a-z]" }
pattern! {
    /// "Mondays in March, April was normal": April is what the next words are about.
    THEN_A_VERB (i) =
        r"\s+(?:is|was|are|were|has|had|have|will|did|does|saw|beat|rose|fell|grew|dropped|went|came"
        r"|looks?|looked)\b"
}
pattern! { SOME_OF_A_YEAR (i) = r"\s*,\s*\d{{1,2}}\s+of\s+$" }

/// How much text either side is looked at: enough for the longest phrase above.
pub const REACH: usize = 48;

/// Whether `raw` is a count from what follows it, which no date was read from: "2 days before the
/// launch". A count from a date is joined to it before this is asked.
pub fn counts_from_something_unread(raw: &Raw, text: &str) -> bool {
    if !matches!(raw.rule, "ago" | "business_ago") {
        return false;
    }
    // The mark is where the match ends: only its own last word may point on.
    let said = &text[back(text, raw.end, 8).max(raw.start)..raw.end];
    COUNTS_FROM_SOMETHING.is_in(&format!("{said}\0{}", after(text, raw.end, 24)))
}

/// Where the last match of `pattern` ends.
fn last_end(pattern: &Pattern, text: &str) -> Option<usize> {
    pattern.all(text).last().map(Groups::end)
}

fn is_done(rest: &str) -> bool {
    rest.trim_matches([' ', '.', '!', '?']).is_empty()
}

/// Whether "older than 18 years" says how old somebody is, and names no date.
///
/// The nearest word says whose age it is: the records of "patient records older than 7 years", and
/// the users of "accounts of users older than 18 years".
pub fn is_someones_age(raw: &Raw, text: &str) -> bool {
    if raw.rule != "older_than" {
        return false;
    }
    let before = before(text, raw.start, REACH);
    let kept = last_end(&KEPT, before);
    if last_end(&YOUNG, before) > kept || kept.is_none() && MUST_BE.is_in(before) {
        return true;
    }
    if raw.spec.shift.is_none_or(|(_, unit)| unit != Grain::Year) {
        return false;
    }
    if kept.is_some() {
        return last_end(&PEOPLE, before) > kept;
    }
    let alone = strip(before).is_empty() && is_done(after(text, raw.end, REACH));
    !alone || ["old", "OLD", "Old"].iter().any(|w| text[..raw.end].ends_with(w))
}

/// Whether "L30D" may be a part, or "L4W" a postcode: it is the last 30 days only by itself or
/// beside a figure, "revenue L30D". Months are left: "L3M" names little else.
pub fn is_a_part_number(raw: &Raw, text: &str) -> bool {
    if raw.rule != "trailing_months" || text[..raw.end].ends_with(['m', 'M']) {
        return false;
    }
    let (before, after) = (before(text, raw.start, REACH), after(text, raw.end, REACH));
    if strip(before).is_empty() && is_done(after) {
        return false;
    }
    if FIGURE_AFTER.starts(after) && !before.ends_with('-') {
        return false;
    }
    !(FIGURE_BEFORE.is_in(before) && NO_THING_AFTER.at(after, 0).is_some())
}

/// For each match, whether the words before the one ahead of it are about it too: April in
/// "excluding March and April". `gaps` is what stands before each match, and `ends` is where each
/// ends.
pub fn shares_its_lead(gaps: &[&str], text: &str, ends: &[usize]) -> Vec<bool> {
    let listed = |(i, gap): (usize, &&str)| i > 0 && LISTED.is_all(*gap);
    let mut shared: Vec<bool> = gaps.iter().enumerate().map(listed).collect();
    // From the end: whether "and" is still to come in the list each is in.
    let mut joined = false;
    for i in (1..gaps.len()).rev() {
        if !shared[i] {
            joined = false;
            continue;
        }
        if joined {
            continue;
        }
        let after = after(text, ends[i], 12);
        let first = (!shared[i - 1]).then(|| before(gaps[i - 1], gaps[i - 1].len(), REACH));
        let link = one_spaced(gaps[i]);
        if link == "," {
            let opens =
                first.is_some_and(|first| OPENS_LEFT_OUT.is_in(first)) && MORE_WORDS.starts(after);
            shared[i] = !(opens || THEN_A_VERB.starts(after));
        } else {
            // "Excluding March, and April was great": two clauses, not a list of two.
            joined = !(first.is_some() && link.starts_with(',') && THEN_A_VERB.starts(after));
            shared[i] = joined;
        }
    }
    shared
}

/// What stands around a match.
pub struct Beside<'t> {
    pub before: &'t str,
    pub after: &'t str,
    /// What stands before the list this one is in, or before it alone.
    pub lead: &'t str,
    /// The match this one touches, if there is one.
    pub day_before: Option<&'t str>,
    /// Whether another match touches its end: "weekend before last week" is two.
    pub then_a_date: bool,
}

/// The words straight before or after `said` that make it another period, if any.
pub fn unread_beside(said: &str, beside: &Beside) -> Option<String> {
    let &Beside { before, after, lead, then_a_date, .. } = beside;
    let found = |g: Option<Groups>| g.map(|g| g.whole().to_string());
    let first = || {
        // What stands beside the match is looked at first where it settles it: most often there
        // is nothing, and looking there is quicker than reading the match.
        let quarters = SOME_QUARTERS_BEFORE.search(before, 0);
        let quarters_after = || SOME_QUARTERS_AFTER.at(after, 0);
        SOME_DAYS_BEFORE
            .search(lead, 0)
            .or_else(|| COUNT_BEFORE.search(before, 0))
            .or_else(|| quarters.filter(|_| OPENS_WITH_A_YEAR.starts(said)))
            .or_else(|| quarters_after().filter(|_| ENDS_WITH_A_YEAR.is_in(said)))
            .or_else(|| limit_before(said, before))
            .or_else(|| LEFT_OUT_BEFORE.search(lead, 0).filter(|_| !IS_BOUNDED.starts(said)))
    };
    let second = || {
        LEAVES_OUT_AFTER
            .at(after, 0)
            .or_else(|| SOME_DAYS_AFTER.at(after, 0))
            .or_else(|| NAMED_FROM.at(after, 0).filter(|_| A_WEEKEND.is_all(said)))
            .or_else(|| {
                let date = then_a_date.then(|| THEN_A_DATE.at(after, 0)).flatten();
                date.filter(|_| IS_A_DAY.is_all(said))
            })
            .or_else(|| {
                let from = if then_a_date { &WINDOW_FROM_A_DATE } else { &WINDOW_FROM };
                from.at(after, 0).filter(|_| A_WINDOW.starts(said))
            })
            .or_else(|| BUT_ONE_AFTER.at(after, 0).filter(|_| LAST_ONE.starts(said)))
            .or_else(|| {
                let any = !before.is_empty() && ENDS_BUT_ONE.is_in(said);
                any.then(|| ALL_OF_THEM.search(before, 0)).flatten()
            })
    };
    let words = found(first()).or_else(|| bound_before(said, beside)).or_else(|| found(second()));
    words.map(|w| w.trim_matches([' ', ',', '(']).to_string())
}

/// "more than" before "2 weeks ago", and "not" before "older than 90 days".
fn limit_before<'t>(said: &str, before: &'t str) -> Option<Groups<'t>> {
    if before.is_empty() {
        return None;
    }
    let count = || {
        if !IS_A_COUNT.starts(said) {
            return None;
        }
        LIMIT_BEFORE.search(before, 0).or_else(|| FIRST_OF_TWO.search(before, 0)).or_else(|| {
            let stretch = A_STRETCH.starts(said);
            if stretch { &A_STRETCH_BEFORE } else { &WITHIN_BEFORE }.search(before, 0)
        })
    };
    count().or_else(|| NOT_BEFORE.search(before, 0).filter(|_| IS_A_LIMIT.starts(said)))
}

/// The count, or the day, that a match which is a bound is measured from: "3 weeks" before "after
/// last month".
fn bound_before(said: &str, beside: &Beside) -> Option<String> {
    if !STARTS_AS_A_BOUND.starts(said) {
        return None;
    }
    let touching = beside.day_before.map(|day| format!("{day} "));
    let before = touching.as_deref().unwrap_or(beside.before);
    let counted = COUNT_THEN_A_BOUND.search(before, 0).filter(|_| !HAS_AN_END.starts(said));
    let day = || ENDS_IN_A_DAY.search(before, 0).filter(|_| said.starts_with(['a', 'A', 'b', 'B']));
    counted.or_else(day).map(|g| g.whole().to_string())
}

/// Whether what follows a period takes some of it away: "2026 except Q1".
pub fn leaves_some_out(after: &str) -> bool {
    LEAVES_OUT_AFTER.starts(after)
}

/// Give a period with no year the one said beside it: the Q1 of "2026 except Q1" is 2026's, and so
/// is the Q3 of "in Q3, 5 of 2026 stores closed". Not of "in Q3, 5 of the 2024 intake", which says
/// which intake and not when.
///
/// `is_a_year` tells a year from a count: "we sold 2000 except in March".
pub fn years_from_what_is_beside(raws: &mut [Raw], text: &str, is_a_year: impl Fn(&Raw) -> bool) {
    let year_of =
        |to: &Spec, from: &Spec| Spec { year: from.year, basis: to.basis.or(from.basis), ..*to };
    for k in 1..raws.len() {
        let (a, b) = (raws[k - 1], raws[k]);
        let gap = part(text, a.end, b.start);
        let named =
            matches!(a.spec.kind, Kind::AbsDay | Kind::AbsMonth | Kind::AbsQuarter | Kind::AbsHalf);
        let dated = b.spec.kind == Kind::AbsYear && b.spec.year.is_some();
        if named && dated && !a.spec.names_a_year() && SOME_OF_A_YEAR.starts(gap) {
            raws[k - 1].spec = year_of(&a.spec, &b.spec);
        }
        let a = raws[k - 1];
        if a.spec.year.is_some()
            && !b.spec.names_a_year()
            && !b.spec.is_relative()
            && LEAVES_OUT_GAP.starts(gap)
            && is_a_year(&a)
        {
            raws[k].spec = year_of(&b.spec, &a.spec);
        }
    }
}
