//! Does things to a program, and says after each what has changed.

mod answer;
mod changes;
mod outside;
mod refusal;
mod steps;

use std::collections::HashSet;

use mosaic_base::Span;
use mosaic_interp::tools::{Action, Session, Turn};
use mosaic_interp::value::{Differs, Value, differs};
use mosaic_ir::{CompId, TyId};
use mosaic_scene::{NodeId, Place, Problem, ProblemKind, Size};

use self::changes::called;
use super::{Notes, Play, Refusal, Stage, Stop, Subject, Surroundings, Tree};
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
    tried: Tried,
}

/// What there was to see after the last action.
#[derive(Default)]
struct Seen {
    tree: Tree,
    focus: Option<NodeId>,
    windows: Vec<u32>,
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
    /// All actions that were tried, in order.
    pub steps: Vec<Step>,
    /// Actions that nobody tried, because one before them couldn't be done.
    pub left: Vec<String>,
    /// What there is to know at the end.
    pub notes: Notes,
    /// What is on the screen at the end.
    pub tree: Tree,
    /// Whether text also has the tree at the end. Programs always get it.
    pub with_tree: bool,
}

/// One action, and everything that it changed.
#[derive(Clone, Debug)]
pub struct Step {
    /// The action, as it is written.
    pub action: String,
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
            steps: Vec::new(),
            left: Vec::new(),
            notes,
            tree: Tree::default(),
            with_tree: false,
        };
        seen.problems = kinds(&tried.notes);
        seen.windows = stage.session().windows();
        seen.tree = all(&mut stage);
        seen.focus = stage.session().scene().focused();
        seen.next = stage.session().next_code();
        Self {
            stage,
            seen,
            fits,
            tried,
        }
    }

    /// The program.
    pub fn stage(&mut self) -> &mut Stage {
        &mut self.stage
    }

    /// Does something, unless that can't be done, and says what has changed.
    pub fn act(&mut self, told: &Told) -> &Step {
        let action = &told.action;
        let session = self.stage.session();
        let mut refused = refusal::before(action, session, &self.seen.tree);
        let about = About::of(action, session);
        if refused.is_none()
            && let Err(trap) = session.act(action)
            && session.stopped().is_none()
        {
            // The first line says what is wrong, and others what is on the screen.
            let message = trap.message().lines().next().unwrap_or_default();
            refused = Some(message.trim_end_matches(". On the screen are:").to_owned());
        }
        if self.fits {
            let size = self.stage.session().scene().window_size();
            grow(&mut self.stage, size.height);
        }
        let turns = self.stage.session().take_turns();
        let (states, sent) = self.told(&turns);
        let tree = all(&mut self.stage);
        let mut changes = Changes::between(&self.seen.tree, &tree);
        changes.without_scrolls(&about.around);
        let focus = self.stage.session().scene().focused();
        let is_new = focus != self.seen.focus && !focus.is_some_and(|f| about.inside.contains(&f));
        let outside = self.seen.outside.news(&mut self.stage);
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
            refused,
            states,
            sent,
            outside,
            changes,
            focus: is_new.then(|| {
                focus
                    .map(|node| self.name_of(node, &tree))
                    .unwrap_or_default()
            }),
            problems,
            stop: self.stage.stop(),
            goes_on: next.filter(|_| !is_told).map(|next| (next - time).max(0.0)),
            why: None,
        };
        if step.is_without_effect() {
            let scene = self.stage.session().scene();
            step.why = refusal::without_effect(action, scene, &tree);
        }
        self.seen.tree = tree;
        self.seen.focus = focus;
        self.seen.problems = kinds(&notes);
        self.seen.next = next;
        self.tried.notes = notes;
        self.tried.steps.push(step);
        self.tried.steps.last().expect("it was added")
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
        for (at, told) in steps.all.iter().enumerate() {
            let step = self.act(told);
            if step.stop.is_some() || step.refused.is_some() && !goes_on {
                let left = steps.all[at + 1..].iter();
                self.tried.left = left.map(|told| told.text.clone()).collect();
                return;
            }
        }
    }

    /// Everything that was done.
    pub fn end(mut self) -> Tried {
        self.tried.tree = self.stage.tree();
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
