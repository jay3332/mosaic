//! What a player plays, and what is known about it.

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::mix::Facts;
use super::ring::Ring;
use crate::decode::Error;
use crate::source::Source;

/// One recording in the queue of a player.
#[derive(Clone, PartialEq, Debug)]
pub struct Track {
    /// A number that [`State`] says while this one is heard. The same one can be there more than once.
    pub id: u64,
    /// What is played.
    pub source: Source,
}

/// Why something can't be played.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Problem {
    /// There is no connection to where it is.
    Offline,
    /// There is nothing at this address.
    NotFound,
    /// It isn't a sound, or one that nobody here can decode.
    Unsupported,
    /// Something else, in words of the system.
    Failed(String),
}

impl From<Error> for Problem {
    fn from(error: Error) -> Self {
        match error {
            Error::Input(error) => match error.kind() {
                ErrorKind::NotFound => Self::NotFound,
                ErrorKind::NotConnected
                | ErrorKind::ConnectionRefused
                | ErrorKind::ConnectionReset
                | ErrorKind::ConnectionAborted
                | ErrorKind::HostUnreachable
                | ErrorKind::NetworkUnreachable
                | ErrorKind::NetworkDown
                | ErrorKind::TimedOut => Self::Offline,
                _ => Self::Failed(error.to_string()),
            },
            Error::Unknown | Error::Unsupported | Error::Damaged(_) => Self::Unsupported,
        }
    }
}

/// Where a player is.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct State {
    /// The track that is heard, or the last one after the end. Nothing before the first one.
    pub track: Option<u64>,
    /// The place in it.
    pub position: Duration,
    /// How long it is, if that is known.
    pub length: Option<Duration>,
    /// Whether nothing can be heard because there is no data yet.
    pub is_waiting: bool,
    /// Whether the last track is over.
    pub is_ended: bool,
    /// Why nothing goes on.
    pub problem: Option<Problem>,
}

/// From a frame of a ring on, this is heard.
#[derive(Clone, Debug)]
pub(super) struct Mark {
    pub frame: u64,
    pub what: What,
}

#[derive(Clone, Debug)]
pub(super) enum What {
    Track {
        /// Which of all tracks that have begun, because the same one can come twice.
        serial: u64,
        id: u64,
        /// Seconds from its beginning.
        from: f64,
        length: Option<f64>,
    },
    End,
    /// The track with this number can't be played, or no further.
    Problem {
        id: u64,
        at: f64,
        problem: Problem,
    },
}

/// What the feeder of a player tells the others.
pub(super) struct Shared {
    inner: Mutex<Inner>,
    facts: Arc<Facts>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

#[derive(Default)]
struct Inner {
    ring: Option<Arc<Ring>>,
    /// How many seconds of a track a frame of the ring is.
    second: f64,
    /// The last frame of the ring that reached the ear, as far as was told.
    heard: u64,
    marks: VecDeque<Mark>,
    /// Whether the ring is over although its sound isn't, because somewhere else is on its way.
    is_left: bool,
    /// Places that were asked for and aren't reached yet: how many, and the last.
    jumps: usize,
    jump: Duration,
    /// What was told last.
    told: Option<(u64, u8, bool)>,
}

impl Inner {
    /// The mark of this frame.
    fn mark(&self, frame: u64) -> Option<&Mark> {
        let mark = self.marks.iter().rev().find(|mark| mark.frame <= frame);
        mark.or(self.marks.front())
    }

    /// The frame that is heard now, if this many are on the way to the ear.
    ///
    /// It never goes back, although the latency changes a bit with each look, and all of it is heard soon after a pause.
    fn now(&mut self, latency: u64) -> Option<u64> {
        let ring = self.ring.as_ref()?;
        // In this order, or the first frames after a pause would count as heard at once.
        let sent = ring.sent();
        let heard = sent.saturating_sub(latency.saturating_sub(ring.quiet()));
        self.heard = self.heard.max(heard);
        Some(self.heard)
    }
}

/// What is heard, for the feeder.
pub(super) struct Heard {
    pub serial: u64,
    /// Seconds from the beginning of the track.
    pub at: f64,
    /// As many frames of the ring went to the device before.
    pub sent: u64,
    /// How many seconds of a track a frame of the ring is.
    pub second: f64,
}

impl Shared {
    pub fn new(facts: Arc<Facts>, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self {
            inner: Mutex::default(),
            facts,
            wake,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn latency(&self) -> u64 {
        u64::from(
            self.facts
                .latency
                .load(std::sync::atomic::Ordering::Relaxed),
        )
    }

    /// From now on, this ring is heard. Its first mark is added before anybody can look.
    pub fn begin(&self, ring: Arc<Ring>, second: f64, first: Mark) {
        let mut inner = self.lock();
        inner.ring = Some(ring);
        inner.is_left = false;
        inner.second = second;
        inner.heard = 0;
        inner.marks.clear();
        inner.marks.push_back(first);
    }

    /// Nothing will ever play.
    pub fn fail(&self, id: u64, problem: Problem) {
        let what = What::Problem {
            id,
            at: 0.0,
            problem,
        };
        self.begin(Arc::new(Ring::new(1, false)), 0.0, Mark { frame: 0, what });
        self.jumped(1);
    }

    pub fn mark(&self, mark: Mark) {
        self.lock().marks.push_back(mark);
    }

    /// Asks for a place, which is where the player is from now on, even if it takes a while.
    pub fn jump(&self, to: Duration) {
        let mut inner = self.lock();
        inner.jumps += 1;
        inner.jump = to;
    }

    /// So many places that were asked for are reached, or are in the past already.
    pub fn jumped(&self, count: usize) {
        let mut inner = self.lock();
        inner.jumps = inner.jumps.saturating_sub(count);
    }

    /// Nothing of the ring is heard any more, and it may take a while until the next begins.
    pub fn leave(&self) {
        self.lock().is_left = true;
        self.tell();
    }

    /// Which part of which track is read from the ring at the moment.
    pub fn heard(&self) -> Option<Heard> {
        let inner = self.lock();
        let frame = inner.ring.as_ref()?.sent();
        let mark = inner.mark(frame)?;
        let past = frame.saturating_sub(mark.frame) as f64 * inner.second;
        // At the end or at a problem, the last track is still the one.
        let marks = inner.marks.iter().filter(|m| m.frame <= mark.frame);
        marks.rev().find_map(|m| match m.what {
            What::Track { serial, from, .. } => Some(Heard {
                serial,
                at: from
                    + (mark.frame - m.frame) as f64 * inner.second
                    + past * f64::from(m.frame == mark.frame),
                sent: frame,
                second: inner.second,
            }),
            _ => None,
        })
    }

    /// How many frames are left until something else is heard than now.
    pub fn next_change(&self) -> Option<u64> {
        let latency = self.latency();
        let mut inner = self.lock();
        let heard = inner.now(latency)?;
        let next = inner
            .marks
            .iter()
            .map(|mark| mark.frame)
            .find(|frame| *frame > heard)?;
        Some(next - heard)
    }

    pub fn state(&self) -> State {
        let latency = self.latency();
        let mut inner = self.lock();
        let heard = inner.now(latency).unwrap_or(0);
        let Some(mark) = inner.mark(heard) else {
            return State {
                is_waiting: true,
                position: inner.jump,
                ..State::default()
            };
        };
        let length = |length: &Option<f64>| length.map(Duration::from_secs_f64);
        let mut state = match &mark.what {
            What::Track {
                id,
                from,
                length: all,
                ..
            } => {
                let at = from + heard.saturating_sub(mark.frame) as f64 * inner.second;
                let at = all.map_or(at, |all| at.min(all));
                let is_waiting = inner.ring.as_ref().is_some_and(|ring| !ring.is_ready());
                State {
                    track: Some(*id),
                    position: Duration::from_secs_f64(at.max(0.0)),
                    length: length(all),
                    is_waiting,
                    ..State::default()
                }
            }
            What::End => {
                let last = inner.marks.iter().rev().find_map(|mark| match &mark.what {
                    What::Track {
                        id, length: all, ..
                    } => Some((*id, length(all))),
                    _ => None,
                });
                let (id, length) = last.unzip();
                State {
                    track: id,
                    position: length.flatten().unwrap_or_default(),
                    length: length.flatten(),
                    is_ended: true,
                    ..State::default()
                }
            }
            What::Problem { id, at, problem } => State {
                track: Some(*id),
                position: Duration::from_secs_f64(at.max(0.0)),
                problem: Some(problem.clone()),
                ..State::default()
            },
        };
        if inner.jumps > 0 {
            state.position = inner.jump;
            state.is_ended = false;
        }
        state.is_waiting |= inner.is_left;
        state
    }

    /// Wakes the one who looks at the state, if there is something new besides the time.
    pub fn tell(&self) {
        let latency = self.latency();
        let mut inner = self.lock();
        let heard = inner.now(latency).unwrap_or(0);
        let now = inner.mark(heard).map(|mark| match &mark.what {
            What::Track { serial, length, .. } => (
                *serial,
                u8::from(length.is_some()),
                inner.is_left || !inner.ring.as_ref().is_some_and(|ring| ring.is_ready()),
            ),
            What::End => (u64::MAX, 2, false),
            What::Problem { .. } => (u64::MAX, 3, false),
        });
        if now != inner.told {
            inner.told = now;
            drop(inner);
            (self.wake)();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use super::*;

    #[test]
    fn the_place_stands_during_a_pause_and_never_goes_back() {
        let facts = Arc::new(Facts::default());
        let shared = Shared::new(Arc::clone(&facts), Arc::new(|| {}));
        let ring = Arc::new(Ring::new(1000, true));
        let what = What::Track {
            serial: 1,
            id: 1,
            from: 0.0,
            length: None,
        };
        // A frame is a second.
        shared.begin(Arc::clone(&ring), 1.0, Mark { frame: 0, what });
        ring.write(&[[0.0; 2]; 1000]);
        let place = |latency| {
            facts.latency.store(latency, Ordering::Relaxed);
            shared.state().position.as_secs()
        };
        ring.take(500, |_, _| {});
        assert_eq!(place(100), 400);
        // Every look at the clock gives a slightly different number.
        assert_eq!(place(103), 400);
        assert_eq!(place(99), 401);
        // The rest arrives after the pause has begun, and then the place stands.
        ring.add_quiet(60);
        assert_eq!(place(100), 460);
        ring.add_quiet(60);
        for latency in [100, 97, 103, 0] {
            assert_eq!(place(latency), 500);
        }
        // It goes on when the next frames arrive.
        ring.take(64, |_, _| {});
        assert_eq!(place(100), 500);
        ring.take(64, |_, _| {});
        assert_eq!(place(100), 528);
    }
}
