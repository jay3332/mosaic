//! Pictures that another thread paints while the program goes on.
//!
//! Each picture that is asked for comes first with few pixels, and with all of them as soon as nothing newer was asked for in a
//! while. So a scene that moves is painted as often as the processor can, and one that rests looks as good as in a test.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use mosaic_3d::{Background, Painter, Quality, Scene};
use mosaic_abi::Shot;

use crate::camera::Sight;
use crate::shown::{Shown, Things};

/// As many pixels as a picture of something that moves has at most.
const FEW: f32 = 300_000.0;

/// So long nothing may have been asked for until the good picture is painted.
const REST: Duration = Duration::from_millis(120);

/// The time from one picture to the next of what moves without end, and so isn't what somebody waits for.
const CALM: Duration = Duration::from_millis(100);

/// The thread that paints, and what it shares with the program.
pub(crate) struct Beside {
    board: Arc<Board>,
    thread: thread::JoinHandle<()>,
}

#[derive(Default)]
struct Board {
    list: Mutex<List>,
    news: Condvar,
    /// The good picture that is being painted has to wait for something more urgent.
    stop: AtomicBool,
}

#[derive(Default)]
struct List {
    /// At most one for each scene.
    wanted: Vec<Job>,
    done: Vec<Done>,
    /// The scene of the picture that is being painted.
    painting: Option<u32>,
    /// When the last quick picture of each scene was begun.
    begun: HashMap<u32, Instant>,
    is_closed: bool,
}

/// A picture to paint.
pub(crate) struct Job {
    /// The number of the scene.
    pub number: u32,
    pub scene: Scene,
    pub things: Arc<Things>,
    pub sight: Sight,
    pub background: Background,
    pub shot: Shot,
    is_good: bool,
    /// Not before.
    due: Instant,
}

/// A picture that is finished.
pub(crate) struct Done {
    pub number: u32,
    pub size: [u32; 2],
    pub pixels: Vec<u32>,
    pub shown: Shown,
}

impl Job {
    pub fn new(
        number: u32,
        scene: Scene,
        things: Arc<Things>,
        sight: Sight,
        background: Background,
        shot: Shot,
    ) -> Self {
        Self {
            number,
            scene,
            things,
            sight,
            background,
            shot,
            is_good: false,
            due: Instant::now(),
        }
    }
}

impl Board {
    fn list(&self) -> MutexGuard<'_, List> {
        self.list.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Beside {
    /// Nothing if there can't be another thread.
    pub fn new() -> Option<Self> {
        if cfg!(target_family = "wasm") {
            return None;
        }
        let board = Arc::<Board>::default();
        let shared = board.clone();
        let thread = thread::Builder::new().name("scenes".into());
        let thread = thread.spawn(move || work(&shared)).ok()?;
        Some(Self { board, thread })
    }

    /// Whether it still paints.
    pub fn is_there(&self) -> bool {
        !self.thread.is_finished()
    }

    /// Paints this one next, instead of an older one of the scene that isn't begun. `is_calm` if nothing in it moves but what does so without
    /// end.
    pub fn ask(&self, mut job: Job, is_calm: bool) {
        let mut list = self.board.list();
        if is_calm && let Some(begun) = list.begun.get(&job.number) {
            job.due = *begun + CALM;
        }
        list.wanted.retain(|other| other.number != job.number);
        list.wanted.push(job);
        self.board.stop.store(true, Ordering::Relaxed);
        self.board.news.notify_one();
    }

    /// The scene is gone, and another one may get its number.
    pub fn forget(&self, number: u32) {
        let mut list = self.board.list();
        list.wanted.retain(|job| job.number != number);
        list.done.retain(|done| done.number != number);
        list.begun.remove(&number);
        list.painting.take_if(|painting| *painting == number);
    }

    /// The pictures that are finished, and whether there will be more.
    pub fn finished(&self) -> (Vec<Done>, bool) {
        let mut list = self.board.list();
        let more = !list.wanted.is_empty() || list.painting.is_some();
        (std::mem::take(&mut list.done), more)
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        self.board.list().is_closed = true;
        self.board.stop.store(true, Ordering::Relaxed);
        self.board.news.notify_one();
    }
}

/// Paints what is wanted until nobody wants anything anymore.
fn work(board: &Board) {
    // The program needs the others.
    let threads = thread::available_parallelism().map_or(1, |all| (all.get() / 2).clamp(1, 8));
    let mut painter = Painter::new();
    let mut list = board.list();
    while !list.is_closed {
        let now = Instant::now();
        // Quick ones first, and among those the one that waits longest.
        let next = (0..list.wanted.len()).min_by_key(|&at| {
            let job = &list.wanted[at];
            (job.due > now, job.is_good, job.due)
        });
        let Some(at) = next else {
            list = (board.news.wait(list)).unwrap_or_else(PoisonError::into_inner);
            continue;
        };
        let wait = list.wanted[at].due.saturating_duration_since(now);
        if !wait.is_zero() {
            let waited = board.news.wait_timeout(list, wait);
            list = waited.unwrap_or_else(PoisonError::into_inner).0;
            continue;
        }
        let mut job = list.wanted.remove(at);
        list.painting = Some(job.number);
        if !job.is_good {
            list.begun.insert(job.number, now);
        }
        board.stop.store(false, Ordering::Relaxed);
        drop(list);
        // A quick one is always finished. Otherwise something that changes in every frame would never be seen.
        let is_good = job.is_good;
        let stop = || is_good && board.stop.load(Ordering::Relaxed);
        let done = paint(&mut painter, &mut job, threads, &stop);
        list = board.list();
        if list.painting.take() != Some(job.number) {
            continue;
        }
        let is_done = done.is_some();
        if let Some(done) = done {
            list.done.retain(|other| other.number != done.number);
            list.done.push(done);
        }
        let has_newer = list.wanted.iter().any(|other| other.number == job.number);
        if !has_newer && !(is_done && is_good) {
            job.is_good = true;
            job.due = Instant::now() + REST;
            list.wanted.push(job);
        }
    }
}

/// Nothing if it was stopped.
fn paint(
    painter: &mut Painter,
    job: &mut Job,
    threads: usize,
    stop: &(dyn Fn() -> bool + Sync),
) -> Option<Done> {
    let shot = match job.is_good {
        true => job.shot,
        false => smaller(&job.shot),
    };
    let size = [shot.width, shot.height];
    let mut pixels = vec![0; shot.width as usize * shot.height as usize];
    if let Some(larger) = job.sight.view(&shot) {
        let mut view = larger.view;
        view.background = job.background;
        if !job.is_good {
            view.quality = Quality::LOW;
        }
        let picture = painter.paint_until(&mut job.scene, &view, threads, stop)?;
        larger.cut(picture.pixels(), shot.width as usize, &mut pixels);
    }
    let number = job.number;
    Some(Done {
        number,
        size,
        pixels,
        shown: Shown::new(job.scene.clone(), job.things.clone(), &job.sight, &job.shot),
    })
}

/// The same picture with few pixels.
fn smaller(shot: &Shot) -> Shot {
    let all = shot.width as f32 * shot.height as f32;
    let share = (FEW / all.max(1.0)).sqrt();
    if share >= 1.0 {
        return *shot;
    }
    let less = |v: u32| (v as f32 * share).round() as u32;
    let [x, y, width, height] = shot.room;
    let (left, top) = (less(x), less(y));
    Shot {
        width: less(shot.width).max(1),
        height: less(shot.height).max(1),
        room: [left, top, less(x + width) - left, less(y + height) - top],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_smaller_picture_shows_the_same() {
        let shot = Shot {
            width: 1920,
            height: 1080,
            room: [480, 0, 1440, 1080],
        };
        let small = smaller(&shot);
        assert!(small.width * small.height <= 301_000);
        assert_eq!(small.room[0] + small.room[2], small.width);
        assert_eq!(small.room[3], small.height);
        assert!((small.room[0] as f32 / small.width as f32 - 0.25).abs() < 0.001);
        assert_eq!(smaller(&small), small);
    }
}
