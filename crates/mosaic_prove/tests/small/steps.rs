//! Statements.

use mosaic_ir::{
    BinaryOp, Const, Dim, Expr, ExprKind, Iter, Place, PlaceRoot, PlaceStep, Stmt, StmtKind, Ty, TyId, TypeTable as T, builder::make,
};
use mosaic_syntax::ast::{self, ExprKind as E, StmtKind as S};

use super::code::boxed;
use super::{Env, Small};

impl Small {
    pub(super) fn stmt(&mut self, s: &ast::Stmt, env: &mut Env, out: &mut Vec<Stmt>) {
        let kind = match &s.kind {
            S::Let {
                mutable,
                pattern,
                ty,
                value,
                ..
            } => {
                let want = ty.as_ref().map(|ty| self.ty(ty));
                let value = self.expr(value, want, env);
                match &pattern.kind {
                    ast::PatternKind::Name(name) => {
                        StmtKind::Let(env.local(*name, value.ty, *mutable), value)
                    }
                    _ => {
                        let pattern = self.pattern(pattern, value.ty, env);
                        StmtKind::LetPattern(pattern, value, None)
                    }
                }
            }
            S::Assign { target, op, value } => {
                let target = self.expr(target, None, env);
                let ty = target.ty;
                let place = place_of(target);
                let value = self.expr(value, Some(ty), env);
                match op {
                    None => StmtKind::Assign(place, value),
                    Some(ast::BinaryOp::Add) => StmtKind::AssignOp(BinaryOp::Add, place, value),
                    Some(ast::BinaryOp::Sub) => StmtKind::AssignOp(BinaryOp::Sub, place, value),
                    Some(ast::BinaryOp::Mul) => StmtKind::AssignOp(BinaryOp::Mul, place, value),
                    Some(op) => panic!("{op:?}="),
                }
            }
            S::Expr(e) => StmtKind::Expr(self.expr(e, Some(T::VOID), env)),
            S::Return(value) => {
                let ret = env.ret;
                let value = value.as_ref().map(|e| self.expr(e, ret, env));
                StmtKind::Return(value)
            }
            S::Break => StmtKind::Break,
            S::Continue => StmtKind::Continue,
            S::While(cond, body) => {
                let names = env.names.len();
                let cond = self.condition(cond, env);
                let body = self.block(body, None, env, true);
                env.names.truncate(names);
                StmtKind::While(cond, body)
            }
            S::For {
                pattern,
                iter,
                body,
                ..
            } => {
                let names = env.names.len();
                let (iter, ty) = match &iter.kind {
                    E::Range {
                        exclusive,
                        start,
                        end,
                    } => {
                        let start = self.expr(start, Some(T::INT), env);
                        let end = self.expr(end, Some(T::INT), env);
                        let exclusive = *exclusive;
                        (
                            Iter::Range {
                                start,
                                end,
                                exclusive,
                            },
                            T::INT,
                        )
                    }
                    _ => {
                        let list = self.expr(iter, None, env);
                        let (Ty::List(item) | Ty::Set(item)) = *self.base(list.ty) else {
                            panic!("a list")
                        };
                        (Iter::Value(list), item)
                    }
                };
                let pattern = self.pattern(pattern, ty, env);
                let body = self.block(body, None, env, true);
                env.names.truncate(names);
                StmtKind::For {
                    pattern,
                    iter,
                    body,
                }
            }
            other => panic!("not supported: {other:?}"),
        };
        out.push(Stmt { kind, span: s.span });
    }

    /// The share of the free space that `fill` asks for: `true`, `2` or a number.
    pub(super) fn weight(&mut self, value: Expr) -> Expr {
        let float = |v: f64| make(ExprKind::Const(Const::Float(v)), T::FLOAT);
        match (&value.kind, value.ty) {
            (ExprKind::Const(Const::Int(v)), _) => float(*v as f64),
            (_, T::BOOL) => {
                let kind =
                    ExprKind::If(boxed(value), boxed(float(1.0)), Some(boxed(float(0.0))));
                make(kind, T::FLOAT)
            }
            _ => value,
        }
    }

    pub(super) fn is_number(&self, ty: TyId) -> bool {
        matches!(
            self.base(ty),
            Ty::Float | Ty::Dim(Dim::Px | Dim::Ratio | Dim::Deg | Dim::Fr)
        )
    }
}

/// An expression as something that can be assigned to.
pub(super) fn place_of(e: Expr) -> Place {
    let ty = e.ty;
    match e.kind {
        ExprKind::Local(id) => Place {
            root: PlaceRoot::Local(id),
            path: Vec::new(),
            ty,
        },
        ExprKind::Cell(id) => Place {
            root: PlaceRoot::Cell(id),
            path: Vec::new(),
            ty,
        },
        ExprKind::Field(of, index) => {
            let mut place = place_of(*of);
            place.path.push(PlaceStep::Field(index));
            Place { ty, ..place }
        }
        // `xs[i]` was made a call.
        ExprKind::Call(_, _, mut args) if args.len() == 2 => {
            let index = args.pop().expect("an index");
            let mut place = place_of(args.pop().expect("a list"));
            place.path.push(PlaceStep::Index(index));
            Place { ty, ..place }
        }
        other => panic!("can't assign to {other:?}"),
    }
}
