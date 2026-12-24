//! The state graph for tools: as data, and as text that others draw.

use std::fmt::Write as _;

use mosaic_abi::EventId;
use mosaic_base::json::Json;
use mosaic_base::{Span, obj};
use mosaic_ir::{CompId, Ty};
use mosaic_solver::Formula;

use super::certain::Goal;
use super::follow::{Act, name_of_method};
use super::graph::{Edge, Explored};
use super::turns::Cause;
use super::words::name_of_node;
use crate::answer::{Reason, span_json};
use crate::exec::Waits;

/// What a component can do over time.
///
/// It has infinitely many states, so a node of the graph stands for all states that are alike in what the program and its `spec` ask for.
#[derive(Clone, Debug)]
pub struct Graph {
    /// The component.
    pub comp: CompId,
    /// Its name.
    pub name: String,
    /// The nodes.
    pub states: Vec<State>,
    /// The states that it starts in.
    pub starts: Vec<usize>,
    /// What leads from one to another.
    pub steps: Vec<Step>,
    /// Why there may be more states and steps than these. Empty if there aren't.
    pub open: Vec<Reason>,
}

/// States of a component that are alike.
#[derive(Clone, PartialEq, Debug)]
pub struct State {
    /// Which case each `state` of the component is: `step is .paying`, `open`.
    pub cells: Vec<String>,
    /// What else holds, about parts of values and conditions of the program: `!(count < 3)`.
    pub conditions: Vec<String>,
    /// What tasks wait for.
    pub waits: Vec<Wait>,
    /// It has been made, and `mount` hasn't run yet.
    pub is_new: bool,
}

/// A place where tasks wait.
#[derive(Clone, PartialEq, Debug)]
pub struct Wait {
    /// Where.
    pub span: Span,
    /// For what: `payments.charge`, `time`.
    pub what: String,
    /// More than one task does.
    pub many: bool,
}

/// A turn that leads from one state to another, or back to the same.
#[derive(Clone, PartialEq, Debug)]
pub struct Step {
    /// The state before, as an index.
    pub from: usize,
    /// The state after.
    pub to: usize,
    /// Why it happens.
    pub cause: StepCause,
    /// The code that runs first.
    pub span: Span,
    /// For an answer that is an enum: the cases that lead there.
    pub answers: Vec<String>,
    /// Functions of services that may be called: `payments.charge`.
    pub calls: Vec<String>,
    /// Those of them that have to answer at once for this step to happen. Otherwise the answer is a step of its own.
    pub at_once: Vec<String>,
    /// Events that the component may send.
    pub emits: Vec<String>,
    /// It is possible from each of the states that `from` stands for, if whoever causes it wants that. If not, it is possible from some.
    pub certain: bool,
}

/// Why a step happens.
#[derive(Clone, PartialEq, Debug)]
pub enum StepCause {
    /// The component is on the screen for the first time.
    Mount,
    /// Something inside of it is on the screen for the first time.
    Appear,
    /// Something that a person does with a view.
    Event {
        /// What.
        event: EventId,
        /// With which view, as in a scenario: `button "Pay"`.
        view: String,
    },
    /// A service or something else outside answers: `payments.charge`.
    Answer(String),
    /// Time has passed.
    Timer,
    /// Properties, the window or something else outside changes.
    Outside,
}

impl StepCause {
    /// A short name: `click button "Pay"`, `payments.charge answers`.
    pub fn text(&self) -> String {
        match self {
            Self::Mount => "mount".into(),
            Self::Appear => "appear".into(),
            Self::Event { event, view } => format!("{} {view}", event.name()),
            Self::Answer(what) => format!("{what} answers"),
            Self::Timer => "timer".into(),
            Self::Outside => "change".into(),
        }
    }

    /// The name of the event in a `spec`, as in `t.event`.
    pub fn event(&self) -> &'static str {
        match self {
            Self::Mount => "mount",
            Self::Appear => "appear",
            Self::Event { event, .. } => event.name(),
            Self::Answer(_) => "result",
            Self::Timer => "timer",
            Self::Outside => "change",
        }
    }
}

/// An edge between groups of classes: from, turn, to.
type Way = (usize, usize, usize);

impl Explored<'_> {
    /// The graph for tools. Classes that look alike to a person, and from which the same can happen, are one node.
    pub fn graph(&mut self) -> Graph {
        let comp = self.turns.case.scope.instance().comp;
        let all: Vec<State> = (0..self.classes.len()).map(|class| self.state(class)).collect();
        let groups = self.alike(&all);
        let mut states: Vec<State> = Vec::new();
        for (state, group) in all.into_iter().zip(&groups) {
            match states.get_mut(*group) {
                // Only what is so in all of them.
                Some(known) => known.conditions.retain(|c| state.conditions.contains(c)),
                None => states.push(state),
            }
        }
        let mut ways: Vec<(Way, Vec<usize>)> = Vec::new();
        for (index, edge) in self.edges.iter().enumerate() {
            let way = (groups[edge.from], edge.turn, groups[edge.to]);
            match ways.iter_mut().find(|(known, _)| *known == way) {
                Some((_, edges)) => edges.push(index),
                None => ways.push((way, vec![index])),
            }
        }
        let steps = ways.into_iter();
        let steps = steps.map(|(way, edges)| self.step(way, &edges, &groups)).collect();
        let mut starts: Vec<usize> = self.starts.iter().map(|start| groups[*start]).collect();
        starts.sort();
        starts.dedup();
        Graph {
            comp,
            name: self.m().program.comps[comp].name.to_string(),
            states,
            starts,
            steps,
            open: self.open.clone(),
        }
    }

    /// Puts classes into groups, so that the same turns lead from those of a group to the same groups. Groups are numbered in the order of
    /// their first classes.
    fn alike(&self, states: &[State]) -> Vec<usize> {
        let mut groups = numbered(states.iter().map(|state| (&state.cells, &state.waits, state.is_new)));
        loop {
            let next = numbered((0..groups.len()).map(|class| {
                let out = self.out[class].iter().map(|edge| &self.edges[*edge]);
                let mut out: Vec<_> = out.map(|edge| (edge.turn, groups[edge.to])).collect();
                out.sort();
                out.dedup();
                (groups[class], out)
            }));
            if next == groups {
                return groups;
            }
            groups = next;
        }
    }

    /// The step that some edges are.
    fn step(&mut self, (from, turn, to): Way, edges: &[usize], groups: &[usize]) -> Step {
        let mut step = Step {
            from,
            to,
            cause: self.cause(turn),
            span: self.turns.all[turn].span,
            answers: Vec::new(),
            calls: Vec::new(),
            at_once: Vec::new(),
            emits: Vec::new(),
            certain: true,
        };
        for (count, edge) in edges.iter().enumerate() {
            let Edge { from, to, .. } = self.edges[*edge];
            let (calls, emits) = self.acts_of(from, turn, to);
            let answers = self.answers(from, turn, to);
            let at_once = self.at_once(from, turn, to);
            if count == 0 {
                step.at_once.clone_from(&at_once);
            }
            step.at_once.retain(|call| at_once.contains(call));
            for (known, more) in [
                (&mut step.calls, calls),
                (&mut step.emits, emits),
                (&mut step.answers, answers),
            ] {
                for one in more {
                    if !known.contains(&one) {
                        known.push(one);
                    }
                }
            }
        }
        let goal: Vec<bool> = groups.iter().map(|group| *group == to).collect();
        for class in 0..groups.len() {
            step.certain &= groups[class] != from
                || self.turn_surely_leads(class, turn, &Goal::Classes(&goal));
        }
        step
    }

    /// The functions of services that have to answer at once for a turn to lead from one class to another.
    fn at_once(&mut self, from: usize, turn: usize, to: usize) -> Vec<String> {
        let known = self.on_edge(from, turn, to);
        let mut all = Vec::new();
        for index in 0..self.turns.all[turn].acts.len() {
            let done = self.turns.all[turn].acts[index].clone();
            if let Act::Call(call) = done.act
                && let Some(at_once) = call.at_once
                && self.always(known.clone(), &(done.when & at_once))
            {
                all.push(name_of_method(self.m().program, call.method));
            }
        }
        all
    }

    fn state(&self, index: usize) -> State {
        let class = &self.classes[index];
        let mut state = State {
            cells: Vec::new(),
            conditions: Vec::new(),
            waits: Vec::new(),
            is_new: class.is_new,
        };
        for (aspect, option) in self.aspects.iter().zip(&class.options) {
            let Some(words) = aspect.describe(usize::from(*option)) else {
                continue;
            };
            if aspect.cell().is_some() {
                state.cells.push(words);
            } else {
                state.conditions.push(words);
            }
        }
        let log = self.turns.follow.0.borrow();
        for (point, count) in class.waits.iter().enumerate() {
            if *count > 0 {
                state.waits.push(Wait {
                    span: log.points[point].span,
                    what: log.points[point].what.clone(),
                    many: *count > 1,
                });
            }
        }
        state
    }

    fn cause(&mut self, turn: usize) -> StepCause {
        match self.turns.all[turn].cause {
            Cause::Start | Cause::Mount => StepCause::Mount,
            Cause::Appear => StepCause::Appear,
            Cause::Event(node, event) => StepCause::Event {
                event,
                view: name_of_node(self.m(), node),
            },
            Cause::GoOn(point) => {
                let log = self.turns.follow.0.borrow();
                let point = &log.points[point];
                match point.waits {
                    Waits::Time => StepCause::Timer,
                    _ => StepCause::Answer(point.what.clone()),
                }
            }
            Cause::Answer => StepCause::Answer("something outside".into()),
            Cause::Outside => StepCause::Outside,
        }
    }

    /// What holds when a turn leads from one class to another.
    fn on_edge(&self, from: usize, turn: usize, to: usize) -> Vec<Formula> {
        let mut known = self.happens(turn);
        known.push(self.is_in(&self.classes[from].options));
        let edges = self.out[from].iter().map(|edge| &self.edges[*edge]);
        let edges = edges.filter(|edge| edge.turn == turn && edge.to == to);
        let outcomes = edges.map(|edge| self.has_outcome(turn, &self.outcomes[edge.outcome]));
        known.push(Formula::or(outcomes.collect::<Vec<_>>()));
        known
    }

    /// The names of the functions of services that are called, and of the events that are sent.
    fn acts_of(&mut self, from: usize, turn: usize, to: usize) -> (Vec<String>, Vec<String>) {
        let known = self.on_edge(from, turn, to);
        let (mut calls, mut emits) = (Vec::new(), Vec::new());
        for index in 0..self.turns.all[turn].acts.len() {
            let done = self.turns.all[turn].acts[index].clone();
            let (list, name) = match done.act {
                Act::Call(call) => {
                    let name = name_of_method(self.m().program, call.method);
                    (&mut calls, name)
                }
                Act::Emit(event) => (&mut emits, event.to_string()),
                _ => continue,
            };
            if !list.contains(&name) && self.is_possible(&known, &done.when) {
                list.push(name);
            }
        }
        (calls, emits)
    }

    fn is_possible(&mut self, known: &[Formula], what: &Formula) -> bool {
        !self.always(known.to_vec(), &!what)
    }

    /// If an answer is an enum: which of its cases lead from one class to another.
    fn answers(&mut self, from: usize, turn: usize, to: usize) -> Vec<String> {
        if !matches!(self.turns.all[turn].cause, Cause::GoOn(_)) {
            return Vec::new();
        }
        let Some(given) = self.turns.all[turn].inputs.first().cloned() else {
            return Vec::new();
        };
        let known = self.on_edge(from, turn, to);
        let m = self.m();
        let names: Vec<String> = match m.base(given.ty) {
            Ty::Enum(id, _) => {
                let cases = m.program.enums[*id].cases.iter();
                cases.map(|case| format!(".{}", case.name)).collect()
            }
            Ty::Optional(_) => vec!["none".into(), "some".into()],
            Ty::Bool => vec!["false".into(), "true".into()],
            _ => return Vec::new(),
        };
        let Some(value) = m.seen.iter().find(|later| *later.path == *given.path) else {
            // Nobody looks at it.
            return Vec::new();
        };
        let value = crate::value::Value::Later(value.clone());
        let is_truth = matches!(m.base(given.ty), Ty::Bool);
        let whens: Vec<Formula> = if is_truth {
            let holds = m.truth(&value);
            vec![!&holds, holds]
        } else {
            let tags = 0..names.len() as u32;
            tags.map(|tag| m.case_of(&value, tag).0).collect()
        };
        let all = names.into_iter().zip(whens);
        let possible = all.filter(|(_, when)| self.is_possible(&known, when));
        possible.map(|(name, _)| name).collect()
    }
}

/// Numbers for equal things, in the order in which they come up.
fn numbered<T: PartialEq>(all: impl Iterator<Item = T>) -> Vec<usize> {
    let mut known: Vec<T> = Vec::new();
    all.map(|one| {
        known.iter().position(|other| *other == one).unwrap_or_else(|| {
            known.push(one);
            known.len() - 1
        })
    })
    .collect()
}

impl State {
    /// What tells it apart, in one line.
    pub fn title(&self) -> String {
        if self.cells.is_empty() {
            return "·".into();
        }
        self.cells.join(", ")
    }

    fn details(&self) -> Vec<String> {
        let mut all = self.conditions.clone();
        for wait in &self.waits {
            let many = if wait.many { "several " } else { "" };
            all.push(format!("waits for {many}{}", wait.what));
        }
        if self.is_new {
            all.push("before mount".into());
        }
        all
    }

    fn to_json(&self) -> Json {
        let waits = self.waits.iter().map(|wait| {
            obj! {
                "what" => wait.what.as_str(),
                "span" => span_json(wait.span),
                "many" => wait.many,
            }
        });
        obj! {
            "cells" => self.cells.clone(),
            "conditions" => self.conditions.clone(),
            "waits" => waits.collect::<Vec<Json>>(),
            "new" => self.is_new,
        }
    }
}

impl Step {
    /// What happens, in one line.
    pub fn title(&self) -> String {
        let mut text = self.cause.text();
        if !self.answers.is_empty() {
            write!(text, " {}", self.answers.join(" or ")).expect("text takes everything");
        }
        for call in &self.calls {
            let is_answered = self.at_once.contains(call);
            let how = if is_answered { ", answered at once" } else { "" };
            write!(text, "\ncalls {call}{how}").expect("text takes everything");
        }
        for event in &self.emits {
            write!(text, "\nsends {event}").expect("text takes everything");
        }
        text
    }

    fn to_json(&self) -> Json {
        let mut json = obj! {
            "from" => self.from,
            "to" => self.to,
            "event" => self.cause.event(),
            "cause" => self.cause.text(),
            "span" => span_json(self.span),
            "answers" => self.answers.clone(),
            "calls" => self.calls.clone(),
            "at_once" => self.at_once.clone(),
            "emits" => self.emits.clone(),
            "certain" => self.certain,
        };
        if let (Json::Obj(entries), StepCause::Event { view, .. }) = (&mut json, &self.cause) {
            entries.push(("view".into(), view.as_str().into()));
        }
        json
    }
}

impl Graph {
    /// All of it.
    pub fn to_json(&self) -> Json {
        obj! {
            "component" => self.name.as_str(),
            "states" => self.states.iter().map(State::to_json).collect::<Vec<_>>(),
            "starts" => self.starts.clone(),
            "steps" => self.steps.iter().map(Step::to_json).collect::<Vec<_>>(),
            "open" => self.open.iter().map(Reason::to_json).collect::<Vec<_>>(),
        }
    }

    /// What is worth drawing: not that something outside changes and nothing comes of it.
    fn drawn(&self) -> impl Iterator<Item = &Step> {
        self.steps.iter().filter(|step| {
            let is_loop = step.from == step.to;
            let does = !step.calls.is_empty() || !step.emits.is_empty();
            !(is_loop && !does && step.cause == StepCause::Outside)
        })
    }

    /// For Graphviz. Steps that aren't possible from each state are dashed.
    pub fn to_dot(&self) -> String {
        let quoted = |text: &str| {
            let text = text.replace('\\', "\\\\").replace('"', "\\\"");
            format!("\"{}\"", text.replace('\n', "\\n"))
        };
        let mut out = format!("digraph {} {{\n", quoted(&self.name));
        out.push_str("  node [shape=box, style=rounded];\n  start [shape=point];\n");
        for (index, state) in self.states.iter().enumerate() {
            let mut lines = vec![state.title()];
            lines.extend(state.details());
            let label = quoted(&lines.join("\n"));
            writeln!(out, "  s{index} [label={label}];").expect("text takes everything");
        }
        for start in &self.starts {
            writeln!(out, "  start -> s{start};").expect("text takes everything");
        }
        for step in self.drawn() {
            let Step { from, to, .. } = step;
            let label = quoted(&step.title());
            let style = if step.certain { "" } else { ", style=dashed" };
            writeln!(out, "  s{from} -> s{to} [label={label}{style}];")
                .expect("text takes everything");
        }
        out.push_str("}\n");
        out
    }

    /// For Mermaid, as in Markdown. Steps that aren't possible from each state end with a question mark.
    pub fn to_mermaid(&self) -> String {
        // These have a meaning in labels.
        let plain = |text: &str| {
            let mut out = String::new();
            for c in text.chars() {
                match c {
                    '\n' => out.push_str("<br>"),
                    '#' | ';' | ':' | '<' | '>' | '"' | '{' | '}' | '&' | '`' => {
                        write!(out, "#{};", c as u32).expect("text takes everything");
                    }
                    c => out.push(c),
                }
            }
            out
        };
        let mut out = String::from("stateDiagram-v2\n");
        for (index, state) in self.states.iter().enumerate() {
            let mut lines = vec![state.title()];
            lines.extend(state.details());
            let label = plain(&lines.join("\n"));
            writeln!(out, "  s{index} : {label}").expect("text takes everything");
        }
        for start in &self.starts {
            writeln!(out, "  [*] --> s{start}").expect("text takes everything");
        }
        for step in self.drawn() {
            let Step { from, to, .. } = step;
            let label = plain(&step.title());
            let mark = if step.certain { "" } else { " ?" };
            writeln!(out, "  s{from} --> s{to} : {label}{mark}").expect("text takes everything");
        }
        out
    }
}
