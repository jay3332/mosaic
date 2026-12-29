//! `Bytes`, which is a `Uint8Array` and not an array as other lists are: how it is made, and how it changes, by section 5 of the runtime's README.
//!
//! It can't grow. So whatever changes its length puts another one in its place, with a call that takes some 50 ns. A variable that gets item after
//! item in a loop is faster: it has a buffer with room at its end, and a second variable counts the items. Reading it cuts off the room.

use mosaic_base::{Idx, Span};
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    Expr, ExprKind, FuncBody, IntTy, Local, LocalId, Place, PlaceRoot, Program, Stmt, StmtKind, Ty,
    TyId, intrinsics,
};

use super::make::new;
use super::place::{Spot, mentions};
use super::types::Types;
use super::{Gen, Slot};
use crate::js::tree::StmtKind as Js;
use crate::js::{self, Var};

impl Types<'_> {
    /// Whether values of a type are a `Uint8Array`.
    pub fn is_bytes(&self, ty: TyId) -> bool {
        matches!(self.get(ty), Ty::List(item) if *self.get(*item) == Ty::Int(IntTy::U8))
    }
}

/// A variable that grows: its buffer, and how many items it has.
#[derive(Clone, Copy)]
pub(super) struct Growing {
    buffer: Var,
    count: Var,
}

/// The locals of a body that only get more items, in a loop, or another value as a whole.
pub(super) fn growing(types: &Types, program: &Program, decls: &[Local], body: &Expr) -> Vec<bool> {
    if !decls
        .iter()
        .any(|decl| decl.mutable && types.is_bytes(decl.ty))
    {
        return Vec::new();
    }
    let mut found = Found {
        program,
        loops: 0,
        declared: vec![false; decls.len()],
        pushed: vec![false; decls.len()],
        changed: vec![false; decls.len()],
    };
    found.expr(body);
    (decls.iter().enumerate())
        .map(|(i, decl)| {
            let grows = found.declared[i] && found.pushed[i] && !found.changed[i];
            grows && types.is_bytes(decl.ty)
        })
        .collect()
}

struct Found<'p> {
    program: &'p Program,
    loops: u32,
    /// By `let` or `var`, without a pattern.
    declared: Vec<bool>,
    /// In a loop.
    pushed: Vec<bool>,
    /// In any other way than by `push`.
    changed: Vec<bool>,
}

impl Found<'_> {
    fn changed(&mut self, place: &Place) {
        if let PlaceRoot::Local(id) = place.root {
            self.changed[id.index()] = true;
        }
    }
}

impl Visitor for Found<'_> {
    fn stmt(&mut self, s: &Stmt) {
        let is_loop = matches!(s.kind, StmtKind::While(..) | StmtKind::For { .. });
        match &s.kind {
            StmtKind::Let(id, _) => self.declared[id.index()] = true,
            StmtKind::Assign(place, _) if !place.path.is_empty() => self.changed(place),
            StmtKind::AssignOp(_, place, _) => self.changed(place),
            _ => {}
        }
        self.loops += u32::from(is_loop);
        walk::walk_stmt(self, s);
        self.loops -= u32::from(is_loop);
    }

    fn expr(&mut self, e: &Expr) {
        if let ExprKind::CallMut(func, _, place, _) = &e.kind {
            let is_push = place.path.is_empty()
                && matches!(&self.program.funcs[*func].body, FuncBody::Intrinsic(name)
                    if intrinsics::normalized(name.as_str()) == "list.push");
            match place.root {
                PlaceRoot::Local(id) if is_push => self.pushed[id.index()] |= self.loops > 0,
                _ => self.changed(place),
            }
        }
        walk::walk_expr(self, e);
    }
}

impl<'p> Gen<'p> {
    /// The list of a type with the items of a new array.
    pub(super) fn list_of(&mut self, items: js::Expr, ty: TyId) -> js::Expr {
        if !self.types.is_bytes(ty) {
            return items;
        }
        match items {
            js::Expr::Array(items) if items.is_empty() => self.of_runtime("noBytes"),
            items => new("Uint8Array", vec![items]),
        }
    }

    /// Declares a variable that grows. False if it isn't one.
    pub(super) fn declare_growing(&mut self, local: LocalId, value: &js::Expr) -> bool {
        if !self
            .body
            .grows
            .get(local.index())
            .is_some_and(|grows| *grows)
        {
            return false;
        }
        let grown = Growing {
            buffer: self.changing_var(self.local_name(local)),
            count: self.changing_var("n"),
        };
        let at = self.at;
        for (var, value) in [
            (grown.buffer, value.clone()),
            (grown.count, js::Expr::from(grown.buffer).member("length")),
        ] {
            let kind = js::Stmt::variable(var, Some(value)).kind;
            self.out.push(js::Stmt { kind, at });
        }
        let value = self.call(
            "cut",
            vec![grown.buffer.into(), grown.count.into()],
            Span::default(),
        );
        self.body.locals[local.index()] = Slot { value, owns: true };
        self.body.growing.insert(local, grown);
        true
    }

    /// The variable that a place is, if it grows.
    pub(super) fn growing_root(&self, root: PlaceRoot) -> Option<Growing> {
        match root {
            PlaceRoot::Local(id) => self.body.growing.get(&id).copied(),
            PlaceRoot::Cell(_) => None,
        }
    }

    fn does(&mut self, e: js::Expr) {
        self.out.push(js::Stmt {
            kind: Js::Expr(e),
            at: self.at,
        });
    }

    /// `out = value`
    pub(super) fn assign_growing(&mut self, to: Growing, value: js::Expr) {
        self.does(js::Expr::assign(to.buffer.into(), value));
        let count = js::Expr::from(to.buffer).member("length");
        self.does(js::Expr::assign(to.count.into(), count));
    }

    /// `out.push(value)`
    pub(super) fn push_growing(&mut self, to: Growing, value: js::Expr) {
        // The count changes before the value is evaluated.
        let value = if mentions(&value, to.count) || mentions(&value, to.buffer) {
            self.stable("v", value)
        } else {
            value
        };
        let room = self.call(
            "room",
            vec![to.buffer.into(), to.count.into()],
            Span::default(),
        );
        self.does(js::Expr::assign(to.buffer.into(), room));
        let next = js::Expr::Update {
            up: true,
            prefix: false,
            of: Box::new(to.count.into()),
        };
        let place = js::Expr::from(to.buffer).index(next);
        self.does(js::Expr::assign(place, value));
    }

    /// `out.count` and `out[i]` without cutting anything off.
    pub(super) fn read_growing(
        &mut self,
        e: &'p Expr,
        name: &str,
        args: &'p [Expr],
    ) -> Option<js::Expr> {
        let ExprKind::Local(id) = args.first()?.kind else {
            return None;
        };
        let of = *self.body.growing.get(&id)?;
        if args.get(1).is_some_and(|i| self.may_change(&args[0], i)) {
            return None;
        }
        match name {
            "list.count" => Some(of.count.into()),
            "list.at" => {
                let i = self.value(&args[1], super::Want::Read);
                let buffer = js::Expr::from(of.buffer);
                Some(if self.facts.is_safe(e) {
                    buffer.index(i)
                } else {
                    self.call("itemBefore", vec![buffer, of.count.into(), i], self.at)
                })
            }
            _ => None,
        }
    }

    /// Calls a function of the library that changes the length of bytes, which are at a spot. Gives the item that was taken out.
    pub(super) fn change_bytes(
        &mut self,
        name: &str,
        mut spot: Spot,
        is_root: bool,
        args: Vec<js::Expr>,
        is_safe: bool,
        is_used: bool,
    ) -> js::Expr {
        let at = self.at;
        if name == "list.remove" {
            let index = args.into_iter().next().expect("the position");
            // It is read twice.
            let index = self.stable("i", index);
            let own = self.take(&spot, is_root);
            let item = if is_used && is_safe {
                self.stable("item", own.clone().index(index.clone()))
            } else if is_used {
                let item = self.call("item", vec![own.clone(), index.clone()], at);
                self.stable("item", item)
            } else {
                js::Expr::Undefined
            };
            spot.checked = self.call("dropByte", vec![own, index], at);
            self.does(js::Expr::assign(spot.get, spot.checked));
            return item;
        }
        let mut all = vec![spot.checked, spot.owner];
        all.extend(args);
        let changed = match name {
            "list.push" => self.call("pushByte", all, Span::default()),
            "list.insert" => self.call("insertByte", all, at),
            name => unreachable!("`{name}` doesn't change a list"),
        };
        self.does(js::Expr::assign(spot.get, changed));
        js::Expr::Undefined
    }
}
