//! Sound that goes into memory instead of the air.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::{Device, Fill, Moment};
use crate::play::Frame;

/// Takes the place of a device in tests. Time passes for the sound when [`Self::hear`] is called, and only then.
#[derive(Clone)]
pub struct Memory {
    rate: u32,
    /// How long it takes to open.
    opening: Duration,
    /// When it was made, and how many frames were heard since then.
    start: Instant,
    heard: Arc<AtomicU64>,
    parts: Arc<Mutex<Parts>>,
}

#[derive(Default)]
struct Parts {
    fill: Option<Fill>,
    /// Waits until everything that was asked for before has arrived where it belongs, but not longer than this.
    settle: Option<Box<dyn Fn(Duration) + Send>>,
}

/// How long to wait for a player before silence is the answer.
const PATIENCE: Duration = Duration::from_secs(2);

impl Memory {
    /// A device that takes this many frames in a second.
    pub fn new(rate: u32) -> Self {
        Self {
            rate,
            opening: Duration::ZERO,
            start: Instant::now(),
            heard: Arc::default(),
            parts: Arc::default(),
        }
    }

    /// One that takes this long to open.
    #[cfg(test)]
    pub(crate) fn slow(rate: u32, opening: Duration) -> Self {
        Self {
            opening,
            ..Self::new(rate)
        }
    }

    /// The time for the sound, which passes only while somebody hears it: for [`How::at`](crate::How::at).
    pub fn now(&self) -> Instant {
        let seconds = self.heard.load(Ordering::Acquire) as f64 / f64::from(self.rate.max(1));
        self.start + Duration::from_secs_f64(seconds)
    }

    /// The next frames. While nothing plays, that is silence. It waits for players that are still decoding, but at most for
    /// two seconds.
    pub fn hear(&self, count: usize) -> Vec<Frame> {
        let mut frames = vec![[0.0; 2]; count];
        let start = Instant::now();
        for part in frames.chunks_mut(512) {
            loop {
                self.settle(PATIENCE.saturating_sub(start.elapsed()));
                let moment = Moment {
                    rate: self.rate,
                    latency: 0,
                    can_wait: start.elapsed() < PATIENCE,
                };
                let is_done = self
                    .lock()
                    .fill
                    .as_mut()
                    .is_none_or(|fill| fill(part, moment));
                if is_done {
                    break;
                }
                std::thread::sleep(Duration::from_micros(200));
            }
            self.heard.fetch_add(part.len() as u64, Ordering::Release);
        }
        self.settle(PATIENCE.saturating_sub(start.elapsed()));
        frames
    }

    /// Waits until everything that was asked of the sound and its players so far has begun.
    fn settle(&self, limit: Duration) {
        // Not while others wait for the lock, because the engine may be one of them.
        let settle = self.lock().settle.take();
        if let Some(settle) = settle {
            settle(limit);
            self.lock().settle.get_or_insert(settle);
        }
    }

    pub(crate) fn on_settle(&self, settle: impl Fn(Duration) + Send + 'static) {
        self.lock().settle = Some(Box::new(settle));
    }

    fn lock(&self) -> MutexGuard<'_, Parts> {
        self.parts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the device is open, which it is only while something plays and for a few seconds after.
    pub fn is_open(&self) -> bool {
        self.settle(PATIENCE);
        self.lock().fill.is_some()
    }

    pub(crate) fn open(&self, fill: Fill) -> Box<dyn Device> {
        if !self.opening.is_zero() {
            std::thread::sleep(self.opening);
        }
        self.lock().fill = Some(fill);
        Box::new(Open(self.clone()))
    }
}

impl fmt::Debug for Memory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Memory")
            .field("rate", &self.rate)
            .finish_non_exhaustive()
    }
}

struct Open(Memory);

impl Device for Open {
    fn rate(&self) -> u32 {
        self.0.rate
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.0.lock().fill = None;
    }
}
