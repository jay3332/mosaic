//! Messages of the system that somebody can click or answer. The front end shows them, if it has a window. Nobody hears of a click otherwise.

use std::collections::HashMap;

use mosaic_interp::platform::{Answer, Chosen, OperationId};

/// Who waits for something about a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tells {
    /// Nobody.
    Nothing,
    /// Whether it is shown. The answer is [`Answer::Agreed`].
    Shown(OperationId),
    /// What somebody does with it. The answer is [`Answer::Chosen`].
    Chosen(OperationId),
}

/// A message that the front end shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    /// Who waits.
    pub tells: Tells,
    /// The program's own name for it, or empty.
    pub id: String,
    /// First line.
    pub title: String,
    /// The rest.
    pub text: String,
    /// What is on its buttons.
    pub buttons: Vec<String>,
    /// The place in the program that a click opens, or empty.
    pub to: String,
}

impl Message {
    /// The answer for whoever waits: the first is for those that only want to know whether it is shown.
    pub fn answer(&self, is_shown: bool, chosen: Chosen) -> Option<(OperationId, Answer)> {
        match self.tells {
            Tells::Nothing => None,
            Tells::Shown(id) => Some((id, Answer::Agreed(is_shown))),
            Tells::Chosen(id) => Some((id, Answer::Chosen(chosen))),
        }
    }
}

/// Which messages go away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Which {
    /// Those with this name.
    Named(String),
    /// The one that this asked for.
    Of(OperationId),
}

/// The questions that wait for an answer, with their names.
#[derive(Debug, Default)]
pub(super) struct Questions(HashMap<OperationId, String>);

impl Questions {
    pub fn add(&mut self, id: OperationId, name: &str) {
        self.0.insert(id, name.to_owned());
    }

    /// False if it isn't one, or has its answer.
    pub fn remove(&mut self, id: OperationId) -> bool {
        self.0.remove(&id).is_some()
    }

    /// Those with this name, which nobody will answer any more.
    pub fn take(&mut self, name: &str) -> Vec<OperationId> {
        let named = self.0.extract_if(|_, other| other == name);
        named.map(|(id, _)| id).collect()
    }
}
