//! `focus.to("emial")`, where no view that it can find has this `id`.
//!
//! Only a component is asked whose `id`s are all written out, and those of all the components that can be around it. One that is computed could be the
//! one that is meant.

use mosaic_abi::PropId;
use mosaic_base::diagnostic::closest;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::visit::{Visitor, each_expr, read};
use mosaic_ir::{
    Attr, BlockId, CompId, CompKind, CompUse, Const, Expr, ExprKind, FuncBody, FuncId, Program,
    Rule, TyId, View,
};

use super::has_any;
use crate::comps::rules::walk::blocks_of;
use crate::hash::{Map, Set};
use crate::text::list_of_names;

/// The `id`s of the views that belong to a component.
struct Ids<'p> {
    is_made: &'p dyn Fn(CompId) -> bool,
    known: Vec<Symbol>,
    /// There can be others.
    is_open: bool,
    funcs: Vec<FuncId>,
    seen_funcs: Set<FuncId>,
    /// Those whose views count as its own.
    comps: Vec<CompId>,
    seen_comps: Set<CompId>,
    /// Those of which only the outermost views do.
    used: Vec<CompId>,
    seen_used: Set<CompId>,
}

/// A text that is written out.
fn text_of(e: &Expr) -> Option<Symbol> {
    match &e.kind {
        ExprKind::Const(Const::Str(text)) => Some(*text),
        ExprKind::Some(inner) => text_of(inner),
        _ => None,
    }
}

impl<'p> Ids<'p> {
    fn of(program: &Program, is_made: &'p dyn Fn(CompId) -> bool, comp: CompId) -> Self {
        let mut ids = Self {
            is_made,
            known: Vec::new(),
            is_open: false,
            funcs: Vec::new(),
            seen_funcs: Set::default(),
            comps: vec![comp],
            seen_comps: Set::from_iter([comp]),
            used: Vec::new(),
            seen_used: Set::default(),
        };
        while !ids.is_open {
            if let Some(comp) = ids.comps.pop() {
                ids.component(&program.comps[comp]);
            } else if let Some(func) = ids.funcs.pop() {
                ids.func(&program.funcs[func]);
            } else if let Some(comp) = ids.used.pop() {
                each_root(program, comp, BlockId(0), &mut |view| ids.root(view));
            } else {
                break;
            }
        }
        ids.known.sort_unstable_by_key(|id| id.as_str());
        ids.known.dedup();
        ids
    }

    fn uses(&mut self, comp: CompId) {
        if (self.is_made)(comp) {
            if self.seen_comps.insert(comp) {
                self.comps.push(comp);
            }
        } else if self.seen_used.insert(comp) {
            self.used.push(comp);
        }
    }

    fn id(&mut self, value: &Expr) {
        match text_of(value) {
            Some(text) => self.known.push(text),
            None => self.is_open |= !matches!(value.kind, ExprKind::None),
        }
    }

    fn ids_in(&mut self, attrs: &[Attr], rules: &[Rule]) {
        let of_rules = rules.iter().flat_map(|rule| &rule.attrs);
        for attr in attrs.iter().chain(of_rules) {
            if attr.prop == PropId::Id {
                self.id(&attr.value.expr);
            }
        }
    }

    /// One of the outermost views of a component that is used.
    fn root(&mut self, view: &View) {
        match view {
            View::Node(node) => self.ids_in(&node.attrs, &node.rules),
            View::Comp(usage) => {
                self.ids_in(&usage.outer, &usage.outer_rules);
                self.uses(usage.comp);
            }
            _ => self.is_open = true,
        }
    }
}

/// Calls `f` for the outermost views of a component, without the blocks around them.
fn each_root(program: &Program, comp: CompId, block: BlockId, f: &mut dyn FnMut(&View)) {
    let Some(of) = program.comps[comp].blocks.get(block) else {
        return;
    };
    for view in &of.views {
        match view {
            View::Node(_) | View::Comp(_) | View::Slot { .. } => f(view),
            _ => blocks_of(view, &mut |block, _| each_root(program, comp, block, f)),
        }
    }
}

/// The components whose outermost view can get an `id` from somebody else, which they then find too.
struct Named(Set<CompId>);

impl Named {
    fn of(program: &Program) -> Self {
        let mut named = Self(Set::default());
        for (id, comp) in program.comps.iter_enumerated() {
            named.component(comp);
            each_root(program, id, BlockId(0), &mut |view| {
                if let View::Comp(usage) = view {
                    named.0.insert(usage.comp);
                }
            });
        }
        for func in &program.funcs.raw {
            named.func(func);
        }
        named
    }
}

impl Visitor for Named {
    fn comp_use(&mut self, usage: &CompUse) {
        if has_any(&usage.outer, &usage.outer_rules, &[PropId::Id]) {
            self.0.insert(usage.comp);
        }
        read::walk_comp_use(self, usage);
    }
}

impl Visitor for Ids<'_> {
    fn attr(&mut self, attr: &Attr) {
        if attr.prop == PropId::Id {
            self.id(&attr.value.expr);
        }
        self.code(&attr.value);
    }

    fn comp_use(&mut self, usage: &CompUse) {
        self.uses(usage.comp);
        read::walk_comp_use(self, usage);
    }

    fn func_id(&mut self, id: &FuncId, _args: Option<&Vec<TyId>>) {
        if self.seen_funcs.insert(*id) {
            self.funcs.push(*id);
        }
    }
}

/// Who uses which components. `focus.to` looks in the one that calls, and then in those around it.
#[derive(Default)]
struct Users {
    by: Map<CompId, Vec<CompId>>,
    /// Used by a function that belongs to no component, so it can be any.
    anywhere: Set<CompId>,
    now: Option<CompId>,
}

impl Users {
    fn of(program: &Program) -> Self {
        let mut users = Self::default();
        for (id, comp) in program.comps.iter_enumerated() {
            users.now = Some(id);
            users.component(comp);
        }
        for func in &program.funcs.raw {
            users.now = func.owner.map(|(comp, _)| comp);
            users.func(func);
        }
        users
    }

    /// The component and all those that can be around it, or `None` if nobody knows.
    fn around(&self, comp: CompId) -> Option<Vec<CompId>> {
        let mut all = vec![comp];
        let mut seen = Set::from_iter([comp]);
        let mut at = 0;
        while let Some(&comp) = all.get(at) {
            if self.anywhere.contains(&comp) {
                return None;
            }
            let users = self.by.get(&comp).into_iter().flatten();
            all.extend(users.copied().filter(|&user| seen.insert(user)));
            at += 1;
        }
        Some(all)
    }
}

impl Visitor for Users {
    fn comp_use(&mut self, usage: &CompUse) {
        match self.now {
            Some(user) => self.by.entry(usage.comp).or_default().push(user),
            None => drop(self.anywhere.insert(usage.comp)),
        }
        read::walk_comp_use(self, usage);
    }
}

/// The text of a call of `focus.to`, if it is written out.
fn wanted(program: &Program, e: &Expr) -> Option<(Symbol, Span)> {
    let ExprKind::CallService(service, method, values) = &e.kind else {
        return None;
    };
    let default = program.services[*service].default?;
    let implements = program.comps[default].implements.as_ref()?;
    let func = &program.funcs[*implements.methods.get(*method as usize)?];
    let is_it = matches!(&func.body, FuncBody::Intrinsic(name) if *name == "focus.to");
    let id = values.first().filter(|_| is_it)?;
    Some((text_of(id)?, id.span))
}

/// Finds the calls that do nothing. `is_asked` says which components to look at, and `is_made` which ones are made for a function that gives
/// views, so that these belong to whoever calls it.
pub(super) fn lost(
    program: &Program,
    is_asked: &dyn Fn(CompId) -> bool,
    is_made: &dyn Fn(CompId) -> bool,
) -> Vec<Diagnostic> {
    let mut calls: Vec<(CompId, Symbol, Span)> = Vec::new();
    for func in &program.funcs.raw {
        let Some((comp, _)) = func.owner else {
            continue;
        };
        let FuncBody::Expr(body) = &func.body else {
            continue;
        };
        if matches!(program.comps[comp].kind, CompKind::View) && is_asked(comp) {
            each_expr(body, &mut |e| {
                calls.extend(wanted(program, e).map(|(id, at)| (comp, id, at)));
            });
        }
    }
    if calls.is_empty() {
        return Vec::new();
    }
    let named = Named::of(program);
    calls.retain(|(comp, ..)| !named.0.contains(comp));
    calls.sort_unstable_by_key(|(comp, _, at)| (comp.0, at.start));
    if calls.is_empty() {
        return Vec::new();
    }
    let users = Users::of(program);
    let mut found = Vec::new();
    for calls in calls.chunk_by(|a, b| a.0 == b.0) {
        let Some(around) = users.around(calls[0].0) else {
            continue;
        };
        let all: Vec<Ids> = (around.iter())
            .map(|&comp| Ids::of(program, is_made, comp))
            .collect();
        if all.iter().any(|ids| ids.is_open) {
            continue;
        }
        let mut known: Vec<Symbol> = all.into_iter().flat_map(|ids| ids.known).collect();
        known.sort_unstable_by_key(|id| id.as_str());
        known.dedup();
        let is_alone = around.len() == 1;
        let lost = calls.iter().filter(|(_, id, _)| !known.contains(id));
        found.extend(lost.map(|(_, id, at)| no_view(*id, *at, &known, is_alone)));
    }
    found
}

fn no_view(id: Symbol, at: Span, known: &[Symbol], is_alone: bool) -> Diagnostic {
    let found = Diagnostic::warning(
        "focus.no_view",
        at,
        format!("no view here has the `id` \"{id}\", so nothing gets the focus"),
    );
    let who = if is_alone {
        "this one has"
    } else {
        "this one and those around it have"
    };
    let names = if known.is_empty() {
        "none".to_owned()
    } else {
        list_of_names(known.iter())
    };
    let found = found.note(format!(
        "an `id` belongs to the component that writes it, and {who} {names}"
    ));
    let is_simple = |id: &str| !id.contains(['"', '\\', '$']) && !id.contains(char::is_control);
    match closest(id.as_str(), known.iter().map(|id| id.as_str())) {
        Some(near) if is_simple(near) => found.fix(
            FixStatus::Likely,
            format!("write \"{near}\""),
            at,
            format!("\"{near}\""),
        ),
        _ => found,
    }
}
