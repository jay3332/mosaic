//! Names that are found last, when it is known which are needed. Until then a text has marks in their place.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

use super::rules::Classes;
use super::slot::Reading;
use super::view::ViewId;
use super::when::{Marker, What};

/// The number of an [`super::sheet`] entry: what one view adds, which others can add too.
pub(crate) type EntryId = usize;

/// Who has a class or value that the program sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Owner {
    /// The entry that the text belongs to.
    Own,
    /// One that the view has too.
    Entry(EntryId),
    /// Another view.
    View(ViewId),
}

/// Something that gets a name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Symbol {
    /// The class of the entry that the text belongs to.
    Class,
    /// A class that the program switches on.
    Toggle(Owner, What),
    /// A custom property that the program sets.
    Value(Owner, u8, Reading),
    /// A class that one view has and no other, but those that calls make of it.
    View(ViewId),
    /// A custom property for tokens with these texts, one for each mode, and the name of the first of them.
    Token(Vec<String>, String),
    /// The name of `@keyframes` with this in them.
    Keyframes(String),
    /// The elements that are the root of this component.
    Container(Marker),
}

/// The marks around the number of a symbol.
pub(crate) const OPEN: char = '\u{e002}';
pub(crate) const CLOSE: char = '\u{e003}';

#[derive(Default)]
pub(crate) struct Symbols {
    all: RefCell<Vec<Symbol>>,
    numbers: RefCell<HashMap<Symbol, usize>>,
    /// Classes of the layout style sheet that selectors ask for.
    asked: RefCell<BTreeSet<Classes>>,
}

impl Symbols {
    /// The text that stands for a symbol.
    pub fn mark(&self, symbol: Symbol) -> String {
        // Tokens with the same texts are one.
        let key = match &symbol {
            Symbol::Token(texts, _) => Symbol::Token(texts.clone(), String::new()),
            other => other.clone(),
        };
        let mut numbers = self.numbers.borrow_mut();
        let number = *numbers.entry(key).or_insert_with(|| {
            let mut all = self.all.borrow_mut();
            all.push(symbol);
            all.len() - 1
        });
        format!("{OPEN}{number}{CLOSE}")
    }

    /// A class of the layout style sheet as a selector.
    pub fn layout(&self, class: Classes) -> String {
        self.asked.borrow_mut().insert(class);
        class.names().map(|name| format!(".{name}")).collect()
    }

    pub fn asked(&self) -> BTreeSet<Classes> {
        self.asked.borrow().clone()
    }

    pub fn get(&self, number: usize) -> Symbol {
        self.all.borrow()[number].clone()
    }

    /// The numbers of the symbols in a text.
    pub fn numbers(&self, text: &str) -> Vec<usize> {
        let marks = text.split(OPEN).skip(1);
        marks
            .filter_map(|part| part.split(CLOSE).next()?.parse().ok())
            .collect()
    }

    /// The symbols in a text.
    pub fn in_text(&self, text: &str) -> Vec<Symbol> {
        self.numbers(text)
            .into_iter()
            .map(|number| self.get(number))
            .collect()
    }
}

/// A text with something else in place of its marks.
pub(crate) fn replaced(
    text: &str,
    open: char,
    close: char,
    f: &mut dyn FnMut(usize) -> String,
) -> String {
    let mut parts = text.split(open);
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        match part.split_once(close) {
            Some((number, rest)) => {
                out += &f(number.parse().unwrap_or(0));
                out += rest;
            }
            None => out += part,
        }
    }
    out
}
