//! The composed form of a text, which Unicode calls Normalization Form C.
//!
//! `é` can be written as one character or as `e` and an accent behind it, and most keyboards give the first.

use std::sync::LazyLock;

/// Made by `tools/compose.py` from the Unicode Character Database, whose license is in
/// `crates/mosaic_base/src/decompose/LICENSE-UNICODE`. The tool says how it is written.
static BYTES: &[u8] = include_bytes!("compose.bin");

static TABLES: LazyLock<Tables> = LazyLock::new(Tables::read);

/// The playground loads this with the compiler, so it needs little code: no maps, and nothing that sorts.
struct Tables {
    /// Characters and the one or two others that they stand for, sorted.
    parts: Vec<Parts>,
    /// The way back: places in `parts` plus one, each at the first free place from [`slot`] on.
    slots: Vec<u16>,
    /// The first and the last of some signs with the same class, and that. Sorted.
    classes: Vec<(char, char, u8)>,
}

struct Parts {
    whole: char,
    first: char,
    second: Option<char>,
}

/// Four times as many as there are characters with a way back.
const SLOTS: usize = 4096;

fn slot(first: char, second: char) -> usize {
    let number = u32::from(first).wrapping_mul(31) ^ u32::from(second).wrapping_mul(1009);
    number as usize % SLOTS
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
        let mut tables = Self {
            parts: Vec::new(),
            slots: vec![0; SLOTS],
            classes: Vec::new(),
        };
        let (mut code, mut first) = (0, 0u32);
        for _ in 0..number().unwrap_or(0) {
            let (Some(step), Some(to_first), Some(second)) = (number(), number(), number()) else {
                break;
            };
            code += step / 2;
            first = if to_first % 2 == 0 {
                first + to_first / 2
            } else {
                first - to_first.div_ceil(2)
            };
            let parts = Parts {
                whole: sign(code),
                first: sign(first),
                second: (second > 0).then(|| sign(second + 0x2ff)),
            };
            if let Some(second) = parts.second.filter(|_| step % 2 == 0) {
                let mut at = slot(parts.first, second);
                while tables.slots[at] > 0 {
                    at = (at + 1) % SLOTS;
                }
                tables.slots[at] = tables.parts.len() as u16 + 1;
            }
            tables.parts.push(parts);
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
        if let Ok(i) = self.parts.binary_search_by_key(&c, |p| p.whole) {
            self.take_apart(self.parts[i].first, out);
            if let Some(second) = self.parts[i].second {
                self.take_apart(second, out);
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
            _ => {
                let mut at = slot(first, second);
                loop {
                    let parts = &self.parts[usize::from(self.slots[at]).checked_sub(1)?];
                    if parts.first == first && parts.second == Some(second) {
                        return Some(parts.whole);
                    }
                    at = (at + 1) % SLOTS;
                }
            }
        }
    }
}

/// The letter that `c` is without its accents.
pub(crate) fn without_accents(mut c: char) -> char {
    let parts = &TABLES.parts;
    while let Ok(i) = parts.binary_search_by_key(&c, |p| p.whole) {
        c = parts[i].first;
    }
    c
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
    let mut from = 0;
    while let Some(start) = signs[from..].iter().position(|s| s.0 > 0) {
        let start = from + start;
        let length = signs[start..].iter().position(|s| s.0 == 0);
        from = length.map_or(signs.len(), |length| start + length);
        let run = &mut signs[start..from];
        if !run.is_sorted_by_key(|s| s.0) {
            let old = run.to_vec();
            let sorted = (1..=u8::MAX).flat_map(|class| old.iter().filter(move |s| s.0 == class));
            run.iter_mut()
                .zip(sorted)
                .for_each(|(to, sign)| *to = *sign);
        }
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
        let used = tables.slots.iter().filter(|slot| **slot > 0).count();
        assert_eq!(used, 961);
        // No sign stands for one that isn't in the composed form.
        for c in tables.parts.iter().map(|p| p.whole.to_string()) {
            let once = composed(&c).unwrap_or(c);
            assert_eq!(composed(&once), None, "{once:?}");
        }
    }
}
