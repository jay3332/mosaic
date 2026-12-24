//! Lines made of box-drawing characters, and how they meet.

/// How thick a line is: nothing, thin, thick, or two thin ones.
pub(super) const THIN: u8 = 1;
pub(super) const THICK: u8 = 2;
pub(super) const DOUBLE: u8 = 3;

/// The four halves of lines from the middle of a cell to its edges: up, right, down, left, two bits for each.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct Arms(pub u8);

/// Where an arm points to.
pub(super) const UP: u32 = 0;
pub(super) const RIGHT: u32 = 1;
pub(super) const DOWN: u32 = 2;
pub(super) const LEFT: u32 = 3;

impl Arms {
    pub const fn with(self, side: u32, weight: u8) -> Self {
        Self(self.0 & !(3 << (side * 2)) | weight << (side * 2))
    }

    pub const fn get(self, side: u32) -> u8 {
        self.0 >> (side * 2) & 3
    }

    /// From one side to the other.
    pub const fn sideways(weight: u8) -> Self {
        Self(0).with(RIGHT, weight).with(LEFT, weight)
    }

    /// From above to below.
    pub const fn upright(weight: u8) -> Self {
        Self(0).with(UP, weight).with(DOWN, weight)
    }

    /// Both: the thicker one where they share an arm.
    pub fn and(self, other: Self) -> Self {
        (0..4).fold(self, |sum, side| {
            sum.with(side, sum.get(side).max(other.get(side)))
        })
    }

    /// Those that a character has, if it is one of a line.
    pub fn of(c: u32) -> Option<Self> {
        let at = c.checked_sub(FIRST)? as usize;
        TABLE.get(at).filter(|a| a.0 != 0).copied()
    }

    /// The character for it. Double lines only go with thin ones, and thick ones too: other combinations are thin.
    pub fn letter(self) -> u32 {
        let find = |arms: Self| {
            // Dashes have the same arms, but come later.
            let at = TABLE.iter().position(|&a| a == arms)?;
            Some(FIRST + at as u32)
        };
        let thin = |of: u8| {
            (0..4).fold(self, |sum, side| match sum.get(side) == of {
                true => sum.with(side, THIN),
                false => sum,
            })
        };
        find(self)
            .or_else(|| find(thin(DOUBLE)))
            .unwrap_or('┼' as u32)
    }
}

const FIRST: u32 = 0x2500;

/// The arms of U+2500 to U+257F, four digits each: up, right, down, left.
const DIGITS: &[u8; 512] = b"\
0101020210102020010102021010202001010202101020200110021001200220\
0011001200210022110012002100220010011002200120021110121021101120\
2120221012202220101110122011102120212012102220220111011202110212\
0121012202210222110111021201120221012102220122021111111212111212\
2111112121212112221111221221221212222122222122220101020210102020\
0303303003100130033000130031003313003100330010033001300313103130\
3330101330313033031301310333130331013303131331313333011000111001\
1100000000000000000110000100001000022000020000200201102001022010";

static TABLE: [Arms; 128] = table();

const fn table() -> [Arms; 128] {
    let mut out = [Arms(0); 128];
    let mut n = 0;
    while n < 128 {
        let mut side = 0;
        while side < 4 {
            let digit = DIGITS[n * 4 + side] - b'0';
            out[n].0 |= digit << (side * 2);
            side += 1;
        }
        n += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters() {
        let arms = |up, right, down, left| {
            Arms::default()
                .with(UP, up)
                .with(RIGHT, right)
                .with(DOWN, down)
                .with(LEFT, left)
        };
        for (c, a) in [
            ('─', arms(0, 1, 0, 1)),
            ('┃', arms(2, 0, 2, 0)),
            ('╌', arms(0, 1, 0, 1)),
            ('╰', arms(1, 1, 0, 0)),
            ('┡', arms(2, 2, 1, 0)),
            ('╢', arms(3, 0, 3, 1)),
            ('╾', arms(0, 1, 0, 2)),
        ] {
            assert_eq!(Arms::of(c as u32), Some(a), "{c}");
        }
        assert_eq!(Arms::of('╱' as u32), None);
        assert_eq!(Arms::of('a' as u32), None);
        assert_eq!(Arms::of('▀' as u32), None);
    }

    /// All combinations of thin and thick exist, and the first character with the arms is the usual one.
    #[test]
    fn every_combination_has_a_letter() {
        for n in 1..=255 {
            let arms = Arms(n);
            let c = arms.letter();
            let has_double = (0..4).any(|side| arms.get(side) == DOUBLE);
            if !has_double {
                assert_eq!(Arms::of(c), Some(arms), "{n:08b}");
            }
            let shown = Arms::of(c).unwrap();
            for side in 0..4 {
                assert_eq!(shown.get(side) == 0, arms.get(side) == 0, "{n:08b}");
            }
        }
        let corner = Arms::default().with(DOWN, THIN).with(RIGHT, THIN);
        assert_eq!(corner.letter(), '┌' as u32);
        assert_eq!(Arms::sideways(THIN).letter(), '─' as u32);
        let cross = corner.and(Arms::sideways(THICK)).and(Arms::upright(THIN));
        assert_eq!(cross.letter(), '┿' as u32);
    }
}
