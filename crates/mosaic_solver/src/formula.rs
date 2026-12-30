//! Boolean combinations of linear comparisons.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::ops::{BitAnd, BitOr, Not};
use std::sync::{Arc, OnceLock};

use crate::index::hash_of;
use crate::rational::Rational;
use crate::term::{BoolVar, Term, Var};

/// How a [`Linear`] compares its term with 0.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Relation {
    /// `term <= 0`
    Le,
    /// `term < 0`
    Lt,
    /// `term == 0`
    Eq,
}

/// A comparison of a linear expression with 0.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Linear {
    /// The left side.
    pub term: Term,
    /// The comparison.
    pub relation: Relation,
    /// The same as a limit of a sum, once it was needed. Hundreds of questions are about the same facts.
    scaled: Once,
}

impl Linear {
    pub(crate) fn scaled(&self) -> &Scaled {
        self.scaled.0.get_or_init(|| Scaled::new(&self.term))
    }
}

/// `term <= 0` as `sum <= limit`, or as `sum >= limit`. The sum has coprime whole coefficients, of which the first is positive.
#[derive(Clone, Debug)]
pub(crate) struct Scaled {
    pub(crate) sum: Arc<[(Var, Rational)]>,
    pub(crate) hash: u64,
    pub(crate) limit: Rational,
    /// What the term was divided by to get the sum. Positive.
    pub(crate) shared: Rational,
    /// It was also negated, so the limit is a lower one.
    pub(crate) is_negated: bool,
}

impl Scaled {
    /// `term` must have variables.
    pub(crate) fn new(term: &Term) -> Self {
        let factors = term.parts().iter().map(|(_, factor)| factor);
        let shared = factors.fold(Rational::ZERO, |shared, factor| shared.gcd(factor));
        let is_negated = term.parts()[0].1.is_negative();
        let (sum, limit): (Arc<[_]>, _) = if shared.is_one() && !is_negated {
            (term.parts().into(), -term.constant())
        } else {
            let scale = if is_negated { -&shared } else { shared.clone() };
            let parts = term.parts().iter();
            let sum = parts.map(|(var, factor)| (*var, factor / &scale)).collect();
            (sum, -term.constant() / scale)
        };
        Self {
            hash: hash_of(&*sum),
            sum,
            limit,
            shared,
            is_negated,
        }
    }

    /// The same for `-term`.
    pub(crate) fn negated(&self) -> Self {
        Self {
            is_negated: !self.is_negated,
            ..self.clone()
        }
    }
}

/// What follows from the rest, and so doesn't matter for whether two are the same.
#[derive(Clone, Debug, Default)]
struct Once(OnceLock<Scaled>);

impl PartialEq for Once {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Once {}

impl Hash for Once {
    fn hash<H: Hasher>(&self, _: &mut H) {}
}

/// A statement about variables. Cheap to clone: parts are shared.
///
/// Build comparisons with [`Term`]'s and [`Var`](crate::Var)'s methods (`a.le(b)`), and combine them with `&`, `|`,
/// `!` and the functions here. Constructors only simplify constants away.
#[derive(Clone, Debug)]
pub enum Formula {
    /// `true` or `false`.
    Const(bool),
    /// A boolean variable.
    Bool(BoolVar),
    /// A linear comparison that has variables.
    Linear(Arc<Linear>),
    /// Not.
    Not(Arc<Formula>),
    /// All of them.
    And(Arc<[Formula]>),
    /// At least one of them.
    Or(Arc<[Formula]>),
    /// Both or neither.
    Iff(Arc<[Formula; 2]>),
    /// The second if the first holds, otherwise the third.
    Ite(Arc<[Formula; 3]>),
}

impl Formula {
    /// `true`
    pub const TRUE: Self = Self::Const(true);
    /// `false`
    pub const FALSE: Self = Self::Const(false);

    /// Compares a term with 0.
    pub fn linear(term: Term, relation: Relation) -> Self {
        match term.as_constant() {
            Some(value) => Self::Const(relation.holds(value)),
            None => Self::Linear(Arc::new(Linear {
                term,
                relation,
                scaled: Once::default(),
            })),
        }
    }

    /// Whether all of them hold; true for none.
    pub fn and(parts: impl IntoIterator<Item = Formula>) -> Self {
        Self::join(parts, false)
    }

    /// Whether at least one of them holds; false for none.
    pub fn or(parts: impl IntoIterator<Item = Formula>) -> Self {
        Self::join(parts, true)
    }

    /// A conjunction or disjunction. `decisive` is the value that settles it: false for `and`, true for `or`.
    fn join(parts: impl IntoIterator<Item = Formula>, decisive: bool) -> Self {
        let mut kept = Vec::new();
        // The same part again says nothing new, and a formula with two of it for each step would double each time.
        // Parts that are kept stay on the heap, so no other one gets their address.
        let mut known: HashSet<(bool, usize)> = HashSet::new();
        // How many of those that are kept are known.
        let mut count = 0;
        let mut join = |kept: &mut Vec<Self>, inner: Arc<[Self]>| {
            if kept.is_empty() {
                kept.extend(inner.iter().cloned());
                return;
            }
            known.extend(kept[count..].iter().filter_map(Self::identity));
            for part in &*inner {
                if part.identity().is_none_or(|one| known.insert(one)) {
                    kept.push(part.clone());
                }
            }
            count = kept.len();
        };
        for part in parts {
            match part {
                Self::Const(value) if value == decisive => return Self::Const(decisive),
                Self::Const(_) => {}
                Self::And(inner) if !decisive => join(&mut kept, inner),
                Self::Or(inner) if decisive => join(&mut kept, inner),
                part => kept.push(part),
            }
        }
        if kept.len() < 2 {
            return kept.pop().unwrap_or(Self::Const(!decisive));
        }
        if decisive {
            Self::Or(kept.into())
        } else {
            Self::And(kept.into())
        }
    }

    /// If `self` holds, so does `other`.
    pub fn implies(self, other: Self) -> Self {
        Self::or([!self, other])
    }

    /// Both hold, or neither.
    pub fn iff(self, other: Self) -> Self {
        match (self, other) {
            (Self::Const(true), other) | (other, Self::Const(true)) => other,
            (Self::Const(false), other) | (other, Self::Const(false)) => !other,
            (left, right) => Self::Iff(Arc::new([left, right])),
        }
    }

    /// `then` if `self` holds, otherwise `other`.
    pub fn ite(self, then: Self, other: Self) -> Self {
        match (self, then, other) {
            (Self::Const(true), then, _) => then,
            (Self::Const(false), _, other) => other,
            (when, Self::Const(true), other) => Self::or([when, other]),
            (when, Self::Const(false), other) => Self::and([!when, other]),
            (when, then, Self::Const(true)) => Self::or([!when, then]),
            (when, then, Self::Const(false)) => Self::and([when, then]),
            (when, then, other) => Self::Ite(Arc::new([when, then, other])),
        }
    }

    /// Identifies a shared part by its address. `None` for parts that aren't on the heap.
    pub(crate) fn address(&self) -> Option<usize> {
        match self {
            Self::Const(_) | Self::Bool(_) => None,
            Self::Linear(part) => Some(Arc::as_ptr(part) as usize),
            Self::Not(part) => Some(Arc::as_ptr(part) as usize),
            Self::And(parts) => Some(Arc::as_ptr(parts).cast::<u8>() as usize),
            // Both can be made from the same parts. Those are aligned, so nothing else has the address behind theirs.
            Self::Or(parts) => Some(Arc::as_ptr(parts).cast::<u8>() as usize + 1),
            Self::Iff(parts) => Some(Arc::as_ptr(parts) as usize),
            Self::Ite(parts) => Some(Arc::as_ptr(parts) as usize),
        }
    }

    /// The same for two parts that are the same variable, or the same place on the heap.
    fn identity(&self) -> Option<(bool, usize)> {
        match self {
            Self::Bool(var) => Some((true, var.index())),
            _ => self.address().map(|address| (false, address)),
        }
    }

    /// Whether other formulas may contain this very part, so that remembering results about it pays.
    pub(crate) fn is_shared(&self) -> bool {
        match self {
            Self::Const(_) | Self::Bool(_) | Self::Linear(_) => false,
            Self::Not(part) => Arc::strong_count(part) > 1,
            Self::And(parts) | Self::Or(parts) => Arc::strong_count(parts) > 1,
            Self::Iff(parts) => Arc::strong_count(parts) > 1,
            Self::Ite(parts) => Arc::strong_count(parts) > 1,
        }
    }
}

impl Relation {
    /// Whether `value` compares like this with 0.
    pub fn holds(self, value: &Rational) -> bool {
        match self {
            Self::Le => !value.is_positive(),
            Self::Lt => value.is_negative(),
            Self::Eq => value.is_zero(),
        }
    }
}

impl From<BoolVar> for Formula {
    fn from(var: BoolVar) -> Self {
        Self::Bool(var)
    }
}

impl From<bool> for Formula {
    fn from(value: bool) -> Self {
        Self::Const(value)
    }
}

impl From<&Formula> for Formula {
    fn from(formula: &Formula) -> Self {
        formula.clone()
    }
}

impl Not for Formula {
    type Output = Formula;
    fn not(self) -> Formula {
        match self {
            Self::Const(value) => Self::Const(!value),
            Self::Not(inner) => (*inner).clone(),
            other => Self::Not(Arc::new(other)),
        }
    }
}

impl Not for &Formula {
    type Output = Formula;
    fn not(self) -> Formula {
        !self.clone()
    }
}

impl Not for BoolVar {
    type Output = Formula;
    fn not(self) -> Formula {
        !Formula::Bool(self)
    }
}

macro_rules! connectives {
    ($($source:ty)*) => {$(
        impl<T: Into<Formula>> BitAnd<T> for $source {
            type Output = Formula;
            fn bitand(self, other: T) -> Formula {
                Formula::and([self.into(), other.into()])
            }
        }
        impl<T: Into<Formula>> BitOr<T> for $source {
            type Output = Formula;
            fn bitor(self, other: T) -> Formula {
                Formula::or([self.into(), other.into()])
            }
        }
    )*};
}
connectives!(Formula &Formula BoolVar);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::term::Var;

    #[test]
    fn constants_disappear() {
        let a = Var(0).le(3);
        assert!(matches!(Formula::and([]), Formula::Const(true)));
        assert!(matches!(Formula::or([]), Formula::Const(false)));
        assert!(matches!(&a & false, Formula::Const(false)));
        assert!(matches!(&a & true, Formula::Linear(_)));
        assert!(matches!(&a | true, Formula::Const(true)));
        assert!(matches!(a.clone().iff(Formula::FALSE), Formula::Not(_)));
        assert!(matches!(!!a, Formula::Linear(_)));
        assert!(matches!((Var(0) - Var(0)).lt(0), Formula::Const(false)));
    }

    #[test]
    fn nested_conjunctions_flatten() {
        let atom = |i| Var(i).le(0);
        let all = atom(0) & (atom(1) & atom(2)) & atom(3);
        assert!(matches!(all, Formula::And(parts) if parts.len() == 4));
    }
}
