//! Shorter ways to write an expression.

use super::known::{is_tag, tag_of};
use crate::js::tree::{Binary, Expr, Prop, Unary};

/// Simplifies an expression whose parts are simple already.
pub fn simplify(e: &mut Expr) {
    match e {
        // `!a ? b : c` is `a ? c : b`.
        Expr::Cond(parts) => {
            if let Expr::Bool(test) = parts.0 {
                let parts = &mut **parts;
                let value = if test { &mut parts.1 } else { &mut parts.2 };
                *e = std::mem::replace(value, Expr::Undefined);
                return;
            }
            if let Expr::Unary(Unary::Not, test) = &mut parts.0 {
                parts.0 = std::mem::replace(test, Expr::Undefined);
                let parts = &mut **parts;
                std::mem::swap(&mut parts.1, &mut parts.2);
            }
            let is_true = |e: &Expr| *e == Expr::Bool(true);
            let is_false = |e: &Expr| *e == Expr::Bool(false);
            let has_bool = parts.0.is_bool();
            let mut take = || std::mem::replace(&mut parts.0, Expr::Undefined);
            if is_true(&parts.1) && is_false(&parts.2) {
                let test = take();
                *e = if has_bool {
                    test
                } else {
                    test.negated().negated()
                };
            } else if is_false(&parts.1) && is_true(&parts.2) {
                *e = take().negated();
            } else if has_bool && is_false(&parts.2) {
                let test = take();
                let then = std::mem::replace(&mut parts.1, Expr::Undefined);
                *e = Expr::binary(Binary::And, test, then);
            } else if has_bool && is_true(&parts.1) {
                let test = take();
                let or_else = std::mem::replace(&mut parts.2, Expr::Undefined);
                *e = Expr::binary(Binary::Or, test, or_else);
            }
        }
        Expr::Binary(op @ (Binary::And | Binary::Or), sides) => {
            if let Expr::Bool(first) = sides.0 {
                let is_first = first == (*op == Binary::Or);
                let value = if is_first { &mut sides.0 } else { &mut sides.1 };
                *e = std::mem::replace(value, Expr::Undefined);
            } else if sides.1 == Expr::Bool(*op == Binary::And) && sides.0.is_bool() {
                *e = std::mem::replace(&mut sides.0, Expr::Undefined);
            }
        }
        Expr::Binary(op, _) if op.compares() => compared(e),
        // `{_tag: 3, _0: a.b}?._tag` is `3`.
        Expr::Member(of, name, _) if is_tag(*name) && only_reads(of) => {
            if let Some(tag) = tag_of(of) {
                *e = Expr::Num(tag);
            }
        }
        // A number is there.
        Expr::Binary(Binary::Else, sides) if is_number(&sides.0) => {
            *e = std::mem::replace(&mut sides.0, Expr::Undefined);
        }
        // `["a", "b"][c ? 0 : 1]` is `c ? "a" : "b"`.
        Expr::Index(parts, _) => {
            if let (Expr::Array(items), Expr::Cond(chosen)) = &mut **parts
                && items.iter().all(only_reads)
                && let [Some(then), Some(or_else)] =
                    [&chosen.1, &chosen.2].map(|i| items.get(place(i)?).cloned())
            {
                let test = std::mem::replace(&mut chosen.0, Expr::Undefined);
                *e = Expr::cond(test, then, or_else);
                simplify(e);
            }
        }
        Expr::Unary(Unary::Not, of) => {
            if let Expr::Bool(value) = **of {
                *e = Expr::Bool(!value);
            }
        }
        // `a = a + b` is `a += b`.
        Expr::Assign(op @ None, sides) if sides.0.is_place() => {
            let (target, value) = &mut **sides;
            if let Expr::Binary(with, parts) = value
                && !with.compares()
                && !with.is_short()
                && parts.0 == *target
            {
                *op = Some(*with);
                *value = std::mem::replace(&mut parts.1, Expr::Undefined);
                plus_one(e);
            }
        }
        Expr::Assign(Some(_), _) => plus_one(e),
        Expr::Seq(parts) => {
            let has_inner = |e: &Expr| matches!(e, Expr::Seq(_));
            if parts.iter().any(has_inner) {
                let all = std::mem::take(parts).into_iter();
                let all = all.flat_map(|e| match e {
                    Expr::Seq(parts) => parts,
                    other => vec![other],
                });
                parts.extend(all);
            }
        }
        _ => {}
    }
}

/// Puts the result in the place of a comparison of two numbers that are known: `36 < 20` is `false`. JavaScript compares them by the same
/// rules as this does: `-0` is `0`, and `NaN` is neither equal to anything nor less or more.
pub fn compared(e: &mut Expr) {
    if let Expr::Binary(op, sides) = e
        && let (Expr::Num(a), Expr::Num(b)) = &**sides
    {
        *e = Expr::Bool(match op {
            Binary::Eq | Binary::LooseEq => a == b,
            Binary::Ne | Binary::LooseNe => a != b,
            Binary::Lt => a < b,
            Binary::Le => a <= b,
            Binary::Gt => a > b,
            Binary::Ge => a >= b,
            _ => return,
        });
    }
}

/// Whether this is a number, whichever way it goes.
fn is_number(e: &Expr) -> bool {
    match e {
        Expr::Num(_) => true,
        Expr::Cond(parts) => is_number(&parts.1) && is_number(&parts.2),
        _ => false,
    }
}

/// The place in a list that a constant stands for.
fn place(e: &Expr) -> Option<usize> {
    match e {
        Expr::Num(n) if *n >= 0.0 && n.fract() == 0.0 => Some(*n as usize),
        _ => None,
    }
}

/// Whether nobody notices when this isn't calculated.
fn only_reads(e: &Expr) -> bool {
    match e {
        Expr::Num(_) | Expr::Str(_) | Expr::Bool(_) => true,
        Expr::Null | Expr::Undefined | Expr::Var(_) => true,
        Expr::Member(of, ..) => only_reads(of),
        Expr::Array(parts) => parts.iter().all(only_reads),
        Expr::Object(props) => {
            (props.iter()).all(|prop| matches!(prop, Prop::Named(_, value) if only_reads(value)))
        }
        _ => false,
    }
}

/// `a += 1` is `++a`. Texts are only joined with texts, so this is a number.
fn plus_one(e: &mut Expr) {
    if let Expr::Assign(Some(op @ (Binary::Add | Binary::Sub)), sides) = e
        && sides.1 == Expr::Num(1.0)
    {
        *e = Expr::Update {
            up: *op == Binary::Add,
            prefix: true,
            of: Box::new(std::mem::replace(&mut sides.0, Expr::Undefined)),
        };
    }
}

/// The same for an expression whose value nobody needs.
pub fn without_value(e: &mut Expr) {
    match e {
        Expr::Cond(parts) => {
            let is_nothing = |e: &Expr| *e == Expr::Undefined;
            let (op, then) = if is_nothing(&parts.2) {
                (Binary::And, &mut parts.1)
            } else if is_nothing(&parts.1) {
                (Binary::Or, &mut parts.2)
            } else {
                return;
            };
            let then = std::mem::replace(then, Expr::Undefined);
            let test = std::mem::replace(&mut parts.0, Expr::Undefined);
            *e = Expr::binary(op, test, then);
        }
        Expr::Binary(op @ (Binary::And | Binary::Or), sides) => {
            if let Expr::Unary(Unary::Not, test) = &mut sides.0 {
                sides.0 = std::mem::replace(test, Expr::Undefined);
                *op = if *op == Binary::And {
                    Binary::Or
                } else {
                    Binary::And
                };
            }
        }
        Expr::Seq(parts) => {
            parts.iter_mut().for_each(without_value);
            if parts.len() == 1 {
                *e = parts.remove(0);
            }
        }
        Expr::Unary(Unary::Not | Unary::Void, of) => {
            *e = std::mem::replace(of, Expr::Undefined);
            without_value(e);
        }
        _ => {}
    }
}
