//! Expressions as the question sees them.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use mosaic_base::Symbol;
use mosaic_ir::types::{Dim, IntTy, Ty};

use super::constant::{Number, fold};
use crate::hash::Map;

/// The operation of `[a, b]`, a list with these items.
pub(crate) const ITEMS: &str = "[,]";

/// What stands behind it in the name of an operation isn't written in messages.
pub(crate) const HIDDEN: char = '\0';

/// The operations of `a..<b` and `a..b`, lists of all numbers from the first one on.
pub(crate) const RANGE: &str = "[..<]";
pub(crate) const RANGE_WITH_END: &str = "[..]";

/// Functions of the library that give a list whose count follows from what they get: [`Terms::count`] knows how.
pub(crate) const COUNTED: [&str; 12] = [
    "List.concat",
    "List.drop",
    "List.enumerated",
    "List.filled",
    "List.map",
    "List.part",
    "List.reversed",
    "List.slice",
    "List.sorted",
    "List.sorted_with",
    "List.take",
    "List.zip",
];

/// Counts are added and subtracted in this kind, which holds every result. A result that may not fit into its kind proves nothing.
pub(super) const LONG: Kind = Kind::Int(IntTy::I64);

/// How many operations [`Terms::count`] looks into, one inside of the other.
const DEEPEST_COUNT: usize = 200;

/// An expression. Equal expressions of one [`Terms`] are the same `Term`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Term(pub(super) u32);

/// A refinement type of one [`Terms`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Refinement(pub(super) u32);

/// What the values of an expression are, as far as arithmetic is concerned.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    /// `true` or `false`.
    Bool,
    /// Whole numbers in the range of the type. Arithmetic on them is exact and stops outside of the range.
    Int(IntTy),
    /// Characters, ordered by their numbers.
    Char,
    /// `float` and dimensions stored as one: any number, or NaN.
    Float,
    /// `float32`
    Float32,
    /// `ByteSize`: never NaN.
    Bytes,
    /// Anything else. Only its parts and functions of it can be numbers.
    Other,
}

impl Kind {
    /// The kind of a type that isn't a refinement type; those have the kind of their base.
    pub fn of(ty: &Ty) -> Self {
        match ty {
            Ty::Bool => Self::Bool,
            Ty::Char => Self::Char,
            Ty::Int(int) => Self::Int(*int),
            Ty::Dim(Dim::Bytes) => Self::Bytes,
            Ty::Float32 => Self::Float32,
            Ty::Float | Ty::Dim(_) => Self::Float,
            _ => Self::Other,
        }
    }

    /// Whether values are compared as numbers.
    pub fn is_number(self) -> bool {
        !matches!(self, Self::Bool | Self::Other)
    }

    /// Whether values can be NaN and infinite.
    pub(super) fn is_float(self) -> bool {
        matches!(self, Self::Float | Self::Float32)
    }

    /// Whether values are whole numbers with exact arithmetic.
    pub(super) fn is_whole(self) -> bool {
        matches!(self, Self::Int(_) | Self::Char)
    }

    /// Whether a whole number is a value of the type.
    pub(super) fn contains(self, value: i128) -> bool {
        let (least, greatest) = match self {
            Self::Bytes => IntTy::I64.range(),
            _ => self.whole_range().unwrap_or((0, -1)),
        };
        (least..=greatest).contains(&value)
    }

    /// Whether each value of the type is one of the other type, exactly.
    fn fits_in(self, other: Self) -> bool {
        let range = match self {
            Self::Bytes => Some(IntTy::I64.range()),
            _ => self.whole_range(),
        };
        let exact = |most: i128| range.is_some_and(|(low, high)| -most <= low && high <= most);
        match other {
            Self::Float => self == Self::Float32 || exact(1 << 53),
            Self::Float32 => exact(1 << 24),
            _ => range.is_some_and(|(low, high)| other.contains(low) && other.contains(high)),
        }
    }

    /// How a conversion to the type is written.
    fn name(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Int(int) => int.name(),
            Self::Char => "char",
            Self::Float => "float",
            Self::Float32 => "float32",
            Self::Bytes => "ByteSize",
            Self::Other => "",
        }
    }

    /// The least and greatest value of whole numbers.
    pub(super) fn whole_range(self) -> Option<(i128, i128)> {
        match self {
            Self::Int(int) => Some(int.range()),
            Self::Char => Some((0, 0x10_ffff)),
            _ => None,
        }
    }
}

/// When the value behind a name can change, and so when facts about it end.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Stability {
    /// Never: `let`, parameters, items of loops, names in patterns, constants.
    Fixed,
    /// Where it is assigned: `var`, and `self` in a mutating function.
    Variable,
    /// Where it is assigned, at calls with effects and at `await`: states of components and services.
    State,
    /// At calls with effects and at `await`: properties. What a component assigns itself doesn't change them.
    Given,
    /// Whenever some state can change: computed values, contexts.
    Derived,
}

impl Stability {
    /// Whether something that has effects can change it.
    pub(super) fn follows_states(self) -> bool {
        matches!(self, Self::State | Self::Given | Self::Derived)
    }
}

/// A comparison.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(missing_docs)]
pub enum Compare {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl Compare {
    /// As written.
    pub fn text(self) -> &'static str {
        match self {
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
        }
    }

    /// The same comparison with the sides exchanged.
    pub(super) fn flipped(self) -> Self {
        match self {
            Self::Eq | Self::Ne => self,
            Self::Lt => Self::Gt,
            Self::Le => Self::Ge,
            Self::Gt => Self::Lt,
            Self::Ge => Self::Le,
        }
    }

    /// The one that holds for numbers if this one doesn't.
    pub(super) fn negated(self) -> Self {
        match self {
            Self::Eq => Self::Ne,
            Self::Ne => Self::Eq,
            Self::Lt => Self::Ge,
            Self::Le => Self::Gt,
            Self::Gt => Self::Le,
            Self::Ge => Self::Lt,
        }
    }

    /// Whether `order` of the left side to the right one makes it true. `None` if a side is NaN.
    pub(super) fn holds(self, order: Option<Ordering>) -> bool {
        match (self, order) {
            (Self::Ne, None) => true,
            (_, None) => false,
            (Self::Eq, Some(order)) => order.is_eq(),
            (Self::Ne, Some(order)) => order.is_ne(),
            (Self::Lt, Some(order)) => order.is_lt(),
            (Self::Le, Some(order)) => order.is_le(),
            (Self::Gt, Some(order)) => order.is_gt(),
            (Self::Ge, Some(order)) => order.is_ge(),
        }
    }
}

/// Arithmetic. On whole numbers it has its exact meaning.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Arith {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum Node {
    Bool(bool),
    Whole(i128),
    /// By its bits.
    Float(u64),
    /// Declared by the program; the number tells names with the same text apart.
    Name(u32),
    /// An operation that isn't looked into, and its operands.
    Unknown(Symbol, Box<[Term]>),
    /// The number of items or characters.
    Count(Term),
    /// The same number as another type.
    Convert(Term),
    /// `-x`
    Neg(Term),
    /// The distance of a float from 0. That of a whole number is a [`Node::Max`].
    Abs(Term),
    Arith(Arith, [Term; 2]),
    Min([Term; 2]),
    Max([Term; 2]),
    /// Both sides have the same kind, a number or `bool`. Never [`Compare::Ne`].
    Compare(Compare, [Term; 2]),
    Not(Term),
    And([Term; 2]),
    Or([Term; 2]),
    If([Term; 3]),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) struct Info {
    pub node: Node,
    pub kind: Kind,
    /// The refinement type of a name or unknown value.
    pub refinement: Option<Refinement>,
}

#[derive(Clone, Debug)]
pub(super) struct NameInfo {
    pub text: Symbol,
    pub stability: Stability,
    /// For what is derived: the names of the states that it is made of, if they are known.
    pub reads: Option<Box<[Symbol]>>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct RefinementInfo {
    base: Option<Refinement>,
    subject: Term,
    condition: Term,
    /// Whether the type has values, once that was asked.
    pub possible: Option<bool>,
}

/// All expressions of a body or a program.
#[derive(Clone, Default, Debug)]
pub struct Terms {
    pub(super) infos: Vec<Info>,
    ids: Map<Info, Term>,
    /// For each term, a bit for each name in it, by its number modulo 64.
    pub(super) masks: Vec<u64>,
    pub(super) names: Vec<NameInfo>,
    pub(super) refinements: Vec<RefinementInfo>,
    pub(super) states: Option<Term>,
    results: HashSet<Term>,
    /// The counts of lists that were asked for.
    counts: HashMap<Term, Term>,
    /// For the numbers of facts about counts, those of the facts that each was worked out from.
    origins: HashMap<u32, [Option<u32>; 2]>,
    facts: u32,
}

/// Building expressions.
impl Terms {
    /// Without expressions.
    pub fn new() -> Self {
        Self::default()
    }

    /// `true` or `false`.
    pub fn bool(&mut self, value: bool) -> Term {
        self.add(Node::Bool(value), Kind::Bool, None)
    }

    /// A constant whole number as an `int`; its type matters only for the results of operations.
    pub fn int(&mut self, value: i128) -> Term {
        self.whole(value, Kind::Int(IntTy::I32))
    }

    /// A constant whole number of a kind: an integer, a `char`, or a number of bytes.
    pub fn whole(&mut self, value: i128, kind: Kind) -> Term {
        self.add(Node::Whole(value), kind, None)
    }

    /// A constant `float` or dimension.
    pub fn float(&mut self, value: f64) -> Term {
        self.real(value, Kind::Float)
    }

    pub(super) fn real(&mut self, value: f64, kind: Kind) -> Term {
        // All NaN are one value. The zeros are equal, but `1.0 / x` tells them apart.
        let value = if value.is_nan() { f64::NAN } else { value };
        self.add(Node::Float(value.to_bits()), kind, None)
    }

    /// A new name of the program, or a new meaning of the same name. `refinement` is its type, if that is one; its
    /// condition is then known wherever the name occurs.
    pub fn declare(
        &mut self,
        text: impl Into<Symbol>,
        kind: Kind,
        stability: Stability,
        refinement: Option<Refinement>,
    ) -> Term {
        let name = self.names.len() as u32;
        let text = text.into();
        self.names.push(NameInfo {
            text,
            stability,
            reads: None,
        });
        self.add(Node::Name(name), kind, refinement)
    }

    /// Something derived is made of these states and of no other one, so an assignment to another one doesn't change it.
    pub fn made_of(&mut self, term: Term, states: Vec<Symbol>) {
        if let Node::Name(name) = self.node(term) {
            let name = *name as usize;
            self.names[name].reads = Some(states.into());
        }
    }

    /// The value of a pure expression that arithmetic can't look into: a field, an item, a call. The same operation
    /// with the same operands is the same value.
    ///
    /// `operation` is also how the value is written in messages: `.volume` after its operand, `[]` for an index, and
    /// otherwise the name of a function. What tells two apart that are written the same stands behind [`HIDDEN`]. An expression that reads states without naming them, such as a call of a
    /// function of a component, has [`Terms::states`] as one more operand.
    pub fn unknown(
        &mut self,
        operation: impl Into<Symbol>,
        operands: &[Term],
        kind: Kind,
        refinement: Option<Refinement>,
    ) -> Term {
        self.add(
            Node::Unknown(operation.into(), operands.into()),
            kind,
            refinement,
        )
    }

    /// Says that a value is what some function gives back. Not every number of its kind has to be possible then, so no example uses one.
    pub fn is_given_back(&mut self, term: Term) {
        self.results.insert(term);
    }

    /// Whether a function gives this back.
    pub(crate) fn is_result(&self, term: Term) -> bool {
        self.results.contains(&term)
    }

    /// The value of an expression that isn't pure: a new one at each evaluation.
    pub fn fresh(&mut self, kind: Kind, refinement: Option<Refinement>) -> Term {
        self.declare("", kind, Stability::Fixed, refinement)
    }

    /// An operand that stands for all states of the program at this moment.
    pub fn states(&mut self) -> Term {
        if let Some(states) = self.states {
            return states;
        }
        let states = self.declare("", Kind::Other, Stability::Derived, None);
        self.states = Some(states);
        states
    }

    /// The number of items of a collection, or of characters of a text.
    pub fn count(&mut self, of: Term) -> Term {
        self.count_within(of, 0)
    }

    fn count_within(&mut self, of: Term, depth: usize) -> Term {
        let Node::Unknown(operation, operands) = self.node(of) else {
            return self.count_as_it_is(of);
        };
        if let Some(count) = self.counts.get(&of) {
            return *count;
        }
        if depth == DEEPEST_COUNT {
            return self.count_as_it_is(of);
        }
        let (operation, operands) = (*operation, operands.clone());
        let inside = |terms: &mut Self, list: Term| {
            let count = terms.count_within(list, depth + 1);
            terms.convert(count, LONG)
        };
        let count = match (operation.as_str(), &operands[..]) {
            (ITEMS, items) => self.int(items.len() as i128),
            // It gives an empty list for a number below 0.
            ("List.filled", [count, ..]) => {
                let none = self.int(0);
                self.max(*count, none)
            }
            ("if", [condition, then, other]) => {
                let (then, other) = (inside(self, *then), inside(self, *other));
                self.choose(*condition, then, other)
            }
            ("List.concat", [a, b]) => {
                let (a, b) = (inside(self, *a), inside(self, *b));
                self.plus(a, b, LONG)
            }
            ("List.zip", [a, b]) => {
                let (a, b) = (inside(self, *a), inside(self, *b));
                self.min(a, b)
            }
            ("List.take", [list, to]) => {
                let (count, start) = (inside(self, *list), self.int(0));
                self.count_between(count, start, Some(*to))
            }
            ("List.drop" | "List.slice", [list, from]) => {
                let count = inside(self, *list);
                self.count_between(count, *from, None)
            }
            ("List.slice", [list, from, to]) => {
                let count = inside(self, *list);
                self.count_between(count, *from, Some(*to))
            }
            // Unlike `slice`, it stops if the list doesn't have all of them.
            ("List.part", [_, from, to]) => self.distance(*from, *to),
            (RANGE | RANGE_WITH_END, [from, to]) => {
                let (none, one) = (self.whole(0, LONG), self.whole(1, LONG));
                let mut count = self.distance(*from, *to);
                if operation.as_str() == RANGE_WITH_END {
                    count = self.plus(count, one, LONG);
                }
                self.max(count, none)
            }
            (name, [list, ..]) if COUNTED.contains(&name) => self.count_within(*list, depth + 1),
            _ => self.count_as_it_is(of),
        };
        let count = match self.number(count) {
            Some(Number::Whole(count)) => self.int(count),
            _ => count,
        };
        self.counts.insert(of, count);
        count
    }

    fn count_as_it_is(&mut self, of: Term) -> Term {
        self.add(Node::Count(of), Kind::Int(IntTy::I32), None)
    }

    /// How many positions there are from `from` up to but not including `to`, which isn't below it.
    fn distance(&mut self, from: Term, to: Term) -> Term {
        let (from, to) = (self.convert(from, LONG), self.convert(to, LONG));
        self.minus(to, from, LONG)
    }

    /// How many of `count` items there are from `from` up to but not including `to`, after both are moved into 0 to `count`.
    fn count_between(&mut self, count: Term, from: Term, to: Option<Term>) -> Term {
        let none = self.whole(0, LONG);
        let mut inside = |position: Term| {
            let position = self.convert(position, LONG);
            let position = self.max(position, none);
            // A count is never below 0.
            if position == none {
                return none;
            }
            self.min(position, count)
        };
        let from = inside(from);
        let to = to.map_or(count, inside);
        if from == none {
            return to;
        }
        let left = self.minus(to, from, LONG);
        self.max(left, none)
    }

    /// The count of a list with `count` items and those of another one.
    pub(crate) fn count_with(&mut self, count: Term, items: Term) -> Term {
        let more = self.count(items);
        let (count, more) = (self.convert(count, LONG), self.convert(more, LONG));
        self.plus(count, more, LONG)
    }

    /// `count + more`, without a sum in the sum for each number that is added.
    pub(crate) fn count_and(&mut self, count: Term, more: i128) -> Term {
        let count = self.convert(count, LONG);
        let (count, more) = match *self.node(count) {
            Node::Arith(Arith::Add, [rest, last]) => match self.number(last) {
                Some(Number::Whole(last)) => (rest, last + more),
                _ => (count, more),
            },
            _ => (count, more),
        };
        let more = self.whole(more, LONG);
        self.plus(count, more, LONG)
    }

    /// The same number as a value of another type, by a conversion that is written or not. If the types say that it
    /// loses nothing, everything that is known about the number stays known; otherwise the result is an unknown value.
    pub fn convert(&mut self, value: Term, kind: Kind) -> Term {
        let from = self.kind(value);
        if from == kind || !from.is_number() || !kind.is_number() {
            return value;
        }
        match *self.node(value) {
            Node::Whole(n) if kind == Kind::Float32 => self.real(f64::from(n as f32), kind),
            Node::Whole(n) if kind == Kind::Float => self.real(n as f64, kind),
            Node::Whole(n) if kind.contains(n) => self.whole(n, kind),
            Node::Float(bits) if kind == Kind::Float => self.real(f64::from_bits(bits), kind),
            Node::Float(bits) if kind == Kind::Float32 => {
                self.real(f64::from(f64::from_bits(bits) as f32), kind)
            }
            Node::Convert(inner) if self.kind(inner).fits_in(kind) => self.convert(inner, kind),
            _ if from.fits_in(kind) => self.add(Node::Convert(value), kind, None),
            _ => self.unknown(kind.name(), &[value], kind, None),
        }
    }

    /// `a + b`, with a result of this kind.
    pub fn plus(&mut self, a: Term, b: Term, kind: Kind) -> Term {
        self.arith(Arith::Add, a, b, kind)
    }

    /// `a - b`
    pub fn minus(&mut self, a: Term, b: Term, kind: Kind) -> Term {
        self.arith(Arith::Sub, a, b, kind)
    }

    /// `a * b`
    pub fn times(&mut self, a: Term, b: Term, kind: Kind) -> Term {
        self.arith(Arith::Mul, a, b, kind)
    }

    /// `a / b`
    pub fn over(&mut self, a: Term, b: Term, kind: Kind) -> Term {
        self.arith(Arith::Div, a, b, kind)
    }

    /// `a % b`
    pub fn rem(&mut self, a: Term, b: Term, kind: Kind) -> Term {
        self.arith(Arith::Rem, a, b, kind)
    }

    /// `-a`
    pub fn neg(&mut self, a: Term, kind: Kind) -> Term {
        match self.number(a) {
            Some(Number::Float(value)) => self.real(-value, kind),
            Some(Number::Whole(value)) if kind.contains(-value) => self.whole(-value, kind),
            _ => self.add(Node::Neg(a), kind, None),
        }
    }

    /// `a.abs()`, with a result of the kind of `a`.
    pub fn abs(&mut self, a: Term) -> Term {
        let kind = self.kind(a);
        match self.number(a) {
            Some(Number::Float(value)) => self.real(value.abs(), kind),
            Some(Number::Whole(value)) if value >= 0 => a,
            _ if kind.is_whole() => {
                let negative = self.neg(a, kind);
                self.max(a, negative)
            }
            _ => self.add(Node::Abs(a), kind, None),
        }
    }

    /// `min(a, b)`. Both have the same kind.
    pub fn min(&mut self, a: Term, b: Term) -> Term {
        self.extreme(a, b, false)
    }

    /// `max(a, b)`. Both have the same kind.
    pub fn max(&mut self, a: Term, b: Term) -> Term {
        self.extreme(a, b, true)
    }

    /// `clamp(value, low, high)`, which is `max(low, min(value, high))`.
    pub fn clamp(&mut self, value: Term, low: Term, high: Term) -> Term {
        let below = self.min(value, high);
        self.max(low, below)
    }

    /// `a == b`, `a < b`, …
    pub fn compare(&mut self, how: Compare, a: Term, b: Term) -> Term {
        // `a != b` is always `!(a == b)`, so there is no [`Compare::Ne`] in a [`Node`].
        if how == Compare::Ne {
            let equal = self.compare(Compare::Eq, a, b);
            return self.not(equal);
        }
        let (left, right) = (self.kind(a), self.kind(b));
        if left == Kind::Bool && right == Kind::Bool {
            return self.compare_bools(how, a, b);
        }
        if !left.is_number() || !right.is_number() {
            return self.unknown(how.text(), &[a, b], Kind::Bool, None);
        }
        let (a, b) = self.same_kind(a, b);
        if let (Some(x), Some(y)) = (self.number(a), self.number(b)) {
            return self.bool(how.holds(x.compare(&y)));
        }
        self.add(Node::Compare(how, [a, b]), Kind::Bool, None)
    }

    /// `!a`
    pub fn not(&mut self, a: Term) -> Term {
        match *self.node(a) {
            Node::Bool(value) => self.bool(!value),
            Node::Not(inner) => inner,
            _ => self.add(Node::Not(a), Kind::Bool, None),
        }
    }

    /// `a && b`
    pub fn and(&mut self, a: Term, b: Term) -> Term {
        match (self.node(a), self.node(b)) {
            (Node::Bool(false), _) | (_, Node::Bool(true)) => a,
            (Node::Bool(true), _) => b,
            _ => self.add(Node::And([a, b]), Kind::Bool, None),
        }
    }

    /// `a || b`
    pub fn or(&mut self, a: Term, b: Term) -> Term {
        match (self.node(a), self.node(b)) {
            (Node::Bool(true), _) | (_, Node::Bool(false)) => a,
            (Node::Bool(false), _) => b,
            _ => self.add(Node::Or([a, b]), Kind::Bool, None),
        }
    }

    /// `if condition { then } else { other }`, for numbers and `bool`. Both sides have the same kind.
    pub fn choose(&mut self, condition: Term, then: Term, other: Term) -> Term {
        match self.node(condition) {
            Node::Bool(true) => return then,
            Node::Bool(false) => return other,
            _ => {}
        }
        let (then, other) = if self.kind(then).is_number() && self.kind(other).is_number() {
            self.same_kind(then, other)
        } else {
            (then, other)
        };
        let kind = self.kind(then);
        if kind == Kind::Other || kind != self.kind(other) {
            return self.unknown("if", &[condition, then, other], kind, None);
        }
        self.add(Node::If([condition, then, other]), kind, None)
    }

    /// `self` in the condition of a refinement type that is about to be declared, whose base has this kind.
    pub fn subject(&mut self, kind: Kind) -> Term {
        self.declare("self", kind, Stability::Fixed, None)
    }

    /// Declares a refinement type: its base, if that is a refinement type too, and its condition about `subject`.
    pub fn refinement(
        &mut self,
        base: Option<Refinement>,
        subject: Term,
        condition: Term,
    ) -> Refinement {
        self.refinements.push(RefinementInfo {
            base,
            subject,
            condition,
            possible: None,
        });
        Refinement(self.refinements.len() as u32 - 1)
    }

    /// The kind of the values of a refinement type.
    pub fn refinement_kind(&self, of: Refinement) -> Kind {
        self.kind(self.refinements[of.0 as usize].subject)
    }

    /// The condition of a refinement type for a value, with those of its bases.
    pub fn condition(&mut self, of: Refinement, value: Term) -> Term {
        let mut result = self.bool(true);
        let mut next = Some(of);
        while let Some(refinement) = next {
            let RefinementInfo {
                base,
                subject,
                condition,
                ..
            } = self.refinements[refinement.0 as usize];
            let value = self.convert(value, self.kind(subject));
            let one = self.replace(&[condition], &HashMap::from([(subject, value)]))[0];
            result = self.and(one, result);
            next = base;
        }
        result
    }

    fn arith(&mut self, op: Arith, a: Term, b: Term, kind: Kind) -> Term {
        if let (Some(x), Some(y)) = (self.number(a), self.number(b)) {
            match fold(op, x, y, kind) {
                Some(Number::Whole(value)) => return self.whole(value, kind),
                Some(Number::Float(value)) => return self.real(value, kind),
                None => {}
            }
        }
        self.add(Node::Arith(op, [a, b]), kind, None)
    }

    fn extreme(&mut self, a: Term, b: Term, largest: bool) -> Term {
        let (a, b) = self.same_kind(a, b);
        let kind = self.kind(a);
        if !kind.is_number() {
            let name = if largest { "max" } else { "min" };
            return self.unknown(name, &[a, b], kind, None);
        }
        if a == b {
            return a;
        }
        // Which of two zeros it is isn't said here.
        if let (Some(x), Some(y)) = (self.number(a), self.number(b))
            && x.compare(&y) != Some(Ordering::Equal)
        {
            return if x.is_above(&y) == largest { a } else { b };
        }
        let node = if largest { Node::Max } else { Node::Min };
        self.add(node([a, b]), kind, None)
    }

    fn compare_bools(&mut self, how: Compare, a: Term, b: Term) -> Term {
        if let (Node::Bool(x), Node::Bool(y)) = (self.node(a), self.node(b)) {
            let value = how.holds(Some(x.cmp(y)));
            return self.bool(value);
        }
        self.add(Node::Compare(how, [a, b]), Kind::Bool, None)
    }

    /// Whole numbers become floats next to one.
    fn same_kind(&mut self, a: Term, b: Term) -> (Term, Term) {
        let (left, right) = (self.kind(a), self.kind(b));
        if left.is_float() && right.is_whole() {
            (a, self.convert(b, left))
        } else if right.is_float() && left.is_whole() {
            (self.convert(a, right), b)
        } else {
            (a, b)
        }
    }

    fn add(&mut self, node: Node, kind: Kind, refinement: Option<Refinement>) -> Term {
        let info = Info {
            node,
            kind,
            refinement,
        };
        if let Some(term) = self.ids.get(&info) {
            return *term;
        }
        let term = Term(self.infos.len() as u32);
        let mut mask = 0;
        if let Node::Name(name) = info.node {
            mask = Self::bit(name);
        }
        for operand in operands(&info.node) {
            mask |= self.mask(*operand);
        }
        self.masks.push(mask);
        self.infos.push(info.clone());
        self.ids.insert(info, term);
        term
    }

    /// The same operation with other operands, simplified again.
    fn rebuild(&mut self, term: Term, with: &[Term]) -> Term {
        let Info {
            node,
            kind,
            refinement,
        } = self.info(term).clone();
        match (node, with) {
            (Node::Unknown(operation, _), _) => self.unknown(operation, with, kind, refinement),
            (Node::Count(_), [a]) => self.count(*a),
            (Node::Convert(_), [a]) => self.convert(*a, kind),
            (Node::Neg(_), [a]) => self.neg(*a, kind),
            (Node::Abs(_), [a]) => self.abs(*a),
            (Node::Not(_), [a]) => self.not(*a),
            (Node::Arith(op, _), [a, b]) => self.arith(op, *a, *b, kind),
            (Node::Min(_), [a, b]) => self.min(*a, *b),
            (Node::Max(_), [a, b]) => self.max(*a, *b),
            (Node::Compare(how, _), [a, b]) => self.compare(how, *a, *b),
            (Node::And(_), [a, b]) => self.and(*a, *b),
            (Node::Or(_), [a, b]) => self.or(*a, *b),
            (Node::If(_), [a, b, c]) => self.choose(*a, *b, *c),
            _ => term,
        }
    }

    /// Some terms with others in place of their parts. What is put in can contain more to replace, but not itself.
    pub(super) fn replace(&mut self, roots: &[Term], with: &HashMap<Term, Term>) -> Vec<Term> {
        let mut done: HashMap<Term, Term> = HashMap::new();
        let mut open: Vec<Term> = roots.to_vec();
        let mut operands: Vec<Term> = Vec::new();
        while let Some(&term) = open.last() {
            if done.contains_key(&term) {
                open.pop();
                continue;
            }
            let waiting = open.len();
            // First a part is made anew from its own parts, because what is replaced can be a path such as `x.size`
            // that is written through another name.
            open.extend(
                self.operands(term)
                    .iter()
                    .filter(|part| !done.contains_key(part)),
            );
            if open.len() > waiting {
                continue;
            }
            operands.clear();
            operands.extend(self.operands(term).iter().map(|part| done[part]));
            let new = if operands == self.operands(term) {
                term
            } else {
                self.rebuild(term, &operands)
            };
            match with.get(&new).or_else(|| with.get(&term)) {
                Some(&value) if value != new => match done.get(&value) {
                    Some(&value) => {
                        done.insert(term, value);
                    }
                    None => {
                        open.push(value);
                        continue;
                    }
                },
                _ => {
                    done.insert(term, new);
                }
            }
            open.pop();
        }
        roots.iter().map(|root| done[root]).collect()
    }

    /// The fact with the number `fact` was worked out from others.
    pub(super) fn comes_from(&mut self, fact: u32, from: [Option<u32>; 2]) {
        self.origins.insert(fact, from);
    }

    /// The numbers of the facts that another one was worked out from.
    pub(super) fn origins(&self, fact: u32) -> impl Iterator<Item = u32> {
        let from = self.origins.get(&fact).copied();
        from.unwrap_or_default().into_iter().flatten()
    }

    /// A number for a new fact.
    pub(super) fn next_fact(&mut self) -> u32 {
        self.facts += 1;
        self.facts
    }
}

/// The operands of an operation.
pub(super) fn operands(node: &Node) -> &[Term] {
    match node {
        Node::Bool(_) | Node::Whole(_) | Node::Float(_) | Node::Name(_) => &[],
        Node::Unknown(_, operands) => operands,
        Node::Count(a) | Node::Convert(a) | Node::Neg(a) | Node::Abs(a) | Node::Not(a) => {
            std::slice::from_ref(a)
        }
        Node::Arith(_, pair)
        | Node::Min(pair)
        | Node::Max(pair)
        | Node::Compare(_, pair)
        | Node::And(pair)
        | Node::Or(pair) => pair,
        Node::If(parts) => parts,
    }
}
