//! Interned strings.

use std::cell::RefCell;
use std::sync::{LazyLock, Mutex};
use std::{fmt, mem};

/// An interned string. Comparing and hashing are integer operations.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Symbol(u32);

/// This many texts are in a block. Nothing changes in a block that is full, so all threads read the same one.
const BLOCK: usize = 1024;
type Block = [&'static str; BLOCK];

/// The memory for texts that is taken at once, in bytes.
const ROOM: usize = 1 << 15;

/// How many symbols a thread finds again without asking the others.
const NEAR: usize = 4096;

struct Table {
    /// Hashes with their symbols. Each is at the place that the hash says, or at the next one that was free. A free one has the symbol 0.
    places: Vec<(u32, u32)>,
    full: Vec<&'static Block>,
    /// The texts that don't fill a block yet.
    last: Vec<&'static str>,
    /// Where the next texts go.
    room: &'static mut [u8],
}

static TABLE: LazyLock<Mutex<Table>> = LazyLock::new(|| {
    Mutex::new(Table {
        places: vec![(0, 0); BLOCK],
        full: Vec::new(),
        last: vec![""],
        room: &mut [],
    })
});

impl Table {
    fn len(&self) -> usize {
        self.full.len() * BLOCK + self.last.len()
    }

    fn text(&self, id: u32) -> &'static str {
        let (block, place) = (id as usize / BLOCK, id as usize % BLOCK);
        match self.full.get(block) {
            Some(block) => block[place],
            None => self.last[place],
        }
    }

    /// The symbol for a text that isn't empty.
    fn symbol(&mut self, hash: u32, text: &str) -> u32 {
        // There are as many places as a power of two.
        let last = self.places.len() - 1;
        let mut place = hash as usize & last;
        loop {
            match self.places[place] {
                (_, 0) => break,
                (known, id) if known == hash && self.text(id) == text => return id,
                _ => place = (place + 1) & last,
            }
        }
        let id = u32::try_from(self.len()).expect("too many symbols");
        self.places[place] = (hash, id);
        let text = self.keep(text);
        self.last.push(text);
        if self.last.len() == BLOCK {
            let full: Box<Block> = mem::take(&mut self.last).try_into().expect("a block");
            self.full.push(Box::leak(full));
        }
        // With a quarter free, there are few steps to the right place.
        if self.len() * 4 > self.places.len() * 3 {
            self.grow();
        }
        id
    }

    fn grow(&mut self) {
        let mut places = vec![(0, 0); self.places.len() * 2];
        let last = places.len() - 1;
        for (hash, id) in self.places.iter().copied().filter(|(_, id)| *id != 0) {
            let mut place = hash as usize & last;
            while places[place].1 != 0 {
                place = (place + 1) & last;
            }
            places[place] = (hash, id);
        }
        self.places = places;
    }

    /// A copy of a text for as long as the process lives. Names are shorter than what a piece of memory of its own takes.
    fn keep(&mut self, text: &str) -> &'static str {
        if text.len() > ROOM / 16 {
            return Box::leak(text.into());
        }
        if self.room.len() < text.len() {
            self.room = Box::leak(vec![0; ROOM].into_boxed_slice());
        }
        let (kept, room) = mem::take(&mut self.room).split_at_mut(text.len());
        self.room = room;
        kept.copy_from_slice(text.as_bytes());
        str::from_utf8(kept).expect("a copy of a text")
    }
}

/// What a thread knows of the table, so that it seldom waits for the others.
#[derive(Default)]
struct Cache {
    /// Symbols that were looked for, at the place that their hash says. 0 is none.
    near: Vec<u32>,
    full: Vec<&'static Block>,
    last: Vec<&'static str>,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::default();
}

impl Cache {
    fn text(&mut self, id: u32) -> &'static str {
        let (block, place) = (id as usize / BLOCK, id as usize % BLOCK);
        loop {
            if let Some(block) = self.full.get(block) {
                return block[place];
            }
            if block == self.full.len()
                && let Some(text) = self.last.get(place)
            {
                return text;
            }
            self.catch_up();
        }
    }

    /// Takes over what was added since the last time.
    fn catch_up(&mut self) {
        let table = TABLE.lock().expect("symbol table");
        if self.full.len() < table.full.len() {
            self.full.extend(&table.full[self.full.len()..]);
            self.last.clear();
        }
        self.last.extend(&table.last[self.last.len()..]);
    }
}

/// Multiplies eight bytes at a time and puts both halves of the product together, so that every byte counts for all of the hash.
fn hash_of(text: &str) -> u32 {
    let bytes = text.as_bytes();
    let mut hash = bytes.len() as u64;
    let mut add = |word: u64| {
        let product = u128::from(hash ^ word) * 0xf135_7aea_2e62_a9c5;
        hash = product as u64 ^ (product >> 64) as u64;
    };
    let word = |at: usize| {
        let word = bytes[at..at + 8].try_into().expect("eight bytes");
        u64::from_le_bytes(word)
    };
    match bytes.len().checked_sub(8) {
        // The last word can have some bytes of the one before.
        Some(last) => (0..last)
            .step_by(8)
            .chain([last])
            .for_each(|at| add(word(at))),
        None => add(bytes.iter().fold(0, |word, b| word << 8 | u64::from(*b))),
    }
    hash as u32
}

impl Symbol {
    /// The empty string.
    pub const EMPTY: Self = Self(0);

    /// Interns `text`. The text lives as long as the process.
    pub fn new(text: &str) -> Self {
        if text.is_empty() {
            return Self::EMPTY;
        }
        let hash = hash_of(text);
        let place = hash as usize % NEAR;
        CACHE.with_borrow_mut(|cache| {
            let near = cache.near.get(place).copied().unwrap_or(0);
            if near != 0 && cache.text(near) == text {
                return Self(near);
            }
            let id = TABLE.lock().expect("symbol table").symbol(hash, text);
            cache.near.resize(NEAR, 0);
            cache.near[place] = id;
            Self(id)
        })
    }

    /// The text.
    pub fn as_str(self) -> &'static str {
        CACHE.with_borrow_mut(|cache| cache.text(self.0))
    }

    /// The raw number, stable within one process only.
    pub const fn as_u32(self) -> u32 {
        self.0
    }

    /// True for the empty string.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl From<&str> for Symbol {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}
impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}
impl fmt::Debug for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}`", self.as_str())
    }
}
impl PartialEq<str> for Symbol {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}
impl PartialEq<&str> for Symbol {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interning() {
        assert_eq!(Symbol::new("a"), Symbol::new("a"));
        assert_ne!(Symbol::new("a"), Symbol::new("b"));
        assert_eq!(Symbol::new(""), Symbol::EMPTY);
        let from_thread = std::thread::spawn(|| Symbol::new("made elsewhere"))
            .join()
            .unwrap();
        assert_eq!(from_thread.as_str(), "made elsewhere");
        assert_eq!(from_thread, Symbol::new("made elsewhere"));
    }

    #[test]
    fn every_text_has_one_symbol() {
        // More than a few blocks of short ones, some that go over several words, and one that is larger than the room.
        let mut texts: Vec<String> = (0..5000).map(|i| format!("n{i}")).collect();
        texts.extend((0..5000).map(|i| format!("ä name of {i} with more")));
        texts.extend((0..200).map(|i| "x".repeat(i) + "é"));
        texts.push("long".repeat(ROOM));
        let all: Vec<Vec<Symbol>> = std::thread::scope(|scope| {
            let threads = [1, 3, 7, 9].map(|step| {
                let texts = &texts;
                // Each goes through them in another order.
                scope.spawn(move || {
                    let order = (0..texts.len()).map(|i| i * step % texts.len());
                    let mut symbols = vec![Symbol::EMPTY; texts.len()];
                    for i in order {
                        symbols[i] = Symbol::new(&texts[i]);
                        assert_eq!(symbols[i].as_str(), texts[i]);
                    }
                    symbols
                })
            });
            threads.map(|thread| thread.join().unwrap()).into()
        });
        for symbols in &all {
            assert_eq!(symbols, &all[0]);
        }
        let different: std::collections::HashSet<Symbol> = all[0].iter().copied().collect();
        assert_eq!(different.len(), texts.len());
        assert!(
            all[0]
                .iter()
                .zip(&texts)
                .all(|(s, text)| s.as_str() == text)
        );
    }

    #[test]
    fn hashes_are_spread() {
        // Names that differ in one letter, at each place of a word.
        let names = (0..24).flat_map(|at| {
            let name = |c: char| "a".repeat(at) + &c.to_string() + &"b".repeat(23 - at);
            ('c'..='z').map(name)
        });
        let names: Vec<String> = names.chain((0..4000).map(|i| format!("w{i}"))).collect();
        let places = names.iter().map(|name| hash_of(name) % 8192);
        let places: std::collections::HashSet<u32> = places.collect();
        // By chance it would be 77 of 100.
        assert!(places.len() * 100 > names.len() * 70, "{}", places.len());
    }
}
