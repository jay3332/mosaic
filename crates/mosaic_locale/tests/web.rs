//! Compares the functions for browsers with those of this crate, for all languages and regions.

mod common;

use std::process::Command;

use mosaic_locale::data::{self, Use};
use mosaic_locale::{DateStyle, Locale};

/// What both are asked, for each language and region.
fn keys() -> Vec<String> {
    let mut keys = Vec::new();
    let mut add = |text: String| keys.push(text);
    // Numbers of all lengths, with fractions of all lengths, always the same ones.
    let mut state = 7u64;
    for i in 0..60 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let digits = format!("{:018}", state >> 8);
        let (whole, fraction) = digits[..18].split_at(i % 15 + 1);
        let sign = if i % 7 == 3 { "-" } else { "" };
        let whole = whole.trim_start_matches('0');
        let whole = if whole.is_empty() { "0" } else { whole };
        let number = match i % 4 {
            0 => [sign, whole].concat(),
            n => [sign, whole, ".", &fraction[..n]].concat(),
        };
        for kind in ["number", "percent", "compact", "compact_form", "form"] {
            add([kind, " ", &number].concat());
        }
        let currency = ["EUR", "USD", "CHF", "CVE", "INR", "JPY", "XAF"][i % 7];
        add(format!("money {number} {currency}"));
        add(format!(
            "unit {number} {} {}",
            ["km", "mi", "c", "gb"][i % 4],
            ["long", "short"][i % 2]
        ));
        add(format!(
            "length {} {} {}",
            state >> (20 + i % 40),
            i % 4 + 1,
            ["long", "short", "narrow"][i % 3]
        ));
    }
    for number in [
        "0", "-0.5", "0.049", "0.05", "999", "999.5", "9999.5", "99999", "999499", "999500",
        "1000000", "Infinity", "NaN",
    ] {
        for kind in ["number", "percent", "compact", "compact_form", "form"] {
            add([kind, " ", number].concat());
        }
    }
    for n in 0..125 {
        add(format!("form {n}"));
        add(format!("place {n}"));
    }
    for text in [
        "1.234,5", "1,234.5", "1 234", "12.5", "12,5", "1.234", "-3", "١٢", "1,23,456", "1.23.456",
        "x", "", "5'000",
    ] {
        add(["read ", text].concat());
    }
    for style in 0..DateStyle::ALL.len() {
        for kind in ["date", "date2", "day", "month", "year", "moment"] {
            add(format!("{kind} {style}"));
        }
    }
    for time in ["0:5:9", "5:59:0", "12:0:0", "13:30:0", "19:0:7", "23:59:59"] {
        add(["time ", time].concat());
        add(["seconds ", time].concat());
        add(["times 9:0:0 ", time].concat());
        add(["times 12:15:0 ", time].concat());
    }
    for width in ["long", "short", "narrow"] {
        for i in 0..7 {
            add(format!("weekday {i} {width}"));
        }
        for i in 1..13 {
            add(format!("name {i} {width}"));
        }
        add(["now ", width].concat());
        for amount in [-21, -5, -2, -1, 1, 2, 3, 1000] {
            for unit in ["minute", "hour", "day", "week", "month", "year"] {
                add(format!("ago {amount} {unit} {width}"));
            }
        }
        for day in [
            "2026-12-24",
            "2026-12-23",
            "2026-12-22",
            "2026-12-20",
            "2026-12-10",
            "2026-11-24",
            "2026-11-25",
            "2025-12-25",
            "2024-2-29",
        ] {
            add(format!("since {day} {width}"));
        }
        for length in [
            0,
            7,
            1500,
            9949,
            9950,
            59_999,
            3_599_600,
            7_503_000,
            -86_399_600,
        ] {
            add(format!("length {length} 1 {width}"));
            add(format!("length {length} 2 {width}"));
        }
    }
    for n in 1..5 {
        add(format!("list {n} conjunction"));
        add(format!("list {n} disjunction"));
    }
    keys.extend(["week", "hours", "right"].map(String::from));
    keys
}

#[test]
fn browsers_get_the_same_texts() {
    let node = common::node_name();
    if Command::new(&node).arg("--version").output().is_err() {
        eprintln!("skipped: there is no Node");
        return;
    }
    let uses = [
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
        Use::Unit("mi"),
        Use::Unit("c"),
        Use::Unit("gb"),
    ];
    let mut tags = common::tags();
    tags.extend(
        [
            "en-JP",
            "en-KR",
            "de-US",
            "en-US-u-fw-mon-hc-h23",
            "pt-PT-u-rg-brzzzz",
            "ar-EG-u-hc-h23",
        ]
        .map(String::from),
    );
    let keys = keys();
    // The tables that a program has, separated as their lines can't be.
    let tables: Vec<String> = tags
        .iter()
        .map(|tag| data::pack(tag, &uses).unwrap())
        .collect();
    let input = [
        keys.join("\t"),
        tags.iter()
            .zip(&tables)
            .map(|(tag, table)| [tag, "\n", table].concat())
            .collect::<Vec<_>>()
            .join("\0"),
    ];
    let output = common::node(&node, "web.mjs", &input.join("\0"));
    let mut lines = output.lines();
    for (tag, table) in tags.iter().zip(&tables) {
        let locale = Locale::new(table, tag);
        for key in &keys {
            assert_eq!(
                lines.next().unwrap(),
                common::text(&locale, key),
                "{tag}: {key}"
            );
        }
    }
    assert_eq!(lines.next(), None);
    println!("{} texts are the same", keys.len() * tags.len());
}
