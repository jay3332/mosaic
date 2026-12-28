//! Expressions for structs, enums and refinement types.

use super::expr::boxed;
use super::{Gen, Local};
use crate::ast::*;
use crate::program::{ORDER, RESULT};
use crate::value::Value;

impl Gen {
    pub(super) fn named_expr(
        &mut self,
        def: usize,
        args: &[Type],
        ty: &Type,
        d: u32,
    ) -> Option<Expr> {
        let given: Vec<_> = self.p.types[def]
            .params
            .iter()
            .copied()
            .zip(args.iter().cloned())
            .collect();
        match self.p.types[def].shape.clone() {
            Shape::Struct(fields) => {
                if self.chance(30) && !fields.is_empty() {
                    let on = self.alone_of(ty, d);
                    let count = self.rng.below(fields.len().min(2)) + 1;
                    let mut which: Vec<usize> = (0..fields.len()).collect();
                    self.rng.shuffle(&mut which);
                    let changed = which[..count]
                        .iter()
                        .map(|f| (*f, self.expr(&self.p.filled(&fields[*f].ty, &given), d)))
                        .collect();
                    return Some(Expr::new(Kind::With(boxed(on), changed), ty.clone()));
                }
                let mut args = self.args(&fields, &given, false, d);
                self.arrange(&mut args, &fields);
                Some(Expr::new(Kind::New(args), ty.clone()))
            }
            Shape::Enum(cases) => {
                if def == ORDER {
                    return Some(self.order_expr(d));
                }
                if def == RESULT && self.has.lambdas && self.chance(40) {
                    return self.result_expr(&args[0], &args[1], ty, d);
                }
                let case = self.rng.below(cases.len());
                let mut args = self.args(&cases[case].1, &given, false, d);
                self.arrange(&mut args, &cases[case].1);
                Some(Expr::new(
                    Kind::Case {
                        case,
                        args,
                        implied: self.chance(70),
                    },
                    ty.clone(),
                ))
            }
            Shape::Refined(..) if let Some((item, count)) = self.fixed_list_of(def) => {
                if self.chance(15) {
                    let other = self.fixed_of(ty, d);
                    let turned = self.lib(other, "reversed", Vec::new(), item.clone().list());
                    return Some(turned.converted(ty.clone()));
                }
                let items = (0..count).map(|_| self.expr(&item, d)).collect();
                Some(Expr::new(Kind::List(items), item.list()).converted(ty.clone()))
            }
            Shape::Refined(base, this, cond) => self.refined_expr(def, &base, this, &cond, ty, d),
        }
    }

    fn order_expr(&mut self, d: u32) -> Expr {
        let ty = Type::Named(ORDER, Vec::new());
        match self.rng.below(4) {
            0 => {
                let on = self.alone_of(&ty, d);
                self.lib_value(on, "reversed", ty)
            }
            1 => {
                let on = self.alone_of(&ty, d);
                let next = self.expr(&ty, d);
                self.lib(on, "then", vec![next], ty)
            }
            _ => {
                // Tuples and `float32` have no `compare` of their own.
                let of = self.matching_type(|g, t| {
                    g.is_comparable(t) && !matches!(t, Type::Tuple(_) | Type::Float32 | Type::Named(..))
                        && !matches!(t, Type::Int(k) if !matches!(k, IntKind::Int | IntKind::I64 | IntKind::U8))
                });
                let a = self.alone_of(&of, d);
                let b = self.expr(&of, d);
                self.lib(a, "compare", vec![b], ty)
            }
        }
    }

    fn result_expr(&mut self, ok: &Type, error: &Type, ty: &Type, d: u32) -> Option<Expr> {
        Some(match self.rng.below(3) {
            0 => {
                let from = self.near_type(1);
                let on = self.alone_of(&crate::program::result(from.clone(), error.clone()), d);
                let change = self.lambda(&[from], ok, d, true);
                self.lib(on, "map", vec![change], ty.clone())
            }
            1 => {
                let from = self.plain_type();
                let on = self.alone_of(&crate::program::result(ok.clone(), from.clone()), d);
                let change = self.lambda(&[from], error, d, true);
                self.lib(on, "map_error", vec![change], ty.clone())
            }
            _ => {
                let on = self.alone_of(&ok.clone().optional(), d);
                let error = self.fixed_of(error, d);
                self.lib(on, "ok_or", vec![error], ty.clone())
            }
        })
    }

    /// A value of a refinement type, for which the compiler can prove the condition.
    fn refined_expr(
        &mut self,
        def: usize,
        base: &Type,
        _this: Id,
        cond: &Expr,
        ty: &Type,
        d: u32,
    ) -> Option<Expr> {
        let bounds = bounds_of(cond);
        let whole = matches!(base, Type::Int(IntKind::Int));
        if let Some((low, high)) = bounds
            && whole
        {
            let int = |n: i128| Expr::int(n as i64);
            match self.rng.below(5) {
                0 if !self.is_hidden("clamp") => {
                    let value = self.fixed_of(&INT, d);
                    let clamped =
                        self.static_call(None, "clamp", vec![value, int(low), int(high)], INT);
                    return Some(clamped.converted(ty.clone()));
                }
                1 if low <= 0 && high > 0 => {
                    let value = self.fixed_of(&INT, d);
                    let rest = Expr::binary(Op::Rem, value, int(high + 1));
                    let positive = self.lib(rest, "abs", Vec::new(), INT);
                    return Some(positive.converted(ty.clone()));
                }
                2 if low <= 0 && high >= 0 => {
                    let value = self.fixed_of(ty, d);
                    let by = i64::from(self.rng.below(5) as u8) + 1;
                    return Some(
                        Expr::binary(Op::Div, value.converted(INT), Expr::int(by))
                            .converted(ty.clone()),
                    );
                }
                3 => {
                    let all: Vec<Local> = self
                        .locals_of(&INT)
                        .into_iter()
                        .filter(|l| !l.is_member && !l.is_var)
                        .collect();
                    if !all.is_empty() {
                        let x = self.rng.pick(&all).clone();
                        let x = || Expr::var(x.id, INT);
                        let test = Expr::new(
                            Kind::Both(
                                boxed(Expr::binary(Op::Ge, x(), int(low))),
                                boxed(Expr::binary(Op::Le, x(), int(high))),
                            ),
                            Type::Bool,
                        );
                        let other = self.simple(ty, 0)?;
                        let then = vec![Stmt::Expr(x().converted(ty.clone()))];
                        let choice = If {
                            conds: vec![Cond::Test(test)],
                            then,
                            other: Some(vec![Stmt::Expr(other)]),
                        };
                        return Some(Expr::new(Kind::If(Box::new(choice)), ty.clone()));
                    }
                }
                _ => {}
            }
        }
        let value = self.expr(base, d);
        let tested = Expr::new(Kind::Refine(def, boxed(value)), ty.clone().optional());
        let other = self.simple(ty, 0)?;
        Some(Expr::new(
            Kind::Default(boxed(tested), boxed(other)),
            ty.clone(),
        ))
    }
}

/// The bounds of a condition `self >= a && self <= b`.
pub(crate) fn bounds_of(cond: &Expr) -> Option<(i128, i128)> {
    let Kind::Both(a, b) = &cond.kind else {
        return None;
    };
    let number = |e: &Expr, sign: Op| match &e.kind {
        Kind::Binary(op, _, n) if *op == sign => match &n.kind {
            Kind::Lit(Value::Int(_, n), _) => Some(*n),
            _ => None,
        },
        _ => None,
    };
    Some((number(a, Op::Ge)?, number(b, Op::Le)?))
}
