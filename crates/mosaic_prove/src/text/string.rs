//! What a string is made of, as far as the program says.

use std::fmt;
use std::rc::Rc;

use mosaic_ir::{Dim, const_intrinsics};
use mosaic_solver::{Formula, Rational, Term};

use crate::math::{is_false, is_true};

/// A string.
#[derive(Clone)]
pub struct Text(Rc<Made>);

struct Made {
    kind: Kind,
    /// How many different strings it can be, as far as conditions go.
    leaves: u32,
}

/// What a string is made of.
pub enum Kind {
    /// These characters.
    Const(Rc<str>),
    /// Any characters. The number says which unknown it is.
    Unknown(u32),
    /// One after another, never empty.
    Joined(Vec<Text>),
    /// A number as text.
    Number(Term, Shown),
    /// The first if the condition holds, otherwise the second. The number is how often such a choice is inside of another one.
    Either(Formula, Text, Text, u32),
}

/// How a number is written.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Shown {
    /// An integer.
    Int,
    /// A `float`.
    Float,
    /// A `float32`.
    Float32,
    /// A dimension, with its unit.
    Dim(Dim),
    /// The character with this number.
    Char,
    /// `#rrggbbaa`
    Color,
}

/// Identifies a string that has no alternatives. Equal keys are equal strings.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    /// These characters.
    Const(Rc<str>),
    /// An unknown string.
    Unknown(u32),
    /// Parts.
    Joined(Vec<Key>),
    /// A number.
    Number(Term, Shown),
}

impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind() {
            Kind::Const(s) => write!(f, "{s:?}"),
            Kind::Unknown(id) => write!(f, "text{id}"),
            Kind::Joined(parts) => f.debug_list().entries(parts).finish(),
            Kind::Number(term, _) => write!(f, "{term:?}"),
            Kind::Either(when, a, b, _) => write!(f, "({when:?} ? {a:?} : {b:?})"),
        }
    }
}

impl Text {
    pub(super) fn new(kind: Kind) -> Self {
        let leaves = match &kind {
            Kind::Either(_, a, b, _) => a.leaves().saturating_add(b.leaves()),
            Kind::Joined(parts) => {
                let each = parts.iter().map(Self::leaves);
                each.fold(1, u32::saturating_mul)
            }
            _ => 1,
        };
        Self(Rc::new(Made { kind, leaves }))
    }

    /// The length of [`Self::alternatives`] at most.
    pub fn leaves(&self) -> u32 {
        self.0.leaves
    }

    /// Exactly this string.
    pub fn constant(text: &str) -> Self {
        Self::new(Kind::Const(text.into()))
    }

    /// A number as text.
    pub fn number(value: Term, shown: Shown) -> Self {
        if let Some(text) = value.as_constant().and_then(|v| shown.write(v)) {
            return Self::constant(&text);
        }
        Self::new(Kind::Number(value, shown))
    }

    /// One of two strings.
    pub fn either(when: &Formula, then: Self, otherwise: Self) -> Self {
        if is_true(when) || then.is_same(&otherwise) {
            return then;
        }
        if is_false(when) {
            return otherwise;
        }
        let depth = 1 + then.depth().max(otherwise.depth());
        Self::new(Kind::Either(when.clone(), then, otherwise, depth))
    }

    /// How often one choice is inside of another one.
    pub fn depth(&self) -> u32 {
        match self.kind() {
            Kind::Either(.., depth) => *depth,
            _ => 0,
        }
    }

    /// Strings one after another.
    pub fn joined(parts: impl IntoIterator<Item = Self>) -> Self {
        let mut all: Vec<Self> = Vec::new();
        for part in parts {
            let more = match part.kind() {
                Kind::Joined(parts) => parts.clone(),
                _ => vec![part],
            };
            for part in more {
                if let Some(next) = part.as_const() {
                    if next.is_empty() {
                        continue;
                    }
                    if let Some(before) = all.last().and_then(|t| t.as_const().map(String::from)) {
                        *all.last_mut().expect("there is one") = Self::constant(&(before + next));
                        continue;
                    }
                }
                all.push(part);
            }
        }
        match all.len() {
            0 => Self::constant(""),
            1 => all.remove(0),
            _ => Self::new(Kind::Joined(all)),
        }
    }

    /// What it is made of.
    pub fn kind(&self) -> &Kind {
        &self.0.kind
    }

    /// The characters, if they are known.
    pub fn as_const(&self) -> Option<&str> {
        match self.kind() {
            Kind::Const(text) => Some(text),
            _ => None,
        }
    }

    /// Certainly the same string. `false` says nothing.
    pub fn is_same(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
            || match (self.kind(), other.kind()) {
                (Kind::Const(a), Kind::Const(b)) => a == b,
                (Kind::Unknown(a), Kind::Unknown(b)) => a == b,
                (Kind::Number(a, x), Kind::Number(b, y)) => a == b && x == y,
                (Kind::Joined(a), Kind::Joined(b)) => {
                    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.is_same(b))
                }
                _ => false,
            }
    }

    /// The strings that it can be, each with its condition.
    pub fn alternatives(&self) -> Vec<(Formula, Key)> {
        match self.kind() {
            Kind::Const(text) => vec![(Formula::TRUE, Key::Const(text.clone()))],
            Kind::Unknown(id) => vec![(Formula::TRUE, Key::Unknown(*id))],
            Kind::Number(term, shown) => vec![(Formula::TRUE, Key::Number(term.clone(), *shown))],
            Kind::Either(when, a, b, _) => {
                let mut all = Vec::new();
                for (when, text) in [(when.clone(), a), (!when, b)] {
                    for (inner, key) in text.alternatives() {
                        let both = when.clone() & inner;
                        if !is_false(&both) {
                            all.push((both, key));
                        }
                    }
                }
                all
            }
            Kind::Joined(parts) => {
                let mut all = vec![(Formula::TRUE, Vec::new())];
                for part in parts {
                    let mut next = Vec::new();
                    for (inner, key) in part.alternatives() {
                        for (when, before) in &all {
                            let both = when.clone() & &inner;
                            if !is_false(&both) {
                                let mut keys: Vec<Key> = before.clone();
                                keys.push(key.clone());
                                next.push((both, keys));
                            }
                        }
                    }
                    all = next;
                }
                all.into_iter()
                    .map(|(when, keys)| (when, Key::joined(keys)))
                    .collect()
            }
        }
    }
}

impl Key {
    pub(super) fn joined(parts: Vec<Self>) -> Self {
        let mut all: Vec<Self> = Vec::new();
        for part in parts {
            match (all.last_mut(), &part) {
                (_, Self::Const(text)) if text.is_empty() => {}
                (Some(Self::Const(before)), Self::Const(text)) => {
                    *before = format!("{before}{text}").into();
                }
                _ => all.push(part),
            }
        }
        match all.len() {
            0 => Self::Const("".into()),
            1 => all.remove(0),
            _ => Self::Joined(all),
        }
    }
}

impl Shown {
    /// The number as a program would write it. `None` for something that isn't a value of its kind.
    pub fn write(self, value: &Rational) -> Option<String> {
        Some(match self {
            Self::Int | Self::Dim(Dim::Bytes) => value.to_string(),
            Self::Float => const_intrinsics::float_to_string(value.to_f64()),
            Self::Float32 => const_intrinsics::float32_to_string(value.to_f64() as f32),
            Self::Dim(dim) => const_intrinsics::dimension_to_string(dim, value.to_f64()),
            Self::Char => char::from_u32(value.to_i64()?.try_into().ok()?)?.to_string(),
            Self::Color => const_intrinsics::color_hex(value.to_i64()?.try_into().ok()?),
        })
    }
}
