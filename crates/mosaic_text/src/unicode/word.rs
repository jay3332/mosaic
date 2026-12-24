//! Words, for double clicks and for moving by word. UAX 29, rules WB1 to WB999.

use super::{Props, wb};

/// What a segment between two word boundaries holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WordKind {
    /// Letters, digits, ideographs or emoji.
    Word,
    /// Spaces and line breaks.
    Space,
    /// Punctuation and symbols.
    Other,
}

#[derive(Clone, Copy, Debug)]
struct Unit {
    class: u8,
    pictograph: bool,
    joiner_last: bool,
    kind: WordKind,
    len: u32,
}

/// Finds word boundaries, keeping its working memory between texts.
#[derive(Default, Debug)]
pub struct WordBreaker {
    units: Vec<Unit>,
}

const fn kind(c: Props) -> WordKind {
    match c.word() {
        wb::A_LETTER | wb::HEBREW_LETTER | wb::NUMERIC | wb::KATAKANA | wb::EXTEND_NUM_LET => {
            WordKind::Word
        }
        wb::CR | wb::LF | wb::NEWLINE | wb::W_SEG_SPACE => WordKind::Space,
        _ if c.is_space()
            || matches!(c.line(), super::lb::BA) && c.script().0 == 1 && !c.is_mark() =>
        {
            // Tabs and typographic spaces.
            WordKind::Space
        }
        _ if c.is_ideographic() || c.is_emoji() || c.script().is_real() => WordKind::Word,
        _ => WordKind::Other,
    }
}

const fn letter(class: u8) -> bool {
    matches!(class, wb::A_LETTER | wb::HEBREW_LETTER)
}

impl WordBreaker {
    /// Creates one.
    pub fn new() -> Self {
        Self::default()
    }

    /// Calls `out` with the first character and the kind of each segment, in order.
    pub fn run(&mut self, text: impl Iterator<Item = Props>, mut out: impl FnMut(usize, WordKind)) {
        self.collect(text);
        let units = &self.units;
        let mut at = 0;
        let mut flags = 0u32;
        for (i, u) in units.iter().enumerate() {
            if i == 0 || breaks(units, i, flags) {
                out(at, u.kind);
            }
            at += u.len as usize;
            flags = if u.class == wb::REGIONAL_INDICATOR {
                flags + 1
            } else {
                0
            };
        }
    }

    fn collect(&mut self, text: impl Iterator<Item = Props>) {
        self.units.clear();
        for c in text {
            let class = c.word();
            // WB4
            if matches!(class, wb::EXTEND | wb::FORMAT | wb::ZWJ)
                && let Some(u) = self.units.last_mut()
                && !matches!(u.class, wb::CR | wb::LF | wb::NEWLINE)
            {
                u.len += 1;
                u.joiner_last = class == wb::ZWJ;
                continue;
            }
            self.units.push(Unit {
                class,
                pictograph: c.is_pictograph(),
                joiner_last: class == wb::ZWJ,
                kind: kind(c),
                len: 1,
            });
        }
    }
}

fn breaks(units: &[Unit], i: usize, flags: u32) -> bool {
    use wb::*;
    let (ua, ub) = (units[i - 1], units[i]);
    let (a, b) = (ua.class, ub.class);
    match (a, b) {
        (CR, LF) => return false,
        (CR | LF | NEWLINE, _) | (_, CR | LF | NEWLINE) => return true,
        // WB3d applies only to spaces with nothing between them.
        (W_SEG_SPACE, W_SEG_SPACE) if ua.len == 1 => return false,
        _ => {}
    }
    if ua.joiner_last && ub.pictograph {
        return false;
    }
    let next = units.get(i + 1).map(|u| u.class);
    let two_back = i.checked_sub(2).map(|i| units[i].class);
    let joined = match (a, b) {
        (A_LETTER | HEBREW_LETTER, A_LETTER | HEBREW_LETTER) => true,
        (HEBREW_LETTER, SINGLE_QUOTE) => true,
        (HEBREW_LETTER, DOUBLE_QUOTE) => next == Some(HEBREW_LETTER),
        (DOUBLE_QUOTE, HEBREW_LETTER) => two_back == Some(HEBREW_LETTER),
        (A_LETTER | HEBREW_LETTER, MID_LETTER | MID_NUM_LET | SINGLE_QUOTE) => {
            next.is_some_and(letter)
        }
        (MID_LETTER | MID_NUM_LET | SINGLE_QUOTE, A_LETTER | HEBREW_LETTER) => {
            two_back.is_some_and(letter)
        }
        (NUMERIC, NUMERIC | A_LETTER | HEBREW_LETTER) | (A_LETTER | HEBREW_LETTER, NUMERIC) => true,
        (MID_NUM | MID_NUM_LET | SINGLE_QUOTE, NUMERIC) => two_back == Some(NUMERIC),
        (NUMERIC, MID_NUM | MID_NUM_LET | SINGLE_QUOTE) => next == Some(NUMERIC),
        (KATAKANA, KATAKANA) => true,
        (A_LETTER | HEBREW_LETTER | NUMERIC | KATAKANA | EXTEND_NUM_LET, EXTEND_NUM_LET) => true,
        (EXTEND_NUM_LET, A_LETTER | HEBREW_LETTER | NUMERIC | KATAKANA) => true,
        (REGIONAL_INDICATOR, REGIONAL_INDICATOR) => flags % 2 == 1,
        _ => false,
    };
    !joined
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(s: &str) -> Vec<(String, WordKind)> {
        let chars: Vec<char> = s.chars().collect();
        let mut cuts = Vec::new();
        WordBreaker::new().run(chars.iter().map(|c| Props::of(*c)), |i, k| {
            cuts.push((i, k))
        });
        (0..cuts.len())
            .map(|n| {
                let end = cuts.get(n + 1).map_or(chars.len(), |c| c.0);
                (chars[cuts[n].0..end].iter().collect(), cuts[n].1)
            })
            .collect()
    }

    #[test]
    fn kinds() {
        use WordKind::{Other, Space, Word};
        let of = |s| words(s).into_iter().map(|w| w.1).collect::<Vec<_>>();
        assert_eq!(
            of("can't stop, 3.14"),
            [Word, Space, Word, Other, Space, Word]
        );
        assert_eq!(of("a\tb\nc"), [Word, Space, Word, Space, Word]);
        assert_eq!(of("漢字"), [Word, Word]);
        assert_eq!(of("x😀"), [Word, Word]);
        assert_eq!(words("can't stop")[0].0, "can't");
        assert_eq!(words("snake_case x")[0].0, "snake_case");
    }
}
