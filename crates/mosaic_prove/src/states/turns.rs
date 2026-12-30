//! Everything that can happen to a component: its turns, each as what it does to any state.
//!
//! A turn starts with a cause, such as a click or the answer of a service, and ends when nothing is due any more (chapter 14 of the language
//! specification). All turns are about the same unknown state before them, which is what the cells of the machine say when no code has run.

use std::rc::Rc;

use mosaic_abi::{EventId, NodeKind, PropId};
use mosaic_base::Span;
use mosaic_ir::{CellKind, Code, CompKind, FuncId, HandlerEvent, TyId};
use mosaic_solver::Formula;

use super::follow::{
    Code as Any, Done, Follow, Given, Log, PointId, RootCode, can_matter, cells_of, is_quiet,
};
use crate::boxes::NodeId;
use crate::exec::{Issue, IssueKind, Machine, Moment, Updated, Waits};
use crate::math::is_false;
use crate::prove::Case;
use crate::scope::Scope;
use crate::value::Value;

/// Why a turn happens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Cause {
    /// The component is made.
    Start,
    /// Its first `mount`, with everything that appears together with it.
    Mount,
    /// Something inside appears.
    Appear,
    /// An event of a view.
    Event(NodeId, EventId),
    /// What a task waits for is there.
    GoOn(PointId),
    /// An answer that no task waits for by itself.
    Answer,
    /// Properties, contexts, services, the window or anything else outside changes.
    Outside,
}

/// What can happen, and what it does.
#[derive(Debug)]
pub(super) struct Turn {
    pub cause: Cause,
    pub span: Span,
    /// A person, a service or the first frame can bring it about in every state in which it is possible.
    pub is_free: bool,
    /// The states in which it is possible.
    pub when: Formula,
    /// If it is possible, a person can surely do it when this holds.
    pub usable: Formula,
    /// What holds in every such turn.
    pub given: Formula,
    /// What it does, in order.
    pub acts: Vec<Done>,
    /// The cells afterwards.
    pub after: Moment,
    /// The program stops.
    pub stops: Formula,
    /// It does something that the model doesn't follow.
    pub outside: Vec<Issue>,
    /// What the event carries.
    pub inputs: Vec<Given>,
    /// It brings a value from the background, and when this holds, that is out of date, so the next run begins. The value of that one is up
    /// to date if nothing changes meanwhile.
    pub late: Option<Formula>,
    /// What comes from outside has other values afterwards than before.
    pub changes_outside: Formula,
}

/// A component with all of its turns.
pub(super) struct Turns<'p> {
    pub case: Case<'p>,
    pub follow: Rc<Follow>,
    pub all: Vec<Turn>,
    /// There is a [`Cause::Mount`].
    pub has_mount: bool,
    /// Code that decides what can happen isn't followed.
    pub outside: Vec<Issue>,
    pub givens: Vec<Code>,
    /// What brings about the turn that is made now.
    pub cause: Cause,
    /// Holds in the turn that is made now.
    pub given: Formula,
    pub changes_outside: Formula,
}

impl<'p> Turns<'p> {
    /// Makes all turns of a component.
    pub fn new(mut case: Case<'p>, givens: &[Code]) -> Self {
        let follow = Rc::new(Follow::default());
        follow.0.borrow_mut().cells = cells_of(&case.machine);
        case.machine.effects = follow.clone();
        case.machine.follows = true;
        let mut turns = Self {
            outside: case.machine.scene.hidden.clone(),
            case,
            follow,
            all: Vec::new(),
            has_mount: false,
            givens: givens.to_vec(),
            cause: Cause::Start,
            given: Formula::TRUE,
            changes_outside: Formula::FALSE,
        };
        turns.start();
        turns.mount();
        turns.events();
        turns.outside();
        turns.go_on();
        turns
    }

    pub fn m(&mut self) -> &mut Machine<'p> {
        &mut self.case.machine
    }

    pub fn log(&self) -> std::cell::Ref<'_, Log> {
        self.follow.0.borrow()
    }

    /// Makes a turn from its first code. Afterwards everything runs that is due.
    fn turn(&mut self, cause: Cause, span: Span, when: Formula, f: impl FnOnce(&mut Self)) {
        let number = self.all.len();
        {
            let mut log = self.follow.0.borrow_mut();
            log.prefix = format!("~{number}");
            log.acts.clear();
            log.others.clear();
            log.reloads.clear();
            log.inputs.clear();
        }
        self.cause = cause;
        self.given = Formula::TRUE;
        self.changes_outside = Formula::FALSE;
        let m = self.m();
        m.reset_steps();
        m.forget_written();
        m.path = Formula::TRUE;
        m.issues.clear();
        m.never.clear();
        m.updated = Updated::Before;
        m.g.cx.at = span;
        if cause == Cause::Start {
            // Its cells have to be set before anything can be due.
            f(self);
        } else {
            let mut due = self.due();
            // They were evaluated before, and the program didn't stop.
            let issues = std::mem::take(&mut self.m().issues);
            let (stops, outside): (Vec<_>, Vec<_>) = issues
                .into_iter()
                .partition(|issue| matches!(issue.kind, IssueKind::Stop(_)));
            let stops = Formula::or(stops.into_iter().map(|issue| issue.when));
            self.given = self.m().doesnt_stop(&stops, &outside);
            f(self);
            self.settle(&mut due);
        }
        let m = self.m();
        m.updated = Updated::Now;
        let never = Formula::or(std::mem::take(&mut m.never));
        self.given = self.given.clone() & !never;
        let m = self.m();
        let after = m.moment();
        let mut issues = std::mem::take(&mut m.issues);
        // Nobody follows when a work arrives that no code waits for.
        let forgotten = std::mem::take(&mut m.wrong_works).into_iter();
        issues.extend(forgotten.map(|issue| Issue {
            kind: IssueKind::Outside("work in the background that may stop the program".into()),
            ..issue
        }));
        m.forget_written();
        let (stops, outside): (Vec<_>, Vec<_>) = issues
            .into_iter()
            .partition(|issue| matches!(issue.kind, IssueKind::Stop(_)));
        let is_free = match cause {
            Cause::Start | Cause::Mount => true,
            Cause::Event(_, event) => {
                matches!(
                    event,
                    EventId::Click | EventId::Change | EventId::SelectionChange | EventId::Submit
                )
            }
            Cause::GoOn(point) => {
                let log = self.log();
                let point = &log.points[point];
                let comes = point.waits != Waits::Tasks && point.endless.is_none();
                !log.roots[point.root].is_inside && comes
            }
            Cause::Appear | Cause::Answer | Cause::Outside => false,
        };
        let (acts, inputs, late) = {
            let mut log = self.follow.0.borrow_mut();
            (
                std::mem::take(&mut log.acts),
                std::mem::take(&mut log.inputs),
                log.late.take(),
            )
        };
        self.all.push(Turn {
            cause,
            span,
            is_free,
            when,
            usable: Formula::TRUE,
            given: std::mem::replace(&mut self.given, Formula::TRUE),
            acts,
            after,
            stops: Formula::or(stops.into_iter().map(|issue| issue.when)),
            outside,
            inputs,
            late,
            changes_outside: std::mem::replace(&mut self.changes_outside, Formula::FALSE),
        });
    }

    /// The first turn: cells get their first values, and loads start.
    fn start(&mut self) {
        let span = self.component().span;
        self.turn(Cause::Start, span, Formula::TRUE, |t| {
            let scope = t.case.scope.clone();
            let comp = t.component();
            // They are loading before the first of them is started.
            let (loads, others): (Vec<_>, Vec<_>) = comp
                .cells
                .iter_enumerated()
                .partition(|(_, cell)| matches!(cell.kind, CellKind::Async { .. }));
            for (id, cell) in loads.into_iter().chain(others) {
                let value = match &cell.kind {
                    CellKind::State(code) => {
                        if code.needs_size {
                            let what =
                                "a `state` whose first value needs the size of the component";
                            t.outside_if(Formula::TRUE, what);
                        }
                        t.m().code(code, Some(&scope))
                    }
                    CellKind::Async { .. } => Value::case(0, Vec::new()),
                    CellKind::LastValue(_) => Value::none(),
                    _ => continue,
                };
                t.m().set_cell(&scope, id, value);
            }
            t.first();
        });
    }

    pub fn component(&self) -> &'p mosaic_ir::Component {
        &self.case.machine.program.comps[self.case.scope.instance().comp]
    }

    /// Runs code of the program as a task.
    pub fn run(&mut self, code: RootCode, scope: Option<&Scope>, args: Vec<Value>) {
        let follow = self.follow.clone();
        let root = follow.root_of(self.case.machine.program, code, scope);
        follow.run(&mut self.case.machine, root, &[], args);
    }

    /// Runs a function that takes what an event carries.
    fn handle(&mut self, func: FuncId, scope: Option<&Scope>, inputs: &mut Vec<Given>) {
        let func_ = &self.case.machine.program.funcs[func];
        let captures = func_.captures as usize;
        let params = func_.locals.iter().skip(captures);
        let types: Vec<TyId> = params.take(func_.params as usize).map(|l| l.ty).collect();
        let mut args = Vec::new();
        for (index, ty) in types.into_iter().enumerate() {
            if inputs.len() <= index {
                let path = self.follow.name("event");
                inputs.push(Given { path, ty });
            }
            // The same event for everybody who listens.
            let path = inputs[index].path.clone();
            args.push(self.m().outside_value(&path, ty));
        }
        self.run(RootCode::Func(func), scope, args);
    }

    /// What a field tells is selected in it begins at a place in the text, and doesn't end before that.
    fn in_order(&mut self, inputs: &[Given]) {
        for given in inputs {
            let m = self.m();
            let range = m.outside_value(&given.path, given.ty);
            if let Value::Parts(parts) = m.settle(&range)
                && let [Value::Num(start), Value::Num(end), ..] = &parts[..]
            {
                self.given = self.given.clone() & start.ge(0) & start.le(end.clone());
            }
        }
    }

    /// Something that may or may not happen.
    pub fn perhaps(&mut self, what: &str) -> Formula {
        let cx = &mut self.m().g.cx;
        let why = cx.note(what);
        cx.loose_truth(why)
    }

    pub fn only_if(&mut self, when: &Formula, f: impl FnOnce(&mut Self)) {
        // The machine is a part of what the code needs.
        let m = self.m();
        let path = m.path.clone();
        let now = path.clone() & when;
        if is_false(&now) {
            return;
        }
        let before = m.moment();
        m.path = now.clone();
        f(self);
        let m = self.m();
        m.path = path;
        m.join_moments(&now, &before);
    }

    /// The first `mount`, and later ones.
    fn mount(&mut self) {
        let span = self.component().span;
        for cause in [Cause::Mount, Cause::Appear] {
            let mut has_any = false;
            self.turn(cause, span, Formula::TRUE, |t| has_any = t.appear(cause));
            if !has_any {
                self.all.pop();
            } else if cause == Cause::Mount {
                self.has_mount = true;
            }
        }
    }

    /// Runs what runs when views appear. Whether there is anything.
    fn appear(&mut self, cause: Cause) -> bool {
        let mut has_any = false;
        let m = &self.case.machine;
        let program = m.program;
        // Instances come before what is inside of them.
        let mut order = Vec::new();
        for (index, shown) in m.scene.instances.iter().enumerate() {
            order.push((shown.nodes_before, 0, index));
        }
        for (index, seen) in m.scene.nodes.iter().enumerate() {
            if seen.handlers.iter().any(|h| h.0 == EventId::Appear) {
                order.push((index, 1, index));
            }
        }
        order.sort();
        for (_, is_node, index) in order {
            let m = &self.case.machine;
            let (there, name, funcs) = if is_node == 1 {
                let there = m.g.there(NodeId(index as u32));
                let seen = &m.scene.nodes[index];
                let own = seen.handlers.iter().filter(|h| h.0 == EventId::Appear);
                let own: Vec<_> = own.map(|(_, f, scope)| (*f, scope.clone())).collect();
                (there, seen.path.clone(), own)
            } else {
                let shown = &m.scene.instances[index];
                let instance = shown.scope.instance();
                let is_inside = !instance.path.is_empty();
                if cause == Cause::Appear && !is_inside {
                    continue;
                }
                let mounts = program.comps[instance.comp].mounts.iter();
                let mounts = mounts.filter(|f| !is_inside || !is_quiet(program, Any::Func(**f)));
                let scope = Some(shown.scope.clone());
                let mounts = mounts.map(|f| (*f, scope.clone())).collect();
                (shown.there.clone(), instance.path.clone(), mounts)
            };
            for (func, scope) in funcs {
                has_any = true;
                let mut when = there.clone();
                if cause == Cause::Appear {
                    when = when & self.perhaps("whether something appears");
                }
                if name.contains('[') {
                    let what = "what happens when several items of a list appear at once";
                    self.outside_if(when.clone(), what);
                }
                self.only_if(&when, |t| {
                    t.run(RootCode::Func(func), scope.as_ref(), Vec::new());
                });
            }
        }
        has_any
    }

    pub fn outside_if(&mut self, when: Formula, what: &str) {
        let m = self.m();
        let when = m.path.clone() & when;
        m.outside_if(when, what);
    }

    /// One turn for every event that a view listens to.
    fn events(&mut self) {
        let program = self.case.machine.program;
        for index in 0..self.case.machine.scene.nodes.len() {
            let seen = &self.case.machine.scene.nodes[index];
            let mut events: Vec<(EventId, Span)> = Vec::new();
            let mut add = |event: EventId, func: FuncId| {
                if !events.iter().any(|(known, _)| *known == event) {
                    events.push((event, program.funcs[func].span));
                }
            };
            for (event, func, _) in &seen.handlers {
                add(*event, *func);
            }
            let gestures = seen.gestures.clone();
            for gesture in &gestures {
                for handler in phases_of(program, gesture).iter().flatten() {
                    if let HandlerEvent::Scene(event) = handler.event {
                        add(event, handler.func);
                    }
                }
            }
            for (event, span) in events {
                // The last one asks something, and nobody hears of it.
                if !matches!(
                    event,
                    EventId::Appear | EventId::Disappear | EventId::HasShortcut
                ) {
                    self.event(NodeId(index as u32), event, span, &gestures);
                }
            }
        }
    }

    fn event(&mut self, node: NodeId, event: EventId, span: Span, gestures: &[Scope]) {
        let program = self.case.machine.program;
        let when = self.can_get(node, event);
        if is_false(&when) {
            return;
        }
        let mut inputs = Vec::new();
        self.turn(Cause::Event(node, event), span, when, |t| {
            // Gestures see it first.
            for gesture in gestures {
                for handler in phases_of(program, gesture).iter().flatten() {
                    if handler.event == HandlerEvent::Scene(event) {
                        let is_now = t.perhaps("in which phase a gesture is");
                        t.only_if(&is_now, |t| {
                            t.handle(handler.func, Some(gesture), &mut inputs);
                        });
                    }
                }
            }
            let own = t.case.machine.scene.nodes[node.0 as usize].handlers.clone();
            for (_, func, scope) in own.iter().filter(|h| h.0 == event) {
                // Typing in a field with a selection is one turn with both.
                if event == EventId::Change {
                    let mut ranges = Vec::new();
                    for (_, func, scope) in own.iter().filter(|h| h.0 == EventId::SelectionChange) {
                        t.handle(*func, scope.as_ref(), &mut ranges);
                        t.in_order(&ranges);
                    }
                }
                t.handle(*func, scope.as_ref(), &mut inputs);
            }
            if event == EventId::SelectionChange {
                t.in_order(&inputs);
            }
        });
        if event == EventId::Shortcut && self.did_nothing() {
            // A component that can have a command, and has none here.
            self.all.pop();
            return;
        }
        let usable = self.usable(node);
        let turn = self.all.last_mut().expect("just made");
        turn.inputs = inputs;
        turn.usable = usable;
    }

    /// Whether the last turn changes nothing and asks for nothing.
    fn did_nothing(&self) -> bool {
        let program = self.case.machine.program;
        self.all.last().is_some_and(|turn| {
            turn.acts.is_empty()
                && turn.outside.is_empty()
                && is_false(&turn.stops)
                && turn.after.is_untouched(program)
        })
    }

    /// When a person surely gets to a node, with the pointer, the keyboard or assistive technology.
    fn usable(&mut self, node: NodeId) -> Formula {
        let m = &mut self.case.machine;
        let mut usable = !front_of(m, node).possibly & !m.scene.nodes[node.0 as usize].is_off();
        let mut at = Some(node);
        while let Some(node) = at {
            let settings = m.scene.nodes[node.0 as usize].settings.clone();
            for flag in [PropId::Hidden, PropId::Inert, PropId::HoverOnly] {
                usable = usable & !m.flag(&settings, flag);
            }
            at = m.g.node(node).parent;
        }
        usable
    }

    /// When a node can get an event.
    pub fn can_get(&mut self, node: NodeId, event: EventId) -> Formula {
        use EventId::*;
        let there = self.case.machine.g.there(node);
        let is_for_one = matches!(
            event,
            Click | Change | SelectionChange | Submit | Increment | Decrement | Shortcut
        );
        if !is_for_one || self.has_companions() {
            // Who gets it was decided before others got something, which may have changed that.
            return there;
        }
        let m = &mut self.case.machine;
        let seen = &m.scene.nodes[node.0 as usize];
        let is_off = seen.is_off();
        let settings = seen.settings.clone();
        let mut can = there & !is_off;
        if event == Change && m.g.node(node).kind == NodeKind::TextInput {
            // Enter still submits what stands there.
            can = can & !m.flag(&settings, PropId::ReadOnly);
        }
        can & !front_of(m, node).surely
    }

    /// Whether something else that the same input leads to can change who should get a click.
    fn has_companions(&self) -> bool {
        use EventId::*;
        let m = &self.case.machine;
        let is_one = |event: EventId| {
            matches!(
                event,
                PointerMove | PointerUp | PointerCancel | Drag | Key | Focus | Blur | Hover
            )
        };
        m.scene.nodes.iter().any(|seen| {
            let own = seen.handlers.iter().any(|(event, func, scope)| {
                is_one(*event) && can_matter(m.program, *func, scope.as_ref())
            });
            own || seen.gestures.iter().any(|gesture| {
                let mut handlers = phases_of(m.program, gesture).iter().flatten();
                handlers.any(|h| {
                    matches!(h.event, HandlerEvent::Scene(event) if is_one(event))
                        && can_matter(m.program, h.func, Some(gesture))
                })
            })
        })
    }

    /// Something outside changes, or something happens elsewhere in the program.
    fn outside(&mut self) {
        let span = self.component().span;
        self.turn(Cause::Outside, span, Formula::TRUE, |t| {
            t.renew_outside(&Formula::TRUE);
        });
    }

    /// Tasks go on, from every point where one waits.
    fn go_on(&mut self) {
        let mut next = 0;
        let mut has_answer = false;
        loop {
            let point = self.log().points.get(next).cloned();
            let Some(point) = point else {
                break;
            };
            if point.waits == Waits::Tasks {
                // It goes on in the turn in which the last of the tasks ends.
                if !has_answer {
                    has_answer = true;
                    self.turn(Cause::Answer, point.span, Formula::TRUE, |_| {});
                }
            } else {
                self.turn(Cause::GoOn(next), point.span, Formula::TRUE, |t| {
                    let follow = t.follow.clone();
                    let arrived = follow.go_on(t.m(), next, Moment::default());
                    t.given = t.given.clone() & arrived.unwrap_or(Formula::FALSE);
                });
            }
            next += 1;
        }
        // The turns that were made before this point was known may lead on from it.
        if has_answer {
            self.again();
        }
    }

    /// Makes all turns again, now that all points are known.
    fn again(&mut self) {
        let points = self.log().points.len();
        self.all.clear();
        self.start();
        self.mount();
        self.events();
        self.outside();
        for point in 0..points {
            let Point { waits, span } = self.point(point);
            if waits != Waits::Tasks {
                self.turn(Cause::GoOn(point), span, Formula::TRUE, |t| {
                    let follow = t.follow.clone();
                    let arrived = follow.go_on(t.m(), point, Moment::default());
                    t.given = t.given.clone() & arrived.unwrap_or(Formula::FALSE);
                });
            }
        }
        self.turn(Cause::Answer, Span::default(), Formula::TRUE, |_| {});
        if self.log().points.len() > points {
            let span = self.component().span;
            self.outside.push(Issue {
                when: Formula::TRUE,
                span,
                kind: IssueKind::Outside("tasks that wait for each other".into()),
            });
        }
    }

    pub fn point(&self, point: PointId) -> Point {
        let log = self.log();
        let point = &log.points[point];
        Point {
            waits: point.waits,
            span: point.span,
        }
    }
}

/// Where a task waits.
pub(super) struct Point {
    pub waits: Waits,
    pub span: Span,
}

/// When a modal layer is in front of a node. Which of two layers is in front depends on what was opened first.
pub(super) struct Front {
    pub surely: Formula,
    pub possibly: Formula,
}

/// Looks for modal layers in front of a node.
pub(super) fn front_of(m: &mut Machine<'_>, node: NodeId) -> Front {
    let around: Vec<NodeId> = std::iter::successors(Some(node), |n| m.g.node(*n).parent).collect();
    let is_layer = |m: &Machine<'_>, n: NodeId| m.g.node(n).kind == NodeKind::Layer;
    let is_in_layer = around.iter().any(|n| is_layer(m, *n));
    let mut all = Vec::new();
    for index in 0..m.g.nodes.len() as u32 {
        let layer = NodeId(index);
        if is_layer(m, layer) && !around.contains(&layer) {
            let settings = m.scene.nodes[index as usize].settings.clone();
            all.push(m.g.there(layer) & m.flag(&settings, PropId::Modal));
        }
    }
    let possibly = Formula::or(all);
    Front {
        surely: if is_in_layer {
            Formula::FALSE
        } else {
            possibly.clone()
        },
        possibly,
    }
}

fn phases_of<'p>(
    program: &'p mosaic_ir::Program,
    gesture: &Scope,
) -> &'p [Vec<mosaic_ir::Handler>] {
    match &program.comps[gesture.instance().comp].kind {
        CompKind::Gesture { phases, .. } => phases,
        _ => &[],
    }
}
