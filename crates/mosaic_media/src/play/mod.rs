//! Playing: short sounds at once, long ones bit by bit.
//!
//! Four kinds of threads work together, and none of them waits for another that could be slow:
//!
//! - The one that paints has a [`Sound`] and [`Player`]s. They only send messages, and look at numbers.
//! - The engine opens devices, loads short sounds, and tells the mixer what to do. It sleeps while nothing plays.
//! - Each player has a feeder, which decodes ahead: it may wait for the disk or the network.
//! - The one of the device mixes. It never waits for anybody.

mod clip;
mod clock;
mod engine;
mod feed;
mod mix;
mod player;
mod resample;
mod ring;
mod stretch;
mod track;

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::output::Output;
use crate::source::Source;
use crate::threads::{self, Sender, channel};
use engine::{Engine, Message, Wanted};
use mix::Facts;
pub use player::Player;
pub use track::{Problem, State, Track};

/// One sample for the left ear and one for the right.
pub type Frame = [f32; 2];

/// The nearest number between these two, and the smaller one for what isn't a number.
///
/// `clamp` would bring in all that is needed to print a number, for when the two are the wrong way round.
fn within(value: f32, least: f32, most: f32) -> f32 {
    value.max(least).min(most)
}

/// How a short sound is played.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct How {
    /// From 0 to 1.
    pub volume: f32,
    /// 1 as it is. Unlike the speed of a player, this changes the pitch too.
    pub speed: f32,
    /// From -1 for the left to 1 for the right.
    pub side: f32,
    /// When it begins, or nothing for at once. Begin a row of sounds half a second ahead, because the device may have to be opened first.
    ///
    /// It is the moment when the device gets the sound. How long it takes from there to the ear can't be asked for yet, which only programs with a
    /// picture to the beat need.
    ///
    /// It is heard when it would be if it had been played at this moment without one, so a bit later than what is on the
    /// screen then: 30 ms over the loudspeakers of a computer, and 0.2 s in headphones without a wire. The distance between
    /// two sounds is exact, by the clock of the device. For that, each has to be asked for a few hundredths of a second
    /// before its moment, and the first one after a silence half a second, because the device has to be opened. A sound that
    /// can't begin within 200 ms after its moment is left out.
    pub at: Option<Instant>,
}

impl Default for How {
    fn default() -> Self {
        Self {
            volume: 1.0,
            speed: 1.0,
            side: 0.0,
            at: None,
        }
    }
}

/// The number of a short sound that was played, to end it with [`Sound::stop`]. No two are the same.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Playing(pub u64);

/// The next number for a short sound.
static PLAYING: AtomicU64 = AtomicU64::new(0);

/// The sound of a program. Nothing is opened before something plays.
#[derive(Clone)]
pub struct Sound {
    engine: Arc<Sender<Message>>,
    facts: Arc<Facts>,
}

impl fmt::Debug for Sound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sound").finish_non_exhaustive()
    }
}

impl Sound {
    /// `name` is what the system shows where the volume of each program can be changed.
    pub fn new(name: &str, output: Output) -> Self {
        let (engine, messages) = channel();
        let engine = Arc::new(engine);
        if let Output::Memory(memory) = &output {
            let engine = Arc::downgrade(&engine);
            memory.on_settle(move |limit| {
                // Once to all players, and once more because they may have asked the engine for something.
                for _ in 0..2 {
                    let (done, wait) = channel();
                    if let Some(engine) = engine.upgrade()
                        && engine.send(Message::Settle(done))
                    {
                        // Nobody sends anything: everybody drops what it got.
                        let _ = wait.receive(Some(limit));
                    }
                }
            });
        }
        let facts = Arc::new(Facts::default());
        let (name, shared) = (name.to_owned(), Arc::clone(&facts));
        // Without threads there is no sound, but the program goes on.
        let run = move || Engine::new(name, output, shared).run(&messages);
        let _ = threads::begin("sound", Box::new(run));
        Self { engine, facts }
    }

    /// Plays a short sound, also while others are heard. At most 32 sound at once: then the oldest ends. If this one can't be
    /// heard within 200 ms, it is left out, because a late click is worse than none. Up to 500 ms that the device takes to
    /// open don't count.
    ///
    /// With [`How::at`] it begins at its moment. Those that wait for theirs don't count among the 32. At most 128 may wait for
    /// the same second.
    pub fn play(&self, source: &Source, how: How) -> Playing {
        let playing = Playing(PLAYING.fetch_add(1, Ordering::Relaxed));
        let message = Message::Play {
            source: source.clone(),
            wanted: Some(Wanted {
                playing,
                how,
                asked: Instant::now(),
            }),
            back: (*self.engine).clone(),
        };
        self.engine.send(message);
        playing
    }

    /// Ends a short sound, which gets softer for as long as `fade`, but for at least 10 ms, or it would crack. One that waits
    /// for its moment or is still being loaded isn't heard at all. If it is over, nothing happens.
    pub fn stop(&self, playing: Playing, fade: Duration) {
        self.engine.send(Message::Stop { playing, fade });
    }

    /// Loads a short sound, so that nothing has to be read when it is played.
    pub fn prepare(&self, source: &Source) {
        let message = Message::Play {
            source: source.clone(),
            wanted: None,
            back: (*self.engine).clone(),
        };
        self.engine.send(message);
    }

    /// How loud all short sounds are, from 0 to 1.
    pub fn set_volume(&self, volume: f32) {
        self.engine
            .send(Message::ClipVolume(within(volume, 0.0, 1.0)));
    }

    /// A player for long recordings. `wake` is called from another thread whenever there is something new in its
    /// [`Player::state`].
    pub fn player(&self, wake: impl Fn() + Send + Sync + 'static) -> Player {
        Player::new(
            Arc::clone(&self.engine),
            Arc::clone(&self.facts),
            Arc::new(wake),
        )
    }
}
