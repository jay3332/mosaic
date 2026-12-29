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
use mosaic_ir::{Expr, ExprKind, FuncBody, LocalId, Place, Program, TyId, intrinsics};

use super::Fun;
use super::args::Want;
use super::call::want;
use super::held::plain;
use super::opened::{Opened, Spot};
use super::place::part_of_list;
use super::value::{Fx, Own, Val, bit, prec};
use crate::context::Param;
use crate::types::layout::Repr;

/// What only looks at the items of its first argument.
const LOOKS: [&str; 5] = [
    "list.at",
    "list.get",
    "list.count",
    "string.from_chars",
    "string.from_bytes",
];

/// The local that a call only looks at.
pub(super) fn looked_at(program: &Program, e: &Expr) -> Option<LocalId> {
    let ExprKind::Call(func, _, args) = &e.kind else {
        return None;
    };
    let FuncBody::Intrinsic(name) = &program.funcs[*func].body else {
        return None;
    };
    let name = &*intrinsics::normalized(name.as_str());
    if !LOOKS.contains(&name) {
        return None;
    }
    let mut of = args.first()?;
    if name.starts_with("string.")
        && let Some(cut) = crate::lent::cut(program, of)
    {
        of = cut[0];
    }
    match plain(of).kind {
        ExprKind::Local(id) => Some(id),
        _ => None,
    }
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
        crate::lent::cut(self.cx.program, e)
    }

    /// Evaluates what [`Self::cut`] gives.
    pub(super) fn cut_values(&mut self, cut: &[&'p Expr]) -> Vec<Val> {
        let mut wants: Vec<_> = cut.iter().map(|e| (*e, Want::Lent)).collect();
        if let Some(part) = self.lent_part(cut[0]) {
            let mut vals = self.operands(&wants[1..]);
            vals.insert(0, part.from);
            return vals;
        }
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

    /// Whether a local is a list of which nobody here needs more than the items.
    fn only_looks(&self, id: LocalId) -> bool {
        let is_part = |func, p: u32| self.cx.params(func).get(p as usize) == Some(&Param::Part);
        self.flow.uses.only_looks(id, &is_part)
    }

    /// Whether `let id = list.slice(…)` can be lent: only its items are read, and `list` is there and stays as it is until the function ends.
    fn lends(&self, id: LocalId, list: &Expr) -> bool {
        let flow = &self.flow;
        if self.task.is_some() || self.has_defer || !self.only_looks(id) {
            return false;
        }
        let Some(spot) = Spot::of(list) else {
            // A new list is held here. Whatever else a call gives gets a second owner.
            return matches!(list.kind, ExprKind::Call(..));
        };
        let Some(from) = spot.local() else {
            return false;
        };
        if flow.is_changed(from) {
            return false;
        }
        if spot.fields.is_empty() && self.opened_part(&spot).is_some() {
            return true;
        }
        let Some(var) = &self.vars[from] else {
            return false;
        };
        if var.slot.is_none() {
            // Whoever calls the function keeps what it lends to it. Other locals without an owner stand for a place that can change.
            from.index() < self.given
        } else {
            // It ends with its block, unless something takes it. Whatever only looks at it or at its parts doesn't.
            spot.fields.is_empty() && self.only_looks(from)
        }
    }

    /// Writes `let id = s.m`, where the list lies in `s` and only the items of `id` are looked at. When the struct can change, this is a copy.
    fn lend_held(&mut self, id: LocalId, e: &'p Expr, ty: TyId) -> bool {
        if self.task.is_some() || self.has_defer || !self.only_looks(id) {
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
        let Part {
            from,
            first,
            count: whole,
        } = self.whole_part(from, list, keeps);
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

    /// All items of a list, given its value.
    fn whole_part(&mut self, from: Val, list: &Expr, keeps: bool) -> Part {
        if let Some(part) = self.lent_part(list) {
            return part;
        }
        if let Some(ty) = self.held_flat(list) {
            return self.held_part(from, ty, keeps);
        }
        let from = match from.own {
            // It is in a variable of its own already.
            Own::Slot(_) => from,
            _ => self.source(from, list.ty, keeps, false),
        };
        let text = from.at(prec::ONE);
        Part {
            first: part_of_list(&text, "at"),
            count: part_of_list(&text, "head.count"),
            from,
        }
    }

    /// How to ask for the arguments of a call. What goes to a [`Param::Part`] is asked for in pieces, which [`Self::put_together`] needs.
    pub(super) fn asked(&self, args: &'p [Expr], params: &[Param]) -> Vec<(&'p Expr, Want)> {
        let mut wants = Vec::with_capacity(args.len());
        for (arg, param) in args.iter().zip(params) {
            if *param != Param::Part {
                wants.push((arg, want(*param)));
                continue;
            }
            let cut = self.cut(arg).unwrap_or_else(|| vec![arg]);
            if self.lent_part(cut[0]).is_none() {
                let how = self.held_flat(cut[0]).map_or(Want::Lent, Want::Held);
                wants.push((cut[0], how));
            }
            wants.extend(cut[1..].iter().map(|e| (*e, Want::Lent)));
        }
        wants
    }

    /// One value for each argument again. That of a part has two parameters in it. `later` is what happens while the function has them, and `changed` what it
    /// surely changes.
    pub(super) fn put_together(
        &mut self,
        vals: Vec<Val>,
        args: &'p [Expr],
        params: &[Param],
        later: Fx,
        changed: Option<&Place>,
    ) -> Vec<Val> {
        if self.is_dead || !params.contains(&Param::Part) {
            return vals;
        }
        let mut vals = vals.into_iter();
        let mut out = Vec::with_capacity(args.len());
        for (arg, param) in args.iter().zip(params) {
            if *param != Param::Part {
                out.extend(vals.next());
                continue;
            }
            let cut = self.cut(arg).unwrap_or_else(|| vec![arg]);
            let from = match self.lent_part(cut[0]) {
                Some(part) => part.from,
                None => vals.next().expect("the list"),
            };
            // With a second owner of the list, the function would copy all of it to change it. The part is shorter.
            let is_shared = cut.len() > 1
                && changed
                    .and_then(Spot::of_place)
                    .zip(Spot::of(cut[0]))
                    .is_some_and(|((place, _), of)| place.holds(&of) || of.holds(&place));
            let keeps = later.moves(from.fx) && !is_shared;
            let mut part = if cut.len() == 1 {
                self.whole_part(from, cut[0], keeps)
            } else {
                let mut all = vec![from];
                all.extend(vals.by_ref().take(cut.len() - 1));
                let name = self.temp().0;
                self.make_part(all, cut[0], keeps, &name)
            };
            if is_shared && let Some(own) = self.list_of(&part.first, &part.count, arg.ty) {
                let own = self.hold(own, arg.ty, false);
                part.first = part_of_list(&own.at(prec::ONE), "at");
                part.from = own;
            }
            let text = format!("{}, {}", part.first, part.count);
            out.push(Val::new(text, prec::ONE, part.from.fx));
        }
        out
    }

    /// A list with the items of a lent part, for whoever needs one after all.
    pub(super) fn part_as_list(&mut self, id: LocalId, ty: TyId) -> Option<Val> {
        let (first, count) = self.opened_part(&Spot::from(id))?;
        let (first, count) = (first.to_owned(), count.to_owned());
        self.list_of(&first, &count, ty)
    }

    /// A new list with these items.
    fn list_of(&mut self, first: &str, count: &str, ty: TyId) -> Option<Val> {
        let Repr::List(item) = self.cx.layouts.get(ty).repr else {
            return None;
        };
        let list = self.cx.ty(&mut self.needs, ty).to_owned();
        let first = if first.contains(' ') {
            format!("({first})")
        } else {
            first.to_owned()
        };
        let copy = (self.cx).copy(&mut self.needs, item, &format!("{first}[i]"));
        let (name, _) = self.temp();
        self.declared += 1;
        self.line(&format!("{list} {name} = {list}_new({count});"));
        self.line(&format!(
            "for (uint32_t i = 0; i < {count}; i++) {name}->at[i] = {copy};"
        ));
        // Empty lists are all the same one, which isn't written to.
        self.line(&format!("if ({count} > 0) {name}->head.count = {count};"));
        Some(Val::given(name, Fx::NONE))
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
