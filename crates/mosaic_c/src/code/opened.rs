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
    Conversion, Expr, ExprKind, FuncBody, LocalId, Place, PlaceRoot, PlaceStep, Program, Stmt,
    StmtKind, TyId, intrinsics,
};

use super::Fun;
use super::place::arrow_base;
use super::value::{Fx, Stops, member};
use crate::context::Cx;
use crate::types::layout::Repr;
use crate::types::owners::address;

/// A local, or a field of one: `cells`, `self.cells`, `self.table.cells`.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) struct Spot {
    pub local: LocalId,
    pub fields: Vec<u32>,
}

impl Spot {
    /// The spot that an expression reads.
    pub fn of(e: &Expr) -> Option<Self> {
        match &e.kind {
            ExprKind::Local(local) => Some(Self::from(*local)),
            ExprKind::Field(of, field) => {
                let mut spot = Self::of(of)?;
                spot.fields.push(*field);
                Some(spot)
            }
            ExprKind::Convert(Conversion::Refine, of) => Self::of(of),
            _ => None,
        }
    }

    /// The spot where a place begins, and the first step that is no field.
    pub fn of_place(place: &Place) -> Option<(Self, Option<&PlaceStep>)> {
        let PlaceRoot::Local(local) = place.root else {
            return None;
        };
        let mut fields = Vec::new();
        for step in &place.path {
            let PlaceStep::Field(field) = step else {
                return Some((Self { local, fields }, Some(step)));
            };
            fields.push(*field);
        }
        Some((Self { local, fields }, None))
    }

    /// Whether another spot is this one or a part of it.
    pub fn holds(&self, other: &Self) -> bool {
        self.local == other.local && other.fields.starts_with(&self.fields)
    }
}

impl From<LocalId> for Spot {
    fn from(local: LocalId) -> Self {
        Self {
            local,
            fields: Vec::new(),
        }
    }
}

/// The names of an open list in C.
#[derive(Clone, Debug)]
pub(crate) struct Opened {
    spot: Spot,
    /// The first item, when the loop changes some.
    at: Option<String>,
    /// The number of items, when the loop needs it.
    count: Option<String>,
    /// It is no list, but a part of one: see `parts.rs`.
    is_part: bool,
}

impl Opened {
    pub fn part(spot: Spot, at: String, count: String) -> Self {
        Self {
            spot,
            at: Some(at),
            count: Some(count),
            is_part: true,
        }
    }
}

/// What a loop does with one list.
#[derive(Default)]
struct Found {
    /// Items are changed.
    changes_items: bool,
    /// That happens in most rounds, or in a loop inside of this one.
    is_often: bool,
    needs_count: bool,
}

struct Search<'a, 'p> {
    cx: &'a Cx<'p>,
    found: HashMap<Spot, Found>,
    /// Something else than reading and changing items happens to these.
    whole: Vec<Spot>,
    /// These get another value or length.
    changed: Vec<Spot>,
    /// How many branches and loops are around.
    branches: u32,
    loops: u32,
}

/// Whether this calls an intrinsic with a spot as the first argument, and which one.
pub(super) fn asks<'e>(program: &Program, e: &'e Expr, name: &str) -> Option<(Spot, &'e [Expr])> {
    let ExprKind::Call(func, _, args) = &e.kind else {
        return None;
    };
    let FuncBody::Intrinsic(intrinsic) = &program.funcs[*func].body else {
        return None;
    };
    let (first, rest) = args.split_first()?;
    (intrinsics::normalized(intrinsic.as_str()) == name)
        .then(|| Some((Spot::of(first)?, rest)))
        .flatten()
}

impl Search<'_, '_> {
    fn of(&mut self, spot: Spot) -> &mut Found {
        self.found.entry(spot).or_default()
    }

    fn branch(&mut self, e: &Expr) {
        self.branches += 1;
        self.expr(e);
        self.branches -= 1;
    }
}

impl Visitor for Search<'_, '_> {
    fn expr(&mut self, e: &Expr) {
        if let Some(spot) = Spot::of(e) {
            self.whole.push(spot);
            return;
        }
        match &e.kind {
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
        let Some((spot, step)) = Spot::of_place(place) else {
            return;
        };
        let Some(PlaceStep::Index(index)) = step else {
            self.changed.push(spot);
            return;
        };
        let is_often = self.branches == 0 || self.loops > 0;
        let is_safe = self.cx.proofs.is_index_safe(index);
        let found = self.of(spot);
        found.changes_items = true;
        found.is_often |= is_often;
        found.needs_count |= !is_safe;
    }
}

impl<'p> Fun<'_, 'p> {
    /// Opens lists for a loop with these parts. Gives how many were open before, for [`Fun::close`].
    /// `wanted`: lists whose number of items has to be there.
    pub(crate) fn open(&mut self, parts: &[&'p Expr], waits: bool, wanted: &[Spot]) -> usize {
        let before = self.opened.len();
        // What a `defer` does with a list is written wherever the code leaves.
        if waits || self.has_defer || self.is_dead {
            return before;
        }
        let mut search = Search {
            cx: self.cx,
            found: HashMap::default(),
            whole: Vec::new(),
            changed: Vec::new(),
            branches: 0,
            loops: 0,
        };
        parts.iter().for_each(|e| search.expr(e));
        let (whole, changed) = (search.whole, search.changed);
        let mut found: Vec<(Spot, Found)> = search.found.into_iter().collect();
        found.retain(|(spot, _)| {
            !changed.iter().any(|c| c.holds(spot))
                && self.opened(spot).is_none()
                && self.list_at_spot(spot).is_some()
        });
        found.sort_by(|(a, _), (b, _)| a.cmp(b));
        let is_open = |spot: &Spot, f: &Found| {
            f.changes_items && f.is_often && !whole.iter().any(|w| w.holds(spot))
        };
        if before == 0 && !found.iter().any(|(spot, f)| is_open(spot, f)) {
            found.retain(|(spot, _)| wanted.contains(spot));
        }
        for (spot, f) in found {
            if f.changes_items && !is_open(&spot, &f) {
                continue;
            }
            let id = spot.local;
            let var = self.var(id);
            let is_alive = var.slot.is_some_and(|slot| self.is_live(slot));
            if f.changes_items && !is_alive || !f.changes_items && !f.needs_count {
                continue;
            }
            let Some((place, ty, item)) = self.list_at_spot(&spot) else {
                continue;
            };
            // `*rows`, `f->rows` and `c->rows` are all called `rows`.
            let mut words = place.rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_');
            let name = words.find(|word| word.starts_with(|c: char| !c.is_ascii_digit()));
            let name = name.unwrap_or("list").to_owned();
            let at = f.changes_items.then(|| {
                let at = self.names.unique(format!("{name}_at"));
                let (list, item) = (
                    self.cx.ty(&mut self.needs, ty).to_owned(),
                    self.cx.ty(&mut self.needs, item).to_owned(),
                );
                let space = if item.ends_with('*') { "" } else { " " };
                self.stmt(
                    &format!("{item}{space}*{at} = {list}_own({})", address(&place)),
                    Fx {
                        writes: super::value::bit(id),
                        ..Fx::NONE
                    },
                );
                at
            });
            let count = f.needs_count.then(|| {
                let count = self.names.unique(format!("{name}_count"));
                let list = arrow_base(&place);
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
            self.opened.push(Opened {
                spot,
                at,
                count,
                is_part: false,
            });
        }
        before
    }

    /// Ends what was opened for a loop.
    pub(crate) fn close(&mut self, before: usize) {
        self.opened.truncate(before);
    }

    fn opened(&self, spot: &Spot) -> Option<&Opened> {
        self.opened.iter().find(|o| o.spot == *spot)
    }

    /// The first item and the number of a lent part.
    pub(super) fn opened_part(&self, spot: &Spot) -> Option<(&str, &str)> {
        let found = self.opened(spot).filter(|found| found.is_part)?;
        Some((found.at.as_deref()?, found.count.as_deref()?))
    }

    /// A spot in C, with its type. It has none when it isn't there yet, or is a field of something else than a struct.
    pub(super) fn spot(&self, spot: &Spot) -> Option<(String, TyId)> {
        let mut place = self.vars[spot.local].as_ref()?.place.clone();
        let mut ty = self.locals[spot.local].ty;
        for field in &spot.fields {
            place = member(&place, &self.member_name(ty, *field));
            ty = match &self.cx.layouts.get(ty).repr {
                Repr::Struct(id) => self.cx.layouts.field_ty(*id, *field),
                Repr::Tuple(parts) => parts[*field as usize],
                _ => return None,
            };
        }
        Some((place, ty))
    }

    /// The same for a list, with the type of its items.
    fn list_at_spot(&self, spot: &Spot) -> Option<(String, TyId, TyId)> {
        let (place, ty) = self.spot(spot)?;
        match self.cx.layouts.get(ty).repr {
            Repr::List(item) => Some((place, ty, item)),
            _ => None,
        }
    }

    /// The number of items of an open list, when it is known.
    pub(super) fn count_of(&self, spot: &Spot) -> Option<&str> {
        self.opened(spot)?.count.as_deref()
    }

    /// The same for an expression.
    pub(crate) fn open_count(&self, list: &Expr) -> Option<&str> {
        self.count_of(&Spot::of(list)?)
    }

    /// An item of an open list. `at` says where, when the index can be wrong.
    pub(crate) fn open_item(
        &self,
        spot: &Spot,
        index: &str,
        at: Option<String>,
        access: &Expr,
    ) -> Option<(String, Fx)> {
        let Opened {
            at: items, count, ..
        } = self.opened(spot)?;
        let items = match items {
            Some(items) => items.clone(),
            // Only the number is known.
            None if at.is_some() => format!("{}->at", arrow_base(&self.spot(spot)?.0)),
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
