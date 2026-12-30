//! Pictures that another thread paints while the program goes on.
//!
//! Each picture that is asked for comes first with few pixels, and with all of them as soon as nothing newer was asked for in a
//! while. So a scene that moves is painted as often as the processor can, and one that rests looks as good as in a test.
//!
//! Opening a graphics card takes up to a second and much memory. So the processor begins, and only when it has painted for some time does a second thread
//! open one. As soon as it has, it takes over all work, and then every picture has all pixels at once.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use mosaic_3d::{Background, Painter, Quality, Scene, View};
use mosaic_abi::Shot;

use crate::camera::Sight;
use crate::shown::{Shown, Things};

/// As many pixels as a picture of something that moves has at most.
const FEW: f32 = 300_000.0;

/// So long nothing may have been asked for until the good picture is painted.
const REST: Duration = Duration::from_millis(120);

/// The time from one picture to the next of what moves without end, and so isn't what somebody waits for.
const CALM: Duration = Duration::from_millis(100);

/// The same for a card.
const CALM_CARD: Duration = Duration::from_millis(33);

/// The processor has to have painted for so long until a card is opened.
const WORTH_IT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 300 });

/// Something else than the processor that paints. It stays on the thread that has opened it.
pub(crate) trait Other {
    /// Paints a scene as it is seen in a view. Nothing if it can't anymore.
    fn paint(&mut self, scene: &mut Scene, view: &View) -> Option<Vec<u32>>;
}

/// Opens it, or says why there is none.
pub(crate) type Open = fn() -> Result<Box<dyn Other>, String>;

/// What the thread that paints shares with the program.
pub(crate) struct Beside {
    board: Arc<Board>,
}

#[derive(Default)]
struct Board {
    list: Mutex<List>,
    news: Condvar,
    /// The good picture that is being painted has to wait for something more urgent.
    stop: AtomicBool,
    /// How many threads there are.
    threads: AtomicUsize,
}

/// A thread that paints. It doesn't count any more when it ends, however it does.
struct Counted(Arc<Board>);

impl Counted {
    fn new(board: &Arc<Board>) -> Self {
        board.threads.fetch_add(1, Ordering::Relaxed);
        Self(board.clone())
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.threads.fetch_sub(1, Ordering::Relaxed);
    }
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
    /// Something else than the processor is open, and paints from now on.
    has_other: bool,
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
    pub fn new(open: Option<Open>) -> Option<Self> {
        if cfg!(target_family = "wasm") {
            return None;
        }
        let board = Arc::<Board>::default();
        let counted = Counted::new(&board);
        let thread = thread::Builder::new().name("scenes".into());
        (thread.spawn(move || work(&counted, open, None))).ok()?;
        Some(Self { board })
    }

    /// Whether it still paints.
    pub fn is_there(&self) -> bool {
        self.board.threads.load(Ordering::Relaxed) > 0
    }

    /// Paints this one next, instead of an older one of the scene that isn't begun. `is_calm` if nothing in it moves but what does so without
    /// end.
    pub fn ask(&self, mut job: Job, is_calm: bool) {
        let mut list = self.board.list();
        if is_calm && let Some(begun) = list.begun.get(&job.number) {
            job.due = *begun + if list.has_other { CALM_CARD } else { CALM };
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

/// Opens something else than the processor on a thread of its own, which then takes over.
fn begin_other(board: &Arc<Board>, open: Open) {
    let counted = Counted::new(board);
    let thread = thread::Builder::new().name("scenes on a card".into());
    let work = move || {
        // Without one, the processor goes on.
        let Ok(other) = open() else { return };
        counted.0.list().has_other = true;
        counted.0.news.notify_all();
        work(&counted, None, Some(other));
    };
    // The same if there can't be another thread.
    drop(thread.spawn(work));
}

/// Paints what is wanted until nobody wants anything anymore, or until something else than the processor does that.
fn work(counted: &Counted, mut open: Option<Open>, mut other: Option<Box<dyn Other>>) {
    let board = &counted.0;
    let takes_over = other.is_some();
    let mut busy = Duration::ZERO;
    // The program needs the others.
    let threads = thread::available_parallelism().map_or(1, |all| (all.get() / 2).clamp(1, 8));
    let mut painter = Painter::new();
    let mut list = board.list();
    while !list.is_closed && list.has_other == takes_over {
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
        job.is_good |= other.is_some();
        list.painting = Some(job.number);
        if !job.is_good || other.is_some() {
            list.begun.insert(job.number, now);
        }
        board.stop.store(false, Ordering::Relaxed);
        drop(list);
        // A quick one is always finished. Otherwise something that changes in every frame would never be seen.
        let is_good = job.is_good;
        // A card is done before that would be worth it.
        let is_slow = is_good && other.is_none();
        let stop = || is_slow && board.stop.load(Ordering::Relaxed);
        let done = paint(&mut painter, &mut other, &mut job, threads, &stop);
        busy += now.elapsed();
        if busy > WORTH_IT
            && let Some(open) = open.take()
        {
            begin_other(board, open);
        }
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
    drop(list);
    // For the thread that takes over: what is wanted now was put there after it had looked.
    board.news.notify_all();
}

/// Nothing if it was stopped.
fn paint(
    painter: &mut Painter,
    other: &mut Option<Box<dyn Other>>,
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
        let made = other
            .as_mut()
            .and_then(|other| other.paint(&mut job.scene, &view));
        if let Some(made) = made {
            larger.cut(&made, shot.width as usize, &mut pixels);
        } else {
            // It doesn't come back, and nobody is there but this thread.
            *other = None;
            let picture = painter.paint_until(&mut job.scene, &view, threads, stop)?;
            larger.cut(picture.pixels(), shot.width as usize, &mut pixels);
        }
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
        scale: shot.scale * share,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Paints two pictures in one color, and then it is gone.
    struct Red(u32);

    impl Other for Red {
        fn paint(&mut self, _: &mut Scene, view: &View) -> Option<Vec<u32>> {
            self.0 = self.0.checked_sub(1)?;
            Some(vec![
                0xff00_00ff;
                view.width as usize * view.height as usize
            ])
        }
    }

    #[test]
    fn a_card_takes_over_and_can_go_away() {
        let beside = Beside::new(Some(|| Ok(Box::new(Red(2))))).expect("a thread");
        let shot = Shot {
            width: 40,
            height: 30,
            room: [0, 0, 40, 30],
            scale: 1.0,
        };
        let begun = Instant::now();
        let picture = || {
            let sight = Sight {
                distance: 5.0,
                ..Sight::default()
            };
            let job = Job::new(
                3,
                Scene::new(),
                Arc::default(),
                sight,
                Background::Clear,
                shot,
            );
            beside.ask(job, false);
            let mut last = None;
            loop {
                let (done, more) = beside.finished();
                last = done.into_iter().next_back().or(last);
                if !more {
                    return last.expect("a picture").pixels[0];
                }
                assert!(begun.elapsed().as_secs() < 50, "it never ends");
                thread::sleep(Duration::from_millis(1));
            }
        };
        // The processor begins, and nobody waits for the card.
        while picture() == 0 {}
        assert_eq!(picture(), 0xff00_00ff);
        assert_eq!(picture(), 0, "the processor goes on");
        assert!(beside.is_there());
    }

    #[test]
    fn a_smaller_picture_shows_the_same() {
        let shot = Shot {
            width: 1920,
            height: 1080,
            room: [480, 0, 1440, 1080],
            scale: 1.0,
        };
        let small = smaller(&shot);
        assert!(small.width * small.height <= 301_000);
        assert_eq!(small.room[0] + small.room[2], small.width);
        assert_eq!(small.room[3], small.height);
        assert!((small.room[0] as f32 / small.width as f32 - 0.25).abs() < 0.001);
        // A px takes less of its pixels.
        assert!((small.scale - small.height as f32 / 1080.0).abs() < 0.001);
        let again = Shot {
            scale: small.scale,
            ..smaller(&small)
        };
        assert_eq!(again, small);
    }
}
