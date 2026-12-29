//! Programs that are all about facts: a condition says that a value fits a refinement type, something changes behind it, and then the
//! type is asked for.
//!
//! The other generators know what a program prints. This one doesn't. A program is right if every value of a refinement type fits its
//! condition, and [`judge`] finds that out by running the program with the check of the interpreter. So whatever the checker lets through
//! is tested, and what it refuses is no mistake, except where the specification says that something is known.
//!
//! The rules for what is known and what ends it are those of the section "What is known" in chapter 4, without what the checker doesn't see
//! yet (`tests/facts/refused.txt`). They only say how likely it is that the checker takes a program: most values that are asked for are
//! known, and some were known until something may have changed them. The latter find the mistakes.

mod expr;
#[cfg(feature = "interp")]
pub mod judge;
mod known;
mod places;
mod stmt;
mod views;
mod write;

use std::fmt;
use std::ops::Range;

/// A program and the values in it that must fit a refinement type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// The text of its only file.
    pub text: String,
    /// The values, in the order of the text.
    pub asks: Vec<Ask>,
}

/// A value that must fit a refinement type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    /// Where it is in the text.
    pub at: Range<usize>,
    /// In which ways it may have changed since its condition was known, or nothing if the specification says that it is still known.
    pub doubt: Option<Ways>,
    /// Whether a later part of the same expression changes it. It is still known, but only for who looks at the parts in their order.
    pub is_early: bool,
}

macro_rules! ways {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {
        /// Ways to change something behind the checker's back. A program may be written without some of them: then it asks for another
        /// value where one of these is needed, and is the same everywhere else.
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct Ways { $($(#[$doc])* pub $name: bool),* }

        impl Ways {
            /// All of them.
            pub const ALL: Self = Self { $($name: true),* };

            /// None, which leaves changes in statements of their own.
            pub const NONE: Self = Self { $($name: false),* };

            /// Their names.
            pub const NAMES: &[&str] = &[$(stringify!($name)),*];

            /// Switches one on or off by its name. Says whether there is one.
            pub fn set(&mut self, name: &str, on: bool) -> bool {
                match name {
                    $(stringify!($name) => self.$name = on,)*
                    _ => return false,
                }
                true
            }

            /// Those that are in one of the two.
            pub fn or(self, other: Self) -> Self {
                Self { $($name: self.$name || other.$name),* }
            }

            /// Whether all of these are in it.
            pub fn has(self, all: Self) -> bool {
                $((self.$name || !all.$name))&&*
            }
        }

        impl fmt::Display for Ways {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let all = [$((stringify!($name), self.$name)),*];
                let names: Vec<&str> = all.iter().filter(|(_, is_in)| *is_in).map(|(name, _)| *name).collect();
                f.write_str(if names.is_empty() { "nothing hidden" } else { "" })?;
                f.write_str(&names.join(" + "))
            }
        }
    };
}

ways! {
    /// A later part of an expression changes what an earlier part of it has tested or read: `t.left < 10 && t.refill()`, or
    /// `let (before, _) = (t.left, t.refill())`.
    same_expression,
    /// A condition, or another part that doesn't always run, changes what was known before it: `if t.refill() { … }`.
    conditions,
    /// A part of an expression changes what a later one asks for: `go(t.refill(), t.left)`.
    arguments,
    /// The body of a loop or a `defer` changes a state by a lambda or a function, so its text assigns nothing.
    hidden_in_loops,
    /// Something changes what the ends of a `for` or its list are made of.
    ends_of_loops,
    /// An assignment to a place changes where that place is: `t[t[0]] = 1`.
    own_index,
    /// A function value is called twice, and reads a state that has changed in between.
    function_values,
    /// The same, but the function value is handed to a function, or is in a struct whose own function or function of a trait calls it. Or a
    /// function that changes a state is handed on in one of these ways.
    handed_on,
    /// A function of the component changes a state by another function under another name: `let act = clear; act()`.
    other_names,
    /// Another function with the same name is called: `n.pick(x: 1)` and `n.pick(y: 1)`.
    same_names,
    /// A function of a trait, which the base type has, gives a `Self`.
    traits,
    /// `clamp` gets a number that is none, and has only one end.
    clamps,
    /// The code of `exit` runs once more when its view leaves, because the `if` around it doesn't hold any more. The handler of `disappear`
    /// runs then too.
    exits,
    /// A handler waits, and what it knew has changed when it goes on.
    waits,
    /// A function gives views, or a lambda does for a component, and its parameter gets another value while they are there.
    view_functions,
    /// The same with a component and its property. Or all code is in such a component, whose events ask its owner to change something.
    properties,
    /// A handler changes a state and then reads a `let` of the view, which keeps what the views were updated with last.
    view_names,
    /// While the views are updated, a state is changed before what follows in the same block: by the handler of `disappear`, by the
    /// `defer` of a `mount`, or by an async function that starts then.
    during_updates,
}

/// The program of a seed, with only these ways.
pub fn program(seed: u64, ways: Ways) -> Written {
    write::program(seed, ways)
}
