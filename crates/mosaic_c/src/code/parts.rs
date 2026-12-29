//! Parts of lists that are only read: `for x in xs.drop(1)`, `string.from_chars(chars.slice(a, b))`, and `let row = cells.slice(a, b)`
//! whose items are read. Nothing is copied for them. C gets the first item and their number:
//!
//! ```c
//! mos_cut row = mos_cut_of(cells->head.count, a, b);
//! const double *row_at = cells->at + row.from;
//! ```
//!
//! That is right as long as the list that they are a part of stays as it is and has an owner. A loop takes care of that as it does for a whole
//! list. For a `let`, [`Fun::lends`] says when.

use mosaic_base::Idx;
use mosaic_ir::{Expr, ExprKind, FuncBody, LocalId, Program, TyId, intrinsics};

use super::Fun;
use super::args::Want;
use super::held::plain;
use super::opened::{Opened, Spot};
use super::place::part_of_list;
use super::value::{Fx, Own, Val, bit, prec};
use crate::types::layout::Repr;

/// What only looks at the items of its first argument.
const LOOKS: [&str; 4] = [
    "list.at",
    "list.count",
    "string.from_chars",
    "string.from_bytes",
];

/// The local that a call only looks at.
pub(super) fn looked_at(program: &Program, e: &Expr) -> Option<LocalId> {
    let ExprKind::Call(func, _, args) = &e.kind else {
        return None;
    };
    let ExprKind::Local(id) = plain(args.first()?).kind else {
        return None;
    };
    let FuncBody::Intrinsic(name) = &program.funcs[*func].body else {
        return None;
    };
    LOOKS
        .contains(&&*intrinsics::normalized(name.as_str()))
        .then_some(id)
}

/// The items of a part in C, and who owns them.
#[derive(Clone, Debug)]
pub(super) struct Part {
    pub first: String,
    pub count: String,
    /// Where it comes from.
    pub from: Val,
}

impl<'p> Fun<'_, 'p> {
    /// The list, the start and the end of `xs.slice(start, end)`. In `xs.slice(a, b).slice(c, d)` they are `xs`, `a`, `b`, `c` and `d`.
    pub(super) fn cut(&self, e: &'p Expr) -> Option<Vec<&'p Expr>> {
        match &e.kind {
            ExprKind::Call(func, _, args) if self.cx.is_intrinsic(*func, "list.slice") => {
                let mut all = self.cut(&args[0]).unwrap_or_else(|| vec![&args[0]]);
                all.extend(&args[1..]);
                Some(all)
            }
            _ => None,
        }
    }

    /// Evaluates what [`Self::cut`] gives.
    pub(super) fn cut_values(&mut self, cut: &[&'p Expr]) -> Vec<Val> {
        let mut wants: Vec<_> = cut.iter().map(|e| (*e, Want::Lent)).collect();
        if let Some(ty) = self.held_flat(cut[0]) {
            wants[0].1 = Want::Held(ty);
        }
        self.operands(&wants)
    }

    /// A local that is a lent part.
    pub(super) fn lent_part(&self, e: &Expr) -> Option<Part> {
        let ExprKind::Local(id) = plain(e).kind else {
            return None;
        };
        let (first, count) = self.opened_part(&Spot::from(id))?;
        let own = match self.cx.layouts.get(e.ty).repr {
            Repr::List(item) if self.cx.layouts.get(item).counted => Own::Lent,
            _ => Own::Plain,
        };
        let fx = Fx {
            reads: bit(id),
            ..Fx::NONE
        };
        Some(Part {
            first: first.to_owned(),
            count: count.to_owned(),
            from: Val::place(first.to_owned(), own, fx),
        })
    }

    /// Whether `let id = list.slice(…)` can be lent: only its items are read, and `list` is there and stays as it is until the function ends.
    fn lends(&self, id: LocalId, list: &Expr) -> bool {
        let flow = &self.flow;
        if self.task.is_some()
            || self.has_defer
            || flow.is_changed(id)
            || flow.reads(id) != flow.looks(id)
        {
            return false;
        }
        let Some(spot) = Spot::of(list) else {
            // A new list is held here. Whatever else a call gives gets a second owner.
            return matches!(list.kind, ExprKind::Call(..));
        };
        let Some(from) = spot.local() else {
            return false;
        };
        let Some(var) = &self.vars[from] else {
            return false;
        };
        if flow.is_changed(from) {
            return false;
        }
        if var.slot.is_none() {
            // Whoever calls the function keeps what it lends to it. Other locals without an owner stand for a place that can change.
            from.index() < self.given
        } else {
            // It ends with its block, unless something takes it. Whatever only looks at it doesn't, and this part is the one other reader.
            spot.fields.is_empty() && flow.reads(from) == flow.looks(from) + 1
        }
    }

    /// Writes `let id = s.m`, where the list lies in `s` and only the items of `id` are looked at. When the struct can change, this is a copy.
    fn lend_held(&mut self, id: LocalId, e: &'p Expr, ty: TyId) -> bool {
        let flow = &self.flow;
        if self.task.is_some()
            || self.has_defer
            || flow.is_changed(id)
            || flow.reads(id) != flow.looks(id)
        {
            return false;
        }
        let Some((item, _)) = self.held_items(ty) else {
            return false;
        };
        let stays = Spot::of(e).is_some() && self.lends(id, e);
        let val = self.held_place(e);
        if self.is_dead {
            return true;
        }
        let name = self.local_name(id);
        let part = if stays {
            self.held_part(val, ty, false)
        } else {
            let c_type = self.cx.ty(&mut self.needs, ty).to_owned();
            self.stmt(&format!("const {c_type} {name} = {}", val.text), val.fx);
            self.declared += 1;
            self.held_part(Val::place(name.clone(), Own::Plain, Fx::NONE), ty, false)
        };
        let at = self.names.unique(format!("{name}_at"));
        let item = self.cx.ty(&mut self.needs, item).to_owned();
        self.line(&format!("const {item} *{at} = {};", part.first));
        self.declared += 1;
        self.opened
            .push(Opened::part(Spot::from(id), at, part.count));
        true
    }

    /// Writes `let id = xs.slice(…)` as a lent part, if it can be one.
    pub(super) fn lend(&mut self, id: LocalId, e: &'p Expr) -> bool {
        if let Some(ty) = self.held_flat(e) {
            return self.lend_held(id, e, ty);
        }
        let Some(args) = self.cut(e).filter(|cut| self.lends(id, cut[0])) else {
            return false;
        };
        let Repr::List(item) = self.cx.layouts.get(e.ty).repr else {
            return false;
        };
        let vals = self.cut_values(&args);
        if self.is_dead {
            return true;
        }
        let keeps = Spot::of(args[0]).is_none_or(|spot| spot.local().is_none());
        let name = self.local_name(id);
        let part = self.make_part(vals, args[0], keeps, &name);
        let at = self.names.unique(format!("{name}_at"));
        let item = self.cx.ty(&mut self.needs, item).to_owned();
        self.line(&format!("const {item} *{at} = {};", part.first));
        self.declared += 1;
        self.opened
            .push(Opened::part(Spot::from(id), at, part.count));
        true
    }

    /// Works out the part that [`Self::cut_values`] says. `keeps`: the list could change or end meanwhile.
    pub(super) fn make_part(
        &mut self,
        vals: Vec<Val>,
        list: &Expr,
        keeps: bool,
        name: &str,
    ) -> Part {
        let fx = vals.iter().fold(Fx::NONE, |fx, val| fx.and(val.fx));
        let mut vals = vals.into_iter();
        let from = vals.next().expect("the list");
        let ends: Vec<Val> = vals.collect();
        let held = self
            .held_flat(list)
            .map(|ty| self.held_part(from.clone(), ty, keeps));
        let (from, first, whole) = match held {
            Some(part) => (part.from, part.first, part.count),
            None => {
                let from = match from.own {
                    // It is in a variable of its own already.
                    Own::Slot(_) => from,
                    _ => self.source(from, list.ty, keeps, false),
                };
                let text = from.at(prec::ONE);
                let count = part_of_list(&text, "head.count");
                (from, part_of_list(&text, "at"), count)
            }
        };
        let mut cut = String::new();
        for (i, pair) in ends.chunks(2).enumerate() {
            let (start, end) = (&pair[0].text, &pair[1].text);
            cut = if i == 0 {
                format!("mos_cut_of({whole}, {start}, {end})")
            } else {
                format!("mos_cut_in({cut}, {start}, {end})")
            };
        }
        self.stmt(&format!("mos_cut {name} = {cut}"), fx);
        self.declared += 1;
        Part {
            first: format!("{first} + {name}.from"),
            count: format!("{name}.count"),
            from,
        }
    }

    /// `string.from_chars(xs)` and `string.from_bytes(xs)` for a part.
    pub(super) fn text_of_part(
        &mut self,
        function: &str,
        args: &'p [Expr],
        e: &'p Expr,
    ) -> Option<Val> {
        if let Some(part) = self.lent_part(&args[0]) {
            let text = format!("{function}_at({}, {})", part.first, part.count);
            return Some(self.called(text, e.ty, part.from.fx));
        }
        if let Some(ty) = self.held_flat(&args[0]) {
            let val = self.held_place(&args[0]);
            let part = self.held_part(val, ty, false);
            let text = format!("{function}_at({}, {})", part.first, part.count);
            return Some(self.called(text, e.ty, part.from.fx));
        }
        let cut = self.cut(&args[0])?;
        let is_held = self.held_flat(cut[0]).is_some();
        let vals = self.cut_values(&cut);
        if (cut.len() > 3 || is_held) && !self.is_dead {
            let name = self.temp().0;
            let part = self.make_part(vals, cut[0], false, &name);
            let text = format!("{function}_at({}, {})", part.first, part.count);
            return Some(self.called(text, e.ty, part.from.fx));
        }
        Some(self.call_of(&format!("{function}_part"), &vals, "", e.ty, Fx::NONE))
    }
}
