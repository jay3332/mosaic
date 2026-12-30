//! `mosaic states`: which states a component can be in, and what leads from one to another.
//!
//! [`mosaic_prove`] finds them without running the program, so they are all that there are. A component has infinitely many, and states
//! that are alike in what the program and its `spec` ask for are one here.

use std::fmt::Write;

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, Span, obj};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_prove::answer::{Reason, Why};
use mosaic_prove::prove::Prover;
use mosaic_prove::states::{Graph, State, Step, StepCause};

use crate::answer::{Answer, Exit, Failure};
use crate::report::{View, count};
use crate::stage::{Refusal, Subject};
use crate::style::{Style, printable};
use crate::workspace::Workspace;

/// The states of a component.
#[derive(Debug)]
pub struct States<'a> {
    /// The states and steps, as the prover gives them. Their numbers for people begin with 1.
    pub graph: Graph,
    /// Where the component is.
    pub place: String,
    workspace: &'a Workspace,
}

impl<'a> States<'a> {
    /// Finds all states of a component.
    ///
    /// ```
    /// use mosaic_tools::Workspace;
    /// use mosaic_tools::stage::Subject;
    /// use mosaic_tools::states::States;
    ///
    /// let mut workspace = Workspace::in_memory("app");
    /// let door = "component Door {\n  state open = false\n  Button(if open { \"Close\" } else { \"Open\" }, on click => open = !open)\n}\nimport std.ui.{Button}\n";
    /// workspace.set_modules(&[("a.mos", door)]);
    /// let states = States::of(&workspace, &Subject::find(&workspace, "Door")?)?;
    /// assert_eq!((states.graph.states.len(), states.dead_ends().len()), (2, 0));
    /// # Ok::<_, mosaic_tools::stage::Refusal>(())
    /// ```
    pub fn of(workspace: &'a Workspace, subject: &Subject) -> Result<Self, Refusal> {
        let Subject::Component { name, .. } = subject else {
            let own = crate::stage::components(workspace);
            let own: Vec<String> = own.iter().map(|(name, _)| format!("`{name}`")).collect();
            let failure = Failure::usage("components have states, and an app only shows some");
            return Err(match &own[..] {
                [] => failure,
                own => failure.hint(crate::answer::there_are(own.len(), &own.join(", "))),
            }
            .into());
        };
        let file = subject.file(workspace);
        let checked = workspace.checked();
        if checked.diagnostics.iter().any(Diagnostic::is_error)
            || workspace.diagnostics().any(Diagnostic::is_error)
        {
            return Err(Refusal::Errors(View {
                first: file,
                ..View::default()
            }));
        }
        // Also what isn't exported and nothing uses yet.
        let options = MonoOptions {
            keep_all: true,
            ..MonoOptions::default()
        };
        let program = mono_with(checked.program.clone(), &options)
            .map_err(|wrong| Failure::tool(wrong.message.clone()))?;
        let mut comps = program.comps.iter_enumerated();
        let found =
            comps.find(|(_, comp)| comp.name == name.as_str() && Some(comp.span.file) == file);
        let Some((id, comp)) = found else {
            let failure = Failure::usage(format!(
                "the states of `{name}` depend on types that aren't known"
            ));
            return Err(failure
                .hint("Name a component that uses it with some.")
                .into());
        };
        Ok(Self {
            place: workspace.sources().locate(comp.span),
            graph: Prover::new(&program).states(id, &[]),
            workspace,
        })
    }

    /// Steps that are worth telling. That something outside changes and nothing comes of it isn't.
    fn steps(&self) -> impl Iterator<Item = &Step> {
        self.graph.steps.iter().filter(|step| {
            let does = !step.calls.is_empty() || !step.emits.is_empty();
            step.from != step.to || does || step.cause != StepCause::Outside
        })
    }

    /// States that nothing leads out of, except for what is around the component. The one after `Pay` should hardly be among them.
    pub fn dead_ends(&self) -> Vec<usize> {
        let leads_out = |state: &usize| {
            let mut steps = self.steps();
            steps.any(|step| {
                step.from == *state && step.to != *state && step.cause != StepCause::Outside
            })
        };
        (0..self.graph.states.len())
            .filter(|state| !leads_out(state))
            .collect()
    }

    fn why(&self, reason: &Reason) -> String {
        let what = match &reason.why {
            Why::Loose(what) => format!("only limits are known of {what}"),
            Why::Outside(what) => format!("the prover doesn't follow {what}"),
            Why::TooHard => "it takes too long to find out more".to_owned(),
            Why::MaybeUnreachable(_) => "some of them may not be possible".to_owned(),
            Why::TooManyAtOnce(count) => format!("{count} items of a list matter at once"),
            Why::NotReplayed(what) => what.clone(),
        };
        match reason.span == Span::default() {
            true => what,
            false => format!("{what}, {}", self.workspace.sources().locate(reason.span)),
        }
    }
}

/// `step is .paying, waits for payments.charge`
fn title(state: &State) -> String {
    let mut parts: Vec<String> = Vec::new();
    for part in state.cells.iter().chain(&state.conditions) {
        // Two views can ask the same.
        if !parts.contains(part) {
            parts.push(part.clone());
        }
    }
    for wait in &state.waits {
        let many = if wait.many { "several " } else { "" };
        parts.push(format!("waits for {many}{}", wait.what));
    }
    if state.is_new {
        parts.push("before `mount`".to_owned());
    }
    match parts.is_empty() {
        true => "always the same".to_owned(),
        false => parts.join(", "),
    }
}

/// `click button "Pay"`, `payments.charge answers .ok or .error`
fn cause(step: &Step) -> String {
    match step.answers.is_empty() {
        true => step.cause.text(),
        false => format!("{} {}", step.cause.text(), step.answers.join(" or ")),
    }
}

/// What a step does besides going to another state.
fn doings(step: &Step) -> String {
    let mut out = String::new();
    // That a click gives the focus to what is clicked is nothing new.
    for call in step.calls.iter().filter(|call| *call != "focus.to") {
        let at_once = if step.at_once.contains(call) {
            ", which answers at once"
        } else {
            ""
        };
        let _ = write!(out, ", calls {call}{at_once}");
    }
    for event in &step.emits {
        let _ = write!(out, ", sends {event}");
    }
    out
}

/// Steps from one state for the same reason and with the same doings.
struct Way {
    cause: String,
    doings: String,
    /// The states that it leads to.
    to: Vec<usize>,
    /// It is possible from each of the states that are one here, and the prover knows that.
    is_certain: bool,
    place: Span,
}

impl States<'_> {
    /// What leads out of a state, in short. What changes nothing is left out.
    fn ways(&self, state: usize) -> Vec<Way> {
        let mut ways: Vec<Way> = Vec::new();
        for step in self.steps().filter(|step| step.from == state) {
            let (cause, doings) = (cause(step), doings(step));
            let same = ways
                .iter_mut()
                .find(|way| (&way.cause, &way.doings) == (&cause, &doings));
            match same {
                Some(way) => {
                    way.to.push(step.to);
                    way.is_certain &= step.certain;
                }
                None => ways.push(Way {
                    cause,
                    doings,
                    to: vec![step.to],
                    is_certain: step.certain,
                    place: step.span,
                }),
            }
        }
        ways.retain(|way| !way.doings.is_empty() || way.to.iter().any(|to| *to != state));
        ways
    }
}

impl Way {
    /// `click button "Pay"  → 2, calls payments.charge`
    fn text(&self, state: usize) -> String {
        let mut others: Vec<usize> = self.to.iter().copied().filter(|to| *to != state).collect();
        others.sort_unstable();
        others.dedup();
        let stays = self.to.contains(&state);
        let numbers: Vec<String> = others.iter().map(|to| format!("→ {}", to + 1)).collect();
        let mut to = numbers.join(" or ");
        if stays {
            to.push_str(if to.is_empty() { "stays" } else { " or stays" });
        }
        // Several ends say that by themselves.
        let perhaps = if !self.is_certain && self.to.len() == 1 {
            ", perhaps"
        } else {
            ""
        };
        format!("{}  {to}{}{perhaps}", self.cause, self.doings)
    }
}

impl Answer for States<'_> {
    fn text(&self, style: Style) -> String {
        let (graph, sources) = (&self.graph, self.workspace.sources());
        let numbers = |all: &[usize]| {
            let all: Vec<String> = all.iter().map(|at| (at + 1).to_string()).collect();
            all.join(", ")
        };
        let mut out = format!(
            "{}  {}\n",
            style.bold(&printable(&graph.name)),
            style.dim(&self.place)
        );
        let _ = match graph.states.len() {
            0 => writeln!(out, "its states aren't known"),
            all => writeln!(
                out,
                "{}, starts in {}",
                count(all, "state"),
                numbers(&graph.starts)
            ),
        };
        for (at, state) in graph.states.iter().enumerate() {
            let _ = writeln!(
                out,
                "\n{}  {}",
                style.bold(&(at + 1).to_string()),
                printable(&title(state))
            );
            for way in self.ways(at) {
                let place = sources.locate(way.place);
                // The code that runs first is often in a button of the library, which helps nobody.
                let place = match place.starts_with("std/") && !self.place.starts_with("std/") {
                    true => String::new(),
                    false => format!("  {}", style.dim(&place)),
                };
                let _ = writeln!(out, "   {}{place}", printable(&way.text(at)));
            }
        }
        out.push('\n');
        let ends = self.dead_ends();
        if !ends.is_empty() && graph.states.len() > 1 {
            let _ = writeln!(out, "nothing leads out of {}", numbers(&ends));
        }
        let mut reasons: Vec<String> = graph.open.iter().map(|reason| self.why(reason)).collect();
        reasons.sort();
        reasons.dedup();
        match reasons.is_empty() {
            true => out.push_str("there are no others\n"),
            false => {
                let is_known = !graph.states.is_empty();
                for reason in reasons {
                    let what = if is_known {
                        "there may be others: "
                    } else {
                        ""
                    };
                    let _ = writeln!(out, "{what}{}", printable(&reason));
                }
            }
        }
        out
    }

    fn json(&self) -> Json {
        let (graph, sources) = (&self.graph, self.workspace.sources());
        let texts =
            |all: &[String]| Json::Arr(all.iter().map(|text| text.as_str().into()).collect());
        let numbers = |all: &[usize]| Json::Arr(all.iter().map(|at| (at + 1).into()).collect());
        let states = graph.states.iter().enumerate().map(|(at, state)| {
            let waits = state.waits.iter().map(|wait| {
                obj! { "what" => wait.what.as_str(), "source" => sources.locate(wait.span), "several" => wait.many }
            });
            obj! {
                "number" => at + 1,
                "cells" => texts(&state.cells),
                "conditions" => texts(&state.conditions),
                "waits" => Json::Arr(waits.collect()),
                "before_mount" => state.is_new,
            }
        });
        let steps = self.steps().map(|step| {
            obj! {
                "from" => step.from + 1,
                "to" => step.to + 1,
                "event" => step.cause.event(),
                "cause" => step.cause.text(),
                "answers" => texts(&step.answers),
                "calls" => texts(&step.calls),
                "at_once" => texts(&step.at_once),
                "sends" => texts(&step.emits),
                "certain" => step.certain,
                "source" => sources.locate(step.span),
            }
        });
        let open = graph.open.iter().map(|reason| self.why(reason).into());
        obj! {
            "ok" => !graph.states.is_empty(),
            "component" => graph.name.as_str(),
            "source" => self.place.as_str(),
            "states" => Json::Arr(states.collect()),
            "starts" => numbers(&graph.starts),
            "steps" => Json::Arr(steps.collect()),
            "dead_ends" => numbers(&self.dead_ends()),
            "open" => Json::Arr(open.collect()),
        }
    }

    fn exit(&self) -> Exit {
        match self.graph.states.is_empty() {
            true => Exit::Problem,
            false => Exit::Fine,
        }
    }
}
