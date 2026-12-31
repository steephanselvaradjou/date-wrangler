#![allow(unused_imports)] // until the readers are here
use crate::vocab::{ANY_OF_FUTURE_WORDS, ANY_OF_MONTH_NAMES, ANY_OF_ORDINALS, ANY_OF_PAST_WORDS, ANY_OF_UNIT_WORDS, ANY_OF_WEEKDAY_NAMES, COUNT_WORDS};
use crate::text::Text;
use crate::text::{any_of, joined, pattern, text};

/// Words a year goes with, before a period it may not be the year of. "vs last year Q1" is last
/// year's where nothing follows it; "compared to last year Q1 showed growth" is about this
/// year's Q1, as is every such sentence, so only `ENDS_THERE` tells them apart.
pub const GO_WITH_A_YEAR: [&str; 17] = [
    "to", "with", "vs", "versus", "than", "over", "from", "against", "on", "like", "unlike",
    "since", "until", "till", "before", "after", "by",
];

text! { MONTH = "{ANY_OF_MONTH_NAMES}" }
text! { ORD = r"(?:{ANY_OF_ORDINALS}|\d{{1,2}}(?:st|nd|rd|th)?)" }
text! { NUM = r"(?:\d{{1,4}}|{COUNT_WORDS})" }
text! {
    /// Not a count put on a day: "1 month from today" is a month on, not fiscal month 1, and
    /// "1 quarter from Friday" is not Q1. REGRESSION: both were read as the period, and "from
    /// today" as a second answer, open-ended.
    NOT_COUNTED_ON = r"(?!\s+(?:from|following|past)\s)"
}
/// Not how many quarters or halves: "3 quarters" is three of them, as "3 months" is, where
/// "3rd quarter" and "3 quarter 2025" are the third. But the 2 of "1 and 2 quarters of 2025"
/// is a number in a list. REGRESSION: "sales fell 3 quarters in a row" was the third quarter.
/// Not how many quarters or halves: "3 quarters" is three of them, as "3 months" is, where
/// "3rd quarter" and "3 quarter 2025" are the third. But the 2 of "1 and 2 quarters of 2025"
/// is a number in a list. REGRESSION: "sales fell 3 quarters in a row" was the third quarter.
pub static NOT_HOW_MANY: Text = Text::new(|| {
    let mut before = vec![];
    for (number, joins) in [
        (r"\b[1-3]", &[" and ", " & ", ", ", ", and "][..]),
        (r"\b(?:q[1-3]|h1)", &[" and ", " & ", ", and "]),
        (r"\b(?:1st|2nd|3rd)", &[" and ", " & ", ", ", ", and "]),
    ] {
        before.extend(joins.iter().map(|join| format!("(?<={number}{join})")));
    }
    format!(r"(?:{}|(?!\d{{1,2}}\s*(?:quarters|qtrs|halves)\b))", before.join("|"))
});

text! {
    /// A count where "a couple of" may stand for one: "a couple of weeks ago", "the last couple
    /// of months", "in a couple of days". Only in those rules -- see vocab.COUPLE.
    COUNT = r"(?:{NUM}|(?:a\s+)?couple\s+of)"
}
text! { UNIT = "{ANY_OF_UNIT_WORDS}" }
text! { PAST = "{ANY_OF_PAST_WORDS}" }
text! { FUTURE = "{ANY_OF_FUTURE_WORDS}" }
text! { DIRWORD = "(?:{PAST}|{FUTURE})" }
text! {
    /// `f\.?y\.?` also covers "F.Y." and "FY."; the separator allows "fy-24" and "FY 24".
    /// A tax year is the fiscal year on the configured calendar, as an assessment year is the
    /// one after it: "tax year 2024-25" is FY2024-25. REGRESSION: "tax" was dropped, and "tax
    /// year 2024", "tax year start 2024" and "this tax year" were read on the calendar year.
    TAX_YEAR = r"tax[\s-]+year"
}
text! {
    /// Hyphened too, as an adjective is: "fiscal-year 2024". REGRESSION: that was the calendar
    /// year 2024, "fiscal" dropped.
    FY_WORD = r"(?:f\.?y\.?|(?:financial|fiscal)[\s-]+year|{TAX_YEAR})"
}
text! {
    /// "fiscal 2024", as US filings write it: the word alone, straight before its year.
    FY_BARE = r"(?:fiscal|financial)(?=\s+'?\d)"
}
text! { CY_WORD = r"(?:c\.?y\.?|calendar[\s-]+year)" }
text! { YEAR_WORD = "(?:{FY_WORD}|{FY_BARE}|{CY_WORD}|year|yr)" }
text! {
    /// A basis said outright in front of a unit: "this fiscal year", "last calendar quarter".
    /// "tax" only in front of a year: "this tax year" is the fiscal year, but a tax day or a tax
    /// quarter is not a fiscal one.
    BASIS_WORD = r"(?:fiscal|financial|calendar|tax(?=[\s-]+(?:years?|yrs?)\b))"
}
text! { SEP = r"[\s-]*" }
text! {
    /// A fiscal year, which may be written with both its calendar years: "FY24", "FY2024-25",
    /// "FY23/24". REGRESSION: the second year was not read after a quarter, so "Q1 FY2024-25"
    /// stopped at FY2024 and came back a year early. Unspaced, and not before a month, so
    /// "FY24 - 15 March" stays a range.
    FY_YEAR =
        r"(?:{FY_WORD}|{FY_BARE}){SEP}'?\d{{2,4}}"
        r"(?:[-/]'?\d{{2,4}}(?![\d/])(?![\s,]+(?:of\s+)?{MONTH}\b))?"
}
text! {
    /// A bare two-digit number is never a year -- that is how a day-of-month becomes one.
    MARKED_YEAR = r"(?:{FY_YEAR}|{CY_WORD}{SEP}'?\d{{2,4}})"
}
text! {
    /// A split year with no FY in front: "Q3 2024-25". year_basis decides what it is -- see
    /// parse_year_token. Not before a day or a month, so "15 Mar 2024-15 Apr 2024" stays a range.
    SPLIT_YEAR =
        r"(?:19|20)\d{{2}}[-/]\d{{2}}(?![\d/-])"
        r"(?![\s,]+(?:\d{{1,2}}(?:st|nd|rd|th)?\s+)?(?:of\s+)?{MONTH}\b)"
}
text! {
    /// A year where nothing else can be meant -- after a month, quarter or half. Any four
    /// digits, since "January 2100" is unambiguous. Restricting this to 19xx/20xx meant we
    /// could not read back our own output, and substitute() grew the text on every pass.
    YEAR = r"(?:{FY_YEAR}|(?:{CY_WORD}|year){SEP}'?\d{{2,4}}|'\d{{2}}|{SPLIT_YEAR}|\d{{4}})"
}
text! {
    /// A year or a run of two -- "2015", "2015-16", "2015/2016" -- as a season is named by.
    YEAR_RUN = r"(?:19|20)\d{{2}}(?:\s*[-/]\s*(?:19|20)?\d{{2}})?"
}
text! {
    /// Words that make the years before or after them a name: "the 2015-16 season".
    SEASON_WORD = r"(?:season|academic\s+year|school\s+year|session)"
}
text! {
    /// Up to two words naming whose season it is -- "the 2015-16 NBA season", "the 2015-16 flu
    /// season" -- but not a word that ties the years to something else: "2015-16 sales by
    /// season" is two years of sales. REGRESSION: the league's season was two calendar years.
    SEASON_OWNER =
        "(?:(?!(?:by|per|and|or|of|in|for|the|a|an|to|vs|versus|with|each|every|this|that"
        r"|than|from|over|across|on|at|since|until|till|through|between|last|next)\b)[a-z]+\s+)"
        "{{0,2}}"
}
text! {
    /// A year standing alone. Here the century is all that separates a date from a
    /// quantity, so "5000" stays a number.
    BARE_YEAR = r"(?:19|20|21)\d{{2}}"
}
text! {
    /// Where a number that could count things counts nothing: at the end, a stop, or a "vs".
    LISTED_ALONE = r"(?=\s*(?:$|[\n\r;)\]?!]|[.,](?!\d))|\s+(?:vs|versus|v/s|against|compared)\b)"
}
text! {
    /// The same, or before a note on it or the end of a span: "vs last year Q1 (audited)", "from
    /// last year Q1 to this year Q1".
    ENDS_THERE = r"(?:{LISTED_ALONE}|(?=\s*[:(]|\s+to\s))"
}
text! {
    /// As `_LISTED_ALONE`, or before words that cannot be counted: "by", "was", "sales".
    COUNTS_NOTHING =
        r"(?:{LISTED_ALONE}|(?=\s*(?:[(:|&]|/(?!\d))|\s+[-\u2013]\s"
        r"|\s+(?:and|or|by|for|with|than|to|through|until|till|onwards?|as|in|on|at|across|from"
        "|is|was|were|has|had|rose|fell|grew|dropped|only|summary|sales|revenues?|profits?|data|figures"
        "|numbers|results|performance|growth|spend|costs?|budget|forecast|actuals|earnings"
        r"|totals?)\b))"
}
text! {
    /// A bare year where digits could count what follows them: only where nothing does, or what
    /// does cannot be counted. "March MTD 2024 sales", but not "March MTD 2000 units".
    YEAR_NOT_A_COUNT = r"{BARE_YEAR}(?![-/.]?\d){COUNTS_NOTHING}"
}
text! {
    /// "last year", "next year", "this year" -- a year named by offset rather than by number.
    /// Without this "Q1 last year" scans as two separate matches and the Q1 keeps the current
    /// year, which is silently wrong rather than merely unrecognised.
    ///
    /// And a fiscal or calendar one: "Q1 last FY", "June of this fiscal year", "H2 of the
    /// financial year". REGRESSION: each was the calendar period with the fiscal year a second,
    /// unrelated date, and "June of this fiscal year" lost June altogether.
    FC_Y = r"[fc]\.?y\.?(?![\w'])(?!\s*(?:-\s*)?'?\d)"
}
text! {
    REL_YEAR =
        r"(?:(?:the\s+)?(?:{DIRWORD}|this|current)\s+(?:(?:{BASIS_WORD}\s+)?year|{FC_Y})"
        r"|the\s+(?:{BASIS_WORD}\s+year|{FC_Y}))"
}
text! {
    /// "the" before a year that is written: "the year 2024", "the financial year 2024-25",
    /// "the calendar year 2024". REGRESSION: only "the year" was taken, and "Q1 of the financial
    /// year 2024-25" was this fiscal year's Q1 beside two calendar years.
    THE_YEAR = r"the\s+(?=year\b|{MARKED_YEAR})"
}
text! {
    /// A marked year may abut ("Q1FY24"); an unmarked one may not, or "Q12024" splits. An
    /// apostrophe may stand in for the space: "may'18", and "June' 2018" as statements write it.
    YEAR_SUFFIX =
        r"(?:\s*{MARKED_YEAR}|\s+(?:of\s+)?(?:{THE_YEAR})?{YEAR}"
        r"|'\s*\d{{4}}\b|'\d{{2}}(?!\d)|\s+(?:of\s+)?{REL_YEAR})?"
}
text! { QWORD = r"(?:quarters?|qtrs?\.?|q)" }
text! { HWORD = "(?:halves|half|h)" }
text! {
    /// Words placing a count relative to now: "3 months ago", "5 years after". Defined once
    /// because the scanning pattern and the parse function have to agree.
    AGO_WORDS = "ago|back|earlier|prior|before|later|hence|after|ahead|out"
}
pattern! {
    /// Patterns a parse function runs on every match it is handed. Built once here rather than
    /// interpolated per call: the f-string is rebuilt and rehashed for the module cache each
    /// time, and these are the innermost loop of scanning.
    WEEKDAY_RE = r"\b({ANY_OF_WEEKDAY_NAMES})\b"
}
pattern! { PAST_RE = r"\s*{PAST}\b" }
pattern! { FUTURE_RE = r"\s*{FUTURE}\b" }
pattern! {
    /// Each run of blanks belongs to the word before it: "'?\s*" after "\s*" tries every split of
    /// the run between the two, and so costs its length squared.
    YEAR_TAIL_RE (i) = r"\s*(?:of\s+)?(?:'\s*)?({YEAR})\s*$"
}
pattern! {
    /// The same, read back: the direction word, and the basis the year states.
    REL_YEAR_TAIL_RE (i) =
        r"\s*(?:of\s+)?(?:(?:the\s+)?(?P<dir>{DIRWORD}|this|current)\s+"
        r"(?:(?P<basis>{BASIS_WORD})\s+)?year"
        r"|(?:(?:the\s+)?(?P<dir2>{DIRWORD}|this|current)|the)\s+"
        r"(?:(?P<basis2>{BASIS_WORD})\s+year|(?P<fc>[fc])\.?y\.?))\s*$"
}
pattern! { OF_RE (i) = r"\bof\b" }
pattern! { YEAR_DIGITS = r"'?(\d{{2,4}})" }
pattern! { SPAN_DIGITS = r"\d\s*[-/]\s*'?\d" }
pattern! {
    /// "2024-25" with nothing in front of it.
    PLAIN_SPLIT = r"(?<![\w'])(?:19|20)\d{{2}}[-/]\d{{2}}(?![\d/-])"
}
text! { WEEKDAY_ALT = "{ANY_OF_WEEKDAY_NAMES}" }
