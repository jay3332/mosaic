//! What is asked for, one after the other.

use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread;

use crate::{Ask, Owner, Told, system};

/// What is called with the answer, on another thread.
type Tell = Box<dyn FnOnce(Told) + Send>;

/// Does what is asked for a name, and waits for it.
pub type Place = Box<dyn FnMut(&str, Ask) -> Told>;

struct Call {
    name: String,
    ask: Ask,
    tell: Tell,
}

/// The place where the system keeps the secrets of a program. A system may ask the person first and wait for that, so all of it happens on a
/// thread of its own, in the order of the calls. That one begins with the first call, and ends when this is dropped.
pub struct Vault {
    /// Called on the thread.
    open: Arc<dyn Fn() -> Place + Send + Sync>,
    calls: Option<Sender<Call>>,
}

impl std::fmt::Debug for Vault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vault").finish_non_exhaustive()
    }
}

impl Vault {
    /// The place of this system. Nothing is opened yet.
    pub fn new(owner: Owner) -> Self {
        Self::with(move || {
            let mut place = system::Place::new(owner.clone());
            Box::new(move |name, ask| place.ask(name, ask))
        })
    }

    /// Another place, which `open` makes on the thread.
    pub fn with(open: impl Fn() -> Place + Send + Sync + 'static) -> Self {
        Self {
            open: Arc::new(open),
            calls: None,
        }
    }

    /// Does something with the text of this name, and tells what became of it.
    pub fn ask(&mut self, name: &str, ask: Ask, tell: impl FnOnce(Told) + Send + 'static) {
        let call = Call {
            name: name.to_owned(),
            ask,
            tell: Box::new(tell),
        };
        // A thread that has ended takes nothing more, and gives it back.
        let Some(call) = self.hand_over(call) else {
            return;
        };
        let (calls, coming) = channel::<Call>();
        let open = self.open.clone();
        let begun = thread::Builder::new()
            .name("secrets".to_owned())
            .spawn(move || {
                let mut place = open();
                for Call { name, ask, tell } in coming {
                    tell(place(&name, ask));
                }
            });
        match begun {
            Ok(_) => {
                self.calls = Some(calls);
                self.hand_over(call);
            }
            Err(why) => (call.tell)(Told::Failed(why.to_string())),
        }
    }

    fn hand_over(&mut self, call: Call) -> Option<Call> {
        match &self.calls {
            Some(calls) => calls.send(call).err().map(|back| back.0),
            None => Some(call),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::mpsc::channel;

    use super::*;

    #[test]
    fn calls_are_done_in_order() {
        let mut vault = Vault::with(|| {
            let mut kept = None;
            Box::new(move |_, ask| match ask {
                Ask::Get => kept.clone().map_or(Told::Nothing, Told::Text),
                Ask::Set(text) => {
                    kept = Some(text);
                    Told::Done
                }
                Ask::Remove => {
                    kept = None;
                    Told::Done
                }
            })
        });
        let (to_here, answers) = channel();
        let mut ask = |ask| {
            let to_here = to_here.clone();
            vault.ask("a", ask, move |told| {
                // Nobody may wait any more.
                let _ = to_here.send(told);
            });
        };
        for number in 0..100 {
            ask(Ask::Set(number.to_string()));
            ask(Ask::Get);
        }
        for number in 0..100 {
            assert!(answers.recv() == Ok(Told::Done));
            assert!(answers.recv() == Ok(Told::Text(number.to_string())));
        }
    }

    /// Whatever this computer has: every call gets its answer, in order. A name that nobody has used is asked for, and nothing is written.
    #[test]
    fn every_call_has_an_answer() {
        let mut vault = Vault::new(Owner {
            id: "org.example.mosaic-test".into(),
            name: "Test".into(),
            folder: PathBuf::from("no folder"),
        });
        let (to_here, answers) = channel();
        for number in 0..5 {
            let to_here = to_here.clone();
            vault.ask(&format!("none {number}"), Ask::Get, move |told| {
                to_here.send((number, told)).expect("somebody waits");
            });
        }
        for expected in 0..5 {
            let (number, told) = answers.recv().expect("an answer");
            assert_eq!(number, expected);
            assert!(!matches!(told, Told::Done | Told::Text(_)), "{told:?}");
        }
    }
}
