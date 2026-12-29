//! What is known about variables, their fields, and cells, when they are read and when they change.

use std::rc::Rc;

use mosaic_base::Idx;

use super::eval::Walker;
use super::facts::{INF, Lin};
use super::value::{Loose, MOST_ITEMS, Shape, Val};
use super::whole::Slot;
use crate::{CellId, CellKind, Expr, ExprKind, TyId};

/// A variable, or a field in it.
#[derive(Clone, Copy)]
pub(super) struct Path {
    pub var: u32,
    steps: [u32; 4],
    count: usize,
}

impl Walker<'_> {
    /// What is known about a value of this type from anywhere.
    pub fn unknown(&mut self, ty: TyId) -> Val {
        self.types.firm(&mut self.state, &Loose::Any, ty)
    }

    pub fn firm(&mut self, value: &Loose, ty: TyId) -> Val {
        self.types.firm(&mut self.state, value, ty)
    }

    /// What is known about a field from everything that is ever stored in it.
    pub fn field(&mut self, of: TyId, index: u32) -> Val {
        let Some(ty) = self.types.part_type(of, index) else {
            return Val::Any;
        };
        let value = match self.types.shape(of) {
            Shape::Struct(id) => self.whole.read(Slot::Field(id, index)),
            _ => Loose::Any,
        };
        if value == Loose::Never {
            // No such struct has been seen so far.
            self.state.is_reached = false;
        }
        self.firm(&value, ty)
    }

    /// The number that an expression with an integer type gave.
    pub fn number(&mut self, value: &Val, ty: TyId) -> Lin {
        match value {
            Val::Num(x) => *x,
            _ => {
                let (lo, hi) = self.types.int(ty).unwrap_or((-INF, INF));
                self.state.fresh(lo, hi)
            }
        }
    }

    pub fn items(&self, count: Lin) -> Val {
        Val::Items {
            count,
            item: self.nothing.clone(),
        }
    }

    /// The count and items of a value with items.
    pub fn count_of(&mut self, value: &Val) -> (Lin, Rc<Loose>) {
        match value {
            Val::Items { count, item } => (*count, item.clone()),
            _ => (self.state.fresh(0, MOST_ITEMS), self.nothing.clone()),
        }
    }

    // Variables

    /// The variable or field that an expression reads, when it is as simple as that.
    pub fn path(&self, e: &Expr) -> Option<Path> {
        match &e.kind {
            ExprKind::Local(id) => Some(Path {
                var: self.frames.last()?.base + id.0,
                steps: [0; 4],
                count: 0,
            }),
            ExprKind::Cell(id) if self.comp.is_some() => Some(Path {
                var: id.0,
                steps: [0; 4],
                count: 0,
            }),
            ExprKind::Field(of, index) => {
                let is_known = matches!(self.types.shape(of.ty), Shape::Struct(_) | Shape::Tuple);
                let mut path = self.path(of).filter(|p| is_known && p.count < 4)?;
                path.steps[path.count] = *index;
                path.count += 1;
                Some(path)
            }
            _ => None,
        }
    }

    /// Reads a variable or field. What had to be made up is remembered, so that the next time gives the same.
    pub fn load(&mut self, path: Path, root: TyId) -> Val {
        let value = self.state.vars[path.var as usize].clone();
        if path.count == 0 {
            if value != Val::Any {
                return value;
            }
            let value = self.unknown(root);
            if value != Val::Any {
                self.state.set(path.var, value.clone());
            }
            return value;
        }
        let (new, leaf) = self.load_part(value, root, &path.steps[..path.count]);
        if let Some(new) = new {
            self.state.set(path.var, new);
        }
        leaf
    }

    fn load_part(&mut self, value: Val, ty: TyId, steps: &[u32]) -> (Option<Val>, Val) {
        let [index, rest @ ..] = steps else {
            return (None, value);
        };
        let at = *index as usize;
        let parts = if let Val::Parts(parts) = value {
            parts
        } else {
            vec![Val::Any; self.types.part_types(ty).len()].into()
        };
        let Some(part) = parts.get(at).cloned() else {
            return (None, Val::Any);
        };
        let is_missing = part == Val::Any;
        let part = if is_missing {
            self.field(ty, *index)
        } else {
            part
        };
        let part_ty = self.types.part_type(ty, *index).unwrap_or(ty);
        let (new, leaf) = self.load_part(part.clone(), part_ty, rest);
        let new = new.or_else(|| (is_missing && part != Val::Any).then_some(part));
        let whole = new.map(|new| {
            let mut parts = parts.to_vec();
            parts[at] = new;
            Val::Parts(parts.into())
        });
        (whole, leaf)
    }

    /// Writes a variable or field without anything having changed: something more is known about its value.
    pub fn narrow(&mut self, subject: &Expr, value: &Val) {
        let Some(path) = self.path(subject) else {
            return;
        };
        if path.count == 0 {
            self.state.set(path.var, value.clone());
            return;
        }
        let mut parts = Vec::new();
        let mut now = self.state.vars[path.var as usize].clone();
        for step in &path.steps[..path.count] {
            let Val::Parts(list) = now else { return };
            now = list.get(*step as usize).cloned().unwrap_or(Val::Any);
            parts.push(list);
        }
        let mut value = value.clone();
        for (list, step) in parts.into_iter().zip(&path.steps[..path.count]).rev() {
            let mut list = list.to_vec();
            list[*step as usize] = value;
            value = Val::Parts(list.into());
        }
        self.state.set(path.var, value);
    }

    pub fn read_cell(&mut self, id: CellId) -> Val {
        let Some(comp) = self.comp else {
            return Val::Any;
        };
        let known = self.state.vars[id.index()].clone();
        if known != Val::Any {
            return known;
        }
        let cell = &self.program().comps[comp].cells[id];
        let value = match &cell.kind {
            // A kept `let` has the value from when the views were updated, and what its code reads may have changed since then.
            CellKind::Computed(code) | CellKind::Let(code)
                if !self.program().comps[comp].kept.contains(id.index())
                    && self.has_room(self.whole.cell_size(comp, id)) =>
            {
                self.budget -= self.whole.cell_size(comp, id);
                self.look_into_code(code)
            }
            _ => {
                let value = self.whole.read(Slot::Cell(comp, id));
                if value == Loose::Never {
                    self.state.is_reached = false;
                }
                self.firm(&value, cell.ty)
            }
        };
        if self.state.is_reached && value != Val::Any {
            self.state.set(id.0, value.clone());
        }
        value
    }

    /// A cell was written, so those that are computed from it have other values.
    pub fn changed_cell(&mut self, id: CellId) {
        let Some(comp) = self.comp else { return };
        for (other, cell) in self.program().comps[comp].cells.iter_enumerated() {
            if let CellKind::Computed(code) | CellKind::Let(code) = &cell.kind
                && self.state.vars[other.index()] != Val::Any
                && code.deps.contains(id.index())
            {
                self.state.set(other.0, Val::Any);
            }
        }
    }

    /// Cells may have other values from here on.
    pub fn forget_cells(&mut self) {
        let count = self.comp.map_or(0, |c| self.program().comps[c].cells.len());
        for var in 0..count {
            if self.state.vars[var] != Val::Any {
                self.state.set(var as u32, Val::Any);
            }
        }
    }
}
