#![allow(unused_imports)] // until the readers are here
use crate::rules::idioms::NO_QUANTITY_BEFORE;
use crate::text::Text;
use crate::text::{any_of, joined, pattern, text};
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
