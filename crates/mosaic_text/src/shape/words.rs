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
const COUNT: u32 = CUT - 1;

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
            hash = (hash.rotate_left(5) ^ u64::from(c.shaped())).wrapping_mul(0x517C_C1B7_2722_0A95);
        }
        Self {
            chars,
            head,
            hash: (hash >> 32) as u32,
        }
    }
}

/// Entries one after the other: the hash, the head of the key, flags with the number of words that the glyphs take,
/// the characters, the glyphs.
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
        HEAD + (self.data[at + 1] & 0xFF) as usize + (self.data[at + 2] & COUNT) as usize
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
            let most = self.limit.saturating_sub(data.len());
            data.reserve_exact(data.len().max(256).min(most).max(len));
        }
        data.len()
    }

    /// Keeps a piece. Clusters are counted from its start. There are at most `count` glyphs.
    pub fn add(
        &mut self,
        key: &Key<'_>,
        flags: u32,
        count: usize,
        glyphs: impl Iterator<Item = Glyph>,
    ) -> Place {
        let at = self.start(HEAD + key.chars.len() + count * 4);
        let data = &mut self.young.data;
        data.extend([key.hash, key.head, 0]);
        data.extend(key.chars.iter().map(|c| c.shaped()));
        let first = data.len();
        for glyph in glyphs {
            glyph.pack(data);
        }
        data[at + 2] = flags | (data.len() - first) as u32;
        self.young.index(at);
        Place { old: false, at }
    }

    /// Adds the glyphs of a piece that starts at a character. Returns its flags.
    pub fn read(&self, place: Place, start: u32, out: &mut Vec<Glyph>) -> u32 {
        let half = if place.old { &self.old } else { &self.young };
        let entry = &half.data[place.at..place.at + half.len(place.at)];
        let mut words = entry[HEAD + (entry[1] & 0xFF) as usize..].iter().copied();
        out.reserve(words.len() / 2);
        while let Some(glyph) = Glyph::unpack(&mut words, start) {
            out.push(glyph);
        }
        entry[2]
    }
}

impl Glyph {
    /// Has an offset. In between are the six bits of the cluster.
    const MOVED: u32 = 1 << 30;

    /// Two words for most glyphs. No glyph id of a font has all 24 bits set, so that stands for a hidden one.
    fn pack(self, out: &mut Vec<u32>) {
        let id = if self.is_hidden() { 0xFF_FFFF } else { self.id() };
        let moved = self.dx.to_bits() | self.dy.to_bits() != 0;
        out.push(
            id | (self.cluster & 63) << 24
                | if moved { Self::MOVED } else { 0 }
                | self.bits & Self::UNSAFE,
        );
        out.push(self.advance.to_bits());
        if moved {
            out.extend([self.dx.to_bits(), self.dy.to_bits()]);
        }
    }

    fn unpack(words: &mut impl Iterator<Item = u32>, start: u32) -> Option<Self> {
        let bits = words.next()?;
        let mut glyph = Self::new(bits, start + (bits >> 24 & 63), f32::from_bits(words.next()?));
        glyph.bits |= bits & Self::UNSAFE;
        if glyph.id() == 0xFF_FFFF {
            glyph.hide();
        }
        if bits & Self::MOVED != 0 {
            glyph.dx = f32::from_bits(words.next()?);
            glyph.dy = f32::from_bits(words.next()?);
        }
        Some(glyph)
    }
}
