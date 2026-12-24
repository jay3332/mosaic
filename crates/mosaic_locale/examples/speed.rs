//! How long the functions take. `cargo run --release --example speed`

use std::hint::black_box;
use std::time::Instant;

use mosaic_locale::data::{self, Use};
use mosaic_locale::{Date, DateStyle, Locale, Time, Width, choose};

fn measure(name: &str, mut run: impl FnMut() -> usize) {
    let mut best = f64::MAX;
    for _ in 0..20 {
        let start = Instant::now();
        let mut sum = 0;
        for _ in 0..1000 {
            sum += run();
        }
        black_box(sum);
        best = best.min(start.elapsed().as_secs_f64());
    }
    println!("{name:<28}{:>8.0} ns", best * 1e6);
}

fn main() {
    let uses = [
        Use::Plural,
        Use::Numbers,
        Use::Money,
        Use::Compact,
        Use::Dates,
        Use::Times,
        Use::Ago,
    ];
    for tag in ["en-GB", "ru", "ar-EG"] {
        println!("{tag}");
        let table = data::pack(tag, &uses).unwrap_or_default();
        measure("read the table", || {
            Locale::new(black_box(&table), tag).tag().len()
        });
        let locale = Locale::new(&table, tag);
        let (day, now) = (
            Date {
                year: 2026,
                month: 12,
                day: 24,
            },
            Date {
                year: 2026,
                month: 12,
                day: 27,
            },
        );
        let time = Time {
            hour: 18,
            minute: 5,
            second: 0,
        };
        measure("form", || locale.form(black_box("23")) as usize);
        measure("number", || locale.number(black_box("1234567.89")).len());
        measure("money", || {
            locale.money(black_box("1234567.89"), "EUR").len()
        });
        measure("compact", || locale.compact(black_box("1234567.89")).len());
        measure("date, long", || {
            locale.date(black_box(day), DateStyle::Long).len()
        });
        measure("time", || locale.time(black_box(time), false).len());
        measure("ago", || {
            locale.ago(black_box(-260_000), day, now, Width::Long).len()
        });
    }
    let languages = ["en", "de", "fr", "pt-BR", "pt-PT", "zh-Hans", "zh-Hant"];
    let rules = data::rules(&languages);
    println!("{} bytes of rules for {languages:?}", rules.len());
    measure("choose", || {
        choose(&rules, &languages, &["zh-HK", "en-GB"]).index
    });
}
