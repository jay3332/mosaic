//! Where the values of locals come from, and which locals change.

use std::collections::BTreeSet;

use mosaic_base::{BitSet, Idx, IndexVec};

use super::{effect::Table, keep::each_name};
use crate::{
    Arm, CellId, CompUse, Conversion, Expr, ExprKind, FuncBody, Iter, Local, LocalId, Pattern,
    Place, PlaceRoot, ServiceId, Stmt, StmtKind, Ty, TyId, intrinsics,
    visit::{Visitor, read},
};

/// The places that a value can be a part of. Empty when that is a constant, or something that is kept as long as it is needed.
#[derive(Clone, Debug, Default)]
pub(super) struct Origin {
    /// With all the locals that these point into themselves.
    pub locals: BTreeSet<LocalId>,
    pub cells: BTreeSet<CellId>,
    pub services: BTreeSet<ServiceId>,
}

impl Origin {
    fn add(&mut self, other: &Self) {
        self.locals.extend(&other.locals);
        self.cells.extend(&other.cells);
        self.services.extend(&other.services);
    }
}

/// Facts about the locals of one body that don't depend on the order in which things happen.
pub(super) struct Origins {
    /// `None` when a local has a new value or can't point into the place where its value comes from.
    pub of: IndexVec<LocalId, Option<Origin>>,
    /// Locals that can point into each local.
    pub borrowers: IndexVec<LocalId, Vec<LocalId>>,
    /// Locals that can point into cells.
    pub from_cells: Vec<LocalId>,
    /// Locals that get another value, or a part of one.
    pub changed: BitSet,
    /// Locals that are read at an unknown time.
    pub forever: BitSet,
}

pub(super) fn find(
    table: &Table<'_>,
    locals: &IndexVec<LocalId, Local>,
    given: usize,
    body: &Expr,
) -> Origins {
    let mut marks = Marks::default();
    marks.expr(body);
    let mut finder = Finder {
        table,
        out: Origins {
            of: (0..locals.len()).map(|_| None).collect(),
            borrowers: (0..locals.len()).map(|_| Vec::new()).collect(),
            from_cells: Vec::new(),
            changed: marks.changed,
            forever: marks.forever,
        },
        order: (0..locals.len())
            .map(|i| if i < given { 1 } else { 0 })
            .collect(),
        next: 2,
    };
    finder.expr(body);
    finder.out
}

#[derive(Default)]
struct Marks {
    changed: BitSet,
    forever: BitSet,
}

impl Visitor for Marks {
    fn place(&mut self, place: &Place) {
        if let PlaceRoot::Local(id) = place.root {
            self.changed.insert(id.index());
        }
        read::walk_place(self, place);
    }
    fn comp_use(&mut self, usage: &CompUse) {
        struct All<'a>(&'a mut Marks);
        impl Visitor for All<'_> {
            fn local(&mut self, id: &LocalId) {
                self.0.forever.insert(id.index());
            }
        }
        read::walk_comp_use(&mut All(self), usage);
    }
}

/// Goes through a body in the order of evaluation.
struct Finder<'a, 'p> {
    table: &'a Table<'p>,
    out: Origins,
    /// When each local was introduced. 0: not yet, or in code that runs at another time.
    order: IndexVec<LocalId, u32>,
    next: u32,
}

impl Finder<'_, '_> {
    /// Sets a new local.
    fn set(&mut self, id: LocalId, origin: Option<Origin>) {
        self.order[id] = self.next;
        self.next += 1;
        let is_fixed =
            !self.out.changed.contains(id.index()) && !self.out.forever.contains(id.index());
        let Some(origin) = origin.filter(|_| is_fixed) else {
            return;
        };
        for local in &origin.locals {
            self.out.borrowers[*local].push(id);
        }
        if !origin.cells.is_empty() || !origin.services.is_empty() {
            self.out.from_cells.push(id);
        }
        self.out.of[id] = Some(origin);
    }

    fn set_all(&mut self, pattern: &Pattern, origin: Option<&Origin>) {
        each_name(pattern, &mut |id| self.set(id, origin.cloned()));
    }

    /// The places that a value can be a part of, if it isn't a new one. A local that was introduced after `since` is gone when
    /// the value is used.
    fn origin(&self, e: &Expr, since: u32) -> Option<Origin> {
        match &e.kind {
            ExprKind::Local(id) => {
                if self.order[*id] == 0 || self.order[*id] >= since {
                    return None;
                }
                let mut origin = self.out.of[*id].clone().unwrap_or_default();
                origin.locals.insert(*id);
                Some(origin)
            }
            ExprKind::Cell(id) => Some(Origin {
                cells: [*id].into(),
                ..Origin::default()
            }),
            ExprKind::ServiceCell(id, _) => Some(Origin {
                services: [*id].into(),
                ..Origin::default()
            }),
            ExprKind::Global(_) => Some(Origin::default()),
            // A cell of another instance.
            ExprKind::Field(of, _)
                if matches!(self.table.program.types.get(of.ty), Ty::Service(..)) =>
            {
                None
            }
            ExprKind::Field(of, _)
            | ExprKind::Some(of)
            | ExprKind::CheckRefined(_, of)
            | ExprKind::Convert(Conversion::Refine | Conversion::Wrap, of)
            | ExprKind::Try { value: of, .. } => self.origin(of, since),
            ExprKind::Call(func, _, args) => match &self.table.program.funcs[*func].body {
                FuncBody::Intrinsic(name) if gives_part(name.as_str()) => {
                    self.origin(args.first()?, since)
                }
                _ => None,
            },
            ExprKind::Block(_, Some(value)) => self.origin(value, since),
            ExprKind::If(_, a, Some(b)) => self.either([&**a, &**b], since),
            ExprKind::Match(_, arms) => self.either(arms.iter().map(|arm| &arm.body), since),
            _ => None,
        }
    }

    fn either<'x>(&self, ways: impl IntoIterator<Item = &'x Expr>, since: u32) -> Option<Origin> {
        let mut found: Option<Origin> = None;
        for way in ways {
            if self.never_ends(way) {
                continue;
            }
            let origin = self.origin(way, since)?;
            found.get_or_insert_default().add(&origin);
        }
        found
    }

    fn never_ends(&self, e: &Expr) -> bool {
        matches!(self.table.program.types.get(e.ty), Ty::Never)
            || matches!(e.kind, ExprKind::Convert(Conversion::FromNever, _))
    }

    fn has_items(&self, ty: TyId) -> bool {
        matches!(
            self.table.program.types.get(ty),
            Ty::List(_) | Ty::Set(_) | Ty::Map(..)
        )
    }
}

/// Intrinsics that give a part of their first argument.
fn gives_part(name: &str) -> bool {
    let name = intrinsics::normalized(name);
    ["list.at", "list.get", "map.get"].contains(&name.as_str())
}

impl Visitor for Finder<'_, '_> {
    fn expr(&mut self, e: &Expr) {
        let since = self.next;
        match &e.kind {
            ExprKind::Match(value, arms) => {
                self.expr(value);
                let origin = self.origin(value, since);
                for Arm {
                    pattern,
                    guard,
                    body,
                } in arms
                {
                    self.set_all(pattern, origin.as_ref());
                    guard.iter().for_each(|guard| self.expr(guard));
                    self.expr(body);
                }
            }
            ExprKind::Is(value, pattern) => {
                self.expr(value);
                let origin = self.origin(value, since);
                self.set_all(pattern, origin.as_ref());
            }
            _ => read::walk_expr(self, e),
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        let since = self.next;
        match &s.kind {
            StmtKind::Let(id, e) => {
                self.expr(e);
                let origin = self.origin(e, since);
                self.set(*id, origin);
            }
            StmtKind::LetPattern(pattern, e, or_else) => {
                self.expr(e);
                let origin = self.origin(e, since);
                self.set_all(pattern, origin.as_ref());
                or_else.iter().for_each(|e| self.expr(e));
            }
            StmtKind::For {
                pattern,
                iter: Iter::Value(value),
                body,
            } => {
                self.expr(value);
                // The loop keeps a new collection until it ends.
                let origin = self.origin(value, since).unwrap_or_default();
                let origin = self.has_items(value.ty).then_some(origin);
                self.set_all(pattern, origin.as_ref());
                self.expr(body);
            }
            StmtKind::For {
                pattern,
                iter: Iter::Range { start, end, .. },
                body,
            } => {
                self.expr(start);
                self.expr(end);
                self.set_all(pattern, None);
                self.expr(body);
            }
            _ => read::walk_stmt(self, s),
        }
    }

    // Not when this body runs.
    fn comp_use(&mut self, _: &CompUse) {}
}
