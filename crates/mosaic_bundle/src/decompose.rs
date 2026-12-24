//! Letters with accents as a letter and its accents, which disk images want in names, and with which a name becomes one for a command.

use std::collections::BTreeMap;

/// Made by `tools/decompose.py` from the Unicode Character Database, whose license is in `LICENSE-UNICODE`.
const TABLE: &str = include_str!("decompose.txt");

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

pub(crate) fn decompose(text: &str) -> String {
    if text.is_ascii() {
        return text.to_owned();
    }
    let lines = TABLE.lines().filter_map(|l| l.split_once(' '));
    let table = lines.filter_map(|(c, parts)| Some((number(c)?, parts)));
    let table = table.collect();
    let mut out = String::new();
    text.chars().for_each(|c| push(c, &table, &mut out));
    out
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
    }
}
