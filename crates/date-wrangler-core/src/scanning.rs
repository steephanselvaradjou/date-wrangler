#![allow(unused_imports)] // until the readers are here
use crate::rules::parts::GO_WITH_A_YEAR;
use crate::rules::parts::{ENDS_THERE, MARKED_YEAR, REL_YEAR};
use crate::rules::relative::NTH_STRICT;
use crate::text::Text;
use crate::text::{any_of, joined, pattern, text};
use crate::vocab::ANY_OF_WEEKDAY_NAMES;

text! {
    /// A unit or weekday an ordinal counts: what follows the "3rd" of "3rd weeks of January".
    COUNTED_UNIT =
        "(?:days?|weeks?|wks?|fortnights?|months?|mths?|mnths?|quarters?|qtrs?|halves|halfs?"
        "|weekends?|wknds?|{ANY_OF_WEEKDAY_NAMES}s?)"
}
pattern! {
    /// A match that opens with an ordinal and its unit: "3rd weeks of January", "the second
    /// quarter of 2024", "last Mondays of March". The ordinal's place, and what follows it.
    ORDINAL_LED (is) = r"(?:the\s+)?({NTH_STRICT})(\s+({COUNTED_UNIT})\b.*)$"
}
pattern! {
    /// An ordinal listed just before one: "the 2nd and ", "first, ", "the 2nd week and the ",
    /// "the 2nd to ".
    ORDINAL_BEFORE (i) =
        r"(?<!\w)(?:the\s+)?({NTH_STRICT})(?:\s+({COUNTED_UNIT}))?"
        r"(\s*(?:,\s*(?:and\s+|&\s*)?|and\s+|&\s*|-\s*|(?:to|through|thru|till|until)\s+)"
        r"(?:the\s+)?)$"
}
pattern! {
    /// "ISO week 10", "ISO 8601 week 10": said just before the match, which opens at "week".
    SAYS_ISO (i) = r"\biso(?:[\s-]*8601)?[\s-]+$"
}
pattern! {
    /// "week 10 (ISO)", "week 10 ISO" and no more; "week 10 ISO 27001 audit" is not one.
    THEN_ISO (i) = r"\s*(?:\(\s*)?iso(?:[\s-]*8601)?\s*(?:[).,;:?!]|$)"
}
pattern! {
    /// Between a period and the year that is its own: "June, 2013", "Q1, 2024".
    COMMA_GAP = r"^\s*,\s*$"
}
pattern! {
    /// Between a weekday and the date it names: "Friday, 15 March", "Friday 15 March".
    WEEKDAY_GAP = r"^\s*(?:,\s*)?$"
}
pattern! {
    /// Before "till date", "to present": "01/06/2018 to till date", "10th June 2018-to till date".
    TILL_GAP (i) = r"^\s*(?:onwards\s+)?(?:-\s*)?(?:to\s*)?$"
}
pattern! {
    /// Between a count and the date it counts from: "3 days before 15 March", "prior to",
    /// "earlier than", "later than", "ahead of".
    FROM_DATE_GAP (i) = r"^\s*(?:(?:to|than|of)\s+)?$"
}
pattern! {
    /// A count that points at a date after it: "3 days before", "a year after", "two weeks
    /// later than". REGRESSION: "3 days earlier than 15 March" and "two weeks later than 1
    /// April" counted from today, the date beside them a second answer.
    COUNTS_FROM (i) = r"\b(?:before|after|prior|earlier|later|ahead)\s*$"
}
pattern! {
    /// A count back that names the day it counts from straight after: "a week ago today".
    AGO_DAY (i) = r"\bago\s*$"
}
pattern! {
    /// "3 days ahead of 15 March" is three days before it, whatever "3 days ahead" means alone.
    AHEAD_OF (i) = r"\bahead\s*$"
}
pattern! { OF_GAP (i) = r"^\s+of\s+(?:the\s+)?$" }
pattern! {
    /// Between a quarter, half or month and the year after it: "Q3 in 2024", "H1-FY25",
    /// "Q3/FY24", "June/2024". A dash or slash only touching both: "June - FY25" is how a range
    /// is written, from June to the end of FY25.
    LABEL_YEAR_GAP (i) = r"^(?:[-/]|\s*|\s+(?:in|of)\s+(?:the\s+)?)$"
}
pattern! {
    /// Between a year and the quarter, half or month after it: "FY 2024 Qtr 3", "2024 - third
    /// quarter", "2024 March". Not a comma, which may list them: "2023, Q3 and Q4".
    YEAR_LABEL_GAP = r"^\s*(?:[-/]\s*)?$"
}
pattern! {
    /// Between a weekday and its week: "Fri. last week", "Fri. of last week".
    WEEKDAY_WEEK_GAP (i) = r"^\.?\s+(?:of\s+)?(?:the\s+)?$"
}
pattern! {
    /// Between a week and its weekday: "last week Friday", "last week's Friday", "this week on
    /// Monday".
    WEEK_WEEKDAY_GAP (i) = r"^(?:'s)?\s+(?:on\s+)?$"
}
pattern! {
    /// Between a year counted from this one and a period of it: "last year's Q1". Never over a
    /// line's end, which parts them: "Plans for last year", and under it "Q1 targets".
    YEARS_OWN (i) = r"^'s[ \t]+$"
}
pattern! { BLANKS = r"^[ \t]+$" }
pattern! {
    /// Between a period and "two years ago": "Q1 two years ago", "Q1 of the year before last".
    THEN_YEARS_AGO (i) = r"^[ \t]+(?:of[ \t]+)?$"
}
/// Before "last year Q1", words that take the year alone: "compared to last year Q1 is up",
/// "in the past year Q1 was our best".
static YEARS_WORDS: Text = Text::new(|| joined(GO_WITH_A_YEAR.iter(), "|", |w| w.to_string()));
pattern! {
    /// Before "last year Q1", words that take the year alone: "compared to last year Q1 is up",
    /// "in the past year Q1 was our best".
    TAKES_THE_YEAR (i) = r"\b(?:{YEARS_WORDS}|vs\.)\s+$"
}

pattern! { AFTER_THE (i) = r"\bthe\s+$" }
pattern! { NOTHING_NEXT (i) = "{ENDS_THERE}" }
text! {
    /// Before "last year Q1 sales", the same kind of period set against it: "this year Q1 vs".
    A_QUARTER = r"(?:q\s*[1-4]|[1-4]\s*q|h\s*[12]|[12]\s*h|(?:1st|2nd|3rd|4th)\s+(?:quarter|half))"
}
pattern! {
    SET_AGAINST (i) =
        r"\b(?:(?:{REL_YEAR}|{MARKED_YEAR}|(?:19|20)\d{{2}})(?:'s)?\s+{A_QUARTER}"
        r"|{A_QUARTER}\s+(?:of\s+)?(?:{REL_YEAR}|{MARKED_YEAR}|(?:19|20)\d{{2}}))"
        r"(?:\s+[a-z]+){{0,3}}\s+(?:vs\.?|versus|against|over|than|to|with)\s+$"
}
pattern! { THE_OR_PAST (i) = r"(?:the|past)\b" }
pattern! {
    /// "last year's march on the capital" is a protest.
    A_MARCH = r"march\s+(?:on|against|for|through|past)\b"
}
pattern! {
    /// Before "march" or "may" in small letters, a word that makes it the month: "in march two
    /// years ago", but not "they began to march two years ago".
    IN_A_MONTH (i) = r"\b(?:in|during|since|of|for|until|till)\s+$"
}
