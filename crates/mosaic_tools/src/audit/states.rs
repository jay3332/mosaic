//! Looks at every state of a program with everything that can be around it, on several threads. What that means says
//! [`running`](super::running).
//!
//! It may take long until a program is in a state, such as the end of a test. So it goes there once, and looks at the same state with one
//! thing around it after the other. In between it goes back to the window that the test had, and compares what the program has and shows with
//! what it had at first. Only if that isn't the same any more, it starts again.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::thread;

use mosaic_base::Span;
use mosaic_base::progress::Step;
use mosaic_interp::Code;
use mosaic_interp::tools::Snapshot;
use mosaic_scene::{
    FocusPast, Input, NodeId, Point, PointerAction, Problem, ProblemKind, Scene, Size,
};

use super::appearing::{self, Tried};
use super::running::{Around, Seen, all_around, is_lost, name, place};
use super::unheard::Unheard;
use super::views::inside;
use super::{fields, flashing, pointed, roles, sideways, spacing, walk};
use crate::answer::Failure;
use crate::stage::{Play, Ready, Stage, Subject, Surroundings, Watcher};

#[cfg(test)]
mod tests;

/// The stack of a thread. A stage lets a program use half of it.
const STACK: usize = 64 << 20;

/// More threads than this take more memory than they save time, because each has the program for itself.
const THREADS: usize = 8;

/// So many states each thread keeps until it is their turn.
const WAITING: usize = 8;

/// So many steps the program may take while somebody goes through a window once, with Tab and then with the pointer. Most take a few thousand for each press of Tab, but some
/// compute in every frame, and never end. No example that ends takes three million.
const STEPS: u64 = if cfg!(test) { 2_000_000 } else { 10_000_000 };

/// A test that takes more steps than this until its end only runs again if the program was stopped. Otherwise what is around it is changed where
/// the program is now, although that may not be quite the end of the test any more.
const LONG: u64 = if cfg!(test) { 500_000 } else { 10_000_000 };

/// A drawing with `pixel` may take so many steps. That is about half a second.
const PIXEL_STEPS: u64 = if cfg!(test) { 50_000 } else { 1_000_000 };

/// What was seen of a state with one thing around it.
#[derive(Default)]
pub(super) struct Look {
    /// Whether there was something to see.
    pub was_seen: bool,
    /// Each with its place, and whether nobody can read or reach a part of it.
    pub problems: Vec<(Problem, Option<Span>, bool)>,
    /// What else is wrong with what is on the screen.
    pub on_screen: Vec<Seen>,
    /// Places that nobody has to be asked about for a criterion, because all is well there.
    pub settled: Vec<(&'static str, Span)>,
    /// What is wrong on the way with Tab and with the pointer.
    pub on_the_way: Vec<Seen>,
    /// The way took too long and has no end.
    pub is_cut: bool,
    /// It took too long to say whether something flashes.
    pub is_unwatched: bool,
    /// Where the program makes drawings that take too long.
    pub unseen: Vec<Option<Span>>,
    /// Why the program stops here.
    pub stop: Option<String>,
    /// Nothing that comes after it counts.
    pub is_last: bool,
}

/// What there is to know before.
#[derive(Clone, Copy)]
pub(super) struct About {
    pub is_in_cells: bool,
    /// Pages have stops that no other target has. Components without a program can be for pages, too.
    pub is_for_web: bool,
}

/// One thing to do: a state with all that can be around it, or with one of them if the program starts anew for each.
struct Job {
    /// The number of the program and of the subject in it, and that among all of them.
    ready: usize,
    at: usize,
    number: usize,
    around: Option<usize>,
}

/// Looks at all subjects of these programs. The answer has a list for each, in the order of [`all_around`].
pub(super) fn look_at(all: &[Ready], about: About, step: &Step) -> Vec<Vec<Look>> {
    let threads = thread::available_parallelism().map_or(1, usize::from);
    look_with(all, about, step, threads.min(THREADS))
}

fn look_with(all: &[Ready], about: About, step: &Step, threads: usize) -> Vec<Vec<Look>> {
    let count = all_around(about.is_in_cells).len();
    let mut jobs = Vec::new();
    let mut left = Vec::new();
    for (ready, program) in all.iter().enumerate() {
        for (at, subject) in program.subjects().enumerate() {
            let number = left.len();
            let job = |around| Job {
                ready,
                at,
                number,
                around,
            };
            let before = jobs.len();
            match subject {
                Subject::Test { .. } => jobs.push(job(None)),
                _ => jobs.extend((0..count).map(|around| job(Some(around)))),
            }
            left.push(AtomicUsize::new(jobs.len() - before));
        }
    }
    let new = |_| -> Vec<Look> { (0..count).map(|_| Look::default()).collect() };
    let looks: Mutex<Vec<Vec<Look>>> = Mutex::new((0..left.len()).map(new).collect());
    let (next, line) = (AtomicUsize::new(0), Line::new(left.len()));
    let put = |number: usize, done: Vec<(usize, Look)>| {
        let mut looks = looks.lock().unwrap_or_else(PoisonError::into_inner);
        for (around, look) in done {
            looks[number][around] = look;
        }
        drop(looks);
        if left[number].fetch_sub(1, Ordering::Relaxed) == 1 {
            step.done();
        }
    };
    let work = || {
        // Nothing in a program can be used by two threads at once.
        let mut play: Option<(usize, Play)> = None;
        // They have only the pointer left, and wait until it is their turn. The first is the first in line, so somebody always goes on.
        let mut waiting: VecDeque<(State<'_>, Vec<(usize, Look)>)> = VecDeque::new();
        loop {
            let job = jobs.get(next.fetch_add(1, Ordering::Relaxed));
            if let Some(job) = job {
                let ready = &all[job.ready];
                if play.as_ref().is_none_or(|(of, _)| *of != job.ready) {
                    let mut new = ready.play();
                    new.pixel_limit = Some(PIXEL_STEPS);
                    play = Some((job.ready, new));
                }
                let (_, play) = play.as_ref().expect("it was just made");
                let mut state = State::new(ready, play, job, about, &line);
                step.now(name(&state.play.subject));
                let done = state.look(count);
                if state.needs_line(&done) {
                    waiting.push_back((state, done));
                } else {
                    put(job.number, done);
                }
            }
            while let Some((state, _)) = waiting.front()
                && (job.is_none() || waiting.len() > WAITING || line.is_next(state.number))
            {
                let (mut state, mut done) = waiting.pop_front().expect("there is one");
                state.finish(&mut done);
                put(state.number, done);
            }
            if job.is_none() {
                break;
            }
        }
    };
    let threads = threads.min(jobs.len());
    if threads < 2 {
        work();
    } else {
        thread::scope(|scope| {
            for _ in 0..threads {
                let thread = thread::Builder::new().name("audit".to_owned());
                let thread = thread.stack_size(STACK).spawn_scoped(scope, work);
                thread.expect("the system has threads");
            }
        });
    }
    looks.into_inner().unwrap_or_else(PoisonError::into_inner)
}

/// What was tried in all states up to now.
#[derive(Default)]
struct Common {
    tried: Tried,
    pointed: pointed::Known,
}

/// What was tried at the pointer counts for all states, so these take turns, in their order. Otherwise it would depend on the threads what
/// is found.
struct Line {
    now: Mutex<(Vec<bool>, Common)>,
    moves: Condvar,
}

impl Line {
    fn new(count: usize) -> Self {
        Self {
            now: Mutex::new((vec![false; count], Common::default())),
            moves: Condvar::new(),
        }
    }

    /// Waits until all before this one are done.
    fn wait(&self, number: usize) -> Common {
        let now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        let is_early = |now: &mut (Vec<bool>, Common)| now.0[..number].contains(&false);
        let now = self.moves.wait_while(now, is_early);
        std::mem::take(&mut now.unwrap_or_else(PoisonError::into_inner).1)
    }

    fn is_next(&self, number: usize) -> bool {
        let now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        !now.0[..number].contains(&false)
    }

    fn give_back(&self, common: Common) {
        self.now.lock().unwrap_or_else(PoisonError::into_inner).1 = common;
    }

    /// This one doesn't need it any more.
    fn leave(&self, number: usize) {
        self.now.lock().unwrap_or_else(PoisonError::into_inner).0[number] = true;
        self.moves.notify_all();
    }
}

/// A state of the program that is looked at.
struct State<'a> {
    ready: &'a Ready,
    play: Play,
    at: usize,
    number: usize,
    around: Option<usize>,
    about: About,
    line: &'a Line,
    all_around: Vec<Around>,
    /// The program in this state.
    stage: Option<Stage>,
    /// What it had and showed at the end of its test, before anything was around it.
    first: Option<Shown>,
    /// What nobody has heard of on the way there.
    unheard: Vec<Seen>,
    /// What is around it, if it was only looked at with that.
    seen_with: Option<usize>,
    /// It takes [`LONG`] to get there.
    is_long: bool,
    /// It never stops computing, so one more way through it is enough.
    is_endless: bool,
    /// The controls in it whose edges are worth a look.
    controls: Vec<pointed::Kind>,
}

/// Whoever comes next waits for it, also if something has gone wrong here.
impl Drop for State<'_> {
    fn drop(&mut self) {
        // The program starts for each on its own, and only the first of them needs the line.
        if self.around.is_none_or(|around| around == 0) {
            self.line.leave(self.number);
        }
    }
}

impl<'a> State<'a> {
    fn new(ready: &'a Ready, play: &Play, job: &Job, about: About, line: &'a Line) -> Self {
        let all_around = all_around(about.is_in_cells);
        let first = &all_around[job.around.unwrap_or(0)];
        Self {
            play: ready.show(play, job.at, &first.surroundings),
            ready,
            at: job.at,
            number: job.number,
            around: job.around,
            about,
            line,
            all_around,
            stage: None,
            first: None,
            unheard: Vec::new(),
            seen_with: None,
            is_long: false,
            is_endless: false,
            controls: Vec::new(),
        }
    }

    fn look(&mut self, count: usize) -> Vec<(usize, Look)> {
        let wanted: Vec<usize> = match self.around {
            Some(around) => vec![around],
            None => (0..count).collect(),
        };
        let mut done: Vec<(usize, Look)> = Vec::new();
        for around in wanted {
            let look = self.look_with(around);
            let is_last = look.is_last;
            done.push((around, look));
            if is_last {
                break;
            }
        }
        for (around, look) in done.iter_mut().rev() {
            if self.has_way(*around, look) && !self.shows_more(*around) {
                self.go_through(*around, look, None);
            } else if self.around.is_some()
                && self.is_dark(*around)
                && self.has_colors(*around, look)
            {
                // It isn't its turn, so nobody else knows what was looked at.
                self.point(*around, look, &mut pointed::Known::new());
            }
        }
        done
    }

    fn has_way(&self, around: usize, look: &Look) -> bool {
        self.all_around[around].has_own_way() && !look.is_last
    }

    /// Whether the pointer tries what may appear.
    fn shows_more(&self, around: usize) -> bool {
        self.all_around[around].is_plain() && !self.about.is_in_cells
    }

    /// Whether what is around it only changes colors, or nothing, so that it is worth a look at controls under the pointer.
    fn has_colors(&self, around: usize, look: &Look) -> bool {
        let is_wide = self.all_around[around].is_plain() || self.is_dark(around);
        is_wide && !look.is_last && !self.about.is_in_cells
    }

    fn is_dark(&self, around: usize) -> bool {
        self.all_around[around].surroundings.dark
    }

    /// Whether something is left for [`finish`](Self::finish).
    fn needs_line(&self, done: &[(usize, Look)]) -> bool {
        let mut done = done.iter();
        done.any(|(around, look)| self.has_way(*around, look) && self.shows_more(*around))
    }

    /// Goes through the windows with the pointer too, once all states before this one are done with that.
    fn finish(&mut self, done: &mut [(usize, Look)]) {
        let mut common = None;
        for (around, look) in &mut *done {
            if self.has_way(*around, look) && self.shows_more(*around) {
                self.go_through(*around, look, Some(&mut common));
            }
        }
        let mut common = common.unwrap_or_else(|| self.line.wait(self.number));
        for (around, look) in &mut *done {
            if self.has_colors(*around, look) {
                self.point(*around, look, &mut common.pointed);
            }
        }
        self.line.give_back(common);
        self.line.leave(self.number);
        for (around, look) in done {
            if self.all_around[*around].is_plain() && self.has_colors(*around, look) {
                self.watch(*around, look);
            }
        }
    }

    /// Lets time pass at the very end, because nobody goes back after that.
    fn watch(&mut self, around: usize, look: &mut Look) {
        look.is_unwatched = true;
        if self.is_endless {
            return;
        }
        let Ok(stage) = self.stage_with(around) else {
            return;
        };
        for window in stage.windows() {
            stage.session().use_window(window);
            let found = &mut look.on_the_way;
            if !within_steps(stage, |stage| flashing::look(stage, found)) {
                return;
            }
        }
        look.is_unwatched = false;
    }

    /// Puts the pointer on the controls that nobody has looked at yet.
    fn point(&mut self, around: usize, look: &mut Look, known: &mut pointed::Known) {
        let is_dark = self.is_dark(around);
        let is_new = |control: &pointed::Kind| !known.contains(&control.among(is_dark));
        if !self.controls.iter().any(is_new) || self.is_long && self.is_endless {
            return;
        }
        if self.around.is_some() && self.is_endless {
            // It was stopped on the way.
            self.stage = None;
        }
        let Ok(stage) = self.stage_with(around) else {
            return;
        };
        if stage.stop().is_some() {
            return;
        }
        for window in stage.windows() {
            stage.session().use_window(window);
            let mut new = pointed::controls(stage);
            new.retain(|(_, control)| known.insert(control.among(is_dark)));
            within_steps(stage, |stage| {
                pointed::look(stage, &new, &mut look.on_the_way);
            });
        }
        self.seen_with = None;
    }

    /// Looks at all windows without doing anything.
    fn look_with(&mut self, around: usize) -> Look {
        let mut look = Look::default();
        let has_space = self.all_around[around].has_space;
        let (about, only_about_room) = (self.about, self.all_around[around].is_only_about_room());
        let is_app = matches!(self.play.subject, Subject::App(_));
        let subject = name(&self.play.subject);
        let place_of_stop = match self.all_around[around].is_plain() {
            true => String::new(),
            false => format!(", {},", self.all_around[around].name),
        };
        // A test without a window has nothing to look at.
        let Ok(stage) = self.stage_with(around) else {
            look.is_last = true;
            return look;
        };
        if let Some(stop) = stage.stop() {
            // The other lines list what is on the screen.
            let message = stop.message.lines().next().unwrap_or_default();
            let message = [" On the screen are:", " In it are:"]
                .iter()
                .find_map(|list| message.strip_suffix(list))
                .unwrap_or(message);
            look.stop = Some(format!("{subject}{place_of_stop} stops: {message}"));
            look.is_last = true;
            return look;
        }
        look.was_seen = true;
        let mut controls = Vec::new();
        let widened = has_space.then(|| spacing::widen(stage));
        for window in stage.windows() {
            stage.session().use_window(window);
            problems(stage, is_app, only_about_room, &mut look);
            if !about.is_in_cells {
                controls.extend(pointed::controls(stage).into_iter().map(|(_, kind)| kind));
            }
            if !only_about_room {
                fields::look(stage, &mut look.on_screen, &mut look.settled);
                roles::look(stage, &mut look.on_screen);
                if about.is_for_web {
                    sideways::look(stage, &mut look.on_screen);
                }
            }
        }
        if let Some(widened) = widened
            && !spacing::tighten(stage, &widened)
        {
            self.stage = None;
        }
        if self.controls.is_empty() {
            self.controls = controls;
        }
        look.on_screen.append(&mut self.unheard);
        look
    }

    /// Goes through all windows with Tab, and with the pointer.
    fn go_through(
        &mut self,
        around: usize,
        look: &mut Look,
        mut common: Option<&mut Option<Common>>,
    ) {
        let is_plain = self.all_around[around].is_plain();
        if self.is_endless && !is_plain {
            look.is_cut = true;
            return;
        }
        let (line, number) = (self.line, self.number);
        let Ok(stage) = self.stage_with(around) else {
            return;
        };
        if stage.stop().is_some() {
            return;
        }
        for window in stage.windows() {
            stage.session().use_window(window);
            within_steps(stage, |stage| {
                let stops = walk::walk(stage, is_plain, &mut look.on_the_way);
                if let Some(stops) = stops
                    && let Some(common) = &mut common
                {
                    let tried = &mut common.get_or_insert_with(|| line.wait(number)).tried;
                    let (found, settled) = (&mut look.on_the_way, &mut look.settled);
                    appearing::look(stage, &stops, tried, found, settled);
                }
            });
        }
        let stopped = stage.session().stopped();
        look.is_cut = stopped.is_some_and(|trap| trap.code() == Code::Interrupted);
        self.is_endless |= look.is_cut;
        self.seen_with = None;
    }

    /// The program in its state with something around it.
    fn stage_with(&mut self, around: usize) -> Result<&mut Stage, Failure> {
        if self.around.is_some() {
            // Only a test is somewhere before anything is around it. Everything else starts with it, and is only looked at with that.
            let stage = match self.stage.take() {
                Some(stage) => stage,
                None => Stage::to_look_at(self.play.clone())?,
            };
            return Ok(self.stage.insert(stage));
        }
        // Somebody makes text larger in a window that is there already, and a program may not see that.
        let before = (around.checked_sub(1))
            .filter(|before| self.all_around[around].follows(&self.all_around[*before]));
        let is_there = self.stage.is_some() && before.is_some() && before == self.seen_with;
        let kept = match self.stage.take() {
            Some(stage) if is_there => Some(stage),
            Some(stage) => self.back(stage),
            None => None,
        };
        let mut stage = match kept {
            Some(stage) => stage,
            None => self.end()?,
        };
        for around in before.filter(|_| !is_there).into_iter().chain([around]) {
            stage.go_on_in(self.play_in(&self.all_around[around].surroundings))?;
        }
        self.seen_with = Some(around);
        Ok(self.stage.insert(stage))
    }

    fn play_in(&self, surroundings: &Surroundings) -> Play {
        self.ready.show(&self.play, self.at, surroundings)
    }

    /// Runs the test.
    fn end(&mut self) -> Result<Stage, Failure> {
        let mut play = self.play_in(&Surroundings::default());
        play.passes = self.first.is_some();
        let unheard = (self.first.is_none() && !self.about.is_in_cells)
            .then(|| Rc::new(RefCell::new(Unheard::default())));
        play.before_act = unheard.clone().map(|unheard| {
            Watcher(Rc::new(move |window, scene| {
                unheard.borrow_mut().look(window, scene)
            }))
        });
        let mut stage = Stage::of(play)?;
        if let Some(unheard) = unheard {
            unheard.take().end(&mut stage, &mut self.unheard);
        }
        self.is_long = stage.session().steps() > LONG;
        self.first.get_or_insert_with(|| Shown::of(&mut stage));
        Ok(stage)
    }

    /// Goes back to the end of the test, if everything is still as it was.
    fn back(&self, mut stage: Stage) -> Option<Stage> {
        let first = self.first.as_ref()?;
        if stage.session().stopped().is_some() != first.has_stopped {
            return None;
        }
        stage
            .go_on_in(self.play_in(&Surroundings::default()))
            .ok()?;
        first.put_back(&mut stage);
        (self.is_long || Shown::of(&mut stage) == *first).then_some(stage)
    }
}

/// What a program has and shows.
#[derive(PartialEq)]
struct Shown {
    state: Snapshot,
    windows: Vec<OneWindow>,
    has_stopped: bool,
}

#[derive(PartialEq)]
struct OneWindow {
    number: u32,
    size: Size,
    /// All of its views.
    views: String,
    /// The place of the view that has the focus among them.
    focus: Option<usize>,
    /// Tab goes on from where the focus has been.
    past: FocusPast,
    /// How far things are scrolled, in their order.
    scrolled: Vec<Point>,
    pointer: Option<Point>,
}

impl Shown {
    fn of(stage: &mut Stage) -> Self {
        let session = stage.session();
        let now = session.window();
        let mut windows = Vec::new();
        for number in session.windows() {
            session.use_window(number);
            let scene = session.scene();
            let focused = scene.focused();
            let all = inside(scene, scene.root(), &[]);
            windows.push(OneWindow {
                number,
                size: scene.window_size(),
                views: scene.dump(scene.root()),
                focus: all.iter().position(|node| Some(*node) == focused),
                past: scene.focus_past(),
                scrolled: scrolls(scene).into_iter().map(|(_, at)| at).collect(),
                pointer: scene.pointer(),
            });
        }
        session.use_window(now);
        Self {
            state: session.snapshot(),
            windows,
            has_stopped: session.stopped().is_some(),
        }
    }

    /// Gives the windows their size, and puts the focus, what is scrolled and the pointer where they were. The rest is up to the program.
    fn put_back(&self, stage: &mut Stage) {
        if self.has_stopped {
            return;
        }
        let session = stage.session();
        let now = session.window();
        for window in &self.windows {
            if !session.windows().contains(&window.number) {
                continue;
            }
            session.use_window(window.number);
            let resize = || Input::Resize {
                size: window.size,
                scale: 1.0,
                insets: [0.0; 4],
            };
            if session.scene().window_size() != window.size {
                session.input(resize());
            }
            let scene = session.scene();
            let all = inside(scene, scene.root(), &[]);
            let focus = window.focus.and_then(|at| all.get(at).copied());
            let mut is_moved = scene.focused() != focus;
            if is_moved {
                scene.focus(focus, false);
            }
            let scrolls = scrolls(scene).into_iter().zip(&window.scrolled);
            for ((node, now), before) in scrolls {
                if now != *before {
                    scene.scroll_to(node, *before);
                    is_moved = true;
                }
            }
            if is_moved {
                // The program hears of it with the next input.
                session.input(resize());
            }
            if session.scene().pointer() != window.pointer {
                let action = match window.pointer {
                    Some(_) => PointerAction::Move,
                    None => PointerAction::Leave,
                };
                appearing::point(session, action, window.pointer.unwrap_or_default());
            }
            session.scene().set_focus_past(window.past.clone());
        }
        session.use_window(now);
    }
}

/// Everything that scrolls, and how far it is.
fn scrolls(scene: &Scene) -> Vec<(NodeId, Point)> {
    let all = inside(scene, scene.root(), &[]).into_iter();
    all.filter_map(|node| Some((node, scene.scroll_state(node)?.0)))
        .collect()
}

/// Does something with the program that may only take so many steps.
fn within_steps<R>(stage: &mut Stage, act: impl FnOnce(&mut Stage) -> R) -> R {
    let before = stage.session().allow_steps(STEPS);
    let result = act(stage);
    stage.session().limit_steps(before);
    result
}

/// What is wrong in the window, each with its place.
fn problems(stage: &mut Stage, is_app: bool, only_about_room: bool, look: &mut Look) {
    let window = stage.session().scene().root();
    // An exception is about one of them, and not about all that are like it.
    for problem in stage.session().each_problem() {
        // A component alone in a window has no room for a ring, and gets it where it is used.
        if !is_app && problem.kind == ProblemKind::FocusRing && problem.other == Some(window) {
            continue;
        }
        let span = place(stage, Some(problem.node));
        let is_lost = only_about_room && is_lost(stage.session().scene(), &problem);
        look.problems.push((problem, span, is_lost));
    }
    for node in stage.session().scene().unseen_pictures() {
        let span = place(stage, Some(node));
        if !look.unseen.contains(&span) {
            look.unseen.push(span);
        }
    }
}
