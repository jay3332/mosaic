//! Interned strings.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::sync::{LazyLock, Mutex};

/// An interned string. Comparing and hashing are integer operations.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Symbol(u32);

#[derive(Default)]
struct Table {
    map: HashMap<&'static str, u32>,
    list: Vec<&'static str>,
}

static TABLE: LazyLock<Mutex<Table>> = LazyLock::new(|| {
    let mut table = Table::default();
    table.list.push("");
    table.map.insert("", 0);
    Mutex::new(table)
});

#[derive(Default)]
struct Cache {
    map: HashMap<&'static str, u32>,
    list: Vec<&'static str>,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::default();
}

impl Symbol {
    /// The empty string.
    pub const EMPTY: Self = Self(0);

    /// Interns `text`. The text lives as long as the process.
    pub fn new(text: &str) -> Self {
        CACHE.with_borrow_mut(|cache| {
            if let Some(id) = cache.map.get(text) {
                return Self(*id);
            }
            let mut table = TABLE.lock().expect("symbol table");
            let (id, text) = if let Some((k, id)) = table.map.get_key_value(text) {
                (*id, *k)
            } else {
                let id = u32::try_from(table.list.len()).expect("too many symbols");
                let text: &'static str = Box::leak(text.into());
                table.list.push(text);
                table.map.insert(text, id);
                (id, text)
            };
            cache.map.insert(text, id);
            Self(id)
        })
    }

    /// The text.
    pub fn as_str(self) -> &'static str {
        CACHE.with_borrow_mut(|cache| {
            if let Some(text) = cache.list.get(self.0 as usize) {
                return *text;
            }
            let table = TABLE.lock().expect("symbol table");
            let from = cache.list.len();
            cache.list.extend_from_slice(&table.list[from..]);
            cache.list[self.0 as usize]
        })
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
}
