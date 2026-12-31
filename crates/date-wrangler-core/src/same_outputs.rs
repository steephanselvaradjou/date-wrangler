//! What is made of a date once it is read is what the Python code makes of it. Not in CI: the
//! answers come from a script.

use std::convert::Infallible;

use serde_json::Value;

use crate::config::Config;
use crate::date::Date;
use crate::describe::describe;
use crate::format::{as_phrase, format_iso, format_range, Formatter, Style};
use crate::same_parse::whole_config;
use crate::sql::{Folds, Literal, Quoting, SqlDialect};
use crate::strftime;
use crate::substitute::{substitute, Rewrite};
use crate::types::{DateMatch, DateRange};

fn style(s: &Value) -> Style {
    let plain = Style::default();
    let text = |key: &str, or: &str| s[key].as_str().unwrap_or(or).to_string();
    Style {
        date_format: text("date_format", &plain.date_format),
        closed: text("closed", &plain.closed),
        single: text("single", &plain.single),
        since: text("since", &plain.since),
        until: text("until", &plain.until),
        before: text("before", &plain.before),
        after: text("after", &plain.after),
        as_of: text("as_of", &plain.as_of),
        unbounded: text("unbounded", &plain.unbounded),
        inclusive_end: s["inclusive_end"] != Value::Bool(false),
        day_format: match s.get("day_format") {
            Some(Value::Null) => None,
            _ => Some(text("day_format", "%Y-%m-%d")),
        },
    }
}

fn dialect(d: &Value) -> SqlDialect {
    if let Some(d) = d.as_array() {
        let t = |i: usize| d[i].as_str().unwrap();
        let (literal, folds) = (Literal::from_name(t(2)), Folds::from_name(t(3)));
        let quoting = Quoting::from_name(t(4)).unwrap();
        return SqlDialect::new(t(0), t(1), literal.unwrap(), folds.unwrap(), quoting).unwrap();
    }
    match d.as_str().unwrap() {
        "plain" => SqlDialect::plain(),
        "ansi" => SqlDialect::ansi(),
        "postgres" => SqlDialect::postgres(),
        "oracle" => SqlDialect::oracle(),
        "snowflake" => SqlDialect::snowflake(),
        "redshift" => SqlDialect::redshift(),
        "tsql" => SqlDialect::tsql(),
        "fabric" => SqlDialect::fabric(),
        "mysql" => SqlDialect::mysql(),
        "bigquery" => SqlDialect::bigquery(),
        "databricks" => SqlDialect::databricks(),
        "hana" => SqlDialect::hana(),
        "sqlite" => SqlDialect::sqlite(),
        other => panic!("{other}"),
    }
}

#[test]
fn every_output_is_the_one_of_the_python_code() {
    let Ok(path) = std::env::var("DW_OUTPUTS") else { return };
    let all: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let list = |key: &str| all[key].as_array().unwrap().clone();
    let configs: Vec<Config> = list("configs").iter().map(whole_config).collect();
    let formatters: Vec<Formatter> =
        list("styles").iter().map(|s| Formatter::new(style(s)).unwrap()).collect();
    let mut wrong: Vec<String> = vec![];
    let mut count = 0;
    let mut same = |what: &str, about: &dyn std::fmt::Display, got: String, want: &Value| {
        count += 1;
        if want.is_string() && Some(got.as_str()) != want.as_str() {
            wrong.push(format!("{what} {about}\n--py {want}\n--rs {got:?}\n"));
        }
    };
    for row in list("ranges") {
        let range = DateRange::from_json(&row[0]).unwrap();
        let text = |v: &Value| Value::String(serde_json::to_string(v).unwrap());
        same("json", &row[0], serde_json::to_string(&range.to_json()).unwrap(), &text(&row[0]));
        same("str", &row[0], range.to_string(), &row[1]);
        same("iso", &row[0], format_iso(&range), &row[2]);
        same("phrase", &row[0], format_range(&range), &row[3]);
        for (i, formatter) in formatters.iter().enumerate() {
            same(&format!("style {i}"), &row[0], formatter.write(&range), &row[4][i]);
        }
        let ask = &row[5];
        let sql = range.sql(ask[0].as_str().unwrap(), ask[1] == true, &dialect(&ask[2]));
        same("sql", ask, sql, &ask[3]);
    }
    for row in list("matches") {
        let found = DateMatch::from_json(&row).unwrap().to_json();
        let want = Value::String(serde_json::to_string(&row).unwrap());
        same("match", &row, serde_json::to_string(&found).unwrap(), &want);
    }
    for row in list("days") {
        let day: Date = row[0].as_str().unwrap().parse().unwrap();
        for (i, code) in all["codes"].as_str().unwrap().chars().enumerate() {
            let got = strftime::write(&format!("%{code}"), day).unwrap();
            same("strftime", &format!("{code} {day}"), got, &row[1][i]);
        }
    }
    for row in list("rewritten") {
        let how = Rewrite { min_confidence: row[4].as_f64().unwrap(), keep_text: row[5] == true };
        let render = |r: &DateRange| match row[3].as_u64() {
            None => as_phrase(r),
            Some(i) => Ok::<_, Infallible>(formatters[i as usize].write(r)),
        };
        let cfg = &configs[row[2].as_u64().unwrap() as usize];
        let day = row[1].as_str().unwrap().parse().unwrap();
        let Ok(got) = substitute(row[0].as_str().unwrap(), day, cfg, how, render);
        same("substitute", &row, got, &row[6]);
    }
    for row in list("described") {
        let cfg = &configs[row[1].as_u64().unwrap() as usize];
        same(
            "describe",
            &row[1],
            describe(cfg, row[0].as_str().unwrap().parse().unwrap()),
            &row[2],
        );
    }
    println!("{count} answers, {} differ", wrong.len());
    println!("{}", wrong[..wrong.len().min(25)].join("\n"));
    assert!(wrong.is_empty());
}
