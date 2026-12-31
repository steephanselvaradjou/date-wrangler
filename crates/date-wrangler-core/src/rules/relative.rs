#![allow(unused_imports)] // until the readers are here
use crate::rules::counted::{EDGE_BIZ, WEEKEND_WORD};
use crate::rules::parts::{BASIS_WORD, COUNTS_NOTHING, DIRWORD, ENDS_THERE, MARKED_YEAR, MONTH, NUM, REL_YEAR, SPLIT_YEAR, WEEKDAY_ALT, YEAR_NOT_A_COUNT, YEAR_SUFFIX};
use crate::rules::periods::{NTH_OF, NTH_TARGET};
use crate::vocab::{ANY_OF_ORDINALS};
use crate::rules::parts::GO_WITH_A_YEAR;
use crate::text::Text;
use crate::vocab::Numbers;
use crate::text::{any_of, joined, pattern, text};

/// How the three days are written: in full, short, and misspelt as often as not.
pub static DAY_WORDS: Numbers = &[
    ("today", 0), ("tdy", 0), ("yesterday", -1), ("yday", -1), ("y'day", -1), ("yest", -1),
    ("ystd", -1), ("tomorrow", 1), ("tmrw", 1), ("tmr", 1), ("2moro", 1), ("2morrow", 1),
    ("tomorow", 1), ("tommorow", 1), ("tommorrow", 1),
];
pub static ANY_OF_DAY_WORDS: Text = Text::new(|| any_of(DAY_WORDS.iter().map(|d| d.0)));

fn day_words(day: i64) -> String {
    any_of(DAY_WORDS.iter().filter(|d| d.1 == day).map(|d| d.0))
}

text! {
    /// The units a run can be measured in, "the first 3 months of", "the last week of".
    SUB_UNIT = "(?:days?|weeks?|wks?|fortnights?|months?|mths?|mnths?|mos?|quarters?|qtrs?)"
}
text! {
    /// An ordinal that says so: a word or a suffixed number. A bare "3" is a count, and "3
    /// months of 2024" must not become "the third month of 2024".
    NTH_STRICT = r"(?:{ANY_OF_ORDINALS}|\d{{1,2}}(?:st|nd|rd|th)|last|final)"
}
/// Counted back from the end: "2nd last", "second to last", "next to last", "penultimate".
/// Not "first to last", nor "from the 2nd to last Monday", which are spans from one to the
/// other; past "fifth to last" a span is the likelier: "the 10th to last day of June". Nor
/// "the 1st and 2nd last Monday", which names two. REGRESSION: "the second to last Monday of
/// June" was a span too, and "the second last Monday" was the last one, at full confidence.
/// Counted back from the end: "2nd last", "second to last", "next to last", "penultimate".
/// Not "first to last", nor "from the 2nd to last Monday", which are spans from one to the
/// other; past "fifth to last" a span is the likelier: "the 10th to last day of June". Nor
/// "the 1st and 2nd last Monday", which names two. REGRESSION: "the second to last Monday of
/// June" was a span too, and "the second last Monday" was the last one, at full confidence.
pub static NOT_FROM: Text = Text::new(|| {
    joined(["from", "between", "day"], "", |lead| {
        format!(r"(?<!{lead}\s)(?<!{lead}\s\s)(?<!{lead}\sthe\s)(?<!{lead}\s\sthe\s)")
    })
});

text! { NTH_BACK = "(?:second|2nd|third|3rd|fourth|4th|fifth|5th)" }
text! {
    FROM_THE_END =
        r"(?:(?<!first\sand\s)(?<!(?:st|nd|rd|th)\sand\s)(?!first\b|1st\b)"
        r"(?:{ANY_OF_ORDINALS}|\d{{1,2}}(?:st|nd|rd|th))[\s-]+last"
        r"|{NOT_FROM}{NTH_BACK}[\s-]+to[\s-]+last"
        r"|next[\s-]+to[\s-]+last|penultimate)"
}
text! {
    /// What may be counted so: a weekday, a day or business day, a week, a month, a quarter.
    END_UNIT =
        r"(?:{WEEKDAY_ALT})\.?|(?:{EDGE_BIZ})?(?:day|date)|{WEEKEND_WORD}|weeks?|wk|month"
        "|mth|quarter|qtr"
}
text! {
    /// Several from one end, "first 3 quarters", or the one there: "last week". Not "first
    /// quarter", which the quarter rule reads and a year is joined to.
    PART =
        r"(?:(?:first|1st|last|final)\s+(?:{NUM}\s+{SUB_UNIT}|day|week|wk|weekend|wknd|fortnight"
        "|month|mth)"
        r"|(?:last|final)\s+(?:quarter|qtr)"
        r"|(?:first|1st|last|final)\s+{EDGE_BIZ}day"
        r"|(?:first|1st|second|2nd|third|3rd|fourth|4th|last|final)\s+(?:{WEEKDAY_ALT}))"
}
text! { FIRST_FEW = r"(?:first|1st)\s+{NUM}\s+(?:months|mths|quarters|qtrs)" }
text! {
    /// Not one word with what follows, nor another period with it: "last year's last week-end",
    /// "last year's last month end", "last year's first week June", "... first week of June".
    A_WHOLE_PART = r"\b(?!-\w|\s+(?:of|in|{MONTH}|end(?:s|ed|ing)?)\b)"
}
pub static YEAR_ALONE_BEFORE: Text = Text::new(|| {
    let words = GO_WITH_A_YEAR.iter().chain(&[r"vs\."]);
    joined(words, "", |word| format!(r"(?<!\b{word} )"))
});

/// A bare year only where a year is what comes next: at the start of a line, after "in" or
/// "vs", or after what is reported, "Revenue 2025 first 3 quarters". Anywhere else it may be a
/// price, a room or a version: "Salary 2040 first 3 months", "Office 2016 first 3 months".
/// A bare year only where a year is what comes next: at the start of a line, after "in" or
/// "vs", or after what is reported, "Revenue 2025 first 3 quarters". Anywhere else it may be a
/// price, a room or a version: "Salary 2040 first 3 months", "Office 2016 first 3 months".
pub static A_YEAR_COMES_NEXT: Text = Text::new(|| {
    let words = GO_WITH_A_YEAR.iter().chain(&[
        r"vs\.", "in", "for", "during", "and", "or", "sales", "revenue", "revenues", "profit",
        "profits", "growth", "results", "performance", "earnings", "figures", "actuals",
        "forecast",
    ]);
    format!(r"(?:(?<![^\n])|{})", joined(words, "|", |word| format!(r"(?<=\b{word} )")))
});

text! { LIKELY_YEAR = "(?=20[1-4])" }
text! {
    YEAR_THEN_PART =
        r"(?:(?:{MARKED_YEAR}|{REL_YEAR})[ \t]+{FIRST_FEW}{A_WHOLE_PART}"
        r"|{A_YEAR_COMES_NEXT}{LIKELY_YEAR}20\d{{2}}[ \t]+{FIRST_FEW}"
        r"(?:{COUNTS_NOTHING}|(?=\s+are\b)))"
}
/// "my first 3 months this year" are not January to March, nor "the baby's".
/// "my first 3 months this year" are not January to March, nor "the baby's".
pub static NOBODYS: Text = Text::new(|| {
    let theirs = ["my", "your", "his", "her", "its", "our", "their"];
    format!(r"(?<!'s ){}", joined(theirs, "", |word| format!(r"(?<!\b{word} )")))
});

text! {
    /// A part with the period it is in named first, "last year's first 3 quarters", "FY25 first 3
    /// months"; or a year straight after it, "first 3 quarters 2025". Not "May's first day" or
    /// "April's last week", where that may be somebody, unless with a year; nor months of a month.
    /// With no "'s" only the first few, since "last 2 quarters" may be counted from today.
    ///
    /// Nearly every word can open one, so it looks first for the word each of them has.
    PART_OF_NAMED =
        r"\b(?=[^\n]{{0,60}}?(?:\bfirst\b|\b1st\b"
        r"|'s[ \t]+(?:last|final|second|2nd|third|3rd|fourth|4th)\b))"
        r"(?:(?!{MONTH}'s\s+\w+\s+(?:{NUM}\s+)?(?:month|mth|quarter|qtr)"
        r"|(?:may|april|june|jan|august)'s\s){NTH_TARGET}'s[ \t]+{PART}{A_WHOLE_PART}"
        r"|(?<!\bthe )(?:{YEAR_ALONE_BEFORE}{YEAR_THEN_PART}|{YEAR_THEN_PART}{ENDS_THERE})"
        r"|{NOBODYS}(?:the\s+)?{FIRST_FEW}[ \t]+"
        r"(?:{MARKED_YEAR}|{SPLIT_YEAR}|{LIKELY_YEAR}{YEAR_NOT_A_COUNT}|{REL_YEAR})\b)"
}
text! {
    /// "the first quarter of H1", "H2 2025's last quarter": a half has two.
    ONE_OF_TWO = "(?:first|1st|second|2nd|last|final)"
}
text! { A_HALF = r"h\s*[12](?!\d){YEAR_SUFFIX}(?!\s*-\s*\d{{2}}(?!\d))" }
text! {
    QUARTER_OF_HALF =
        r"\b(?:(?:the\s+)?{ONE_OF_TWO}\s+(?:quarter|qtr){NTH_OF}{A_HALF}"
        r"|{A_HALF}'s[ \t]+{ONE_OF_TWO}\s+(?:quarter|qtr))\b"
}
pub static YESTERDAY: Text = Text::new(|| day_words(-1));

pub static TOMORROW: Text = Text::new(|| day_words(1));

text! {
    /// The year back in "same month last year", "same quarter of last year", "same month a year
    /// ago", "same month LY" -- and a fiscal one: "same quarter last FY", "same quarter of the
    /// previous fiscal year". The direction word is captured; the others are a year back.
    SAME_YEAR_BACK =
        r"(?:of\s+)?(?:(?:the\s+)?(?P<dir>{DIRWORD})\s+(?:(?P<ybasis>{BASIS_WORD})\s+)?"
        r"(?:year|(?P<fy>f\.?y))|a\s+year\s+ago|ly|py)\b"
}
text! {
    /// Units counted back from the one in progress: "the second last month" is the month before
    /// last. Not a day: "the second last day" is of something.
    BACK_UNIT = "(?:week|wk|month|mth|quarter|qtr|year|yr)"
}
/// Only where the words can mean nothing else: "she came second last month" and "we came
/// second to last year's champion" are last month and last year, "next to last month" is
/// beside it, and "he won the first and the second last year" is last year too.
/// Only where the words can mean nothing else: "she came second last month" and "we came
/// second to last year's champion" are last month and last year, "next to last month" is
/// beside it, and "he won the first and the second last year" is last year too.
pub static NOT_A_RANKING: Text = Text::new(|| {
    joined(["and", "was", "were", "is", "are", "be"], "", |w| format!(r"(?<!\b{w}\s)"))
});

text! {
    UNITS_BACK =
        r"(?:{NOT_A_RANKING}the\s+{NTH_BACK}[\s-]+last"
        r"|{NOT_FROM}{NOT_A_RANKING}the\s+{NTH_BACK}[\s-]+to[\s-]+last"
        "|{NTH_BACK}(?:-last|-to-last)"
        r"|(?<![^\n]){NTH_BACK}\s+(?:to\s+)?last"
        // "put it next to last month" is beside it, but "sales for next to last month" is not.
        r"|{NOT_A_RANKING}the\s+next[\s-]+to[\s-]+last|next-to-last"
        r"|(?:(?<=\bfor\s)|(?<=\bin\s)|(?<=\bof\s)|(?<=\bduring\s))next\s+to\s+last"
        r"|(?<![^\n])next\s+to\s+last(?=\s+\w+\s*(?:$|\n)))"
}
text! {
    /// Not "the second last week of June", counted in June; nor "the second last month-end", a
    /// day or two of it; nor "second to last year's winner".
    UNITS_BACK_END = r"(?![\s-]*end\b|\s+(?:of|in)\b)"
}
