//! Values of the language in terms of nodes of a [`Graph`].
//!
//! Which case of an enum a value is, and whether an optional holds one, can depend on the input. How long a list is and what a text says is
//! always known here.

use std::rc::Rc;

use mosaic_ir::FuncId;

use super::graph::Graph;
use super::op::Id;

/// See the [module](self).
#[derive(Clone, Debug)]
pub(crate) enum Value {
    Void,
    /// `bool`, integers, floats, `char`, `Color`, and quantities. For `Lanes`, the value of one lane, because all lanes do the same.
    Num(Id),
    Str(Rc<str>),
    /// A struct or tuple.
    Parts(Rc<Vec<Value>>),
    /// The number of a case, and the parts of each case that it can be.
    Case(Id, Rc<Vec<Option<Vec<Value>>>>),
    /// Whether there is a value, and the value, which means nothing if there is none.
    Option(Id, Option<Rc<Value>>),
    List(Rc<Vec<Value>>),
    /// In order.
    Map(Rc<Vec<(Value, Value)>>),
    Func(FuncId, Rc<Vec<Value>>),
}

/// Two values can't be one, or not be compared: lists of different lengths, texts.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Unlike;

type Result<T> = std::result::Result<T, Unlike>;

impl Value {
    pub fn parts(parts: Vec<Self>) -> Self {
        Self::Parts(Rc::new(parts))
    }

    pub fn list(items: Vec<Self>) -> Self {
        Self::List(Rc::new(items))
    }

    pub fn text(text: impl AsRef<str>) -> Self {
        Self::Str(text.as_ref().into())
    }

    pub fn none(g: &mut Graph) -> Self {
        Self::Option(g.truth(false), None)
    }

    pub fn some(g: &mut Graph, value: Self) -> Self {
        Self::Option(g.truth(true), Some(Rc::new(value)))
    }

    /// A case of an enum with `count` cases.
    pub fn case(g: &mut Graph, count: usize, case: u32, parts: Vec<Self>) -> Self {
        let mut all = vec![None; count.max(case as usize + 1)];
        all[case as usize] = Some(parts);
        Self::Case(g.int(case.into()), Rc::new(all))
    }

    /// `yes` where the condition holds, and otherwise `no`.
    pub fn select(g: &mut Graph, when: Id, yes: &Self, no: &Self) -> Result<Self> {
        if g.is_true(when) {
            return Ok(yes.clone());
        }
        if g.is_false(when) {
            return Ok(no.clone());
        }
        let all = |g: &mut Graph, a: &[Self], b: &[Self]| {
            if a.len() != b.len() {
                return Err(Unlike);
            }
            let pairs = a.iter().zip(b);
            pairs.map(|(a, b)| Self::select(g, when, a, b)).collect()
        };
        Ok(match (yes, no) {
            (Self::Void, Self::Void) => Self::Void,
            (Self::Num(a), Self::Num(b)) => Self::Num(g.select(when, *a, *b)),
            (Self::Str(a), Self::Str(b)) if a == b => yes.clone(),
            (Self::Parts(a), Self::Parts(b)) => {
                if Rc::ptr_eq(a, b) {
                    return Ok(yes.clone());
                }
                Self::parts(all(g, a, b)?)
            }
            (Self::List(a), Self::List(b)) => {
                if Rc::ptr_eq(a, b) {
                    return Ok(yes.clone());
                }
                Self::list(all(g, a, b)?)
            }
            (Self::Case(a, p), Self::Case(b, q)) => {
                let mut cases = Vec::with_capacity(p.len().max(q.len()));
                for at in 0..p.len().max(q.len()) {
                    let [p, q] = [p, q].map(|x| x.get(at).and_then(Option::as_ref));
                    cases.push(match (p, q) {
                        (Some(p), Some(q)) => Some(all(g, p, q)?),
                        (one, other) => one.or(other).cloned(),
                    });
                }
                Self::Case(g.select(when, *a, *b), Rc::new(cases))
            }
            (Self::Option(a, p), Self::Option(b, q)) => {
                let inner = match (p, q) {
                    (Some(p), Some(q)) => Some(Rc::new(Self::select(g, when, p, q)?)),
                    (one, other) => one.clone().or_else(|| other.clone()),
                };
                Self::Option(g.select(when, *a, *b), inner)
            }
            (Self::Map(a), Self::Map(b)) if a.len() == b.len() => {
                let mut entries = Vec::with_capacity(a.len());
                for ((k, v), (l, w)) in a.iter().zip(b.iter()) {
                    let is_same = k.equals(g, l)?;
                    if !g.is_true(is_same) {
                        return Err(Unlike);
                    }
                    entries.push((k.clone(), Self::select(g, when, v, w)?));
                }
                Self::Map(Rc::new(entries))
            }
            (Self::Func(f, p), Self::Func(h, q)) if f == h => {
                Self::Func(*f, Rc::new(all(g, p, q)?))
            }
            _ => return Err(Unlike),
        })
    }

    /// `==`. A set is compared like a list, which is only right for the same order, and so gives an error for another one.
    pub fn equals(&self, g: &mut Graph, other: &Self) -> Result<Id> {
        self.compare(g, other, &mut |g, a, b| {
            if g.is_real(a) {
                g.push(super::op::Op::RealEq(a, b))
            } else {
                g.eq(a, b)
            }
        })
    }

    /// Whether they can't be told apart: unlike with `==`, NaN is the same as NaN, and 0 isn't -0.
    pub fn is_same(&self, g: &mut Graph, other: &Self) -> Result<Id> {
        self.compare(g, other, &mut |g, a, b| {
            if g.is_real(a) {
                g.same(a, b)
            } else {
                g.eq(a, b)
            }
        })
    }

    fn compare(
        &self,
        g: &mut Graph,
        other: &Self,
        numbers: &mut dyn FnMut(&mut Graph, Id, Id) -> Id,
    ) -> Result<Id> {
        let mut all = |g: &mut Graph, a: &[Self], b: &[Self]| {
            let mut result = g.truth(a.len() == b.len());
            for (a, b) in a.iter().zip(b) {
                if g.is_false(result) {
                    break;
                }
                let same = a.compare(g, b, numbers)?;
                result = g.and(result, same);
            }
            Ok(result)
        };
        match (self, other) {
            (Self::Void, Self::Void) => Ok(g.truth(true)),
            (Self::Num(a), Self::Num(b)) => Ok(numbers(g, *a, *b)),
            (Self::Str(a), Self::Str(b)) => Ok(g.truth(a == b)),
            (Self::Parts(a), Self::Parts(b)) | (Self::List(a), Self::List(b)) => all(g, a, b),
            (Self::Case(a, p), Self::Case(b, q)) => {
                let mut result = g.eq(*a, *b);
                for (at, (p, q)) in p.iter().zip(q.iter()).enumerate() {
                    if let (Some(p), Some(q)) = (p, q) {
                        let case = g.int(at as i128);
                        let is_other = g.ne(*a, case);
                        let same = all(g, p, q)?;
                        let fine = g.or(is_other, same);
                        result = g.and(result, fine);
                    }
                }
                Ok(result)
            }
            (Self::Option(a, p), Self::Option(b, q)) => {
                let mut result = g.eq(*a, *b);
                if let (Some(p), Some(q)) = (p, q) {
                    let is_none = g.not(*a);
                    let same = p.compare(g, q, numbers)?;
                    let fine = g.or(is_none, same);
                    result = g.and(result, fine);
                }
                Ok(result)
            }
            (Self::Map(a), Self::Map(b)) => {
                let mut result = g.truth(a.len() == b.len());
                for ((k, v), (l, w)) in a.iter().zip(b.iter()) {
                    let is_same_key = k.compare(g, l, numbers)?;
                    // Another order would have to be looked at.
                    if !g.is_true(is_same_key) {
                        return Err(Unlike);
                    }
                    let same = v.compare(g, w, numbers)?;
                    result = g.and(result, same);
                }
                Ok(result)
            }
            _ => Err(Unlike),
        }
    }
}
