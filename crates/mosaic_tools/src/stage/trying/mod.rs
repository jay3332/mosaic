//! Does things to a program, and says after each what has changed.

mod answer;
mod changes;
mod outside;
mod refusal;
mod steps;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::convert::Infallible;

use mosaic_base::Span;
use mosaic_interp::tools::{Action, Session, Turn};
use mosaic_interp::value::{Differs, Value, differs};
use mosaic_ir::{CompId, TyId};
use mosaic_scene::{NodeId, Place, Problem, ProblemKind, Size};

pub(crate) use self::changes::{called, parts};
pub(crate) use self::refusal::before as refusal;
use super::{File, Film, Notes, Picture, Play, Refusal, Stage, Stop, Subject, Surroundings, Tree};
use crate::workspace::Workspace;

pub use changes::{Changes, Moved, Part, ViewChange};
pub use outside::Happened;
pub use steps::{Steps, Told};

/// How high a window is for a component, if nobody said it: menus and dialogs need room.
const HIGH: f32 = super::HIGH;

/// A program that somebody tries. It stays as it is between two actions, so there can be more later.
///
/// ```
/// use mosaic_tools::stage::{Attempt, Steps, Subject, Surroundings};
/// use mosaic_tools::{Answer, Workspace};
///
/// let mut workspace = Workspace::in_memory("app");
/// workspace.set_modules(&[("a.mos", "\
/// component Counter {
///   state count = 0
///   Button(\"$count\", on click => count += 1)
/// }
/// ")]);
/// let subject = Subject::find(&workspace, "Counter")?;
/// let mut attempt = Attempt::begin(&workspace, &subject, &Surroundings::default())?;
/// let steps = Steps::read("click button \"0\"; click button \"0\"")?;
/// assert!(attempt.act(&steps.all[0]).is_done());
/// // It has another name now.
/// assert!(!attempt.act(&steps.all[1]).is_done());
/// let text = attempt.end().text(Default::default());
/// assert!(text.contains("Counter.count: 0 -> 1"), "{text}");
/// # Ok::<_, mosaic_tools::stage::Refusal>(())
/// ```
pub struct Attempt {
    stage: Stage,
    seen: Seen,
    /// The window is as high as it has to be, because nobody said how high it is.
    fits: bool,
    film: Option<Film>,
    tried: Tried,
}

/// What there was to see after the last action.
#[derive(Default)]
struct Seen {
    tree: Tree,
    focus: Option<NodeId>,
    outside: outside::Known,
    /// What people had trouble with: of which kind, and where that is made.
    problems: HashSet<(ProblemKind, Option<Span>)>,
    /// When code of the program goes on by itself.
    next: Option<f64>,
}

/// What was tried, and what came of it: the answer of `mosaic try`.
#[derive(Clone, Debug)]
pub struct Tried {
    /// What was tried.
    pub subject: Subject,
    /// What it is called, as in [`Sight::name`](super::Sight::name).
    pub name: String,
    /// What is around it.
    pub around: Surroundings,
    /// The size of the window at the start.
    pub size: Size,
    /// What went out of the program when it started, and what it said then.
    pub start: Vec<Happened>,
    /// What people have trouble with before anything is done, and where the view is made.
    pub start_problems: Vec<(String, Option<Span>)>,
    /// Why the program stopped before anything was done.
    pub start_stop: Option<Stop>,
    /// All actions that were tried, in order.
    pub steps: Vec<Step>,
    /// Actions that nobody tried, because one before them couldn't be done.
    pub left: Vec<String>,
    /// What somebody could use, by name, if nothing was to be done.
    pub usable: Vec<String>,
    /// What there is to know at the end.
    pub notes: Notes,
    /// What is on the screen at the end.
    pub tree: Tree,
    /// Whether text also has the tree at the end. Programs always get it.
    pub with_tree: bool,
    /// Pictures that were made. What is on them is numbered like the actions, from 1. 0 is before the first one.
    pub files: Vec<File>,
}

/// One action, and everything that it changed.
#[derive(Clone, Debug)]
pub struct Step {
    /// The action, as it is written.
    pub action: String,
    /// The name of the window that this and what follows is about, if it is another one than before.
    pub window: Option<String>,
    /// Why it couldn't be done, and what to do about that.
    pub refused: Option<String>,
    /// States with another value.
    pub states: Vec<StateChange>,
    /// Events that components of the program sent, in order.
    pub sent: Vec<SentEvent>,
    /// What went out of the program, and what it printed.
    pub outside: Vec<Happened>,
    /// What is different on the screen.
    pub changes: Changes,
    /// What has the focus now, if that is something else than before and than what the action was about. Empty if nothing has it.
    pub focus: Option<String>,
    /// What people have trouble with that wasn't there before.
    pub problems: Vec<(String, Option<Span>)>,
    /// Why the program has stopped.
    pub stop: Option<Stop>,
    /// The program goes on by itself after this many ms, which is new since this action. No time passes without `wait`.
    pub goes_on: Option<f64>,
    /// Why nothing changed, if that is plain.
    pub why: Option<String>,
}

/// A state that has another value.
#[derive(Clone, Debug, PartialEq)]
pub struct StateChange {
    /// Which one: `Row[2].draft`, or `todos.items` for a service.
    pub name: String,
    /// The instance with all that is around it: `App/Page/[2]/Row`.
    pub path: String,
    /// What is different about the value.
    pub parts: Vec<Differs>,
}

/// An event that a component of the program sent.
#[derive(Clone, Debug, PartialEq)]
pub struct SentEvent {
    /// The component, with the item that it is for if there are several: `Row[2]`.
    pub name: String,
    /// The instance with all that is around it: `App/Page/[2]/Row`.
    pub path: String,
    /// `rename("Milk")`
    pub event: String,
    /// How many of the same event came directly before it. Only the last one is here.
    pub before: usize,
}

impl Attempt {
    /// Starts a program.
    pub fn begin(
        workspace: &Workspace,
        subject: &Subject,
        around: &Surroundings,
    ) -> Result<Self, Refusal> {
        Ok(Self::on(Stage::of(Play::new(workspace, subject, around)?)?))
    }

    /// Goes on with a program that runs already.
    pub fn on(mut stage: Stage) -> Self {
        let fits = stage.play().size().height.is_none();
        if fits {
            grow(&mut stage, HIGH);
        }
        stage.session().trace();
        let mut seen = Seen::default();
        let start = seen.outside.news(&mut stage);
        let notes = stage.notes();
        let tried = Tried {
            subject: stage.play().subject.clone(),
            name: stage.name(),
            around: stage.play().around.clone(),
            size: stage.session().scene().window_size(),
            start,
            start_problems: problems(&notes),
            start_stop: notes.stop.clone(),
            steps: Vec::new(),
            left: Vec::new(),
            usable: Vec::new(),
            notes,
            tree: Tree::default(),
            with_tree: false,
            files: Vec::new(),
        };
        seen.problems = kinds(&tried.notes);
        seen.tree = all(&mut stage);
        seen.focus = stage.session().scene().focused();
        seen.next = stage.session().next_code();
        Self {
            stage,
            seen,
            fits,
            film: None,
            tried,
        }
    }

    /// Takes a picture now and after each action from now on. How many actions there are decides how large pictures can be on one sheet,
    /// unless there is a `scale`.
    pub fn begin_film(&mut self, steps: &Steps, scale: Option<f32>) {
        let before = self.tried.steps.len();
        let numbered = steps.all.iter().zip(before + 1..);
        let mut labels = vec!["at the start".to_owned()];
        labels.extend(numbered.map(|(told, at)| format!("{at} {}", told.text)));
        let mut film = Film::new(&mut self.stage, &labels, scale);
        film.take(&mut self.stage, &labels[0]);
        self.film = Some(film);
    }

    /// The pictures since [`begin_film`](Self::begin_film), and takes no more.
    pub fn end_film(&mut self) -> Option<Film> {
        self.film.take()
    }

    /// A picture of the window as it is now, with as many pixels as are good to look at if there is no `scale`.
    pub fn picture(&mut self, scale: Option<f32>) -> Picture {
        let mut film = Film::new(&mut self.stage, &[], scale);
        film.take(&mut self.stage, "");
        film.single(0)
    }

    /// The program.
    pub fn stage(&mut self) -> &mut Stage {
        &mut self.stage
    }

    /// Does something, unless that can't be done, and says what has changed.
    pub fn act(&mut self, told: &Told) -> &Step {
        let action = &told.action;
        let window = self.use_window_of(action);
        let sources = self.stage.play().sources.clone();
        let session = self.stage.session();
        let mut refused = match session.windows().is_empty() {
            true => Some("the program has ended, because its window is closed".to_owned()),
            false => refusal::before(action, session, &self.seen.tree),
        };
        let about = About::of(action, session);
        if refused.is_none()
            && let Err(trap) = session.act(action)
            && session.stopped().is_none()
        {
            let covered = refusal::covered(action, session, &self.seen.tree, &|span| {
                sources.locate(span)
            });
            refused = Some(covered.unwrap_or_else(|| {
                // The first line says what is wrong, and others what is on the screen.
                let message = trap.message().lines().next().unwrap_or_default();
                message.trim_end_matches(". On the screen are:").to_owned()
            }));
        }
        // Somebody has said now how high it is.
        self.fits &= !matches!(action, Action::Resize(_));
        if self.fits {
            let size = self.stage.session().scene().window_size();
            grow(&mut self.stage, size.height);
        }
        let was_open = !self.stage.session().windows().is_empty();
        let is_closed = self.close_windows();
        let turns = self.stage.session().take_turns();
        let (states, sent) = self.told(&turns);
        let place = place_of(&turns);
        let tree = all(&mut self.stage);
        let mut changes = Changes::default();
        if !is_closed {
            changes = Changes::between(&self.seen.tree, &tree);
            changes.without_scrolls(&about.around);
        }
        let focus = self.stage.session().scene().focused();
        let is_new = focus != self.seen.focus && !is_closed;
        let is_plain = focus.is_some_and(|focus| about.inside.contains(&focus));
        let mut outside = self.seen.outside.news(&mut self.stage);
        outside.extend(place.map(|what| Happened {
            kind: "went to",
            what,
        }));
        if was_open && self.stage.session().windows().is_empty() {
            let what = "has ended".to_owned();
            outside.push(Happened {
                kind: "the program",
                what,
            });
        }
        let notes = self.stage.notes();
        let new = notes.problems.iter();
        let new = new.filter(|(p, span)| !self.seen.problems.contains(&(p.kind, *span)));
        let problems = new.map(shown).collect();
        let session = self.stage.session();
        let (time, next) = (session.now(), session.next_code());
        // Nobody has to hear about the same moment twice, and whoever waits knows that something comes.
        let is_told = next == self.seen.next || matches!(action, Action::Wait(_));
        let mut step = Step {
            action: told.text.clone(),
            window,
            refused,
            states,
            sent,
            outside,
            changes,
            focus: None,
            problems,
            stop: self.stage.stop(),
            goes_on: next.filter(|_| !is_told).map(|next| (next - time).max(0.0)),
            why: None,
        };
        // Whoever clicks a button knows that it has the focus then.
        if is_new && (!is_plain || step.is_without_effect()) {
            step.focus = Some(match focus {
                Some(node) => self.name_of(node, &tree),
                None => String::new(),
            });
        }
        if step.is_without_effect() {
            step.why = refusal::without_effect(action, self.stage.session(), &tree);
        }
        self.seen.tree = tree;
        self.seen.focus = focus;
        self.seen.problems = kinds(&notes);
        self.seen.next = next;
        if let Some(film) = &mut self.film {
            let end = if step.is_done() {
                ""
            } else {
                ": can't be done"
            };
            let label = format!("{} {}{end}", self.tried.steps.len() + 1, step.action);
            film.take(&mut self.stage, &label);
        }
        self.tried.notes = notes;
        self.tried.steps.push(step);
        self.tried.steps.last().expect("it was added")
    }

    /// Closes the windows that the program asked to close, as a system does it. True if the one that everything is about is gone.
    fn close_windows(&mut self) -> bool {
        let asked = self.stage.outside().memory.closed.clone();
        let session = self.stage.session();
        let window = session.window();
        let was_open = session.windows().contains(&window);
        for window in asked {
            if session.windows().contains(&window) {
                session.runtime().close(window);
            }
        }
        was_open && !session.windows().contains(&window)
    }

    /// Goes to the window that has the view of an action, and gives its name if it is another one than before.
    fn use_window_of(&mut self, action: &Action) -> Option<String> {
        let session = self.stage.session();
        let (now, open) = (session.window(), session.windows());
        let others = open.iter().filter(|window| **window != now);
        let found = match refusal::target_of(action) {
            Some(target) => {
                let is_here = open.contains(&now) && !session.find(target).is_empty();
                let mut others = others.clone().filter(|_| !is_here);
                others.find(|other| {
                    session.use_window(**other);
                    !session.find(target).is_empty()
                })
            }
            None => None,
        };
        // The one before can be closed.
        let first = if open.contains(&now) {
            now
        } else {
            *open.first()?
        };
        let window = found.copied().unwrap_or(first);
        session.use_window(window);
        if window == now {
            return None;
        }
        self.seen.tree = all(&mut self.stage);
        self.seen.focus = self.stage.session().scene().focused();
        self.seen.problems = kinds(&self.stage.notes());
        // `Two.Settings` is the window `Settings` of the app `Two`.
        let session = self.stage.session();
        let comp = session.component()?;
        let name = session.program().comps[comp].name;
        Some(
            name.as_str()
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .to_owned(),
        )
    }

    /// How a tree calls a view, or the one around it that has a line.
    fn name_of(&mut self, node: NodeId, tree: &Tree) -> String {
        let scene = self.stage.session().scene();
        let mut at = Some(node);
        while let Some(node) = at {
            let line = tree.lines.iter().find(|line| line.view.node == node);
            if let Some(line) = line {
                return called(&line.view);
            }
            at = scene.parent(node);
        }
        "something that can't be seen".to_owned()
    }

    /// Does everything in order. Unless `goes_on`, it ends with the first action that can't be done.
    pub fn act_all(&mut self, steps: &Steps, goes_on: bool) {
        let done: Result<(), Infallible> = self.act_each(steps, goes_on, &mut |_| Ok(()));
        let Ok(()) = done;
    }

    /// The same, and does something after each action.
    ///
    /// # Errors
    /// That of `after`, which ends it.
    pub fn act_each<E>(
        &mut self,
        steps: &Steps,
        goes_on: bool,
        after: &mut dyn FnMut(&mut Self) -> Result<(), E>,
    ) -> Result<(), E> {
        let mut all = steps.all.iter();
        if self.tried.start_stop.is_none() {
            for told in all.by_ref() {
                let step = self.act(told);
                let is_over = step.stop.is_some() || step.refused.is_some() && !goes_on;
                after(self)?;
                if is_over {
                    break;
                }
            }
        }
        self.tried.left = all.map(|told| told.text.clone()).collect();
        Ok(())
    }

    /// What was done until now.
    pub fn tried(&self) -> &Tried {
        &self.tried
    }

    /// Everything that was done.
    pub fn end(mut self) -> Tried {
        self.tried.tree = self.stage.tree();
        if self.tried.steps.is_empty() && self.tried.left.is_empty() {
            self.tried.usable = refusal::usable(&self.stage.session().items());
        }
        self.tried
    }

    /// States and events of the program itself, out of all that happened.
    fn told(&mut self, turns: &[Turn]) -> (Vec<StateChange>, Vec<SentEvent>) {
        struct Changed<'a> {
            path: &'a str,
            cell: &'a str,
            ty: TyId,
            from: &'a Value,
            to: &'a Value,
        }
        let play = self.stage.play();
        let program = &play.program;
        let is_own = |comp: CompId| {
            let path = &play.sources.file(program.comps[comp].span.file).path;
            !path.starts_with("std/")
        };
        let own = program.comps.iter_enumerated();
        let own = own.filter(|(id, _)| is_own(*id));
        let own: HashSet<&str> = own.map(|(_, comp)| comp.name.as_str()).collect();
        let mut changed: Vec<Changed<'_>> = Vec::new();
        for change in turns.iter().flat_map(|turn| &turn.changes) {
            if !is_own(change.comp) {
                continue;
            }
            let (path, cell) = (change.path.as_str(), change.cell.as_str());
            match changed
                .iter_mut()
                .find(|c| c.path == path && c.cell == cell)
            {
                Some(state) => state.to = &change.values.1,
                None => changed.push(Changed {
                    path,
                    cell,
                    ty: change.ty,
                    from: &change.values.0,
                    to: &change.values.1,
                }),
            }
        }
        let states = changed.into_iter().map(|state| StateChange {
            name: format!("{}.{}", short(state.path, &own), state.cell),
            path: state.path.to_owned(),
            parts: differs(program, state.ty, state.from, state.to),
        });
        let states = states.filter(|state| !state.parts.is_empty()).collect();
        let mut sent: Vec<SentEvent> = Vec::new();
        for event in turns.iter().flat_map(|turn| &turn.sent) {
            if !is_own(event.comp) {
                continue;
            }
            let name = |event: &str| event.split('(').next().unwrap_or_default().to_owned();
            match sent.last_mut() {
                Some(last)
                    if last.path == event.path && name(&last.event) == name(&event.event) =>
                {
                    last.event.clone_from(&event.event);
                    last.before += 1;
                }
                _ => sent.push(SentEvent {
                    name: short(&event.path, &own),
                    path: event.path.clone(),
                    event: event.event.clone(),
                    before: 0,
                }),
            }
        }
        (states, sent)
    }
}

/// Where the `router` of the library went, as it would be in the address of a browser.
fn place_of(turns: &[Turn]) -> Option<String> {
    let changes = turns
        .iter()
        .rev()
        .flat_map(|turn| turn.changes.iter().rev());
    let mut places = changes
        .filter(|change| change.path == "service router" && change.cell.as_str() == "history");
    let last = |value: &Value| match value {
        Value::List(places) => places.iter().next_back(),
        _ => None,
    };
    let change = places.next()?;
    let (from, to) = (last(&change.values.0), last(&change.values.1)?);
    match to {
        Value::Str(place) if !from.is_some_and(|from| from == to) => Some(place.to_string()),
        _ => None,
    }
}

/// What an action is about.
#[derive(Default)]
struct About {
    /// The view and all in it, so that nobody has to be told that they have the focus.
    inside: HashSet<NodeId>,
    /// The views around it, which are scrolled to show it.
    around: Vec<NodeId>,
}

impl About {
    fn of(action: &Action, session: &mut Session) -> Self {
        let mut about = Self::default();
        let Some(target) = refusal::target_of(action) else {
            return about;
        };
        let mut open = session.find(target);
        let scene = session.scene();
        let mut at = open.first().and_then(|node| scene.parent(*node));
        if matches!(action, Action::Scroll(..)) {
            at = None;
        }
        while let Some(node) = at {
            about.around.push(node);
            at = scene.parent(node);
        }
        while let Some(node) = open.pop() {
            open.extend(scene.children(node));
            about.inside.insert(node);
        }
        about
    }
}

/// The path of an instance without what the library puts around it: `Row[2]` for `App/Page/Column/[2]/Row`, and only the name for a
/// service.
fn short(path: &str, own: &HashSet<&str>) -> String {
    if let Some(service) = path.strip_prefix("service ") {
        return service.to_owned();
    }
    let mut keys = String::new();
    let mut name = "";
    for step in steps_of(path) {
        if step.starts_with('[') {
            keys.push_str(step);
        } else if own.contains(step.split('#').next().unwrap_or_default()) {
            name = step;
        }
    }
    // What the checker calls `App.Main` is the window of the app.
    let name = if name.is_empty() { path } else { name };
    format!("{name}{keys}")
}

/// The steps of a path. Keys can have anything in them.
fn steps_of(path: &str) -> Vec<&str> {
    let mut steps = Vec::new();
    let (mut start, mut depth, mut is_text, mut is_escaped) = (0, 0usize, false, false);
    for (at, c) in path.char_indices() {
        match c {
            _ if is_escaped => is_escaped = false,
            '\\' if is_text => is_escaped = true,
            '"' => is_text = !is_text,
            _ if is_text => {}
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            '/' if depth == 0 => {
                steps.push(&path[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    steps.push(&path[start..]);
    steps
}

/// Every view on the window, with a line for each.
fn all(stage: &mut Stage) -> Tree {
    let play = stage.play().clone();
    Tree::with_all(stage.session(), &play)
}

fn kinds(notes: &Notes) -> HashSet<(ProblemKind, Option<Span>)> {
    let all = notes.problems.iter();
    all.map(|(problem, span)| (problem.kind, *span)).collect()
}

fn shown((problem, span): &(Problem, Option<Span>)) -> (String, Option<Span>) {
    let text = format!("{}: {}", problem.kind.name(), problem.message);
    (text, *span)
}

fn problems(notes: &Notes) -> Vec<(String, Option<Span>)> {
    notes.problems.iter().map(shown).collect()
}
/// Makes the window as high as what is in it, but not lower than this.
fn grow(stage: &mut Stage, least: f32) {
    let tree = all(stage);
    let bottoms = tree.lines.iter().filter(|line| line.view.depth == 1);
    let bottoms = bottoms.filter_map(|line| match line.view.place {
        Place::At(at, size) => Some(at.y + size.height),
        _ => None,
    });
    let most = (super::MOST / stage.play().around.scale).floor();
    let high = bottoms.fold(least, f32::max).ceil().min(most);
    let session = stage.session();
    let size = session.scene().window_size();
    if size.height != high {
        session.resize(Size::new(size.width, high));
    }
}
