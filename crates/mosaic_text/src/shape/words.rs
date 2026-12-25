//! A bounded memory of pieces of text that were shaped before, usually words.

use super::Glyph;
use crate::paragraph::Char;

/// The longest piece that is kept, in characters.
pub(super) const LONGEST: usize = 64;

/// The piece looks different depending on what is further to the left than the space next to it.
pub(super) const OPEN_LEFT: u32 = 1 << 31;
/// The same to the right.
pub(super) const OPEN_RIGHT: u32 = 1 << 30;
/// The text can't be cut between the piece and the space after it without shaping again.
pub(super) const CUT: u32 = 1 << 29;
/// Its glyphs have offsets.
const MOVED: u32 = 1 << 28;
const COUNT: u32 = MOVED - 1;

/// Everything that decides what a piece looks like.
pub(super) struct Key<'a> {
    chars: &'a [Char],
    /// The voice, what is around the piece, and its length.
    head: u32,
    hash: u32,
}

impl<'a> Key<'a> {
    /// `before` and `after` say whether a space is next to the piece. The first 64 characters count.
    pub fn new(voice: u16, before: bool, after: bool, chars: &'a [Char]) -> Self {
        let chars = &chars[..chars.len().min(LONGEST)];
        let head = u32::from(voice) << 16
            | u32::from(before) << 9
            | u32::from(after) << 8
            | chars.len() as u32;
        let mut hash = u64::from(head);
        for c in chars {
            hash =
                (hash.rotate_left(5) ^ u64::from(c.shaped())).wrapping_mul(0x517C_C1B7_2722_0A95);
        }
        Self {
            chars,
            head,
            hash: (hash >> 32) as u32,
        }
    }
}

/// Entries one after the other: the hash, the head of the key, flags with the number of glyphs, the characters, the
/// glyphs, and their offsets if there are any.
#[derive(Default)]
struct Half {
    data: Vec<u32>,
    /// Where entries start, plus one, at a place that follows from their hash. At least half of it is empty.
    table: Vec<u32>,
    count: usize,
}

/// Words before the characters of an entry.
const HEAD: usize = 3;

impl Half {
    fn find(&self, key: &Key<'_>) -> Option<usize> {
        let mask = self.table.len().checked_sub(1)?;
        let mut slot = key.hash as usize & mask;
        loop {
            let at = (self.table[slot] as usize).checked_sub(1)?;
            let entry = &self.data[at..];
            // The whole key is compared, so two pieces with the same hash are never mistaken for each other.
            if entry[0] == key.hash
                && entry[1] == key.head
                && (entry[HEAD..].iter().zip(key.chars)).all(|(a, b)| *a == b.shaped())
            {
                return Some(at);
            }
            slot = (slot + 1) & mask;
        }
    }

    /// Length of the entry at a place.
    fn len(&self, at: usize) -> usize {
        let info = self.data[at + 2];
        let glyph = if info & MOVED != 0 { 4 } else { 2 };
        HEAD + (self.data[at + 1] & 0xFF) as usize + (info & COUNT) as usize * glyph
    }

    /// Words by which the memory grows when an entry of a length is added.
    fn growth(&self, len: usize) -> usize {
        let full = (self.count + 1) * 2 > self.table.len();
        len + if full { self.table.len().max(32) } else { 0 }
    }

    fn size(&self) -> usize {
        self.data.len() + self.table.len()
    }

    /// Makes the entry that was added last known to the table.
    fn index(&mut self, at: usize) {
        self.count += 1;
        let mut from = at;
        if self.count * 2 > self.table.len() {
            let len = (self.table.len() * 2).max(32);
            self.table.clear();
            self.table.resize(len, 0);
            from = 0;
        }
        let mask = self.table.len() - 1;
        while from < self.data.len() {
            let mut slot = self.data[from] as usize & mask;
            while self.table[slot] != 0 {
                slot = (slot + 1) & mask;
            }
            self.table[slot] = from as u32 + 1;
            from += self.len(from);
        }
    }
}

/// Where a piece is kept.
#[derive(Clone, Copy)]
pub(super) struct Place {
    old: bool,
    at: usize,
}

/// Shaped pieces of text.
///
/// The memory has two halves. New pieces go into the young one, and so do those of the old one when they are used.
/// When the young half is full, the old one is emptied and they change places. So what is forgotten is what wasn't
/// used for the longest time.
#[derive(Default)]
pub(super) struct Words {
    young: Half,
    old: Half,
    /// Most words of 32 bits in each half.
    limit: usize,
}

impl Words {
    pub fn new(bytes: usize) -> Self {
        Self {
            limit: bytes / 8,
            ..Self::default()
        }
    }

    pub fn clear(&mut self) {
        *self = Self {
            limit: self.limit,
            ..Self::default()
        };
    }

    pub fn find(&mut self, key: &Key<'_>) -> Option<Place> {
        if let Some(at) = self.young.find(key) {
            return Some(Place { old: false, at });
        }
        let at = self.old.find(key)?;
        let len = self.old.len(at);
        if self.young.size() + self.young.growth(len) > self.limit {
            // Making room would throw it away. It gets another chance when the halves have changed places.
            return Some(Place { old: true, at });
        }
        let new = self.start(len);
        self.young
            .data
            .extend_from_slice(&self.old.data[at..at + len]);
        self.young.index(new);
        Some(Place {
            old: false,
            at: new,
        })
    }

    /// Makes room for an entry in the young half, and returns where it goes.
    fn start(&mut self, len: usize) -> usize {
        if self.young.count > 0 && self.young.size() + self.young.growth(len) > self.limit {
            std::mem::swap(&mut self.young, &mut self.old);
            self.young.data.clear();
            self.young.table.fill(0);
            self.young.count = 0;
        }
        let data = &mut self.young.data;
        if data.capacity() - data.len() < len {
            // Twice as much, but not more than may be used.
            let most = self
                .limit
                .saturating_sub(data.len() + self.young.table.len());
            data.reserve_exact(data.len().max(256).min(most).max(len));
        }
        data.len()
    }

    /// Keeps a piece. Clusters are counted from its start.
    pub fn add(&mut self, key: &Key<'_>, flags: u32, glyphs: &[Glyph]) -> Place {
        let moved = glyphs.iter().any(|g| g.dx != 0.0 || g.dy != 0.0);
        let at = self.start(HEAD + key.chars.len() + glyphs.len() * 4);
        let data = &mut self.young.data;
        let info = flags | if moved { MOVED } else { 0 } | glyphs.len() as u32;
        data.extend([key.hash, key.head, info]);
        data.extend(key.chars.iter().map(|c| c.shaped()));
        data.extend(glyphs.iter().flat_map(|g| g.pack()));
        if moved {
            data.extend(glyphs.iter().flat_map(|g| [g.dx.to_bits(), g.dy.to_bits()]));
        }
        self.young.index(at);
        Place { old: false, at }
    }

    /// Adds the glyphs of a piece that starts at a character. Returns its flags.
    pub fn read(&self, place: Place, start: u32, out: &mut Vec<Glyph>) -> u32 {
        let half = if place.old { &self.old } else { &self.young };
        let entry = &half.data[place.at..];
        let (info, count) = (entry[2], (entry[2] & COUNT) as usize);
        let words = &entry[HEAD + (entry[1] & 0xFF) as usize..];
        let (glyphs, offsets) = words.split_at(count * 2);
        let first = out.len();
        out.extend(
            glyphs
                .as_chunks::<2>()
                .0
                .iter()
                .map(|g| Glyph::unpack(g[0], g[1], start)),
        );
        if info & MOVED != 0 {
            for (glyph, offset) in out[first..].iter_mut().zip(offsets.as_chunks::<2>().0) {
                glyph.dx = f32::from_bits(offset[0]);
                glyph.dy = f32::from_bits(offset[1]);
            }
        }
        info
    }
}

impl Glyph {
    /// Everything but the offset. The cluster takes the six bits between the glyph and its flags.
    fn pack(&self) -> [u32; 2] {
        [
            self.bits | (self.cluster & 63) << 24,
            self.advance.to_bits(),
        ]
    }

    fn unpack(bits: u32, advance: u32, start: u32) -> Self {
        Self {
            bits: bits & !(63 << 24),
            cluster: start + (bits >> 24 & 63),
            advance: f32::from_bits(advance),
            dx: 0.0,
            dy: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Random;
    use std::collections::HashMap;

    /// A piece of text with some glyphs.
    fn random_piece(random: &mut Random) -> (Vec<Char>, Vec<Glyph>) {
        let most = if random.below(20) == 0 { LONGEST } else { 5 };
        let count = 1 + random.below(most);
        let pick = |_| Char::new(random.pick(&['a', 'b', 'c', 'd']));
        let chars = (0..count).map(pick).collect();
        let count = random.below(2 * count);
        let glyphs = (0..count).map(|n| {
            let mut glyph = Glyph::new(random.next() >> 8, n as u32 / 2, random.next() as f32);
            if random.below(20) == 0 {
                glyph.dy = 1.5;
            }
            if random.below(5) == 0 {
                glyph.set_unsafe();
            }
            glyph
        });
        (chars, glyphs.collect())
    }

    #[test]
    fn never_the_wrong_piece() {
        let mut random = Random::new(1);
        for bytes in [0, 3000, 100_000] {
            let mut words = Words::new(bytes);
            let mut all = HashMap::new();
            let mut found = 0;
            for _ in 0..20_000 {
                let (chars, glyphs) = random_piece(&mut random);
                let around = (
                    random.below(3) as u16,
                    random.below(2) == 0,
                    random.below(2) == 0,
                );
                let mut key = Key::new(around.0, around.1, around.2, &chars);
                // Many have the same hash.
                key.hash &= 0x8000_0007;
                let text: Vec<u32> = chars.iter().map(|c| c.shaped()).collect();
                let id = (around, text);
                let place = if let Some(place) = words.find(&key) {
                    found += 1;
                    place
                } else {
                    all.insert(id.clone(), glyphs.clone());
                    words.add(&key, CUT, &glyphs)
                };
                let mut out = Vec::new();
                assert_eq!(
                    words.read(place, 0, &mut out) & (OPEN_LEFT | OPEN_RIGHT | CUT),
                    CUT
                );
                assert_eq!(out, all[&id]);
            }
            let size = words.young.data.capacity() + words.young.table.capacity();
            let old = words.old.data.capacity() + words.old.table.capacity();
            // One long piece always has a place.
            assert!(
                (size + old) * 4 <= (bytes / 8 * 9).max(6000),
                "{size} {old} {bytes}"
            );
            assert!(bytes < 10_000 || found > 1000, "{found}");
        }
    }
}
