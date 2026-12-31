#![allow(unused_imports)] // until the readers are here
use crate::rules::parts::{BASIS_WORD, CY_WORD, FY_WORD, MARKED_YEAR, MONTH, PAST, QWORD, TAX_YEAR, UNIT, YEAR, YEAR_NOT_A_COUNT, YEAR_SUFFIX};
use crate::vocab::{ANY_OF_DECADE_WORDS};
use crate::text::{any_of, joined, pattern, text};

pattern! {
    /// A month name that is not part of a longer word, though digits may touch it: the
    /// "june" of "13june2018". find_month() wants a word boundary, which a digit does not give.
    MONTH_IN (i) = "(?<![a-z])({MONTH})(?![a-z])"
}
text! {
    /// "the 1990s", "the 1990's", "the '90s", "the 90s", "the nineties".
    DECADE = r"(?:(?:1[89]|20)\d0'?s|'?\d0s|{ANY_OF_DECADE_WORDS})"
}
text! {
    /// A basis said outright with a to-date: "fiscal YTD", "FY YTD", "calendar year to date",
    /// "tax year to date" -- "tax" only before "year": "tax YTD" is the tax paid so far.
    TD_BASIS = r"(?:fiscal|financial|calendar|f\.?y\.?|c\.?y\.?|tax(?=[\s-]+year\b))"
}
text! {
    /// The same window back: "last YTD", "prior year YTD", "last year's YTD", "LY YTD", "PY YTD".
    TD_PAST = r"(?:{PAST}(?:\s+(?:year|month|quarter|week)(?:'s)?)?|ly|py)"
}
text! {
    /// The to-dates short -- "YTD", "Y-T-D", "Y.T.D.", "MTD", "QTD", "WTD", "LYTD", "PYTD",
    /// "LMTD", "LQTD", "FYTD", "CYTD" -- and the units they are spelt out with.
    TD_SHORT = r"(?:[ymqw][.-]?t[.-]?d\b\.?|[lp]ytd|lmtd|lqtd|fytd|cytd)"
}
text! { TD_UNIT_WORD = "(?:year|month|mth|quarter|qtr|week)" }
text! {
    TD_CORE =
        r"(?:(?:{TD_BASIS}[\s-]*)?(?:{TD_SHORT}|{TD_UNIT_WORD}[\s-]*(?:to|till|until)[\s-]*date)"
        r"|{TD_BASIS}[\s-]+to[\s-]+date"
        r"|(?:(?:this|the)\s+)?(?:{TD_BASIS}\s+)?{TD_UNIT_WORD}\s+so\s+far"
        r"|so\s+far\s+(?:this|the)\s+(?:{TD_BASIS}\s+)?{TD_UNIT_WORD})"
}
text! {
    /// What may follow one: its year -- "YTD 2024", "YTD for 2024", "YTD-2024", "YTD'24" -- or
    /// a unit back: "YTD last year", "MTD last month", "YTD LY". Not after a comma or a spaced
    /// dash: "YTD, 2024" lists two periods and "YTD - 2024" spans them.
    TD_TAIL =
        r"(?:\s+(?:of|for|in)\s+{YEAR}|-{YEAR}(?![-/.]\d)|\s+{YEAR}|'\d{{2}}(?!\d)"
        r"|\s+(?:{PAST}\s+{TD_UNIT_WORD}|ly|py))"
}
text! {
    /// "2024 MTD may differ" -- but "2024 MTD May sales" is the month.
    MAY_THE_VERB =
        r"may\s+(?!(?:sales|revenues?|profits?|data|figures|numbers|results|vs|versus|by|for|and)\b)"
        "[a-z]"
}
text! {
    /// What may follow a month's: "March MTD 2024", "March YTD last year". Only a year, and one
    /// that says which: "March MTD last month" is two periods, "March YTD 2024-25" two years.
    TD_MONTH_TAIL =
        r"(?:(?:\s+(?:(?:of|for|in)\s+)?|-)(?:{MARKED_YEAR}(?![-/.]?\d)|{YEAR_NOT_A_COUNT})"
        r"|\s*'\d{{2}}(?![-/.]?\d)|\s+(?:{PAST}\s+year|ly|py))"
}
text! {
    /// The month a YTD runs to, and the words that lead to it: "YTD through March 2024". Not
    /// "to", which joins two dates: a rule here would also claim "compare YTD to March", which is
    /// two periods, and leave the 15 off "YTD to March 15". So "YTD to March" is joined as a
    /// span is, and resolve.to_date_ending() gives its two ends.
    TD_UNTIL = r"(?:through|thru|till|until|up\s*to|upto|as\s+(?:of|at|on)|ending|ended)"
}
text! { TD_MONTH = r"{MONTH}(?:\s*,\s*\d{{4}}|-\d{{2}}(?:\d{{2}})?(?!\d)|{YEAR_SUFFIX})" }
text! {
    TD_SCALE =
        r"hours?|hrs?|min(?:ute)?s?|weekends?|per\s*cent|pct|party|parties"
        "|thousand|million|billion|lakhs?|crores?|k|m|mn|bn|cr"
}
text! {
    /// A number that is no day of the month before it: "5%", "2.5", "15:00", "3/4", "15-20",
    /// "5 000", "12, 000", "2 weeks ago", "12 million", "1st quarter", "3 and 4", "3rd party".
    TD_A_FIGURE =
        r"(?:\s*%|[.,:/]\d|,?\s+\d{{3}}\b|\s*(?:-|–|to|through|and|&|or)\s*\d"
        r"|\s+(?:{UNIT}|{TD_SCALE})\b)"
}
text! {
    /// What may follow a month and a number for the number to be its day with no word such as
    /// "through" before them: the end, a stop, a year, or a word that joins it to another
    /// period. "YTD March 12 deals" counts deals.
    TD_DAY_ENDS =
        r"(?=\s*(?:$|[\n\r;)\]?!]|[.,](?!\d)|\d{{4}}\b)"
        r"|\s+(?:vs|versus|v/s|against|compared|and|with|for|by|is|was|than)\b)"
}
text! { TD_DAY = r"\s+(?:the\s+)?(?:0?[1-9]|[12]\d|3[01])(?:st|nd|rd|th)?\b" }
text! {
    /// Not the month of a day: "YTD through March 15" ends on the 15th. REGRESSION: the 15 was
    /// left over, and it ran to the end of March.
    TD_NOT_A_DAY_LED = "(?!{TD_DAY}(?!{TD_A_FIGURE}))"
}
text! { TD_NOT_A_DAY = "(?!{TD_DAY}(?!{TD_A_FIGURE}){TD_DAY_ENDS})" }
text! {
    /// "March MTD", "March 2024 QTD": the month before a shorter to-date, as before a YTD.
    TD_MQTD = r"(?:[mq][.-]?t[.-]?d\b)"
}
text! { TD_YTD = r"(?:y[.-]?t[.-]?d|year[\s-]*to[\s-]*date)" }
pattern! {
    /// The words before the to-date that end one: the "December FY24" of "December FY24 MTD".
    TD_LAST (i) = r"[\s-]+(?:{TD_YTD}|{TD_MQTD})\s*$"
}
pattern! {
    /// Which to-date a phrase names: the letter of its abbreviation, or the unit spelt out.
    TD_WHICH =
        r"\b(?:[lp]?([ymqw])[.-]?t[.-]?d"
        r"|(year|month|mth|quarter|qtr|week)[\s-]*(?:(?:to|till|until)[\s-]*date|so\s+far)"
        r"|so\s+far\s+(?:this|the)\s+(?:(?:fiscal|financial|calendar|tax(?=\s+year))\s+)?"
        "(year|month|mth|quarter|qtr|week))"
}
pattern! { TD_YEAR_BACK = r"\b(?:{PAST}\s+year|ly|py|[lp]ytd)\b" }
pattern! { TD_UNIT_BACK = r"\b(?:{PAST}|lmtd|lqtd)\b" }
pattern! { TD_FISCAL = r"\b(?:fiscal|financial|fytd)\b|\bf\.?y\.?(?![\s'-]*\d)|\b{TAX_YEAR}\b" }
pattern! { TD_CALENDAR = r"\b(?:calendar|cytd)\b|\bc\.?y\.?(?![\s'-]*\d)" }
pattern! {
    /// The year written with the month: "March 2024", "Mar-24", "March, 2024", "Mar'24".
    TD_MONTH_YEAR (i) =
        // Not "\s*[,']?\s*", which tries every split of a run of blanks: its length squared.
        r"(?:{MONTH})(?:\s*(?:[,']\s*)?|-)(\d{{4}}|(?<=[-'])\d{{2}}(?!\d))"
}
text! {
    /// "to date", "-to-date", "to-date".
    TO_DATE = r"(?:\s+|\s*-\s*)to(?:\s+|\s*-\s*)date"
}
text! {
    /// The periods "<period> to date" is written with. Deliberately not "last year" or a bare
    /// "year": "last year to date" is last year's YTD -- the same window a year earlier -- and
    /// the to_date rule already reads both that way.
    TD_TARGET =
        r"(?:{MONTH}{YEAR_SUFFIX}|{QWORD}\s*[1-4](?!\d){YEAR_SUFFIX}"
        r"|h\s*[12](?!\d){YEAR_SUFFIX}|{YEAR}"
        r"|(?:this|current|present)\s+(?:(?:{BASIS_WORD}\s+)?{UNIT}|{FY_WORD}|{CY_WORD}))"
}
text! {
    /// "L3M", "L30D", "L4W", "L4Q", "L5Y". Not "L1D" or "L2D", a cache and its like; nor "T10Y", a
    /// bond; nor the front half of a postcode, "L4W 1S9".
    TRAILING =
        r"(?:ttm|ltm|(?:[tl]\d{{1,2}}m|[tl]\d{{2,3}}d|l[357]d|l\d{{1,2}}[wqy]|t\d{{1,2}}q)"
        r"(?!\s*\d[a-z]\d))"
}
