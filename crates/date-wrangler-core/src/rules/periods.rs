#![allow(unused_imports)] // until the readers are here
use crate::rules::dates::{DECADE};
use crate::rules::parts::{BARE_YEAR, BASIS_WORD, COUNTS_NOTHING, CY_WORD, DIRWORD, FY_WORD, MARKED_YEAR, MONTH, ORD, QWORD, REL_YEAR, THE_YEAR, UNIT, YEAR, YEAR_NOT_A_COUNT, YEAR_SUFFIX};
use crate::spec::Part;
use crate::text::Text;
use crate::text::{any_of, joined, pattern, text};

/// Words naming a slice of a period. "middle" before "mid" would never match, so the
/// longer spelling of each pair comes first.
pub static PART_WORDS: [(&str, Part); 5] = [
    // REGRESSION: "first-half of March 2024" was H1 2024, January to June.
    (r"first[\s-]+half|1st[\s-]+half|front[\s-]+half", Part::FirstHalf),
    // "last half of 2024" was read as "last half" -- the previous half-year, counted back
    // from today -- plus a stray 2024. It means the second half, as "latter half" does, and
    // "the back half" in a finance review.
    (
        r"second[\s-]+half|2nd[\s-]+half|latter[\s-]+half|last[\s-]+half|final[\s-]+half|back[\s-]+half",
        Part::SecondHalf,
    ),
    // "begin", "beginning", "starting", "begining" only with "of": "starting March" and
    // "beginning March 2024" are since March, as a notice says "beginning 1 April, fees
    // rise". REGRESSION: "beginning March 2024" was 1-10 March. The "... part" forms first:
    // the parse takes what follows the word as the period, so "early" alone would leave
    // "part of 2024" to be read as one.
    (
        r"(?:early|earlier|first)\s+part|start|early|(?:begin|beginning|begining|starting)(?=[\s-]+of\b)",
        Part::Early,
    ),
    (r"middle\s+part|middle|mid", Part::Mid),
    (r"(?:latter|later|last|final)\s+part|end|late|close", Part::Late),
];

pattern! {
    /// "1h" and "2h" are hours far more often than halves -- "a 2h drive" read as H2 -- and
    /// "4q" is rarely a quarter. A digit written *before* the letter is the finance shorthand
    /// when the letter is a capital (1H, 3Q), the rule the bare COB acronym follows, or when a
    /// year comes after it ("from 1q 2024 to 3q 2024"). "1h 30m" and "1h24" have neither. The
    /// scanner lowers text before matching, so case is checked on the original fragment.
    DIGIT_FIRST = r"\b[1-4]\s*([qQhH])(?![a-zA-Z])"
}
pattern! { YEAR_AFTER = r"\s+(?:(?:'\d{{2}}|(?:19|20)\d{{2}})\b|[fFcC]\.?[yY])" }
text! {
    /// Quarters with the Q said once: "Q2 and 3 of FY25", "quarters 1, 2 and 3 of 2024", "Q2 & 3
    /// 2024". Only with a year after them, which "Q2 and 3 people" has not.
    QUARTER_LIST = r"{QWORD}\s*[1-4]\b(?:\s*,\s*[1-4]\b)*\s*(?:,\s*)?(?:and\s+|or\s+|&\s*)[1-4]\b"
}
text! {
    QUARTERS_OF =
        r"(?:\s*{MARKED_YEAR}|\s+of\s+(?:{THE_YEAR})?(?:{MARKED_YEAR}|{BARE_YEAR})"
        // Not a count: "Q1 and 2 2000 customers churned".
        r"|\s+{YEAR_NOT_A_COUNT}|\s+of\s+{REL_YEAR})(?![-/.]?\d)"
}
text! {
    /// The same with only commas, "Q2, 3 of FY25", where "3 of FY25 hires" would count: so only
    /// where nothing that can be counted follows.
    QUARTER_COMMAS = r"{QWORD}\s*[1-4]\b(?:\s*,\s*[1-4]\b)+"
}
text! {
    COMMAS_OF = r"\s+of\s+(?:{THE_YEAR})?(?:{MARKED_YEAR}|{BARE_YEAR})(?![-/.]?\d){COUNTS_NOTHING}"
}
text! {
    /// A quarter or half as a label: Q3, 3Q, H1, 1H, and written out -- "Qtr 3", "Qtr. 3",
    /// "Quarter 3", "Half 1" -- so a year joins them as it joins Q3. REGRESSION: "Qtr 3-24" was
    /// this year's Q3, "2024QTR3" and "FY24Qtr3" were nothing, and "FY2024-25QTR3" was FY2024.
    QH = r"(?:(?:quarter|qtrs?\.?|q)\s*[1-4]|[1-4]\s*q|(?:half|h)\s*[12]|[12]\s*h)"
}
text! {
    /// An FY or CY touching the H of "1HFY24", "1HCY 2024", where no word boundary falls.
    H_FY = r"(?=[fc]\.?y\.?[\s-]*'?\d)"
}
text! {
    /// A basis written beside one: "fiscal Q3", "Q3 FY", "calendar H1".
    BASIS_TAG = "(?:fiscal|financial|calendar|fy|cy)"
}
text! {
    /// The year a fiscal year's income is assessed in, as tax returns in India and Bangladesh
    /// name it: always the year after. "AY 2025-26" is the fiscal year 2024-25.
    AY_WORD = r"(?:a\.?y\.?|assessment\s+year)"
}
pub static PART_ALT: Text = Text::new(|| joined(&PART_WORDS, "|", |(words, _)| words.to_string()));

text! {
    /// The period a part or an ordinal day can be taken from.
    /// A month in numbers as the period a part is taken from: "by the end of 2024-03". And a
    /// year there may not be the start of one: REGRESSION -- "the end of 2024-03" was refused
    /// as two calendar years, and "end of 2024-03-15" was the end of 2024.
    NUMERIC_MONTH = r"(?:(?:19|20)\d{{2}}[-/](?:0?[1-9]|1[0-2])|(?:0?[1-9]|1[0-2])[-/](?:19|20)\d{{2}})(?![\d/.-])"
}
text! {
    /// A month's year joined by a mark or touching it -- "March-24", "March/24", "Mar.24",
    /// "March2024" -- or, two digits, after a space where the clause ends: "the 15th of
    /// March 24". REGRESSION: "15 of March 24" was this year's 15 March, and "15 of March24"
    /// the 24th of this March.
    ///
    /// Two digits with a month after them are the next date's day, not this one's year; and
    /// after a space they are a year before the next date as at the end of the clause, and
    /// after a comma too, where no count can be meant. REGRESSION: "15 of March-20 of April
    /// 2024" was 15 March 2020, and "15 of March 24 to 20 of April 24" ran from this year's
    /// March. The token reader's two_digit_year is the same.
    NEXT_DAY =
        r"\s*(?:-|to|till|until|through|thru|and|&|or|vs\.?|versus)\s*(?:the\s+)?"
        r"\d{{1,2}}(?:st|nd|rd|th)?[-/.\s]*(?:of\s+)?{MONTH}\b"
}
text! {
    MONTH_JOINED_YEAR =
        r"\.?(?:[-/.]?(?:\d{{4}}|\d{{2}}(?![-/.\s]*(?:of\s+)?{MONTH}\b))(?!\d)"
        r"|\s+\d{{2}}(?=\s*(?:[,.;:!?)]|$)|{NEXT_DAY})"
        // After a comma, only where the next date has its year so too: in "15 of March, 20-22 of
        // April" the 20 is a day.
        r"|\s*,\s*\d{{2}}(?={NEXT_DAY}\s*,?\s*\d{{2}}(?!\w)))"
}
text! {
    /// The fiscal or calendar year with nothing to say which -- "the fiscal year", "the
    /// financial quarter", "the FY" -- as a period something is taken from: the one in
    /// progress, as "this fiscal year" is. REGRESSION: "the last month of the fiscal year" was
    /// last month, and "the end of the fiscal year" nothing.
    THE_BASIS_UNIT = r"(?:{BASIS_WORD}\s+{UNIT}|{FY_WORD}|{CY_WORD})(?![\w'])(?!\s*(?:-\s*)?'?\d)"
}
text! {
    /// The same, named from this one: "the fiscal year", "last FY", "the following FY".
    NAMED_BASIS_UNIT = r"(?:(?:the\s+)?(?:{DIRWORD}|this|current)\s+|the\s+)?{THE_BASIS_UNIT}"
}
text! {
    PART_TARGET =
        "(?:{MONTH}(?:{MONTH_JOINED_YEAR}|{YEAR_SUFFIX})"
        r"|{QWORD}\s*[1-4](?!\d){YEAR_SUFFIX}|[1-4]\s*q(?![a-z]){YEAR_SUFFIX}"
        r"|(?:the\s+)?{ORD}\s+(?:quarter|qtr){YEAR_SUFFIX}"
        r"|h\s*[12](?!\d){YEAR_SUFFIX}|{DECADE}|{NUMERIC_MONTH}|{YEAR}(?![-/.]\d)"
        r"|(?:the\s+)?{DIRWORD}\s+(?:{BASIS_WORD}\s+)?{UNIT}"
        r"|(?:the\s+)?(?:this|current)\s+(?:{BASIS_WORD}\s+)?{UNIT}"
        r"|{NAMED_BASIS_UNIT}|(?:the\s+)?{UNIT})"
}
text! {
    /// What separates a part from its period: "mid-March" and "mid March" are the same phrase,
    /// and "end of the month" carries an article the period itself does not want.
    OF = r"(?:\s*-\s*|\s+)(?:(?:of|in)(?:\s*-\s*|\s+))?(?:the\s+)?"
}
text! {
    /// An ordinal that may also count from the end: "third Thursday", "last Friday".
    NTH = "(?:{ORD}|last|final)"
}
text! {
    /// These two rules insist on the preposition, and a bare unit target has to carry "the".
    /// Without that, "the first Monday in months" -- ordinary English, not a date at all --
    /// reads as the first Monday of this month.
    NTH_OF = r"\s+(?:of|in)\s+"
}
text! {
    /// Where a period named by its end stops: a day, a month or a year.
    ENDING_AT =
        r"(?:\d{{4}}-\d{{1,2}}-\d{{1,2}}|\d{{1,2}}[/.-]\d{{1,2}}[/.-](?:\d{{4}}|\d{{2}})"
        r"|\d{{1,2}}(?:st|nd|rd|th)?\s+{MONTH}(?:\s+\d{{4}})?"
        r"|{MONTH}\s+\d{{1,2}}(?:st|nd|rd|th)?(?!\d)(?:,?\s+\d{{4}})?"
        "|{MONTH}{YEAR_SUFFIX}|{YEAR})"
}
text! {
    /// A period named by where it ends, as something is counted in or taken out of: "the half
    /// year ending June 2024", "FY ending March 2025", "the quarter ended 30 June 2024".
    /// REGRESSION: "week 3 of the half year ending June 2024" took "the half" -- this year's --
    /// and "month 3 of the fiscal year ending March 2025" was the 3rd *day* of this one.
    ENDING_TARGET =
        r"(?:the\s+)?(?:half[\s-]?years?|{FY_WORD}|{CY_WORD}|{UNIT})(?:\s+period)?"
        r"(?:\s+|-)end(?:ing|ed)\s+{ENDING_AT}"
}
text! {
    /// "Jun-25" and "Jun25", where the digits are joined to the month. After a space, or before
    /// a year, they are a day: "the last week of March 31", "the first week of June-25, 2027".
    DASHED_YEAR = r"[-/]?\d{{2}}(?!\w|[-/.:]\d|,?\s*(?:19|20)\d{{2}}\b)"
}
text! {
    /// "the first week of 2027 March", "the first weekend of 2027 Q2"; not "the first week of
    /// 2027 may slip". REGRESSION: the first was the first week of January.
    YEAR_THEN_LABEL = r"(?:19|20)\d{{2}}\s+(?:(?!may\s+[a-z]){MONTH}|q[1-4]|h[12])(?![\w'])(?!\s+\d)"
}
text! {
    NTH_TARGET =
        r"(?:{ENDING_TARGET}|{MONTH}(?:{DASHED_YEAR}|{YEAR_SUFFIX})|{QWORD}\s*[1-4](?!\d){YEAR_SUFFIX}"
        r"|h\s*[12](?!\d){YEAR_SUFFIX}|{NUMERIC_MONTH}|{YEAR_THEN_LABEL}"
        r"|(?:{THE_YEAR})?{YEAR}(?![-/.]\d)"
        r"|(?:the\s+)?(?:{DIRWORD}|this|current)\s+(?:{BASIS_WORD}\s+)?{UNIT}|the\s+{UNIT}"
        "|{NAMED_BASIS_UNIT}"
        // A single unit needs no article: "last day of month". REGRESSION: it fell through to
        // "last day" -- yesterday. Plurals still do: "the first Monday in months" is not a date.
        // Nor one that is numbered, "the first weekend of week 32", which "last day of month 5 PM"
        // and "month" with "2. Send invoices" on the next line are not.
        r"|(?:month|mth|quarter|qtr|year|yr|week|wk)(?![a-z]|[ \t]+\d{{1,2}}[ \t]*"
        r"(?:$|[\r\n,;)(\[?!]|[.:](?!\d)|-[ \t]|(?:of|in|is|was)\b|(?:19|20)\d{{2}}\b)))"
}
text! {
    /// Not the head of a period named by where it ends: in "week 3 of the half year ending June
    /// 2024" the period is not "the half", nor in "week 12 of FY ending March 2025" "FY".
    /// REGRESSION: each was this year's half or fiscal year, and the period-ending phrase lost.
    NOT_ENDING = r"(?![\s-]+(?:(?:half[\s-]?)?years?[\s-]+|period\s+)?end(?:ing|ed|s)?\b)"
}
