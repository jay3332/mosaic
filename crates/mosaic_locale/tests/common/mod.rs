//! What both tests ask for.

use std::io::Write;
use std::process::{Command, Stdio};

use mosaic_locale::{Date, DateStyle, Join, Locale, Time, TimeUnit, Weekday, Width, data};

/// The name of Node: `MOSAIC_NODE`, or the one that is there.
pub fn node_name() -> String {
    std::env::var("MOSAIC_NODE").unwrap_or_else(|_| "node".into())
}

/// Runs a script of this folder and returns what it writes.
pub fn node(node: &str, script: &str, input: &str) -> String {
    let script = [env!("CARGO_MANIFEST_DIR"), "/tests/", script].concat();
    let mut child = Command::new(node)
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

/// All languages, alone and with each region that they have formats for.
pub fn tags() -> Vec<String> {
    let mut tags = Vec::new();
    for language in data::languages() {
        tags.push(language.to_string());
        tags.extend(
            data::regions(language)
                .iter()
                .map(|region| format!("{language}-{region}")),
        );
    }
    tags
}

fn time(text: &str) -> Time {
    let mut parts = text.split(':').map(|part| part.parse().unwrap());
    let mut next = || parts.next().unwrap();
    Time {
        hour: next(),
        minute: next(),
        second: next(),
    }
}

fn index_of(text: &str) -> usize {
    text.parse().unwrap()
}

fn width(name: &str) -> Width {
    match name {
        "long" => Width::Long,
        "short" => Width::Short,
        _ => Width::Narrow,
    }
}

/// The text of this crate for a key such as `money 5.00 EUR`, as `icu.js` and `web.mjs` write them.
pub fn text(locale: &Locale, key: &str) -> String {
    let parts: Vec<&str> = key.split(' ').collect();
    let style = || DateStyle::ALL[parts[1].parse::<usize>().unwrap()];
    let index = || parts[1].parse::<usize>().unwrap();
    let day = |year, month, day| Date { year, month, day };
    match parts[0] {
        "number" => locale.number(parts[1]),
        "percent" => locale.percent(parts[1]),
        "money" => locale.money(parts[1], parts[2]),
        "compact" => locale.compact(parts[1]),
        "form" => locale.form(parts[1]).name().into(),
        "place" => locale.form_of_place(parts[1]).name().into(),
        "date" => locale.date(day(2026, 12, 24), style()),
        "date2" => locale.date(day(2027, 5, 3), style()),
        "day" => locale.dates(day(2026, 12, 24), day(2026, 12, 26), style()),
        "month" => locale.dates(day(2026, 9, 3), day(2026, 11, 14), style()),
        "year" => locale.dates(day(2026, 12, 24), day(2027, 1, 6), style()),
        "time" => locale.time(time(parts[1]), false),
        "seconds" => locale.time(time(parts[1]), true),
        "times" => locale.times(time(parts[1]), time(parts[2])),
        "moment" => locale.moment(day(2026, 12, 24), time("18:5:0"), style()),
        "weekday" => locale
            .weekday(Weekday::ALL[index()], width(parts[2]))
            .into(),
        "name" => locale.month(index() as u8, width(parts[2])).into(),
        "ago" => {
            let unit = match parts[2] {
                "minute" => TimeUnit::Minute,
                "hour" => TimeUnit::Hour,
                "day" => TimeUnit::Day,
                "week" => TimeUnit::Week,
                "month" => TimeUnit::Month,
                _ => TimeUnit::Year,
            };
            locale.ago_in(parts[1].parse().unwrap(), unit, width(parts[3]))
        }
        "now" => locale.ago(0, day(2026, 1, 1), day(2026, 1, 1), width(parts[1])),
        "days" => {
            let then = day(2026, 1, (parts[1].parse::<i8>().unwrap() + 10) as u8);
            locale.days_ago(then, day(2026, 1, 10), width(parts[2]))
        }
        "unit" => locale.unit(parts[1], parts[2], width(parts[3])),
        "list" => {
            let join = if parts[2] == "conjunction" {
                Join::And
            } else {
                Join::Or
            };
            locale.listed(&["A", "B", "C", "D"][..index()], join)
        }
        "duration" => locale.duration(((2 * 24 + 1) * 60 + 5) * 60_000, 3, width(parts[1])),
        "duration2" => locale.duration(72_000, 2, width(parts[1])),
        "week" => {
            let weekend = locale.weekend();
            format!(
                "{} {} {}",
                locale.first_weekday() as u8,
                weekend.0 as u8,
                weekend.1 as u8
            )
        }
        "hours" => if locale.has_24_hours() { "h23" } else { "h12" }.into(),
        "read" => locale
            .read_number(&parts[1..].join(" "))
            .unwrap_or_default(),
        "compact_form" => locale.form_compact(parts[1]).name().into(),
        "length" => locale.duration(
            parts[1].parse().unwrap(),
            index_of(parts[2]),
            width(parts[3]),
        ),
        "since" => {
            let mut then = parts[1].split('-').map(index_of);
            let mut next = || then.next().unwrap();
            let then = day(next() as i32, next() as u8, next() as u8);
            let now = day(2026, 12, 24);
            let seconds = (then.days() - now.days()) * 86_400;
            [
                locale.ago(seconds, then, now, width(parts[2])),
                locale.days_ago(now, then, width(parts[2])),
            ]
            .join(" / ")
        }
        "right" => locale.is_right_to_left().to_string(),
        _ => panic!("{key}"),
    }
}
