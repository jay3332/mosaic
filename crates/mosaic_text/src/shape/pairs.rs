//! A bounded memory of how wide characters are when others follow.

use super::Glyph;

/// Advances of characters that others change when they come next, in a table where a pair is at a place that follows
/// from it, or at one of the next.
pub(super) struct Pairs {
    /// A key, which is never 0, with [`Glyph::UNSAFE`] if text can't be cut between the two, and the advance of the
    /// first glyph.
    table: Vec<(u32, f32)>,
    count: usize,
    /// Most places of the table.
    limit: usize,
}

fn key(voice: usize, before: u32, after: u32) -> u32 {
    (voice as u32) << 14 | before << 7 | after
}

fn hash(key: u32) -> usize {
    (key.wrapping_mul(0x9E37_79B1) >> 16) as usize
}

impl Pairs {
    pub fn new(bytes: usize) -> Self {
        let places = (bytes / size_of::<(u32, f32)>()).max(64);
        Self {
            table: Vec::new(),
            count: 0,
            limit: 1 << places.ilog2(),
        }
    }

    pub fn clear(&mut self) {
        self.table.clear();
        self.count = 0;
    }

    pub fn add(&mut self, voice: usize, before: u32, after: u32, advance: f32, joined: bool) {
        if (self.count + 1) * 2 > self.table.len() {
            // What is in use comes back soon.
            let old = std::mem::take(&mut self.table);
            let len = (old.len() * 2).max(64);
            self.count = 0;
            self.table = vec![(0, 0.0); len.min(self.limit)];
            if len <= self.limit {
                for entry in old {
                    self.put(entry);
                }
            }
        }
        let joined = if joined { Glyph::UNSAFE } else { 0 };
        self.put((key(voice, before, after) | joined, advance));
    }

    fn put(&mut self, entry: (u32, f32)) {
        if entry.0 != 0 {
            let key = |entry: (u32, f32)| entry.0 & !Glyph::UNSAFE;
            let mask = self.table.len() - 1;
            let mut at = hash(key(entry)) & mask;
            while self.table[at].0 != 0 && key(self.table[at]) != key(entry) {
                at = (at + 1) & mask;
            }
            self.count += usize::from(self.table[at].0 == 0);
            self.table[at] = entry;
        }
    }

    /// The advance of the first one, and what the second glyph is marked with: that text can't be cut between them, or
    /// nothing.
    // Few pairs need this, and what goes through the others is faster without it.
    #[inline(never)]
    pub fn find(&self, voice: usize, before: u32, after: u32) -> Option<(f32, u32)> {
        let key = key(voice, before, after);
        let mask = self.table.len().checked_sub(1)?;
        let mut at = hash(key) & mask;
        loop {
            let (found, advance) = self.table[at];
            if found & !Glyph::UNSAFE == key {
                return Some((advance, found & Glyph::UNSAFE));
            }
            if found == 0 {
                return None;
            }
            at = (at + 1) & mask;
        }
    }
}
