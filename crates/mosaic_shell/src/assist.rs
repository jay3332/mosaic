//! Getting the accessibility tree from the program, for the systems that ask for it.

use std::cell::Cell;
use std::rc::Rc;

use accesskit::{ActivationHandler, TreeUpdate};

use crate::options::WindowId;
use crate::reactor;

/// Whether anybody uses the tree of a window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Status {
    /// Nobody has asked.
    #[default]
    Unused,
    /// It is wanted, but there is none yet: the program was running, or has none to give. Its next one has to be whole.
    Wanted,
    /// The program says what changes in it.
    Used,
}

/// Asks the program for its tree when the first assistive program comes.
pub(crate) struct Activation {
    pub(crate) window: WindowId,
    pub(crate) status: Rc<Cell<Status>>,
}

impl ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.status.set(Status::Wanted);
        wanted(self.window, &self.status)
    }
}

/// The whole tree, if somebody waits for it and the program can give it now. The program isn't told anything else meanwhile, because it could change
/// the tree, and the adapter isn't ready for that.
pub(crate) fn wanted(window: WindowId, status: &Cell<Status>) -> Option<TreeUpdate> {
    if status.get() != Status::Wanted {
        return None;
    }
    let tree = reactor::peek(|app, shell| app.accessibility(shell, window)).flatten()?;
    status.set(Status::Used);
    Some(tree)
}
