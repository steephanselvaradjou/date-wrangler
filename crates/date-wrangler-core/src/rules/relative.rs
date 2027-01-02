use crate::config::Config;
use crate::fold::number;
use crate::pattern::Groups;
use crate::rules::counted::*;
use crate::rules::dates::{p_day_month_year, p_iso, p_month_day_year, p_numeric, p_ordinal_day};
use crate::rules::parts::*;
use crate::rules::periods::{counted, p_month, p_quarter, period_basis, target_spec};
use crate::rules::periods::{NTH_OF, NTH_TARGET};
use crate::spec::{Kind, Part, Spec};
use crate::text::{any_of, is_space, joined, one_spaced, strip, Text};
use crate::types::{Anchor, Basis, Grain, Mod};
use crate::vocab::{find_month, number_of, ordinal_to_int, word_to_int, Numbers};
use crate::vocab::{ANY_OF_ORDINALS, WEEKDAYS};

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

fn spec(kind: Kind) -> Spec {
    Spec::new(kind)
}

pattern! { YEAR_FIRST = r"\d{{4}}-" }
pattern! { DAY_FIRST = r"\d{{1,2}}[/.]" }
pattern! { NTH_ALONE (i) = r"\d{{1,2}}(?:st|nd|rd|th)\s*" }
pattern! { DIGIT = r"\d" }
pattern! { MONTH_THEN_DAY (i) = r"{MONTH}\s+\d{{1,2}}(?:st|nd|rd|th)?(?!\d)" }

/// "the week of 5 October", "the quarter of June", "week commencing 5 October".
///
/// REGRESSION: only the date was read, so "the week of 5 October" was that one day at full
/// confidence. "of" names the period that holds the date; "commencing" (or "beginning", "starting",
/// "w/c") the seven days from it.
pub fn p_within(text: &str, cfg: &Config) -> Read {
    let Some(head) = WITHIN_HEAD.at(text, 0) else { return Ok(None) };
    let rest = &text[head.end()..];
    // Pick the reader by shape: "June 2024" must not be read as 20 June.
    let one = if YEAR_FIRST.starts(rest) {
        p_iso(rest, cfg)?
    } else if DAY_FIRST.starts(rest) {
        p_numeric(rest, cfg)?
    } else if NTH_ALONE.is_all(rest) {
        // "week of" says that it is a date
        p_ordinal_day(rest, cfg)?.map(|s| Spec { confidence: 1.0, ..s })
    } else if DIGIT.starts(rest) {
        p_day_month_year(rest, cfg)?
    } else if MONTH_THEN_DAY.starts(rest) {
        p_month_day_year(rest, cfg)?
    } else {
        p_month(rest, cfg)?
    };
    let Some(one) = one else { return Ok(None) };
    if head.name("from").is_some() {
        let one_day = one.kind == Kind::AbsDay || one.day_of_period.is_some();
        return Ok(one_day.then_some(Spec { week_from: true, ..one }));
    }
    Ok(Some(Spec { within: head.name("unit").and_then(unit_of), ..one }))
}

pattern! {
    COUNTED_FROM_THE_END (i) =
        r"\s*(?:the\s+)?(?P<nth>{FROM_THE_END})\s+(?P<unit>{END_UNIT}){NTH_OF}(?P<of>.+)$"
}
pattern! { BUSINESS_FIRST (i) = "{EDGE_BIZ}" }
pattern! { THE_THEN_THE_YEAR (i) = r"\s*(?:the\s+)?{THE_YEAR}" }
pattern! { THE_YEAR_FIRST (i) = r"\s*{THE_YEAR}" }

/// "the 2nd last Monday of June", "the second to last day of the month", "the penultimate week of
/// 2024".
pub fn p_from_the_end(text: &str, cfg: &Config) -> Read {
    let Some(m) = COUNTED_FROM_THE_END.at(text, 0) else { return Ok(None) };
    let nth = strip(m.name("nth").unwrap_or("")).to_lowercase();
    let word = nth.split(|c| is_space(c) || c == '-').next().unwrap_or("");
    let back = if matches!(word, "next" | "penultimate") { Some(2) } else { ordinal_to_int(word) };
    let of = m.name("of").unwrap_or("");
    let (target, Some(back)) = (nth_target(of, cfg)?, back) else { return Ok(None) };
    let Some(target) = target else { return Ok(None) };
    let unit = m.name("unit").unwrap_or("").to_lowercase();
    let unit = unit.trim_end_matches('.');
    // Five of a weekday is a month's most, as it is counted from the start.
    if unit.starts_with("weekend") || unit.starts_with("wknd") {
        let nth_weekday = Some((-back, SATURDAY));
        let whole = Spec { nth_weekday, whole_weekend: true, ..target };
        return Ok((back <= MOST_WEEKDAYS).then_some(whole));
    }
    if let Some(day) = number_of(WEEKDAYS, unit) {
        let nth = Spec { nth_weekday: Some((-back, day)), ..target };
        return Ok((back <= MOST_WEEKDAYS).then_some(nth));
    }
    if unit.ends_with("day") || unit.ends_with("date") {
        let pick_business_day = BUSINESS_FIRST.starts(unit);
        return Ok(Some(Spec { day_of_period: Some(-back), pick_business_day, ..target }));
    }
    if unit.starts_with('q') {
        // A quarter is labelled with its year, as "the last quarter of 2024" is.
        if back > 4 || !is_year(&target) {
            return Ok(None);
        }
        let from_the_end = ["fourth", "third", "second", "first"];
        // "the 0th last quarter" is the first one, as counting round from the end has it.
        let nth = from_the_end[(back - 1).rem_euclid(4) as usize];
        return p_quarter(&format!("{nth} quarter of {}", THE_THEN_THE_YEAR.off(of)), cfg);
    }
    let grain = if unit.starts_with('w') { Grain::Week } else { Grain::Month };
    Ok(Some(Spec { sub_period: Some((-back, 1, grain)), ..target }))
}

pattern! {
    SUB_PERIOD (i) =
        r"\s*(?:the\s+)?({NTH_STRICT})\s+(?:({NUM})\s+)?({SUB_UNIT}){NTH_OF}(.+)$"
}

/// "the first week of April", "the last month of the year", "the last quarter of 2024", "the first
/// 3 months of 2024".
///
/// The ordinal used to be lost along with its unit. "the first week of April" came back as all of
/// April, and "the last quarter of 2024" as two matches -- "last quarter", counted back from today,
/// and 2024 -- the first of them confidently wrong.
pub fn p_sub_period(text: &str, cfg: &Config) -> Read {
    let Some(m) = SUB_PERIOD.at(text, 0) else { return Ok(None) };
    let word = m.get(3).unwrap_or("").to_lowercase();
    let unit = if word.starts_with('q') { Some(Grain::Quarter) } else { unit_of(&word) };
    let index = m.get(1).and_then(nth_index).filter(|&i| i != 0);
    let count = m.get(2).map_or(Some(1), word_to_int).filter(|&n| n >= 1);
    let (Some(index), Some(count), Some(unit)) = (index, count, unit) else { return Ok(None) };
    // A run of several units can only be counted from one end or the other.
    if m.get(2).is_some() && index != 1 && index != -1 {
        return Ok(None);
    }
    let of = m.get(4).unwrap_or("");
    let Some(target) = nth_target(of, cfg)? else { return Ok(None) };
    if index > most_of(unit, &target) {
        return Ok(None);
    }
    // "the first fortnight of March" is its first fourteen days.
    let count = count * scale_of(&word);
    if unit != Grain::Quarter {
        return Ok(Some(Spec { sub_period: Some((index, count, unit)), ..target }));
    }
    if !is_year(&target) {
        return Ok(None);
    }
    if m.get(2).is_some() {
        // "the first 3 quarters of 2024": REGRESSION -- read as "3 quarters of 2024" and answered
        // with Q3 alone.
        let few = Spec { sub_period: Some((index, count, unit)), ..target };
        return Ok((count <= 4).then_some(few));
    }
    // A quarter of a year is a quarter labelled with that year, so it is read exactly as "the fourth
    // quarter of 2024" is -- `of_year_basis` and all -- rather than by slicing the calendar year.
    // Only "last"/"final" reach here; "the third quarter of 2024" is the quarter rule's, and the two
    // must not disagree.
    if index != -1 || count != 1 {
        return Ok(None);
    }
    p_quarter(&format!("fourth quarter of {}", THE_YEAR_FIRST.off(of)), cfg)
}

/// The highest number that a `unit` of `target` can have.
fn most_of(unit: Grain, target: &Spec) -> i64 {
    match unit {
        Grain::Day => 31,
        // Weeks in what holds them: "the 20th week of FY25" and "the 10th week of Q1" are weeks, as
        // "fiscal week 20 FY25" and "week 10 of Q1" are. REGRESSION: both were refused, five being a
        // month's most. A calendar year keeps five: its numbered weeks are ISO weeks.
        Grain::Week
            if target.basis == Some(Basis::Fiscal)
                || !is_year(target)
                || target.kind == Kind::PeriodEnding =>
        {
            weeks_in(target)
        }
        Grain::Week => 5,
        Grain::Month => 12,
        Grain::Quarter => 4,
        Grain::Half | Grain::Year => 0,
    }
}

pattern! { NAMED_THEN_PART (i) = r"\s*(.+?)(?:'s)?\s+({PART})\s*" }
pattern! { PART_THEN_NAMED (i) = r"\s*(?:the\s+)?({FIRST_FEW})\s+(.+)" }

/// "last year's first 3 quarters", read as "the first 3 quarters of last year" is. REGRESSION: it
/// was all of last year, at full confidence, and this year's Q3.
pub fn p_part_of_named(text: &str, cfg: &Config) -> Read {
    let (named, part) = if let Some(m) = NAMED_THEN_PART.whole(text) {
        (m.get(1), m.get(2))
    } else if let Some(m) = PART_THEN_NAMED.whole(text) {
        (m.get(2), m.get(1))
    } else {
        return Ok(None);
    };
    let (named, part) = (named.unwrap_or(""), part.unwrap_or(""));
    let whole = format!("{part} of {named}");
    let low = part.to_lowercase();
    if number_of(WEEKDAYS, low.rsplit(is_space).next().unwrap_or("")).is_some() {
        return p_nth_weekday(&whole, cfg);
    }
    if low.ends_with("day") {
        return p_edge_day(&whole, cfg);
    }
    if low.ends_with("weekend") || low.ends_with("wknd") {
        return p_nth_weekend(&whole, cfg);
    }
    p_sub_period(&whole, cfg)
}

pattern! { ITS_QUARTER (i) = r"\b({ONE_OF_TWO})\s+(?:quarter|qtr)" }
pattern! { THE_HALF (i) = r"\b{A_HALF}" }

/// REGRESSION: "the last quarter of H1" was refused, and "the first quarter of H2" was this year's
/// Q1, flagged.
pub fn p_quarter_of_half(text: &str, cfg: &Config) -> Read {
    let index = ITS_QUARTER.search(text, 0).and_then(|m| nth_index(m.get(1)?));
    let Some(half) = THE_HALF.search(text, 0) else { return Ok(None) };
    let (target, Some(index)) = (nth_target(half.whole(), cfg)?, index) else { return Ok(None) };
    Ok(target.map(|t| Spec { sub_period: Some((index, 1, Grain::Quarter)), ..t }))
}

pattern! { ORDINAL_OF (i) = r"\s*(?:the\s+)?({ORD})\s+(?:of\s+)?(.+)$" }

/// "1st of next month", "15th of March" -- one day inside a named period.
pub fn p_nth_of(text: &str, cfg: &Config) -> Read {
    let Some(m) = ORDINAL_OF.at(text, 0) else { return Ok(None) };
    let day = m.get(1).and_then(ordinal_to_int).filter(|d| (1..=31).contains(d));
    if day.is_none() {
        return Ok(None);
    }
    Ok(target_spec(m.get(2).unwrap_or(""), cfg)?.map(|t| Spec { day_of_period: day, ..t }))
}

pattern! {
    SAME_PERIOD (i) =
        r"\s*(?:the\s+)?same\s+(?:(?P<basis>{BASIS_WORD})\s+)?(?P<unit>{UNIT}|period)\s+"
        r"{SAME_YEAR_BACK}"
}
pattern! { THIS_TIME_YEAR (i) = r"\s*this\s+time\s+({DIRWORD})\s+year\b" }

/// "same quarter last year", "this time last year" -- today's period, a year back.
///
/// "the same period last year" names no unit: it is the period it is compared with, a year back, and
/// the wrangler fills that in. Here it is a `ThisPeriod` with no unit.
pub fn p_same_period(text: &str, _: &Config) -> Read {
    let Some(m) = SAME_PERIOD.at(text, 0) else {
        let back = THIS_TIME_YEAR.at(text, 0).and_then(|m| Some(direction_of(m.get(1)?)));
        return Ok(back.map(|offset| Spec { year_offset: Some(offset), ..day_away(0) }));
    };
    let year_offset = Some(m.name("dir").map_or(-1, direction_of)); // "a year ago", "LY"
    let word = m.name("unit").unwrap_or("");
    if word.to_lowercase() == "period" {
        return Ok(Some(Spec { year_offset, ..spec(Kind::ThisPeriod) }));
    }
    let Some(unit) = unit_of(word) else { return Ok(None) };
    // "same quarter last FY" is today's fiscal quarter a year back. REGRESSION: it was all of last
    // FY, the "same quarter" unread.
    let basis = period_basis(m.first(&["basis", "ybasis", "fy"]), unit);
    Ok(Some(Spec { unit: Some(unit), year_offset, basis, ..spec(Kind::ThisPeriod) }))
}

/// Today is 0, yesterday -1.
fn day_away(days: i64) -> Spec {
    Spec { direction: days, ..spec(Kind::DayKeyword) }
}

pattern! {
    ROLLING_UNITS (i) = r"\s*(?:the\s+)?(?:rolling|moving|sliding)\s+({NUM})\s+({UNIT})\b"
}

/// "rolling 3 months" -- a window measured back from today, not to unit boundaries.
///
/// Only the words that say so outright. "last 3 months" follows configuration, and "trailing 12
/// months"/TTM stays anchored: in reporting it means the last twelve *completed* months, which is
/// the whole point of quoting it.
pub fn p_rolling(text: &str, _: &Config) -> Read {
    let Some(m) = ROLLING_UNITS.at(text, 0) else { return Ok(None) };
    let (count, unit) = (m.get(1).and_then(word_to_int), m.get(2).and_then(unit_of));
    if count.is_none() || unit.is_none() {
        return Ok(None);
    }
    let anchor = Some(Anchor::Rolling);
    Ok(Some(Spec { count, unit, direction: -1, anchor, ..spec(Kind::Relative) }))
}

pattern! { DAY_BESIDE = r"(?:the )?day (before|after) (\S+)" }

pub fn p_day_keyword(text: &str, _: &Config) -> Read {
    let low = one_spaced(&text.to_lowercase());
    // Idioms, not a modifier plus a day. Read as "before yesterday" they became unbounded ranges
    // reaching back to the beginning of time.
    if let Some(m) = DAY_BESIDE.whole(&low) {
        let side = if m.get(1) == Some("before") { -1 } else { 1 };
        let same = m.get(2).and_then(|w| number_of(DAY_WORDS, w)) == Some(side);
        return Ok(same.then(|| day_away(2 * side)));
    }
    Ok(number_of(DAY_WORDS, &low).map(day_away))
}

pattern! { WHICH_WEEKEND (i) = r"\s*(?:(this|{DIRWORD})\s+)?(?:weekend|wknd)\b" }

/// "this weekend", "next weekend" -- Saturday and Sunday of the week meant.
pub fn p_weekend(text: &str, _: &Config) -> Read {
    let Some(m) = WHICH_WEEKEND.at(text, 0) else { return Ok(None) };
    let word = m.get(1).unwrap_or("this").to_lowercase();
    let direction = if word == "this" { 0 } else { direction_of(&word) };
    Ok(Some(Spec { direction, ..spec(Kind::Weekend) }))
}

/// The unit whose end the letters name: "EOM", "FYE".
fn edge_word(word: &str) -> Option<(Grain, Option<Basis>)> {
    Some(match word {
        "eom" => (Grain::Month, None),
        "eoq" => (Grain::Quarter, None),
        "eoy" => (Grain::Year, None),
        "eow" => (Grain::Week, None),
        "fye" => (Grain::Year, Some(Basis::Fiscal)),
        _ => return None,
    })
}

pattern! {
    WHICH_EDGE (i) = r"\s*(?:the\s+)?({DIRWORD}|this|current)\s+(.+?)\s*"
}
pattern! {
    START_THEN_YEAR (i) =
        r"\s*(?:the\s+)?(?P<basis>{BASIS_WORD}[\s-]+)?(?P<unit>year|yr|{FY_WORD}|{CY_WORD})"
        r"[-\s](?:start|beginning)\s+(?:of\s+)?(?P<year>.+?)\s*"
}
pattern! {
    YEAR_THEN_START (i) =
        r"\s*(?P<year>(?:19|20)\d{{2}})\s+(?:the\s+)?(?P<basis>{BASIS_WORD}[\s-]+)?"
        r"(?P<unit>year|yr|{FY_WORD}|{CY_WORD})[-\s](?:start|beginning)\s*"
}
pattern! { FISCAL_FIRST (i) = r"(?:fiscal|financial|tax|f\.?y)" }
pattern! { CALENDAR_FIRST (i) = r"(?:calendar|c\.?y)" }
pattern! { SHORT_YEAR = r"(?:the )?([fc]) ?y\b" }
pattern! {
    UNIT_EDGE = r"(?:the\s+)?(?:({BASIS_WORD})\s+)?({UNIT})[- ](end|start|beginning|close)"
}

/// "month end", "EOY", "fiscal year end", "FYE" -- the edge of the current period.
///
/// A basis said in front of the unit is kept: "fiscal year end" is the end of the fiscal year,
/// exactly as "the end of the fiscal year" is. REGRESSION: it was read as "year end", the calendar
/// year's, "fiscal" dropped -- and "fiscal year start" its start.
///
/// A direction in front is kept too: "last FYE" is the end of last fiscal year, as "the end of last
/// fiscal year" is, and "last month end" the end of last month. REGRESSION: "last" was dropped --
/// "since last FYE" was this fiscal year's end -- or "end" was.
pub fn p_period_edge(text: &str, cfg: &Config) -> Read {
    if let Some(m) = WHICH_EDGE.whole(text) {
        let inner = p_period_edge(m.get(2).unwrap_or(""), cfg)?;
        let word = m.get(1).unwrap_or("").to_lowercase();
        let this = word == "this" || word == "current";
        return Ok(inner.map(|edge| {
            if this || edge.kind != Kind::ThisPeriod {
                return edge;
            }
            let Spec { unit, basis, part, .. } = edge;
            let direction = direction_of(&word);
            Spec { count: Some(1), unit, direction, basis, part, ..spec(Kind::Relative) }
        }));
    }
    if let Some(m) = START_THEN_YEAR.whole(text).or_else(|| YEAR_THEN_START.whole(text)) {
        // "year start 2024", "fiscal year start FY24", "2024 F.Y. start": the start of that year. A
        // year's end with a year beside it is period_ending's -- "year end 2024" is the year 2024.
        // REGRESSION: "year start 2024" was the start of this year, 2024 dropped, and "2024 F.Y.
        // start" this fiscal year's start.
        let target = target_spec(m.name("year").unwrap_or(""), cfg)?.filter(is_year);
        let said = m.first(&["basis", "unit"]).unwrap_or("");
        let basis = if FISCAL_FIRST.starts(said) {
            Some(Basis::Fiscal)
        } else if CALENDAR_FIRST.starts(said) {
            Some(Basis::Calendar)
        } else {
            None
        };
        return Ok(target.map(|t| {
            let basis = basis.or(t.basis);
            Spec { basis, part: Some(Part::Early), ..t }
        }));
    }
    let low = parted(strip(&text.to_lowercase()));
    if let Some((unit, basis)) = edge_word(&low.replace(' ', "")) {
        let part = Some(Part::Late);
        return Ok(Some(Spec { unit: Some(unit), part, basis, ..spec(Kind::ThisPeriod) }));
    }
    // "FY end", "F.Y. end", "CY end": the year, its basis written short.
    let low = match SHORT_YEAR.at(&low, 0) {
        Some(m) => {
            let full = if m.get(1) == Some("f") { "fiscal year" } else { "calendar year" };
            format!("{full}{}", &low[m.end()..])
        }
        None => low,
    };
    let Some(m) = UNIT_EDGE.whole(&low) else { return Ok(None) };
    let Some(unit) = m.get(2).and_then(unit_of) else { return Ok(None) };
    let late = matches!(m.get(3), Some("end" | "close"));
    let part = Some(if late { Part::Late } else { Part::Early });
    Ok(Some(Spec { unit: Some(unit), part, basis: basis_of(m.get(1)), ..spec(Kind::ThisPeriod) }))
}

/// `text` with each run of blanks, dots and hyphens as one space.
fn parted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if !is_space(c) && c != '.' && c != '-' {
            out.push(c);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out
}

pattern! { IN_UNITS (i) = r"\s*(?:in|after|within)\s+({COUNT})\s+({UNIT})\b" }
pattern! { UNITS_FROM_NOW (i) = r"\s*({COUNT})\s+({UNIT})\s+from\s+now\b" }
pattern! { WITHIN (i) = r"\s*within\b" }

/// "in 3 days", "2 weeks from now".
///
/// One period that far ahead, matching "3 months ago" in the other direction. Not "from today": that
/// names the day counted from, and the count is put on it as on any other day -- "3 months from
/// today" is the 14th of March, as "3 months from 14 December" is.
pub fn p_in_future(text: &str, _: &Config) -> Read {
    // "after 6 months" is a duration from now; "after March" is the `After` modifier and is handled
    // elsewhere. The number is what tells them apart.
    let found = IN_UNITS.at(text, 0).or_else(|| UNITS_FROM_NOW.at(text, 0));
    let Some(m) = found else { return Ok(None) };
    let word = m.get(2).unwrap_or("");
    let (Some(count), Some(unit)) = (m.get(1).and_then(word_to_int), unit_of(word)) else {
        return Ok(None);
    };
    if !WITHIN.starts(text) {
        return Ok(Some(counted(count, word, unit, 1)));
    }
    // "within 30 days" is the whole window, as "within the next 30 days" is. REGRESSION: it was the
    // one day thirty days out.
    let (count, unit) = (Some(count * scale_of(word)), Some(unit));
    Ok(Some(Spec { count, unit, direction: 1, ..spec(Kind::Relative) }))
}

pattern! { MONTHS_M = r"\s*(\d{{1,2}})\s*M(.*)$" }
pattern! { TWO_DIGITS = r"\d{{2}}" }

/// "9M 2024", "9M FY24", "9MFY24" -- the first nine months, as results are reported.
///
/// A capital M only: "9m" is nine metres or minutes far more often than nine months.
pub fn p_months_of_year(text: &str, cfg: &Config) -> Read {
    let Some(m) = MONTHS_M.at(text, 0) else { return Ok(None) };
    let months = m.get(1).and_then(number).filter(|n| (1..=12).contains(n));
    let Some(months) = months else { return Ok(None) };
    let tail = strip(m.get(2).unwrap_or(""));
    let (year, basis) = if TWO_DIGITS.is_all(tail) {
        (Some(pivot_year(tail, cfg)), None)
    } else {
        year_from_suffix(tail, cfg)?
    };
    let sub_period = Some((1, months, Grain::Month));
    Ok(year.map(|_| Spec { year, basis, sub_period, ..spec(Kind::AbsYear) }))
}

pattern! { UP_TO_QUARTER (i) = r".*?\b(?:quarter|qtr)\b" }

/// "the March quarter 2024", "the June quarter" -- a quarter named by its last month.
pub fn p_month_quarter(text: &str, cfg: &Config) -> Read {
    let month = find_month(text);
    if month.is_none() {
        return Ok(None);
    }
    let (year, basis, year_offset) = period_suffix(UP_TO_QUARTER.off(text), cfg)?;
    let (unit, count) = (Some(Grain::Quarter), Some(1));
    Ok(Some(Spec { unit, count, month, year, basis, year_offset, ..spec(Kind::PeriodEnding) }))
}

/// "the final quarter" on its own: the last quarter of the year, Q4.
pub fn p_final_quarter(_: &str, _: &Config) -> Read {
    Ok(Some(Spec { index: Some(4), ..spec(Kind::AbsQuarter) }))
}

/// One period `count` units back or on.
fn units_away(count: i64, unit: Grain, direction: i64) -> Spec {
    Spec { count: Some(count), unit: Some(unit), direction, ..spec(Kind::Ago) }
}

pattern! { UNIT_BEFORE_LAST (i) = r"\s*(?:the\s+)?({UNIT})\s+(before\s+last|after\s+next)" }
pattern! { UNIT_BEFORE (i) = r"\s*(?:the\s+)?({UNIT})\s+(before|after)" }

/// "the month before last", "the year after next" -- two periods back or on.
///
/// REGRESSION: matched nothing at all, and said nothing either.
pub fn p_unit_before_last(text: &str, _: &Config) -> Read {
    Ok(beside(UNIT_BEFORE_LAST.at(text, 0), 2))
}

/// "the year before", "the day after" -- one period back or on.
///
/// On its own it counts from today; with a date after it -- "the day after 15 March" -- it counts
/// from that date (see the wrangler, which joins the two).
pub fn p_unit_before(text: &str, _: &Config) -> Read {
    Ok(beside(UNIT_BEFORE.at(text, 0), 1))
}

/// `times` of the unit that `found` names, before or after.
fn beside(found: Option<Groups>, times: i64) -> Option<Spec> {
    let m = found?;
    let word = m.get(1)?;
    let before = m.get(2)?.to_lowercase().starts_with("before");
    Some(units_away(times * scale_of(word), unit_of(word)?, if before { -1 } else { 1 }))
}

/// A little below certain, as "FY24 M3" is: "the second last year" could be the second one.
const UNITS_BACK_CONFIDENCE: f64 = 0.8;

pattern! {
    NTH_LAST_UNIT (i) = r"\s*(?:the\s+)?(?P<nth>{NTH_BACK}|next)\b.*?(?P<unit>{BACK_UNIT})$"
}

/// "the second last month", "third-last quarter": the month before last, and the quarter before
/// that; "the next to last month" too. REGRESSION: each was last month.
pub fn p_units_back(text: &str, _: &Config) -> Read {
    let Some(m) = NTH_LAST_UNIT.at(text, 0) else { return Ok(None) };
    let word = m.name("nth").unwrap_or("").to_lowercase();
    let count = if word == "next" { Some(2) } else { ordinal_to_int(&word) };
    let (Some(count), Some(unit)) = (count, m.name("unit").and_then(unit_of)) else {
        return Ok(None);
    };
    Ok(Some(Spec { confidence: UNITS_BACK_CONFIDENCE, ..units_away(count, unit, -1) }))
}

pattern! { UP_TO = r"(?:up\s*)?(?:till|until)\b|upto\b|up\s+to\b" }

/// "till date", "as on date", "to present" -- today, as the end of what came before.
///
/// "01/06/2018 to till date" is how a statement is asked for, and the end was dropped: the answer was
/// 1 June alone. The wrangler joins this to the date before it; standing alone, "till date" is
/// everything up to today and "as on date" is today.
pub fn p_till_now(text: &str, _: &Config) -> Read {
    let low = text.to_lowercase();
    let low = strip(&low);
    let modifier = if low.starts_with("as") {
        Some(Mod::AsOf)
    } else {
        UP_TO.starts(low).then_some(Mod::Until)
    };
    Ok(Some(Spec { modifier, ..day_away(0) }))
}

/// "this morning", "tonight": today, but only part of it -- flagged, as "tomorrow morning" is.
pub fn p_part_of_day(_: &str, _: &Config) -> Read {
    Ok(Some(Spec { confidence: 0.5, ..day_away(0) }))
}

/// "in '24" -- the two digits after an apostrophe; the wrangler takes the apostrophe.
pub fn p_quoted_year(text: &str, cfg: &Config) -> Read {
    let digits = strip(text);
    let year = TWO_DIGITS.is_all(digits).then(|| pivot_year(digits, cfg));
    Ok(year.map(|_| Spec { year, confidence: 0.8, ..spec(Kind::AbsYear) }))
}
