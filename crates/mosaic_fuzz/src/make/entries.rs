//! Entries of maps that are read, changed and put back, often with something in between: the compilers may take the value out meanwhile.

use std::rc::Rc;

use super::Gen;
use super::expr::boxed;
use crate::ast::*;

impl Gen {
    /// `var m = …`, `let k = …`, `var x = m[k] ?? …`, a change of `x`, and `m[k] = x`.
    pub(super) fn entry(&mut self, d: u32) -> Vec<Stmt> {
        let known = |l: &super::Local| match &l.ty {
            Type::Map(_, value) => !l.is_member && matches!(**value, Type::List(_) | Type::Str),
            _ => false,
        };
        let maps: Vec<_> = self.variables().into_iter().filter(known).collect();
        let mut stmts = Vec::new();
        let (map, ty) = if maps.is_empty() || self.chance(40) {
            let key = self.rng.pick(&[INT, Type::Str, Type::Bool]).clone();
            let value = self
                .rng
                .pick(&[INT.list(), Type::Str.list(), Type::Str])
                .clone();
            let ty = Type::Map(Rc::new(key), Rc::new(value));
            let id = self.variable(ty.clone(), true, d, &mut stmts);
            (id, ty)
        } else {
            let map = self.rng.pick(&maps).clone();
            (map.id, map.ty)
        };
        let Type::Map(key_type, value_type) = &ty else {
            unreachable!("only maps are looked for");
        };
        let may_change = self.chance(25);
        let key = self.variable((**key_type).clone(), may_change, d.min(1), &mut stmts);
        let entry = |ty: Type| {
            let map = Expr::var(map, ty.clone());
            let key = Expr::var(key, (**key_type).clone());
            Expr::new(
                Kind::Index(boxed(map), boxed(key)),
                (**value_type).clone().optional(),
            )
        };
        let other = self.expr(value_type, d.min(1));
        let start = Kind::Default(boxed(entry(ty.clone())), boxed(other));
        let value = self.name();
        self.bind(value, (**value_type).clone(), true);
        stmts.push(Stmt::Let {
            mutable: true,
            pat: Pat::Name(value),
            ty: Some((**value_type).clone()),
            value: Expr::new(start, (**value_type).clone()),
            other: None,
        });
        let inner = d.saturating_sub(1);
        if self.chance(35) {
            stmts.extend(self.between(inner));
        }
        let on = Place {
            root: Root::Local(value),
            path: Vec::new(),
            ty: (**value_type).clone(),
        };
        stmts.push(match &**value_type {
            Type::List(item) => Stmt::Mutate {
                on,
                name: "push",
                args: vec![LibArg {
                    label: None,
                    value: self.expr(item, d.min(1)),
                }],
                into: None,
            },
            ty => {
                let more = self.expr(ty, d.min(1));
                let more = self.keep(more);
                Stmt::Assign(on, Some(Op::Add), more)
            }
        });
        if self.chance(35) {
            stmts.extend(self.between(inner));
        }
        let place = Place {
            root: Root::Local(map),
            path: vec![Step::Index(Expr::var(key, (**key_type).clone()))],
            ty: (**value_type).clone(),
        };
        let value = Expr::var(value, (**value_type).clone());
        stmts.push(Stmt::Assign(place, None, value));
        stmts
    }

    /// Any statement but `defer`: `main` doesn't try those, so it wouldn't know the new names.
    fn between(&mut self, d: u32) -> Vec<Stmt> {
        let mut stmts = self.stmt(d);
        stmts.retain(|stmt| !matches!(stmt, Stmt::Defer(_)));
        stmts
    }

    fn variable(&mut self, ty: Type, mutable: bool, d: u32, stmts: &mut Vec<Stmt>) -> Id {
        let value = self.expr(&ty, d);
        let id = self.name();
        self.bind(id, ty.clone(), mutable);
        stmts.push(Stmt::Let {
            mutable,
            pat: Pat::Name(id),
            ty: Some(ty),
            value,
            other: None,
        });
        id
    }
}
