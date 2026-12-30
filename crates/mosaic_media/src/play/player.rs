//! What the thread that paints has of a player.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use super::engine::Message;
use super::feed::{Feeder, Order};
use super::mix::{Command, Facts};
use super::track::{Problem, Shared, State, Track};
use super::within;
use crate::threads::{self, Sender, channel};

/// Plays long recordings, one after the other and without a gap. No function waits for anything.
pub struct Player {
    engine: Arc<Sender<Message>>,
    facts: Arc<Facts>,
    wake: Arc<dyn Fn() + Send + Sync>,
    current: Option<Current>,
    is_running: bool,
    volume: f32,
    speed: f64,
}

/// What plays now. Another beginning gets another feeder, because the old one may be waiting for the network.
struct Current {
    lane: u64,
    orders: Option<Sender<Order>>,
    shared: Arc<Shared>,
}

impl fmt::Debug for Player {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Player")
            .field("state", &self.state())
            .finish_non_exhaustive()
    }
}

/// The next number for something that plays.
static LANE: AtomicU64 = AtomicU64::new(0);

impl Player {
    pub(super) fn new(
        engine: Arc<Sender<Message>>,
        facts: Arc<Facts>,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            engine,
            facts,
            wake,
            current: None,
            is_running: false,
            volume: 1.0,
            speed: 1.0,
        }
    }

    /// Plays this from here on, instead of everything before.
    pub fn play(&mut self, track: Track, from: Duration) {
        self.stop();
        let lane = LANE.fetch_add(1, Ordering::Relaxed);
        let shared = Arc::new(Shared::new(Arc::clone(&self.facts), Arc::clone(&self.wake)));
        let (orders, inbox) = channel();
        let begin = Message::Begin {
            lane,
            orders: orders.clone(),
            shared: Arc::clone(&shared),
        };
        self.engine.send(begin);
        shared.jump(from);
        let feeder = Feeder::new(
            lane,
            inbox,
            (*self.engine).clone(),
            Arc::clone(&shared),
            track.clone(),
            from,
            self.speed,
        );
        let is_there = threads::begin("music", Box::new(move || feeder.run())).is_some();
        if !is_there {
            shared.fail(
                track.id,
                Problem::Failed("There are too many threads".to_owned()),
            );
        }
        self.current = Some(Current {
            lane,
            orders: is_there.then_some(orders),
            shared,
        });
        self.tell_volume();
        self.set_running(true);
    }

    /// What comes after the track that is heard now, instead of what was to come before.
    pub fn follow(&mut self, tracks: Vec<Track>) {
        self.order(Order::Follow(tracks));
    }

    /// Holds the sound. The place stays.
    pub fn pause(&mut self) {
        self.set_running(false);
    }

    /// Goes on. After a problem it tries again, and after the end the last track begins again.
    pub fn resume(&mut self) {
        self.set_running(true);
    }

    /// Goes to a place in the track that is heard now. If it isn't that long, to its end.
    ///
    /// After the end, it doesn't begin to play again by itself.
    pub fn seek(&mut self, to: Duration) {
        self.is_running = self.is_running();
        if let Some(current) = &self.current {
            current.shared.jump(to);
        }
        self.order(Order::Seek(to));
    }

    /// How fast it plays, from 0.25 to 4. The pitch stays.
    pub fn set_speed(&mut self, speed: f64) {
        let speed = if speed.is_finite() {
            speed.clamp(0.25, 4.0)
        } else {
            1.0
        };
        if speed != self.speed {
            self.speed = speed;
            self.order(Order::Speed(speed));
        }
    }

    /// How loud it is, from 0 to 1.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = within(volume, 0.0, 1.0);
        self.tell_volume();
    }

    /// Ends the sound and forgets the queue.
    pub fn stop(&mut self) {
        if let Some(current) = self.current.take() {
            self.engine.send(Message::End { lane: current.lane });
        }
        self.is_running = false;
    }

    /// Whether it plays, or would if it could. After the end and after a problem it doesn't.
    pub fn is_running(&self) -> bool {
        let state = self.current.as_ref().map(|current| current.shared.state());
        self.is_running && state.is_some_and(|state| !state.is_ended && state.problem.is_none())
    }

    /// Where it is.
    pub fn state(&self) -> State {
        let state = self.current.as_ref().map(|current| current.shared.state());
        state.unwrap_or_default()
    }

    /// Where the sound of a track is, for whoever shows the pictures of it. 0 as long as another one is heard.
    #[cfg(feature = "picture")]
    pub(crate) fn place_of(&self, id: u64) -> impl Fn() -> Duration + Send + use<> {
        let shared = self
            .current
            .as_ref()
            .map(|current| Arc::clone(&current.shared));
        move || {
            let state = shared.as_ref().map(|shared| shared.state());
            state
                .filter(|state| state.track == Some(id))
                .map_or(Duration::ZERO, |state| state.position)
        }
    }

    fn order(&self, order: Order) {
        if let Some(orders) = self
            .current
            .as_ref()
            .and_then(|current| current.orders.as_ref())
        {
            orders.send(order);
        }
    }

    fn set_running(&mut self, is_running: bool) {
        let Some(current) = &self.current else {
            return;
        };
        self.is_running = is_running;
        let lane = current.lane;
        self.engine.send(Message::Run { lane, is_running });
        self.order(Order::Run(is_running));
    }

    fn tell_volume(&self) {
        if let Some(Current { lane, .. }) = self.current {
            let command = Command::Volume {
                lane,
                volume: self.volume,
            };
            self.engine.send(Message::Mix { lane, command });
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}
