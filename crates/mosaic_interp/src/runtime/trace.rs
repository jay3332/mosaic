//! What a program did, and why: for tools that explain programs. Nothing is noted before somebody asks for it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Write;
use std::rc::{Rc, Weak};

use mosaic_base::{Idx, Span, Symbol};
use mosaic_ir::{BlockId, CellId, CellKind, CompId, CompKind, TyId};
use mosaic_scene::{EventData, NodeId};

use super::Runtime;
use crate::code::{Chunk, Pc};
use crate::instance::Scope;
use crate::plan::{CompPlan, Dep, LayerPlan, Part, Quick, SlotValue, UsePlan, ViewPlan};
use crate::value::identical;
use crate::views::{NodeView, scopes_in};
use crate::{Trap, Value};

/// Everything that happened after one cause until the program was at rest again.
#[derive(Clone, Debug, Default)]
pub struct Turn {
    /// Such as `click`, `the start` or `a timer`.
    pub cause: String,
    /// Events that came to a view.
    pub events: Vec<Seen>,
    /// Events that components sent to whoever uses them, in order.
    pub sent: Vec<Sent>,
    /// States that have another value after the turn than before it, in the order in which they were changed first.
    pub changes: Vec<Change>,
    /// Pieces of code in views that ran again, in order. The first run of new views isn't here.
    pub ran: Vec<Ran>,
    /// What views on the screen got from that.
    pub updated: Vec<Updated>,
    /// Paths of new instances, without those inside of them.
    pub made: Vec<String>,
    /// Paths of instances that are gone, without those inside of them.
    pub removed: Vec<String>,
    /// Why the program stopped in this turn.
    pub stopped: Option<Trap>,
    /// The time of the program, in ms.
    pub at: f64,
    /// How many ms the code needed. Nothing in a browser, where no clock is as exact.
    pub took: f64,
}

/// Says how long a turn takes, while turns are noted.
#[derive(Default)]
pub(super) struct Watch {
    #[cfg(not(target_family = "wasm"))]
    began: Option<std::time::Instant>,
}

impl Watch {
    pub fn begin(&mut self) {
        #[cfg(not(target_family = "wasm"))]
        {
            self.began = Some(std::time::Instant::now());
        }
    }

    fn took(&mut self) -> f64 {
        #[cfg(not(target_family = "wasm"))]
        let took = self.began.take();
        #[cfg(target_family = "wasm")]
        let took: Option<std::time::Instant> = None;
        took.map_or(0.0, |began| began.elapsed().as_secs_f64() * 1000.0)
    }
}

/// An event that came to a view.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    /// The window.
    pub window: u32,
    /// The view.
    pub node: NodeId,
    /// Which one that is in the source, like `App/Row#2/Button`.
    pub path: String,
    /// What people call it: `button "Save"`.
    pub view: String,
    /// `click`, `key`, …
    pub event: &'static str,
    /// What came with it, for people. Empty if there is nothing to tell.
    pub data: String,
}

/// An event that a component sent.
#[derive(Clone, Debug, PartialEq)]
pub struct Sent {
    /// The instance.
    pub path: String,
    /// Its component.
    pub comp: CompId,
    /// The event with its values, as it is written: `change(2)`.
    pub event: String,
    /// Somebody has a handler for it.
    pub is_heard: bool,
}

/// A state with another value.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// The instance.
    pub path: String,
    /// Its component.
    pub comp: CompId,
    /// The state.
    pub cell: Symbol,
    /// Its type.
    pub ty: TyId,
    /// Its value before and its value now.
    pub values: (Value, Value),
    /// The value before, as it would be written in the program.
    pub from: String,
    /// Its value now.
    pub to: String,
    /// The code that has written it, in order and each place once. Empty for what the library changes.
    pub by: Vec<Writer>,
}

/// Code that changes a state.
#[derive(Clone, Debug, PartialEq)]
pub struct Writer {
    /// The function.
    pub function: String,
    /// The place in it.
    pub span: Span,
}

/// A piece of code in a view that ran again.
#[derive(Clone, Debug, PartialEq)]
pub struct Ran {
    /// The instance that it belongs to, and the items that it is about.
    pub path: String,
    /// The view, like `Text` or `if`.
    pub view: String,
    /// What it computes for the view, like `text` or `condition`.
    pub part: String,
    /// Where it is.
    pub span: Span,
    /// What has changed among what it reads.
    pub because: Vec<String>,
}

/// An attribute of a view on the screen that has another value now.
#[derive(Clone, Debug, PartialEq)]
pub struct Updated {
    /// The window.
    pub window: u32,
    /// The view.
    pub node: NodeId,
    /// Which one that is in the source.
    pub path: String,
    /// The attributes.
    pub props: Vec<&'static str>,
    /// What they are now, for people.
    pub value: String,
}

/// Notes for one turn, before it is over.
#[derive(Default)]
struct Notes {
    events: Vec<Seen>,
    sent: Vec<Sent>,
    ran: Vec<Ran>,
    updated: Vec<Updated>,
    made: Vec<String>,
    removed: Vec<String>,
}

/// A cell that was written, and by whom.
type Written = (Rc<Scope>, u16, Option<Writer>);

/// Changes of cells since the last turn.
#[derive(Default)]
pub(crate) struct Log {
    is_on: Cell<bool>,
    written: RefCell<Vec<Written>>,
    /// Whose write comes next: the place of the instruction.
    writer: RefCell<Option<Writer>>,
}

/// Collects turns.
#[derive(Default)]
pub(crate) struct Recorder {
    notes: RefCell<Notes>,
    turns: Vec<Turn>,
    /// The values of states as they were after the last turn.
    known: HashMap<(*const Scope, u16), (Weak<Scope>, Value)>,
    /// The last value of each slot of the views: the window, the view, the style layer and the slot.
    slots: RefCell<HashMap<(u32, NodeId, u8, u8), Value>>,
    /// What the pieces of code in the views of a component are for.
    parts: RefCell<HashMap<CompId, Rc<Vec<Vec<PartOf>>>>>,
}

/// What a piece of code is for.
#[derive(Clone, Default)]
struct PartOf {
    view: String,
    part: String,
    span: Span,
}

impl Log {
    #[inline]
    pub(crate) fn is_on(&self) -> bool {
        self.is_on.get()
    }

    /// An instruction is about to write a cell.
    #[cold]
    #[inline(never)]
    pub(crate) fn writer(&self, chunk: &Chunk, pc: Pc) {
        *self.writer.borrow_mut() = Some(Writer {
            function: chunk.name.clone(),
            span: chunk.spans[pc as usize],
        });
    }

    #[cold]
    #[inline(never)]
    pub(super) fn written(&self, block: &Rc<Scope>, index: u16) {
        let writer = self.writer.take();
        self.written
            .borrow_mut()
            .push((block.clone(), index, writer));
    }
}

impl Runtime {
    /// From now on, every turn is noted. Take them with [`take_turns`](Self::take_turns).
    pub fn trace(&mut self) {
        if self.recorder.is_some() {
            return;
        }
        self.want_names();
        self.now.log().is_on.set(true);
        let mut recorder = Recorder::default();
        for top in self.tops() {
            learn(&top, &mut recorder);
        }
        self.recorder = Some(Box::new(recorder));
    }

    /// Notes nothing any more, and forgets what nobody has taken.
    pub fn stop_tracing(&mut self) {
        self.recorder = None;
        let log = self.now.log();
        log.is_on.set(false);
        log.written.take();
        log.writer.take();
    }

    /// What has happened since the last call.
    pub fn take_turns(&mut self) -> Vec<Turn> {
        self.recorder
            .as_mut()
            .map(|recorder| std::mem::take(&mut recorder.turns))
            .unwrap_or_default()
    }

    /// Whether turns are noted.
    pub(crate) fn is_recorded(&self) -> bool {
        self.recorder.is_some()
    }

    /// Puts turns of a runtime that this one goes on from before its own.
    pub(crate) fn add_turns(&mut self, turns: Vec<Turn>) {
        if let Some(recorder) = &mut self.recorder {
            recorder.turns.splice(..0, turns);
        }
    }

    /// Notes that a turn is over.
    #[cold]
    #[inline(never)]
    pub(super) fn trace_turn(&mut self, cause: &str) {
        let took = self.watch.took();
        let written = self.now.log().written.take();
        let Some(mut recorder) = self.recorder.take() else {
            return;
        };
        let notes = recorder.notes.take();
        if !notes.removed.is_empty() {
            let slots = recorder.slots.get_mut();
            slots.retain(|(window, node, ..), _| self.view_of(*window, *node).is_some());
        }
        let mut changes: Vec<(Rc<Scope>, u16, Vec<Writer>)> = Vec::new();
        for (scope, index, writer) in written {
            let known = changes
                .iter_mut()
                .find(|(other, at, _)| Rc::ptr_eq(other, &scope) && *at == index);
            let by = match known {
                Some((_, _, by)) => by,
                None => {
                    changes.push((scope, index, Vec::new()));
                    &mut changes.last_mut().expect("it was added").2
                }
            };
            by.extend(writer.filter(|writer| !by.contains(writer)));
        }
        let changes = changes
            .into_iter()
            .filter_map(|(scope, index, by)| self.change(&mut recorder, &scope, index, by))
            .collect();
        let turn = Turn {
            cause: cause.to_owned(),
            events: notes.events,
            sent: notes.sent,
            changes,
            ran: notes.ran,
            updated: notes.updated,
            made: outermost(notes.made),
            removed: outermost(notes.removed),
            stopped: self.stopped.clone(),
            at: self.time,
            took,
        };
        recorder.turns.push(turn);
        self.recorder = Some(recorder);
    }

    fn change(
        &self,
        recorder: &mut Recorder,
        scope: &Rc<Scope>,
        index: u16,
        by: Vec<Writer>,
    ) -> Option<Change> {
        let cell = state_at(&self.program, scope, index)?;
        let new = scope.cells[index as usize].value.borrow().clone();
        let known = (Rc::downgrade(scope), new.clone());
        let old = recorder.known.insert((Rc::as_ptr(scope), index), known);
        let old = old.map(|(_, value)| value).unwrap_or_default();
        if identical(&old, &new) {
            return None;
        }
        self.has_been(scope.plan.comp, cell, &old);
        self.has_been(scope.plan.comp, cell, &new);
        let (old, new) = (self.told(scope, cell, &old), self.told(scope, cell, &new));
        let cell = &self.program.comps[scope.plan.comp].cells[cell];
        let show = |value: &Value| crate::value::show(&self.program, cell.ty, value);
        Some(Change {
            path: self.path_of(scope),
            comp: scope.plan.comp,
            cell: cell.name,
            ty: cell.ty,
            from: show(&old),
            to: show(&new),
            values: (old, new),
            by,
        })
    }

    #[inline]
    pub(super) fn is_traced(&self) -> bool {
        self.recorder.is_some()
    }

    fn note(&self, f: impl FnOnce(&mut Notes)) {
        if let Some(recorder) = &self.recorder {
            f(&mut recorder.notes.borrow_mut());
        }
    }

    #[cold]
    pub(super) fn trace_event(&self, view: &NodeView, event: &'static str, data: &EventData) {
        let window = view.scope.inst().window;
        let path = self.node_path(view).unwrap_or_default();
        let is_typed = matches!(
            data,
            EventData::Text(_) | EventData::Edited { .. } | EventData::Range(_) | EventData::Key(_)
        );
        // Views around the field hear its keys too.
        let focused = match data {
            EventData::Key(_) => self.windows[window as usize].scene.focused(),
            _ => None,
        };
        let mut heard = [Some(view.id), focused].into_iter().flatten();
        let data = match is_typed && heard.any(|node| self.is_secret(window, node)) {
            true => super::HIDDEN.to_owned(),
            false => describe(data),
        };
        let name = crate::testing::name_of(&self.windows[window as usize].scene, view.id);
        self.note(|notes| {
            notes.events.push(Seen {
                window,
                node: view.id,
                path,
                view: name,
                event,
                data,
            });
        });
    }

    #[cold]
    pub(super) fn trace_sent(&self, instance: &Rc<Scope>, event: u32, args: &[Value]) {
        let event = &self.program.comps[instance.plan.comp].events[event as usize];
        let mut text = event.name.to_string();
        if !args.is_empty() {
            let shown = event.params.iter().zip(args);
            let shown: Vec<_> = shown
                .map(|((_, ty), value)| {
                    let told = self.told_by(instance, *ty, value);
                    crate::value::show(&self.program, *ty, &told)
                })
                .collect();
            let _ = write!(text, "({})", shown.join(", "));
        }
        let inst = instance.inst();
        let is_heard = !inst.handlers.is_empty() || inst.heard.is_some();
        let path = self.path_of(instance);
        let comp = instance.plan.comp;
        self.note(|notes| {
            notes.sent.push(Sent {
                path,
                comp,
                event: text,
                is_heard,
            });
        });
    }

    /// A new instance has its first values.
    #[cold]
    pub(super) fn trace_made(&mut self, instance: &Rc<Scope>) {
        let path = self.path_of(instance);
        if let Some(recorder) = &mut self.recorder {
            learn_one(instance, recorder);
            recorder.notes.borrow_mut().made.push(path);
        }
    }

    /// An instance is about to be removed.
    #[cold]
    pub(super) fn trace_removed(&mut self, instance: &Rc<Scope>) {
        let path = self.path_of(instance);
        if let Some(recorder) = &mut self.recorder {
            for index in 0..instance.cells.len() as u16 {
                recorder.known.remove(&(Rc::as_ptr(instance), index));
            }
            recorder.notes.borrow_mut().removed.push(path);
        }
    }

    /// A piece of code in a view has run. `seen` is when it ran before.
    #[cold]
    pub(super) fn trace_run(&self, scope: &Rc<Scope>, at: u16, seen: u64) {
        if seen == 0 {
            return;
        }
        let what = self.part_at(scope, at);
        let because = self.causes(scope, at, seen);
        let path = self.home_of(scope);
        self.note(|notes| {
            notes.ran.push(Ran {
                path,
                view: what.view,
                part: what.part,
                span: what.span,
                because,
            });
        });
    }

    /// A view gets the value of a slot of one of its style layers.
    #[cold]
    pub(super) fn trace_slot(&self, window: u32, node: NodeId, layer: u8, slot: u8, value: &Value) {
        if let Some(recorder) = &self.recorder {
            let mut slots = recorder.slots.borrow_mut();
            let before = slots.insert((window, node, layer, slot), value.clone());
            if before.is_some_and(|before| identical(&before, value)) {
                return;
            }
        }
        let Some(view) = self
            .view_of(window, node)
            .filter(|view| !view.is_fresh.get())
        else {
            return;
        };
        let props = if layer == 0 {
            view.plan
                .as_ref()
                .map(|plan| self.props_of(&plan.layer, slot))
        } else {
            view.root
                .iter()
                .flat_map(|root| root.chain())
                .find(|root| root.layer.get() == layer)
                .and_then(|root| Some(self.props_of(root.outer()?, slot)))
        };
        let path = self.node_path(&view).unwrap_or_default();
        self.note(|notes| {
            notes.updated.push(Updated {
                window,
                node,
                path,
                props: props.unwrap_or_default(),
                value: format!("{value:?}"),
            });
        });
    }

    /// The attributes that have the value of a slot.
    fn props_of(&self, layer: &LayerPlan, slot: u8) -> Vec<&'static str> {
        use mosaic_ir::style::StyleValue;
        let styles = self.facts.styles.borrow();
        let style = &styles.list()[layer.style];
        let rules = style.rules.iter().flat_map(|rule| &rule.values);
        let mut props = Vec::new();
        for (prop, value) in style.base.iter().chain(rules) {
            let name = prop.name();
            if matches!(value, StyleValue::Slot(at) if *at == slot) && !props.contains(&name) {
                props.push(name);
            }
        }
        props
    }

    fn part_at(&self, scope: &Rc<Scope>, at: u16) -> PartOf {
        let Some(recorder) = &self.recorder else {
            return PartOf::default();
        };
        let plan = &scope.plan;
        let known = recorder.parts.borrow().get(&plan.comp).cloned();
        let parts = known.unwrap_or_else(|| {
            let parts = Rc::new(self.parts_of(plan));
            recorder.parts.borrow_mut().insert(plan.comp, parts.clone());
            parts
        });
        parts
            .get(scope.block.index())
            .and_then(|parts| parts.get(at as usize))
            .cloned()
            .unwrap_or_default()
    }

    fn parts_of(&self, plan: &CompPlan) -> Vec<Vec<PartOf>> {
        let span = self.program.comps[plan.comp].span;
        let blocks = plan.blocks.iter();
        blocks
            .map(|block| {
                let mut parts = Parts {
                    runtime: self,
                    found: vec![PartOf::default(); block.reactions.len()],
                    span,
                };
                let cells = &self.program.comps[plan.comp].cells;
                for kept in &block.kept {
                    parts.part("let", cells[kept.cell].name.as_str(), &kept.value);
                }
                block.views.iter().for_each(|view| parts.view(view));
                parts.found
            })
            .collect()
    }

    /// What has changed since `seen` among what a piece of code reads. Computed values are named only if nothing behind them is known.
    fn causes(&self, scope: &Rc<Scope>, at: u16, seen: u64) -> Vec<String> {
        let plan = &scope.plan;
        let Some(reaction) = plan.blocks[scope.block].reactions.get(at as usize) else {
            return Vec::new();
        };
        let comp = &self.program.comps[plan.comp];
        let (mut found, mut computed) = (Vec::new(), Vec::new());
        for id in reaction.cells.iter().map(|id| CellId(id as u32)) {
            let cell = &comp.cells[id];
            match &cell.kind {
                CellKind::Service(service, index) => {
                    if self.cell_since(scope, id, seen) {
                        let service = &self.program.services[*service];
                        let cell = service.cells[*index as usize].0;
                        found.push(format!("{}.{cell}", service.name));
                    }
                }
                CellKind::Context(_)
                | CellKind::Environment(_)
                | CellKind::SelfWidth
                | CellKind::SelfHeight
                | CellKind::SelfIs(_) => {
                    if self.cell_since(scope, id, seen) {
                        found.push(cell.name.to_string());
                    }
                }
                kind => {
                    let place = self.facts.places[plan.comp][id];
                    let home = scope.at_block(place.block.unwrap_or(BlockId(0)));
                    let slot = home.cells.get(place.index as usize);
                    if slot.is_some_and(|slot| slot.changed.get() > seen) {
                        match kind {
                            CellKind::Computed(_) | CellKind::Let(_) => &mut computed,
                            _ => &mut found,
                        }
                        .push(cell.name.to_string());
                    }
                }
            }
        }
        for dep in &reaction.deps {
            match dep {
                Dep::Service(service) if self.any_since(scope, &[*dep], seen) => {
                    found.push(self.program.services[*service].name.to_string());
                }
                Dep::Theme if self.any_since(scope, &[*dep], seen) => {
                    found.push("theme".to_owned())
                }
                Dep::Size if self.any_since(scope, &[*dep], seen) => found.push("size".to_owned()),
                Dep::State if self.any_since(scope, &[*dep], seen) => {
                    found.push("interaction".to_owned());
                }
                _ => {}
            }
        }
        if found.is_empty() { computed } else { found }
    }
}

/// Finds out what the pieces of code of a block are for.
struct Parts<'a> {
    runtime: &'a Runtime,
    found: Vec<PartOf>,
    /// Of the view around them, for code that doesn't know its place.
    span: Span,
}

impl Parts<'_> {
    fn part(&mut self, view: &str, name: &str, part: &Part) {
        let span = match &part.code {
            Quick::Chunk(chunk) | Quick::Text { chunk, .. } => {
                whole(&chunk.spans).unwrap_or(self.span)
            }
            _ => self.span,
        };
        self.set(view, name, part.at, span);
    }

    fn set(&mut self, view: &str, part: &str, at: u16, span: Span) {
        if let Some(place) = self.found.get_mut(at as usize) {
            *place = PartOf {
                view: view.to_owned(),
                part: part.to_owned(),
                span,
            };
        }
    }

    fn view(&mut self, view: &ViewPlan) {
        match view {
            ViewPlan::Node(node) => {
                let around = std::mem::replace(&mut self.span, node.span);
                let name = node.kind.name();
                self.layer(name, &node.layer);
                node.inner.iter().for_each(|usage| self.usage(usage));
                node.children.iter().for_each(|child| self.view(child));
                self.span = around;
            }
            ViewPlan::Comp(usage) => self.usage(usage),
            ViewPlan::If(plan) => self.part("if", "condition", &plan.cond),
            ViewPlan::Match(plan) => {
                self.part("match", "value", &plan.value);
                for guard in &plan.guards {
                    self.part("match", "condition", guard);
                }
            }
            ViewPlan::For(plan) => {
                let around = std::mem::replace(&mut self.span, plan.span);
                self.part("for", "items", &plan.items);
                if let Some(key) = &plan.key {
                    self.part("for", "key", key);
                }
                self.span = around;
            }
            ViewPlan::Slot(plan) => self.part("a view", "content", &plan.value),
            ViewPlan::Context { context, value, .. } => {
                let name = self.runtime.program.contexts[*context].name;
                self.part("provide", name.as_str(), value);
            }
            ViewPlan::Service { service, plan, .. } => {
                let name = self.runtime.program.services[*service].name;
                let props = &self.runtime.program.comps[plan.comp].cells;
                for (cell, part) in &plan.props {
                    let part_name = format!("{name}.{}", props[*cell].name);
                    self.part("provide", &part_name, part);
                }
            }
        }
    }

    fn usage(&mut self, usage: &UsePlan) {
        let around = std::mem::replace(&mut self.span, usage.span);
        let comp = &self.runtime.program.comps[usage.comp];
        for (cell, part) in &usage.props {
            self.part(comp.name.as_str(), comp.cells[*cell].name.as_str(), part);
        }
        if let Some(outer) = &usage.outer {
            self.layer(comp.name.as_str(), outer);
        }
        self.span = around;
    }

    fn layer(&mut self, view: &str, layer: &LayerPlan) {
        for slot in &layer.slots {
            let mut props = self.runtime.props_of(layer, slot.index).join(", ");
            if props.is_empty() {
                props = "a condition".to_owned();
            }
            match &slot.source {
                SlotValue::Code(part) => self.part(view, &props, part),
                SlotValue::Width(_, at) => {
                    self.set(view, "a condition on the width", *at, self.span)
                }
            }
        }
        if let Some(theme) = &layer.theme {
            self.part(view, "theme", theme);
        }
        if let Some((carry, _)) = &layer.carry {
            self.part(view, "carry", carry);
        }
        layer.gestures.iter().for_each(|usage| self.usage(usage));
    }
}

/// From the first to the last place of the first file.
fn whole(spans: &[Span]) -> Option<Span> {
    let first = *spans.iter().find(|span| span.end > span.start)?;
    let same = spans
        .iter()
        .filter(|span| span.file == first.file && span.end > span.start);
    Some(same.fold(first, |all, span| Span {
        start: all.start.min(span.start),
        end: all.end.max(span.end),
        ..all
    }))
}

/// Paths that aren't inside of others of the list.
fn outermost(paths: Vec<String>) -> Vec<String> {
    let is_inside = |path: &String| {
        paths.iter().any(|other| {
            path.strip_prefix(other.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
        })
    };
    let outer: Vec<bool> = paths.iter().map(|path| !is_inside(path)).collect();
    paths
        .into_iter()
        .zip(outer)
        .filter_map(|(path, is_outer)| is_outer.then_some(path))
        .collect()
}

/// The state at a place, if it is one that people want to hear about.
fn state_at(program: &mosaic_ir::Program, scope: &Scope, index: u16) -> Option<CellId> {
    scope.inst.as_ref()?;
    let id = *scope.plan.cells.get(scope.block)?.get(index as usize)?;
    let comp = &program.comps[scope.plan.comp];
    let is_phase = matches!(comp.kind, CompKind::Gesture { phase, .. } if phase == id);
    let is_state = matches!(
        comp.cells[id].kind,
        CellKind::State(_) | CellKind::Async { .. }
    );
    (is_state && !is_phase).then_some(id)
}

/// Remembers the values of all states that are there.
fn learn(scope: &Rc<Scope>, recorder: &mut Recorder) {
    learn_one(scope, recorder);
    for inner in scopes_in(scope) {
        learn(&inner, recorder);
    }
}

fn learn_one(scope: &Rc<Scope>, recorder: &mut Recorder) {
    if scope.inst.is_none() {
        return;
    }
    let loads = scope.plan.loads.iter().map(|load| load.cell);
    for index in scope
        .plan
        .states
        .iter()
        .map(|(index, _)| *index)
        .chain(loads)
    {
        let value = scope.cells[index as usize].value.borrow().clone();
        recorder
            .known
            .insert((Rc::as_ptr(scope), index), (Rc::downgrade(scope), value));
    }
}

/// What came with an event, for people.
fn in_space([x, y, z]: [f32; 3]) -> String {
    format!("{x}, {y}, {z}")
}

fn describe(data: &EventData) -> String {
    match data {
        EventData::None | EventData::Pointer(_) => String::new(),
        EventData::Hover(inside) => inside.to_string(),
        EventData::Drag(drag) => {
            format!("{:?} by {}, {}", drag.phase, drag.offset.x, drag.offset.y)
        }
        EventData::Wheel { delta, .. } => format!("by {}, {}", delta.x, delta.y),
        EventData::Key(key) if key.text.is_empty() => format!("{:?}", key.named),
        EventData::Key(key) => format!("{:?}", key.text),
        EventData::Size(size) => format!("{} x {}", size.width, size.height),
        EventData::Pull { distance, let_go } => {
            let end = if *let_go { " and let go" } else { "" };
            format!("by {distance}{end}")
        }
        EventData::Scroll { offset, .. } => format!("to {}, {}", offset.x, offset.y),
        EventData::Drop(items) => format!("{} items", items.len()),
        EventData::Carried(_) => "what a view carries".to_owned(),
        EventData::Text(text) | EventData::Edited { text, .. } => format!("{text:?}"),
        EventData::Range(range) => format!("{} to {}", range.start, range.end),
        EventData::Hit(hit) => format!("at {}", in_space(hit.at)),
        EventData::SpaceDrag(drag) => {
            let offset = drag.pointer.offset;
            format!("{:?} by {}, {}", drag.pointer.phase, offset.x, offset.y)
        }
        EventData::Zoom(times) => format!("{times} times"),
        EventData::Seen(seen) => format!("{} x {}", seen.size.width, seen.size.height),
    }
}

#[cfg(test)]
mod tests {
    use super::outermost;

    #[test]
    fn names_only_the_outermost() {
        let paths = ["A/B", "A/B/C", "A/Bc", "A/D/E", "A/B/F/G"].map(String::from);
        assert_eq!(outermost(paths.to_vec()), ["A/B", "A/Bc", "A/D/E"]);
    }
}
