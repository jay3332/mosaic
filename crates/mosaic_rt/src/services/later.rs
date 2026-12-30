//! Messages at a time: `notifications.schedule` and `notifications.withdraw`, as far as the program has to show them itself.

#[cfg(feature = "terminal")]
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

#[cfg(feature = "terminal")]
use crate::ops::{Answer, Arrival, Scheduled, Ticket, arrive, work};

/// A message with its time.
#[derive(Debug)]
#[cfg_attr(
    not(any(feature = "desktop", feature = "terminal", target_family = "wasm")),
    allow(dead_code)
)]
pub(crate) struct Planned {
    /// The name that the program has given it.
    pub id: String,
    /// In ms since 1970.
    pub at: f64,
    pub title: String,
    pub text: String,
    /// The place in the program that a click opens, or empty.
    pub to: String,
}

/// Longest time until somebody looks again, in ms: a computer may sleep, and get another time.
#[cfg(any(feature = "desktop", feature = "terminal"))]
const LONGEST: f64 = 60_000.0;

/// Messages that wait for their time, and those that were shown, with what the system knows them by.
#[cfg(any(feature = "desktop", feature = "terminal"))]
pub(crate) struct Plans<N> {
    waiting: Vec<Planned>,
    shown: Vec<(String, N)>,
}

#[cfg(any(feature = "desktop", feature = "terminal"))]
impl<N> Plans<N> {
    pub const fn new() -> Self {
        Self {
            waiting: Vec::new(),
            shown: Vec::new(),
        }
    }

    pub fn add(&mut self, planned: Planned) {
        self.waiting.push(planned);
    }

    /// The first one whose time has come.
    pub fn take_due(&mut self, now: f64) -> Option<Planned> {
        // One at a time that is no number is never too early.
        let at = self
            .waiting
            .iter()
            .position(|one| one.at <= now || one.at.is_nan())?;
        Some(self.waiting.remove(at))
    }

    /// How long to wait until one may be due, in ms.
    pub fn wait(&self, now: f64) -> Option<f64> {
        let left = self.waiting.iter().map(|one| one.at - now);
        left.reduce(f64::min).map(|left| left.min(LONGEST))
    }

    pub fn was_shown(&mut self, id: String, number: N) {
        self.shown.push((id, number));
    }

    /// Forgets the message of this name, and says what is on the screen of it.
    pub fn take_back(&mut self, id: &str) -> Option<N> {
        self.waiting.retain(|one| one.id != id);
        let at = self.shown.iter().position(|(other, _)| other == id)?;
        Some(self.shown.swap_remove(at).1)
    }
}

/// Those of a program in a terminal. A thread shows them.
#[cfg(feature = "terminal")]
static PLANS: Mutex<Plans<u32>> = Mutex::new(Plans::new());
#[cfg(feature = "terminal")]
static CHANGED: Condvar = Condvar::new();

#[cfg(feature = "terminal")]
fn plans() -> MutexGuard<'static, Plans<u32>> {
    PLANS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `notifications.schedule` in a terminal.
#[cfg(feature = "terminal")]
pub(crate) fn plan(ticket: Ticket, planned: Planned) {
    static HAS_THREAD: std::sync::Once = std::sync::Once::new();
    // SAFETY: the program has a C string there.
    let app = crate::runtime::with(|rt| unsafe { crate::abi::c_text(rt.app.title) });
    withdraw(&planned.id);
    let id = planned.id.clone();
    plans().add(planned);
    CHANGED.notify_all();
    work("notifications", move || {
        let is_possible = super::tell::is_there();
        let who = if is_possible {
            Scheduled::WhileRunning
        } else {
            Scheduled::Refused
        };
        arrive(Arrival::Answer(ticket, Answer::Scheduled(who)));
        if is_possible {
            HAS_THREAD.call_once(|| work("notifications", move || show_all(app)));
        } else {
            plans().take_back(&id);
        }
    });
}

/// Questions that wait for an answer in a terminal, with their names. Nobody hears of a click there.
#[cfg(feature = "terminal")]
static ASKED: Mutex<Vec<(String, Ticket)>> = Mutex::new(Vec::new());

#[cfg(feature = "terminal")]
fn asked() -> MutexGuard<'static, Vec<(String, Ticket)>> {
    ASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `notifications.ask` in a terminal: the message is shown, and the call waits until another one takes its place.
#[cfg(feature = "terminal")]
pub(crate) fn ask(ticket: Ticket, id: String, title: String, text: String) {
    // SAFETY: the program has a C string there.
    let app = crate::runtime::with(|rt| unsafe { crate::abi::c_text(rt.app.title) });
    if !id.is_empty() {
        withdraw(&id);
        asked().push((id.clone(), ticket));
    }
    work("notifications", move || {
        match super::tell::show(app, &title, &text) {
            Some(number) if !id.is_empty() => plans().was_shown(id, number),
            Some(_) => {}
            None => {
                let answer = super::messages::chosen(super::messages::REFUSED);
                arrive(Arrival::Answer(ticket, answer));
            }
        }
    });
}

/// `notifications.withdraw` in a terminal.
#[cfg(feature = "terminal")]
pub(crate) fn withdraw(id: &str) {
    let is_it = |(other, _): &mut (String, Ticket)| other == id;
    for (_, ticket) in asked().extract_if(.., is_it) {
        let answer = super::messages::chosen(super::messages::CLOSED);
        arrive(Arrival::Answer(ticket, answer));
    }
    if let Some(number) = plans().take_back(id) {
        work("notifications", move || super::tell::take_back(number));
    }
}

/// Shows each at its time, as long as the program runs.
#[cfg(feature = "terminal")]
fn show_all(app: &str) {
    let mut all = plans();
    loop {
        let now = super::clock::since_1970();
        if let Some(planned) = all.take_due(now) {
            // The service may take a while, and the program goes on meanwhile.
            drop(all);
            let number = super::tell::show(app, &planned.title, &planned.text);
            all = plans();
            if let Some(number) = number {
                all.was_shown(planned.id, number);
            }
            continue;
        }
        let ms = all.wait(now).unwrap_or(LONGEST).max(1.0);
        let time = std::time::Duration::from_secs_f64(ms / 1000.0);
        let woken = CHANGED.wait_timeout(all, time);
        all = woken.unwrap_or_else(PoisonError::into_inner).0;
    }
}

#[cfg(all(test, any(feature = "desktop", feature = "terminal")))]
mod tests {
    use super::*;

    fn planned(id: &str, at: f64) -> Planned {
        Planned {
            id: id.to_owned(),
            at,
            title: String::new(),
            text: String::new(),
            to: String::new(),
        }
    }

    #[test]
    fn each_has_its_time() {
        let mut plans = Plans::new();
        assert_eq!(plans.wait(0.0), None);
        plans.add(planned("b", 500_000.0));
        plans.add(planned("a", 1000.0));
        assert_eq!(
            (plans.wait(0.0), plans.wait(300.0)),
            (Some(1000.0), Some(700.0))
        );
        assert!(plans.take_due(999.0).is_none());
        assert_eq!(plans.take_due(1000.0).unwrap().id, "a");
        plans.was_shown("a".to_owned(), 7);
        assert_eq!(plans.wait(0.0), Some(LONGEST));
        assert_eq!(
            (plans.take_back("a"), plans.take_back("a")),
            (Some(7), None)
        );
        assert_eq!(plans.take_back("b"), None);
        assert!(plans.take_due(f64::INFINITY).is_none());
        plans.add(planned("c", f64::NAN));
        assert_eq!(plans.take_due(0.0).unwrap().id, "c");
    }
}
