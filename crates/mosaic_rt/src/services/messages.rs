//! Messages of the system that somebody can click or answer: `notifications.ask`, and `to` of `show` and `schedule`.
//!
//! The front shows them and says what it hears of them. A message with a place opens it by itself, before anybody has an answer.

#[cfg(any(feature = "desktop", target_family = "wasm"))]
use crate::ops::finish;
use crate::ops::{Answer, Give, Ticket, done};
#[cfg(any(feature = "desktop", target_family = "wasm"))]
use crate::runtime::with;
#[cfg(any(feature = "desktop", target_family = "wasm"))]
use crate::turns;

/// The numbers of `notifications.question` for what isn't a button.
#[cfg(any(feature = "desktop", target_family = "wasm"))]
const OPENED: i32 = -1;
pub(crate) const CLOSED: i32 = -2;
pub(crate) const REFUSED: i32 = -3;

/// Who waits for something about a message.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Tells {
    Nothing,
    /// Whether it is shown.
    Shown(Ticket),
    /// What somebody does with it.
    Chosen(Ticket),
}

#[derive(Debug)]
pub(crate) struct Message {
    pub tells: Tells,
    /// The name that the program has given it, or empty.
    pub id: String,
    pub title: String,
    pub text: String,
    pub buttons: Vec<String>,
    /// The place in the program that a click opens, or empty.
    pub to: String,
}

/// What somebody chose, as the program gets it.
pub(crate) fn chosen(number: i32) -> Answer {
    Answer::Other(Give(Box::new(move |op| done(op, number))))
}

impl Message {
    /// The answer for whoever waits, by whether it was seen and by what was chosen.
    pub fn answer(&self, is_shown: bool, number: i32) -> Option<(Ticket, Answer)> {
        match self.tells {
            Tells::Nothing => None,
            Tells::Shown(ticket) => Some((ticket, Answer::Done(is_shown))),
            Tells::Chosen(ticket) => Some((ticket, chosen(number))),
        }
    }

    #[cfg(any(feature = "desktop", target_family = "wasm"))]
    fn tell(&self, is_shown: bool, number: i32) {
        if let Some((ticket, answer)) = self.answer(is_shown, number) {
            finish(ticket, answer);
        }
    }
}

/// What the front hears of a message.
#[cfg(any(feature = "desktop", target_family = "wasm"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heard {
    Shown,
    Refused,
    Clicked,
    Button(i32),
    Closed,
}

/// Messages that aren't gone yet, with what the front knows them by.
#[cfg(any(feature = "desktop", target_family = "wasm"))]
pub(crate) struct Open<N>(Vec<(N, Message)>);

#[cfg(any(feature = "desktop", target_family = "wasm"))]
impl<N: Copy + PartialEq> Open<N> {
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    pub fn add(&mut self, number: N, message: Message) {
        self.0.push((number, message));
    }

    /// Those that go away when another one gets this name, or `withdraw` does. [`Message::gone`] tells the program.
    pub fn take(&mut self, id: &str) -> Vec<(N, Message)> {
        let is_it = |(_, message): &mut (N, Message)| message.id == id;
        self.0.extract_if(.., is_it).collect()
    }

    /// Those with a question for which nobody waits any more.
    pub fn forgotten(&mut self) -> Vec<N> {
        let is_it = |(_, message): &mut (N, Message)| match message.tells {
            Tells::Chosen(ticket) => !with(|rt| rt.ops.waits(ticket)),
            _ => false,
        };
        let all = self.0.extract_if(.., is_it);
        all.map(|(number, _)| number).collect()
    }

    /// Tells the program what has become of one. False if it isn't one of these.
    pub fn heard(&mut self, number: N, what: Heard) -> bool {
        let Some(at) = self.0.iter().position(|(other, _)| *other == number) else {
            return false;
        };
        let chosen = match what {
            Heard::Shown => {
                let message = &mut self.0[at].1;
                if let Tells::Shown(ticket) = message.tells {
                    message.tells = Tells::Nothing;
                    finish(ticket, Answer::Done(true));
                }
                return true;
            }
            Heard::Button(at) => at,
            Heard::Clicked => OPENED,
            Heard::Closed => CLOSED,
            Heard::Refused => REFUSED,
        };
        let (_, message) = self.0.swap_remove(at);
        if what == Heard::Clicked {
            turns::lead(&message.to);
        }
        message.tell(what != Heard::Refused, chosen);
        true
    }
}

#[cfg(any(feature = "desktop", target_family = "wasm"))]
impl Message {
    /// It was taken back, or another one has its place.
    pub fn gone(&self) {
        self.tell(true, CLOSED);
    }
}

#[cfg(all(test, feature = "desktop"))]
mod tests {
    use super::*;

    fn message(id: &str, tells: Tells) -> Message {
        Message {
            tells,
            id: id.to_owned(),
            title: String::new(),
            text: String::new(),
            buttons: Vec::new(),
            to: String::new(),
        }
    }

    #[test]
    fn each_is_told_of_once() {
        let mut open = Open::new();
        open.add(1, message("tea", Tells::Nothing));
        open.add(2, message("", Tells::Nothing));
        assert!(open.heard(1, Heard::Shown) && !open.heard(3, Heard::Shown));
        assert!(open.heard(2, Heard::Closed) && !open.heard(2, Heard::Closed));
        assert!(open.take("other").is_empty());
        assert_eq!(open.take("tea").len(), 1);
        assert!(!open.heard(1, Heard::Button(0)));
    }

    #[test]
    fn each_has_its_answer() {
        let asked = message("", Tells::Chosen(7));
        assert!(matches!(asked.answer(true, 1), Some((7, Answer::Other(_)))));
        let shown = message("", Tells::Shown(8));
        assert!(matches!(
            shown.answer(false, REFUSED),
            Some((8, Answer::Done(false)))
        ));
        assert!(message("", Tells::Nothing).answer(true, OPENED).is_none());
    }
}
