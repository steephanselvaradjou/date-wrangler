//! How long reading takes: `cargo run --release --example speed`.

use std::hint::black_box;
use std::time::{Duration, Instant};

use date_wrangler::{parse, Config, Date};

fn timed(work: impl Fn()) -> Duration {
    let start = Instant::now();
    work();
    start.elapsed()
}

fn main() {
    let (today, config) = (Date::new(2026, 10, 8).unwrap(), Config::default());
    let phrases = [
        "last month",
        "Q1 FY25",
        "since March",
        "15-20 Mar 2024",
        "revenue for Q1 FY25 vs last year",
    ];
    let read = |text: &str| {
        black_box(parse(black_box(text), today, &config));
    };
    for phrase in phrases {
        println!("first time, {phrase:?}: {:.1?}", timed(|| read(phrase)));
    }
    let best = |work: &dyn Fn()| (0..20).map(|_| timed(work)).min().unwrap_or_default();
    for phrase in phrases {
        println!("{phrase:?}: {:.1?}", best(&|| (0..100).for_each(|_| read(phrase))) / 100);
    }
    let prose =
        "The committee met and the results in March 2024 were as good as they had hoped for. ";
    for size in [10, 100, 1000] {
        let text = prose.repeat(size * 1000 / prose.len());
        println!("{size} kB of prose: {:.1?}", best(&|| read(&text)));
    }
}
