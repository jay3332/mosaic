//! Lists whose items a loop changes. Asking in each round whether somebody else holds the list costs more than the change itself, so the loop
//! starts with
//!
//! ```c
//! int32_t *row_at = List_int_own(&row);
//! uint32_t row_count = row->head.count;
//! ```
//!
//! and uses these two for everything. That is right as long as nothing in the loop does more with the list than read and change items: nobody
//! gets a second owner of it, and it keeps its place and length. Lists that the loop only reads get the second line, because the compiler has
//! to expect that a change of an item changes any number.

use crate::maps::HashMap;

use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    Expr, ExprKind, FuncBody, LocalId, Place, PlaceRoot, PlaceStep, Program, Stmt, StmtKind,
    intrinsics,
};

use super::Fun;
use super::place::arrow_base;
use super::value::{Fx, Stops};
use crate::context::Cx;
use crate::types::layout::Repr;
use crate::types::owners::address;

/// The names of an open list in C.
#[derive(Clone, Debug)]
pub(crate) struct Opened {
    id: LocalId,
    /// The first item, when the loop changes some.
    at: Option<String>,
    /// The number of items, when the loop needs it.
    count: Option<String>,
}

/// What a loop does with one list.
#[derive(Default)]
struct Found {
    /// Something else than reading and changing items happens to it.
    is_whole: bool,
    /// It gets another value or length.
    is_changed: bool,
    /// Items are changed.
    changes_items: bool,
    /// That happens in most rounds, or in a loop inside of this one.
    is_often: bool,
    needs_count: bool,
}

struct Search<'a, 'p> {
    cx: &'a Cx<'p>,
    found: HashMap<LocalId, Found>,
    /// How many branches and loops are around.
    branches: u32,
    loops: u32,
}

/// Whether this calls an intrinsic with a local as the first argument, and which one.
pub(super) fn asks<'e>(
    program: &Program,
    e: &'e Expr,
    name: &str,
) -> Option<(LocalId, &'e [Expr])> {
    let ExprKind::Call(func, _, args) = &e.kind else {
        return None;
    };
    let FuncBody::Intrinsic(intrinsic) = &program.funcs[*func].body else {
        return None;
    };
    let (first, rest) = args.split_first()?;
    match first.kind {
        ExprKind::Local(id) if intrinsics::normalized(intrinsic.as_str()) == name => {
            Some((id, rest))
        }
        _ => None,
    }
}

impl Search<'_, '_> {
    fn of(&mut self, id: LocalId) -> &mut Found {
        self.found.entry(id).or_default()
    }

    fn branch(&mut self, e: &Expr) {
        self.branches += 1;
        self.expr(e);
        self.branches -= 1;
    }
}

impl Visitor for Search<'_, '_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Local(id) => self.of(*id).is_whole = true,
            ExprKind::Call(..) => {
                if let Some((id, _)) = asks(self.cx.program, e, "list.count") {
                    self.of(id).needs_count = true;
                } else if let Some((id, index)) = asks(self.cx.program, e, "list.at") {
                    let is_safe = self.cx.proofs.is_safe(e);
                    self.of(id).needs_count |= !is_safe;
                    index.iter().for_each(|e| self.expr(e));
                } else {
                    read::walk_expr(self, e);
                }
            }
            ExprKind::If(cond, a, b) => {
                self.expr(cond);
                self.branch(a);
                b.iter().for_each(|b| self.branch(b));
            }
            ExprKind::And(a, b) | ExprKind::Or(a, b) => {
                self.expr(a);
                self.branch(b);
            }
            ExprKind::Match(..) => {
                self.branches += 1;
                read::walk_expr(self, e);
                self.branches -= 1;
            }
            _ => read::walk_expr(self, e),
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        let is_loop = matches!(s.kind, StmtKind::While(..) | StmtKind::For { .. });
        self.loops += u32::from(is_loop);
        read::walk_stmt(self, s);
        self.loops -= u32::from(is_loop);
    }

    fn place(&mut self, place: &Place) {
        for step in &place.path {
            if let PlaceStep::Index(e) | PlaceStep::Key(e) = step {
                self.expr(e);
            }
        }
        let PlaceRoot::Local(id) = place.root else {
            return;
        };
        let is_often = self.branches == 0 || self.loops > 0;
        let is_safe = matches!(place.path.first(), Some(PlaceStep::Index(e)) if self.cx.proofs.is_index_safe(e));
        let found = self.of(id);
        if let Some(PlaceStep::Index(_)) = place.path.first() {
            found.changes_items = true;
            found.is_often |= is_often;
            found.needs_count |= !is_safe;
        } else {
            found.is_changed = true;
        }
    }
}

impl<'p> Fun<'_, 'p> {
    /// Opens lists for a loop with these parts. Gives how many were open before, for [`Fun::close`].
    /// `wanted`: lists whose number of items has to be there.
    pub(crate) fn open(&mut self, parts: &[&'p Expr], waits: bool, wanted: &[LocalId]) -> usize {
        let before = self.opened.len();
        // What a `defer` does with a list is written wherever the code leaves.
        if waits || self.has_defer || self.is_dead {
            return before;
        }
        let mut search = Search {
            cx: self.cx,
            found: HashMap::default(),
            branches: 0,
            loops: 0,
        };
        parts.iter().for_each(|e| search.expr(e));
        let mut found: Vec<(LocalId, Found)> = search.found.into_iter().collect();
        found.retain(|(id, f)| {
            !f.is_changed
                && self.opened.iter().all(|o| o.id != *id)
                && matches!(self.cx.layouts.get(self.locals[*id].ty).repr, Repr::List(_))
                && self.vars[*id].is_some()
        });
        found.sort_by_key(|(id, _)| *id);
        let is_open = |f: &Found| f.changes_items && f.is_often && !f.is_whole;
        if before == 0 && !found.iter().any(|(_, f)| is_open(f)) {
            found.retain(|(id, _)| wanted.contains(id));
        }
        for (id, f) in found {
            if f.changes_items && !is_open(&f) {
                continue;
            }
            let var = self.var(id);
            let is_alive = var.slot.is_some_and(|slot| self.is_live(slot));
            if f.changes_items && !is_alive || !f.changes_items && !f.needs_count {
                continue;
            }
            let Repr::List(item) = self.cx.layouts.get(self.locals[id].ty).repr else {
                continue;
            };
            // `*rows`, `f->rows` and `c->rows` are all called `rows`.
            let mut words = (var.place).rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_');
            let name = words.find(|word| word.starts_with(|c: char| !c.is_ascii_digit()));
            let name = name.unwrap_or("list").to_owned();
            let at = f.changes_items.then(|| {
                let at = self.names.unique(format!("{name}_at"));
                let (list, item) = (
                    self.cx.ty(&mut self.needs, self.locals[id].ty).to_owned(),
                    self.cx.ty(&mut self.needs, item).to_owned(),
                );
                let space = if item.ends_with('*') { "" } else { " " };
                self.stmt(
                    &format!("{item}{space}*{at} = {list}_own({})", address(&var.place)),
                    Fx {
                        writes: super::value::bit(id),
                        ..Fx::NONE
                    },
                );
                at
            });
            let count = f.needs_count.then(|| {
                let count = self.names.unique(format!("{name}_count"));
                let list = arrow_base(&var.place);
                self.stmt(
                    &format!("uint32_t {count} = {list}->head.count"),
                    Fx {
                        reads: super::value::bit(id),
                        ..Fx::NONE
                    },
                );
                count
            });
            self.declared += 1;
            self.opened.push(Opened { id, at, count });
        }
        before
    }

    /// Ends what was opened for a loop.
    pub(crate) fn close(&mut self, before: usize) {
        self.opened.truncate(before);
    }

    fn opened(&self, id: LocalId) -> Option<&Opened> {
        self.opened.iter().find(|o| o.id == id)
    }

    /// The same for a local.
    pub(super) fn count_of(&self, id: LocalId) -> Option<&str> {
        self.opened(id)?.count.as_deref()
    }

    /// The number of items of an open list, when it is known.
    pub(crate) fn open_count(&self, list: &Expr) -> Option<&str> {
        let ExprKind::Local(id) = list.kind else {
            return None;
        };
        self.opened(id)?.count.as_deref()
    }

    /// An item of an open list. `at` says where, when the index can be wrong.
    pub(crate) fn open_item(
        &self,
        id: LocalId,
        index: &str,
        at: Option<String>,
        access: &Expr,
    ) -> Option<(String, Fx)> {
        let Opened {
            at: items, count, ..
        } = self.opened(id)?;
        let items = match items {
            Some(items) => items.clone(),
            // Only the number is known.
            None if at.is_some() => format!("{}->at", arrow_base(&self.vars[id].as_ref()?.place)),
            None => return None,
        };
        Some(match (at, count) {
            (None, _) => (format!("{items}[{index}]"), Fx::RELIES),
            (Some(at), Some(count)) => (
                if self.is_sure(access) {
                    format!("{items}[mos_sure_index({index}, {count}, {at})]")
                } else {
                    format!("{items}[mos_index({index}, {count}, {at})]")
                },
                Fx {
                    stops: Stops::Any,
                    ..Fx::NONE
                },
            ),
            (Some(_), None) => return None,
        })
    }
}
