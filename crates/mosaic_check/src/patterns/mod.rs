//! Which matches are complete, and which arms are reached.
//!
//! This is *Which matches are complete* in chapter 5 of the specification. The checker resolves the patterns of a
//! `match` to [`Pat`]s, tells through [`Shapes`] how the values of a type are made, and gets a [`Coverage`]:
//!
//! ```
//! use mosaic_base::{FileId, Span};
//! use mosaic_check::patterns::{Arm, Case, Pat, PatKind, Shape, check};
//!
//! #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
//! enum Ty { Load, Int }
//!
//! // enum Load { case loading  case ready(int) }
//! let mut shapes = |ty: Ty| match ty {
//!     Ty::Load => Shape::Enum(vec![
//!         Case { name: "loading".into(), payload: vec![] },
//!         Case { name: "ready".into(), payload: vec![(None, Ty::Int)] },
//!     ]),
//!     Ty::Int => Shape::int(),
//! };
//! let at = Span::new(FileId(0), 0, 0);
//! let zero = Pat::new(at, PatKind::Whole(0));
//! // match load { case ready(0) => … }
//! let arms = [Arm { pattern: Pat::new(at, PatKind::Case(1, Some(vec![zero]))), guarded: false }];
//!
//! let coverage = check(&mut shapes, Ty::Load, &arms);
//! let missing: Vec<&str> = coverage.missing.iter().map(|m| &*m.pattern).collect();
//! assert_eq!(missing, ["loading", "ready(_)"]);
//! assert_eq!(coverage.missing[1].example, "ready(1)");
//! ```
//!
//! The same question decides the other rules about patterns: [`is_irrefutable`] for `let`, `for` and `if let`.

mod pieces;
mod table;
#[cfg(test)]
mod tests;
mod write;

use std::hash::Hash;

use mosaic_base::{Span, Symbol};

/// How the values of a type are made. A refinement type has the shape of its base.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Shape<T> {
    /// An enum with its cases. Without cases, also for `never`, there are no values.
    Enum(Vec<Case<T>>),
    /// `T?`
    Optional(T),
    /// `bool`
    Bool,
    /// `(A, B)`
    Tuple(Vec<T>),
    /// An integer type, with its least and greatest value.
    Int(i128, i128),
    /// `char`
    Char,
    /// `float`, `float32`, and dimensions with this unit after a number: `px`, `%`, or empty.
    Float(&'static str),
    /// `ByteSize`
    Bytes,
    /// `string`
    Text,
    /// `Color`
    Color,
    /// Everything else, also structs: only `_` and names match.
    Opaque,
}

impl<T> Shape<T> {
    /// The shape of `int`.
    pub fn int() -> Self {
        Self::Int(i32::MIN.into(), i32::MAX.into())
    }
}

/// A case of an enum, with type arguments put in.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Case<T> {
    /// Its name.
    pub name: Symbol,
    /// The parts of its payload, without parts of type `void`.
    pub payload: Vec<(Option<Symbol>, T)>,
}

/// Tells how the values of types are made. Implemented for closures.
pub trait Shapes<T> {
    /// The shape of a type. It is asked for once for each type.
    fn shape(&mut self, ty: T) -> Shape<T>;
}

impl<T, F: FnMut(T) -> Shape<T>> Shapes<T> for F {
    fn shape(&mut self, ty: T) -> Shape<T> {
        self(ty)
    }
}

/// A pattern whose names are resolved and which fits its type.
#[derive(Clone, PartialEq, Debug)]
pub struct Pat {
    /// Where it is. Unreachable alternatives are reported with it.
    pub span: Span,
    /// What it matches.
    pub kind: PatKind,
}

impl Pat {
    /// Makes a pattern.
    pub fn new(span: Span, kind: PatKind) -> Self {
        Self { span, kind }
    }
}

/// The kinds of [`Pat`].
#[derive(Clone, PartialEq, Debug)]
pub enum PatKind {
    /// Every value: `_`, a name that binds, and patterns that were already reported as wrong.
    Any,
    /// The case at this position, with patterns for its payload if it has parentheses.
    Case(u32, Option<Vec<Pat>>),
    /// `none`
    None,
    /// A present value: every pattern for a `T?` that isn't `_`, `none` or, inside another pattern, a name.
    Some(Box<Pat>),
    /// `true`, `false`
    Bool(bool),
    /// `(a, b)`
    Tuple(Vec<Pat>),
    /// A literal of an integer type, a `char`, or a number of bytes.
    Whole(i128),
    /// `a..b` for these, both ends included.
    WholeRange(i128, i128),
    /// A literal of a `float` or a dimension.
    Float(f64),
    /// `a..b` for these. `exclusive` is `a..<b`.
    FloatRange {
        /// The first value.
        start: f64,
        /// The last one, or the one after it.
        end: f64,
        /// `..<`
        exclusive: bool,
    },
    /// A literal of a `string` or `Color`, as written in Mosaic: `"a"`, `#2bc0de`. Equal values must have equal texts.
    Literal(Symbol),
    /// `a | b`
    Or(Vec<Pat>),
}

/// An arm of a `match`.
#[derive(Clone, PartialEq, Debug)]
pub struct Arm {
    /// Its pattern.
    pub pattern: Pat,
    /// It has a guard, so it covers nothing for sure.
    pub guarded: bool,
}

/// What a list of arms does with the values of a type.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Coverage {
    /// What no arm without a guard matches, in the order of the declaration of the cases. Together these cover
    /// everything that is missing, unless `more` is set. Empty for a complete match.
    pub missing: Vec<Missing>,
    /// There are more missing values than are listed.
    pub more: bool,
    /// What is never reached, in order.
    pub unreachable: Vec<Unreachable>,
}

/// Values that aren't covered.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Missing {
    /// A pattern for them that can stand after `case`, below all other arms: `failed(_)`.
    pub pattern: String,
    /// One such value, or the pattern again if no part of it says more: `failed(3)`.
    pub example: String,
}

/// An arm, or a part of its pattern, that can't match anything that isn't matched before.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unreachable {
    /// Which arm.
    pub arm: usize,
    /// Its pattern, or the alternative that is never reached.
    pub span: Span,
    /// The whole arm is never reached.
    pub whole: bool,
    /// The first earlier arm that alone matches all of it, if there is one.
    pub covered_by: Option<usize>,
    /// Nothing matches it even without the arms before, because a part has a type without values.
    pub impossible: bool,
}

/// Finds out what is missing in a `match` on a value of type `ty`, and what is never reached.
///
/// The work is limited. A `match` that needs more, which takes hundreds of arms that overlap in many parts at once,
/// counts as incomplete, with the pattern `_`.
pub fn check<T: Copy + Eq + Hash>(shapes: &mut dyn Shapes<T>, ty: T, arms: &[Arm]) -> Coverage {
    table::check(shapes, ty, arms)
}

/// Whether a pattern matches every value of its type, as it must in a `let` without `else` and in a `for`, and must
/// not in `if let`.
pub fn is_irrefutable<T: Copy + Eq + Hash>(
    shapes: &mut dyn Shapes<T>,
    ty: T,
    pattern: &Pat,
) -> bool {
    let arm = Arm {
        pattern: pattern.clone(),
        guarded: false,
    };
    check(shapes, ty, &[arm]).missing.is_empty()
}
