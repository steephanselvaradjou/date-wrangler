//! Dates, ranges and periods out of natural language.
#![forbid(unsafe_code)]
#![allow(dead_code)]

#[macro_use]
mod text;
#[macro_use]
mod types;
mod beside;
pub mod calendars;
/// What the command does. It is here for the program itself, and for those of the other packages.
#[cfg(feature = "tool")]
#[doc(hidden)]
pub mod cli;
#[cfg(feature = "cli")]
mod clock;
mod config;
mod connectors;
mod date;
mod describe;
mod error;
mod fold;
mod format;
#[cfg(feature = "tool")]
mod json;
mod linking;
#[cfg(feature = "tool")]
#[doc(hidden)]
pub mod mcp;
mod merging;
mod modifiers;
mod needs;
mod normalize;
mod openings;
mod pattern;
mod pipeline;
mod prefilter;
mod qualifiers;
mod resolve;
#[rustfmt::skip]
mod rules;
mod scanning;
mod slices;
mod spec;
mod sql;
mod strftime;
mod substitute;
mod tokens;
#[cfg(feature = "tool")]
pub mod tool;
mod tree;
mod vocab;
mod wrangler;

pub use config::{
    Config, DateOrder, FiscalCalendar, MonthNumber, Strictness, WeekNumbering, YearLabel,
};
pub use connectors::Diagnostic;
pub use date::Date;
pub use describe::describe;
pub use error::{Error, ErrorKind, Result};
pub use format::{as_phrase, format_iso, format_range, English, Formatter, Style, Words};
pub use pipeline::YEAR_GUESSED;
pub use resolve::period_of;
pub use sql::{Folds, Literal, Quoting, SqlDialect};
pub use substitute::{edits, substitute, Edit, Rewrite, MIN_CONFIDENCE};
pub use types::{Anchor, Basis, DateMatch, DateRange, Grain, JoinedBy, Mod};
pub use wrangler::{diagnose, parse, parse_one};

#[cfg(all(test, feature = "tool"))]
mod same_outputs;
#[cfg(test)]
mod same_parse;
#[cfg(test)]
mod same_readers;
#[cfg(all(test, feature = "tool"))]
mod same_tool;

#[cfg(test)]
mod same_base {
    use crate::{calendars as c, config::*, date::*, error::Result, types::*};
    use serde_json::Value;

    fn show(r: DateRange) -> String {
        let day = |d: Option<Date>| d.map_or("None".into(), |d| d.to_string());
        let m = r.modifier.map_or("None", Mod::name);
        format!(
            "{}|{}|{}|{}|{m}|{}|{}",
            day(r.start),
            day(r.end),
            r.grain.name(),
            r.basis.name(),
            r.anchor.name(),
            u8::from(r.counted_in_period)
        )
    }

    fn range(v: &Value) -> DateRange {
        let p: Vec<&str> = v.as_str().unwrap().split('|').collect();
        let day = |t: &str| t.parse::<Date>().ok();
        DateRange {
            start: day(p[0]),
            end: day(p[1]),
            grain: Grain::from_name(p[2]).unwrap(),
            basis: Basis::from_name(p[3]).unwrap(),
            modifier: Mod::from_name(p[4]),
            anchor: Anchor::from_name(p[5]).unwrap(),
            counted_in_period: p[6] == "1",
        }
    }

    fn answer(op: &str, a: &Value) -> Result<String> {
        let n = |i: usize| a[i].as_i64().unwrap();
        let d = |i: usize| a[i].as_str().unwrap().parse::<Date>().unwrap();
        let days = |i: usize| {
            a[i].as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect::<Vec<_>>()
        };
        let holidays = |i: usize| {
            a[i].as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().parse::<Date>().unwrap())
                .collect()
        };
        let cal = || {
            FiscalCalendar::new(
                n(0),
                if n(1) == 0 { YearLabel::EndYear } else { YearLabel::StartYear },
            )
            .unwrap()
        };
        let basis = || if n(3) == 0 { Basis::Calendar } else { Basis::Fiscal };
        let g = |i: usize| Grain::from_name(a[i].as_str().unwrap()).unwrap();
        let many = |v: Vec<DateRange>| v.into_iter().map(show).collect::<Vec<_>>().join(" ; ");
        let yes = |b: bool| u8::from(b).to_string();
        Ok(match op {
            "add_months" => add_months(d(0), n(1))?.to_string(),
            "weekday" => d(0).weekday().to_string(),
            "plus" => d(0).plus_days(n(1)).unwrap().to_string(),
            "add_business" => add_business_days(d(0), n(1), &days(2), &holidays(3))?.to_string(),
            "count_business" => count_business_days(d(0), d(1), &days(2), &holidays(3)).to_string(),
            "week" => show(c::week_range(d(0), n(1))?),
            "day" => show(c::day_range(d(0))?),
            "year" => show(c::year_range(n(2), &cal(), basis())?),
            "half" => show(c::half_range(n(2), n(4), &cal(), basis())?),
            "quarter" => show(c::quarter_range(n(2), n(4), &cal(), basis())?),
            "month" => show(c::month_range(n(0), n(1))?),
            "fmonth" => show(c::fiscal_month_range(n(2), n(3), &cal())?),
            "fyof" => c::fiscal_year_of(d(2), &cal()).to_string(),
            "cyof" => c::calendar_year_of(n(2), n(3), &cal())?.to_string(),
            "iso" => show(c::iso_week_range(n(0), n(1))?),
            "numbered" => show(c::numbered_week_range(n(0), n(1), n(2))?),
            "str" => range(&a[0]).to_string(),
            "previous" => show(range(&a[0]).previous()?),
            "year_earlier" => show(range(&a[0]).year_earlier()?),
            "days" => range(&a[0]).days().map_or("None".into(), |d| d.to_string()),
            "empty" => yes(range(&a[0]).is_empty()),
            "shift" => show(range(&a[0]).shift(n(1), Some(g(2)))?),
            "intersection" => show(range(&a[0]).intersection(&range(&a[1]))),
            "hull" => show(range(&a[0]).hull(&range(&a[1]))),
            "union" => show(range(&a[0]).union(&range(&a[1]))?),
            "difference" => many(range(&a[0]).difference(&range(&a[1]))),
            "overlaps" => yes(range(&a[0]).overlaps(&range(&a[1]))),
            "covers" => yes(range(&a[0]).covers(&range(&a[1]))),
            "clamp" => {
                let y = range(&a[1]);
                show(range(&a[0]).clamp(y.start, y.end))
            }
            "split" => many(range(&a[0]).split(g(1))?),
            "normalize" => {
                let n = crate::normalize::normalize(a[0].as_str().unwrap());
                let edges: Vec<usize> =
                    n.text.char_indices().map(|c| c.0).chain([n.text.len()]).collect();
                let mut out = n.text.to_string();
                for w in edges.windows(2) {
                    let (s, e) = n.to_original(w[0], w[1]);
                    out += &format!("|{s},{e}");
                }
                let (s, e) =
                    n.to_original(edges[(edges.len() - 1) / 3], edges[(edges.len() - 1) * 2 / 3]);
                out + &format!("#{s},{e}")
            }
            "word" => crate::vocab::word_to_int(a[0].as_str().unwrap())
                .map_or("None".into(), |n| n.to_string()),
            "ordinal" => crate::vocab::ordinal_to_int(a[0].as_str().unwrap())
                .map_or("None".into(), |n| n.to_string()),
            "month_in" => crate::vocab::find_month(a[0].as_str().unwrap())
                .map_or("None".into(), |n| n.to_string()),
            _ => panic!("{op}"),
        })
    }

    /// Not in CI: the answers come from a script.
    #[test]
    fn every_date_is_the_one_of_the_python_code() {
        let Ok(path) = std::env::var("DW_BASE") else { return };
        let all: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let (mut same, mut wrong) = (0, std::collections::BTreeMap::<String, Vec<String>>::new());
        for q in all.as_array().unwrap() {
            let op = q[0].as_str().unwrap();
            let got = answer(op, &q[1]).unwrap_or_else(|e| format!("ERR {e}"));
            if q[2] == got.as_str() {
                same += 1
            } else {
                wrong
                    .entry(op.into())
                    .or_default()
                    .push(format!("{} want {} got {got}", q[1], q[2]))
            }
        }
        println!("{same} the same");
        for (op, w) in &wrong {
            println!("{op} {}: {}", w.len(), w[..w.len().min(3)].join("\n    "))
        }
        assert!(wrong.is_empty());
    }
}

#[cfg(test)]
mod same_patterns {
    use crate::*;

    #[test]
    fn every_pattern_is_the_one_of_the_python_code() {
        let all: serde_json::Value =
            serde_json::from_str(include_str!("../tests_patterns.json")).unwrap();
        let mut wrong = vec![];
        let mut check = |name: &str, got: (String, &str), i: usize| {
            let row = &all["texts"][i];
            assert_eq!(row[0], name);
            if row[1] != got.0.as_str() || row[2] != got.1 {
                wrong.push(format!("{name}\n  py {}\n  rs {:?}", row[1], got.0));
            }
        };
        check("rules::parts::MONTH", (rules::parts::MONTH.to_string(), ""), 0);
        check("rules::parts::ORD", (rules::parts::ORD.to_string(), ""), 1);
        check("rules::parts::NUM", (rules::parts::NUM.to_string(), ""), 2);
        check("rules::parts::NOT_COUNTED_ON", (rules::parts::NOT_COUNTED_ON.to_string(), ""), 3);
        check("rules::parts::COUNT", (rules::parts::COUNT.to_string(), ""), 4);
        check("rules::parts::UNIT", (rules::parts::UNIT.to_string(), ""), 5);
        check("rules::parts::PAST", (rules::parts::PAST.to_string(), ""), 6);
        check("rules::parts::FUTURE", (rules::parts::FUTURE.to_string(), ""), 7);
        check("rules::parts::DIRWORD", (rules::parts::DIRWORD.to_string(), ""), 8);
        check("rules::parts::TAX_YEAR", (rules::parts::TAX_YEAR.to_string(), ""), 9);
        check("rules::parts::FY_WORD", (rules::parts::FY_WORD.to_string(), ""), 10);
        check("rules::parts::FY_BARE", (rules::parts::FY_BARE.to_string(), ""), 11);
        check("rules::parts::CY_WORD", (rules::parts::CY_WORD.to_string(), ""), 12);
        check("rules::parts::YEAR_WORD", (rules::parts::YEAR_WORD.to_string(), ""), 13);
        check("rules::parts::BASIS_WORD", (rules::parts::BASIS_WORD.to_string(), ""), 14);
        check("rules::parts::SEP", (rules::parts::SEP.to_string(), ""), 15);
        check("rules::parts::FY_YEAR", (rules::parts::FY_YEAR.to_string(), ""), 16);
        check("rules::parts::MARKED_YEAR", (rules::parts::MARKED_YEAR.to_string(), ""), 17);
        check("rules::parts::SPLIT_YEAR", (rules::parts::SPLIT_YEAR.to_string(), ""), 18);
        check("rules::parts::YEAR", (rules::parts::YEAR.to_string(), ""), 19);
        check("rules::parts::YEAR_RUN", (rules::parts::YEAR_RUN.to_string(), ""), 20);
        check("rules::parts::SEASON_WORD", (rules::parts::SEASON_WORD.to_string(), ""), 21);
        check("rules::parts::SEASON_OWNER", (rules::parts::SEASON_OWNER.to_string(), ""), 22);
        check("rules::parts::BARE_YEAR", (rules::parts::BARE_YEAR.to_string(), ""), 23);
        check("rules::parts::LISTED_ALONE", (rules::parts::LISTED_ALONE.to_string(), ""), 24);
        check("rules::parts::ENDS_THERE", (rules::parts::ENDS_THERE.to_string(), ""), 25);
        check("rules::parts::COUNTS_NOTHING", (rules::parts::COUNTS_NOTHING.to_string(), ""), 26);
        check(
            "rules::parts::YEAR_NOT_A_COUNT",
            (rules::parts::YEAR_NOT_A_COUNT.to_string(), ""),
            27,
        );
        check("rules::parts::FC_Y", (rules::parts::FC_Y.to_string(), ""), 28);
        check("rules::parts::REL_YEAR", (rules::parts::REL_YEAR.to_string(), ""), 29);
        check("rules::parts::THE_YEAR", (rules::parts::THE_YEAR.to_string(), ""), 30);
        check("rules::parts::YEAR_SUFFIX", (rules::parts::YEAR_SUFFIX.to_string(), ""), 31);
        check("rules::parts::QWORD", (rules::parts::QWORD.to_string(), ""), 32);
        check("rules::parts::HWORD", (rules::parts::HWORD.to_string(), ""), 33);
        check("rules::parts::AGO_WORDS", (rules::parts::AGO_WORDS.to_string(), ""), 34);
        check("rules::parts::WEEKDAY_RE", rules::parts::WEEKDAY_RE.written(), 35);
        check("rules::parts::PAST_RE", rules::parts::PAST_RE.written(), 36);
        check("rules::parts::FUTURE_RE", rules::parts::FUTURE_RE.written(), 37);
        check("rules::parts::YEAR_TAIL_RE", rules::parts::YEAR_TAIL_RE.written(), 38);
        check("rules::parts::REL_YEAR_TAIL_RE", rules::parts::REL_YEAR_TAIL_RE.written(), 39);
        check("rules::parts::OF_RE", rules::parts::OF_RE.written(), 40);
        check("rules::parts::YEAR_DIGITS", rules::parts::YEAR_DIGITS.written(), 41);
        check("rules::parts::SPAN_DIGITS", rules::parts::SPAN_DIGITS.written(), 42);
        check("rules::parts::PLAIN_SPLIT", rules::parts::PLAIN_SPLIT.written(), 43);
        check("rules::parts::WEEKDAY_ALT", (rules::parts::WEEKDAY_ALT.to_string(), ""), 44);
        check("rules::parts::NOT_HOW_MANY", (rules::parts::NOT_HOW_MANY.to_string(), ""), 45);
        check("rules::counted::WEEK_WORD", (rules::counted::WEEK_WORD.to_string(), ""), 46);
        check("rules::counted::CALENDAR_WEEK", (rules::counted::CALENDAR_WEEK.to_string(), ""), 47);
        check(
            "rules::counted::WEEK_YEAR_SUFFIX",
            (rules::counted::WEEK_YEAR_SUFFIX.to_string(), ""),
            48,
        );
        check("rules::counted::WEEK_NO", (rules::counted::WEEK_NO.to_string(), ""), 49);
        check("rules::counted::YEAR_WEEK", (rules::counted::YEAR_WEEK.to_string(), ""), 50);
        check("rules::counted::ISO_FORM", rules::counted::ISO_FORM.written(), 51);
        check("rules::counted::SAYS_FISCAL", rules::counted::SAYS_FISCAL.written(), 52);
        check("rules::counted::FISCAL_LEAD", (rules::counted::FISCAL_LEAD.to_string(), ""), 53);
        check(
            "rules::counted::FISCAL_WEEK_WORD",
            (rules::counted::FISCAL_WEEK_WORD.to_string(), ""),
            54,
        );
        check("rules::counted::WEEK_JOIN", (rules::counted::WEEK_JOIN.to_string(), ""), 55);
        check("rules::counted::LIST_JOIN", (rules::counted::LIST_JOIN.to_string(), ""), 56);
        check("rules::counted::SPAN_WORDS", rules::counted::SPAN_WORDS.written(), 57);
        check("rules::counted::MORE", (rules::counted::MORE.to_string(), ""), 58);
        check("rules::counted::ONE_OR_MORE", (rules::counted::ONE_OR_MORE.to_string(), ""), 59);
        check("rules::counted::THEN_A_COUNT", (rules::counted::THEN_A_COUNT.to_string(), ""), 60);
        check("rules::counted::WEEK_NUMBER", (rules::counted::WEEK_NUMBER.to_string(), ""), 61);
        check("rules::counted::MONTH_NUMBER", (rules::counted::MONTH_NUMBER.to_string(), ""), 62);
        check("rules::counted::LIST_IN", (rules::counted::LIST_IN.to_string(), ""), 63);
        check("rules::counted::M_NUMBER", (rules::counted::M_NUMBER.to_string(), ""), 64);
        check("rules::counted::M_RUN", (rules::counted::M_RUN.to_string(), ""), 65);
        check("rules::counted::FY_M", (rules::counted::FY_M.to_string(), ""), 66);
        check("rules::counted::COUNTED_IN", (rules::counted::COUNTED_IN.to_string(), ""), 67);
        check("rules::counted::FY_WEEK_LIST", (rules::counted::FY_WEEK_LIST.to_string(), ""), 68);
        check("rules::counted::FY_MONTH_LIST", (rules::counted::FY_MONTH_LIST.to_string(), ""), 69);
        check("rules::counted::ONE_WEEK_NO", (rules::counted::ONE_WEEK_NO.to_string(), ""), 70);
        check(
            "rules::counted::PAST_THE_MONTH",
            (rules::counted::PAST_THE_MONTH.to_string(), ""),
            71,
        );
        check("rules::counted::NO_FURTHER", (rules::counted::NO_FURTHER.to_string(), ""), 72);
        check(
            "rules::counted::MONTH_MAYBE_YEAR",
            (rules::counted::MONTH_MAYBE_YEAR.to_string(), ""),
            73,
        );
        check(
            "rules::counted::MONTH_THEN_WEEKS",
            (rules::counted::MONTH_THEN_WEEKS.to_string(), ""),
            74,
        );
        check("rules::counted::WEEKEND_WORD", (rules::counted::WEEKEND_WORD.to_string(), ""), 75);
        check("rules::counted::PAST_FIVE", (rules::counted::PAST_FIVE.to_string(), ""), 76);
        check("rules::counted::WEEKS_NAMED", (rules::counted::WEEKS_NAMED.to_string(), ""), 77);
        check("rules::counted::WEEKS_LISTED", (rules::counted::WEEKS_LISTED.to_string(), ""), 78);
        check("rules::counted::EDGE_BIZ", (rules::counted::EDGE_BIZ.to_string(), ""), 79);
        check("rules::counted::SUB_DAY", (rules::counted::SUB_DAY.to_string(), ""), 80);
        check("rules::counted::SUB_DAY_COUNT", (rules::counted::SUB_DAY_COUNT.to_string(), ""), 81);
        check("rules::counted::QUANTITY", (rules::counted::QUANTITY.to_string(), ""), 82);
        check("rules::counted::EDGE_DIR", (rules::counted::EDGE_DIR.to_string(), ""), 83);
        check(
            "rules::counted::YEAR_END_AFTER",
            (rules::counted::YEAR_END_AFTER.to_string(), ""),
            84,
        );
        check("rules::counted::ONE_DAY", (rules::counted::ONE_DAY.to_string(), ""), 85);
        check("rules::counted::ONE_MONTH", (rules::counted::ONE_MONTH.to_string(), ""), 86);
        check("rules::counted::WITHIN_HEAD", rules::counted::WITHIN_HEAD.written(), 87);
        check("rules::counted::WEEK_RUN", (rules::counted::WEEK_RUN.to_string(), ""), 88);
        check("rules::counted::MONTH_RUN", (rules::counted::MONTH_RUN.to_string(), ""), 89);
        check("rules::counted::WEEK_LIST", (rules::counted::WEEK_LIST.to_string(), ""), 90);
        check("rules::counted::MONTH_LIST", (rules::counted::MONTH_LIST.to_string(), ""), 91);
        check("rules::counted::FY_WEEKS", (rules::counted::FY_WEEKS.to_string(), ""), 92);
        check("rules::counted::FY_MONTHS", (rules::counted::FY_MONTHS.to_string(), ""), 93);
        check(
            "rules::counted::MONTH_WEEK_LIST",
            (rules::counted::MONTH_WEEK_LIST.to_string(), ""),
            94,
        );
        check("rules::counted::MONTHS_WEEKS", (rules::counted::MONTHS_WEEKS.to_string(), ""), 95);
        check(
            "rules::counted::WEEKS_SAID_ONCE",
            (rules::counted::WEEKS_SAID_ONCE.to_string(), ""),
            96,
        );
        check(
            "rules::counted::WEEKS_THEN_MONTH",
            (rules::counted::WEEKS_THEN_MONTH.to_string(), ""),
            97,
        );
        check(
            "rules::counted::NO_BASIS_BEFORE",
            (rules::counted::NO_BASIS_BEFORE.to_string(), ""),
            98,
        );
        check("rules::idioms::BARELY", (rules::idioms::BARELY.to_string(), ""), 99);
        check("rules::idioms::OVER", (rules::idioms::OVER.to_string(), ""), 100);
        check("rules::idioms::THAN", (rules::idioms::THAN.to_string(), ""), 101);
        check("rules::idioms::MANY", (rules::idioms::MANY.to_string(), ""), 102);
        check("rules::idioms::AGE_BOUND", (rules::idioms::AGE_BOUND.to_string(), ""), 103);
        check("rules::idioms::AGE_BOUND_RE", rules::idioms::AGE_BOUND_RE.written(), 104);
        check("rules::idioms::NEWER", (rules::idioms::NEWER.to_string(), ""), 105);
        check(
            "rules::idioms::NOT_FROM_A_DATE",
            (rules::idioms::NOT_FROM_A_DATE.to_string(), ""),
            106,
        );
        check("rules::idioms::OLDER_THAN", (rules::idioms::OLDER_THAN.to_string(), ""), 107);
        check("rules::idioms::OLDER_THAN_RE", rules::idioms::OLDER_THAN_RE.written(), 108);
        check("rules::idioms::WEEKEND", (rules::idioms::WEEKEND.to_string(), ""), 109);
        check("rules::idioms::BUT_ONE", (rules::idioms::BUT_ONE.to_string(), ""), 110);
        check(
            "rules::idioms::BEFORE_LAST_ENDS",
            (rules::idioms::BEFORE_LAST_ENDS.to_string(), ""),
            111,
        );
        check(
            "rules::idioms::DAY_BEFORE_LAST",
            (rules::idioms::DAY_BEFORE_LAST.to_string(), ""),
            112,
        );
        check("rules::idioms::A_DAY_NAME", (rules::idioms::A_DAY_NAME.to_string(), ""), 113);
        check("rules::idioms::MORE_THAN_A", (rules::idioms::MORE_THAN_A.to_string(), ""), 114);
        check("rules::idioms::DAYS_AGO", (rules::idioms::DAYS_AGO.to_string(), ""), 115);
        check("rules::idioms::DAYS_AGO_RE", rules::idioms::DAYS_AGO_RE.written(), 116);
        check("rules::idioms::LAST_DAYS", (rules::idioms::LAST_DAYS.to_string(), ""), 117);
        check("rules::idioms::LAST_DAYS_RE", rules::idioms::LAST_DAYS_RE.written(), 118);
        check("rules::idioms::OR_SO", (rules::idioms::OR_SO.to_string(), ""), 119);
        check("rules::idioms::TWO_COUNTS", (rules::idioms::TWO_COUNTS.to_string(), ""), 120);
        check("rules::idioms::SPAN_AGO", (rules::idioms::SPAN_AGO.to_string(), ""), 121);
        check("rules::idioms::SPAN_AGO_RE", rules::idioms::SPAN_AGO_RE.written(), 122);
        check("rules::idioms::LIST_AND", (rules::idioms::LIST_AND.to_string(), ""), 123);
        check("rules::idioms::HALF_LIST", (rules::idioms::HALF_LIST.to_string(), ""), 124);
        check("rules::idioms::HALF_COMMA", (rules::idioms::HALF_COMMA.to_string(), ""), 125);
        check(
            "rules::idioms::EITHER_HALF_LIST",
            (rules::idioms::EITHER_HALF_LIST.to_string(), ""),
            126,
        );
        check(
            "rules::idioms::YEAR_THEN_LIST",
            (rules::idioms::YEAR_THEN_LIST.to_string(), ""),
            127,
        );
        check("rules::idioms::LIST_AT_THE_END", rules::idioms::LIST_AT_THE_END.written(), 128);
        check(
            "rules::idioms::NO_QUANTITY_BEFORE",
            (rules::idioms::NO_QUANTITY_BEFORE.to_string(), ""),
            129,
        );
        check("rules::idioms::AFTER_ONCE", (rules::idioms::AFTER_ONCE.to_string(), ""), 130);
        check("rules::idioms::FREE_BEFORE", (rules::idioms::FREE_BEFORE.to_string(), ""), 131);
        check("rules::periods::DIGIT_FIRST", rules::periods::DIGIT_FIRST.written(), 132);
        check("rules::periods::YEAR_AFTER", rules::periods::YEAR_AFTER.written(), 133);
        check("rules::periods::QUARTER_LIST", (rules::periods::QUARTER_LIST.to_string(), ""), 134);
        check("rules::periods::QUARTERS_OF", (rules::periods::QUARTERS_OF.to_string(), ""), 135);
        check(
            "rules::periods::QUARTER_COMMAS",
            (rules::periods::QUARTER_COMMAS.to_string(), ""),
            136,
        );
        check("rules::periods::COMMAS_OF", (rules::periods::COMMAS_OF.to_string(), ""), 137);
        check("rules::periods::QH", (rules::periods::QH.to_string(), ""), 138);
        check("rules::periods::H_FY", (rules::periods::H_FY.to_string(), ""), 139);
        check("rules::periods::BASIS_TAG", (rules::periods::BASIS_TAG.to_string(), ""), 140);
        check("rules::periods::AY_WORD", (rules::periods::AY_WORD.to_string(), ""), 141);
        check(
            "rules::periods::NUMERIC_MONTH",
            (rules::periods::NUMERIC_MONTH.to_string(), ""),
            142,
        );
        check("rules::periods::NEXT_DAY", (rules::periods::NEXT_DAY.to_string(), ""), 143);
        check(
            "rules::periods::MONTH_JOINED_YEAR",
            (rules::periods::MONTH_JOINED_YEAR.to_string(), ""),
            144,
        );
        check(
            "rules::periods::THE_BASIS_UNIT",
            (rules::periods::THE_BASIS_UNIT.to_string(), ""),
            145,
        );
        check(
            "rules::periods::NAMED_BASIS_UNIT",
            (rules::periods::NAMED_BASIS_UNIT.to_string(), ""),
            146,
        );
        check("rules::periods::PART_TARGET", (rules::periods::PART_TARGET.to_string(), ""), 147);
        check("rules::periods::OF", (rules::periods::OF.to_string(), ""), 148);
        check("rules::periods::NTH", (rules::periods::NTH.to_string(), ""), 149);
        check("rules::periods::NTH_OF", (rules::periods::NTH_OF.to_string(), ""), 150);
        check("rules::periods::ENDING_AT", (rules::periods::ENDING_AT.to_string(), ""), 151);
        check(
            "rules::periods::ENDING_TARGET",
            (rules::periods::ENDING_TARGET.to_string(), ""),
            152,
        );
        check("rules::periods::DASHED_YEAR", (rules::periods::DASHED_YEAR.to_string(), ""), 153);
        check(
            "rules::periods::YEAR_THEN_LABEL",
            (rules::periods::YEAR_THEN_LABEL.to_string(), ""),
            154,
        );
        check("rules::periods::NTH_TARGET", (rules::periods::NTH_TARGET.to_string(), ""), 155);
        check("rules::periods::NOT_ENDING", (rules::periods::NOT_ENDING.to_string(), ""), 156);
        check("rules::periods::PART_ALT", (rules::periods::PART_ALT.to_string(), ""), 157);
        check("rules::relative::SUB_UNIT", (rules::relative::SUB_UNIT.to_string(), ""), 158);
        check("rules::relative::NTH_STRICT", (rules::relative::NTH_STRICT.to_string(), ""), 159);
        check("rules::relative::NTH_BACK", (rules::relative::NTH_BACK.to_string(), ""), 160);
        check(
            "rules::relative::FROM_THE_END",
            (rules::relative::FROM_THE_END.to_string(), ""),
            161,
        );
        check("rules::relative::END_UNIT", (rules::relative::END_UNIT.to_string(), ""), 162);
        check("rules::relative::PART", (rules::relative::PART.to_string(), ""), 163);
        check("rules::relative::FIRST_FEW", (rules::relative::FIRST_FEW.to_string(), ""), 164);
        check(
            "rules::relative::A_WHOLE_PART",
            (rules::relative::A_WHOLE_PART.to_string(), ""),
            165,
        );
        check("rules::relative::LIKELY_YEAR", (rules::relative::LIKELY_YEAR.to_string(), ""), 166);
        check(
            "rules::relative::YEAR_THEN_PART",
            (rules::relative::YEAR_THEN_PART.to_string(), ""),
            167,
        );
        check(
            "rules::relative::PART_OF_NAMED",
            (rules::relative::PART_OF_NAMED.to_string(), ""),
            168,
        );
        check("rules::relative::ONE_OF_TWO", (rules::relative::ONE_OF_TWO.to_string(), ""), 169);
        check("rules::relative::A_HALF", (rules::relative::A_HALF.to_string(), ""), 170);
        check(
            "rules::relative::QUARTER_OF_HALF",
            (rules::relative::QUARTER_OF_HALF.to_string(), ""),
            171,
        );
        check(
            "rules::relative::SAME_YEAR_BACK",
            (rules::relative::SAME_YEAR_BACK.to_string(), ""),
            172,
        );
        check("rules::relative::BACK_UNIT", (rules::relative::BACK_UNIT.to_string(), ""), 173);
        check("rules::relative::UNITS_BACK", (rules::relative::UNITS_BACK.to_string(), ""), 174);
        check(
            "rules::relative::UNITS_BACK_END",
            (rules::relative::UNITS_BACK_END.to_string(), ""),
            175,
        );
        check("rules::relative::NOT_FROM", (rules::relative::NOT_FROM.to_string(), ""), 176);
        check(
            "rules::relative::YEAR_ALONE_BEFORE",
            (rules::relative::YEAR_ALONE_BEFORE.to_string(), ""),
            177,
        );
        check(
            "rules::relative::A_YEAR_COMES_NEXT",
            (rules::relative::A_YEAR_COMES_NEXT.to_string(), ""),
            178,
        );
        check("rules::relative::NOBODYS", (rules::relative::NOBODYS.to_string(), ""), 179);
        check("rules::relative::YESTERDAY", (rules::relative::YESTERDAY.to_string(), ""), 180);
        check("rules::relative::TOMORROW", (rules::relative::TOMORROW.to_string(), ""), 181);
        check(
            "rules::relative::NOT_A_RANKING",
            (rules::relative::NOT_A_RANKING.to_string(), ""),
            182,
        );
        check("rules::dates::MONTH_IN", rules::dates::MONTH_IN.written(), 183);
        check("rules::dates::DECADE", (rules::dates::DECADE.to_string(), ""), 184);
        check("rules::dates::TD_BASIS", (rules::dates::TD_BASIS.to_string(), ""), 185);
        check("rules::dates::TD_PAST", (rules::dates::TD_PAST.to_string(), ""), 186);
        check("rules::dates::TD_SHORT", (rules::dates::TD_SHORT.to_string(), ""), 187);
        check("rules::dates::TD_UNIT_WORD", (rules::dates::TD_UNIT_WORD.to_string(), ""), 188);
        check("rules::dates::TD_CORE", (rules::dates::TD_CORE.to_string(), ""), 189);
        check("rules::dates::TD_TAIL", (rules::dates::TD_TAIL.to_string(), ""), 190);
        check("rules::dates::MAY_THE_VERB", (rules::dates::MAY_THE_VERB.to_string(), ""), 191);
        check("rules::dates::TD_MONTH_TAIL", (rules::dates::TD_MONTH_TAIL.to_string(), ""), 192);
        check("rules::dates::TD_UNTIL", (rules::dates::TD_UNTIL.to_string(), ""), 193);
        check("rules::dates::TD_MONTH", (rules::dates::TD_MONTH.to_string(), ""), 194);
        check("rules::dates::TD_SCALE", (rules::dates::TD_SCALE.to_string(), ""), 195);
        check("rules::dates::TD_A_FIGURE", (rules::dates::TD_A_FIGURE.to_string(), ""), 196);
        check("rules::dates::TD_DAY_ENDS", (rules::dates::TD_DAY_ENDS.to_string(), ""), 197);
        check("rules::dates::TD_DAY", (rules::dates::TD_DAY.to_string(), ""), 198);
        check(
            "rules::dates::TD_NOT_A_DAY_LED",
            (rules::dates::TD_NOT_A_DAY_LED.to_string(), ""),
            199,
        );
        check("rules::dates::TD_NOT_A_DAY", (rules::dates::TD_NOT_A_DAY.to_string(), ""), 200);
        check("rules::dates::TD_MQTD", (rules::dates::TD_MQTD.to_string(), ""), 201);
        check("rules::dates::TD_YTD", (rules::dates::TD_YTD.to_string(), ""), 202);
        check("rules::dates::TD_LAST", rules::dates::TD_LAST.written(), 203);
        check("rules::dates::TD_WHICH", rules::dates::TD_WHICH.written(), 204);
        check("rules::dates::TD_YEAR_BACK", rules::dates::TD_YEAR_BACK.written(), 205);
        check("rules::dates::TD_UNIT_BACK", rules::dates::TD_UNIT_BACK.written(), 206);
        check("rules::dates::TD_FISCAL", rules::dates::TD_FISCAL.written(), 207);
        check("rules::dates::TD_CALENDAR", rules::dates::TD_CALENDAR.written(), 208);
        check("rules::dates::TD_MONTH_YEAR", rules::dates::TD_MONTH_YEAR.written(), 209);
        check("rules::dates::TO_DATE", (rules::dates::TO_DATE.to_string(), ""), 210);
        check("rules::dates::TD_TARGET", (rules::dates::TD_TARGET.to_string(), ""), 211);
        check("rules::dates::TRAILING", (rules::dates::TRAILING.to_string(), ""), 212);
        check("beside::TO_THE_END", beside::TO_THE_END.written(), 213);
        check("beside::AND_THE_END", beside::AND_THE_END.written(), 214);
        check("beside::BETWEEN", beside::BETWEEN.written(), 215);
        check("beside::THEN_WEEKS", beside::THEN_WEEKS.written(), 216);
        check("beside::MORE_WEEKS", beside::MORE_WEEKS.written(), 217);
        check("beside::A_PLAIN_WEEK", beside::A_PLAIN_WEEK.written(), 218);
        check("beside::ANOTHER_WEEK", beside::ANOTHER_WEEK.written(), 219);
        check("beside::OF_ANOTHER", beside::OF_ANOTHER.written(), 220);
        check("beside::JOINS_WEEKS", beside::JOINS_WEEKS.written(), 221);
        check("beside::JUST_BEFORE", beside::JUST_BEFORE.written(), 222);
        check("beside::QUOTED_YEAR_GAP", beside::QUOTED_YEAR_GAP.written(), 223);
        check("beside::THEN_ITS_YEAR", beside::THEN_ITS_YEAR.written(), 224);
        check("beside::ENDS_THE_LINE", beside::ENDS_THE_LINE.written(), 225);
        check("beside::ITEM", beside::ITEM.written(), 226);
        check("beside::WEEK_THEN_A_WORD", beside::WEEK_THEN_A_WORD.written(), 227);
        check("beside::A_WEEK_NEXT", beside::A_WEEK_NEXT.written(), 228);
        check("beside::HASHES", beside::HASHES.written(), 229);
        check("beside::SAYS_WEEK", beside::SAYS_WEEK.written(), 230);
        check("beside::WORD", beside::WORD.written(), 231);
        check("beside::A_FIRST_NAME", beside::A_FIRST_NAME.written(), 232);
        check("beside::THEN_A_DAY", beside::THEN_A_DAY.written(), 233);
        check("beside::DOT_THEN_A_DAY", beside::DOT_THEN_A_DAY.written(), 234);
        check("connectors::STRONG_LINK", connectors::STRONG_LINK.written(), 235);
        check("connectors::WEAK_LINK", connectors::WEAK_LINK.written(), 236);
        check("connectors::LIST_LINK", connectors::LIST_LINK.written(), 237);
        check("connectors::SLASH_LINK", connectors::SLASH_LINK.written(), 238);
        check("connectors::GAP_WORDS", (connectors::GAP_WORDS.to_string(), ""), 239);
        check("connectors::GAP_WORDS_AFTER", (connectors::GAP_WORDS_AFTER.to_string(), ""), 240);
        check("connectors::COMPARISON_GAP", connectors::COMPARISON_GAP.written(), 241);
        check("connectors::COMPARISON_LEAD", connectors::COMPARISON_LEAD.written(), 242);
        check("connectors::LED_LINK", connectors::LED_LINK.written(), 243);
        check("connectors::OPERATOR", connectors::OPERATOR.written(), 244);
        check("connectors::FROM_PREFIX", connectors::FROM_PREFIX.written(), 245);
        check("connectors::FROM_FORWARD", connectors::FROM_FORWARD.written(), 246);
        check("connectors::COUNT_WORD", (connectors::COUNT_WORD.to_string(), ""), 247);
        check("connectors::DURATION_FROM", connectors::DURATION_FROM.written(), 248);
        check("connectors::COUNT_ON", connectors::COUNT_ON.written(), 249);
        check("connectors::PLUS_COUNT", connectors::PLUS_COUNT.written(), 250);
        check("connectors::COUNT_ON_HINT", connectors::COUNT_ON_HINT.written(), 251);
        check("connectors::NO_DATE_AFTER", (connectors::NO_DATE_AFTER.to_string(), ""), 252);
        check("connectors::END_OF", connectors::END_OF.written(), 253);
        check("connectors::RANGE_LEAD", connectors::RANGE_LEAD.written(), 254);
        check("connectors::BETWEEN_LEAD", connectors::BETWEEN_LEAD.written(), 255);
        check("connectors::CUE", connectors::CUE.written(), 256);
        check("connectors::TRAILING_CUE", connectors::TRAILING_CUE.written(), 257);
        check("connectors::NAME_TITLE", connectors::NAME_TITLE.written(), 258);
        check("connectors::PERSON_VERB", connectors::PERSON_VERB.written(), 259);
        check("connectors::SURNAME", connectors::SURNAME.written(), 260);
        check("connectors::POSSESSIVE", connectors::POSSESSIVE.written(), 261);
        check("connectors::VERSION_LEAD", connectors::VERSION_LEAD.written(), 262);
        check("connectors::CLOCK", (connectors::CLOCK.to_string(), ""), 263);
        check("connectors::QUALIFIER_AFTER", connectors::QUALIFIER_AFTER.written(), 264);
        check("connectors::SPLIT_YEAR_TAIL", connectors::SPLIT_YEAR_TAIL.written(), 265);
        check("connectors::WEEKDAY_THEN_WEEK", connectors::WEEKDAY_THEN_WEEK.written(), 266);
        check("connectors::ENDS_IN_WEEKDAY", connectors::ENDS_IN_WEEKDAY.written(), 267);
        check("connectors::WEEKS_ON", connectors::WEEKS_ON.written(), 268);
        check("connectors::UNIT_OF", connectors::UNIT_OF.written(), 269);
        check("connectors::QUALIFIER_BEFORE", connectors::QUALIFIER_BEFORE.written(), 270);
        check("connectors::NTH_LEAD", connectors::NTH_LEAD.written(), 271);
        check("connectors::NTH_TAIL", connectors::NTH_TAIL.written(), 272);
        check("connectors::ENDS_IN_LAST_TO_DATE", connectors::ENDS_IN_LAST_TO_DATE.written(), 273);
        check("connectors::THEN_A_MONTH", connectors::THEN_A_MONTH.written(), 274);
        check(
            "connectors::ENDS_IN_MONTH_TO_DATE",
            connectors::ENDS_IN_MONTH_TO_DATE.written(),
            275,
        );
        check("connectors::THEN_A_YEAR", connectors::THEN_A_YEAR.written(), 276);
        check("connectors::ORDINAL_THEN", connectors::ORDINAL_THEN.written(), 277);
        check("connectors::ARTICLE", connectors::ARTICLE.written(), 278);
        check("connectors::MOD_PREFIX_ANY", connectors::MOD_PREFIX_ANY.written(), 279);
        check("qualifiers::COUNT", (qualifiers::COUNT.to_string(), ""), 280);
        check("qualifiers::SOME_DAYS", (qualifiers::SOME_DAYS.to_string(), ""), 281);
        check("qualifiers::GOES_ON", (qualifiers::GOES_ON.to_string(), ""), 282);
        check(
            "qualifiers::COUNTS_FROM_SOMETHING",
            qualifiers::COUNTS_FROM_SOMETHING.written(),
            283,
        );
        check("qualifiers::YOUNG", qualifiers::YOUNG.written(), 284);
        check("qualifiers::MUST_BE", qualifiers::MUST_BE.written(), 285);
        check("qualifiers::PEOPLE", qualifiers::PEOPLE.written(), 286);
        check("qualifiers::KEPT", qualifiers::KEPT.written(), 287);
        check("qualifiers::A_FIGURE", (qualifiers::A_FIGURE.to_string(), ""), 288);
        check("qualifiers::A_CODE", (qualifiers::A_CODE.to_string(), ""), 289);
        check("qualifiers::VERSUS", (qualifiers::VERSUS.to_string(), ""), 290);
        check("qualifiers::FIGURE_BEFORE", qualifiers::FIGURE_BEFORE.written(), 291);
        check("qualifiers::FIGURE_AFTER", qualifiers::FIGURE_AFTER.written(), 292);
        check("qualifiers::NO_THING_AFTER", qualifiers::NO_THING_AFTER.written(), 293);
        check("qualifiers::IS_A_COUNT", qualifiers::IS_A_COUNT.written(), 294);
        check("qualifiers::LIMIT_BEFORE", qualifiers::LIMIT_BEFORE.written(), 295);
        check("qualifiers::NUMBER", (qualifiers::NUMBER.to_string(), ""), 296);
        check("qualifiers::FIRST_OF_TWO", qualifiers::FIRST_OF_TWO.written(), 297);
        check("qualifiers::A_STRETCH_BEFORE", qualifiers::A_STRETCH_BEFORE.written(), 298);
        check("qualifiers::A_STRETCH", qualifiers::A_STRETCH.written(), 299);
        check("qualifiers::WITHIN_BEFORE", qualifiers::WITHIN_BEFORE.written(), 300);
        check("qualifiers::IS_A_LIMIT", qualifiers::IS_A_LIMIT.written(), 301);
        check("qualifiers::NOT_BEFORE", qualifiers::NOT_BEFORE.written(), 302);
        check("qualifiers::LEAVES_OUT", (qualifiers::LEAVES_OUT.to_string(), ""), 303);
        check("qualifiers::LEFT_OUT_BEFORE", qualifiers::LEFT_OUT_BEFORE.written(), 304);
        check("qualifiers::IS_BOUNDED", qualifiers::IS_BOUNDED.written(), 305);
        check("qualifiers::LEAVES_OUT_AFTER", qualifiers::LEAVES_OUT_AFTER.written(), 306);
        check("qualifiers::LEAVES_OUT_GAP", qualifiers::LEAVES_OUT_GAP.written(), 307);
        check("qualifiers::SOME_DAYS_BEFORE", qualifiers::SOME_DAYS_BEFORE.written(), 308);
        check("qualifiers::SOME_DAYS_AFTER", qualifiers::SOME_DAYS_AFTER.written(), 309);
        check("qualifiers::SOME_QUARTERS", (qualifiers::SOME_QUARTERS.to_string(), ""), 310);
        check("qualifiers::SOME_QUARTERS_BEFORE", qualifiers::SOME_QUARTERS_BEFORE.written(), 311);
        check("qualifiers::SOME_QUARTERS_AFTER", qualifiers::SOME_QUARTERS_AFTER.written(), 312);
        check("qualifiers::A_YEAR", (qualifiers::A_YEAR.to_string(), ""), 313);
        check("qualifiers::OPENS_WITH_A_YEAR", qualifiers::OPENS_WITH_A_YEAR.written(), 314);
        check("qualifiers::ENDS_WITH_A_YEAR", qualifiers::ENDS_WITH_A_YEAR.written(), 315);
        check("qualifiers::COUNT_BEFORE", qualifiers::COUNT_BEFORE.written(), 316);
        check("qualifiers::COUNT_THEN_A_BOUND", qualifiers::COUNT_THEN_A_BOUND.written(), 317);
        check("qualifiers::HAS_AN_END", qualifiers::HAS_AN_END.written(), 318);
        check("qualifiers::STARTS_AS_A_BOUND", qualifiers::STARTS_AS_A_BOUND.written(), 319);
        check("qualifiers::A_WEEKEND", qualifiers::A_WEEKEND.written(), 320);
        check("qualifiers::NAMED_FROM", qualifiers::NAMED_FROM.written(), 321);
        check("qualifiers::A_DAY_OR_WEEKEND", (qualifiers::A_DAY_OR_WEEKEND.to_string(), ""), 322);
        check("qualifiers::ENDS_IN_A_DAY", qualifiers::ENDS_IN_A_DAY.written(), 323);
        check("qualifiers::IS_A_DAY", qualifiers::IS_A_DAY.written(), 324);
        check("qualifiers::THEN_A_DATE", qualifiers::THEN_A_DATE.written(), 325);
        check("qualifiers::LAST_ONE", qualifiers::LAST_ONE.written(), 326);
        check("qualifiers::BUT_ONE_AFTER", qualifiers::BUT_ONE_AFTER.written(), 327);
        check("qualifiers::ENDS_BUT_ONE", qualifiers::ENDS_BUT_ONE.written(), 328);
        check("qualifiers::ALL_OF_THEM", qualifiers::ALL_OF_THEM.written(), 329);
        check("qualifiers::A_WINDOW", qualifiers::A_WINDOW.written(), 330);
        check("qualifiers::WINDOW_FROM", qualifiers::WINDOW_FROM.written(), 331);
        check("qualifiers::WINDOW_FROM_A_DATE", qualifiers::WINDOW_FROM_A_DATE.written(), 332);
        check("qualifiers::LISTED", qualifiers::LISTED.written(), 333);
        check("qualifiers::OPENS_LEFT_OUT", qualifiers::OPENS_LEFT_OUT.written(), 334);
        check("qualifiers::MORE_WORDS", qualifiers::MORE_WORDS.written(), 335);
        check("qualifiers::THEN_A_VERB", qualifiers::THEN_A_VERB.written(), 336);
        check("qualifiers::SOME_OF_A_YEAR", qualifiers::SOME_OF_A_YEAR.written(), 337);
        check("qualifiers::DAY_NAMES", (qualifiers::DAY_NAMES.to_string(), ""), 338);
        check("qualifiers::VERBS_OVER", (qualifiers::VERBS_OVER.to_string(), ""), 339);
        check("qualifiers::NOT_COUNTED", (qualifiers::NOT_COUNTED.to_string(), ""), 340);
        check("scanning::COUNTED_UNIT", (scanning::COUNTED_UNIT.to_string(), ""), 341);
        check("scanning::ORDINAL_LED", scanning::ORDINAL_LED.written(), 342);
        check("scanning::ORDINAL_BEFORE", scanning::ORDINAL_BEFORE.written(), 343);
        check("scanning::SAYS_ISO", scanning::SAYS_ISO.written(), 344);
        check("scanning::THEN_ISO", scanning::THEN_ISO.written(), 345);
        check("scanning::COMMA_GAP", scanning::COMMA_GAP.written(), 346);
        check("scanning::WEEKDAY_GAP", scanning::WEEKDAY_GAP.written(), 347);
        check("scanning::TILL_GAP", scanning::TILL_GAP.written(), 348);
        check("scanning::FROM_DATE_GAP", scanning::FROM_DATE_GAP.written(), 349);
        check("scanning::COUNTS_FROM", scanning::COUNTS_FROM.written(), 350);
        check("scanning::AGO_DAY", scanning::AGO_DAY.written(), 351);
        check("scanning::AHEAD_OF", scanning::AHEAD_OF.written(), 352);
        check("scanning::OF_GAP", scanning::OF_GAP.written(), 353);
        check("scanning::LABEL_YEAR_GAP", scanning::LABEL_YEAR_GAP.written(), 354);
        check("scanning::YEAR_LABEL_GAP", scanning::YEAR_LABEL_GAP.written(), 355);
        check("scanning::WEEKDAY_WEEK_GAP", scanning::WEEKDAY_WEEK_GAP.written(), 356);
        check("scanning::WEEK_WEEKDAY_GAP", scanning::WEEK_WEEKDAY_GAP.written(), 357);
        check("scanning::YEARS_OWN", scanning::YEARS_OWN.written(), 358);
        check("scanning::BLANKS", scanning::BLANKS.written(), 359);
        check("scanning::THEN_YEARS_AGO", scanning::THEN_YEARS_AGO.written(), 360);
        check("scanning::AFTER_THE", scanning::AFTER_THE.written(), 361);
        check("scanning::NOTHING_NEXT", scanning::NOTHING_NEXT.written(), 362);
        check("scanning::A_QUARTER", (scanning::A_QUARTER.to_string(), ""), 363);
        check("scanning::SET_AGAINST", scanning::SET_AGAINST.written(), 364);
        check("scanning::THE_OR_PAST", scanning::THE_OR_PAST.written(), 365);
        check("scanning::A_MARCH", scanning::A_MARCH.written(), 366);
        check("scanning::IN_A_MONTH", scanning::IN_A_MONTH.written(), 367);
        check("scanning::TAKES_THE_YEAR", scanning::TAKES_THE_YEAR.written(), 368);
        check("linking::DASH_OPENS_A_LINE", linking::DASH_OPENS_A_LINE.written(), 369);
        check("linking::A_BLANK_LINE", linking::A_BLANK_LINE.written(), 370);
        check("linking::OPENS_WITH_A_BULLET", linking::OPENS_WITH_A_BULLET.written(), 371);
        check("linking::MORE_ON_THE_LINE", linking::MORE_ON_THE_LINE.written(), 372);
        check("linking::A_NOTE_ON_IT", linking::A_NOTE_ON_IT.written(), 373);
        check("linking::BARE_TO", linking::BARE_TO.written(), 374);
        check("linking::MONTH_TWO_DIGITS", linking::MONTH_TWO_DIGITS.written(), 375);
        check("linking::FROM_THE_ONE_NAMED", linking::FROM_THE_ONE_NAMED.written(), 376);
        check("linking::YEAR_FIRST", linking::YEAR_FIRST.written(), 377);
        check("pipeline::COUNTS_FROM_NAMED", pipeline::COUNTS_FROM_NAMED.written(), 378);
        check("pipeline::SHORT_YEAR_BACK", pipeline::SHORT_YEAR_BACK.written(), 379);
        check("pipeline::A_YEAR_BEFORE", pipeline::A_YEAR_BEFORE.written(), 380);
        check("pipeline::LY_OR_PY", pipeline::LY_OR_PY.written(), 381);
        check("pipeline::EARLIER", pipeline::EARLIER.written(), 382);
        check("pipeline::DESCRIBES", pipeline::DESCRIBES.written(), 383);
        check("pipeline::TO_DATE_END", pipeline::TO_DATE_END.written(), 384);
        check("pipeline::A_DAY_LED", pipeline::A_DAY_LED.written(), 385);
        check("pipeline::A_DAY_ENDS", pipeline::A_DAY_ENDS.written(), 386);
        check("prefilter::UNTRIGGERED", prefilter::UNTRIGGERED.written(), 389);
        check("normalize::ABBREV_DOT", normalize::ABBREV_DOT.written(), 392);
        check("normalize::TOUCHES_A_LETTER", normalize::TOUCHES_A_LETTER.written(), 393);
        check("normalize::NUMBERED_UNIT", normalize::NUMBERED_UNIT.written(), 394);
        check("normalize::COUNT_UNIT", normalize::COUNT_UNIT.written(), 395);
        check("tokens::LEX", tokens::LEX.written(), 396);
        check("tokens::MAY_HOLD", tokens::MAY_HOLD.written(), 397);
        check("tokens::MONTH_ALT", (tokens::MONTH_ALT.to_string(), ""), 399);
        check("vocab::DIGITS", (vocab::DIGITS.to_string(), ""), 400);
        check("vocab::COUNT_WORDS", (vocab::COUNT_WORDS.to_string(), ""), 401);
        check("vocab::BUSINESS_DAY_WORD", (vocab::BUSINESS_DAY_WORD.to_string(), ""), 402);
        check("vocab::BUSINESS_DAYS", (vocab::BUSINESS_DAYS.to_string(), ""), 403);
        check("vocab::COUPLE", vocab::COUPLE.written(), 404);
        check("vocab::MONTH_RE", vocab::MONTH_RE.written(), 405);
        check("vocab::UNDER_A_HUNDRED", (vocab::UNDER_A_HUNDRED.to_string(), ""), 406);
        for (i, rule) in rules::RULES.iter().enumerate() {
            let row = &all["rules"][i];
            assert_eq!(row[0], rule.name);
            let got = rule.read.as_ref().map(|(p, _)| p.written().0);
            if row[1].as_str() != got.as_deref() {
                wrong.push(format!("rule {}", rule.name));
            }
        }
        assert_eq!(all["rules"].as_array().unwrap().len(), rules::RULES.len());
        println!(
            "{} texts and patterns, {} rules",
            all["texts"].as_array().unwrap().len(),
            rules::RULES.len()
        );
        assert!(
            wrong.is_empty(),
            "{} differ:\n{}",
            wrong.len(),
            wrong.join("\n").chars().take(3000).collect::<String>()
        );
    }

    /// Not in CI: the answers come from a script.
    #[test]
    fn every_match_is_the_one_of_the_python_code() {
        let Ok(path) = std::env::var("DW_MATCHES") else { return };
        let all: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let texts = |k: &str| {
            all[k]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t.as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        };
        let (texts, low) = (texts("texts"), texts("low"));
        let (mut same, mut wrong) = (0usize, vec![]);
        let mut check = |name: &str, p: &pattern::Pattern| {
            let row = all["rows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r[0] == name)
                .unwrap_or_else(|| panic!("{name}"));
            let mut want = std::collections::HashMap::new();
            for m in row[1].as_array().unwrap() {
                want.insert(
                    (m[0].as_u64().unwrap() as usize, m[1].as_u64().unwrap()),
                    m[2].clone(),
                );
            }
            let kinds: &[u64] = if name.starts_with("rule ") { &[3] } else { &[0, 1, 2] };
            for (j, t) in texts.iter().enumerate() {
                for &h in kinds {
                    let t = if h == 3 { &low[j] } else { t };
                    let got = match h {
                        0 | 3 => p.search(t, 0),
                        1 => p.at(t, 0),
                        _ => p.whole(t),
                    };
                    let ok = match (want.get(&(j, h)), &got) {
                        (None, None) => true,
                        (Some(w), Some(g)) => {
                            w.as_array().unwrap().iter().enumerate().all(|(i, s)| {
                                g.span(i)
                                    == s.as_array().map(|s| {
                                        (
                                            s[0].as_u64().unwrap() as usize,
                                            s[1].as_u64().unwrap() as usize,
                                        )
                                    })
                            })
                        }
                        _ => false,
                    };
                    if ok {
                        same += 1
                    } else {
                        wrong.push(format!(
                            "{name} [{h}] {t:?} want {:?} got {:?}",
                            want.get(&(j, h)).map(|v| v.to_string()),
                            got.map(|g| g.span(0))
                        ))
                    }
                }
            }
        };
        check("rules::parts::WEEKDAY_RE", &rules::parts::WEEKDAY_RE);
        check("rules::parts::PAST_RE", &rules::parts::PAST_RE);
        check("rules::parts::FUTURE_RE", &rules::parts::FUTURE_RE);
        check("rules::parts::YEAR_TAIL_RE", &rules::parts::YEAR_TAIL_RE);
        check("rules::parts::REL_YEAR_TAIL_RE", &rules::parts::REL_YEAR_TAIL_RE);
        check("rules::parts::OF_RE", &rules::parts::OF_RE);
        check("rules::parts::YEAR_DIGITS", &rules::parts::YEAR_DIGITS);
        check("rules::parts::SPAN_DIGITS", &rules::parts::SPAN_DIGITS);
        check("rules::parts::PLAIN_SPLIT", &rules::parts::PLAIN_SPLIT);
        check("rules::counted::ISO_FORM", &rules::counted::ISO_FORM);
        check("rules::counted::SAYS_FISCAL", &rules::counted::SAYS_FISCAL);
        check("rules::counted::SPAN_WORDS", &rules::counted::SPAN_WORDS);
        check("rules::counted::WITHIN_HEAD", &rules::counted::WITHIN_HEAD);
        check("rules::idioms::AGE_BOUND_RE", &rules::idioms::AGE_BOUND_RE);
        check("rules::idioms::OLDER_THAN_RE", &rules::idioms::OLDER_THAN_RE);
        check("rules::idioms::DAYS_AGO_RE", &rules::idioms::DAYS_AGO_RE);
        check("rules::idioms::LAST_DAYS_RE", &rules::idioms::LAST_DAYS_RE);
        check("rules::idioms::SPAN_AGO_RE", &rules::idioms::SPAN_AGO_RE);
        check("rules::idioms::LIST_AT_THE_END", &rules::idioms::LIST_AT_THE_END);
        check("rules::periods::DIGIT_FIRST", &rules::periods::DIGIT_FIRST);
        check("rules::periods::YEAR_AFTER", &rules::periods::YEAR_AFTER);
        check("rules::dates::MONTH_IN", &rules::dates::MONTH_IN);
        check("rules::dates::TD_LAST", &rules::dates::TD_LAST);
        check("rules::dates::TD_WHICH", &rules::dates::TD_WHICH);
        check("rules::dates::TD_YEAR_BACK", &rules::dates::TD_YEAR_BACK);
        check("rules::dates::TD_UNIT_BACK", &rules::dates::TD_UNIT_BACK);
        check("rules::dates::TD_FISCAL", &rules::dates::TD_FISCAL);
        check("rules::dates::TD_CALENDAR", &rules::dates::TD_CALENDAR);
        check("rules::dates::TD_MONTH_YEAR", &rules::dates::TD_MONTH_YEAR);
        check("beside::TO_THE_END", &beside::TO_THE_END);
        check("beside::AND_THE_END", &beside::AND_THE_END);
        check("beside::BETWEEN", &beside::BETWEEN);
        check("beside::THEN_WEEKS", &beside::THEN_WEEKS);
        check("beside::MORE_WEEKS", &beside::MORE_WEEKS);
        check("beside::A_PLAIN_WEEK", &beside::A_PLAIN_WEEK);
        check("beside::ANOTHER_WEEK", &beside::ANOTHER_WEEK);
        check("beside::OF_ANOTHER", &beside::OF_ANOTHER);
        check("beside::JOINS_WEEKS", &beside::JOINS_WEEKS);
        check("beside::JUST_BEFORE", &beside::JUST_BEFORE);
        check("beside::QUOTED_YEAR_GAP", &beside::QUOTED_YEAR_GAP);
        check("beside::THEN_ITS_YEAR", &beside::THEN_ITS_YEAR);
        check("beside::ENDS_THE_LINE", &beside::ENDS_THE_LINE);
        check("beside::ITEM", &beside::ITEM);
        check("beside::WEEK_THEN_A_WORD", &beside::WEEK_THEN_A_WORD);
        check("beside::A_WEEK_NEXT", &beside::A_WEEK_NEXT);
        check("beside::HASHES", &beside::HASHES);
        check("beside::SAYS_WEEK", &beside::SAYS_WEEK);
        check("beside::WORD", &beside::WORD);
        check("beside::A_FIRST_NAME", &beside::A_FIRST_NAME);
        check("beside::THEN_A_DAY", &beside::THEN_A_DAY);
        check("beside::DOT_THEN_A_DAY", &beside::DOT_THEN_A_DAY);
        check("connectors::STRONG_LINK", &connectors::STRONG_LINK);
        check("connectors::WEAK_LINK", &connectors::WEAK_LINK);
        check("connectors::LIST_LINK", &connectors::LIST_LINK);
        check("connectors::SLASH_LINK", &connectors::SLASH_LINK);
        check("connectors::COMPARISON_GAP", &connectors::COMPARISON_GAP);
        check("connectors::COMPARISON_LEAD", &connectors::COMPARISON_LEAD);
        check("connectors::LED_LINK", &connectors::LED_LINK);
        check("connectors::OPERATOR", &connectors::OPERATOR);
        check("connectors::FROM_PREFIX", &connectors::FROM_PREFIX);
        check("connectors::FROM_FORWARD", &connectors::FROM_FORWARD);
        check("connectors::DURATION_FROM", &connectors::DURATION_FROM);
        check("connectors::COUNT_ON", &connectors::COUNT_ON);
        check("connectors::PLUS_COUNT", &connectors::PLUS_COUNT);
        check("connectors::COUNT_ON_HINT", &connectors::COUNT_ON_HINT);
        check("connectors::END_OF", &connectors::END_OF);
        check("connectors::RANGE_LEAD", &connectors::RANGE_LEAD);
        check("connectors::BETWEEN_LEAD", &connectors::BETWEEN_LEAD);
        check("connectors::CUE", &connectors::CUE);
        check("connectors::TRAILING_CUE", &connectors::TRAILING_CUE);
        check("connectors::NAME_TITLE", &connectors::NAME_TITLE);
        check("connectors::PERSON_VERB", &connectors::PERSON_VERB);
        check("connectors::SURNAME", &connectors::SURNAME);
        check("connectors::POSSESSIVE", &connectors::POSSESSIVE);
        check("connectors::VERSION_LEAD", &connectors::VERSION_LEAD);
        check("connectors::QUALIFIER_AFTER", &connectors::QUALIFIER_AFTER);
        check("connectors::SPLIT_YEAR_TAIL", &connectors::SPLIT_YEAR_TAIL);
        check("connectors::WEEKDAY_THEN_WEEK", &connectors::WEEKDAY_THEN_WEEK);
        check("connectors::ENDS_IN_WEEKDAY", &connectors::ENDS_IN_WEEKDAY);
        check("connectors::WEEKS_ON", &connectors::WEEKS_ON);
        check("connectors::UNIT_OF", &connectors::UNIT_OF);
        check("connectors::QUALIFIER_BEFORE", &connectors::QUALIFIER_BEFORE);
        check("connectors::NTH_LEAD", &connectors::NTH_LEAD);
        check("connectors::NTH_TAIL", &connectors::NTH_TAIL);
        check("connectors::ENDS_IN_LAST_TO_DATE", &connectors::ENDS_IN_LAST_TO_DATE);
        check("connectors::THEN_A_MONTH", &connectors::THEN_A_MONTH);
        check("connectors::ENDS_IN_MONTH_TO_DATE", &connectors::ENDS_IN_MONTH_TO_DATE);
        check("connectors::THEN_A_YEAR", &connectors::THEN_A_YEAR);
        check("connectors::ORDINAL_THEN", &connectors::ORDINAL_THEN);
        check("connectors::ARTICLE", &connectors::ARTICLE);
        check("connectors::MOD_PREFIX_ANY", &connectors::MOD_PREFIX_ANY);
        check("qualifiers::COUNTS_FROM_SOMETHING", &qualifiers::COUNTS_FROM_SOMETHING);
        check("qualifiers::YOUNG", &qualifiers::YOUNG);
        check("qualifiers::MUST_BE", &qualifiers::MUST_BE);
        check("qualifiers::PEOPLE", &qualifiers::PEOPLE);
        check("qualifiers::KEPT", &qualifiers::KEPT);
        check("qualifiers::FIGURE_BEFORE", &qualifiers::FIGURE_BEFORE);
        check("qualifiers::FIGURE_AFTER", &qualifiers::FIGURE_AFTER);
        check("qualifiers::NO_THING_AFTER", &qualifiers::NO_THING_AFTER);
        check("qualifiers::IS_A_COUNT", &qualifiers::IS_A_COUNT);
        check("qualifiers::LIMIT_BEFORE", &qualifiers::LIMIT_BEFORE);
        check("qualifiers::FIRST_OF_TWO", &qualifiers::FIRST_OF_TWO);
        check("qualifiers::A_STRETCH_BEFORE", &qualifiers::A_STRETCH_BEFORE);
        check("qualifiers::A_STRETCH", &qualifiers::A_STRETCH);
        check("qualifiers::WITHIN_BEFORE", &qualifiers::WITHIN_BEFORE);
        check("qualifiers::IS_A_LIMIT", &qualifiers::IS_A_LIMIT);
        check("qualifiers::NOT_BEFORE", &qualifiers::NOT_BEFORE);
        check("qualifiers::LEFT_OUT_BEFORE", &qualifiers::LEFT_OUT_BEFORE);
        check("qualifiers::IS_BOUNDED", &qualifiers::IS_BOUNDED);
        check("qualifiers::LEAVES_OUT_AFTER", &qualifiers::LEAVES_OUT_AFTER);
        check("qualifiers::LEAVES_OUT_GAP", &qualifiers::LEAVES_OUT_GAP);
        check("qualifiers::SOME_DAYS_BEFORE", &qualifiers::SOME_DAYS_BEFORE);
        check("qualifiers::SOME_DAYS_AFTER", &qualifiers::SOME_DAYS_AFTER);
        check("qualifiers::SOME_QUARTERS_BEFORE", &qualifiers::SOME_QUARTERS_BEFORE);
        check("qualifiers::SOME_QUARTERS_AFTER", &qualifiers::SOME_QUARTERS_AFTER);
        check("qualifiers::OPENS_WITH_A_YEAR", &qualifiers::OPENS_WITH_A_YEAR);
        check("qualifiers::ENDS_WITH_A_YEAR", &qualifiers::ENDS_WITH_A_YEAR);
        check("qualifiers::COUNT_BEFORE", &qualifiers::COUNT_BEFORE);
        check("qualifiers::COUNT_THEN_A_BOUND", &qualifiers::COUNT_THEN_A_BOUND);
        check("qualifiers::HAS_AN_END", &qualifiers::HAS_AN_END);
        check("qualifiers::STARTS_AS_A_BOUND", &qualifiers::STARTS_AS_A_BOUND);
        check("qualifiers::A_WEEKEND", &qualifiers::A_WEEKEND);
        check("qualifiers::NAMED_FROM", &qualifiers::NAMED_FROM);
        check("qualifiers::ENDS_IN_A_DAY", &qualifiers::ENDS_IN_A_DAY);
        check("qualifiers::IS_A_DAY", &qualifiers::IS_A_DAY);
        check("qualifiers::THEN_A_DATE", &qualifiers::THEN_A_DATE);
        check("qualifiers::LAST_ONE", &qualifiers::LAST_ONE);
        check("qualifiers::BUT_ONE_AFTER", &qualifiers::BUT_ONE_AFTER);
        check("qualifiers::ENDS_BUT_ONE", &qualifiers::ENDS_BUT_ONE);
        check("qualifiers::ALL_OF_THEM", &qualifiers::ALL_OF_THEM);
        check("qualifiers::A_WINDOW", &qualifiers::A_WINDOW);
        check("qualifiers::WINDOW_FROM", &qualifiers::WINDOW_FROM);
        check("qualifiers::WINDOW_FROM_A_DATE", &qualifiers::WINDOW_FROM_A_DATE);
        check("qualifiers::LISTED", &qualifiers::LISTED);
        check("qualifiers::OPENS_LEFT_OUT", &qualifiers::OPENS_LEFT_OUT);
        check("qualifiers::MORE_WORDS", &qualifiers::MORE_WORDS);
        check("qualifiers::THEN_A_VERB", &qualifiers::THEN_A_VERB);
        check("qualifiers::SOME_OF_A_YEAR", &qualifiers::SOME_OF_A_YEAR);
        check("scanning::ORDINAL_LED", &scanning::ORDINAL_LED);
        check("scanning::ORDINAL_BEFORE", &scanning::ORDINAL_BEFORE);
        check("scanning::SAYS_ISO", &scanning::SAYS_ISO);
        check("scanning::THEN_ISO", &scanning::THEN_ISO);
        check("scanning::COMMA_GAP", &scanning::COMMA_GAP);
        check("scanning::WEEKDAY_GAP", &scanning::WEEKDAY_GAP);
        check("scanning::TILL_GAP", &scanning::TILL_GAP);
        check("scanning::FROM_DATE_GAP", &scanning::FROM_DATE_GAP);
        check("scanning::COUNTS_FROM", &scanning::COUNTS_FROM);
        check("scanning::AGO_DAY", &scanning::AGO_DAY);
        check("scanning::AHEAD_OF", &scanning::AHEAD_OF);
        check("scanning::OF_GAP", &scanning::OF_GAP);
        check("scanning::LABEL_YEAR_GAP", &scanning::LABEL_YEAR_GAP);
        check("scanning::YEAR_LABEL_GAP", &scanning::YEAR_LABEL_GAP);
        check("scanning::WEEKDAY_WEEK_GAP", &scanning::WEEKDAY_WEEK_GAP);
        check("scanning::WEEK_WEEKDAY_GAP", &scanning::WEEK_WEEKDAY_GAP);
        check("scanning::YEARS_OWN", &scanning::YEARS_OWN);
        check("scanning::BLANKS", &scanning::BLANKS);
        check("scanning::THEN_YEARS_AGO", &scanning::THEN_YEARS_AGO);
        check("scanning::AFTER_THE", &scanning::AFTER_THE);
        check("scanning::NOTHING_NEXT", &scanning::NOTHING_NEXT);
        check("scanning::SET_AGAINST", &scanning::SET_AGAINST);
        check("scanning::THE_OR_PAST", &scanning::THE_OR_PAST);
        check("scanning::A_MARCH", &scanning::A_MARCH);
        check("scanning::IN_A_MONTH", &scanning::IN_A_MONTH);
        check("scanning::TAKES_THE_YEAR", &scanning::TAKES_THE_YEAR);
        check("linking::DASH_OPENS_A_LINE", &linking::DASH_OPENS_A_LINE);
        check("linking::A_BLANK_LINE", &linking::A_BLANK_LINE);
        check("linking::OPENS_WITH_A_BULLET", &linking::OPENS_WITH_A_BULLET);
        check("linking::MORE_ON_THE_LINE", &linking::MORE_ON_THE_LINE);
        check("linking::A_NOTE_ON_IT", &linking::A_NOTE_ON_IT);
        check("linking::BARE_TO", &linking::BARE_TO);
        check("linking::MONTH_TWO_DIGITS", &linking::MONTH_TWO_DIGITS);
        check("linking::FROM_THE_ONE_NAMED", &linking::FROM_THE_ONE_NAMED);
        check("linking::YEAR_FIRST", &linking::YEAR_FIRST);
        check("pipeline::COUNTS_FROM_NAMED", &pipeline::COUNTS_FROM_NAMED);
        check("pipeline::SHORT_YEAR_BACK", &pipeline::SHORT_YEAR_BACK);
        check("pipeline::A_YEAR_BEFORE", &pipeline::A_YEAR_BEFORE);
        check("pipeline::LY_OR_PY", &pipeline::LY_OR_PY);
        check("pipeline::EARLIER", &pipeline::EARLIER);
        check("pipeline::DESCRIBES", &pipeline::DESCRIBES);
        check("pipeline::TO_DATE_END", &pipeline::TO_DATE_END);
        check("pipeline::A_DAY_LED", &pipeline::A_DAY_LED);
        check("pipeline::A_DAY_ENDS", &pipeline::A_DAY_ENDS);
        check("prefilter::UNTRIGGERED", &prefilter::UNTRIGGERED);
        check("normalize::ABBREV_DOT", &normalize::ABBREV_DOT);
        check("normalize::TOUCHES_A_LETTER", &normalize::TOUCHES_A_LETTER);
        check("normalize::NUMBERED_UNIT", &normalize::NUMBERED_UNIT);
        check("normalize::COUNT_UNIT", &normalize::COUNT_UNIT);
        check("tokens::LEX", &tokens::LEX);
        check("tokens::MAY_HOLD", &tokens::MAY_HOLD);
        check("vocab::COUPLE", &vocab::COUPLE);
        check("vocab::MONTH_RE", &vocab::MONTH_RE);
        for rule in rules::RULES.iter() {
            if let Some((p, _)) = &rule.read {
                check(&format!("rule {}", rule.name), p)
            }
        }
        println!("{same} the same, {} not", wrong.len());
        assert!(
            wrong.is_empty(),
            "{}",
            wrong.iter().take(14).cloned().collect::<Vec<_>>().join(
                "
"
            )
        );
    }
}
