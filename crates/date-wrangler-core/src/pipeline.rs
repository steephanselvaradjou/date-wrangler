#![allow(unused_imports)] // until the readers are here
use crate::connectors::GAP_WORDS;
use crate::rules::dates::{TD_A_FIGURE, TD_DAY_ENDS};
use crate::text::{any_of, joined, pattern, text};
use crate::vocab::{ANY_OF_MONTH_NAMES, ANY_OF_WEEKDAY_NAMES};

pattern! {
    /// A relative period that counts from whatever was just named: "the previous month", "the
    /// same quarter last year", "prior year", "the year before".
    COUNTS_FROM_NAMED (i) =
        r"^(?:the\s+)?(?:previous|prior|preceding|same)\b"
        r"|^(?:the\s+)?(?:day|week|fortnight|month|quarter|half|year)\s+(?:before|after)\b"
}
pattern! {
    /// "vs LY", "against PY": the finance shorthand for the same period last year. Read only
    /// straight after a comparison word -- on its own "PY" is as likely a file extension.
    SHORT_YEAR_BACK (i) =
        r"\s*{GAP_WORDS}(?:vs\.?|v/s|versus|against|compared\s+(?:to|with)|as\s+against"
        r"|(with|to|and))\s+(ly|py)\b"
}
pattern! { A_YEAR_BEFORE = r"\b(?:19|20)\d{{2}}[\s-]{{1,3}}$" }
pattern! { LY_OR_PY = r"\b[LlPp][Yy]\b" }
pattern! {
    /// "a year earlier", "3 months before": a count back from whatever was just named.
    EARLIER (i) = r"\b(?:earlier|before|prior)\s*$"
}
pattern! {
    /// Matches that can describe a noun -- "the March figures", "the Q1 numbers", "the 15 March
    /// meeting" -- and so leave "the" to the noun. An ordinal is not one: "the 15th of March".
    DESCRIBES (i) =
        r"(?:{ANY_OF_MONTH_NAMES}|{ANY_OF_WEEKDAY_NAMES}|today|yesterday|tomorrow)\b"
        r"|'|\d(?!\d*(?:st|nd|rd|th)\b)|[qh]\s*\d|[fc]\.?y\.?\s*'?\d"
}
pattern! {
    /// Between a to-date and the month or day it ends at, written straight after it on the same
    /// line: "FYTD March", "YTD 15 March", "YTD as of 15 March 2024".
    TO_DATE_END (i) = r"[^\S\r\n]+(as\s+(?:of|at|on)[^\S\r\n]+|end(?:ing|ed)[^\S\r\n]+)?"
}
pattern! { A_DAY_LED (i) = "(?!{TD_A_FIGURE})" }
pattern! { A_DAY_ENDS (i) = "(?!{TD_A_FIGURE}){TD_DAY_ENDS}" }
