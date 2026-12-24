//! Random questions about names with few values, answered by trying all of them.

use std::cmp::Ordering;
use std::collections::HashMap;

use super::*;
use crate::refine::term::{Arith, Node};

/// A small generator, so that the questions are the same everywhere.
pub(super) struct Random(pub u64);

impl Random {
    pub fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) as usize % limit
    }

    pub fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Value {
    Bool(bool),
    Whole(i128),
    Float(f64),
}

/// Evaluates as the language does. `None`: it stops.
fn evaluate(terms: &Terms, term: Term, names: &HashMap<Term, Value>) -> Option<Value> {
    let kind = terms.kind(term);
    let value = |term: &Term| evaluate(terms, *term, names);
    let whole = |term: &Term| match evaluate(terms, *term, names)? {
        Value::Whole(value) => Some(value),
        other => panic!("{other:?} isn't a whole number"),
    };
    let truth = |term: &Term| match evaluate(terms, *term, names)? {
        Value::Bool(value) => Some(value),
        other => panic!("{other:?} isn't a bool"),
    };
    let checked = |value: i128| kind.contains(value).then_some(Value::Whole(value));
    Some(match terms.node(term) {
        Node::Bool(value) => Value::Bool(*value),
        Node::Whole(value) => Value::Whole(*value),
        Node::Float(bits) => Value::Float(f64::from_bits(*bits)),
        Node::Name(_) => names[&term],
        Node::Convert(of) => match (value(of)?, kind.is_float()) {
            (Value::Whole(value), true) => Value::Float(value as f64),
            (value, _) => value,
        },
        Node::Neg(a) => checked(-whole(a)?)?,
        Node::Arith(op, [a, b]) => {
            let (a, b) = (whole(a)?, whole(b)?);
            checked(match op {
                Arith::Add => a + b,
                Arith::Sub => a - b,
                Arith::Mul => a * b,
                Arith::Div => a.checked_div(b)?,
                Arith::Rem => a.checked_rem(b)?,
            })?
        }
        Node::Min([a, b]) | Node::Max([a, b]) => {
            let (a, b) = (value(a)?, value(b)?);
            let order = match (a, b) {
                (Value::Whole(a), Value::Whole(b)) => a.cmp(&b),
                (Value::Float(a), Value::Float(b)) => a
                    .partial_cmp(&b)
                    .unwrap_or_else(|| a.is_nan().cmp(&b.is_nan())),
                _ => panic!("{a:?} and {b:?} have no order"),
            };
            let smallest = matches!(terms.node(term), Node::Min(_));
            if (order == Ordering::Less) == smallest {
                a
            } else {
                b
            }
        }
        Node::Compare(how, [a, b]) => {
            let order = match (value(a)?, value(b)?) {
                (Value::Whole(a), Value::Whole(b)) => Some(a.cmp(&b)),
                (Value::Bool(a), Value::Bool(b)) => Some(a.cmp(&b)),
                (Value::Float(a), Value::Float(b)) => a.partial_cmp(&b),
                (a, b) => panic!("{a:?} and {b:?} have no order"),
            };
            Value::Bool(how.holds(order))
        }
        Node::Not(a) => Value::Bool(!truth(a)?),
        Node::And([a, b]) => Value::Bool(truth(a)? && truth(b)?),
        Node::Or([a, b]) => Value::Bool(truth(a)? || truth(b)?),
        Node::If([condition, then, other]) => {
            if truth(condition)? {
                value(then)?
            } else {
                value(other)?
            }
        }
        Node::Unknown(..) | Node::Count(_) | Node::Abs(_) => panic!("not in these questions"),
    })
}

pub(super) struct Maker<'a> {
    pub random: &'a mut Random,
    pub terms: &'a mut Terms,
    pub wholes: Vec<Term>,
    pub floats: Vec<Term>,
    pub bools: Vec<Term>,
    pub constants: Vec<i128>,
    pub kind: Kind,
}

const FLOATS: [f64; 6] = [-1.5, 0.0, 0.5, 2.0, f64::INFINITY, f64::NEG_INFINITY];

impl Maker<'_> {
    pub fn whole(&mut self, depth: usize) -> Term {
        let kind = self.kind;
        if depth == 0 || self.random.below(4) == 0 {
            if self.random.below(3) > 0 {
                return self.random.pick(&self.wholes);
            }
            let value = self.random.pick(&self.constants);
            return self.terms.whole(value, kind);
        }
        let a = self.whole(depth - 1);
        match self.random.below(11) {
            0 | 1 => {
                let b = self.whole(depth - 1);
                self.terms.plus(a, b, kind)
            }
            2 | 3 => {
                let b = self.whole(depth - 1);
                self.terms.minus(a, b, kind)
            }
            4..7 => {
                let mut value = self.random.pick(&self.constants);
                if value == 0 {
                    value = 3;
                }
                let b = self.terms.whole(value, kind);
                match self.random.below(4) {
                    0 => self.terms.times(a, b, kind),
                    1 => self.terms.times(b, a, kind),
                    2 => self.terms.over(a, b, kind),
                    _ => self.terms.rem(a, b, kind),
                }
            }
            7 => {
                let b = self.whole(depth - 1);
                self.terms.min(a, b)
            }
            8 => {
                let b = self.whole(depth - 1);
                self.terms.max(a, b)
            }
            9 => self.terms.neg(a, kind),
            _ => {
                let condition = self.truth(depth - 1);
                let b = self.whole(depth - 1);
                self.terms.choose(condition, a, b)
            }
        }
    }

    fn float(&mut self, depth: usize) -> Term {
        if depth == 0 || self.random.below(3) == 0 {
            return match self.random.below(5) {
                0 => {
                    let value = self.random.pick(&FLOATS);
                    self.terms.float(value)
                }
                1 => {
                    let whole = self.whole(depth.min(1));
                    self.terms.convert(whole, Kind::Float)
                }
                _ => self.random.pick(&self.floats),
            };
        }
        let (a, b) = (self.float(depth - 1), self.float(depth - 1));
        match self.random.below(3) {
            0 => self.terms.min(a, b),
            1 => self.terms.max(a, b),
            _ => {
                let condition = self.truth(depth - 1);
                self.terms.choose(condition, a, b)
            }
        }
    }

    pub fn truth(&mut self, depth: usize) -> Term {
        const ALL: [Compare; 6] = [
            Compare::Eq,
            Compare::Ne,
            Compare::Lt,
            Compare::Le,
            Compare::Gt,
            Compare::Ge,
        ];
        let how = self.random.pick(&ALL);
        if depth == 0 || self.random.below(2) == 0 {
            return match self.random.below(8) {
                0 if !self.bools.is_empty() => self.random.pick(&self.bools),
                1 | 2 if !self.floats.is_empty() => {
                    let a = self.float(depth);
                    let value = self.random.pick(&FLOATS);
                    let b = self.terms.float(value);
                    if self.random.below(2) == 0 {
                        self.terms.compare(how, a, b)
                    } else {
                        self.terms.compare(how, b, a)
                    }
                }
                _ => {
                    let (a, b) = (self.whole(depth), self.whole(depth));
                    self.terms.compare(how, a, b)
                }
            };
        }
        let (a, b) = (self.truth(depth - 1), self.truth(depth - 1));
        match self.random.below(6) {
            0 | 1 => self.terms.and(a, b),
            2 | 3 => self.terms.or(a, b),
            4 => self.terms.not(a),
            _ => self.terms.compare(how, a, b),
        }
    }
}

#[test]
fn answers_are_those_of_trying_everything() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let kind = Kind::Int(IntTy::I8);
    let (mut proved, mut open) = (0, 0);
    for round in 0..4000 {
        let mut at = Place::new();
        // Names with a few values that are known from their type.
        let (low, high) = random.pick(&[(-3, 3), (0, 6), (120, 127), (-128, -122)]);
        let few = at.between(kind, Some(low.into()), Some(high.into()));
        let wholes = vec![at.refined("a", few), at.refined("b", few)];
        let x = at.name("x", Kind::Float);
        let p = at.name("p", Kind::Bool);
        let mut maker = Maker {
            random: &mut random,
            terms: &mut at.terms,
            wholes: wholes.clone(),
            floats: vec![x],
            bools: vec![p],
            constants: vec![0, 1, 2, 3, -1, -2, 5, low.into(), high.into()],
            kind,
        };
        // Some facts are conditions, some are definitions of further names.
        let mut facts = Vec::new();
        let mut definitions = Vec::new();
        for i in 0..maker.random.below(4) {
            if maker.random.below(3) == 0 {
                let value = maker.whole(2);
                let name = format!("d{i}");
                let name = maker.terms.declare(&*name, kind, Stability::Fixed, None);
                maker.wholes.push(name);
                definitions.push((name, value));
                at.facts.set(maker.terms, name, value);
            } else {
                let condition = maker.truth(2);
                facts.push(condition);
                at.facts.assume(maker.terms, condition);
            }
        }
        let goal = maker.truth(2);
        let value = maker.whole(2);

        let answer = follows(&mut at.terms, &at.facts, goal);
        let into = at.between(kind, Some(-2.0), Some(4.0));
        let fitting = at.fits(value, into);

        let (mut always, mut fits_always, mut fits_ever, mut reached) = (true, true, false, false);
        let (mut least, mut most) = (i128::MAX, i128::MIN);
        let floats = [
            -1.75,
            -1.5,
            -1.0,
            0.0,
            0.25,
            0.5,
            1.0,
            2.0,
            3.0,
            200.0,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ];
        for a in low..=high {
            for b in low..=high {
                for float in floats {
                    'next: for truth in [false, true] {
                        let mut names = HashMap::from([
                            (wholes[0], Value::Whole(a.into())),
                            (wholes[1], Value::Whole(b.into())),
                            (x, Value::Float(float)),
                            (p, Value::Bool(truth)),
                        ]);
                        for (name, value) in &definitions {
                            match evaluate(&at.terms, *value, &names) {
                                Some(value) => names.insert(*name, value),
                                None => continue 'next,
                            };
                        }
                        let holds = |fact: &Term| {
                            evaluate(&at.terms, *fact, &names) == Some(Value::Bool(true))
                        };
                        if !facts.iter().all(holds) {
                            continue;
                        }
                        always &= holds(&goal);
                        if let Some(Value::Whole(value)) = evaluate(&at.terms, value, &names) {
                            reached = true;
                            let fits = (-2..=4).contains(&value);
                            fits_always &= fits;
                            fits_ever |= fits;
                            least = least.min(value);
                            most = most.max(value);
                        }
                    }
                }
            }
        }
        let show = |at: &Place| {
            let facts: Vec<_> = facts.iter().map(|fact| at.terms.show(*fact)).collect();
            let names: Vec<_> = definitions
                .iter()
                .map(|(name, value)| {
                    format!("{} = {}", at.terms.show(*name), at.terms.show(*value))
                })
                .collect();
            format!(
                "round {round}, a and b in {low}..{high}\nfacts {facts:#?}\nnames {names:#?}\ngoal {}\nvalue {}",
                at.terms.show(goal),
                at.terms.show(value)
            )
        };
        // Facts about booleans that are compared, or a factor that is a name, are beyond nothing here: all questions
        // are linear, so the answer has to be exact.
        assert_eq!(answer, always, "{}", show(&at));
        assert_eq!(fitting.is_ok(), fits_always, "{}", show(&at));
        if let Err(misfit) = fitting {
            open += 1;
            assert!(reached);
            let never = misfit.verdict == Verdict::Never;
            assert_eq!(never, !fits_ever, "{}", show(&at));
            let known = misfit.known.unwrap();
            let end = |end: Option<Number>, limit: i128| match end {
                None => limit,
                Some(Number::Whole(value)) => value,
                Some(Number::Float(_)) => panic!("a float"),
            };
            assert_eq!(
                (end(known.low, -128), end(known.high, 127)),
                (least, most),
                "{}",
                show(&at)
            );
            let Some(Number::Whole(example)) = misfit.value else {
                panic!("no example: {}", show(&at));
            };
            assert!(!(-2..=4).contains(&example), "{}", show(&at));
        } else {
            proved += 1;
        }
    }
    assert!(proved > 300 && open > 300, "{proved} proved, {open} open");
}
