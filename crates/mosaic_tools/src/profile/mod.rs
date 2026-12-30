//! What a program spends, action by action: how many steps its code takes and where, how long it all is, and what runs again for nothing.
//!
//! A step is a call or one more round of a loop. Steps are the same on each computer and each time, so they can be compared before and after a
//! change. The times are those of this computer and of a program that isn't built: they say what is slow beside something else.

mod answer;
#[cfg(test)]
mod tests;

use std::rc::Rc;
use std::time::{Duration, Instant};

use mosaic_base::{SourceMap, Span};
use mosaic_interp::tools::Spent;

use crate::live::{aloud, types_secret};
use crate::stage::{Notes, Play, Refusal, Stage, Steps, Subject, Surroundings};
use crate::why::Update;
use crate::workspace::Workspace;

/// What some actions have cost.
#[derive(Clone, Debug)]
pub struct Profile {
    /// What was used.
    pub name: String,
    /// The start, and then each action that was done.
    pub actions: Vec<Cost>,
    /// What isn't as it would be outside.
    pub notes: Notes,
    /// Shows everything, and not only what is worth a look.
    pub shows_all: bool,
    sources: Rc<SourceMap>,
}

/// What one action has cost.
#[derive(Clone, Debug)]
pub struct Cost {
    /// The states that it has changed, and the code in views that ran again because of that. Nothing for the start.
    pub update: Update,
    /// How long all of it was, with the layout.
    pub time: Duration,
    /// What the code of the program took.
    pub code: Spent,
}

impl Profile {
    /// Does something with a program, and counts.
    ///
    /// # Errors
    /// When the program has mistakes, or there is nothing like that to show.
    pub fn of(
        workspace: &Workspace,
        subject: &Subject,
        around: &Surroundings,
        steps: &Steps,
    ) -> Result<Self, Refusal> {
        let mut play = Play::new(workspace, subject, around)?;
        play.counts = true;
        play.traces = true;
        let sources = play.sources.clone();
        let begin = Instant::now();
        let mut stage = Stage::of(play)?;
        let time = begin.elapsed();
        let session = stage.session();
        let mut actions = vec![Cost {
            update: Update {
                action: "the start".to_owned(),
                ..Update::default()
            },
            time,
            code: session.runtime().take_spent(),
        }];
        session.take_turns();
        for told in &steps.all {
            let mut update = Update {
                action: told.text.clone(),
                refused: stage.refusal(&told.action),
                ..Update::default()
            };
            let is_secret = types_secret(stage.session(), &told.action);
            // Whoever asks for the views can make code run.
            stage.session().runtime().take_spent();
            let begin = Instant::now();
            if update.refused.is_none() {
                let refused = stage.session().act(&told.action).err();
                update.refused = refused
                    .map(|trap| trap.message().lines().next().unwrap_or_default().to_owned());
            }
            let time = begin.elapsed();
            let code = stage.session().runtime().take_spent();
            let turns = stage.session().take_turns();
            turns.iter().for_each(|turn| update.add(turn));
            update.action = aloud(stage.session(), &told.action, is_secret);
            update.hide(&stage.session().secrets());
            let is_refused = update.refused.is_some();
            actions.push(Cost { update, time, code });
            if is_refused {
                break;
            }
        }
        Ok(Self {
            name: stage.name(),
            actions,
            notes: stage.notes(),
            shows_all: false,
            sources,
        })
    }

    fn is_own(&self, place: Span) -> bool {
        !self.sources.file(place.file).path.starts_with("std/")
    }
}
