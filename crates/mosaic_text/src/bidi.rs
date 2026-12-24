//! Text that mixes directions. UAX 9.
//!
//! The rules for embedding levels come from the `unicode-bidi` crate, fed with our own character classes. What
//! depends on where lines break (rules L1 and L2) is done when lines are made.

use crate::{paragraph::Char, style::Direction, unicode::bc};

/// Finds the level of the paragraph, and of every character if they aren't all the same. Even levels read from the
/// left, odd ones from the right.
pub(crate) fn levels(chars: &[Char], direction: Direction, out: &mut Vec<u8>) -> u8 {
    out.clear();
    if !cfg!(feature = "shaping") {
        return 0;
    }
    let base = match direction {
        Direction::LeftToRight => 0,
        Direction::RightToLeft => 1,
        Direction::Auto => first_strong(chars).unwrap_or(0),
        Direction::AutoElseRight => first_strong(chars).unwrap_or(1),
    };
    // Most text has nothing that could go the other way.
    if base == 1
        || chars
            .iter()
            .any(|c| !c.is_ascii() && turns(c.props().bidi()))
    {
        resolve(chars, base, out);
    }
    base
}

/// True for characters that are read from the right, or that change direction.
const fn turns(class: u8) -> bool {
    use bc::*;
    matches!(
        class,
        R | AL | AN | RLE | LRE | RLO | LRO | PDF | RLI | LRI | FSI | PDI
    )
}

/// The direction of the first letter outside of isolates. Rules P2 and P3.
fn first_strong(chars: &[Char]) -> Option<u8> {
    use bc::*;
    let mut depth = 0u32;
    for c in chars {
        match c.props().bidi() {
            LRI | RLI | FSI => depth += 1,
            PDI => depth = depth.saturating_sub(1),
            L if depth == 0 => return Some(0),
            R | AL if depth == 0 => return Some(1),
            _ => {}
        }
    }
    None
}

#[cfg(not(feature = "shaping"))]
fn resolve(_: &[Char], _: u8, _: &mut Vec<u8>) {}

#[cfg(feature = "shaping")]
fn resolve(chars: &[Char], base: u8, out: &mut Vec<u8>) {
    use unicode_bidi::{BidiInfo, Level};
    let text: String = chars.iter().map(|c| c.get()).collect();
    let base = if base == 0 {
        Level::ltr()
    } else {
        Level::rtl()
    };
    let info = BidiInfo::new_with_data_source(&Classes, &text, Some(base));
    // Levels are per byte.
    out.extend(text.char_indices().map(|(at, _)| info.levels[at].number()));

    // Tabs belong to the paragraph, and so do spaces before them and at the end. The same holds at the end of lines
    // that are broken; that comes later.
    let mut trailing = true;
    for (c, level) in chars.iter().zip(out.iter_mut()).rev() {
        match c.props().bidi() {
            bc::S | bc::B => {
                trailing = true;
                *level = base.number();
            }
            class if trailing && is_neutral_space(class) => *level = base.number(),
            _ => trailing = false,
        }
    }
}

/// Where the spaces at the end of a line start. They belong to the paragraph, not to the text before them. Rule L1.
pub(crate) fn trailing(chars: &[Char], from: u32, to: u32) -> u32 {
    let mut start = to;
    for at in (from..to).rev() {
        let c = chars[at as usize];
        let class = c.props().bidi();
        if !is_neutral_space(class) && class != bc::S && class != bc::B {
            break;
        }
        // Characters aren't torn apart.
        if c.starts_cluster() {
            start = at;
        }
    }
    start
}

/// Spaces, and the invisible characters that rule L1 treats like them.
const fn is_neutral_space(class: u8) -> bool {
    use bc::*;
    matches!(
        class,
        WS | FSI | LRI | RLI | PDI | LRE | RLE | LRO | RLO | PDF | BN
    )
}

/// Our character classes, in the shape the crate wants.
#[cfg(feature = "shaping")]
struct Classes;

#[cfg(feature = "shaping")]
impl unicode_bidi::BidiDataSource for Classes {
    fn bidi_class(&self, c: char) -> unicode_bidi::BidiClass {
        use unicode_bidi::BidiClass as C;
        match crate::unicode::Props::of(c).bidi() {
            bc::L => C::L,
            bc::R => C::R,
            bc::AL => C::AL,
            bc::AN => C::AN,
            bc::BN => C::BN,
            bc::B => C::B,
            bc::CS => C::CS,
            bc::EN => C::EN,
            bc::ES => C::ES,
            bc::ET => C::ET,
            bc::FSI => C::FSI,
            bc::LRE => C::LRE,
            bc::LRI => C::LRI,
            bc::LRO => C::LRO,
            bc::NSM => C::NSM,
            bc::PDF => C::PDF,
            bc::PDI => C::PDI,
            bc::RLE => C::RLE,
            bc::RLI => C::RLI,
            bc::RLO => C::RLO,
            bc::S => C::S,
            bc::WS => C::WS,
            _ => C::ON,
        }
    }
}

/// Puts parts of a line in the order they are seen, from left to right. Rule L2: from the highest level down, every
/// row of parts at that level or above is reversed.
pub(crate) fn reorder<T>(parts: &mut [T], level: impl Fn(&T) -> u8) {
    let highest = parts.iter().map(&level).max().unwrap_or(0);
    let Some(lowest_odd) = parts.iter().map(&level).filter(|l| l % 2 == 1).min() else {
        return;
    };
    for limit in (lowest_odd..=highest).rev() {
        let mut i = 0;
        while i < parts.len() {
            let row = parts[i..].iter().take_while(|p| level(p) >= limit).count();
            parts[i..i + row].reverse();
            i += row.max(1);
        }
    }
}

#[cfg(all(test, feature = "shaping"))]
mod tests {
    use super::*;

    /// Runs the cases of the Unicode test file; all of them if `$MOSAIC_UCD` has it.
    #[test]
    fn conformance() {
        let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");
        let dir = std::env::var("MOSAIC_UCD").unwrap_or_else(|_| sample.into());
        let text = std::fs::read_to_string(format!("{dir}/BidiCharacterTest.txt")).unwrap();
        let mut count = 0;
        let mut wrong = Vec::new();
        for line in text
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            let mut fields = line.split(';');
            let mut next = || fields.next().unwrap();
            let string: String = next()
                .split(' ')
                .map(|c| char::from_u32(u32::from_str_radix(c, 16).unwrap()).unwrap())
                .collect();
            let direction = match next() {
                "0" => Direction::LeftToRight,
                "1" => Direction::RightToLeft,
                _ => Direction::Auto,
            };
            let expected_base: u8 = next().parse().unwrap();
            let expected: Vec<Option<u8>> = next().split(' ').map(|l| l.parse().ok()).collect();
            let order: Vec<usize> = next().split(' ').filter_map(|i| i.parse().ok()).collect();

            let chars = crate::paragraph::chars_for_tests(&string);
            let mut found = Vec::new();
            let base = levels(&chars, direction, &mut found);
            found.resize(chars.len(), base);
            let spaces = trailing(&chars, 0, chars.len() as u32) as usize;
            found[spaces..].fill(base);
            let same = found
                .iter()
                .zip(&expected)
                .all(|(a, b)| b.is_none_or(|b| *a == b));
            // Characters without a level are left out of the order.
            let mut visual: Vec<usize> = (0..chars.len())
                .filter(|i| expected[*i].is_some())
                .collect();
            reorder(&mut visual, |i| found[*i]);
            if base != expected_base || !same || visual != order {
                wrong.push(format!("{line}\n    found {base} {found:?} {visual:?}"));
            }
            count += 1;
        }
        assert!(count > 1000);
        assert!(
            wrong.is_empty(),
            "{} of {count} are wrong:\n{}",
            wrong.len(),
            wrong[..wrong.len().min(20)].join("\n")
        );
    }

    #[test]
    fn plain_text_needs_no_levels() {
        let mut out = vec![9];
        let chars: Vec<Char> = "Grüße, 123!".chars().map(Char::new).collect();
        assert_eq!(levels(&chars, Direction::Auto, &mut out), 0);
        assert_eq!(levels(&chars, Direction::AutoElseRight, &mut out), 0);
        assert!(out.is_empty());
    }
}
