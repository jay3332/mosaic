//! What the program and the part for each system both use: who is there, what the program has heard of, and who waits for the next news.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::{Axes, Kind, News, Tell, system};

/// How long somebody may still look at the gamepads when nobody waits. A program asks again after each answer, and this must not end in between.
const LINGER: Duration = Duration::from_millis(500);

/// A gamepad as the system has it.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Pad {
    pub name: String,
    pub kind: Kind,
    pub can_rumble: bool,
    pub axes: Axes,
}

/// One that the program has heard of.
struct Known {
    device: u64,
    held: u32,
    /// Where the left stick points: 17 to 20, or 0.
    points: u32,
}

/// What a motor is asked for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Shake {
    /// The number that the system's part has given the gamepad.
    pub device: u64,
    pub strong: f64,
    pub weak: f64,
    pub ms: f64,
}

type IsOver = Box<dyn Fn() -> bool + Send>;

#[derive(Default)]
struct State {
    /// Those that are there, by the number that the system's part gives them.
    here: BTreeMap<u64, Pad>,
    known: BTreeMap<i32, Known>,
    news: VecDeque<News>,
    asked: Option<(u64, IsOver)>,
    /// When somebody has waited last.
    asked_at: Option<Instant>,
    /// Something of the system looks at the gamepads.
    is_looking: bool,
    shakes: Vec<Shake>,
}

impl State {
    /// Whether anybody still wants to know. A question that nobody waits for any more is forgotten.
    fn is_wanted(&mut self) -> bool {
        if let Some((_, is_over)) = &self.asked {
            if !is_over() {
                self.asked_at = Some(Instant::now());
                return true;
            }
            self.asked = None;
        }
        self.asked_at.is_some_and(|at| at.elapsed() < LINGER)
    }

    /// Notes what is different from what the program has heard.
    fn compare(&mut self) {
        let (here, news) = (&self.here, &mut self.news);
        self.known.retain(|pad, known| {
            let is_here = here.contains_key(&known.device);
            if !is_here {
                news.push_back(News::Gone(*pad));
            }
            is_here
        });
        for (device, pad) in here {
            let number = self.known.iter().find(|(_, known)| known.device == *device);
            let number = if let Some((number, _)) = number {
                *number
            } else {
                let free = (1..).find(|number| !self.known.contains_key(number));
                let number = free.unwrap_or(i32::MAX);
                let (held, points) = (0, 0);
                let known = Known {
                    device: *device,
                    held,
                    points,
                };
                self.known.insert(number, known);
                news.push_back(News::Came {
                    pad: number,
                    kind: pad.kind,
                    name: pad.name.clone(),
                    can_rumble: pad.can_rumble,
                });
                number
            };
            let Some(known) = self.known.get_mut(&number) else {
                continue;
            };
            let Axes { sticks, held, .. } = pad.axes;
            for button in 0..17 {
                if (known.held ^ held) >> button & 1 != 0 {
                    news.push_back(if held >> button & 1 != 0 {
                        News::Down(number, button)
                    } else {
                        News::Up(number, button)
                    });
                }
            }
            let points = points_to(sticks[0], sticks[1], known.points);
            if points != known.points {
                if known.points != 0 {
                    news.push_back(News::Up(number, known.points as i32));
                }
                if points != 0 {
                    news.push_back(News::Down(number, points as i32));
                }
            }
            (known.held, known.points) = (held, points);
        }
    }

    /// The next news with the key of who waits for it.
    fn answer(&mut self) -> Option<(u64, News)> {
        if self.news.is_empty() || !self.is_wanted() {
            return None;
        }
        let (key, _) = self.asked.take()?;
        Some((key, self.news.pop_front()?))
    }
}

/// Where the left stick points: 17 to 20 for up, down, left and right, or 0. It has to come back a little further before it doesn't.
pub(crate) fn points_to(x: f64, y: f64, before: u32) -> u32 {
    let (across, along) = (x.abs(), y.abs());
    if across.max(along) < if before == 0 { 0.5 } else { 0.4 } {
        0
    } else if across > along {
        if x < 0.0 { 19 } else { 20 }
    } else if y < 0.0 {
        17
    } else {
        18
    }
}

/// `held` with both triggers, which count from the half on.
pub(crate) fn with_triggers(held: u32, triggers: [f64; 2]) -> u32 {
    let pulled = |at: usize| u32::from(triggers[at] >= 0.5) << (6 + at);
    held & !(0b11 << 6) | pulled(0) | pulled(1)
}

pub(crate) struct Desk {
    tell: Tell,
    state: Mutex<State>,
    /// How the system's part is woken.
    pub bell: system::Bell,
}

impl Desk {
    pub fn new(tell: Tell) -> Self {
        Self {
            tell,
            state: Mutex::default(),
            bell: system::Bell::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes something, and then gives an answer if there is one.
    fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let mut state = self.state();
        let result = f(&mut state);
        let answer = state.answer();
        // Whoever is told may ask at once.
        drop(state);
        if let Some((key, news)) = answer {
            (self.tell)(key, news);
        }
        result
    }

    /// Somebody waits. True if the system's part has to begin.
    pub fn ask(&self, key: u64, is_over: IsOver) -> bool {
        self.with(|state| {
            state.asked = Some((key, is_over));
            // What has changed while nobody asked.
            state.compare();
            !std::mem::replace(&mut state.is_looking, true)
        })
    }

    pub fn give_up(&self, key: u64) {
        let mut state = self.state();
        state.asked.take_if(|(other, _)| *other == key);
    }

    /// Whether the system's part goes on. When it doesn't, the next question begins it again.
    pub fn goes_on(&self) -> bool {
        let mut state = self.state();
        state.is_looking = state.is_wanted();
        state.is_looking
    }

    /// Those that are there now, and only those.
    pub fn found(&self, here: BTreeMap<u64, Pad>) {
        self.with(|state| {
            state.here = here;
            if state.is_wanted() {
                state.compare();
            }
        });
    }

    /// One is held differently.
    pub fn moved(&self, device: u64, axes: Axes) {
        self.with(|state| {
            let Some(pad) = state.here.get_mut(&device) else {
                return;
            };
            if pad.axes != axes {
                pad.axes = axes;
                if state.is_wanted() {
                    state.compare();
                }
            }
        });
    }

    /// Why there are none.
    pub fn failed(&self, why: News) {
        self.with(|state| state.news.push_back(why));
    }

    pub fn axes(&self, pad: i32) -> Axes {
        let state = self.state();
        let device = state.known.get(&pad).map(|known| known.device);
        let pad = device.and_then(|device| state.here.get(&device));
        pad.map_or_else(Axes::default, |pad| pad.axes)
    }

    pub fn shake(&self, pad: i32, strong: f64, weak: f64, ms: f64) {
        let mut state = self.state();
        let Some(device) = state.known.get(&pad).map(|known| known.device) else {
            return;
        };
        if state.is_looking && state.here.get(&device).is_some_and(|pad| pad.can_rumble) {
            state.shakes.push(Shake {
                device,
                strong,
                weak,
                ms,
            });
            drop(state);
            self.bell.ring();
        }
    }

    /// What the motors are asked for.
    pub fn shakes(&self) -> Vec<Shake> {
        std::mem::take(&mut self.state().shakes)
    }
}
