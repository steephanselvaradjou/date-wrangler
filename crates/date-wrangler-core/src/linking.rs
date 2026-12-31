#![allow(unused_imports)] // until the readers are here
use crate::text::{any_of, joined, pattern, text};
use crate::vocab::ANY_OF_MONTH_NAMES;

pattern! {
    /// A dash that opens a line, "March 2027" and then "- week 1: design".
    DASH_OPENS_A_LINE = r"[^\S\n]*\n\s*[-\u2013\u2014][ \t]+"
}
pattern! { A_BLANK_LINE = r"\n[ \t]*\n" }
pattern! { OPENS_WITH_A_BULLET = r"[ \t]*[-*\u2022\u2013\u2014][ \t]" }
pattern! { MORE_ON_THE_LINE = r"[ \t]*(?:[.,;:)][ \t]*)?[^\s.,;:)]" }
pattern! { A_NOTE_ON_IT = r"[ \t]*(?::|[-\u2013\u2014][ \t])" }
pattern! {
    /// A bare "to" between two periods, which after "compare" may be the comparison itself.
    BARE_TO (i) = r"^\s*to\s*$"
}
pattern! {
    /// A month and two bare digits: "Mar 24" -- the 24th, or March 2024.
    MONTH_TWO_DIGITS (i) = r"(?:{ANY_OF_MONTH_NAMES})\.?\s+(\d{{2}})"
}
pattern! {
    /// A year that counts from the one named beside it, where "last year" counts from today.
    FROM_THE_ONE_NAMED (i) = r"\b(?:previous|prior|preceding|following)\s+(?:\w+\s+)?(?:year|[fc]\.?y)\b"
}
pattern! {
    /// A period with its year first: "2024 Q1", "FY24 June".
    YEAR_FIRST (i) = r"(?:(?:19|20)\d{{2}}|[fc]\.?y\.?\s*'?\d{{2,4}})\b(?![-/.]\d)"
}
