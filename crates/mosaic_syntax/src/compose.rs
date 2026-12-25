//! The composed form of a text, which Unicode calls Normalization Form C.
//!
//! `é` can be written as one character or as `e` and an accent behind it, and most keyboards give the first.

use std::collections::HashMap;
use std::sync::LazyLock;

/// Made by `tools/compose.py` from the Unicode Character Database, whose license is in
/// `crates/mosaic_base/src/decompose/LICENSE-UNICODE`. The tool says how it is written.
static BYTES: &[u8] = include_bytes!("compose.bin");

static TABLES: LazyLock<Tables> = LazyLock::new(Tables::read);

struct Tables {
    /// Characters and the one or two others that they stand for.
    parts: HashMap<char, (char, Option<char>)>,
    /// The way back, for those that have one.
    whole: HashMap<(char, char), char>,
    /// The first and the last of some signs with the same class, and that. Sorted.
    classes: Vec<(char, char, u8)>,
}

impl Tables {
    fn read() -> Self {
        let mut bytes = BYTES.iter();
        let mut number = || {
            let (mut n, mut shift) = (0, 0);
            loop {
                let byte = u32::from(*bytes.next()?);
                n |= (byte & 127) << shift;
                shift += 7;
                if byte < 128 {
                    return Some(n);
                }
            }
        };
        let sign = |n: u32| char::from_u32(n).unwrap_or_default();
        let count = number().unwrap_or(0);
        let mut tables = Self {
            parts: HashMap::with_capacity(count as usize),
            whole: HashMap::with_capacity(count as usize / 2),
            classes: Vec::new(),
        };
        let (mut code, mut first) = (0, 0u32);
        for _ in 0..count {
            let (Some(step), Some(to_first), Some(second)) = (number(), number(), number()) else {
                break;
            };
            code += step / 2;
            first = if to_first % 2 == 0 {
                first + to_first / 2
            } else {
                first - to_first.div_ceil(2)
            };
            let second = (second > 0).then(|| sign(second + 0x2ff));
            tables.parts.insert(sign(code), (sign(first), second));
            if let Some(second) = second.filter(|_| step % 2 == 0) {
                tables.whole.insert((sign(first), second), sign(code));
            }
        }
        let mut end = 0;
        while let (Some(gap), Some(more), Some(class)) = (number(), number(), number()) {
            let start = end + gap;
            end = start + more;
            let class = u8::try_from(class).unwrap_or(0);
            tables.classes.push((sign(start), sign(end), class));
        }
        tables
    }

    /// Where a sign is in the order of those that follow a letter. 0 for all that don't.
    fn class(&self, c: char) -> u8 {
        let after = self.classes.partition_point(|(first, ..)| *first <= c);
        let before = self.classes[..after].last();
        before.filter(|(_, last, _)| c <= *last).map_or(0, |r| r.2)
    }

    fn take_apart(&self, c: char, out: &mut Vec<(u8, char)>) {
        if let Some((first, second)) = self.parts.get(&c) {
            self.take_apart(*first, out);
            if let Some(second) = second {
                self.take_apart(*second, out);
            }
        } else if ('가'..='힣').contains(&c) {
            // Korean syllables consist of two or three letters, by a rule.
            let i = u32::from(c) - 0xac00;
            let last = (i % 28 > 0).then_some(0x11a7 + i % 28);
            let letters = [0x1100 + i / 588, 0x1161 + i % 588 / 28];
            let letters = letters.into_iter().chain(last);
            out.extend(letters.filter_map(char::from_u32).map(|c| (0, c)));
        } else {
            out.push((self.class(c), c));
        }
    }

    /// The one character that means the same as these two.
    fn join(&self, first: char, second: char) -> Option<char> {
        let (a, b) = (u32::from(first), u32::from(second));
        match (a, b) {
            (0x1100..0x1113, 0x1161..0x1176) => {
                char::from_u32(0xac00 + (a - 0x1100) * 588 + (b - 0x1161) * 28)
            }
            (0xac00..0xd7a4, 0x11a8..0x11c3) if (a - 0xac00).is_multiple_of(28) => {
                char::from_u32(a + b - 0x11a7)
            }
            _ => self.whole.get(&(first, second)).copied(),
        }
    }
}

/// The composed form of `text`, if that is another text.
pub(crate) fn composed(text: &str) -> Option<String> {
    // The first sign that stands behind a letter. All before it are in the composed form already.
    if text.chars().all(|c| c < '\u{300}') {
        return None;
    }
    let tables = &*TABLES;
    let mut signs = Vec::with_capacity(text.len());
    text.chars().for_each(|c| tables.take_apart(c, &mut signs));
    // However somebody has typed the signs of a letter, there is one order.
    for signs in signs.chunk_by_mut(|a, b| a.0 > 0 && b.0 > 0) {
        signs.sort_by_key(|s| s.0);
    }
    let mut out: Vec<char> = Vec::with_capacity(signs.len());
    // Where the last letter is, and the class of what was put behind it last.
    let (mut letter, mut before) = (None, 0);
    for (class, c) in signs {
        // A sign doesn't get past another one of its class, nor a letter past a sign.
        let touches = letter.is_some_and(|i| i + 1 == out.len());
        if let Some(i) = letter
            && (touches || before < class)
            && let Some(whole) = tables.join(out[i], c)
        {
            out[i] = whole;
            continue;
        }
        if class == 0 {
            letter = Some(out.len());
        }
        before = class;
        out.push(c);
    }
    let out: String = out.into_iter().collect();
    (out != text).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_form_for_each_letter() {
        for (text, better) in [
            ("cafe\u{301}", "café"),
            ("e\u{302}\u{323}", "\u{1ec7}"),
            ("ê\u{323}", "\u{1ec7}"),
            ("\u{212b}", "Å"),
            ("\u{1112}\u{1161}\u{11ab}", "한"),
            ("하\u{11ab}", "한"),
            ("\u{f900}", "\u{8c48}"),
            // These are never one character.
            ("\u{958}", "\u{915}\u{93c}"),
            ("\u{fb2c}", "\u{5e9}\u{5bc}\u{5c1}"),
            // The class of the first sign lets the second one past it.
            ("a\u{315}\u{300}", "à\u{315}"),
        ] {
            assert_eq!(composed(text).as_deref(), Some(better), "{text:?}");
            assert_eq!(composed(better), None, "{better:?}");
        }
        for text in ["e", "é", "名前", "\u{301}e", "ա", "한글"] {
            assert_eq!(composed(text), None, "{text:?}");
        }
    }

    #[test]
    fn all_of_the_table_is_read() {
        let tables = &*TABLES;
        assert_eq!(tables.parts.len(), 2081);
        assert_eq!(tables.classes.len(), 422);
        // No sign stands for one that isn't in the composed form.
        for c in tables.parts.keys().map(char::to_string) {
            let once = composed(&c).unwrap_or(c);
            assert_eq!(composed(&once), None, "{once:?}");
        }
    }
}
