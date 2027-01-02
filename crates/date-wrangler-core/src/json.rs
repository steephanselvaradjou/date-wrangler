//! Ranges and matches as JSON, and back.

use serde_json::{json, Map, Value};

use crate::date::Date;
use crate::error::{Error, Result};
use crate::types::{Anchor, Basis, DateMatch, DateRange, Grain, JoinedBy, Mod};

impl DateRange {
    /// `end` is the first day after the range, and `end_inclusive` its last, for showing to people.
    pub fn to_json(self) -> Value {
        let day = |day: Option<Date>| day.map(|day| day.to_string());
        let mut out = json!({
            "start": day(self.start),
            "end": day(self.end),
            "end_inclusive": day(self.end_inclusive()),
            "days": self.days(),
            "grain": self.grain.name(),
            "basis": self.basis.name(),
            "mod": self.modifier.map(Mod::name),
            "anchor": self.anchor.name(),
        });
        if self.counted_in_period {
            out["counted_in_period"] = true.into(); // only where it is, for those who read the rest
        }
        out
    }

    /// The range that [`DateRange::to_json`] made this of. What follows from the rest is not read.
    pub fn from_json(data: &Value) -> Result<DateRange> {
        let data = object(data, "a range")?;
        let day = |key: &str| match data.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(day)) => day.parse().map(Some),
            Some(other) => Err(Error::value(format!("{key} must be a date, got {other}"))),
        };
        let grain = named(data, "grain", Grain::from_name)?
            .ok_or_else(|| Error::value("a range needs a grain"))?;
        let basis = named(data, "basis", Basis::from_name)?.unwrap_or(Basis::Calendar);
        let made = DateRange::new(day("start")?, day("end")?, grain, basis)?;
        Ok(DateRange {
            modifier: named(data, "mod", Mod::from_name)?,
            anchor: named(data, "anchor", Anchor::from_name)?.unwrap_or(Anchor::Anchored),
            counted_in_period: data.get("counted_in_period") == Some(&Value::Bool(true)),
            ..made
        })
    }
}

impl DateMatch {
    /// As JSON, with the names of every package of the library. `span` is in bytes.
    pub fn to_json(&self) -> Value {
        json!({
            "text": self.text,
            "span": [self.span.0, self.span.1],
            "confidence": self.confidence,
            "range": self.range.to_json(),
            "group": self.group,
            "joined_by": self.joined_by.map(JoinedBy::name),
            "endpoints": self.endpoints.map(|(a, b)| [a.to_json(), b.to_json()]),
        })
    }

    /// The match that [`DateMatch::to_json`] made this of.
    pub fn from_json(data: &Value) -> Result<DateMatch> {
        let data = object(data, "a match")?;
        let wrong = |key: &str, what: &str| Error::value(format!("{key} must be {what}"));
        let pair = data.get("span").and_then(Value::as_array).filter(|pair| pair.len() == 2);
        let place = |at: usize| pair.and_then(|pair| pair[at].as_u64()).map(|at| at as usize);
        let endpoints = match data.get("endpoints").and_then(Value::as_array) {
            None => None,
            Some(ends) if ends.len() == 2 => {
                Some((DateRange::from_json(&ends[0])?, DateRange::from_json(&ends[1])?))
            }
            Some(_) => return Err(wrong("endpoints", "two ranges")),
        };
        let text = data.get("text").and_then(Value::as_str);
        let number = |key: &str, or: f64| data.get(key).map_or(Some(or), Value::as_f64);
        let group = data.get("group").map_or(Some(0), Value::as_u64);
        Ok(DateMatch {
            range: DateRange::from_json(data.get("range").unwrap_or(&Value::Null))?,
            text: text.ok_or_else(|| wrong("text", "text"))?.into(),
            span: place(0).zip(place(1)).ok_or_else(|| wrong("span", "a [start, end] pair"))?,
            confidence: number("confidence", 1.0).ok_or_else(|| wrong("confidence", "a number"))?,
            group: group.ok_or_else(|| wrong("group", "a whole number"))? as usize,
            joined_by: named(data, "joined_by", JoinedBy::from_name)?,
            endpoints,
        })
    }
}

fn object<'a>(data: &'a Value, what: &str) -> Result<&'a Map<String, Value>> {
    data.as_object().ok_or_else(|| Error::value(format!("{what} must be an object, got {data}")))
}

fn named<T>(
    data: &Map<String, Value>,
    key: &str,
    from_name: fn(&str) -> Option<T>,
) -> Result<Option<T>> {
    match data.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => match value.as_str().and_then(from_name) {
            Some(found) => Ok(Some(found)),
            None => Err(Error::value(format!("{value} is not a {key}"))),
        },
    }
}
