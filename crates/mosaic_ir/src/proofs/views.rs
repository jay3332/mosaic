//! The codes of components, with what each one gives its value to.

use super::eval::Walker;
use super::facts::INF;
use super::value::Val;
use super::whole::Slot;
use crate::{
    Attr, Cell, CellId, CellKind, Code, CompId, CompUse, Component, Node, Pattern, Program,
    Provided, Rule, StyleCond, Ty, TyId, View, ViewArm, types_util::underlying,
};

/// What gets the value of a code.
#[derive(Clone, Copy)]
pub(super) enum Goes<'p> {
    /// Nothing that is followed.
    Nowhere,
    /// A place that holds it.
    To(Slot),
    /// The names of a `for`, which are cells, get each of its items. With a `bool` it is the ends of a range, and says whether
    /// the last one is left out.
    Each(&'p Pattern, Option<bool>),
    /// The names in the patterns of a `match`.
    Arms(&'p [ViewArm]),
}

impl From<Slot> for Goes<'_> {
    fn from(slot: Slot) -> Self {
        Self::To(slot)
    }
}

/// Is called with the instance that a code runs in, the code, and what its value is for.
type Found<'a, 'p> = &'a mut dyn FnMut(Option<CompId>, &'p Code, Goes<'p>);

impl<'p> Walker<'p> {
    /// Hands on the value of a code, which has just been looked at.
    pub fn hand_on(&mut self, goes: Goes<'p>, value: &Val, ty: TyId) {
        if !self.state.is_reached {
            return;
        }
        match goes {
            Goes::Nowhere => {}
            Goes::To(slot) => self.write_slot(slot, value),
            Goes::Each(pattern, Some(is_exclusive)) => {
                let Some(ty) = self.types.part_type(ty, 0) else {
                    return self.bind_any(pattern);
                };
                let [start, end] = [0, 1].map(|i| match value {
                    Val::Parts(parts) => parts[i].clone(),
                    _ => Val::Any,
                });
                let (start, end) = (self.number(&start, ty), self.number(&end, ty));
                let item = self.state.fresh(self.state.lo(start), INF);
                self.state.assume_le(start, item, 0);
                self.state.assume_le(item, end, -i128::from(is_exclusive));
                if self.state.is_reached {
                    self.bind_all(pattern, &Val::Num(item), ty);
                }
            }
            Goes::Each(pattern, None) => {
                let (_, item) = self.count_of(value);
                match self.program().types.get(underlying(self.program(), ty)) {
                    Ty::List(ty) | Ty::Set(ty) => {
                        let item = self.firm(&item, *ty);
                        self.bind_all(pattern, &item, *ty);
                    }
                    _ => self.bind_any(pattern),
                }
            }
            // Each as if no other came before it, which can only be more than there is.
            Goes::Arms(arms) => {
                for arm in arms {
                    self.test(value, ty, &arm.pattern);
                }
            }
        }
    }
}

/// Every code of a program that isn't a function and that backends run.
pub(super) fn each_code<'p>(program: &'p Program, f: Found<'_, 'p>) {
    for (id, func) in program.funcs.iter_enumerated() {
        for (i, default) in func.defaults.iter().enumerate() {
            if let Some(code) = default {
                let owner = func.owner.map(|(comp, _)| comp);
                f(
                    owner,
                    code,
                    Slot::Local(id, func.captures + i as u32).into(),
                );
            }
        }
    }
    for (id, s) in program.structs.iter_enumerated() {
        for (i, field) in s.fields.iter().enumerate() {
            if let Some(code) = &field.default {
                f(None, code, Slot::Field(id, i as u32).into());
            }
        }
    }
    for (id, e) in program.enums.iter_enumerated() {
        for (case, c) in e.cases.iter().enumerate() {
            for i in 0..c.defaults.len() {
                if let Some(code) = c.default_of(i) {
                    f(None, code, Slot::Payload(id, case as u32, i as u32).into());
                }
            }
        }
    }
    for context in &program.contexts {
        f(None, &context.default, Goes::Nowhere);
    }
    for (id, comp) in program.comps.iter_enumerated() {
        component(id, comp, f);
    }
    for (_, value) in program.app.iter().flat_map(|app| &app.contexts) {
        f(None, value, Goes::Nowhere);
    }
    for (_, provided) in program.app.iter().flat_map(|app| &app.provides) {
        service(None, provided, f);
    }
}

fn component<'p>(id: CompId, comp: &'p Component, f: Found<'_, 'p>) {
    for (cell, decl) in comp.cells.iter_enumerated() {
        self::cell(id, cell, decl, f);
    }
    for prop in &comp.props {
        if let Some(code) = &prop.default {
            f(Some(id), code, Slot::Cell(id, prop.cell).into());
        }
    }
    for watch in &comp.watches {
        f(Some(id), &watch.value, Goes::Nowhere);
    }
    for (_, code) in &comp.page {
        f(Some(id), code, Goes::Nowhere);
    }
    for block in &comp.blocks {
        block.views.iter().for_each(|v| view(id, v, f));
    }
}

fn cell<'p>(comp: CompId, id: CellId, cell: &'p Cell, f: Found<'_, 'p>) {
    match &cell.kind {
        CellKind::State(code) | CellKind::Computed(code) | CellKind::Let(code) => {
            f(Some(comp), code, Slot::Cell(comp, id).into());
        }
        CellKind::Async { call, .. } => f(Some(comp), call, Goes::Nowhere),
        _ => {}
    }
}

fn view<'p>(comp: CompId, v: &'p View, f: Found<'_, 'p>) {
    let here = Some(comp);
    match v {
        View::Node(n) => node(comp, n, f),
        View::Comp(usage) => comp_use(here, usage, f),
        View::If { cond, .. } => f(here, cond, Goes::Nowhere),
        View::Match { value, arms, .. } => {
            f(here, value, Goes::Arms(arms));
            let guards = arms.iter().filter_map(|arm| arm.guard.as_ref());
            guards.for_each(|guard| f(here, guard, Goes::Nowhere));
        }
        View::For {
            iter,
            range,
            pattern,
            key,
            ..
        } => {
            f(here, iter, Goes::Each(pattern, *range));
            if let Some(key) = key {
                f(here, key, Goes::Nowhere);
            }
        }
        View::Slot { value, .. } | View::ProvideContext { value, .. } => {
            f(here, value, Goes::Nowhere)
        }
        View::ProvideService { value, .. } => service(here, value, f),
    }
}

fn node<'p>(comp: CompId, n: &'p Node, f: Found<'_, 'p>) {
    let here = Some(comp);
    if let Some(usage) = &n.comp {
        comp_use(here, usage, f);
    }
    look(here, &n.attrs, &n.rules, &n.gestures, f);
    n.children.iter().for_each(|v| view(comp, v, f));
}

fn look<'p>(
    here: Option<CompId>,
    attrs: &'p [Attr],
    rules: &'p [Rule],
    gestures: &'p [CompUse],
    f: Found<'_, 'p>,
) {
    attrs.iter().for_each(|a| f(here, &a.value, Goes::Nowhere));
    for rule in rules {
        condition(here, &rule.cond, f);
        rule.attrs
            .iter()
            .for_each(|a| f(here, &a.value, Goes::Nowhere));
    }
    gestures.iter().for_each(|usage| comp_use(here, usage, f));
}

fn condition<'p>(here: Option<CompId>, cond: &'p StyleCond, f: Found<'_, 'p>) {
    match cond {
        StyleCond::Code(code) => f(here, code, Goes::Nowhere),
        StyleCond::Not(c) => condition(here, c, f),
        StyleCond::All(cs) | StyleCond::Any(cs) => {
            cs.iter().for_each(|c| condition(here, c, f));
        }
        _ => {}
    }
}

fn service<'p>(here: Option<CompId>, provided: &'p Provided, f: Found<'_, 'p>) {
    for (cell, code) in &provided.props {
        f(here, code, Slot::Cell(provided.comp, *cell).into());
    }
}

/// The codes of an instance.
pub(super) fn comp_use<'p>(here: Option<CompId>, usage: &'p CompUse, f: Found<'_, 'p>) {
    for (cell, code) in &usage.props {
        f(here, code, Slot::Cell(usage.comp, *cell).into());
    }
    look(
        here,
        &usage.outer,
        &usage.outer_rules,
        &usage.outer_gestures,
        f,
    );
}
