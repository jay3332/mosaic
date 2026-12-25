//! Does things to a program, and says after each what has changed.

mod answer;
mod changes;
mod outside;
mod steps;

use mosaic_base::Span;
use mosaic_interp::tools::{Action, Turn};
use mosaic_scene::{NodeId, Place, Size};

use self::changes::{called, focused};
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
    /// What people had trouble with, once for each.
    problems: Vec<(String, Option<Span>)>,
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
    /// The program goes on by itself after this many ms. No time passes without `wait`.
    pub goes_on: Option<f64>,
}

/// A state that has another value.
#[derive(Clone, Debug, PartialEq)]
pub struct StateChange {
    /// Which one: `App/Row#2.draft`, or `todos.items` for a service.
    pub name: String,
    /// Its value before, as it would be written in the program.
    pub from: String,
    /// Its value now.
    pub to: String,
}

/// An event that a component of the program sent.
#[derive(Clone, Debug, PartialEq)]
pub struct SentEvent {
    /// The instance: `App/Row#2`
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
        seen.problems = tried.start_problems.clone();
        seen.windows = stage.session().windows();
        seen.tree = all(&mut stage);
        seen.focus = focused(&seen.tree).map(|view| view.node);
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
        let about = self.about(&told.action);
        let result = self.stage.session().act(&told.action);
        if self.fits {
            let size = self.stage.session().scene().window_size();
            grow(&mut self.stage, size.height);
        }
        let turns = self.stage.session().take_turns();
        let stop = self.stage.stop();
        let refused = match (&result, &stop) {
            (Err(trap), None) => Some(trap.message().to_owned()),
            _ => None,
        };
        let (states, sent) = self.told(&turns);
        let tree = all(&mut self.stage);
        let changes = Changes::between(&self.seen.tree, &tree);
        let view = focused(&tree);
        let focus = view.map(|view| view.node);
        let is_new = focus != self.seen.focus && (focus.is_none() || !about.contains(&focus));
        let focus_name = is_new.then(|| view.map(called).unwrap_or_default());
        let outside = self.seen.outside.news(&mut self.stage);
        let notes = self.stage.notes();
        let now = problems(&notes);
        let new = now.iter().filter(|p| !self.seen.problems.contains(p));
        let session = self.stage.session();
        let time = session.now();
        let step = Step {
            action: told.text.clone(),
            refused,
            states,
            sent,
            outside,
            changes,
            focus: focus_name,
            problems: new.cloned().collect(),
            stop,
            goes_on: session.next_code().map(|next| (next - time).max(0.0)),
        };
        self.seen.tree = tree;
        self.seen.focus = focus;
        self.seen.problems = now;
        self.tried.notes = notes;
        self.tried.steps.push(step);
        self.tried.steps.last().expect("it was added")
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

    /// The views that an action is about, so that nobody has to be told that they have the focus.
    fn about(&mut self, action: &Action) -> Vec<Option<NodeId>> {
        let target = match action {
            Action::Click(target)
            | Action::DoubleClick(target)
            | Action::Focus(target)
            | Action::Drag(target, _)
            | Action::Type(Some(target), _) => target,
            _ => return Vec::new(),
        };
        let session = self.stage.session();
        let found = session.find(target);
        let scene = session.scene();
        let mut all: Vec<Option<NodeId>> = Vec::new();
        let mut open = found;
        while let Some(node) = open.pop() {
            open.extend(scene.children(node));
            all.push(Some(node));
        }
        all
    }

    /// States and events of the program itself, out of all that happened.
    fn told(&mut self, turns: &[Turn]) -> (Vec<StateChange>, Vec<SentEvent>) {
        let play = self.stage.play();
        let is_own = |comp| {
            let span: Span = play.program.comps[comp].span;
            let path = &play.sources.file(span.file).path;
            !path.starts_with("std/")
        };
        let mut states: Vec<StateChange> = Vec::new();
        for change in turns.iter().flat_map(|turn| &turn.changes) {
            if !is_own(change.comp) {
                continue;
            }
            let name = format!("{}.{}", short(&change.path), change.cell);
            match states.iter_mut().find(|state| state.name == name) {
                Some(state) => state.to.clone_from(&change.to),
                None => states.push(StateChange {
                    name,
                    from: change.from.clone(),
                    to: change.to.clone(),
                }),
            }
        }
        states.retain(|state| state.from != state.to);
        let mut sent: Vec<SentEvent> = Vec::new();
        for event in turns.iter().flat_map(|turn| &turn.sent) {
            if !is_own(event.comp) {
                continue;
            }
            let name = |event: &str| event.split('(').next().unwrap_or_default().to_owned();
            let path = short(&event.path);
            match sent.last_mut() {
                Some(last) if last.path == path && name(&last.event) == name(&event.event) => {
                    last.event.clone_from(&event.event);
                    last.before += 1;
                }
                _ => sent.push(SentEvent {
                    path,
                    event: event.event.clone(),
                    before: 0,
                }),
            }
        }
        (states, sent)
    }
}

/// The path of an instance without what is the same for all.
fn short(path: &str) -> String {
    path.strip_prefix("service ").unwrap_or(path).to_owned()
}

/// Every view on the window, with a line for each.
fn all(stage: &mut Stage) -> Tree {
    let play = stage.play().clone();
    Tree::with_all(stage.session(), &play)
}

fn problems(notes: &Notes) -> Vec<(String, Option<Span>)> {
    let all = notes.problems.iter();
    all.map(|(problem, span)| {
        let text = format!("{}: {}", problem.kind.name(), problem.message);
        (text, *span)
    })
    .collect()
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
