//! Days, months and years in numbers and names, to-dates, and periods named by their end.

use crate::calendars::{calendar_year_of, fiscal_year_of, iso_week_range};
use crate::config::{Config, DateOrder, MonthNumber};
use crate::date::Date;
use crate::error::{Error, Result};
use crate::fold::{digit, number};
use crate::pattern::Groups;
use crate::rules::parts::*;
use crate::spec::{Kind, Spec};
use crate::text::{one_spaced, quoted, strip};
use crate::types::{Anchor, Basis, Grain};
use crate::vocab::{find_month, number_of, word_to_int, DECADE_WORDS, MONTHS, WEEKDAYS};
use crate::vocab::ANY_OF_DECADE_WORDS;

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

fn spec(kind: Kind) -> Spec {
    Spec::new(kind)
}

fn whole_number(m: &Groups, group: usize) -> i64 {
    m.get(group).and_then(number).unwrap_or(0)
}

pattern! { ISO_DAY = r"\s*(\d{{4}})-(\d{{1,2}})-(\d{{1,2}})" }

pub fn p_iso(text: &str, _: &Config) -> Read {
    Ok(ISO_DAY.at(text, 0).map(|m| {
        let part = |group| Some(whole_number(&m, group));
        Spec { year: part(1), month: part(2), day: part(3), ..spec(Kind::AbsDay) }
    }))
}

fn month_number(name: &str) -> Option<i64> {
    number_of(MONTHS, &name.to_lowercase())
}

fn month_in(text: &str) -> Option<i64> {
    month_number(MONTH_IN.search(text, 0)?.get(1)?)
}

pattern! { FULL_DECADE = r"\b((?:1[89]|20)\d)0'?s\b" }
pattern! { SHORT_DECADE = r"('?)(\d)0s\b" }
pattern! { NAMED_DECADE = r"\b({ANY_OF_DECADE_WORDS})\b" }

/// "the 1990s" -- ten years, starting at the zero.
///
/// Two digits name a century only by convention: the '30s to the '90s are the 1900s, the '00s to
/// the '20s this century. Without the apostrophe "the 90s" may be a temperature, so it reads at
/// 0.8, like a bare year.
pub fn p_decade(text: &str, _: &Config) -> Read {
    // Whatever the capitals: a heading -- "THE 1990S" -- has a capital S.
    let low = text.to_lowercase();
    let decade = |year| Some(Spec { year: Some(year), ..spec(Kind::Decade) });
    if let Some(m) = FULL_DECADE.search(&low, 0) {
        return Ok(decade(whole_number(&m, 1) * 10));
    }
    if let Some(m) = SHORT_DECADE.search(&low, 0) {
        let tens = whole_number(&m, 2);
        let year = if tens <= 2 { 2000 } else { 1900 } + tens * 10;
        let confidence = if m.get(1) == Some("'") { 1.0 } else { 0.8 };
        return Ok(decade(year).map(|s| Spec { confidence, ..s }));
    }
    let named = NAMED_DECADE.search(&low, 0).and_then(|m| number_of(DECADE_WORDS, m.get(1)?));
    Ok(named.and_then(decade))
}

pattern! { DAY_WITH_ENDING = r"\b(\d{{1,2}})(?:st|nd|rd|th)\b" }

/// "the 15th", "on the 1st" -- a day of the current month.
///
/// Weak on purpose: a bare ordinal is far more often a list position than a date, so this only
/// survives where a cue vouches for it.
pub fn p_ordinal_day(text: &str, _: &Config) -> Read {
    let day = DAY_WITH_ENDING.search(text, 0).map(|m| whole_number(&m, 1));
    let Some(day) = day.filter(|d| (1..=31).contains(d)) else { return Ok(None) };
    Ok(Some(Spec {
        unit: Some(Grain::Month),
        day_of_period: Some(day),
        confidence: 0.8,
        ..spec(Kind::ThisPeriod)
    }))
}

/// "EOD", "COB Friday" -- a deadline landing on a whole day.
///
/// A weekday after it settles the matter. On its own the acronym has to be capitalised, because
/// "cob" in lower case is far more often corn than close of business.
pub fn p_close_of_business(text: &str, _: &Config) -> Read {
    let written = strip(text);
    if let Some(m) = WEEKDAY_RE.search(&written.to_lowercase(), 0) {
        let index = number_of(WEEKDAYS, m.get(1).unwrap_or(""));
        return Ok(Some(Spec { index, direction: 0, ..spec(Kind::Weekday) }));
    }
    let acronym = written.split(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("");
    let capitals = !acronym.is_empty() && acronym.chars().all(|c| c.is_ascii_uppercase());
    Ok(capitals.then(|| Spec { direction: 0, ..spec(Kind::DayKeyword) }))
}

pattern! { NUMERIC_DAY = r"(\d{{1,4}})[/.-](\d{{1,2}})[/.-](\d{{1,4}})" }

/// A date of numbers alone, read as the settings say.
///
/// A part above 12 can only be a day, so what is clear reads right regardless -- and is certain:
/// only when either number could be the month is the order a guess.
pub fn p_numeric(text: &str, cfg: &Config) -> Read {
    let Some(m) = NUMERIC_DAY.whole(strip(text)) else { return Ok(None) };
    let (a, b, c) = (whole_number(&m, 1), whole_number(&m, 2), whole_number(&m, 3));
    let year_first = m.get(1).is_some_and(|y| y.chars().count() == 4);
    let (year, mut month, mut day) = match cfg.date_order {
        _ if year_first => (a, b, c),
        DateOrder::Ymd => (a, b, c),
        DateOrder::Mdy => (c, a, b),
        DateOrder::Dmy => (c, b, a),
    };
    if month > 12 && day <= 12 {
        (month, day) = (day, month); // it can only be the other way round
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Ok(None);
    }
    let year = if year < 100 { pivot_year(&year.to_string(), cfg) } else { year };
    let either_way = !year_first && day <= 12 && day != month;
    Ok(Some(Spec {
        year: Some(year),
        month: Some(month),
        day: Some(day),
        confidence: if either_way { 0.9 } else { 1.0 },
        ..spec(Kind::AbsDay)
    }))
}

pattern! { DAY_LED (i) = r"\s*(\d{{1,2}})(?:st|nd|rd|th)?\s*" }
pattern! { TWO_DIGITS_LAST = r"\s+(\d{{2}})\s*$" }

pub fn p_day_month_year(text: &str, cfg: &Config) -> Read {
    let Some(m) = DAY_LED.at(text, 0) else { return Ok(None) };
    let Some(month) = month_in(text) else { return Ok(None) };
    // "2nd March last year": REGRESSION -- the "last year" was matched and then not read, so the
    // answer was this year's 2 March at full confidence.
    let (mut year, _, year_offset) = period_suffix(text, cfg)?;
    let basis = year.and_then(|_| month_year_basis(text)); // "15 June FY25", as a month
    if year.is_none() && year_offset.is_none() {
        // "15 Mar 24". Two digits are normally too ambiguous to be a year, but here the day is
        // already there, so nothing else is left for them to be.
        let short = TWO_DIGITS_LAST.search(text, 0);
        year = short.and_then(|s| s.get(1)).map(|digits| pivot_year(digits, cfg));
    }
    let day = Some(whole_number(&m, 1));
    Ok(Some(Spec { year, month: Some(month), day, basis, year_offset, ..spec(Kind::AbsDay) }))
}

pattern! { MONTH_THEN_DAY (i) = r"{MONTH}\.?\s+(?:the\s+)?(\d{{1,2}})(st|nd|rd|th)?" }

/// "January 15, 2024", "march 3" -- and the ambiguous "jan 24".
///
/// Only two digits with no year beside them are actually in doubt. Everything else settles itself:
/// an ending or a single digit is a day, a year means the number beside it is a day, and anything
/// above 31 can only be a year.
pub fn p_month_day_year(text: &str, cfg: &Config) -> Read {
    let Some(month) = find_month(text) else { return Ok(None) };
    let Some(m) = MONTH_THEN_DAY.search(text, 0) else { return Ok(None) };
    let digits = m.get(1).unwrap_or("");
    let value = whole_number(&m, 1);
    let month = Some(month);
    let (year, _, year_offset) = period_suffix(text, cfg)?;
    let has_year = year.is_some() || year_offset.is_some();
    if has_year || m.get(2).is_some() || digits.chars().count() == 1 {
        let basis = year.and_then(|_| month_year_basis(text));
        let day = Some(value);
        return Ok(Some(Spec { year, month, day, basis, year_offset, ..spec(Kind::AbsDay) }));
    }
    if value > 31 || cfg.month_number == MonthNumber::Year {
        let year = Some(pivot_year(digits, cfg));
        return Ok(Some(Spec { month, year, ..spec(Kind::AbsMonth) }));
    }
    Ok(Some(Spec { month, day: Some(value), ..spec(Kind::AbsDay) }))
}

fn fiscal_year(label: i64) -> Spec {
    Spec { year: Some(label), basis: Some(Basis::Fiscal), ..spec(Kind::AbsYear) }
}

/// One fiscal year written with both its calendar years: "FY2024-25".
///
/// REGRESSION: the second year was taken as the label whatever the convention, so where years are
/// named by their start "FY2024-25" came back as the year from April 2025.
pub fn p_fy_range(text: &str, cfg: &Config) -> Read {
    let label = fy_label_of_span(text, cfg).ok_or_else(|| not_one_fiscal_year(text))?;
    Ok(Some(fiscal_year(label)))
}

pattern! { SPLIT_YEAR_RE = r"\s*((?:19|20)\d{{2}})\s*[-/]\s*(\d{{2}}|\d{{4}})\s*" }

/// "2024-25", "2012/13" -- with no FY in front, `year_basis` decides.
///
/// In a finance team it is a fiscal year; to anyone else, two years. Nothing in the phrase says
/// which, so it is read the way every other year is. On a fiscal basis it is the fiscal year
/// 2024-25; on a calendar one, 2024 to 2025 -- the two years come back as a span, each end its own,
/// exactly as "2024-2025" does.
pub fn p_split_year(text: &str, cfg: &Config) -> Result<Option<Reading>> {
    let Some(m) = SPLIT_YEAR_RE.whole(text) else { return Ok(None) };
    let (first, second) = (whole_number(&m, 1), whole_number(&m, 2));
    if (first + 1) % 100 != second % 100 {
        return Err(Error::value(format!(
            "{} is not one fiscal year, whose second year follows the first; if it is a run of \
             years, write it as one -- '2024 to 2030'",
            quoted(strip(text))
        )));
    }
    if cfg.effective_year_basis() == Basis::Fiscal {
        return Ok(fy_label_of_span(text, cfg).map(|label| Reading::One(fiscal_year(label))));
    }
    let end = |group: usize, year: i64| {
        let (start, end) = m.span(group).unwrap_or((0, 0));
        (Spec { year: Some(year), confidence: 0.8, ..spec(Kind::AbsYear) }, start, end)
    };
    Ok(Some(Reading::Several(vec![end(1, first), end(2, first + 1)])))
}

pattern! { YEAR_MONTH = r"((?:19|20)\d{{2}})[-/](\d{{1,2}})" }
pattern! { MONTH_YEAR = r"(\d{{1,2}})[-/]((?:19|20)\d{{2}})" }

/// "2024-03", "2024/03", "03/2024", "03-2024" -- a month written as numbers.
///
/// "2011-12" is also how a fiscal year is written. `year_basis` decides, as it does for "2024-25":
/// on a fiscal basis it is the fiscal year 2011-12, on a calendar one December 2011, the ISO
/// reading.
pub fn p_numeric_month(text: &str, cfg: &Config) -> Read {
    let written = strip(text);
    let year_first = YEAR_MONTH.whole(written);
    let is_year_first = year_first.is_some();
    let Some(m) = year_first.or_else(|| MONTH_YEAR.whole(written)) else { return Ok(None) };
    let (a, b) = (whole_number(&m, 1), whole_number(&m, 2));
    let (year, month) = if is_year_first { (a, b) } else { (b, a) };
    if !(1..=12).contains(&month) {
        return Ok(None);
    }
    let two_digits = m.get(2).is_some_and(|d| d.chars().count() == 2);
    let fiscal = cfg.effective_year_basis() == Basis::Fiscal;
    if fiscal && is_year_first && two_digits && (year + 1) % 100 == month {
        if let Some(label) = fy_label_of_span(written, cfg) {
            return Ok(Some(fiscal_year(label)));
        }
    }
    Ok(Some(Spec { year: Some(year), month: Some(month), ..spec(Kind::AbsMonth) }))
}

pattern! { ISO_WEEK_DAY (i) = r"\s*((?:19|20)\d{{2}})-?w(\d{{2}})-?([1-7])\s*" }

/// "2024-W11-5" -- an ISO week date: the year, the week, the day of the week.
pub fn p_iso_week_day(text: &str, _: &Config) -> Read {
    let Some(m) = ISO_WEEK_DAY.whole(text) else { return Ok(None) };
    let week = whole_number(&m, 2);
    let start = iso_week_range(whole_number(&m, 1), week)
        .map_err(|_| Error::value(format!("Invalid week: {week}")))?
        .start;
    let day = start.and_then(|s| s.plus_days(whole_number(&m, 3) - 1));
    Ok(day.map(|d| Spec {
        year: Some(d.year()),
        month: Some(d.month()),
        day: Some(d.day()),
        ..spec(Kind::AbsDay)
    }))
}

fn to_date_unit(word: &str) -> Grain {
    match word {
        "m" | "month" | "mth" => Grain::Month,
        "q" | "quarter" | "qtr" => Grain::Quarter,
        "w" | "week" => Grain::Week,
        _ => Grain::Year,
    }
}

pattern! { YEAR_LED (i) = r"\s*((?:19|20)\d{{2}}|{MARKED_YEAR})[\s-]+(?=[ymq])" }

/// YTD, MTD, QTD, WTD -- short, spelt out or "so far" -- with a basis, a year, a month to run to,
/// or a step back.
///
/// REGRESSION: "fiscal year to date" and "FY YTD" were the *calendar* year to date -- the basis was
/// dropped; "2024-YTD" ran from 2024 to today; "YTD last year" and "YTD through March 2024" were
/// two dates each; "this year so far" was the whole year.
pub fn p_to_date(text: &str, cfg: &Config) -> Read {
    // One blank for a run of them: the searches below would try a long run from every blank.
    let text = &one_spaced(text);
    let low = &text.to_lowercase();
    let which = TD_WHICH.search(low, 0);
    let which = which.as_ref().and_then(|m| (1..=3).find_map(|group| m.get(group)));
    let unit = which.map_or(Grain::Year, to_date_unit);
    let year_back = TD_YEAR_BACK.is_in(low);
    let back = year_back || TD_UNIT_BACK.is_in(low);
    let mut made = spec(Kind::ToDate);
    made.unit = Some(unit);
    made.direction = if back { -1 } else { 0 };
    if year_back && unit != Grain::Year {
        // "last year's MTD": the month so far, a year back -- not last month's.
        (made.direction, made.year_offset) = (0, Some(-1));
    }
    let stated = if TD_FISCAL.is_in(low) {
        Some(Basis::Fiscal)
    } else {
        TD_CALENDAR.is_in(low).then_some(Basis::Calendar)
    };
    let month = find_month(low);
    // The year may be on either side: "December FY24 MTD", "December MTD FY24". REGRESSION: one
    // before the to-date was dropped, and "December FY23 YTD" was the last December's.
    let mut dated = text.as_str();
    if let Some((start, _)) = month.and_then(|_| TD_LAST.find(text, 0)) {
        dated = &text[..start];
    }
    if cfg.effective_year_basis() != Basis::Fiscal && PLAIN_SPLIT.is_in(dated) {
        dated = text; // "March 2024-25 YTD": two calendar years, and the first is the month's
    }
    let (mut year, mut basis) = year_from_suffix(dated, cfg)?;
    let lead = YEAR_LED.at(text, 0);
    let lead = lead.as_ref().and_then(|m| m.get(1));
    if let (None, Some(first)) = (year, lead) {
        // "2024 YTD": the year first, as a column heading puts it.
        (year, basis) = parse_year_token(first, cfg)?;
    }
    if year.is_none() && month.is_some() {
        // "March 2024 YTD", "YTD Mar-24"
        let written = TD_MONTH_YEAR.search(text, 0);
        year = written.and_then(|m| m.get(1)).map(|digits| pivot_year(digits, cfg));
    }
    let tail = YEAR_TAIL_RE.search(dated, 0);
    let year_said = tail.as_ref().and_then(|m| m.get(1)).or(lead);
    if let (Some(month), Some(label), Some(said)) = (month, year, year_said) {
        if month_year_basis(said) == Some(Basis::Fiscal) {
            // The December of FY24 is in 2023; that of a plain 2024 is in 2024, whatever year a
            // year is by default. REGRESSION: "YTD December FY24" ran to the December of 2024.
            year = Some(calendar_year_of(month, label, &cfg.fiscal)?);
        }
    }
    // The year may still be unstated ("YTD March"): then it is the most recent March.
    (made.month, made.year, made.basis) = (month, year, stated.or(basis));
    Ok(Some(made))
}

pattern! { TRAILING_RE = r"[tl](\d{{1,3}})([dwmqy])" }

/// Reporting shorthand: TTM, LTM, T12M, L3M, and L30D, L4W, L4Q, L5Y.
pub fn p_trailing_months(text: &str, _: &Config) -> Read {
    let low = strip(text).to_lowercase();
    let (count, unit) = if low == "ttm" || low == "ltm" {
        (12, Grain::Month)
    } else {
        let Some(m) = TRAILING_RE.whole(&low) else { return Ok(None) };
        let unit = if m.get(2) == Some("d") {
            Grain::Day
        } else {
            to_date_unit(m.get(2).unwrap_or(""))
        };
        (whole_number(&m, 1), unit)
    };
    if !(1..=if unit == Grain::Day { 999 } else { 60 }).contains(&count) {
        return Ok(None);
    }
    // "last 30 days" is as the settings say. The others are always anchored: TTM is the last twelve
    // *completed* months, which is the whole reason the figure gets quoted, and rolling it would
    // make it incomparable from period to period.
    let anchor = (unit != Grain::Day).then_some(Anchor::Anchored);
    let (count, unit) = (Some(count), Some(unit));
    Ok(Some(Spec { count, unit, direction: -1, anchor, ..spec(Kind::Relative) }))
}

pattern! {
    FYE_TWO_DIGITS (i) =
        r"\s*(?:the\s+)?(?:f\.?y\.?e\.?|{FY_WORD}[\s-]*end(?:ing|ed|s)?)\s+(\d{{2}})\s*"
}
pattern! {
    SHORT_ENDING (i) = r"\s*(?:the\s+)?(q/?e|y/?e|f\.?y\.?e\.?)(?:\s*[:,-]\s*|\s+)(.+)$"
}
pattern! { MONTHS_ENDING (i) = r"\s*(?:the\s+)?(\d{{1,2}})\s*m\s+(to|ended|ending)\s+(.+)$" }
pattern! {
    YEAR_THEN_ENDING (i) =
        r"\s*((?:19|20)\d{{2}}|{FY_YEAR})\s+(?:((?:{BASIS_WORD}\s+)?year|{FY_WORD}|{CY_WORD})"
        r"[\s-]+(?:end(?:ing|ed)?|close)|(f\.?y\.?e\.?))\s*"
}
pattern! { SAYS_FY (i) = r"(?:fiscal|financial|tax|f\.?y)" }
pattern! { SAYS_CY (i) = r"(?:calendar|c\.?y)" }
pattern! {
    PERIOD_ENDING (i) =
        r"\s*(?:the\s+)?(?:({NUM})\s+)?(half[\s-]?years?|{FY_WORD}|{CY_WORD}|{UNIT})"
        r"(?:\s+period)?(?:\s+|-)(end(?:ing|ed|s)?|close|to)(?:\s*,\s*|\s+)(.+)$"
}
pattern! { WEEK_ENDING (i) = r"\s*()(w/e|w\.e\.)()\s+(.+)$" }
pattern! { FY_WORD_RE = "{FY_WORD}" }
pattern! { CY_WORD_RE = "{CY_WORD}" }
pattern! { ISO_ALONE = r"\s*\d{{4}}-\d{{1,2}}-\d{{1,2}}\s*" }
pattern! { NUMERIC_ALONE = r"\s*\d{{1,2}}[/.-]\d{{1,2}}[/.-]\d{{2,4}}\s*" }
pattern! { MONTH_DAY_LED (i) = r"\s*{MONTH}\s+\d{{1,2}}(?:st|nd|rd|th)?(?!\d)" }

/// "quarter ending June 2024", "the 12 months to March 2024", "six months ended 30 June".
///
/// Annual-report phrasing names a period by where it stops, and two parts of it were lost. A count
/// was dropped, so "12 months ending March 2024" came back as one month; and "to" was not read at
/// all, so "six months to June 2024" and "the year to March 2024" came back as the month alone.
pub fn p_period_ending(text: &str, cfg: &Config) -> Read {
    // Reporting shorthand, read as its words: "QE June 2024" is the quarter ended June 2024, "YE"
    // the year ended and "FYE" the fiscal year ended, "12M to March 2024" twelve months to it;
    // "2024 year end" is "year end 2024", the year 2024. REGRESSION: that last one was the end of
    // this year, and the rest read only their month; and "FYE 2024" was the calendar year 2024.
    if let Some(m) = FYE_TWO_DIGITS.whole(text) {
        // Two digits after a fiscal year's end are its year, as "FYE '24" already was. REGRESSION:
        // they were this fiscal year's end, the year dropped.
        let year = pivot_year(m.get(1).unwrap_or(""), cfg);
        return p_period_ending(&format!("fiscal year ended {year}"), cfg);
    }
    // "FYE: 2024" and "FYE-2024" as a heading writes them, too.
    if let Some(m) = SHORT_ENDING.at(text, 0) {
        let word = m.get(1).unwrap_or("").to_lowercase().replace(['.', '/'], "");
        let unit = match word.as_str() {
            "fye" => "fiscal year",
            word if word.starts_with('q') => "quarter",
            _ => "year",
        };
        return p_period_ending(&format!("{unit} ended {}", m.get(2).unwrap_or("")), cfg);
    }
    if let Some(m) = MONTHS_ENDING.at(text, 0) {
        let [n, word, rest] = [1, 2, 3].map(|group| m.get(group).unwrap_or(""));
        return p_period_ending(&format!("{n} months {word} {rest}"), cfg);
    }
    if let Some(m) = YEAR_THEN_ENDING.whole(text) {
        // "2024 year end", "2024 fiscal year end", "2024 FYE": the year written first -- "year" as
        // `year_basis` says, a calendar year the calendar's, anything fiscal the fiscal year's. An
        // FY label first is that fiscal year, as "FYE FY24" is: "FY24 FYE". REGRESSION: "2024 CY
        // end" was FY2024 on a fiscal basis, and "FY24 FYE" FY24 beside this fiscal year's end.
        let year = m.get(1).unwrap_or("");
        if !year.starts_with(|c| digit(c).is_some()) {
            return Ok(parse_year_token(year, cfg)?.0.map(fiscal_year));
        }
        let unit = match m.get(2).or(m.get(3)).unwrap_or("") {
            said if SAYS_FY.starts(said) => "fiscal year",
            said if SAYS_CY.starts(said) => "calendar year",
            _ => "year",
        };
        return p_period_ending(&format!("{unit} end {year}"), cfg);
    }
    // "w/e 15/03/2024": week ending, as timesheets and statements abbreviate it.
    let Some(m) = PERIOD_ENDING.at(text, 0).or_else(|| WEEK_ENDING.at(text, 0)) else {
        return Ok(None);
    };
    let unit_said = m.get(2).unwrap_or("");
    let word = unit_said.to_lowercase();
    let calendar = CY_WORD_RE.is_all(&word);
    let is_fiscal_word = FY_WORD_RE.is_all(&word);
    let unit = if word.starts_with("half") {
        Some(Grain::Half)
    } else if word.starts_with('w') {
        Some(Grain::Week)
    } else if is_fiscal_word || calendar {
        Some(Grain::Year) // "FY ending June 30, 2024": twelve months to then, whatever the settings
    } else {
        unit_of(unit_said)
    };
    let count = m.get(1).filter(|n| !n.is_empty()).map_or(Some(1), word_to_int);
    let (Some(unit), Some(count)) = (unit, count.filter(|n| *n >= 1)) else { return Ok(None) };
    // "3 days to March" counts down to something; it is not a period that ends in March.
    let to = m.get(3).is_some_and(|w| w.eq_ignore_ascii_case("to"));
    if to && unit <= Grain::Week {
        return Ok(None);
    }
    let count = count * scale_of(unit_said);
    let ending = Spec { unit: Some(unit), count: Some(count), ..spec(Kind::PeriodEnding) };
    let tail = m.get(4).unwrap_or("");
    // An end given as a day -- "30 June 2024", "June 30, 2024", "31/03/2024" -- and not a month.
    let mut day = if ISO_ALONE.is_all(tail) {
        p_iso(tail, cfg)?
    } else if NUMERIC_ALONE.is_all(tail) {
        p_numeric(tail, cfg)?
    } else {
        p_day_month_year(tail, cfg)?
    };
    if day.is_none() && MONTH_DAY_LED.starts(tail) {
        day = p_month_day_year(tail, cfg)?;
    }
    if let Some(day) = day.filter(|d| d.kind == Kind::AbsDay) {
        return Ok(Some(Spec { month: day.month, day: day.day, year: day.year, ..ending }));
    }
    let month = find_month(tail);
    let (year, basis) = year_from_suffix(tail, cfg)?;
    match (month, year) {
        (None, None) => return Ok(None),
        (None, Some(year)) if calendar && count == 1 => {
            // "calendar year end 2024", "CY end 2024": the calendar year 2024, on any basis.
            // REGRESSION: "calendar" was dropped -- the fiscal year on a fiscal basis -- and "CY
            // end 2024" was the end of 2024, September to December.
            let basis = Some(Basis::Calendar);
            return Ok(Some(Spec { year: Some(year), basis, ..spec(Kind::AbsYear) }));
        }
        (None, Some(year)) if is_fiscal_word => {
            // The basis the year states, not one "of" brings from `of_year_basis`: "fiscal year
            // end of 2024" names no label.
            if stated_basis(tail) == Some(Basis::Fiscal) {
                // "FYE FY24": a fiscal year named by its label is that fiscal year, whichever year
                // its label is taken from. REGRESSION: it was read as the year FY24's number ends
                // in, a year early with a start-year label.
                return Ok(Some(fiscal_year(year)));
            }
            // "fiscal year ended 2024", "FYE 2024": a year alone names the fiscal year that ends
            // in it -- April 2023 to March 2024 with an April year, whichever label that year
            // carries. A month or a day given says where it ends instead, whatever the settings:
            // "FY ending June 30, 2024".
            let month = cfg.fiscal.end_month();
            if count == 1 {
                let last = Date::new(year, month, 1)
                    .ok_or_else(|| Error::value(format!("year {year} is out of range")))?;
                return Ok(Some(fiscal_year(fiscal_year_of(last, &cfg.fiscal))));
            }
            return Ok(Some(Spec { month: Some(month), year: Some(year), ..ending }));
        }
        _ => {}
    }
    // "calendar year ending June 2024" says which kind it is.
    let basis = if calendar { Some(Basis::Calendar) } else { basis };
    Ok(Some(Spec { month, year, basis, ..ending }))
}

pub fn p_weekday(text: &str, _: &Config) -> Read {
    let low = strip(text).to_lowercase();
    let Some(m) = WEEKDAY_RE.search(&low, 0) else { return Ok(None) };
    let word = m.get(1).unwrap_or("");
    let direction = if PAST_RE.starts(&low) {
        -1
    } else {
        // "Monday next", as the British say.
        i64::from(FUTURE_RE.starts(&low) || low.ends_with(" next"))
    };
    let confidence = if direction != 0 || low != word { 1.0 } else { 0.8 };
    let index = number_of(WEEKDAYS, word);
    Ok(Some(Spec { index, direction, confidence, ..spec(Kind::Weekday) }))
}

pattern! {
    WEEKDAYS_OF_WEEK (i) =
        r"\s*({WEEKDAY_ALT})(?:\s*(?:-|to|through|thru|till|until)\s*({WEEKDAY_ALT}))?"
        r"\s+(?:of\s+)?(?:the\s+)?(last|previous|prior|this|next|following|coming)\s+week"
}

/// "Friday last week", "Monday to Friday last week", "Wednesday of next week".
///
/// REGRESSION: only "last week" was read, so "Monday to Friday last week" came back as the whole
/// seven days, at full confidence.
pub fn p_weekday_of_week(text: &str, _: &Config) -> Read {
    let Some(m) = WEEKDAYS_OF_WEEK.at(text, 0) else { return Ok(None) };
    let weekday = |group| number_of(WEEKDAYS, &m.get(group)?.to_lowercase());
    let first = weekday(1).unwrap_or(0);
    let direction = match m.get(3).unwrap_or("").to_lowercase().as_str() {
        "last" | "previous" | "prior" => -1,
        "this" => 0,
        _ => 1,
    };
    let unit = Some(Grain::Week);
    let week = if direction == 0 {
        Spec { unit, ..spec(Kind::ThisPeriod) }
    } else {
        let anchor = Some(Anchor::Anchored);
        Spec { count: Some(1), unit, direction, anchor, ..spec(Kind::Relative) }
    };
    Ok(Some(Spec { weekday_span: Some((first, weekday(2).unwrap_or(first))), ..week }))
}
