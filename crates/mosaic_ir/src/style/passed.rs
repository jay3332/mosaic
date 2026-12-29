//! Which views a scene would ask for another width than that of the component in which they are written.
//!
//! In a program, `self.width` is about the component whose text says it. A scene doesn't know who wrote a node: it takes the width of the nearest
//! node outward whose size anybody watches. The two are different for a view that is given to another component, if that one or something in it
//! watches a size around the place where it shows the view.
//!
//! This walks through the views of each component with what is watched around them. It finds out for each component where it shows views that are given
//! to it, until nothing changes any more, and then which views with a condition about `self.width` have only the root node of their
//! own component around them. Where it can't follow a value, such as a view that goes through a function, it takes the worst.
//!
//! A container query of a browser has the name of the component, so only another one of the same kind can be in between. The same walk finds these
//! places, once for each component that asks for its width.

use std::collections::HashMap;

use mosaic_base::{BitSet, Idx, IndexVec};

use super::width::Facts;
use crate::{
    BlockId, CellKind, Code, CompId, CompUse, Component, Expr, ExprKind, FuncBody, FuncId, Node,
    Program, Rule, Stmt, StyleCond, Ty, TyId, View,
    visit::{Visitor, read},
};

/// Whose width a condition finds.
#[derive(Clone, Copy)]
enum Finds<'a> {
    /// That of the nearest node outward whose size is watched, as in a scene.
    Watched(&'a Facts),
    /// That of the nearest root node of this component, as with a container query.
    Named(CompId),
}

/// The nodes with a watched size from a view outward, up to the root node of the component that is walked through.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Watched {
    /// None.
    Nowhere,
    /// Only the root node. Whoever watches it, its width is that of the component.
    Root,
    /// Another one is nearer.
    Nearer,
}

/// What is known about a place in a component.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Place {
    /// A node here is the root node.
    is_root: bool,
    watched: Watched,
}

impl Place {
    /// Somewhere.
    const UNKNOWN: Self = Self {
        is_root: false,
        watched: Watched::Nearer,
    };

    /// The same place for a node whose size is watched, if `is_watched`.
    fn node(self, is_watched: bool) -> Self {
        let watched = match (is_watched, self.is_root) {
            (false, _) => self.watched,
            (true, true) => self.watched.max(Watched::Root),
            (true, false) => Watched::Nearer,
        };
        Self { watched, ..self }
    }

    /// Where a component that is used here shows the views that it is given, if `shown` says that for the component.
    fn given(self, shown: Watched) -> Self {
        let place = match shown {
            Watched::Nowhere => self,
            Watched::Root => self.node(true),
            Watched::Nearer => Self::UNKNOWN,
        };
        place.inside()
    }

    /// Inside of a node here.
    const fn inside(self) -> Self {
        Self {
            is_root: false,
            ..self
        }
    }

    /// Either of two places.
    fn or(self, other: Self) -> Self {
        Self {
            is_root: self.is_root && other.is_root,
            watched: self.watched.max(other.watched),
        }
    }
}

/// The addresses of the nodes and calls that have a condition about `self.width`, and whether the scene or the query finds that width.
///
/// An address is only compared. One that isn't here is of a node outside of the program, or of a component that needn't be looked at.
#[derive(Debug)]
pub(super) struct Passed {
    known: HashMap<usize, bool>,
    /// What is said about the others.
    others: bool,
}

impl Passed {
    /// For a scene.
    pub fn new(program: &Program, facts: &Facts) -> Self {
        let asking = program
            .comps
            .iter_enumerated()
            .filter(|(_, comp)| asks(comp));
        let asking: Vec<CompId> = asking.map(|(id, _)| id).collect();
        Self {
            known: Walk::new(program).known(Finds::Watched(facts), &asking),
            others: false,
        }
    }

    /// For container queries that have the names of components.
    pub fn for_queries(program: &Program) -> Self {
        let mut walk = Walk::new(program);
        // Another one of its kind can only show a view of this component if a component of this kind can hold views from outside, or find some.
        let finds = (program.contexts.iter()).any(|context| walk.holds(context.ty))
            || (program.comps.iter())
                .any(|comp| comp.implements.is_some() && walk.holds_from_outside(comp));
        let mut known = HashMap::new();
        for (id, comp) in program.comps.iter_enumerated() {
            if asks(comp) && (finds || walk.holds_from_outside(comp)) {
                known.extend(walk.known(Finds::Named(id), &[id]));
            }
        }
        Self {
            known,
            others: true,
        }
    }

    /// Whether the conditions of this node find the right width.
    pub fn node_is_known(&self, node: &Node) -> bool {
        self.is_known(address(node))
    }

    /// The same for what a call adds to the root node of a component, if nothing in that component watches this node.
    pub fn use_is_known(&self, usage: &CompUse) -> bool {
        self.is_known(address(usage))
    }

    fn is_known(&self, address: usize) -> bool {
        self.known.get(&address).copied().unwrap_or(self.others)
    }
}

fn address<T>(of: &T) -> usize {
    std::ptr::from_ref(of).addr()
}

/// Whether a component has a condition about `self.width`.
fn asks(comp: &Component) -> bool {
    comp.uses_size.is_some_and(|sides| sides.width) && {
        let mut find = Asks(false);
        find.component(comp);
        find.0
    }
}

fn rules_ask(rules: &[Rule]) -> bool {
    let mut find = Asks(false);
    rules.iter().for_each(|rule| find.style_cond(&rule.cond));
    find.0
}

struct Asks(bool);

impl Visitor for Asks {
    fn style_cond(&mut self, cond: &StyleCond) {
        self.0 |= matches!(cond, StyleCond::SelfWidth(..));
        read::walk_style_cond(self, cond);
    }
    fn code(&mut self, _: &Code) {}
}

/// A walk through the views of one component after the other.
struct Walk<'a, 'p> {
    program: &'p Program,
    finds: Finds<'a>,
    /// What is around the views that a component is given, where it shows them.
    shown: IndexVec<CompId, Watched>,
    /// The functions of each component.
    funcs: Vec<Vec<FuncId>>,
    /// Whether a value of a type can have views in it.
    holds: HashMap<TyId, bool>,

    // About the component that is walked through
    comp: CompId,
    /// Where each block is shown, as far as that is known.
    blocks: Vec<Option<Place>>,
    /// What is around the views that it was given. `None` while it shows none.
    given: Option<Watched>,

    known: HashMap<usize, bool>,
}

impl<'a, 'p> Walk<'a, 'p> {
    fn new(program: &'p Program) -> Self {
        let mut funcs = vec![Vec::new(); program.comps.len()];
        for (id, func) in program.funcs.iter_enumerated() {
            if let Some((comp, _)) = func.owner {
                funcs[comp.index()].push(id);
            }
        }
        Self {
            program,
            finds: Finds::Named(CompId::new(0)),
            shown: IndexVec::new(),
            funcs,
            holds: HashMap::new(),
            comp: CompId::new(0),
            blocks: Vec::new(),
            given: None,
            known: HashMap::new(),
        }
    }

    /// Whether the right width is found, for each node and call with a condition in these components.
    fn known(&mut self, finds: Finds<'a>, asking: &[CompId]) -> HashMap<usize, bool> {
        if asking.is_empty() {
            return HashMap::new();
        }
        self.finds = finds;
        self.shown = (self.program.comps.iter())
            .map(|_| Watched::Nowhere)
            .collect();
        // Only a component that shows what it is given can have another answer when that of one inside of it has changed.
        let mut work: Vec<CompId> = self.program.comps.indices().collect();
        loop {
            let mut changed = false;
            work.retain(|id| {
                let given = self.component(*id);
                if let Some(given) = given
                    && given > self.shown[*id]
                {
                    self.shown[*id] = given;
                    changed = true;
                }
                given.is_some()
            });
            if !changed {
                break;
            }
        }
        self.known.clear();
        for id in asking {
            self.component(*id);
        }
        std::mem::take(&mut self.known)
    }

    /// Whether the size of the root node of a component is watched.
    fn is_sized(&self, comp: CompId) -> bool {
        match self.finds {
            Finds::Watched(facts) => facts.uses_size(comp),
            Finds::Named(named) => comp == named,
        }
    }

    /// Walks through a component, and says what is around the views that it is given.
    fn component(&mut self, id: CompId) -> Option<Watched> {
        let comp = &self.program.comps[id];
        self.comp = id;
        self.given = None;
        self.blocks.clear();
        self.blocks.resize(comp.blocks.len(), None);
        let watched = if self.is_sized(id) {
            Watched::Root
        } else {
            Watched::Nowhere
        };
        if !comp.blocks.is_empty() {
            let is_root = true;
            self.block(BlockId::new(0), Place { is_root, watched });
        }
        Rest::of(self, false).component(comp);
        for at in 0..self.funcs[id.index()].len() {
            let func = &self.program.funcs[self.funcs[id.index()][at]];
            Rest::of(self, true).func(func);
        }
        self.given
    }

    fn block(&mut self, id: BlockId, place: Place) {
        let views = &self.program.comps[self.comp].blocks[id].views;
        let place = Place {
            // Of several root nodes, one alone would be the wrong one for the others.
            is_root: place.is_root && views.len() == 1,
            ..place
        };
        let known = &mut self.blocks[id.index()];
        let place = known.map_or(place, |known| known.or(place));
        if known.replace(place) == Some(place) {
            return;
        }
        for view in views {
            self.view(view, place);
        }
    }

    fn view(&mut self, view: &View, place: Place) {
        match view {
            View::Node(node) => self.node(node, place),
            View::Comp(usage) => self.usage(usage, place),
            View::If {
                cond,
                then,
                or_else,
                ..
            } => {
                self.rest(&cond.expr);
                self.block(*then, place);
                if let Some(id) = or_else {
                    self.block(*id, place);
                }
            }
            View::Match { value, arms, .. } => {
                self.rest(&value.expr);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.rest(&guard.expr);
                    }
                    self.block(arm.body, place);
                }
            }
            View::For {
                iter, key, body, ..
            } => {
                self.rest(&iter.expr);
                if let Some(key) = key {
                    self.rest(&key.expr);
                }
                self.block(*body, place.inside());
            }
            View::Slot { value, .. } => self.value(&value.expr, place),
            View::ProvideContext { value, body, .. } => {
                // Whoever is inside may show it.
                self.value(&value.expr, Place::UNKNOWN);
                self.block(*body, place);
            }
            View::ProvideService { value, body, .. } => {
                for (_, value) in &value.props {
                    self.value(&value.expr, Place::UNKNOWN);
                }
                self.block(*body, place);
            }
        }
    }

    fn node(&mut self, node: &Node, place: Place) {
        let is_watched = match self.finds {
            Finds::Watched(facts) => facts.watches_node(node),
            Finds::Named(_) => false,
        };
        let place = place.node(is_watched);
        self.note(node, &node.rules, place);
        for usage in node.comp.iter().map(|usage| &**usage).chain(&node.gestures) {
            for (_, value) in &usage.props {
                self.value(&value.expr, Place::UNKNOWN);
            }
        }
        for attr in &node.attrs {
            self.rest(&attr.value.expr);
        }
        for child in &node.children {
            self.view(child, place.inside());
        }
    }

    fn usage(&mut self, usage: &CompUse, place: Place) {
        let is_watched = match self.finds {
            Finds::Watched(facts) => facts.any_uses_size(&usage.outer_gestures),
            Finds::Named(_) => false,
        };
        let place = place.node(is_watched);
        self.note(usage, &usage.outer_rules, place);
        let inside = place.given(self.shown[usage.comp]);
        for (_, value) in &usage.props {
            self.value(&value.expr, inside);
        }
        for value in (usage.outer_gestures.iter()).flat_map(|gesture| &gesture.props) {
            self.value(&value.1.expr, Place::UNKNOWN);
        }
    }

    fn note<T>(&mut self, of: &T, rules: &[Rule], place: Place) {
        if rules_ask(rules) {
            let is_known = place.watched != Watched::Nearer;
            *self.known.entry(address(of)).or_insert(true) &= is_known;
        }
    }

    /// A value whose views are shown at a place.
    fn value(&mut self, expr: &Expr, place: Place) {
        if !self.holds(expr.ty) {
            return self.rest(expr);
        }
        match &expr.kind {
            ExprKind::ViewBlock(id) => self.block(*id, place),
            ExprKind::MakeView(usage) => self.usage(usage, place),
            ExprKind::Cell(_) | ExprKind::Local(_) => {
                self.given = self.given.max(Some(place.watched));
            }
            ExprKind::Some(inner) | ExprKind::Convert(_, inner) | ExprKind::Field(inner, _) => {
                self.value(inner, place);
            }
            ExprKind::Struct(parts) | ExprKind::Tuple(parts) | ExprKind::List(parts) => {
                parts.iter().for_each(|part| self.value(part, place));
            }
            // A function of the component, such as a view with parameters. Those can be views too, and shown anywhere in it.
            ExprKind::CallValue(func, args) => {
                self.value(func, place);
                args.iter().for_each(|arg| self.value(arg, Place::UNKNOWN));
            }
            ExprKind::If(cond, then, or_else) => {
                self.rest(cond);
                self.value(then, place);
                if let Some(other) = or_else {
                    self.value(other, place);
                }
            }
            ExprKind::Match(value, arms) => {
                self.rest(value);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.rest(guard);
                    }
                    self.value(&arm.body, place);
                }
            }
            _ => Rest::of(self, true).expr(expr),
        }
    }

    /// Code that shows nothing by itself. What it gives a name to is looked at where the name is.
    fn rest(&mut self, expr: &Expr) {
        Rest::of(self, false).expr(expr);
    }

    /// Whether a component can have views that others have made. What a name of its own stands for comes from one of the other cells, or is its own.
    fn holds_from_outside(&mut self, comp: &Component) -> bool {
        comp.cells.iter().any(|cell| {
            let is_name = matches!(
                cell.kind,
                CellKind::Let(_) | CellKind::Computed(_) | CellKind::Item | CellKind::Bound
            );
            !is_name && self.holds(cell.ty)
        })
    }

    /// Whether a value can have views in it.
    fn holds(&mut self, ty: TyId) -> bool {
        if let Some(known) = self.holds.get(&ty) {
            return *known;
        }
        let program = self.program;
        let mut seen = BitSet::new();
        let mut work = vec![ty];
        let mut holds = false;
        while let Some(ty) = work.pop() {
            if !seen.insert(ty.index()) {
                continue;
            }
            match program.types.get(ty) {
                Ty::View | Ty::ScenePart => {
                    holds = true;
                    break;
                }
                Ty::Optional(of) | Ty::List(of) | Ty::Set(of) | Ty::Task(of) => work.push(*of),
                Ty::Map(key, value) => work.extend([*key, *value]),
                Ty::Tuple(parts) => work.extend(parts),
                Ty::Func { params, ret, .. } => {
                    work.push(*ret);
                    work.extend(params);
                }
                Ty::Struct(id, _) => {
                    work.extend(program.structs[*id].fields.iter().map(|field| field.ty));
                }
                Ty::Enum(id, _) => {
                    let parts = program.enums[*id].cases.iter().flat_map(|c| &c.payload);
                    work.extend(parts.map(|(_, ty)| *ty));
                }
                _ => {}
            }
        }
        self.holds.insert(ty, holds);
        holds
    }
}

/// Code whose views can be shown anywhere.
struct Rest<'w, 'a, 'p> {
    walk: &'w mut Walk<'a, 'p>,
    /// What is read goes on to a place that this doesn't follow.
    goes_on: bool,
}

impl<'w, 'a, 'p> Rest<'w, 'a, 'p> {
    const fn of(walk: &'w mut Walk<'a, 'p>, goes_on: bool) -> Self {
        Self { walk, goes_on }
    }

    fn with(&mut self, goes_on: bool, inside: impl FnOnce(&mut Self)) {
        let before = std::mem::replace(&mut self.goes_on, goes_on);
        inside(self);
        self.goes_on = before;
    }
}

impl Visitor for Rest<'_, '_, '_> {
    fn view(&mut self, _: BlockId, _: &View) {
        // The walk comes to it from where it is shown.
    }

    fn stmt(&mut self, stmt: &Stmt) {
        self.with(true, |rest| read::walk_stmt(rest, stmt));
    }

    fn expr(&mut self, expr: &Expr) {
        let goes_on = match &expr.kind {
            ExprKind::ViewBlock(id) => return self.walk.block(*id, Place::UNKNOWN),
            ExprKind::MakeView(usage) => return self.walk.usage(usage, Place::UNKNOWN),
            ExprKind::Cell(_) | ExprKind::Local(_) => {
                if self.goes_on && self.walk.holds(expr.ty) {
                    self.walk.given = Some(Watched::Nearer);
                }
                return;
            }
            // These give what the values are about, and no more.
            ExprKind::Call(func, ..)
                if !matches!(self.walk.program.funcs[*func].body, FuncBody::Expr(_)) =>
            {
                self.goes_on
            }
            ExprKind::Call(..)
            | ExprKind::CallMut(..)
            | ExprKind::CallValue(..)
            | ExprKind::CallTrait { .. }
            | ExprKind::CallService(..)
            | ExprKind::Emit(..)
            | ExprKind::Closure(..)
            | ExprKind::MakeService(..) => true,
            _ => self.goes_on && self.walk.holds(expr.ty),
        };
        self.with(goes_on, |rest| read::walk_expr(rest, expr));
    }
}
