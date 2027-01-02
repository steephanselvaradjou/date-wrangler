# date-wrangler for Rust

Turns the dates people write, such as `Q1 FY25`, `last 3 months`, `since March` or `15-20 Mar`, into exact
ranges that can go straight into a query. This is the Rust core of the library
[date-wrangler](https://github.com/steephanselvaradjou/date-wrangler): its Python and JavaScript packages
give the same answers, because they ask this crate.

```rust
use date_wrangler::{parse, parse_one, Config, Date, JoinedBy};

let today: Date = "2026-10-08".parse()?;
let config = Config::default();

let text = "revenue for Q1 FY25 vs last month";
let found = parse(text, today, &config);
assert_eq!(found[0].text, "Q1 FY25");
assert_eq!(&text[found[0].span.0..found[0].span.1], "Q1 FY25");
assert_eq!(found[0].range.to_string(), "2024-04-01 .. 2024-06-30 (91 days)");
assert_eq!(found[1].range.to_string(), "2026-09-01 .. 2026-09-30 (30 days)");
assert_eq!(found[1].joined_by, Some(JoinedBy::Compare));

// A range can be open: this one has no end.
let since = parse_one("since March", today, &config).unwrap().range;
assert_eq!((since.start, since.end), (Date::new(2026, 3, 1), None));
# Ok::<(), date_wrangler::Error>(())
```

`range.end` is the first day *after* the range, so that a condition in SQL is right for a column with times too.
`range.end_inclusive()` is the last day in it.

What is read, and what is left alone on purpose, is in
[the documentation of the library](https://github.com/steephanselvaradjou/date-wrangler#what-it-understands).

## Today

The crate has no clock unless you ask for it: you say which day it is. With the feature `clock`, `today(None)` is
the day where the program runs, and `today(Some("Asia/Kolkata"))` the one in a time zone. On a server that is the one
to use, since its own day is seldom that of the person who asks.

## Settings

```rust
use date_wrangler::{parse_one, Basis, Config, Date, DateOrder, FiscalCalendar};

let today: Date = "2026-10-08".parse()?;
let config = Config {
    fiscal: FiscalCalendar::us_federal(), // April to March by default
    year_basis: Some(Basis::Fiscal),      // what "2024" and "Q1" are
    date_order: DateOrder::Mdy,
    week_starts_on: 6, // Sunday. Weekdays go from Monday, 0, to Sunday, 6
    ..Config::default()
};
config.check()?;

let start = |text| parse_one(text, today, &config).unwrap().range.start.unwrap().to_string();
assert_eq!(start("Q1 2024"), "2023-10-01");
assert_eq!(start("03/04/2024"), "2024-03-04");
# Ok::<(), date_wrangler::Error>(())
```

## Ranges

```rust
use date_wrangler::{calendars, Basis, FiscalCalendar, Grain, SqlDialect};

let q1 = calendars::quarter_range(2025, 1, &FiscalCalendar::india(), Basis::Fiscal)?;
assert_eq!(q1.days(), Some(91));
assert_eq!(
    q1.sql("order_date", false, &SqlDialect::plain()),
    "order_date >= '2024-04-01' AND order_date < '2024-07-01'"
);
assert_eq!(q1.split(Grain::Month)?.len(), 3);
assert_eq!(q1.previous()?.to_string(), "2024-01-01 .. 2024-03-31 (91 days)");
assert_eq!(q1.year_earlier()?.to_string(), "2023-04-01 .. 2023-06-30 (91 days)");
# Ok::<(), date_wrangler::Error>(())
```

There are also `shift`, `intersection`, `union`, `hull`, `difference`, `overlaps`, `covers`, `clamp`, `business_days` and
`iter_days`. Take the name of a column from your own program and never from a user.

## Why something was not read

```rust
use date_wrangler::{diagnose, Config, Date};

let (found, notes) = diagnose("sales 5000 years ago", "2026-10-08".parse::<Date>()?, &Config::default());
assert!(found.is_empty());
assert_eq!(notes[0].text, "5000 years ago");
println!("{}", notes[0].reason);
# Ok::<(), date_wrangler::Error>(())
```

Each match has a `confidence`. A period without its year has `YEAR_GUESSED`, 0.7, because the year was worked out from today.

## Writing the dates into a text

```rust
use date_wrangler::{as_phrase, substitute, Config, Date, Rewrite};

let (today, config) = ("2026-10-08".parse::<Date>()?, Config::default());
let Ok(text) = substitute("sales of Q4", today, &config, Rewrite::default(), as_phrase);
assert_eq!(text, "sales of October 2026 to December 2026");
let kept = Rewrite { keep_text: true, ..Rewrite::default() };
let Ok(text) = substitute("sales of Q4", today, &config, kept, as_phrase);
assert_eq!(text, "sales of Q4 (October 2026 to December 2026)");
# Ok::<(), date_wrangler::Error>(())
```

A `Formatter` writes ranges in a `Style` of your own.

## Features

None is on by default.

- `clock`: `today`, here and in other time zones.
- `tool`: the module `tool`, which is the library as one tool for AI agents, `resolve_dates`: its definition with the
  JSON Schema, and a function that answers a call. Ranges and matches also go to JSON and back.
- `cli`: both, and the programs `date-wrangler` and `date-wrangler-mcp`, which serves the tool over MCP:

```bash
cargo install date-wrangler --features cli
date-wrangler "revenue for Q1 FY25 vs last month"
```

## Beside the Python library

The names are the same, but `WranglerConfig` is `Config`, and `mod` is `modifier`, since `mod` is a word of Rust. Places in a text
are in bytes, as slices of a `str` are, and in the answer of the tool in characters, unless its `Host` says otherwise.
A list for the diagnostics is not passed: `diagnose` gives both.

## Speed

A phrase takes 0.015 to 0.045 ms. The patterns are set up at the first use of each, so that the first phrase takes about
20 ms. A long text takes time nearly in proportion to its length. `cargo run --release --example speed` measures it.

## Licence

MIT
