//! The codes of components, with what each one gives its value to.

use super::whole::Slot;
use crate::{
    Attr, Cell, CellId, CellKind, Code, CompId, CompUse, Component, Node, Program, Provided, Rule,
    StyleCond, View,
};

/// Is called with the instance that a code runs in, the code, and where its value is stored.
type Found<'a, 'p> = &'a mut dyn FnMut(Option<CompId>, &'p Code, Option<Slot>);

/// Every code of a program that isn't a function and that backends run.
pub(super) fn each_code<'p>(program: &'p Program, f: Found<'_, 'p>) {
    for (id, func) in program.funcs.iter_enumerated() {
        for (i, default) in func.defaults.iter().enumerate() {
            if let Some(code) = default {
                let owner = func.owner.map(|(comp, _)| comp);
                f(owner, code, Some(Slot::Local(id, func.captures + i as u32)));
            }
        }
    }
    for (id, s) in program.structs.iter_enumerated() {
        for (i, field) in s.fields.iter().enumerate() {
            if let Some(code) = &field.default {
                f(None, code, Some(Slot::Field(id, i as u32)));
            }
        }
    }
    for context in &program.contexts {
        f(None, &context.default, None);
    }
    for (id, comp) in program.comps.iter_enumerated() {
        component(id, comp, f);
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
            f(Some(id), code, Some(Slot::Cell(id, prop.cell)));
        }
    }
    for watch in &comp.watches {
        f(Some(id), &watch.value, None);
    }
    for block in &comp.blocks {
        block.views.iter().for_each(|v| view(id, v, f));
    }
}

fn cell<'p>(comp: CompId, id: CellId, cell: &'p Cell, f: Found<'_, 'p>) {
    match &cell.kind {
        CellKind::State(code) | CellKind::Computed(code) | CellKind::Let(code) => {
            f(Some(comp), code, Some(Slot::Cell(comp, id)));
        }
        CellKind::Async { call, .. } => f(Some(comp), call, None),
        _ => {}
    }
}

fn view<'p>(comp: CompId, v: &'p View, f: Found<'_, 'p>) {
    let here = Some(comp);
    match v {
        View::Node(n) => node(comp, n, f),
        View::Comp(usage) => comp_use(here, usage, f),
        View::If { cond, .. } => f(here, cond, None),
        View::Match { value, arms, .. } => {
            f(here, value, None);
            let guards = arms.iter().filter_map(|arm| arm.guard.as_ref());
            guards.for_each(|guard| f(here, guard, None));
        }
        View::For { iter, key, .. } => {
            f(here, iter, None);
            if let Some(key) = key {
                f(here, key, None);
            }
        }
        View::Slot { value, .. } | View::ProvideContext { value, .. } => f(here, value, None),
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
    attrs.iter().for_each(|a| f(here, &a.value, None));
    for rule in rules {
        condition(here, &rule.cond, f);
        rule.attrs.iter().for_each(|a| f(here, &a.value, None));
    }
    gestures.iter().for_each(|usage| comp_use(here, usage, f));
}

fn condition<'p>(here: Option<CompId>, cond: &'p StyleCond, f: Found<'_, 'p>) {
    match cond {
        StyleCond::Code(code) => f(here, code, None),
        StyleCond::Not(c) => condition(here, c, f),
        StyleCond::All(cs) | StyleCond::Any(cs) => {
            cs.iter().for_each(|c| condition(here, c, f));
        }
        _ => {}
    }
}

fn service<'p>(here: Option<CompId>, provided: &'p Provided, f: Found<'_, 'p>) {
    for (cell, code) in &provided.props {
        f(here, code, Some(Slot::Cell(provided.comp, *cell)));
    }
}

/// The codes of an instance.
pub(super) fn comp_use<'p>(here: Option<CompId>, usage: &'p CompUse, f: Found<'_, 'p>) {
    for (cell, code) in &usage.props {
        f(here, code, Some(Slot::Cell(usage.comp, *cell)));
    }
    look(
        here,
        &usage.outer,
        &usage.outer_rules,
        &usage.outer_gestures,
        f,
    );
}
