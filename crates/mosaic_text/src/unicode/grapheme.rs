//! Grapheme clusters: what a person sees as one character. UAX 29, rules GB1 to GB999.

use super::{Props, gcb, tables::incb};

/// Finds cluster boundaries in a stream of characters.
#[derive(Clone, Copy, Default, Debug)]
pub struct Graphemes {
    prev: u8,
    started: bool,
    /// Number of regional indicators in a row before here is odd.
    odd_flag: bool,
    /// Pictograph, extenders and then a joiner, up to here. 1 before the joiner, 2 after it.
    picture: u8,
    /// A conjunct linker and then only extenders, up to here.
    linked: bool,
}

impl Graphemes {
    /// Starts at the beginning of a text.
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes the next character, and says whether a cluster starts with it.
    #[inline]
    pub fn starts_cluster(&mut self, c: Props) -> bool {
        let (a, b) = (self.prev, c.grapheme());
        let start = !self.started || self.breaks(a, b, c);

        self.odd_flag = b == gcb::REGIONAL_INDICATOR && !(self.odd_flag && a == b);
        self.picture = if c.is_pictograph() {
            1
        } else if self.picture == 1 && b == gcb::ZWJ {
            2
        } else if self.picture == 1 && b == gcb::EXTEND {
            1
        } else {
            0
        };
        self.linked = match c.conjunct() {
            incb::LINKER => true,
            incb::EXTEND => self.linked,
            _ => false,
        };
        self.prev = b;
        self.started = true;
        start
    }

    fn breaks(&self, a: u8, b: u8, c: Props) -> bool {
        use gcb::*;
        match (a, b) {
            (CR, LF) => false,
            (CR | LF | CONTROL, _) | (_, CR | LF | CONTROL) => true,
            (L, L | V | LV | LVT) | (LV | V, V | T) | (LVT | T, T) => false,
            (_, EXTEND | ZWJ | SPACING_MARK) | (PREPEND, _) => false,
            (REGIONAL_INDICATOR, REGIONAL_INDICATOR) => !self.odd_flag,
            _ => {
                !(self.linked && c.conjunct() == incb::CONSONANT
                    || self.picture == 2 && c.is_pictograph())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clusters(s: &str) -> Vec<String> {
        let mut g = Graphemes::new();
        let mut out: Vec<String> = Vec::new();
        for c in s.chars() {
            if g.starts_cluster(Props::of(c)) {
                out.push(String::new());
            }
            out.last_mut()
                .expect("the first character starts a cluster")
                .push(c);
        }
        out
    }

    #[test]
    fn what_people_see_as_characters() {
        assert_eq!(clusters("ab"), ["a", "b"]);
        assert_eq!(clusters("e\u{301}x"), ["e\u{301}", "x"]);
        assert_eq!(clusters("\r\n\n"), ["\r\n", "\n"]);
        assert_eq!(clusters("👩‍👩‍👧👍🏽"), ["👩‍👩‍👧", "👍🏽"]);
        assert_eq!(clusters("🇩🇪🇫🇷🇪"), ["🇩🇪", "🇫🇷", "🇪"]);
        assert_eq!(clusters("한국"), ["한", "국"]);
        assert_eq!(clusters("क्षि"), ["क्षि"]);
    }
}
