//! Quarters, halves, months and years, and the periods that something is taken out of.

use std::sync::LazyLock;

use crate::config::Config;
use crate::error::{Error, Result};
use crate::fold::{digit, number};
use crate::pattern::Pattern;
use crate::rules::dates::{p_decade, p_numeric_month, p_period_ending};
use crate::rules::parts::*;
use crate::spec::{Kind, Spec};
use crate::text::{is_space, quoted, strip};
use crate::types::{Anchor, Basis, Grain};
use crate::vocab::{find_month, number_of, ordinal_to_int, word_to_int, MONTHS};
use crate::rules::dates::{DECADE, TO_DATE};
use crate::spec::Part;
use crate::text::Text;
use crate::text::joined;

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

fn spec(kind: Kind) -> Spec {
    Spec::new(kind)
}

pattern! { UP_TO_TO_DATE (i) = r"\s*(.+?){TO_DATE}\b" }

/// "this year to date", "Q3 to date", "March 2024 to date".
///
/// Only the abbreviations and "year to date" were read before. Spelled out with "this", or with a
/// named period, the period was read and "to date" was left over -- so the safety net flagged it at
/// 0.5 and the answer was the whole period, future included.
pub fn p_period_to_date(text: &str, cfg: &Config) -> Read {
    let Some(m) = UP_TO_TO_DATE.at(text, 0) else { return Ok(None) };
    let target = target_spec(m.get(1).unwrap_or(""), cfg)?;
    Ok(target.map(|t| Spec { through_today: true, ..t }))
}

pattern! { NTH_MONTH (i) = r"\s*(?:the\s+)?({ORD})\s+month" }

/// An index into a fiscal year, not a calendar month: "the third month of FY24".
pub fn p_fiscal_month(text: &str, cfg: &Config) -> Read {
    let index = NTH_MONTH.at(text, 0).and_then(|m| ordinal_to_int(m.get(1)?));
    let Some(index) = index.filter(|i| (1..=12).contains(i)) else { return Ok(None) };
    let (year, basis) = year_from_suffix(text, cfg)?;
    let basis = basis.or(Some(Basis::Fiscal));
    Ok(Some(Spec { year, index: Some(index), basis, ..spec(Kind::FiscalMonth) }))
}

fn digit_first_is_capital(text: &str) -> bool {
    let Some(m) = DIGIT_FIRST.search(text, 0) else { return true };
    m.get(1).is_some_and(|letter| letter.starts_with(char::is_uppercase))
        || YEAR_AFTER.end_at(text, m.end()).is_some()
}

pattern! { Q_THEN_DIGIT = r"{QWORD}\s*([1-4])(?!\d)" }
pattern! { NTH_QUARTER = r"({ORD})\s*{QWORD}" }

pub fn p_quarter(text: &str, cfg: &Config) -> Read {
    if !digit_first_is_capital(text) {
        return Ok(None);
    }
    let low = text.to_lowercase();
    let index = match Q_THEN_DIGIT.search(&low, 0) {
        Some(m) => m.get(1).and_then(number),
        None => NTH_QUARTER.search(&low, 0).and_then(|m| ordinal_to_int(m.get(1)?)),
    };
    let Some(index) = index.filter(|i| (1..=4).contains(i)) else { return Ok(None) };
    let (year, basis, year_offset) = period_suffix(text, cfg)?;
    Ok(Some(Spec { year, index: Some(index), basis, year_offset, ..spec(Kind::AbsQuarter) }))
}

pattern! { QUARTERS_LISTED (i) = "{QUARTER_LIST}|{QUARTER_COMMAS}" }

/// Each quarter of "Q2 and 3 of FY25", as "Q2 and Q3 of FY25" has them. REGRESSION: "3 of FY25" was
/// the 3rd of April.
pub fn p_quarter_list(text: &str, cfg: &Config) -> Result<Option<Parts>> {
    let Some(end) = QUARTERS_LISTED.end_at(text, 0) else { return Ok(None) };
    let numbers = text[..end].match_indices(|c| ('1'..='4').contains(&c));
    each_with_its_year(text, end, numbers, |n, of| p_quarter(&format!("Q{n} {of}"), cfg))
}

/// The parts of a list with the unit said once, "Q2 and 3 of FY25": the first from the start of the
/// words, and the last to their end.
pub fn each_with_its_year<'t>(
    text: &str,
    list_ends: usize,
    numbers: impl Iterator<Item = (usize, &'t str)>,
    read: impl Fn(&str, &str) -> Read,
) -> Result<Option<Parts>> {
    let mut parts = Parts::new();
    for (i, (at, n)) in numbers.enumerate() {
        let Some(one) = read(n, &text[list_ends..])? else { return Ok(None) };
        parts.push((one, if i > 0 { at } else { 0 }, at + n.len()));
    }
    if let Some(last) = parts.last_mut() {
        last.2 = text.len();
    }
    Ok(Some(parts))
}

pattern! { BASIS_THEN_QH (i) = r"\s*(?P<basis>{BASIS_TAG})\s+(?P<qh>{QH})(?P<tail>.*)" }
pattern! {
    QH_THEN_BASIS (i) = r"\s*(?P<qh>{QH})\s+(?P<basis>fiscal|financial|calendar|fy|cy)\s*"
}
pattern! { QH_MARK_YEAR (i) = r"\s*(?P<qh>{QH})['/-](?P<yr>\d{{2}}(?:\d{{2}})?)\s*" }
pattern! { YEAR_THEN_QH (i) = r"\s*(?P<yr>(?:19|20)\d{{2}})\s*(?:-\s*)?(?P<qh>{QH})\s*" }
pattern! {
    FY_THEN_QH (i) =
        r"\s*(?P<basis>{FY_WORD}|{CY_WORD})[\s-]*'?(?P<yr>\d{{2,4}})"
        r"(?P<span>[-/]'?\d{{2,4}})?\s*(?:-\s*)?(?P<qh>{QH})\s*"
}
pattern! { QH_YEAR (i) = r"\s*(?P<qh>[1-4]\s*q|[12]\s*h)\s*'?(?P<yr>\d{{2,4}})\s*" }

/// The spellings that the quarter and half rules either split apart or never saw, each a full match
/// so that the label and the year cannot be confused -- "3Q24" read left to right has a "Q2" in it:
/// fiscal Q3 [2024]; Q3 fiscal; Q3'24, Q3/2024; 2024-Q3, 2024Q3; FY2024-25 Q3; 3Q24, 1H2024.
static LABELLED_FORMS: [&Pattern; 6] =
    [&BASIS_THEN_QH, &QH_THEN_BASIS, &QH_MARK_YEAR, &YEAR_THEN_QH, &FY_THEN_QH, &QH_YEAR];

/// "fiscal Q3", "Q3 FY", "Q3'24", "Q3-2024", "2024-Q3", "FY24 Q3", "3Q24", "1H24".
///
/// Each of these used to lose part of itself, and confidently. A stated basis was dropped, so
/// "fiscal Q3" followed the configured default and became a calendar quarter under a calendar one.
/// An attached year was dropped, so "Q3'24" meant Q3 of *this* year. And a dash between year and
/// quarter read as a range, so "2024-Q3" ran from January 2024 to the end of Q3.
///
/// The result is the same shape "Q3 2024" produces, so with no basis written it follows the
/// settings exactly as that does.
pub fn p_labelled_period(text: &str, cfg: &Config) -> Read {
    if !digit_first_is_capital(text) {
        return Ok(None);
    }
    let Some(m) = LABELLED_FORMS.iter().find_map(|form| form.whole(text)) else {
        return Ok(None);
    };
    let label = m.name("qh").unwrap_or("").to_lowercase();
    let is_quarter = label.contains('q');
    let digit = label.chars().find_map(digit).unwrap_or(0);
    if !(1..=if is_quarter { 4 } else { 2 }).contains(&digit) {
        return Ok(None);
    }
    let said = |name: &str| m.name(name).filter(|t| !t.is_empty());
    let mut basis = basis_of(said("basis").map(strip).filter(|t| !t.is_empty()));
    let mut year = None;
    if let (Some(span), Some(first)) = (said("span"), said("yr")) {
        // "FY2024-25 Q3": a quarter of the fiscal year written with both its years.
        let both = format!("{first}{span}");
        year = Some(fy_label_of_span(&both, cfg).ok_or_else(|| not_one_fiscal_year(text))?);
        basis = Some(Basis::Fiscal);
    } else if let Some(digits) = said("yr") {
        year = Some(pivot_year(digits, cfg));
    } else if let Some(tail) = said("tail") {
        let (found, tail_basis) = year_from_suffix(tail, cfg)?;
        if !strip(tail).is_empty() && found.is_none() {
            return Ok(None); // something follows that is not a year: leave it to other rules
        }
        (year, basis) = (found, basis.or(tail_basis));
    }
    let kind = if is_quarter { Kind::AbsQuarter } else { Kind::AbsHalf };
    Ok(Some(Spec { year, index: Some(digit), basis, ..spec(kind) }))
}

pattern! { H_THEN_DIGIT = r"\bh\s*([12])(?!\d)" }
pattern! { HALF_THEN_DIGIT = r"\bhalf\s*([12])(?!\d)" }
pattern! { DIGIT_THEN_H = r"\b([12])\s*h(?:\b|{H_FY})" }
pattern! { NTH_HALF = r"({ORD})\s+{HWORD}" }

pub fn p_half(text: &str, cfg: &Config) -> Read {
    if !digit_first_is_capital(text) {
        return Ok(None);
    }
    let low = text.to_lowercase();
    let with_digit = [&H_THEN_DIGIT, &HALF_THEN_DIGIT, &DIGIT_THEN_H];
    let index = match with_digit.iter().find_map(|p| p.search(&low, 0)) {
        Some(m) => m.get(1).and_then(number),
        None => NTH_HALF.search(&low, 0).and_then(|m| ordinal_to_int(m.get(1)?)),
    };
    let Some(index) = index.filter(|i| (1..=2).contains(i)) else { return Ok(None) };
    let (year, basis, year_offset) = period_suffix(text, cfg)?;
    Ok(Some(Spec { year, index: Some(index), basis, year_offset, ..spec(Kind::AbsHalf) }))
}

/// "June", "June 2025", "June FY25", "Jun-FY25".
///
/// A plain year beside a month is the calendar year the month falls in, whatever `year_basis` says
/// -- nobody means June 2024 by "June 2025". Only FY makes the year a fiscal label, and then the
/// month is the one inside that fiscal year: with an April year, "June FY25" is June 2024. The
/// label is kept as written and looked up when resolved, so in "Oct to Mar FY25" each end lands in
/// its own calendar year.
pub fn p_month(text: &str, cfg: &Config) -> Read {
    let Some(month) = find_month(text) else { return Ok(None) };
    let (year, rel_basis, year_offset) = period_suffix(text, cfg)?;
    // "June of this fiscal year": the June inside the fiscal year in progress.
    let basis = if year.is_some() { month_year_basis(text) } else { rel_basis };
    Ok(Some(Spec { year, month: Some(month), year_offset, basis, ..spec(Kind::AbsMonth) }))
}

pattern! { NEAREST_MONTH (i) = r"\s*(last|this|next|previous|coming)\s+({MONTH})" }

/// "last March", "this March", "next March" -- the nearest one to today.
///
/// REGRESSION: matched nothing at all, though "March last year" and "last Monday" did.
pub fn p_month_nearest(text: &str, _: &Config) -> Read {
    let Some(m) = NEAREST_MONTH.at(text, 0) else { return Ok(None) };
    let (word, month) = (m.get(1).unwrap_or(""), m.get(2).unwrap_or(""));
    if month == "may" {
        return Ok(None); // "at last may we" -- a lower-case "may" is the verb
    }
    let nearest = Some(match word.to_lowercase().as_str() {
        "last" | "previous" => -1,
        "this" => 0,
        _ => 1,
    });
    let month = number_of(MONTHS, &month.to_lowercase());
    Ok(Some(Spec { month, nearest, ..spec(Kind::AbsMonth) }))
}

pub fn p_year(text: &str, cfg: &Config) -> Read {
    let (year, basis) = parse_year_token(text, cfg)?;
    // FY or CY sets the basis; with only the word "year" -- "the year 2013" -- it stays unset and
    // `year_basis` decides, the same as for a bare "2013".
    Ok(year.map(|y| Spec { year: Some(y), basis, ..spec(Kind::AbsYear) }))
}

pattern! { AY_LED (i) = r"^\s*{AY_WORD}" }

/// "AY 2025-26", "A.Y. 2025-26", "assessment year 2025-26", "AY26": the fiscal year before it,
/// whose income it assesses, on the configured fiscal calendar.
///
/// REGRESSION: "AY 2015-16" was declined as an academic year, which is written out -- "academic
/// year 2015-16" -- where AY names the tax year.
pub fn p_assessment_year(text: &str, cfg: &Config) -> Read {
    let digits = &text[AY_LED.end_at(text, 0).unwrap_or(0)..];
    let label = parse_year_token(&format!("FY{}", digits.trim_matches([' ', '-'])), cfg);
    let (label, _) = label.map_err(|_| not_one_fiscal_year(text))?;
    let basis = Some(Basis::Fiscal);
    Ok(label.map(|y| Spec { year: Some(y - 1), basis, ..spec(Kind::AbsYear) }))
}

pattern! { YEAR_ALONE = r"\s*({BARE_YEAR})\s*" }

pub fn p_bare_year(text: &str, _: &Config) -> Read {
    // Nothing says which kind of year, so `year_basis` decides -- "2024", "in 2024" and "the year
    // 2024" are read alike, and alike with "Q4 2024" and "the second half of 2024".
    let year = YEAR_ALONE.whole(text).and_then(|m| number(m.get(1)?));
    Ok(year.map(|y| Spec { year: Some(y), confidence: 0.8, ..spec(Kind::AbsYear) }))
}

pattern! { COUNT_UNIT_AGO (i) = r"\s*({COUNT})\s+({UNIT})\s+({AGO_WORDS})" }

pub fn p_ago(text: &str, _: &Config) -> Read {
    let Some(m) = COUNT_UNIT_AGO.at(text, 0) else { return Ok(None) };
    let word = m.get(2).unwrap_or("");
    let (Some(count), Some(unit)) = (m.get(1).and_then(word_to_int), unit_of(word)) else {
        return Ok(None);
    };
    // "before" and "after" belong here as well as in the modifier prefixes, or "6 month before"
    // falls through to the fiscal-month rule and answers with the sixth month.
    let way = m.get(3).unwrap_or("").to_lowercase();
    let direction = if AGO_FUTURE.contains(&way.as_str()) { 1 } else { -1 };
    Ok(Some(counted(count, word, unit, direction)))
}

/// One period `count` units away: "3 months ago", "in 2 weeks".
///
/// A fortnight is fourteen days, not a period of the calendar, so "a fortnight ago" is the day
/// fourteen days back. REGRESSION: it was read as two weeks, and so as the whole week two weeks
/// back.
pub fn counted(count: i64, word: &str, unit: Grain, direction: i64) -> Spec {
    let fortnight = word.to_lowercase().starts_with("fortnight");
    let (count, unit) =
        if fortnight { (count * 14, Grain::Day) } else { (count * scale_of(word), unit) };
    Spec { count: Some(count), unit: Some(unit), direction, ..spec(Kind::Ago) }
}

pattern! { DIRECTION_FY (i) = r"\s*({DIRWORD})\s+(?:({NUM})\s+)?({FY_WORD}|{CY_WORD})\b" }

pub fn p_relative_fy(text: &str, _: &Config) -> Read {
    let Some(m) = DIRECTION_FY.at(text, 0) else { return Ok(None) };
    let Some(count) = m.get(2).map_or(Some(1), word_to_int) else { return Ok(None) };
    let basis = basis_of(m.get(3).map(strip));
    let direction = direction_of(m.get(1).unwrap_or(""));
    let (count, unit) = (Some(count), Some(Grain::Year));
    Ok(Some(Spec { count, unit, direction, basis, ..spec(Kind::Relative) }))
}

/// A stated basis, where it can change anything.
///
/// Only years, halves and quarters have a fiscal form. "this fiscal month" is this month -- months,
/// weeks and days are calendar facts -- so the word is accepted and ignored.
pub fn period_basis(word: Option<&str>, unit: Grain) -> Option<Basis> {
    if unit >= Grain::Quarter { basis_of(word) } else { None }
}

pattern! {
    DIRECTION_UNIT (i) =
        r"\s*({DIRWORD})\s+(?:({COUNT})\s+)?(?:({BASIS_WORD})\s+)?({UNIT})\b"
}

pub fn p_relative(text: &str, _: &Config) -> Read {
    let Some(m) = DIRECTION_UNIT.at(text, 0) else { return Ok(None) };
    let word = m.get(4).unwrap_or("");
    // A plural with no number is vague, not one unit: "in the coming months" came back as exactly
    // one month at full confidence. Nothing is a better answer than a made-up one.
    if m.get(2).is_none() && word.ends_with(['s', 'S']) {
        return Ok(None);
    }
    let count = m.get(2).map_or(Some(1), word_to_int);
    let (Some(count), Some(unit)) = (count, unit_of(word)) else { return Ok(None) };
    // "trailing 12 months" is TTM spelled out, and "rolling" says what it means; both name the
    // anchoring outright, so neither should follow the configured default.
    let way = m.get(1).unwrap_or("");
    let anchor = match way.to_lowercase().as_str() {
        "trailing" => Some(Anchor::Anchored),
        "rolling" => Some(Anchor::Rolling),
        _ => None,
    };
    Ok(Some(Spec {
        count: Some(count * scale_of(word)),
        unit: Some(unit),
        direction: direction_of(way),
        anchor,
        basis: period_basis(m.get(3), unit),
        ..spec(Kind::Relative)
    }))
}

pattern! {
    THIS_UNIT (i) = r"\s*(?:this|current|present)\s+(?:({BASIS_WORD})\s+)?({UNIT})\b"
}
pattern! { THIS_FY (i) = r"\s*(?:this|current|present)\s+({FY_WORD}|{CY_WORD})\b" }

/// "this year", "this fiscal year", "current quarter", "this FY".
///
/// The basis word used to be read only after "last"/"next" ("last fiscal year"), so "this fiscal
/// year" -- the commonest of them -- matched nothing at all.
pub fn p_this(text: &str, _: &Config) -> Read {
    if let Some(m) = THIS_UNIT.at(text, 0) {
        let word = m.get(2).unwrap_or("");
        let Some(unit) = unit_of(word) else { return Ok(None) };
        if scale_of(word) == 10 {
            // A decade is ten years counted back or forward, but "this decade" is the 2020s, which
            // no unit of years can say.
            return Err(Error::value(format!(
                "{} is not resolved: name the decade, as in 'the 2020s'",
                quoted(strip(text))
            )));
        }
        let basis = period_basis(m.get(1), unit);
        return Ok(Some(Spec { unit: Some(unit), basis, ..spec(Kind::ThisPeriod) }));
    }
    let unit = Some(Grain::Year);
    Ok(THIS_FY.at(text, 0).map(|m| {
        let basis = basis_of(m.get(1).map(strip));
        Spec { unit, basis, ..spec(Kind::ThisPeriod) }
    }))
}

/// The patterns of [`PART_WORDS`], each at the start of the text.
static PARTS_LED: LazyLock<Vec<(Pattern, Part)>> = LazyLock::new(|| {
    macro_rules! led {
        ($($i:literal)+) => {
            vec![$((
                Pattern::new(|| format!(r"\s*(?:the\s+)?(?:{})\b", PART_WORDS[$i].0), "i"),
                PART_WORDS[$i].1,
            )),+]
        };
    }
    led!(0 1 2 3 4)
});

pub fn part_of(text: &str) -> Option<Part> {
    PARTS_LED.iter().find(|(pattern, _)| pattern.starts(text)).map(|(_, part)| *part)
}

pattern! { ENDING_TARGET_RE (i) = "{ENDING_TARGET}" }
pattern! { DECADE_RE (i) = "{DECADE}" }
pattern! { THE_LED (i) = r"^the\s+" }
pattern! { YEAR_THEN_LABEL_RE (i) = "{YEAR_THEN_LABEL}" }
pattern! { NUMERIC_MONTH_RE = "{NUMERIC_MONTH}" }
pattern! {
    DASHED_MONTH (i) = r"({MONTH})\.?(?:[-/.]?(\d{{4}}|\d{{2}})|\s*,?\s*(\d{{2}}))"
}
pattern! { NAMED_UNIT (i) = r"\s*(?:({DIRWORD}|this|current)\s+)?({THE_BASIS_UNIT})\s*" }
pattern! { FY_WORD_RE (i) = "{FY_WORD}" }
pattern! { CY_WORD_RE (i) = "{CY_WORD}" }
pattern! { PLAIN_YEAR (i) = r"\s*(?:the\s+)?(?:year\s+)?{BARE_YEAR}\s*" }
pattern! { UNIT_ALONE (i) = r"\s*({UNIT})\s*" }

/// The period that a part or an ordinal is taken out of.
pub fn target_spec(tail: &str, cfg: &Config) -> Read {
    let tail = strip(tail);
    if tail.is_empty() {
        return Ok(None);
    }
    if ENDING_TARGET_RE.is_all(tail) {
        // "the quarter ended June 2024", "FY ending March 2025": the period-ending rule's own
        // reader, so "the last day of the quarter ended June 2024" is 30 June 2024.
        if let Some(ending) = p_period_ending(tail, cfg)? {
            return Ok(Some(ending));
        }
    }
    if DECADE_RE.is_all(tail) {
        return p_decade(tail, cfg); // "the early 1990s", "mid-1990s"
    }
    let tail = THE_LED.off(tail); // "the 1st of the next month"
    if YEAR_THEN_LABEL_RE.is_all(tail) {
        let (year, label) = tail.split_once(is_space).unwrap_or((tail, ""));
        return target_spec(&format!("{} {year}", label.trim_start_matches(is_space)), cfg);
    }
    if NUMERIC_MONTH_RE.is_all(tail) {
        return p_numeric_month(tail, cfg); // "the end of 2024-03"
    }
    if let Some(m) = DASHED_MONTH.whole(tail) {
        // "start of Mar-24", "15 of March24", "the 15th of March 24": March 2024. And "15 of
        // March, 24", which only reaches here before the next date. REGRESSION: the year was lost,
        // and it was this year's March.
        let month = number_of(MONTHS, &m.get(1).unwrap_or("").to_lowercase());
        let year = m.get(2).or(m.get(3)).map(|digits| pivot_year(digits, cfg));
        return Ok(Some(Spec { month, year, ..spec(Kind::AbsMonth) }));
    }
    if find_month(tail).is_some() {
        // The month rule's own reader, so "the first week of June FY25" is June 2024 with an April
        // year, the same as "June FY25" is.
        return p_month(tail, cfg);
    }
    // Quarters and halves divide as neatly as months do -- "early Q1" is its first month. And the
    // rules' own readers, so a target understands exactly what the rule does -- "end of this fiscal
    // year" and "first day of next fiscal quarter" included.
    for reader in [p_quarter, p_half, p_relative, p_this] {
        if let Some(found) = reader(tail, cfg)? {
            return Ok(Some(found));
        }
    }
    if let Some(m) = NAMED_UNIT.whole(tail) {
        // "the fiscal year" is the one in progress; "last FY" the fiscal year before it. Each way
        // of naming the year as the readers take it: "FY", "tax year" and "fiscal-year" as "fiscal
        // year", "CY" as "calendar year".
        let word = m.get(1).unwrap_or("this").to_lowercase();
        let unit = match m.get(2).unwrap_or("") {
            unit if FY_WORD_RE.is_all(unit) => "fiscal year",
            unit if CY_WORD_RE.is_all(unit) => "calendar year",
            unit => unit,
        };
        let phrase = format!("{word} {unit}");
        let now = word == "this" || word == "current";
        return if now { p_this(&phrase, cfg) } else { p_relative(&phrase, cfg) };
    }
    let (year, mut basis) = year_from_suffix(tail, cfg)?;
    if year.is_some() {
        // This is always a year with a part taken out of it -- "the second half of 2024", "early
        // 2024", "the first 3 months of 2024" -- because a year standing alone never reaches here.
        // Such a year follows `of_year_basis`, which inherits `year_basis`, so "the second half of
        // 2024" and "the last quarter of 2024" are read on the same calendar: they used to
        // disagree, one forced to the calendar year and the other following the fiscal setting. A
        // year that says what it is -- FY2024, CY2024 -- keeps the basis it states.
        if basis.is_none() && PLAIN_YEAR.is_all(tail) {
            basis = Some(cfg.effective_of_year_basis());
        }
        return Ok(Some(Spec { year, basis, ..spec(Kind::AbsYear) }));
    }
    let unit = UNIT_ALONE.whole(tail).and_then(|m| unit_of(m.get(1)?));
    Ok(unit.map(|u| Spec { unit: Some(u), ..spec(Kind::ThisPeriod) }))
}

pattern! { PART_THEN_TARGET (i) = r"\s*(?:the\s+)?(?:{PART_ALT}){OF}(.+)$" }

/// "first half of March", "late 2024", "end of next month".
///
/// Without this "first half of March" scanned as a fiscal H1 plus a stray March, and the H1 won --
/// so a phrase about two weeks in March resolved to six months in April.
pub fn p_part_of(text: &str, cfg: &Config) -> Read {
    let part = part_of(text);
    let Some(m) = PART_THEN_TARGET.at(text, 0).filter(|_| part.is_some()) else {
        return Ok(None);
    };
    let target = target_spec(m.get(1).unwrap_or(""), cfg)?;
    Ok(target.map(|t| Spec { part, ..t }))
}
