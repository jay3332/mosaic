//! Writes the tables of a language as a program gets them, or their sizes. `cargo run --example pack -- de`

use mosaic_locale::data::{self, Use};

const ALL: [Use; 15] = [
    Use::Plural,
    Use::Places,
    Use::Numbers,
    Use::Money,
    Use::Compact,
    Use::Dates,
    Use::DateRanges,
    Use::Times,
    Use::TimeRanges,
    Use::Weeks,
    Use::Ago,
    Use::Durations,
    Use::Lists,
    Use::Unit("km"),
    Use::Unit("kg"),
];

fn main() {
    if let Some(tag) = std::env::args().nth(1) {
        print!("{}", data::pack(&tag, &ALL).unwrap_or_default());
        return;
    }
    for language in data::languages() {
        let size = |uses: &[Use]| data::pack(language, uses).map_or(0, |table| table.len());
        let some = size(&[Use::Plural, Use::Numbers, Use::Dates, Use::Times]);
        println!(
            "{language}\t{}\t{some}\t{}",
            size(&ALL),
            size(&[Use::Plural])
        );
    }
}
