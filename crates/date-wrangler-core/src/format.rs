//! Ranges as text.

use std::convert::Infallible;

use crate::date::Date;
use crate::error::{Error, Result};
use crate::strftime;
use crate::types::{DateRange, Grain, Mod};
use crate::vocab::MONTH_DISPLAY;

fn format_day(d: Date) -> String {
    format!("{} {}", d.day(), format_month(d))
}

fn format_month(d: Date) -> String {
    format!("{} {}", MONTH_DISPLAY[d.month() as usize - 1], d.year())
}

/// ISO 8601's way of writing a range, with `..` for an open end.
pub fn format_iso(r: &DateRange) -> String {
    let side = |day: Option<Date>| day.map_or("..".to_string(), |day| day.to_string());
    format!("{}/{}", side(r.start), side(r.end))
}

/// Whether the range is of whole calendar months, so that naming months is honest: "MTD" on the 15th
/// is not "October 2026". An open end has nothing to round.
fn whole_months(r: &DateRange) -> bool {
    [r.start, r.end].into_iter().flatten().all(|day| day.day() == 1)
}

/// A phrase that people read, as fine as the period was named: "April 2026 to June 2026", "14 March
/// 2026", "before June 2026", "March 2026 onwards".
pub fn format_range(r: &DateRange) -> String {
    let by_day = matches!(r.grain, Grain::Day | Grain::Week) || !whole_months(r);
    let point = |day: Date| if by_day { format_day(day) } else { format_month(day) };
    let (start, last) = match (r.start, r.end) {
        (None, None) => return "any date".into(),
        (None, Some(end)) if r.modifier == Some(Mod::Before) => {
            return format!("before {}", point(end));
        }
        (None, Some(end)) => {
            return format!("up to {}", point(r.end_inclusive().unwrap_or(end)));
        }
        (Some(start), None) => return format!("{} onwards", point(start)),
        (Some(start), Some(_)) if r.is_empty() => {
            debug_assert!(r.end == Some(start));
            return "an empty period".into();
        }
        (Some(start), Some(end)) => (start, r.end_inclusive().unwrap_or(end)),
    };
    if r.modifier == Some(Mod::AsOf) {
        return format!("as of {}", format_day(start));
    }
    // Whatever it was named as: "MTD" on the 1st is one day.
    if start == last {
        return format_day(start);
    }
    let (from, to) = (point(start), point(last));
    if from == to {
        return from;
    }
    // No "from" in front: the phrase is mostly put after a preposition.
    format!("{from} to {to}")
}

/// [`format_range`], for [`substitute`](crate::substitute).
pub fn as_phrase(r: &DateRange) -> std::result::Result<String, Infallible> {
    Ok(format_range(r))
}

/// How a [`Formatter`] writes. The dates are patterns of `strftime`, and the rest are texts with
/// `{start}` and `{end}` in them, one for each kind of range. A brace that is meant as one is written
/// twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Style {
    /// How a day is written: `%d/%m/%Y`.
    pub date_format: String,
    /// For a range with both ends: `{start} to {end}`.
    pub closed: String,
    /// For a range whose two ends are written the same.
    pub single: String,
    /// For one without an end.
    pub since: String,
    /// For one without a beginning.
    pub until: String,
    /// For "before March", whose `{end}` is always 1 March.
    pub before: String,
    /// For "after March".
    pub after: String,
    /// For "as of 31 March".
    pub as_of: String,
    /// For one with neither a beginning nor an end.
    pub unbounded: String,
    /// Whether `{end}` is the last day in the range, for people, or the first after it, for machines.
    pub inclusive_end: bool,
    /// For both ends of a range that `date_format` would make longer than it is: by "%B %Y", 1 April
    /// to 15 October is "April 2026 to October 2026". None writes just that.
    pub day_format: Option<String>,
}

impl Default for Style {
    fn default() -> Style {
        Style {
            date_format: "%Y-%m-%d".into(),
            closed: "{start} to {end}".into(),
            single: "{start}".into(),
            since: "{start} onwards".into(),
            until: "up to {end}".into(),
            before: "before {end}".into(),
            after: "{start} onwards".into(),
            as_of: "as of {start}".into(),
            unbounded: "any date".into(),
            inclusive_end: true,
            day_format: Some("%Y-%m-%d".into()),
        }
    }
}

/// What writes the dates of a [`Formatter`] and puts them into its texts. A language can have its own
/// `strftime`, with the names of the months in the user's language.
pub trait Words {
    /// What goes wrong when one cannot be written.
    type Error;

    /// `day` by a pattern of `strftime`.
    fn date(&self, pattern: &str, day: Date) -> std::result::Result<String, Self::Error>;

    /// `template` with the two dates in it.
    fn fill(
        &self,
        template: &str,
        start: &str,
        end: &str,
    ) -> std::result::Result<String, Self::Error>;
}

/// The names of months and weekdays in English, wherever the program runs.
#[derive(Clone, Copy, Debug, Default)]
pub struct English;

impl Words for English {
    type Error = Error;

    fn date(&self, pattern: &str, day: Date) -> Result<String> {
        strftime::write(pattern, day)
    }

    fn fill(&self, template: &str, start: &str, end: &str) -> Result<String> {
        fill(template, start, end)
    }
}

/// Writes ranges in a [`Style`].
///
/// ```
/// use date_wrangler::{calendars, Formatter, Style};
///
/// let style = Style { date_format: "%d/%m/%Y".into(), closed: "{start} - {end}".into(), ..Style::default() };
/// let march = calendars::month_range(2026, 3)?;
/// assert_eq!(Formatter::new(style)?.write(&march), "01/03/2026 - 31/03/2026");
/// # Ok::<(), date_wrangler::Error>(())
/// ```
#[derive(Clone, Debug)]
pub struct Formatter<W = English> {
    style: Style,
    words: W,
    /// Whether two days in a row are written differently.
    shows_days: bool,
}

impl Formatter {
    /// An error if the style has a code or a name in braces that there is not.
    pub fn new(style: Style) -> Result<Formatter> {
        for pattern in [Some(&style.date_format), style.day_format.as_ref()].into_iter().flatten() {
            strftime::check(pattern)?;
        }
        let Style { closed, single, since, until, before, after, as_of, .. } = &style;
        for template in [closed, single, since, until, before, after, as_of] {
            fill(template, "", "")?;
        }
        Formatter::with(style, English)
    }

    /// `r` in the style.
    pub fn write(&self, r: &DateRange) -> String {
        // The style was tried when this was made.
        self.try_write(r).unwrap_or_default()
    }
}

impl<W: Words> Formatter<W> {
    /// One that writes with `words`, whose errors come when it writes.
    pub fn with(style: Style, words: W) -> std::result::Result<Formatter<W>, W::Error> {
        let on = |day| {
            Date::new(2024, 3, day).map(|day| words.date(&style.date_format, day)).transpose()
        };
        let shows_days = on(15)? != on(16)?;
        Ok(Formatter { style, words, shows_days })
    }

    /// `r` in the style, or what went wrong with its words.
    pub fn try_write(&self, r: &DateRange) -> std::result::Result<String, W::Error> {
        let s = &self.style;
        let honest = self.shows_days || whole_months(r);
        let pattern = s.day_format.as_ref().filter(|_| !honest).unwrap_or(&s.date_format);
        let day =
            |day: Option<Date>| day.map_or(Ok(String::new()), |day| self.words.date(pattern, day));
        let start = day(r.start)?;
        let end = day(if s.inclusive_end { r.end_inclusive() } else { r.end })?;
        let (template, end) = match (r.start, r.end, r.modifier) {
            (None, None, _) => return Ok(s.unbounded.clone()),
            (_, _, Some(Mod::AsOf)) => (&s.as_of, end),
            (_, None, Some(Mod::After)) => (&s.after, end),
            (_, None, _) => (&s.since, end),
            // "before March" ends where March begins.
            (None, _, Some(Mod::Before)) => (&s.before, day(r.end)?),
            (None, _, _) => (&s.until, end),
            _ if start == end => (&s.single, end),
            _ => (&s.closed, end),
        };
        self.words.fill(template, &start, &end)
    }
}

/// `template` with the two dates in it.
fn fill(template: &str, start: &str, end: &str) -> Result<String> {
    let mut out = String::with_capacity(template.len() + start.len() + end.len());
    let mut rest = template;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let known = [("{{", "{"), ("}}", "}"), ("{start}", start), ("{end}", end)];
        let Some((name, text)) = known.iter().find(|(name, _)| rest.starts_with(name)) else {
            return Err(Error::value(format!(
                "only {{start}} and {{end}} go in braces, and a brace is written twice: \
                 {template:?}"
            )));
        };
        out.push_str(text);
        rest = &rest[name.len()..];
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_style_that_cannot_be_is_an_error_when_it_is_made() {
        for style in [
            Style { date_format: "%Q".into(), ..Style::default() },
            Style { date_format: "%d %".into(), ..Style::default() },
            Style { closed: "{begin} to {end}".into(), ..Style::default() },
            Style { single: "{start".into(), ..Style::default() },
        ] {
            assert!(Formatter::new(style.clone()).is_err(), "{style:?}");
        }
    }

    #[test]
    fn a_sign_leaves_the_zeros_out() {
        let day = Date::new(2026, 3, 5).unwrap();
        assert_eq!(strftime::write("%-d/%#m/%y %-j", day).unwrap(), "5/3/26 64");
    }
}
