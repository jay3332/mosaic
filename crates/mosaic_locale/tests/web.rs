//! Compares the functions for browsers with those of this crate, for all languages and regions.

mod common;
#[path = "../../../ci/left_out.rs"]
mod left_out;

use left_out::left_out;
use std::process::Command;

use mosaic_locale::data::{self, Use};
use mosaic_locale::{DateStyle, Languages, Locale, decimal};

/// Every function of the standard library that needs languages.
const ALL: &[&str] = &[
    "ago_text",
    "compact_text",
    "date_text",
    "dates_text",
    "days_ago_text",
    "duration_text",
    "list_text",
    "locale_first_weekday",
    "locale_has_24_hours",
    "locale_is_weekend",
    "locale_name",
    "locale_right_to_left",
    "locale_tag",
    "moment_text",
    "money_digits",
    "money_text",
    "month_text",
    "number_text",
    "percent_text",
    "read_number",
    "time_text",
    "times_text",
    "unit_text",
    "weekday_text",
];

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
        "1.234,5",
        "1,234.5",
        "1 234",
        "12.5",
        "12,5",
        "1.234",
        "-3",
        "١٢",
        "1,23,456",
        "1.23.456",
        "x",
        "",
        "5'000",
        "12.345,60",
        "12,345.60",
        "1.234.567",
        "1,234,567",
        "1.234.567,89",
        "1.2,3.4",
        "24.12.2026",
        "1.5,000",
        "1,5.000",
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
        left_out("there is no Node");
        return;
    }
    // Rules and lines about regions, for a program that calls everything.
    let program = |tag: &str| {
        let own = tag.split("-u-").next().unwrap();
        let packed = data::packed(&[own], ALL, &[]);
        [&packed.rules, &packed.regions, "\u{1}", own].concat()
    };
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
    let programs = tags.iter().zip(&tables);
    let programs = programs.map(|(tag, table)| [tag, "\u{1}", &program(tag), "\n", table].concat());
    let mut input = vec!["texts".to_string(), keys.join("\t")];
    input.extend(programs);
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

/// Which language somebody gets, what languages are called, and the functions as the standard library calls them, also with days and
/// times that don't exist.
#[test]
fn browsers_choose_the_same_languages() {
    let node = common::node_name();
    if Command::new(&node).arg("--version").output().is_err() {
        left_out("there is no Node");
        return;
    }
    let all: Vec<&str> = data::languages().collect();
    let programs: &[&[&str]] = &[
        &["en"],
        &["de", "en"],
        &["en-GB", "en", "pt-BR", "pt-PT", "es-419", "es"],
        &["pt-PT"],
        &["zh-Hant", "zh-Hans", "sr-Latn", "sr", "ar"],
        &["tlh"],
        &all,
    ];
    let mut wanted: Vec<String> = common::tags();
    for tag in [
        "",
        "C",
        "POSIX",
        "de_DE.UTF-8@euro",
        "zh_TW",
        "zh-hant-hk",
        "yue-HK",
        "zh-yue-HK",
        "sh",
        "sr-ME",
        "iw-IL",
        "gsw-CH",
        "nb",
        "no-NO",
        "tl",
        "de-CH-1996",
        "sl-rozaj-IT",
        "en-u-hc-h23",
        "en-US-u-fw-mon-hc-h23",
        "DE-u-fw-sun-rg-atzzzz",
        "pt-PT-u-rg-frzzzz",
        "es-419",
        "es-XX",
        "fr-JP",
        "x-klingon",
        "de-é",
    ] {
        wanted.push(tag.into());
    }

    let mut input = vec!["programs".to_string()];
    let mut expected = Vec::new();
    for (i, tags) in programs.iter().enumerate() {
        let packed = data::packed(tags, ALL, &["km", "c"]);
        let tables: Vec<_> = (packed.tables.iter())
            .map(|(tag, table)| (tag.clone().into(), &*table.clone().leak()))
            .collect();
        let languages = Languages::new(packed.rules.clone(), tables);
        let mut calls = Vec::new();
        macro_rules! ask {
            ($name:literal, $tag:expr, [$($arg:expr),*], $answer:expr) => {{
                let args: &[String] = &[$(format!("{:?}", $arg)),*];
                let args: String = args.iter().map(|arg| [",", arg].concat()).collect();
                calls.push(format!("[{:?},{:?}{args}]", $name, $tag));
                expected.push((format!("{:?} {}", tags, calls.last().unwrap()), $answer.to_string()));
            }};
        }
        for tag in &wanted {
            ask!("localeTag", tag, [], languages.locale_tag(tag));
            ask!("localeName", tag, [], languages.locale_name(tag));
        }
        let some = [
            "en",
            "de-AT",
            "ar-EG",
            "pt-FR",
            "zh-TW",
            "hi",
            "en-u-hc-h23",
        ];
        for tag in some.iter().take(if i > 3 { 7 } else { 3 }) {
            for (y, m, d) in [
                (2026, 12, 24),
                (2026, 2, 31),
                (2026, 13, 40),
                (2026, 0, -5),
                (-44, 3, 15),
                (99999, 1, 1),
            ] {
                for style in 0..11 {
                    ask!(
                        "dateText",
                        tag,
                        [y, m, d, style],
                        languages.date_text(y, m, d, style, tag)
                    );
                }
                ask!(
                    "datesText",
                    tag,
                    [y, m, d, 2026, 12, 40, 1],
                    languages.dates_text(y, m, d, 2026, 12, 40, 1, tag)
                );
                ask!(
                    "momentText",
                    tag,
                    [y, m, d, 25, 61, 0],
                    languages.moment_text(y, m, d, 25, 61, 0, tag)
                );
                for seconds in [0.0, -0.5, 59.9, -7200.9, 1e300, f64::MIN, -4e6] {
                    ask!(
                        "agoText",
                        tag,
                        [seconds, y, m, d, 2026, 12, 24, 0],
                        languages.ago_text(seconds, y, m, d, 2026, 12, 24, 0, tag)
                    );
                }
                ask!(
                    "daysAgoText",
                    tag,
                    [y, m, d, 2026, 12, 24, 1],
                    languages.days_ago_text(y, m, d, 2026, 12, 24, 1, tag)
                );
            }
            for ms in [
                0.0,
                0.4,
                0.5,
                -0.4,
                -1.5,
                999.5,
                9950.0,
                5.4e6,
                -3.6e6,
                1e18,
                f64::MAX,
            ] {
                for units in [-1, 0, 1, 2, 9] {
                    ask!(
                        "durationText",
                        tag,
                        [ms, units, 1],
                        languages.duration_text(ms, units, 1, tag)
                    );
                }
            }
            for (hour, minute) in [(0, 0), (12, 5), (24, 60), (-1, -1), (18, 30)] {
                ask!(
                    "timeText",
                    tag,
                    [hour, minute, 61, true],
                    languages.time_text(hour, minute, 61, true, tag)
                );
                ask!(
                    "timesText",
                    tag,
                    [9, 0, hour, minute],
                    languages.times_text(9, 0, hour, minute, tag)
                );
            }
            for month in [-1, 0, 1, 12, 13] {
                ask!(
                    "monthText",
                    tag,
                    [month, 2],
                    languages.month_text(month, 2, tag)
                );
            }
            ask!(
                "listText",
                tag,
                [["A", "I \"b\"", "iglesia"], true],
                languages.list_text(&["A", "I \"b\"", "iglesia"], true, tag)
            );
            ask!(
                "unitText",
                tag,
                ["3", "c", 0],
                languages.unit_text("3", "c", 0, tag)
            );
            ask!(
                "unitText",
                tag,
                ["3", "none", 0],
                languages.unit_text("3", "none", 0, tag)
            );
        }
        for currency in ["EUR", "JPY", "KWD", "XYZ", ""] {
            ask!("moneyDigits", currency, [], Locale::money_digits(currency));
        }
        for value in [
            0.0,
            -0.0004,
            2.5,
            1.0005,
            1e21,
            -1.5e300,
            1e-7,
            0.1 + 0.2,
            1234.5678,
        ] {
            for digits in [-1, 0, 3, 200] {
                ask!("decimal", "", [value, digits], decimal(value, digits));
            }
        }
        let tables: String = (packed.tables.iter())
            .map(|(tag, table)| ["\u{1}", tag, "\n", table].concat())
            .collect();
        input.push(
            [
                &calls.join("\t"),
                "\u{1}",
                &packed.rules,
                &packed.regions,
                &tables,
            ]
            .concat(),
        );
    }
    let output = common::node(&node, "web.mjs", &input.join("\0"));
    let mut lines = output.lines();
    for (call, answer) in &expected {
        assert_eq!(lines.next().unwrap(), answer, "{call}");
    }
    assert_eq!(lines.next(), None);
    println!("{} answers are the same", expected.len());
}
