//! Views and style rules whose conditions are constant.

use std::collections::BTreeSet;

use mosaic_abi::{EventId, PropId};
use mosaic_base::{BitSet, Idx};

use super::eval::Eval;
use super::facts::Facts;
use super::shape::{as_bool, binds, binds_cells, boolean};
use super::value::{from_expr, is_constant};
use crate::{
    Attr, Block, BlockId, CellId, CellKind, Code, CompId, CompUse, Component, Expr, ExprKind,
    FuncBody, FuncId, Handler, HandlerEvent, Node, Pattern, PatternVar, Program, Rule, StyleCond,
    Ty, View, mono,
};

/// Picks branches of views and drops rules that never apply. Blocks that this leaves unused are taken out by
/// [`super::cells::remove_unused`].
pub(super) fn simplify(program: &mut Program, facts: &Facts) {
    let given = Given {
        is_left_to_right: program.is_left_to_right(),
        read: read_contexts(program),
        carried: carried_types(program),
    };
    // Where the contents of a block have moved, by component.
    let mut moved: Vec<Vec<BlockId>> = Vec::with_capacity(program.comps.len());
    for id in program.comps.indices() {
        let empty = mono::empty_component(&program.comps[id]);
        let mut comp = std::mem::replace(&mut program.comps[id], empty);
        moved.push(component(program, facts, &given, id, &mut comp));
        program.comps[id] = comp;
    }
    for func in program.funcs.iter_mut() {
        if let Some((comp, block)) = &mut func.owner
            && let Some(new) = moved[comp.index()].get(block.index())
        {
            *block = *new;
        }
    }
}

/// What the whole program says about its views.
struct Given {
    /// Nothing in it runs from right to left, so a view needs no direction.
    is_left_to_right: bool,
    /// The contexts that somebody reads.
    read: BitSet,
    /// The numbers of the types that its views carry.
    carried: BTreeSet<i32>,
}

fn carried_types(program: &Program) -> BTreeSet<i32> {
    struct Find<'a>(&'a Program, BTreeSet<i32>);
    impl crate::visit::Visitor for Find<'_> {
        fn attr(&mut self, attr: &Attr) {
            if attr.prop == PropId::Carry && !is_none(&attr.value) {
                self.1.insert(self.0.carried(attr.value.expr.ty));
            }
        }
    }
    let mut find = Find(program, BTreeSet::new());
    for comp in program.comps.iter() {
        crate::visit::Visitor::component(&mut find, comp);
    }
    find.1
}

fn is_none(code: &Code) -> bool {
    matches!(code.expr.kind, ExprKind::None)
}

fn read_contexts(program: &Program) -> BitSet {
    let cells = program.comps.iter().flat_map(|comp| &comp.cells);
    cells
        .filter_map(|cell| match cell.kind {
            CellKind::Context(id) => Some(id.index()),
            _ => None,
        })
        .collect()
}

fn component(
    program: &Program,
    facts: &Facts,
    given: &Given,
    id: CompId,
    comp: &mut Component,
) -> Vec<BlockId> {
    let mut views = Views {
        program,
        facts,
        given,
        noticed: facts.noticed_lets(program, id, comp),
        comp: id,
        moved: comp.blocks.indices().collect(),
        blocks: std::mem::take(&mut comp.blocks.raw),
        seen: BitSet::new(),
    };
    for i in 0..views.blocks.len() {
        views.settle(BlockId::new(i));
    }
    let Views {
        mut moved, blocks, ..
    } = views;
    comp.blocks.raw = blocks;
    // A block may have moved into one that has moved itself.
    for i in 0..moved.len() {
        let mut at = moved[i];
        while moved[at.index()] != at {
            at = moved[at.index()];
        }
        moved[i] = at;
    }
    for (i, block) in comp.blocks.iter_mut().enumerate() {
        if let Some(parent) = &mut block.parent
            && moved[i].index() == i
        {
            *parent = moved[parent.index()];
        }
    }
    for cell in comp.cells.iter_mut() {
        if let Some(block) = &mut cell.block {
            *block = moved[block.index()];
        }
    }
    for (id, block) in comp.blocks.iter_enumerated() {
        for cell in &block.params {
            comp.cells[*cell].block = Some(id);
        }
    }
    let does_nothing = |func: FuncId| match &program.funcs[func].body {
        FuncBody::Expr(body) => facts.droppable(program, Some(id), body),
        _ => false,
    };
    comp.mounts.retain(|func| !does_nothing(*func));
    comp.watches.retain(|watch| {
        let value = &watch.value.expr;
        !(is_constant(value)
            || does_nothing(watch.func) && facts.droppable(program, Some(id), value))
    });
    moved
}

struct Views<'a> {
    program: &'a Program,
    facts: &'a Facts,
    given: &'a Given,
    /// The `let`s that run where they stand, and could be noticed there.
    noticed: BitSet,
    comp: CompId,
    /// The blocks of the component. One that has moved is left empty.
    blocks: Vec<Block>,
    moved: Vec<BlockId>,
    seen: BitSet,
}

impl Views<'_> {
    /// Simplifies the views of a block, after those of the blocks in it.
    fn settle(&mut self, id: BlockId) {
        if !self.seen.insert(id.index()) {
            return;
        }
        let mut views = std::mem::take(&mut self.blocks[id.index()].views);
        self.list(id, &mut views);
        self.blocks[id.index()].views = views;
    }

    fn list(&mut self, id: BlockId, views: &mut Vec<View>) {
        let mut out = Vec::with_capacity(views.len());
        for mut view in views.drain(..) {
            match &mut view {
                View::Node(node) => self.node(id, node),
                View::Comp(usage) => self.usage(usage),
                View::If { cond, then, .. } => self.never_shown(cond, then),
                _ => {}
            }
            match self.chosen(&view) {
                Chosen::Itself => out.push(view),
                Chosen::Nothing => {}
                Chosen::Block(block) => {
                    self.settle(block);
                    let inner = &self.blocks[block.index()];
                    // The `let`s of a block come before its views.
                    let mut lets = inner.lets.iter();
                    if !inner.params.is_empty()
                        || tells_the_end(&inner.views)
                        || lets.any(|cell| self.noticed.contains(cell.index()))
                    {
                        out.push(view);
                        continue;
                    }
                    self.moved[block.index()] = id;
                    let inner = &mut self.blocks[block.index()];
                    out.append(&mut inner.views);
                    let lets = std::mem::take(&mut inner.lets);
                    self.blocks[id.index()].lets.extend(lets);
                }
            }
        }
        *views = out;
    }

    /// Gives a view an empty block instead of one with names that the condition can't set anymore, because it never holds, although it may
    /// still stop. The functions of the old one, which may use its names, go away with it.
    fn never_shown(&mut self, cond: &Code, then: &mut BlockId) {
        let block = &self.blocks[then.index()];
        if block.params.is_empty() {
            return;
        }
        let params = set_cells(&cond.expr);
        if block.params.iter().all(|cell| params.contains(cell)) {
            return;
        }
        let parent = block.parent;
        self.blocks[then.index()]
            .params
            .retain(|cell| !params.contains(cell));
        let empty = Block {
            parent,
            params,
            lets: Vec::new(),
            views: Vec::new(),
        };
        *then = BlockId::new(self.blocks.len());
        self.moved.push(*then);
        self.blocks.push(empty);
    }

    /// What a view with a constant condition always shows. One that waits for a size shows nothing at first.
    fn chosen(&self, view: &View) -> Chosen {
        if view.waits() {
            return Chosen::Itself;
        }
        match view {
            View::If {
                cond,
                then,
                or_else,
                ..
            } => match as_bool(&cond.expr) {
                Some(true) => Chosen::Block(*then),
                Some(false) => or_else.map_or(Chosen::Nothing, Chosen::Block),
                None => Chosen::Itself,
            },
            View::Match { value, arms, .. } => {
                for arm in arms {
                    match self.fits(&arm.pattern, &value.expr) {
                        Some(false) => {}
                        Some(true) if arm.guard.is_none() && !binds(&arm.pattern) => {
                            return Chosen::Block(arm.body);
                        }
                        _ => return Chosen::Itself,
                    }
                }
                Chosen::Itself
            }
            View::For { iter, .. } => match &iter.expr.kind {
                ExprKind::List(items) if items.is_empty() => Chosen::Nothing,
                ExprKind::Map(entries) if entries.is_empty() => Chosen::Nothing,
                _ => Chosen::Itself,
            },
            View::ProvideContext {
                context,
                value,
                body,
            } if !self.given.read.contains(context.index()) && self.droppable(value) => {
                Chosen::Block(*body)
            }
            _ => Chosen::Itself,
        }
    }

    fn fits(&self, pattern: &Pattern, value: &Expr) -> Option<bool> {
        let value = from_expr(self.program, value)?;
        if binds_cells(pattern) {
            return None;
        }
        let mut eval = Eval::new(self.program, &[], 1000);
        eval.pattern(pattern, &value, &mut Vec::new()).ok()
    }

    fn node(&mut self, id: BlockId, node: &mut Node) {
        self.list(id, &mut node.children);
        self.direction(&mut node.attrs);
        self.carrying(&mut node.attrs, &mut node.handlers);
        self.commands(&mut node.attrs, &mut node.handlers);
        selection(node);
        // Where nothing is below it, that is the default.
        node.attrs.retain(|attr| {
            !matches!(attr.prop, PropId::Disabled | PropId::EnterSubmits)
                || as_bool(&attr.value.expr) != Some(false)
        });
        self.rules(&mut node.attrs, &mut node.rules);
        for usage in node
            .comp
            .iter_mut()
            .map(|c| &mut **c)
            .chain(&mut node.gestures)
        {
            self.usage(usage);
        }
    }

    fn usage(&self, usage: &mut CompUse) {
        self.direction(&mut usage.outer);
        self.carrying(&mut usage.outer, &mut usage.outer_handlers);
        self.commands(&mut usage.outer, &mut usage.outer_handlers);
        self.rules(&mut usage.outer, &mut usage.outer_rules);
    }

    /// Leaves out what a view never carries, and handlers for what no view carries. So a component that can move things costs nothing
    /// where nobody asks for it.
    fn carrying(&self, attrs: &mut Vec<Attr>, handlers: &mut Vec<Handler>) {
        attrs.retain(|attr| attr.prop != PropId::Carry || !is_none(&attr.value));
        handlers.retain(|handler| {
            !self.program.is_for_carried(handler)
                || (self.given.carried).contains(&self.program.numbers(handler.func).0)
        });
    }

    /// Leaves out what is said of a command that is always `none`, and the handlers for its keys, which use none then. So a component that
    /// can have a command costs nothing where nobody gives it one.
    fn commands(&self, attrs: &mut Vec<Attr>, handlers: &mut Vec<Handler>) {
        attrs.retain(|attr| match attr.prop {
            PropId::CommandKeys | PropId::Disabled => !is_none(&attr.value),
            PropId::CommandOff => !is_none(&attr.value) && as_bool(&attr.value.expr) != Some(false),
            _ => true,
        });
        handlers.retain(|handler| {
            let is_deaf = || match &self.program.funcs[handler.func].body {
                FuncBody::Expr(body) => as_bool(body) == Some(false),
                _ => false,
            };
            let is_for_keys = matches!(
                handler.event,
                HandlerEvent::Scene(EventId::Shortcut | EventId::HasShortcut)
            );
            !is_for_keys || !is_deaf()
        });
    }

    /// Where all runs from left to right, a view doesn't have to say it.
    fn direction(&self, attrs: &mut Vec<Attr>) {
        if self.given.is_left_to_right {
            attrs.retain(|attr| attr.prop != PropId::Direction || !self.droppable(&attr.value));
        }
    }
}

/// Leaves out a `selection` that is always `none`, and the handler that hears of another one. So a field costs nothing more where nobody
/// asks for it.
fn selection(node: &mut Node) {
    use PropId as P;
    let is_about =
        |prop: PropId| matches!(prop, P::SelectionStart | P::SelectionEnd | P::CaretFirst);
    (node.attrs).retain(|attr| !is_about(attr.prop) || !is_none(&attr.value));
    if !node.attrs.iter().any(|attr| attr.prop == P::SelectionStart) {
        let hears = HandlerEvent::Scene(EventId::SelectionChange);
        node.handlers.retain(|handler| handler.event != hears);
    }
}

/// The cells that the patterns in a condition set.
fn set_cells(e: &Expr) -> Vec<CellId> {
    struct Sets(Vec<CellId>);
    impl crate::visit::Visitor for Sets {
        fn expr(&mut self, e: &Expr) {
            if let ExprKind::Is(_, p) = &e.kind {
                cells_of(p, &mut self.0);
            }
            crate::visit::read::walk_expr(self, e);
        }
    }
    let mut sets = Sets(Vec::new());
    crate::visit::Visitor::expr(&mut sets, e);
    sets.0
}

fn cells_of(p: &Pattern, out: &mut Vec<CellId>) {
    match p {
        // Every side of an `Or` has the same names.
        Pattern::Bind(PatternVar::Cell(cell)) if !out.contains(cell) => out.push(*cell),
        Pattern::Some(p) => cells_of(p, out),
        Pattern::Variant(_, ps) | Pattern::Tuple(ps) | Pattern::Or(ps) => {
            ps.iter().for_each(|p| cells_of(p, out));
        }
        _ => {}
    }
}

/// Whether a node of this block hears when it disappears. The nodes of a block hear that after everything in the blocks inside of it, so
/// such a block has to stay one.
fn tells_the_end(views: &[View]) -> bool {
    views.iter().any(|view| {
        let View::Node(node) = view else {
            return false;
        };
        let disappears = |h: &Handler| h.event == HandlerEvent::Scene(EventId::Disappear);
        node.handlers.iter().any(disappears) || tells_the_end(&node.children)
    })
}

enum Chosen {
    Itself,
    Nothing,
    Block(BlockId),
}

impl Views<'_> {
    /// Drops rules that never apply, and makes those that always do part of the node where nothing in between could tell. Conditions and
    /// values are evaluated whether a rule applies or not, so those that could stop the program stay.
    fn rules(&self, attrs: &mut Vec<Attr>, rules: &mut Vec<Rule>) {
        let mut earlier: Vec<PropId> = Vec::new();
        rules.retain_mut(|rule| {
            let known = self
                .condition(&mut rule.cond)
                .filter(|_| self.is_quiet(&rule.cond));
            if known == Some(false) && rule.attrs.iter().all(|a| self.droppable(&a.value)) {
                return false;
            }
            // One that is `none` leaves the property to what is below it.
            let sets =
                |a: &Attr| !matches!(self.program.types.get(a.value.expr.ty), Ty::Optional(_));
            let replaces = |a: &Attr| {
                let mut old = attrs.iter().filter(|old| old.prop == a.prop);
                old.all(|old| self.droppable(&old.value))
            };
            let free = |a: &Attr| sets(a) && replaces(a) && !earlier.contains(&a.prop);
            if known == Some(true) && rule.attrs.iter().all(free) {
                for attr in rule.attrs.drain(..) {
                    match attrs.iter_mut().find(|a| a.prop == attr.prop) {
                        Some(old) => *old = attr,
                        None => attrs.push(attr),
                    }
                }
                return false;
            }
            if known == Some(true) {
                let span = rule
                    .attrs
                    .first()
                    .map_or_else(Default::default, |a| a.value.expr.span);
                rule.cond = StyleCond::Code(Code::constant(boolean(true, span)));
            }
            earlier.extend(rule.attrs.iter().map(|a| a.prop));
            true
        });
    }

    fn droppable(&self, code: &Code) -> bool {
        self.facts
            .droppable(self.program, Some(self.comp), &code.expr)
    }

    /// Whether evaluating a condition can't be noticed.
    fn is_quiet(&self, cond: &StyleCond) -> bool {
        match cond {
            StyleCond::Code(code) => self.droppable(code),
            StyleCond::Not(cond) => self.is_quiet(cond),
            StyleCond::All(all) | StyleCond::Any(all) => all.iter().all(|c| self.is_quiet(c)),
            _ => true,
        }
    }

    /// Simplifies a condition. Says whether it always or never holds.
    fn condition(&self, cond: &mut StyleCond) -> Option<bool> {
        // `decides` is what one part has to be so that the others don't matter.
        let (parts, decides) = match cond {
            StyleCond::Code(code) => return as_bool(&code.expr),
            StyleCond::Not(inner) => return self.condition(inner).map(|known| !known),
            StyleCond::All(all) => (all, false),
            StyleCond::Any(any) => (any, true),
            _ => return None,
        };
        let mut decided = false;
        let mut open = false;
        parts.retain_mut(|c| {
            let known = self.condition(c);
            decided |= known == Some(decides);
            open |= known.is_none();
            known.is_none() || known == Some(decides) || !self.is_quiet(c)
        });
        if decided {
            return Some(decides);
        }
        if !open {
            return Some(!decides);
        }
        if parts.len() == 1 {
            *cond = parts.remove(0);
        }
        None
    }
}
