//! "Did you mean …?": names that are close to one that wasn't found, and what names from other languages and
//! frameworks are called in Mosaic.
//!
//! ```
//! use mosaic_check::suggest::{Use, foreign, similar};
//!
//! let hint = foreign("onPress", Use::Argument).unwrap();
//! assert_eq!(hint.write, "on click => …");
//!
//! let names = ["title", "subtitle", "cover"];
//! assert_eq!(similar("titel", names), Some("title"));
//! ```
//!
//! What the parser can tell by itself is not here: `null`, `Some(x)`, `new`, tags, and units such as `rem` have their
//! errors and fixes in `mosaic_syntax`.

use mosaic_base::FixStatus;

mod looks;
mod testing;
mod types;
mod values;
mod views;

pub use looks::{font_weight, look_group, look_token, look_value};
pub(crate) use testing::TIME;
pub(crate) use values::{ONLY_CALLED, OWN_THEME};
pub(crate) use views::{DIRECTION, SHOWN};

#[cfg(test)]
mod tests;

/// How a name that wasn't found is used, which decides what it could stand for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Use {
    /// Where a type stands: `x: String`.
    Type,
    /// A component where a view can stand: `VStack { … }`. Also for what else can be called there: `println(…)`.
    Component,
    /// The name of an argument of a component: `onPress: …`, `backgroundColor: …`.
    Argument,
    /// An event after `on`: `on press`.
    Event,
    /// A name that is called or used as a value, without anything before it: `println(…)`, `Math.max(a, b)`.
    Value,
    /// A name after a `.`: `items.length`, `text.toUpperCase()`.
    Member,
    /// A name after a type and a `.`: `int.max`.
    Constant,
    /// A name after a `.` behind something that only a test has: `view.getByText("Save")`, `button.tap()`.
    Tested,
}

/// What a name from elsewhere is called in Mosaic.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Foreign {
    /// The name as it is known elsewhere.
    pub name: &'static str,
    /// What to write in its place. Empty if there is no such single name; then only the hint helps.
    pub write: &'static str,
    /// How sure it is that `write` can replace the name as it stands, and that the rest keeps its meaning. `None` if
    /// more has to change.
    pub fix: Option<FixStatus>,
    /// More about it, as a sentence for a note. Empty if `write` says everything.
    pub hint: &'static str,
}

/// A name that is only called differently, and which nobody gives to something of their own.
const fn same(name: &'static str, write: &'static str) -> Foreign {
    Foreign {
        name,
        write,
        fix: Some(FixStatus::Certain),
        hint: "",
    }
}

/// A name for nearly the same, or one that can also be meant for something of the program that isn't there yet.
const fn like(name: &'static str, write: &'static str) -> Foreign {
    Foreign {
        name,
        write,
        fix: Some(FixStatus::Likely),
        hint: "",
    }
}

/// A name for which something else is written, and why.
const fn near(name: &'static str, write: &'static str, hint: &'static str) -> Foreign {
    Foreign {
        name,
        write,
        fix: None,
        hint,
    }
}

/// A name for which there is nothing to write in its place.
const fn gone(name: &'static str, hint: &'static str) -> Foreign {
    near(name, "", hint)
}

/// What `name` means elsewhere, for a name that Mosaic doesn't know there. Case and `_` or `-` between words don't
/// matter.
///
/// Whether the new name exists at this very place is for the caller to know: not every component has an event `close`.
pub fn foreign(name: &str, used: Use) -> Option<&'static Foreign> {
    foreign_where(name, used, |_| true)
}

/// The same for a name that means several things, such as `items`: the first one that fits, or else the first one.
pub(crate) fn foreign_where(
    name: &str,
    used: Use,
    fits: impl Fn(&str) -> bool,
) -> Option<&'static Foreign> {
    let tables: &[&[Foreign]] = match used {
        Use::Type => &[types::TYPES],
        Use::Component => &[views::COMPONENTS, values::VALUES],
        Use::Argument => &[views::ARGUMENTS],
        Use::Event => &[views::EVENTS],
        Use::Value => &[values::VALUES],
        Use::Member => &[values::MEMBERS],
        Use::Constant => &[values::CONSTANTS, values::MEMBERS],
        Use::Tested => &[testing::MEMBERS, values::MEMBERS],
    };
    let mut entries = tables.iter().copied().flatten();
    let first = entries.clone().find(|entry| same_words(entry.name, name));
    let fitting = entries.find(|entry| same_words(entry.name, name) && fits(entry.write));
    fitting.or(first)
}

/// The closest of some names, if one is close enough to be meant: one that only differs in how its words are joined,
/// then one with a few other letters, then one with the same words in another order.
pub fn similar<'a>(name: &str, known: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let known: Vec<&str> = known.into_iter().filter(|known| *known != name).collect();
    if let Some(found) = known.iter().find(|known| same_words(known, name)) {
        return Some(found);
    }
    if let Some(found) = mosaic_base::diagnostic::closest(name, known.iter().copied()) {
        return Some(found);
    }
    let words = sorted_words(name);
    if words.len() < 2 {
        return None;
    }
    known.into_iter().find(|known| sorted_words(known) == words)
}

/// Puts the names first that have most in common with one that wasn't found: how they begin, and which letters follow each other.
pub fn nearest_first(name: &str, known: &mut [&str]) {
    let pairs = |name: &str| -> Vec<(char, char)> {
        let mut before = '_';
        let pairs = letters(name).map(|c| (std::mem::replace(&mut before, c), c));
        pairs.collect()
    };
    let wanted = pairs(name);
    known.sort_by_cached_key(|known| {
        let pairs = pairs(known);
        let shared = pairs.iter().filter(|pair| wanted.contains(pair)).count();
        std::cmp::Reverse(shared * 1000 / (pairs.len() + wanted.len()).max(1))
    });
}

fn letters(name: &str) -> impl Iterator<Item = char> {
    let letters = name.chars().filter(|c| !matches!(c, '_' | '-'));
    letters.flat_map(char::to_lowercase)
}

pub(crate) fn same_words(a: &str, b: &str) -> bool {
    letters(a).eq(letters(b))
}

/// `backgroundColor` and `color_background` give the same.
fn sorted_words(name: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut before = '_';
    for c in name.chars() {
        let starts = matches!(c, '_' | '-') || c.is_uppercase() && !before.is_uppercase();
        if starts && words.last().is_some_and(|word| !word.is_empty()) {
            words.push(String::new());
        }
        if !matches!(c, '_' | '-') {
            words
                .last_mut()
                .expect("never empty")
                .extend(c.to_lowercase());
        }
        before = c;
    }
    words.sort_unstable();
    words
}
