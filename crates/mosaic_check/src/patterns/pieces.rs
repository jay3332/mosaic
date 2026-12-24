//! Types whose values stand in a line: whole numbers, characters, and floats.
//!
//! Each value has a place, a whole number, so that literals and ranges are all ranges of places. Floats have one too,
//! because there are only finitely many of them.

/// A range of places, both ends included.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub(super) struct Piece {
    pub low: i128,
    pub high: i128,
}

impl Piece {
    pub fn new(low: i128, high: i128) -> Self {
        Self { low, high }
    }

    pub fn is_empty(self) -> bool {
        self.low > self.high
    }

    pub fn and(self, other: Self) -> Self {
        Self {
            low: self.low.max(other.low),
            high: self.high.min(other.high),
        }
    }
}

/// How places are written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Writing {
    /// As a whole number.
    Whole,
    Char,
    /// As a number with this unit.
    Float(&'static str),
    /// In thousands or millions.
    Bytes,
}

/// The surrogates, which aren't characters, have no places.
const SURROGATES: i128 = 0x800;
const FIRST_SURROGATE: i128 = 0xd800;

pub(super) const CHARS: Piece = Piece {
    low: 0,
    high: 0x10_ffff - SURROGATES,
};

pub(super) fn place_of_char(code: i128) -> i128 {
    if code >= FIRST_SURROGATE + SURROGATES {
        code - SURROGATES
    } else {
        code
    }
}

pub(super) fn char_at(place: i128) -> char {
    let code = if place >= FIRST_SURROGATE {
        place + SURROGATES
    } else {
        place
    };
    u32::try_from(code)
        .ok()
        .and_then(char::from_u32)
        .unwrap_or(char::REPLACEMENT_CHARACTER)
}

/// All floats from `-Infinity` to `Infinity`, and NaN after them.
pub(super) const FLOATS: Piece = Piece {
    low: -(INFINITY as i128),
    high: INFINITY as i128 + 1,
};
const INFINITY: u64 = f64::INFINITY.to_bits();

/// Both zeros have the same place, as they are equal.
pub(super) fn place_of_float(value: f64) -> i128 {
    if value.is_nan() {
        return FLOATS.high;
    }
    let distance = i128::from(value.abs().to_bits());
    if value < 0.0 { -distance } else { distance }
}

pub(super) fn float_at(place: i128) -> f64 {
    if place >= FLOATS.high {
        return f64::NAN;
    }
    let value = f64::from_bits(place.unsigned_abs() as u64);
    if place < 0 { -value } else { value }
}

/// Cuts a line at the ends of ranges. Between two cuts, all values are in the same ranges.
///
/// Gives the pieces in order, each with the positions of the ranges it is in.
pub(super) fn cut(whole: Piece, ranges: &[(Piece, usize)]) -> Vec<(Piece, Vec<usize>)> {
    // Where ranges begin and end.
    let mut events: Vec<(i128, bool, usize)> = Vec::with_capacity(ranges.len() * 2);
    for (range, id) in ranges {
        let range = range.and(whole);
        if !range.is_empty() {
            events.push((range.low, true, *id));
            events.push((range.high + 1, false, *id));
        }
    }
    events.sort_unstable();
    let mut pieces = Vec::new();
    let mut inside = std::collections::BTreeMap::<usize, usize>::new();
    let mut at = whole.low;
    let mut push = |low: i128, high: i128, inside: &std::collections::BTreeMap<usize, usize>| {
        if low <= high {
            pieces.push((Piece { low, high }, inside.keys().copied().collect()));
        }
    };
    for (place, begins, id) in events {
        push(at, place - 1, &inside);
        at = at.max(place);
        // A pattern such as `1 | 1..5` is in the list more than once.
        let count = inside.entry(id).or_default();
        if begins {
            *count += 1;
        } else {
            *count = count.saturating_sub(1);
        }
        if *count == 0 {
            inside.remove(&id);
        }
    }
    push(at, whole.high, &inside);
    pieces
}
