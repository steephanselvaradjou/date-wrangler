//! What a model and its program are told of the tool: its name, what it takes and what it answers.

use serde_json::{json, Map, Value};

use super::settings::{BASES, SETTINGS, WEEKDAYS};
use crate::config::{DateOrder, MonthNumber, WeekNumbering, YearLabel};
use crate::types::{Anchor, Basis, Grain, JoinedBy, Mod};

/// What the tool is called.
pub const NAME: &str = "resolve_dates";

/// When to call the tool, and how to read its answer.
pub const DESCRIPTION: &str =
    "Resolve the dates written in a piece of text to exact first and last days. Call this \
    whenever an answer depends on what dates a phrase means -- before filtering data, writing a \
    SQL date condition, comparing periods or stating a date range -- instead of working the \
    dates out yourself, and above all for relative, fiscal or business-day phrases: 'last \
    quarter', 'Q3 FY24', 'YTD', 'since March', 'H1 2025 vs H1 2024', 'w.e.f. 1 April 2024', 'the \
    last month of the fiscal year', '5 business days ago'. Pass the text as the user wrote it: \
    every date in it is found, in order. Pass today as the user's date when you know it, and the \
    organisation's fiscal year, weekend and holidays when they are known. Each match has \
    first_day and last_day (both inclusive; null for an open end), reads_as (a readable form), \
    confidence (below 1 means part of it is uncertain; notes give the reason where one is \
    recorded) and relative_to_today. 'assumptions' lists each setting you left out that changed \
    an answer, with what the date would be otherwise where there is one other reading to give: \
    tell the user, or ask and call again with that setting. 'diagnostics' lists words that \
    looked like dates but could not be read, and why.";

/// The tool as the APIs of most models take it. MCP calls the schema `inputSchema`, and others
/// `parameters`: [`input_schema`] is that alone.
pub fn definition() -> Value {
    json!({ "name": NAME, "description": DESCRIPTION, "input_schema": input_schema() })
}

/// What the tool takes, as JSON Schema. It has only what the strict modes of those APIs accept:
/// lists of values and not limits, and `additionalProperties` false.
pub fn input_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "text": {
                "type": "string",
                "description": "The text holding the dates, exactly as written. A whole sentence or paragraph is \
                fine; every date in it is found.",
            },
            "today": {
                "type": "string",
                "format": "date",
                "description": "The user's current date, YYYY-MM-DD. 'Last month', 'YTD' and a month with no \
                year count from it. Leave out to use the date where the tool runs.",
            },
            "timezone": {
                "type": "string",
                "description": "IANA time zone to take today's date in when today is left out, e.g. \
                'Asia/Kolkata' or 'America/New_York'.",
            },
            "fiscal_start_month": {
                "type": "integer",
                "enum": (1..=12).collect::<Vec<i64>>(),
                "description": "The month the fiscal year starts, 1-12: 4 for India, the UK and Japan, 7 for \
                Australia, 10 for the US federal government. Default 4. A tax year ('tax year \
                2025-26') is read as the fiscal year, and an assessment year ('AY 2025-26') as \
                the one before it.",
            },
            "fiscal_year_label": {
                "type": "string",
                "enum": names(YearLabel::ALL, YearLabel::name),
                "description": "Which calendar year names a fiscal year. end_year (default): with an April \
                start, FY2024 is April 2023 to March 2024. start_year: FY2024 begins in 2024.",
            },
            "year_basis": {
                "type": "string",
                "enum": basis(),
                "description": "How a year or period that does not say fiscal or calendar is read: '2024', 'Q1 \
                2024', 'last quarter', 'YTD', 'year end'. Default calendar. 'FY24', 'CY24', 'tax \
                year 2024', 'fiscal week 3' and 'fiscal year end' always read as written. Week \
                numbers ('week 3', 'W12') are the calendar year's on either basis.",
            },
            "date_order": {
                "type": "string",
                "enum": names(DateOrder::ALL, DateOrder::name),
                "description": "How an all-number date like 03/04/2024 is read. DMY (default) is 3 April; MDY, \
                the US order, is 4 March.",
            },
            "month_number": {
                "type": "string",
                "enum": names(MonthNumber::ALL, MonthNumber::name),
                "description": "What two digits after a month name mean: 'jan 24'. day (default) is 24 January; \
                year is January 2024.",
            },
            "two_digit_pivot": {
                "type": "integer",
                "description": "Where a two-digit year changes century, 0-99: years at or below it are 20xx, \
                above it 19xx. With 68 (default), '24 is 2024 and '85 is 1985.",
            },
            "week_starts_on": {
                "type": "string",
                "enum": WEEKDAYS,
                "description": "The day a week starts, for 'last week', 'this week' and 'this Friday'. Default \
                monday; sunday in the US, saturday in parts of the Middle East. Week numbers \
                ('W12') follow week_numbering, and a fiscal week ('fiscal week 3') or 'the 3rd \
                week of January' is seven days counted from the period's first day.",
            },
            "week_numbering": {
                "type": "string",
                "enum": names(WeekNumbering::ALL, WeekNumbering::name),
                "description": "Which week is week 1, for 'week 10 of 2026' and 'W12'. iso (default): weeks run \
                Monday to Sunday and week 1 has the year's first Thursday. january_1, as in the \
                US and Excel: week 1 holds 1 January, and weeks start on week_starts_on. \
                '2026-W10' and 'CW10' are ISO weeks either way.",
            },
            "anchor": {
                "type": "string",
                "enum": names(Anchor::ALL, Anchor::name),
                "description": "Where 'last month' and 'last 3 quarters' fall. anchored (default): whole \
                calendar periods before the current one. rolling: counted back from today.",
            },
            "weekend": {
                "type": "array",
                "items": {
                    "type": "string",
                    "enum": WEEKDAYS,
                },
                "description": "The days that are not working days, for '5 business days ago' and 'the last \
                working day of the month'. Default saturday and sunday; friday and saturday in \
                much of the Middle East.",
            },
            "holidays": {
                "type": "array",
                "items": {
                    "type": "string",
                    "format": "date",
                },
                "description": "Dates that are not working days, YYYY-MM-DD, for the same phrases. None by \
                default: business days skip weekends only unless these are given.",
            },
        },
        "required": ["text"],
        "additionalProperties": false,
    })
}

/// What the tool answers, as JSON Schema. Every key is always there, but for those that say when
/// they are, and more may be added.
pub fn output_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "text": {"type": "string"},
            "today": {"type": "string", "format": "date"},
            "settings": settings(),
            "matches": {"type": "array", "items": one_match()},
            "assumptions": {"type": "array", "items": assumption()},
            "diagnostics": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "text": {"type": "string"},
                        "span": span(),
                        "rule": {"type": "string"},
                        "reason": {"type": "string"},
                    },
                    "required": ["text", "span", "rule", "reason"],
                },
            },
            "version": {"type": "string"},
        },
        "required": [
            "text", "today", "settings", "matches", "assumptions", "diagnostics", "version",
        ],
    })
}

fn settings() -> Value {
    let mut properties = Map::new();
    // Given back whether there was one or not.
    properties.insert("timezone".into(), json!({"type": ["string", "null"]}));
    let input = input_schema();
    for name in SETTINGS {
        properties.insert(name.into(), input["properties"][name].clone());
    }
    // Not an argument: it is `year_basis`, unless the program's own settings say otherwise.
    properties.insert("of_year_basis".into(), json!({"type": "string", "enum": basis()}));
    let mut required = vec!["timezone"];
    required.extend(SETTINGS);
    required.push("of_year_basis");
    json!({ "type": "object", "properties": properties, "required": required })
}

fn one_match() -> Value {
    json!({
        "type": "object",
        "properties": {
            "text": {"type": "string"},
            "span": span(),
            "reads_as": {"type": "string"},
            "first_day": day_or_null(),
            "last_day": day_or_null(),
            "confidence": {"type": "number"},
            "notes": {"type": "array", "items": {"type": "string"}},
            "relative_to_today": {"type": "boolean"},
            "range": range(),
            "group": {"type": "integer"},
            "joined_by": {
                "type": ["string", "null"],
                "enum": or_null(JoinedBy::ALL, JoinedBy::name),
            },
            "endpoints": {"type": ["array", "null"], "items": range()},
            "iso": {"type": "string"},
            // Only where the program asks for it.
            "comparisons": {
                "type": "object",
                "properties": {"previous": days_or_null(), "year_earlier": days_or_null()},
                "required": ["previous", "year_earlier"],
            },
        },
        "required": [
            "text", "span", "reads_as", "first_day", "last_day", "confidence", "notes",
            "relative_to_today", "range", "group", "joined_by", "endpoints", "iso",
        ],
    })
}

fn assumption() -> Value {
    let mut names = vec!["today", "timezone"];
    names.extend(SETTINGS);
    let otherwise = json!({
        "type": "object",
        "properties": {
            "value": {},
            "reads_as": {"type": "string"},
            "first_day": day_or_null(),
            "last_day": day_or_null(),
        },
        "required": ["value", "reads_as", "first_day", "last_day"],
    });
    json!({
        "type": "object",
        "properties": {
            "setting": {"type": "string", "enum": names},
            "assumed": {},
            "note": {"type": "string"},
            "matches": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "text": {"type": "string"},
                        "span": span(),
                        "otherwise": {"type": "array", "items": otherwise},
                    },
                    "required": ["text", "span"],
                },
            },
        },
        "required": ["setting", "assumed", "note", "matches"],
    })
}

fn range() -> Value {
    json!({
        "type": "object",
        "properties": {
            "start": day_or_null(),
            "end": day_or_null(),
            "end_inclusive": day_or_null(),
            "days": {"type": ["integer", "null"]},
            "grain": {"type": "string", "enum": names(Grain::ALL, Grain::name)},
            "basis": {"type": "string", "enum": names(Basis::ALL, Basis::name)},
            "mod": {"type": ["string", "null"], "enum": or_null(Mod::ALL, Mod::name)},
            "anchor": {"type": "string", "enum": names(Anchor::ALL, Anchor::name)},
            // Only on one that is counted from the first day of a period, and true.
            "counted_in_period": {"type": "boolean"},
        },
        "required": ["start", "end", "end_inclusive", "days", "grain", "basis", "mod", "anchor"],
    })
}

fn days_or_null() -> Value {
    json!({
        "type": ["object", "null"],
        "properties": {
            "reads_as": {"type": "string"},
            "first_day": day_or_null(),
            "last_day": day_or_null(),
        },
        "required": ["reads_as", "first_day", "last_day"],
    })
}

fn day_or_null() -> Value {
    json!({"type": ["string", "null"], "format": "date"})
}

fn span() -> Value {
    json!({"type": "array", "items": {"type": "integer"}})
}

fn names<T: Copy>(all: &[T], name: fn(T) -> &'static str) -> Vec<&'static str> {
    all.iter().map(|value| name(*value)).collect()
}

fn or_null<T: Copy>(all: &[T], name: fn(T) -> &'static str) -> Vec<Option<&'static str>> {
    all.iter().map(|value| Some(name(*value))).chain([None]).collect()
}

fn basis() -> Vec<&'static str> {
    names(BASES, Basis::name)
}
