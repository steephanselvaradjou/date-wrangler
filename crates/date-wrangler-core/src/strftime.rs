//! A day written by a pattern of C's `strftime`, with the names in English whatever the computer is
//! set to.

use crate::date::{days_in_month, Date};
use crate::error::{Error, Result};
use crate::vocab::{MONTH_DISPLAY, WEEKDAY_DISPLAY};

/// An error if `pattern` has a code that is not known, by name.
pub fn check(pattern: &str) -> Result<()> {
    write(pattern, Date::MIN).map(|_| ())
}

/// `day` by `pattern`. A `-` or `#` after the percent sign leaves the zeros in front of a number out:
/// `%-d` is 5 where `%d` is 05.
pub fn write(pattern: &str, day: Date) -> Result<String> {
    let mut out = String::with_capacity(pattern.len() + 8);
    let mut left = pattern.chars();
    while let Some(c) = left.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut code = left.next();
        let bare = matches!(code, Some('-' | '#'));
        if bare {
            code = left.next();
        }
        let text = code.and_then(|code| written(code, day)).ok_or_else(|| {
            let code: String = code.into_iter().collect();
            let mark = if bare { "-" } else { "" };
            Error::value(format!("%{mark}{code} is no part of a date, in the format {pattern:?}"))
        })?;
        if bare && text.bytes().all(|b| b.is_ascii_digit() || b == b' ') {
            let short = text.trim_start_matches(['0', ' ']);
            out.push_str(if short.is_empty() { "0" } else { short });
        } else {
            out.push_str(&text);
        }
    }
    Ok(out)
}

fn written(code: char, d: Date) -> Option<String> {
    let first = Date::new(d.year(), 1, 1)?;
    let of_year = d.days_since(first);
    let month = MONTH_DISPLAY[d.month() as usize - 1];
    let weekday = WEEKDAY_DISPLAY[d.weekday() as usize];
    let two = |n: i64| format!("{n:02}");
    let as_one = |pattern: &str| write(pattern, d).ok();
    Some(match code {
        'Y' => format!("{:04}", d.year()),
        'C' => two(d.year() / 100),
        'y' => two(d.year() % 100),
        'm' => two(d.month()),
        'B' => month.into(),
        'b' | 'h' => month[..3].into(),
        'd' => two(d.day()),
        'e' => format!("{:2}", d.day()),
        'j' => format!("{:03}", of_year + 1),
        'A' => weekday.into(),
        'a' => weekday[..3].into(),
        'u' => (d.weekday() + 1).to_string(),
        'w' => ((d.weekday() + 1) % 7).to_string(),
        // Weeks from the year's first Sunday, and from its first Monday.
        'U' => two((of_year + 7 - (d.weekday() + 1) % 7) / 7),
        'W' => two((of_year + 7 - d.weekday()) / 7),
        'V' => two(iso_week(d).1),
        'G' => format!("{:04}", iso_week(d).0),
        'g' => two(iso_week(d).0 % 100),
        'F' => as_one("%Y-%m-%d")?,
        'D' | 'x' => as_one("%m/%d/%y")?,
        'c' => as_one("%a %b %e %H:%M:%S %Y")?,
        // A day begins at midnight.
        'H' | 'M' | 'S' => "00".into(),
        'I' => "12".into(),
        'p' => "AM".into(),
        'f' => "000000".into(),
        'R' => "00:00".into(),
        'T' | 'X' => "00:00:00".into(),
        'r' => "12:00:00 AM".into(),
        'z' | 'Z' => String::new(),
        'n' => "\n".into(),
        't' => "\t".into(),
        '%' => "%".into(),
        _ => return None,
    })
}

/// The year and the number of the ISO week that `d` is in: both go by its Thursday.
fn iso_week(d: Date) -> (i64, i64) {
    let days_in = |year: i64| 337 + days_in_month(year, 2);
    let first = Date::new(d.year(), 1, 1).unwrap_or(d);
    let thursday = d.days_since(first) + 3 - d.weekday();
    let (year, thursday) = if thursday < 0 {
        (d.year() - 1, thursday + days_in(d.year() - 1))
    } else if thursday >= days_in(d.year()) {
        (d.year() + 1, thursday - days_in(d.year()))
    } else {
        (d.year(), thursday)
    };
    (year, thursday / 7 + 1)
}
