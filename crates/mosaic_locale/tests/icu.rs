//! Compares every text with ICU, which Node has inside, for all languages and regions. It needs a Node whose ICU is made from the
//! same CLDR as the tables, which `MOSAIC_NODE` can name, and does nothing without one.

mod common;
#[path = "../../../ci/left_out.rs"]
mod left_out;

use left_out::left_out;
use std::collections::BTreeMap;
use std::process::Command;

use mosaic_locale::{Locale, data};

/// The ICU that is made from the same CLDR as the tables, 48.2.
const ICU: &str = "78.3";

/// Differences with a reason. All others are mistakes.
fn is_known(tag: &str, key: &str, own: &str, theirs: &str) -> bool {
    // Node writes a normal space where CLDR has a narrow one, but only in single dates and times.
    let own = own.replace('\u{202f}', " ");
    let theirs = theirs.replace('\u{202f}', " ");
    if own == theirs {
        return true;
    }
    let mut parts = key.split(' ');
    let (kind, style) = (parts.next().unwrap(), parts.next().unwrap_or(""));
    let language = tag.split('-').next().unwrap();
    let range = matches!(kind, "day" | "month" | "year");
    // Days and months have as many digits as in a single date of the same style.
    if range && without_zeros(&own) == without_zeros(&theirs) {
        return true;
    }
    match kind {
        // CLDR has no rules for these, and Node takes those of English. In Africa, Portuguese has the rules of Portugal, and
        // Node takes those of Brazil.
        "form" | "place" => {
            ["ba", "mi", "qu", "shn", "tg", "tt"].contains(&language) || tag.starts_with("pt-")
        }
        // English in Europe: CLDR writes euros as €5 and other currencies as its numbers, 5,00 US$. Node takes the marks of the
        // United States for both. In Cape Verde, only escudos are written as 5$00, and not euros.
        "money" => language == "en" || tag == "pt-CV",
        // One of 118 languages says "1" and "2" with another word, and Node asks about 999,999 before it rounds.
        "compact" => language == "blo",
        // Names, and not the numbers that Node has for them, or the form that stands in a date.
        "name" => ["bg", "el", "lt", "zh"].contains(&language),
        // CLDR has a comma for Mali and not for its neighbors, and Node has none for any of them.
        "moment" => tag == "fr-ML",
        // Node repeats the year of months, because it looks for names in the other case, while CLDR has a pattern without that.
        "month" | "year" if matches!(style, "8" | "9") => {
            let languages = "be bs ca cs dsb el fi gd hr hsb hy lt mn pl rm ru sk sl uk";
            languages.split(' ').any(|own| own == language)
        }
        // Finnish days in their right case, whole names of days in Russian, years where they are needed in Persian and
        // Portuguese, days as in single dates in Korean, another width of space in Thai, and Mongolian months as numbers and
        // not as Roman ones.
        _ if range => {
            ["ca", "fa", "fi", "ko", "mn", "pt", "ru", "th"].contains(&language)
                || ["en-AU", "en-GB"].contains(&tag)
        }
        _ => false,
    }
}

/// `03.09.2026` as `3.9.2026`.
fn without_zeros(text: &str) -> String {
    let mut out = String::new();
    let mut before = ' ';
    for c in text.chars() {
        if !(matches!(c, '0' | '٠' | '०' | '০') && !before.is_numeric()) {
            out.push(c);
        }
        before = c;
    }
    out
}

#[test]
fn texts_are_those_of_icu() {
    let node = common::node_name();
    let version = Command::new(&node)
        .args(["-p", "process.versions.icu"])
        .output();
    let version = version
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .unwrap_or_default();
    if !version.starts_with(ICU) {
        left_out(format_args!(
            "this needs a Node with ICU {ICU}, and there is {version:?}"
        ));
        return;
    }
    let output = common::node(&node, "icu.js", &(common::tags().join("\n") + "\n"));
    let mut locale = Locale::new("", "en");
    let (mut total, mut known) = (0, 0);
    let mut different: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for line in output.lines() {
        if let Some(tag) = line.strip_prefix('=') {
            locale = Locale::new(data::table(tag).unwrap(), tag);
            continue;
        }
        let (key, theirs) = line.split_once('\t').unwrap();
        total += 1;
        let own = common::text(&locale, key);
        if own != theirs && is_known(locale.tag(), key, &own, theirs) {
            known += 1;
        } else if own != theirs {
            let kind = key.split(' ').next().unwrap();
            different
                .entry(kind)
                .or_default()
                .push(format!("{}\t{key}\t{own}\t{theirs}", locale.tag()));
        }
    }
    let count: usize = different.values().map(Vec::len).sum();
    if let Ok(path) = std::env::var("MOSAIC_LOCALE_DIFFERENCES") {
        std::fs::write(
            path,
            different
                .values()
                .flatten()
                .cloned()
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
    }
    let kinds: Vec<_> = different
        .iter()
        .map(|(kind, list)| format!("{kind}: {}", list.len()))
        .collect();
    println!("{total} texts, of which {known} differ with a reason");
    assert_eq!(count, 0, "of {total} texts differ: {}", kinds.join(", "));
}
