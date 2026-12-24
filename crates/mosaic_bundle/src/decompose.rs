//! Letters with accents as a letter and its accents, which disk images want in names, and with which a name becomes one for a command.

use std::collections::BTreeMap;
use std::sync::LazyLock;

/// Made by `tools/decompose.py` from the Unicode Character Database, whose license is in `LICENSE-UNICODE`.
static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let lines = include_str!("decompose.txt").lines();
    let lines = lines.filter_map(|l| l.split_once(' '));
    let parts = lines.filter_map(|(c, parts)| Some((number(c)?, parts)));
    parts.collect()
});

/// The first and the last of some signs with the same class. Made like the other one, sorted.
static CLASSES: LazyLock<Vec<(char, char, u8)>> = LazyLock::new(|| {
    let line = |line: &str| {
        let mut parts = line.split(' ');
        let (first, last) = (number(parts.next()?)?, number(parts.next()?)?);
        Some((first, last, parts.next()?.parse().ok()?))
    };
    include_str!("classes.txt")
        .lines()
        .filter_map(line)
        .collect()
});

type Table = BTreeMap<char, &'static str>;

fn number(text: &str) -> Option<char> {
    u32::from_str_radix(text, 16).ok().and_then(char::from_u32)
}

fn push(c: char, table: &Table, out: &mut String) {
    if let Some(parts) = table.get(&c) {
        let parts = parts.split(' ').filter_map(number);
        parts.for_each(|c| push(c, table, out));
    } else if ('가'..='힣').contains(&c) {
        // Korean syllables consist of two or three letters, by a rule.
        let i = u32::from(c) - 0xac00;
        let last = (!i.is_multiple_of(28)).then_some(0x11a7 + i % 28);
        let letters = [0x1100 + i / 588, 0x1161 + i % 588 / 28];
        out.extend(letters.into_iter().chain(last).filter_map(char::from_u32));
    } else {
        out.push(c);
    }
}

/// Where a sign is in the order of those that follow a letter. 0 for all that don't.
fn class(c: char) -> u8 {
    let after = CLASSES.partition_point(|(first, ..)| *first <= c);
    let before = CLASSES[..after].last();
    before.filter(|(_, last, _)| c <= *last).map_or(0, |r| r.2)
}

pub(crate) fn decompose(text: &str) -> String {
    if text.is_ascii() {
        return text.to_owned();
    }
    let mut out = String::new();
    text.chars().for_each(|c| push(c, &TABLE, &mut out));
    // However somebody has typed the signs of a letter, there is one order.
    let mut signs: Vec<(u8, char)> = out.chars().map(|c| (class(c), c)).collect();
    for signs in signs.chunk_by_mut(|a, b| a.0 > 0 && b.0 > 0) {
        signs.sort_by_key(|s| s.0);
    }
    signs.into_iter().map(|s| s.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_are_signs_of_their_own() {
        assert_eq!(decompose("Café"), "Cafe\u{301}");
        assert_eq!(decompose("ế"), "e\u{302}\u{301}");
        let korean = "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}";
        assert_eq!(decompose("한글"), korean);
        assert_eq!(decompose("予定"), "予定");
        assert_eq!(decompose("\u{fb2c}"), "\u{5e9}\u{5bc}\u{5c1}");
    }

    #[test]
    fn accents_have_one_order() {
        for text in ["\u{1ec7}", "\u{ea}\u{323}", "e\u{302}\u{323}"] {
            assert_eq!(decompose(text), "e\u{323}\u{302}");
        }
        // Apple's table is that of Unicode 3.2, which doesn't know the first sign.
        assert_eq!(decompose("o\u{358}\u{301}"), "o\u{358}\u{301}");
    }
}
