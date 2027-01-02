//! A question about sales, as conditions in SQL: one for each period, with its months and the same
//! period a year earlier.
//!
//! `cargo run --example report -- "sales in Q1 FY25 and last month"`

use date_wrangler::{diagnose, format_range, Config, Date, Grain, SqlDialect};

fn main() -> Result<(), date_wrangler::Error> {
    let asked = std::env::args().nth(1).unwrap_or("sales in Q1 FY25 and last month".into());
    let today: Date = "2026-10-08".parse()?; // or `date_wrangler::today`, with the feature `clock`
    let sql = SqlDialect::postgres();

    let (found, notes) = diagnose(&asked, today, &Config::default());
    for date in &found {
        let range = date.range;
        println!("{}: {}", date.text, format_range(&range));
        println!("  WHERE {}", range.sql("order_date", false, &sql));
        if !range.is_bounded() {
            continue; // "since March" has no months to count, and no year before it
        }
        println!("  a year earlier: {}", format_range(&range.year_earlier()?));
        for month in range.split(Grain::Month)? {
            println!("  {}: {} days", format_range(&month), month.days().unwrap_or(0));
        }
    }
    for note in &notes {
        println!("not read: {:?}, {}", note.text, note.reason);
    }
    Ok(())
}
