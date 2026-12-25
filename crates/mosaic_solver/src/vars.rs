//! Declarations of variables.

use std::fmt::{self, Write};

use crate::formula::{Formula, Relation};
use crate::index::{Index, hash_of};
use crate::rational::Rational;
use crate::term::{BoolVar, Term, Var};

/// What values a variable takes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sort {
    /// Any number.
    Real,
    /// Whole numbers.
    Int,
}

/// How the value of a variable follows from others.
#[derive(Clone, Debug)]
pub enum Definition {
    /// The first term if the formula holds, otherwise the second.
    Ite(Formula, [Term; 2]),
    /// The largest.
    Max(Box<[Term]>),
    /// The smallest.
    Min(Box<[Term]>),
}

/// A declared number.
#[derive(Clone, Debug)]
pub struct VarInfo {
    /// Empty if it has none.
    pub name: Box<str>,
    /// Its values.
    pub sort: Sort,
    /// It is never below this.
    pub min: Option<Rational>,
    /// It is never above this.
    pub max: Option<Rational>,
    /// Set for variables that stand for a minimum, maximum or conditional.
    pub definition: Option<Definition>,
}

/// The variables of a [`Solver`](crate::Solver), in order of declaration. A definition only uses earlier ones.
#[derive(Clone, Default)]
pub struct Vars {
    numbers: Vec<VarInfo>,
    /// Their names, and how many numbers were declared before each.
    bools: Vec<(Box<str>, u32)>,
    definitions: Index,
}

/// Displays through a function.
struct Show<F>(F);

impl<F: Fn(&mut fmt::Formatter<'_>) -> fmt::Result> fmt::Display for Show<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (self.0)(f)
    }
}

impl Vars {
    /// What is known about a variable.
    pub fn info(&self, var: Var) -> &VarInfo {
        &self.numbers[var.index()]
    }

    /// The name of a boolean variable, empty if it has none.
    pub fn bool_name(&self, var: BoolVar) -> &str {
        &self.bools[var.index()].0
    }

    /// All real and integer variables.
    pub fn numbers(&self) -> impl ExactSizeIterator<Item = (Var, &VarInfo)> {
        self.numbers
            .iter()
            .enumerate()
            .map(|(i, info)| (Var(i as u32), info))
    }

    /// All boolean variables.
    pub fn bools(&self) -> impl ExactSizeIterator<Item = BoolVar> + use<> {
        (0..self.bools.len() as u32).map(BoolVar)
    }

    /// How many numbers were declared before a boolean variable.
    pub(crate) fn numbers_before(&self, var: BoolVar) -> u32 {
        self.bools[var.index()].1
    }

    pub(crate) fn is_int(&self, var: Var) -> bool {
        self.info(var).sort == Sort::Int
    }

    pub(crate) fn declare(&mut self, info: VarInfo) -> Var {
        self.numbers.push(info);
        Var(self.numbers.len() as u32 - 1)
    }

    pub(crate) fn declare_bool(&mut self, name: &str) -> BoolVar {
        let before = self.numbers.len() as u32;
        self.bools.push((name.into(), before));
        BoolVar(self.bools.len() as u32 - 1)
    }

    /// The variable that stands for a definition. The same definition gives the same variable.
    pub(crate) fn define(&mut self, definition: Definition) -> Var {
        let hash = hash_definition(&definition);
        let same = |entry: u32| {
            let other = self.numbers[entry as usize].definition.as_ref();
            other.is_some_and(|other| same_definition(other, &definition))
        };
        if let Some(entry) = self.definitions.find(hash, same) {
            return Var(entry);
        }
        let terms: &[Term] = match &definition {
            Definition::Ite(_, terms) => terms,
            Definition::Max(terms) | Definition::Min(terms) => terms,
        };
        let is_int = |term: &Term| {
            term.constant().is_integer()
                && term
                    .parts()
                    .iter()
                    .all(|(var, coefficient)| coefficient.is_integer() && self.is_int(*var))
        };
        let sort = if terms.iter().all(is_int) {
            Sort::Int
        } else {
            Sort::Real
        };
        let var = self.declare(VarInfo {
            name: "".into(),
            sort,
            min: None,
            max: None,
            definition: Some(definition),
        });
        let numbers = &self.numbers;
        self.definitions.insert(hash, var.0, |entry| {
            let definition = numbers[entry as usize].definition.as_ref();
            definition.map_or(0, hash_definition)
        });
        var
    }

    /// Displays a term with the names of its variables.
    pub fn show_term<'a>(&'a self, term: &'a Term) -> impl fmt::Display + 'a {
        Show(move |f: &mut fmt::Formatter<'_>| self.write_term(f, term))
    }

    /// Displays a formula with the names of its variables.
    pub fn show<'a>(&'a self, formula: &'a Formula) -> impl fmt::Display + 'a {
        Show(move |f: &mut fmt::Formatter<'_>| self.write_formula(f, formula))
    }

    fn write_var(&self, f: &mut fmt::Formatter<'_>, var: Var) -> fmt::Result {
        let info = self.info(var);
        let write_list = |f: &mut fmt::Formatter<'_>, name: &str, terms: &[Term]| {
            f.write_str(name)?;
            for (i, term) in terms.iter().enumerate() {
                f.write_str(if i == 0 { "(" } else { ", " })?;
                self.write_term(f, term)?;
            }
            f.write_char(')')
        };
        match &info.definition {
            Some(Definition::Ite(when, [then, other])) => {
                f.write_str("(if ")?;
                self.write_formula(f, when)?;
                f.write_str(" then ")?;
                self.write_term(f, then)?;
                f.write_str(" else ")?;
                self.write_term(f, other)?;
                f.write_char(')')
            }
            Some(Definition::Max(terms)) => write_list(f, "max", terms),
            Some(Definition::Min(terms)) => write_list(f, "min", terms),
            None if info.name.is_empty() => write!(f, "v{}", var.0),
            None => f.write_str(&info.name),
        }
    }

    fn write_sum(&self, f: &mut fmt::Formatter<'_>, parts: &[(Var, Rational)]) -> fmt::Result {
        for (i, (var, coefficient)) in parts.iter().enumerate() {
            match (i, coefficient.is_negative()) {
                (0, false) => {}
                (0, true) => f.write_char('-')?,
                (_, false) => f.write_str(" + ")?,
                (_, true) => f.write_str(" - ")?,
            }
            let size = coefficient.abs();
            if !size.is_one() {
                write!(f, "{size} * ")?;
            }
            self.write_var(f, *var)?;
        }
        Ok(())
    }

    fn write_term(&self, f: &mut fmt::Formatter<'_>, term: &Term) -> fmt::Result {
        self.write_sum(f, term.parts())?;
        let constant = term.constant();
        if term.parts().is_empty() {
            write!(f, "{constant}")
        } else if constant.is_zero() {
            Ok(())
        } else {
            let sign = if constant.is_negative() { '-' } else { '+' };
            write!(f, " {sign} {}", constant.abs())
        }
    }

    /// Writes `term relation 0` with every coefficient positive, by moving parts to the other side.
    fn write_comparison(
        &self,
        f: &mut fmt::Formatter<'_>,
        term: &Term,
        relation: Relation,
    ) -> fmt::Result {
        let side = |negative: bool| {
            let parts = term.parts().iter();
            let parts = parts.filter(move |(_, coefficient)| coefficient.is_negative() == negative);
            Term::from_parts(
                parts.map(|(var, coefficient)| (*var, coefficient.abs())),
                Rational::ZERO,
            )
        };
        let (mut left, mut right) = (side(false), side(true));
        let mut operator = match relation {
            Relation::Le => "<=",
            Relation::Lt => "<",
            Relation::Eq => "==",
        };
        let mut constant = -term.constant();
        if left.parts().is_empty() {
            std::mem::swap(&mut left, &mut right);
            constant = -constant;
            operator = match relation {
                Relation::Le => ">=",
                Relation::Lt => ">",
                Relation::Eq => "==",
            };
        }
        self.write_term(f, &left)?;
        write!(f, " {operator} ")?;
        self.write_term(f, &(right + constant))
    }

    fn write_formula(&self, f: &mut fmt::Formatter<'_>, formula: &Formula) -> fmt::Result {
        let write_all = |f: &mut fmt::Formatter<'_>, parts: &[Formula], operator: &str| {
            for (i, part) in parts.iter().enumerate() {
                f.write_str(if i == 0 { "(" } else { operator })?;
                self.write_formula(f, part)?;
            }
            f.write_char(')')
        };
        match formula {
            Formula::Const(value) => write!(f, "{value}"),
            Formula::Bool(var) if self.bool_name(*var).is_empty() => write!(f, "b{}", var.0),
            Formula::Bool(var) => f.write_str(self.bool_name(*var)),
            Formula::Linear(linear) => self.write_comparison(f, &linear.term, linear.relation),
            Formula::Not(inner) => {
                f.write_char('!')?;
                write_all(f, std::slice::from_ref(&**inner), "")
            }
            Formula::And(parts) => write_all(f, parts, " && "),
            Formula::Or(parts) => write_all(f, parts, " || "),
            Formula::Iff(parts) => write_all(f, &**parts, " == "),
            Formula::Ite(parts) => {
                let [when, then, other] = &**parts;
                f.write_str("(if ")?;
                self.write_formula(f, when)?;
                f.write_str(" then ")?;
                self.write_formula(f, then)?;
                f.write_str(" else ")?;
                self.write_formula(f, other)?;
                f.write_char(')')
            }
        }
    }
}

fn hash_definition(definition: &Definition) -> u64 {
    match definition {
        Definition::Ite(when, terms) => {
            let when = match when {
                Formula::Linear(linear) => hash_of(linear),
                Formula::Bool(var) => hash_of(var),
                other => other.address().unwrap_or(0) as u64,
            };
            hash_of((0u32, when, terms))
        }
        Definition::Max(terms) => hash_of((1u32, terms)),
        Definition::Min(terms) => hash_of((2u32, terms)),
    }
}

fn same_definition(a: &Definition, b: &Definition) -> bool {
    match (a, b) {
        (Definition::Ite(p, a), Definition::Ite(q, b)) => {
            let same_condition = match (p, q) {
                (Formula::Linear(p), Formula::Linear(q)) => p == q,
                (Formula::Bool(p), Formula::Bool(q)) => p == q,
                _ => p.address().is_some() && p.address() == q.address(),
            };
            same_condition && a == b
        }
        (Definition::Max(a), Definition::Max(b)) | (Definition::Min(a), Definition::Min(b)) => {
            a == b
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_like_source() {
        let mut vars = Vars::default();
        let number = |name: &str| VarInfo {
            name: name.into(),
            sort: Sort::Real,
            min: None,
            max: None,
            definition: None,
        };
        let (a, b) = (vars.declare(number("a")), vars.declare(number("b")));
        let largest = vars.define(Definition::Max([a + 1, b.into()].into()));
        assert_eq!(
            vars.show_term(&(a - b * 2 + 3)).to_string(),
            "a - 2 * b + 3"
        );
        assert_eq!(
            vars.show_term(&(largest * -1)).to_string(),
            "-max(a + 1, b)"
        );
        assert_eq!(vars.show(&b.ge(a)).to_string(), "a <= b");
        assert_eq!(
            vars.show(&(a + 8).lt(b * 2 + 1)).to_string(),
            "a < 2 * b - 7"
        );
        assert_eq!(
            vars.show(&(a.gt(3) | !b.eq(1))).to_string(),
            "(a > 3 || !(b == 1))"
        );
    }

    #[test]
    fn equal_definitions_share_a_variable() {
        let mut vars = Vars::default();
        let info = VarInfo {
            name: "n".into(),
            sort: Sort::Int,
            min: None,
            max: None,
            definition: None,
        };
        let n = vars.declare(info);
        let terms = || [n.into(), Term::from(3)];
        let first = vars.define(Definition::Max(terms().into()));
        assert_eq!(first, vars.define(Definition::Max(terms().into())));
        assert_ne!(first, vars.define(Definition::Min(terms().into())));
        let when = n.le(5);
        let choice = vars.define(Definition::Ite(when, terms()));
        assert_eq!(choice, vars.define(Definition::Ite(n.le(5), terms())));
        assert!(vars.is_int(choice));
        let half = vars.define(Definition::Max([n / 2, Term::zero()].into()));
        assert!(!vars.is_int(half));
    }
}
