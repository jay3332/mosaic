//! The parts of a program outside of functions, for [`Flow`]: constants, components with their views, and the app.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{Idx, IndexVec, Span};
use mosaic_ir::{
    Attr, BlockId, CellKind, Code, CompId, CompKind, CompUse, Component, FuncId, Handler,
    HandlerEvent, Local, LocalId, Node, PageFact, Rule, StyleCond, View,
};

use super::flow::{Flow, Role, SHOWN, To, Value};
use super::mark::Mark;
use super::reached::Reached;
use crate::checker::Checker;
use crate::decl::Source;
use crate::hash::Map;

/// How often marks of names without a written type are looked for again.
const ROUNDS: usize = 3;

impl<'c, 'a> Flow<'c, 'a> {
    /// Looks at everything in a program that somebody can see. Tests, specs and explorations have nothing for people.
    pub fn of(c: &'c Checker<'a>, no_locals: &'c IndexVec<LocalId, Local>) -> Self {
        let reached = Reached::new(c);
        let mut flow = Flow::over(c, no_locals, &reached, Map::default());
        // `let title = card.title` says nothing about its type. What it is was perhaps found only after it was used.
        for _ in 0..ROUNDS {
            let known = std::mem::take(&mut flow.known);
            let before = known.clone();
            flow = Flow::over(c, no_locals, &reached, known);
            if flow.known == before {
                break;
            }
        }
        flow
    }

    fn over(
        c: &'c Checker<'a>,
        no_locals: &'c IndexVec<LocalId, Local>,
        reached: &Reached,
        known: Map<Span, Mark>,
    ) -> Self {
        let mut flow = Flow::new(c, no_locals);
        flow.known = known;
        for test in &c.program.tests {
            flow.leave_out(test.func);
        }
        for refined in &c.program.refined {
            flow.leave_out(refined.condition);
        }
        for (id, decl) in c.structs.iter_enumerated() {
            for (field, ast) in c.program.structs[id].fields.iter().zip(&decl.ast.fields) {
                if let Some(default) = &field.default {
                    let to = To::new(flow.written(&ast.ty), ast.name.span);
                    flow.code(default, &to);
                }
            }
        }
        for (id, global) in c.program.globals.iter_enumerated() {
            if !reached.has_global(id) {
                continue;
            }
            // Those with files are in no code.
            let Some(info) = c.globals.get(id) else {
                continue;
            };
            let name = info.ast.name.span;
            let to = To::new(flow.mark_of_name(name), name);
            let value = flow.code(&global.value, &to);
            flow.name(name, &value);
            flow.types.insert(name, global.ty);
        }
        for (id, context) in c.program.contexts.iter_enumerated() {
            if !reached.has_context(id) {
                continue;
            }
            let place = &c.contexts[id];
            let to = To::new(flow.written(&place.ast.ty), place.ast.name.span);
            flow.code(&context.default, &to);
        }
        for (id, _) in c.program.funcs.iter_enumerated() {
            if reached.has_func(id) && !matches!(c.funcs[id].source, Source::None) {
                flow.func(id);
            }
        }
        for (id, comp) in c.program.comps.iter_enumerated() {
            if reached.has_comp(id) {
                flow.instance(id, comp);
            }
        }
        // Before the contexts of the app, which can have a reason too.
        for title in &c.notes.titles {
            flow.code(&title.code, &To::words(Role::Title(title.what)));
        }
        if let Some(app) = &c.program.app {
            for (_, provided) in &app.provides {
                flow.properties(provided.comp, &provided.props);
            }
            for (id, value) in &app.contexts {
                let ast = c.contexts[*id].ast;
                let to = To::new(flow.written(&ast.ty), ast.name.span);
                flow.code(value, &to);
            }
            for window in &app.windows {
                for (_, value) in &window.args {
                    flow.give(value, &To::default());
                }
            }
        }
        // Whatever else was made, such as handlers of a gesture.
        for (id, _) in c.program.funcs.iter_enumerated() {
            if reached.has_func(id) && !flow.seen.contains(id.index()) {
                flow.made(id, &[], To::default());
            }
        }
        flow
    }

    /// Leaves out a function with all lambdas in it.
    fn leave_out(&mut self, id: FuncId) {
        if self.seen.insert(id.index()) {
            for inside in &self.c.funcs[id].closures {
                self.leave_out(*inside);
            }
        }
    }

    fn instance(&mut self, id: CompId, comp: &'c Component) {
        self.comp = Some(id);
        for cell in &comp.cells {
            let to = To::new(self.mark_of_name(cell.span), cell.span);
            match &cell.kind {
                CellKind::State(code) | CellKind::Computed(code) | CellKind::Let(code) => {
                    let value = self.code(code, &to);
                    self.name(cell.span, &value);
                    self.types.insert(cell.span, cell.ty);
                }
                CellKind::Async { call, .. } => {
                    self.code(call, &To::default());
                }
                _ => {}
            }
        }
        for prop in &comp.props {
            if let Some(default) = &prop.default {
                let to = self.property(id, prop.cell);
                self.code(default, &to);
            }
        }
        for watch in &comp.watches {
            self.code(&watch.value, &To::default());
            self.made(watch.func, &[], To::default());
        }
        for func in &comp.mounts {
            self.made(*func, &[], To::default());
        }
        for (fact, code) in &comp.page {
            let to = match fact {
                PageFact::Title | PageFact::Description => To::words(Role::Title(fact.name())),
                _ => To::default(),
            };
            self.code(code, &to);
        }
        if let CompKind::Gesture { phases, .. } = &comp.kind {
            for handler in phases.iter().flatten() {
                self.handler(handler, None);
            }
        }
        // Blocks are looked at where they are used, which says what they are in. The first is the root.
        if !comp.blocks.is_empty() {
            self.block(BlockId(0));
        }
        self.comp = None;
    }

    pub fn block(&mut self, id: BlockId) {
        let Some(comp) = self.comp else {
            return;
        };
        for view in &self.program.comps[comp].blocks[id].views {
            self.view(view);
        }
    }

    fn view(&mut self, view: &'c View) {
        let nowhere = To::default();
        match view {
            View::Node(node) => self.node(node),
            View::Comp(usage) => self.component(usage),
            View::If {
                cond,
                then,
                or_else,
                ..
            } => {
                self.code(cond, &nowhere);
                self.block(*then);
                if let Some(or_else) = or_else {
                    self.block(*or_else);
                }
            }
            View::Match { value, arms, .. } => {
                let found = self.code(value, &nowhere);
                for arm in arms {
                    self.pattern(&arm.pattern, value.expr.ty, found.clone());
                    if let Some(guard) = &arm.guard {
                        self.code(guard, &nowhere);
                    }
                    self.block(arm.body);
                }
            }
            View::For {
                iter,
                range,
                pattern,
                key,
                body,
                ..
            } => {
                let found = self.code(iter, &nowhere);
                if range.is_none() {
                    self.items(pattern, iter.expr.ty, found);
                }
                if let Some(key) = key {
                    self.code(key, &nowhere);
                }
                self.block(*body);
            }
            View::Slot { value, .. } => {
                self.code(value, &nowhere);
            }
            View::ProvideContext {
                context,
                value,
                body,
            } => {
                let ast = self.c.contexts[*context].ast;
                let to = To::new(self.written(&ast.ty), ast.name.span);
                self.code(value, &to);
                self.block(*body);
            }
            View::ProvideService { value, body, .. } => {
                self.properties(value.comp, &value.props);
                self.block(*body);
            }
        }
    }

    fn node(&mut self, node: &'c Node) {
        if let Some(usage) = &node.comp {
            self.component(usage);
        }
        self.attrs(&node.attrs);
        self.looks(node);
        if self.marked(node) {
            for child in &node.children {
                if let View::Node(span) = child {
                    let others = |attr: &&Attr| attr.prop != PropId::Text;
                    self.attrs(span.attrs.iter().filter(others));
                    self.looks(span);
                }
            }
            return;
        }
        for child in &node.children {
            self.view(child);
        }
        if node.kind == NodeKind::Text && node.children.len() > 1 {
            let is_inside = |at: &Span| {
                at.file == node.span.file && node.span.start <= at.start && at.end <= node.span.end
            };
            let strings = self.found.iter().filter(|(at, found)| {
                is_inside(at) && found.is_sentence && found.role == Role::Attr(PropId::Text)
            });
            let strings: Vec<Span> = strings.map(|(at, _)| *at).collect();
            if strings.len() > 1 {
                self.changing.insert(node.span, strings);
            }
        }
    }

    /// What a node has besides its properties and what is in it.
    fn looks(&mut self, node: &'c Node) {
        self.rules(&node.rules);
        for handler in &node.handlers {
            self.handler(handler, None);
        }
        for gesture in &node.gestures {
            self.component(gesture);
        }
    }

    fn attrs(&mut self, attrs: impl IntoIterator<Item = &'c Attr>) {
        for attr in attrs {
            let is_for_people = matches!(
                attr.prop,
                PropId::Text
                    | PropId::Label
                    | PropId::Hint
                    | PropId::ValueText
                    | PropId::Placeholder
            );
            let to = if is_for_people {
                let ty = attr.value.expr.ty;
                let is_optional = matches!(self.c.kind(ty), mosaic_ir::Ty::Optional(_));
                let to = To::words(Role::Attr(attr.prop));
                To {
                    mark: if is_optional {
                        Mark::of_parts(vec![to.mark])
                    } else {
                        to.mark
                    },
                    ..to
                }
            } else {
                To::default()
            };
            self.code(&attr.value, &to);
        }
    }

    fn rules(&mut self, rules: &'c [Rule]) {
        for rule in rules {
            self.condition(&rule.cond);
            self.attrs(&rule.attrs);
        }
    }

    fn condition(&mut self, cond: &'c StyleCond) {
        match cond {
            StyleCond::Code(code) => {
                self.code(code, &To::default());
            }
            StyleCond::Not(cond) => self.condition(cond),
            StyleCond::All(all) | StyleCond::Any(all) => {
                all.iter().for_each(|cond| self.condition(cond));
            }
            _ => {}
        }
    }

    /// A use of a component, with the views in its braces.
    pub fn component(&mut self, usage: &'c CompUse) {
        self.inside.push(self.program.comps[usage.comp].name);
        self.properties(usage.comp, &usage.props);
        self.inside.pop();
        for handler in &usage.handlers {
            self.handler(handler, Some(usage.comp));
        }
        self.attrs(&usage.outer);
        self.rules(&usage.outer_rules);
        for handler in &usage.outer_handlers {
            self.handler(handler, None);
        }
        for gesture in &usage.outer_gestures {
            self.component(gesture);
        }
    }

    fn properties(&mut self, comp: CompId, props: &'c [(mosaic_ir::CellId, Code)]) {
        use super::mark::{filled, find_args, has_params};
        let generics = self.program.comps[comp].generics.len();
        let mut known = vec![Mark::None; generics];
        for (cell, value) in props {
            let mut to = self.property(comp, *cell);
            let ty = self.program.comps[comp].cells[*cell].ty;
            to.mark = filled(self.c, ty, &to.mark, &known);
            let found = self.code(value, &to);
            if has_params(self.c, ty) {
                find_args(self.c, ty, &found.mark, &mut known);
            }
        }
    }

    /// A handler, whose parameters are those of the event.
    fn handler(&mut self, handler: &Handler, comp: Option<CompId>) {
        let params: Vec<Value> = match handler.event {
            HandlerEvent::Comp(event) => self
                .event_params(comp, event)
                .into_iter()
                .map(|name| self.of_place(Some(name)))
                .collect(),
            HandlerEvent::Scene(_) => Vec::new(),
        };
        self.made(handler.func, &params, To::default());
    }

    /// The places that people see, directly or by way of others.
    pub fn shown(&self) -> crate::hash::Set<Span> {
        let mut shown = crate::hash::Set::default();
        let mut todo = vec![SHOWN];
        while let Some(place) = todo.pop() {
            for from in self.from.get(&place).into_iter().flatten() {
                if shown.insert(*from) {
                    todo.push(*from);
                }
            }
        }
        shown
    }
}
