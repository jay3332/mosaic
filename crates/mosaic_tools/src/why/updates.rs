//! Which views were updated by something that somebody did, and which state caused it.

use std::collections::HashSet;
use std::rc::Rc;

use mosaic_abi::PropId;
use mosaic_base::{SourceMap, Span};
use mosaic_interp::tools::{HIDDEN, Secrets, Turn, hide_secrets};

use crate::live;
use crate::stage::{
    self, Changes, Notes, Play, Refusal, Stage, Steps, Subject, Surroundings, Tree, ViewChange,
};
use crate::workspace::Workspace;

/// What some actions have updated.
#[derive(Clone, Debug)]
pub struct Updates {
    /// What was used.
    pub name: String,
    /// For each action that was done, in order.
    pub steps: Vec<Update>,
    /// What isn't as it would be outside.
    pub notes: Notes,
    pub(super) sources: Rc<SourceMap>,
}

/// What one action has updated.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The action.
    pub action: String,
    /// Why it couldn't be done.
    pub refused: Option<String>,
    /// States with another value.
    pub states: Vec<Cause>,
    /// Code of views that ran again.
    pub ran: Vec<Ran>,
    /// Views that are new on the screen, without what is in them, and views that are gone.
    pub made: Vec<String>,
    /// See [`Self::made`].
    pub removed: Vec<String>,
}

/// A state that has another value than before.
#[derive(Clone, Debug, PartialEq)]
pub struct Cause {
    /// The instance with the state: `App/Row#2.count`.
    pub name: String,
    /// The value before.
    pub from: String,
    /// The value now.
    pub to: String,
    /// The code that wrote it. None for what the library changes.
    pub by: Vec<(String, Span)>,
}

/// A piece of code in a view that ran again.
#[derive(Clone, Debug, PartialEq)]
pub struct Ran {
    /// The view, and where it is: `App/Column/Text`.
    pub view: String,
    /// What the code is for: `text`, `condition`.
    pub part: String,
    /// The values that caused it.
    pub because: Vec<String>,
    /// Where the code is.
    pub place: Span,
    /// How often it ran, for as many views.
    pub count: usize,
    /// Whether the view has another value for this now. Code that gives the same as before changes nothing.
    pub is_seen: bool,
}

impl Updates {
    /// Does something with a program, and says after each action what was updated.
    pub fn of(
        workspace: &Workspace,
        subject: &Subject,
        around: &Surroundings,
        steps: &Steps,
    ) -> Result<Self, Refusal> {
        let mut play = Play::new(workspace, subject, around)?;
        play.traces = true;
        let mut stage = Stage::of(play)?;
        stage.session().take_turns();
        let mut all = Vec::new();
        for told in &steps.all {
            let mut update = Update {
                action: told.text.clone(),
                ..Update::default()
            };
            let before = stage.tree();
            // This names what is there instead of what somebody wanted to use.
            update.refused = stage.refusal(&told.action);
            if update.refused.is_none() {
                let (done, text) = live::act_aloud(stage.session(), &told.action);
                update.action = text;
                update.refused = done
                    .err()
                    .map(|trap| trap.message().lines().next().unwrap_or_default().to_owned());
            }
            let turns = stage.session().take_turns();
            turns.iter().for_each(|turn| update.add(turn));
            update.hide(&stage.session().secrets());
            update.views(&before, &stage.tree());
            let is_refused = update.refused.is_some();
            all.push(update);
            if is_refused {
                break;
            }
        }
        Ok(Self {
            name: stage.name(),
            steps: all,
            notes: stage.notes(),
            sources: stage.play().sources.clone(),
        })
    }
}

impl Update {
    /// What a turn has changed and updated.
    pub(crate) fn add(&mut self, turn: &Turn) {
        for change in &turn.changes {
            let name = format!("{}.{}", change.path, change.cell);
            let by = change.by.iter().map(|by| (by.function.clone(), by.span));
            match self.states.iter_mut().find(|state| state.name == name) {
                // Several turns of one action: the first value and the last one count.
                Some(known) => {
                    known.to.clone_from(&change.to);
                    known.by.extend(by);
                }
                None => self.states.push(Cause {
                    name,
                    from: change.from.clone(),
                    to: change.to.clone(),
                    by: by.collect(),
                }),
            }
        }
        for ran in &turn.ran {
            // Conditions and lists have no value that is shown. What they lead to is among the new views.
            let is_value = PropId::from_name(&ran.part).is_some();
            let is_seen = !is_value
                || turn.updated.iter().any(|updated| {
                    updated.props.iter().any(|prop| *prop == ran.part)
                        && updated.path.starts_with(&ran.path)
                });
            let known = self
                .ran
                .iter_mut()
                .find(|known| (known.place, &known.part) == (ran.span, &ran.part));
            match known {
                Some(known) => {
                    known.count += 1;
                    known.is_seen |= is_seen;
                    let new: Vec<_> = ran
                        .because
                        .iter()
                        .filter(|why| !known.because.contains(why))
                        .cloned()
                        .collect();
                    known.because.extend(new);
                }
                None => self.ran.push(Ran {
                    view: format!("{}/{}", ran.path, ran.view),
                    part: ran.part.clone(),
                    because: ran.because.clone(),
                    place: ran.span,
                    count: 1,
                    is_seen,
                }),
            }
        }
    }

    /// Takes passwords out of the values of states, and out of why it went no further.
    pub(crate) fn hide(&mut self, secrets: &Secrets) {
        let refused = self.refused.iter_mut();
        refused.for_each(|why| hide_secrets(secrets, why));
        for state in &mut self.states {
            hide_secrets(secrets, &mut state.from);
            hide_secrets(secrets, &mut state.to);
        }
        if self.action.contains(HIDDEN) {
            // Each key makes the same code run once more, so numbers would say how long it is.
            for state in &mut self.states {
                let mut known = HashSet::new();
                state.by.retain(|by| known.insert(by.clone()));
            }
            self.ran.iter_mut().for_each(|ran| ran.count = 1);
        }
    }

    /// What is on the screen that wasn't, and what isn't any more.
    fn views(&mut self, before: &Tree, after: &Tree) {
        for change in Changes::between(before, after).views {
            match change {
                ViewChange::New(tree) => {
                    let least = tree.lines.iter().map(|line| line.view.depth).min();
                    let outermost = tree
                        .lines
                        .iter()
                        .filter(|line| Some(line.view.depth) == least);
                    self.made
                        .extend(outermost.map(|line| stage::called(&line.view)));
                }
                ViewChange::Gone { name, .. } => self.removed.push(name),
                ViewChange::Other { .. } => {}
            }
        }
    }
}
