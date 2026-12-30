//! Waiting until something is there: `wait text "Saved"`, `wait gone "Loading"`, `wait idle`.
//!
//! Whoever runs the program lets time pass, and asks a [`Lookout`] from time to time whether that is enough.
//!
//! # What idle means
//!
//! No request is without an answer, nothing moves that will come to rest, and no timer is due before the time is over. Some programs
//! never get there, so nobody waits for these, but whoever waits hears of them:
//!
//! - what moves for ever, like a spinner,
//! - a timer or a frame in code that never comes to its end, like a clock: `while true { await clock.sleep(1s) }`,
//! - a timer that is due after the time is over, unless its code has come back to it while somebody waited,
//! - `http.subscribe`, with its requests and its pauses, `location.follow`, and a socket: they are there as long as the program wants. `http.events` isn't one of them,
//!   because it asks once and the answer has an end.
//!
//! Code that can end is waited for, also if it goes on for long, like `while is_running { … }`. Scroll bars that are about to go away
//! go on until they are gone. A caret that blinks is nothing that goes on, and a program that listens isn't busy: for changes of a file, for
//! messages, for a gamepad, or for the network to come back. Nor is one that keeps the screen on.

use std::collections::HashMap;
use std::fmt;

use mosaic_base::Span;
use mosaic_scene::NodeId;

use super::action::quoted;
use super::credentials::without_secrets;
use super::session::Session;
use crate::Trap;
use crate::runtime::{Awaits, Open};
use crate::testing;

/// What somebody waits for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Awaited {
    /// `idle`: nothing goes on by itself any more.
    Idle,
    /// `text "Saved"`: a view that people can see or hear has this in it.
    Text(String),
    /// `gone "Loading"`: none has it any more.
    Gone(String),
}

impl Awaited {
    /// How long it may take if nobody says anything else, in ms.
    pub const USUAL: f64 = 10_000.0;
}

impl fmt::Display for Awaited {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Idle => f.write_str("idle"),
            Self::Text(text) => write!(f, "text {}", quoted(text)),
            Self::Gone(text) => write!(f, "gone {}", quoted(text)),
        }
    }
}

/// What came of waiting.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Waited {
    /// How long it took, in ms.
    pub time: f64,
    /// It is as somebody wanted it.
    pub came: bool,
    /// The view that says the text, unless only several say it together.
    pub view: Option<NodeId>,
    /// What still goes on in the program, or will.
    pub going: Vec<Going>,
}

/// Something that goes on by itself in a program, or will.
#[derive(Clone, Debug, PartialEq)]
pub struct Going {
    /// What it is.
    pub what: Goes,
    /// Where the code waits for it. After that come the calls that wait for this one, from the inside to the outside.
    pub places: Vec<Span>,
    /// In how many ms it comes, if that is known.
    pub due: Option<f64>,
    /// How many ms there are between two of them.
    pub every: Option<f64>,
    /// How often it has come back since somebody waits.
    pub times: u32,
    /// It has no end.
    pub is_endless: bool,
    /// How many are just like this one.
    pub count: usize,
}

/// See [`Going`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goes {
    /// `clock.sleep(1s)`
    Timer,
    /// `clock.frame()`
    Frames,
    /// The answer to what the program has asked for with this number.
    Answer(u64),
    /// Code that runs in the background.
    Work,
    /// A view in this window.
    Motion(u32, NodeId),
    /// A hint appears, or a press has been a long one, if the pointer stays where it is.
    Pointer,
    /// Something was changed that isn't on the window yet.
    Change,
}

/// Whoever waits looks at this together with the program.
#[derive(Clone, Copy, Debug, Default)]
pub struct Beside {
    /// So many pictures are on their way, which the program doesn't know.
    pub pictures: usize,
}

/// Finds out when something is there. The times are those of whoever asks, in ms, and only have to go on like those of the program.
#[derive(Clone, Debug)]
pub struct Lookout {
    what: Awaited,
    began: f64,
    /// When it is over in any case.
    end: f64,
    /// It is over as soon as nothing is left that could bring it.
    gives_up: bool,
    /// Nobody answers what the program asks for, and nobody else uses it.
    is_alone: bool,
    /// Code that has waited at a place, by its instance.
    known: HashMap<(usize, Vec<Span>), Rounds>,
    /// Since when nothing goes on.
    quiet: Option<f64>,
    /// Nobody looks again before that, and whether somebody wanted to.
    look_at: f64,
    was_early: bool,
}

/// How often code has come back to a place.
#[derive(Clone, Debug)]
struct Rounds {
    /// The last wait. Later ones have larger numbers.
    last: u64,
    times: u32,
}

/// So long nothing may happen before somebody gives up on a program that others use, too: they may be about to do something.
const QUIET: f64 = 1000.0;

/// The time between two looks, and how much longer it is for each item of the window. Looking takes a twentieth of the time at most.
const PAUSE: f64 = 8.0;
const FOR_AN_ITEM: f64 = 0.005;

/// The time between two pictures on most displays.
const FRAME: f64 = 1000.0 / 60.0;

impl Lookout {
    /// Begins at the time `now`, and takes `within` ms at most. If it `gives_up`, it takes less when nothing is left that could bring what
    /// is awaited.
    pub fn new(what: Awaited, now: f64, within: f64, gives_up: bool) -> Self {
        Self {
            what,
            began: now,
            end: now + within,
            gives_up,
            is_alone: false,
            known: HashMap::new(),
            quiet: None,
            look_at: now,
            was_early: false,
        }
    }

    /// For a program that nobody else uses, and that never gets an answer from outside, as on a stage.
    pub fn alone(self) -> Self {
        Self {
            is_alone: true,
            ..self
        }
    }

    /// When it has to look again, even if nothing happens.
    pub fn next(&self) -> f64 {
        let quiet = self.quiet.filter(|_| self.gives_up);
        let quiet = quiet.map_or(self.end, |since| since + QUIET);
        let early = match self.was_early {
            true => self.look_at,
            false => self.end,
        };
        self.end.min(quiet).min(early)
    }

    /// Whether [`look`](Self::look) does anything now. Everything on the window should have its place then.
    pub fn is_due(&self, now: f64) -> bool {
        now >= self.look_at.min(self.end)
    }

    /// Another version of the program goes on now.
    pub fn anew(&mut self) {
        self.known.clear();
    }

    /// What came of it, if it is over. Call it after everything that happens.
    pub fn look(&mut self, session: &mut Session, now: f64, beside: Beside) -> Option<Waited> {
        let time = now - self.began;
        if session.stopped().is_some() {
            return Some(Waited {
                time,
                ..Waited::default()
            });
        }
        self.was_early = !self.is_due(now);
        if self.was_early {
            return None;
        }
        let is_over = now >= self.end;
        let (going, listens) = self.going(session);
        let is_quiet = beside.pictures == 0 && !listens && !going.iter().any(Going::does_something);
        self.quiet = is_quiet.then(|| self.quiet.unwrap_or(now));
        self.look_at = now + PAUSE;
        // Nobody finds out what a password is by waiting for it.
        let secrets = session.secrets();
        let mut find = |text: &str| {
            let said = testing::says(session.scene(), text, &|said| {
                without_secrets(&secrets, said)
            });
            self.look_at += said.looked_at as f64 * FOR_AN_ITEM;
            said
        };
        let (came, view) = match &self.what {
            Awaited::Idle => {
                let is_busy = going.iter().any(|one| self.waits_for(one, now));
                (beside.pictures == 0 && !is_busy, None)
            }
            Awaited::Text(text) => {
                let said = find(text);
                (said.is_there, said.view)
            }
            Awaited::Gone(text) => {
                let said = find(text);
                (!said.is_there, said.view)
            }
        };
        let is_hopeless = match self.is_alone {
            true => !going.iter().any(Going::may_bring),
            false => {
                let is_long = |since: f64| now - since >= QUIET;
                self.gives_up && self.quiet.is_some_and(is_long)
            }
        };
        (came || is_over || is_hopeless).then_some(Waited {
            time,
            came,
            view,
            going,
        })
    }

    /// Whether somebody who waits for nothing to go on waits for this.
    fn waits_for(&self, one: &Going, now: f64) -> bool {
        let comes = !(self.is_alone && matches!(one.what, Goes::Answer(_)));
        let is_soon = one.due.is_none_or(|due| now + due <= self.end);
        comes && !one.is_endless && (is_soon || one.times > 0)
    }

    /// What goes on, and whether code waits for changes outside.
    fn going(&mut self, session: &mut Session) -> (Vec<Going>, bool) {
        let now = session.now();
        let mut all: Vec<Going> = Vec::new();
        let mut add = |new: Going| {
            // A thousand rows may each have the same timer.
            let same = all.iter_mut().rev().take(8).find(|one| {
                let is_same = match (one.what, new.what) {
                    (Goes::Answer(_), _) => false,
                    (Goes::Motion(a, _), Goes::Motion(b, _)) => a == b,
                    (a, b) => a == b,
                };
                is_same && one.places == new.places && one.is_endless == new.is_endless
            });
            match same {
                Some(same) => {
                    same.count += 1;
                    same.times = same.times.max(new.times);
                    same.due = [same.due, new.due].into_iter().flatten().reduce(f64::min);
                }
                None => all.push(new),
            }
        };
        let mut listens = false;
        for open in session.open() {
            let what = match open.what {
                Awaits::Time { .. } => Goes::Timer,
                Awaits::Frame(_) => Goes::Frames,
                Awaits::Answer(number) => Goes::Answer(number),
                Awaits::Work(_) => Goes::Work,
                Awaits::Change(_) => {
                    listens = true;
                    continue;
                }
            };
            let (due, every) = match open.what {
                Awaits::Time { due, since, .. } => (Some((due - now).max(0.0)), Some(due - since)),
                _ => (None, None),
            };
            add(Going {
                what,
                is_endless: open.is_endless,
                times: self.count(&open),
                places: open.places,
                due,
                every,
                count: 1,
            });
        }
        let window = session.window();
        for number in session.windows() {
            session.use_window(number);
            let scene = session.scene();
            let plain = |what: Goes, is_endless: bool, due: Option<f64>| Going {
                what,
                places: Vec::new(),
                due,
                every: None,
                times: 0,
                is_endless,
                count: 1,
            };
            let moves = scene.in_motion();
            for (views, is_endless) in [(moves.ending, false), (moves.endless, true)] {
                let views = views.into_iter();
                views.for_each(|view| add(plain(Goes::Motion(number, view), is_endless, None)));
            }
            if let Some(due) = scene.next_for_pointer() {
                add(plain(Goes::Pointer, false, Some((due - now).max(0.0))));
            }
            if scene.is_behind() {
                add(plain(Goes::Change, false, None));
            }
        }
        session.use_window(window);
        (all, listens)
    }

    /// Counts how often code has come back to where it waits.
    fn count(&mut self, open: &Open) -> u32 {
        let number = match open.what {
            Awaits::Time { number, .. } => number,
            // Later ones have more bits.
            Awaits::Frame(since) => since.max(0.0).to_bits(),
            Awaits::Answer(_) | Awaits::Work(_) | Awaits::Change(_) => return 0,
        };
        let place = (open.instance, open.places.clone());
        let known = self.known.entry(place).or_insert(Rounds {
            last: number,
            times: 0,
        });
        // Several can wait at the same place from the start, and only one that is new has come back.
        if number > known.last {
            known.last = number;
            known.times += 1;
        }
        known.times
    }
}

impl Going {
    /// Whether it can change what is on the window at all.
    fn does_something(&self) -> bool {
        !(self.is_endless && matches!(self.what, Goes::Motion(..)))
    }

    /// Whether it can bring something in a program that never gets an answer.
    fn may_bring(&self) -> bool {
        self.does_something() && !matches!(self.what, Goes::Answer(_))
    }
}

impl Session {
    /// Everything that code waits for: times, frames and answers.
    pub fn open(&mut self) -> Vec<Open> {
        self.runtime().awaited()
    }

    /// Lets time pass until something is there, or can't come any more. The program is [alone](Lookout::alone), and `lookout` begins at
    /// its time.
    pub fn wait_for(&mut self, lookout: Lookout, beside: Beside) -> Waited {
        let mut lookout = lookout.alone();
        loop {
            let now = self.now();
            if let Some(waited) = lookout.look(self, now, beside) {
                return waited;
            }
            let next = self
                .next()
                .map_or(lookout.next(), |next| next.min(lookout.next()));
            let next = next.max(now + FRAME).min(lookout.end);
            // Whether the program has stopped is in the next look.
            let _ = self.pass(next - now);
        }
    }

    /// The same for an action.
    pub(super) fn wait_until(&mut self, what: &Awaited, within: Option<f64>) -> Result<(), Trap> {
        let time = within.unwrap_or(Awaited::USUAL);
        let lookout = Lookout::new(what.clone(), self.now(), time, within.is_none());
        let waited = self.wait_for(lookout, Beside::default());
        if waited.came {
            return Ok(());
        }
        if let Some(stop) = self.stopped() {
            return Err(stop.clone());
        }
        let after = super::action::time(waited.time);
        let message = match what {
            Awaited::Idle => format!("the program isn't idle after {after}"),
            Awaited::Text(text) => format!("nothing says {} after {after}", quoted(text)),
            Awaited::Gone(text) => format!("something still says {} after {after}", quoted(text)),
        };
        Err(Trap::new(crate::Code::TestNotFound, message))
    }
}
