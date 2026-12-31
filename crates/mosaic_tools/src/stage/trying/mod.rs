//! Does things to a program, and says after each what has changed.

mod answer;
mod changes;
mod refusal;
mod steps;
#[cfg(test)]
mod tests;
mod wait;

use std::collections::HashSet;
use std::convert::Infallible;

use mosaic_interp::tools::{Action, Handed, Held};
use mosaic_live::{
    Changed, Happened, Look, Lost, Moment, Named, Place, Problem, Program, Question, Sent, Stop,
};
use mosaic_scene::Size;

pub(crate) use self::changes::{called, parts};
use super::seen::ALL;
use super::{
    File, Film, Notes, Picture, Play, Refusal, Stage, Subject, Surroundings, Tree, TreeLine,
};
use crate::live::{SECRET, act_of, named, without_text};
use crate::workspace::Workspace;

pub(super) use answer::{difference, state_json, time};
pub use changes::{Changes, Moved, Part, ViewChange};
pub use steps::{Steps, Told};
pub use wait::Came;

/// A program that somebody tries: on a [`Stage`], or one that is running. On a stage it stays as it is between two actions, so there can be
/// more later.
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
/// import std.ui.{Button}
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
pub struct Attempt<P = Stage> {
    program: P,
    /// Which views to ask for.
    look: Look,
    /// Whether to look for what people have trouble with after each action. That takes longer than all the rest.
    with_notes: bool,
    /// What there was to see last.
    seen: Seen,
    film: Option<Film>,
    /// What stays down in a program that is running, which goes on after this.
    held: Vec<Action>,
    tried: Tried,
}

/// What there was to see at one moment.
#[derive(Default)]
struct Seen {
    moment: Moment,
    /// With a line for every view.
    tree: Tree,
    /// What people had trouble with: of which kind, and where that is made.
    problems: HashSet<(String, Option<Place>)>,
}

/// What was tried, and what came of it: the answer of `mosaic try`.
#[derive(Clone, Debug)]
pub struct Tried {
    /// What it is called, as in [`Sight::name`](super::Sight::name).
    pub name: String,
    /// What is around it.
    pub around: Surroundings,
    /// The size of the window at the start.
    pub size: Size,
    /// The files have been changed since, but have mistakes now, so this is a program that runs on as it was before.
    pub is_old: bool,
    /// What went out of the program when it started, and what it said then.
    pub start: Vec<Happened>,
    /// What people have trouble with before anything is done, and where the view is made.
    pub start_problems: Vec<Problem>,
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
    /// Whether anybody has looked for what people have trouble with.
    pub with_notes: bool,
    /// What is on the screen at the end.
    pub tree: Tree,
    /// Whether text also has the tree at the end. Programs always get it.
    pub with_tree: bool,
    /// Pictures that were made. What is on them is numbered like the actions, from 1. 0 is before the first one.
    pub files: Vec<File>,
}

/// One action, and everything that it changed.
#[derive(Clone, Debug, Default)]
pub struct Step {
    /// The action, as it is written.
    pub action: String,
    /// The name of the window that this and what follows is about, if it is another one than before.
    pub window: Option<String>,
    /// Why it couldn't be done, and what to do about that.
    pub refused: Option<String>,
    /// Why there was no answer. Then nothing is known about what came of the action.
    pub lost: Option<Lost>,
    /// What came of waiting for something.
    pub came: Option<Came>,
    /// States with another value.
    pub states: Vec<Changed>,
    /// Events that components of the program sent, in order.
    pub sent: Vec<Sent>,
    /// What went out of the program, and what it printed.
    pub outside: Vec<Happened>,
    /// What is different on the screen.
    pub changes: Changes,
    /// What has the focus now, if that is something else than before and than what the action was about. Empty if nothing has it.
    pub focus: Option<String>,
    /// What people have trouble with that wasn't there before.
    pub problems: Vec<Problem>,
    /// Why the program has stopped.
    pub stop: Option<Stop>,
    /// The program goes on by itself after this many ms, which is new since this action. On a stage no time passes without `wait`.
    pub goes_on: Option<f64>,
    /// Why nothing changed, if that is plain.
    pub why: Option<String>,
}

impl Attempt {
    /// Starts a program on a stage.
    pub fn begin(
        workspace: &Workspace,
        subject: &Subject,
        around: &Surroundings,
    ) -> Result<Self, Refusal> {
        Ok(Self::on(Stage::of(Play::new(workspace, subject, around)?)?))
    }

    /// Goes on with a program that is on a stage already.
    pub fn on(mut stage: Stage) -> Self {
        stage.begin_try();
        let around = stage.play().around.clone();
        let attempt = Self::with(stage, None, ALL, Some(around));
        attempt.expect("a stage always answers")
    }
}

impl Stage {
    /// Why an action can't be done now, as far as that is known before: in the words of an [`Attempt`], and without beginning one.
    pub(crate) fn refusal(&mut self, action: &Action) -> Option<String> {
        let mut moment = self.answer(&Question {
            look: Some(Look { named: true, ..ALL }),
            find: Found::names(action),
            ..Question::default()
        });
        let found = Found::of(action, std::mem::take(&mut moment.found));
        refusal::before(action, &found, &Seen::of(moment, &Notes::default()))
    }
}

impl<P: Program> Attempt<P> {
    /// Tries a program that is running, beginning with this window or with the first one.
    ///
    /// # Errors
    /// When the program doesn't answer.
    pub fn running(program: P, window: Option<u32>) -> Result<Self, Lost> {
        Self::with(program, window, Look::default(), None)
    }

    /// `around` is what is around a program on a stage. One that is running says so itself. Nobody asks that one for what it did at its
    /// start, or for problems, which would make its person wait after each action.
    fn with(
        mut program: P,
        window: Option<u32>,
        look: Look,
        around: Option<Surroundings>,
    ) -> Result<Self, Lost> {
        let with_notes = around.is_some();
        let look = Look {
            named: true,
            ..look
        };
        let mut moment = program.ask(&Question {
            window,
            look: Some(look.clone()),
            notes: with_notes,
            since: with_notes.then_some(0),
            ..Question::default()
        })?;
        let notes = Notes::of(&mut moment);
        let open = moment.windows.iter();
        let open = open.clone().find(|one| one.number == moment.window);
        let [width, height] = open.map_or([0.0; 2], |open| open.size);
        let tried = Tried {
            name: super::heading(&moment),
            around: around.unwrap_or_else(|| super::around(&moment)),
            size: Size::new(width, height),
            is_old: moment.is_old,
            start: std::mem::take(&mut moment.happened),
            start_problems: notes.problems.clone(),
            start_stop: notes.stop.clone(),
            steps: Vec::new(),
            left: Vec::new(),
            usable: Vec::new(),
            notes,
            with_notes,
            tree: Tree::default(),
            with_tree: false,
            files: Vec::new(),
        };
        Ok(Self {
            program,
            look,
            with_notes,
            seen: Seen::of(moment, &tried.notes),
            film: None,
            held: Vec::new(),
            tried,
        })
    }

    /// Takes a picture now and after each action from now on. How many actions there are decides how large pictures can be on one sheet,
    /// unless there is a `scale`.
    ///
    /// # Errors
    /// When a program that is running doesn't answer.
    pub fn begin_film(&mut self, steps: &Steps, scale: Option<f32>) -> Result<(), Lost> {
        let before = self.tried.steps.len();
        let numbered = steps.all.iter().zip(before + 1..);
        let mut labels = vec!["at the start".to_owned()];
        labels.extend(numbered.map(|(told, at)| format!("{at} {}", told.text)));
        let mut film = self.film(&labels, scale);
        film.take(&mut self.program, self.seen.moment.window, &labels[0])?;
        self.film = Some(film);
        Ok(())
    }

    fn film(&self, labels: &[String], scale: Option<f32>) -> Film {
        Film::new(&self.seen.moment, &self.tried.around, labels, scale)
    }

    /// The pictures since [`begin_film`](Self::begin_film), and takes no more.
    pub fn end_film(&mut self) -> Option<Film> {
        self.film.take()
    }

    /// A picture of the window as it is now, with as many pixels as are good to look at if there is no `scale`.
    ///
    /// # Errors
    /// When a program that is running doesn't answer.
    pub fn picture(&mut self, scale: Option<f32>) -> Result<Picture, Lost> {
        let mut film = self.film(&[], scale);
        film.take(&mut self.program, self.seen.moment.window, "")?;
        Ok(film.single(0))
    }

    /// Does something, unless that can't be done, and says what has changed.
    pub fn act(&mut self, told: &Told) -> &Step {
        let step = self.try_to(&told.action);
        let mut step = step.unwrap_or_else(|lost| Step {
            lost: Some(lost),
            ..Step::default()
        });
        if step.action.is_empty() {
            step.action.clone_from(&told.text);
        }
        if let Some(film) = &mut self.film {
            let end = if step.is_done() {
                ""
            } else {
                ": can't be done"
            };
            let label = format!("{} {}{end}", self.tried.steps.len() + 1, step.action);
            let taken = film.take(&mut self.program, self.seen.moment.window, &label);
            step.lost = step.lost.or(taken.err());
        }
        self.tried.steps.push(step);
        self.tried.steps.last().expect("it was added")
    }

    fn try_to(&mut self, action: &Action) -> Result<Step, Lost> {
        let (mut window, mut found) = self.find(action)?;
        let mut last = None;
        if !self.seen.moment.is_still && refusal::before(action, &found, &self.seen).is_some() {
            // That goes by what there was to see a moment ago, and the program goes on by itself.
            let old = std::mem::take(&mut self.seen);
            self.look_at(old.moment.window, &Question::default())?;
            let (other, now) = self.find(action)?;
            (window, found) = (window.or(other), now);
            last = Some(old).filter(|old| old.moment.window == self.seen.moment.window);
        }
        let mut step = Step {
            window,
            ..Step::default()
        };
        if self.seen.moment.windows.is_empty() {
            let ended = "the program has ended, because its window is closed";
            step.refused = Some(ended.to_owned());
            return Ok(step);
        }
        if self.types_secret(action, &found) {
            step.action = without_text(action).unwrap_or_default();
        }
        if let Some(refused) = refusal::before(action, &found, &self.seen) {
            step.refused = Some(refused);
            return Ok(step);
        }
        let view = found.the_one();
        let about = About::of(action, &found.all, &self.seen.moment);
        // What has happened by itself since the last answer belongs to this one.
        let since = last.as_ref().unwrap_or(&self.seen).moment.entry;
        let mut now = self.program.ask(&Question {
            window: Some(self.seen.moment.window),
            act: act_of(action, view),
            wait: wait::of(action),
            look: Some(self.look.clone()),
            notes: self.with_notes,
            since: Some(since),
            ..Question::default()
        })?;
        self.remember_held(action);
        if now.is_secret {
            step.action = without_text(action).unwrap_or_default();
        }
        if let Some(refused) = &now.refused {
            let covered = refusal::covered(refused, view, &self.seen);
            step.refused = Some(covered.unwrap_or_else(|| refused.why.clone()));
        }
        let seen = std::mem::take(&mut self.seen);
        let before = last.unwrap_or(seen);
        let notes = Notes::of(&mut now);
        step.states = std::mem::take(&mut now.changed);
        step.sent = std::mem::take(&mut now.sent);
        step.outside = std::mem::take(&mut now.happened);
        step.stop = notes.stop.clone();
        if now.windows.is_empty() {
            step.outside.push(Happened {
                kind: "the program".to_owned(),
                what: "has ended".to_owned(),
            });
        }
        let new = notes.problems.iter();
        let new = new.filter(|problem| !before.problems.contains(&kind_of(problem)));
        step.problems = new.cloned().collect();
        let seen = Seen::of(now, &notes);
        let (was, now) = (&before.moment, &seen.moment);
        let is_closed = !now.windows.iter().any(|one| one.number == was.window);
        if !is_closed {
            step.changes = Changes::between(&before.tree, &seen.tree);
            step.changes.without_scrolls(&about.around);
        }
        // Nobody has to hear about the same moment twice, and whoever waits knows that something comes.
        let waits = matches!(action, Action::Wait(_) | Action::WaitFor(..));
        let is_told = now.next == was.next || waits;
        let next = now.next.filter(|_| !is_told);
        step.goes_on = next.map(|next| (next - now.now).max(0.0));
        // Whoever clicks a button knows that it has the focus then.
        let focus = now.focus.first();
        let is_new = focus != was.focus.first() && !is_closed;
        let is_plain = focus.is_some_and(|focus| about.inside.contains(focus));
        if is_new && (!is_plain || step.is_without_effect()) {
            step.focus = Some(name_of(&now.focus, &seen.tree));
        }
        if let (Action::WaitFor(what, _), Some(waited)) = (action, &now.waited) {
            let is_alone = self.with_notes;
            match wait::came(what, waited, &seen, is_alone) {
                Ok(came) => step.came = Some(came),
                // Why the program has stopped is said by itself.
                Err(why) if step.stop.is_none() => step.refused = Some(why),
                Err(_) => {}
            }
        }
        if step.is_without_effect() {
            step.why = refusal::without_effect(action, view, &seen);
        }
        self.seen = seen;
        self.tried.notes = notes;
        Ok(step)
    }

    /// Remembers how to let go of what an action holds in a program that goes on without this.
    fn remember_held(&mut self, action: &Action) {
        match action {
            Action::Hold(held) if !self.with_notes => {
                self.held.push(Action::Release(held.clone()));
            }
            Action::Release(_) => self.held.retain(|other| other != action),
            _ => {}
        }
    }

    /// Finds the views that an action can mean, and goes to the window that has them. If that is another one than before, its name comes
    /// too.
    fn find(&mut self, action: &Action) -> Result<(Option<String>, Found), Lost> {
        let before = self.seen.moment.window;
        let mut question = Question {
            window: Some(before),
            find: Found::names(action),
            ..Question::default()
        };
        if !question.find.is_empty() {
            let now = self.program.ask(&question)?;
            (self.seen.moment.found, self.seen.moment.windows) = (now.found, now.windows);
        }
        let open = self.seen.moment.windows.iter().map(|one| one.number);
        let open: Vec<u32> = open.collect();
        let is_open = open.contains(&before);
        let is_there = |moment: &Moment| moment.found.first().is_some_and(|all| !all.is_empty());
        let mut window = match open.first() {
            _ if is_open => before,
            // The one before is closed.
            Some(first) => *first,
            None => return Ok((None, Found::default())),
        };
        if !question.find.is_empty() && !(is_open && is_there(&self.seen.moment)) {
            for other in open.into_iter().filter(|other| *other != before) {
                question.window = Some(other);
                if is_there(&self.program.ask(&question)?) {
                    window = other;
                    break;
                }
            }
        }
        let mut name = None;
        if window != before {
            self.look_at(window, &question)?;
            let mut windows = self.seen.moment.windows.iter();
            let found = windows.find(|one| one.number == window);
            name = found.map(|window| window.name.clone());
        }
        let found = std::mem::take(&mut self.seen.moment.found);
        Ok((name, Found::of(action, found)))
    }

    /// Looks at a window anew, also for the views that a question names.
    fn look_at(&mut self, window: u32, question: &Question) -> Result<(), Lost> {
        let mut moment = self.program.ask(&Question {
            window: Some(window),
            look: Some(self.look.clone()),
            notes: self.with_notes,
            ..question.clone()
        })?;
        let notes = Notes::of(&mut moment);
        self.seen = Seen::of(moment, &notes);
        Ok(())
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
                let is_over = step.stop.is_some()
                    || step.lost.is_some()
                    || step.refused.is_some() && !goes_on;
                after(self)?;
                if is_over {
                    break;
                }
            }
        }
        let left: Vec<&Told> = all.collect();
        let left = left.into_iter().map(|told| self.left(told));
        self.tried.left = left.collect();
        Ok(())
    }

    /// An action that nobody has tried, as it is written. Without its text, if that may be a password: its field may not even be there yet.
    fn left(&mut self, told: &Told) -> String {
        let text = match &told.action {
            Action::Type(..) | Action::Paste(_, Handed::Text(_)) => {
                let question = Question {
                    window: Some(self.seen.moment.window),
                    find: Found::names(&told.action),
                    ..Question::default()
                };
                let found = self.program.ask(&question);
                let found = found.map_or(Vec::new(), |moment| moment.found);
                let found = Found::of(&told.action, found);
                let is_known =
                    found.the_one().is_some() && !self.types_secret(&told.action, &found);
                (!is_known).then(|| without_text(&told.action)).flatten()
            }
            _ => None,
        };
        text.unwrap_or_else(|| told.text.clone())
    }

    /// Whether an action types into a field for a password, as far as can be seen.
    fn types_secret(&self, action: &Action, found: &Found) -> bool {
        let views = match action {
            Action::Type(Some(_), _) | Action::Paste(Some(_), Handed::Text(_)) => {
                [&found.all[..], &found.fields].concat()
            }
            Action::Type(None, _)
            | Action::Paste(None, Handed::Text(_))
            | Action::Press(_)
            | Action::Hold(Held::Key(_))
            | Action::Release(Held::Key(_)) => self
                .seen
                .moment
                .focus
                .first()
                .copied()
                .into_iter()
                .collect(),
            _ => return false,
        };
        let lines = &self.seen.moment.views;
        views.iter().any(|view| {
            let Some(at) = lines.iter().position(|line| line.number == *view) else {
                return false;
            };
            let depth = lines[at].depth;
            let inside = lines[at + 1..].iter().take_while(|line| line.depth > depth);
            std::iter::once(&lines[at])
                .chain(inside)
                .any(|line| line.states.contains(&SECRET))
        })
    }

    /// What was done until now.
    pub fn tried(&self) -> &Tried {
        &self.tried
    }

    /// Everything that was done. A program that is running gets back what is still held.
    pub fn end(mut self) -> Tried {
        for release in std::mem::take(&mut self.held) {
            // If it doesn't answer any more, nothing is held there either.
            let _ = self.program.ask(&Question {
                window: Some(self.seen.moment.window),
                act: act_of(&release, None),
                ..Question::default()
            });
        }
        if self.tried.steps.is_empty() && self.tried.left.is_empty() {
            self.tried.usable = refusal::usable(&self.seen.moment.views);
        }
        self.tried.tree = self.seen.tree.folded();
        self.tried
    }
}

impl Seen {
    fn of(moment: Moment, notes: &Notes) -> Self {
        Self {
            tree: Tree::with_all(&moment.views),
            problems: notes.problems.iter().map(kind_of).collect(),
            moment,
        }
    }
}

fn kind_of(problem: &Problem) -> (String, Option<Place>) {
    (problem.kind.clone(), problem.place.clone())
}

/// The views that an action can mean.
#[derive(Default)]
struct Found {
    /// By the name that the action has for them, and only one if the action says which.
    all: Vec<u64>,
    /// Text fields that are called this or say this, for typing.
    fields: Vec<u64>,
    /// How many there are by that name.
    count: usize,
}

impl Found {
    /// What to ask for.
    fn names(action: &Action) -> Vec<Named> {
        let Some(target) = refusal::target_of(action) else {
            return Vec::new();
        };
        let mut names = vec![named(target).0];
        let is_for_fields = matches!(
            action,
            Action::Type(..) | Action::Paste(..) | Action::Select(..)
        );
        if let (true, Named::Text(text)) = (is_for_fields, &names[0]) {
            names.push(Named::Field(text.clone()));
        }
        names
    }

    fn of(action: &Action, found: Vec<Vec<u64>>) -> Self {
        let mut found = found.into_iter().map(Some).chain([None, None]);
        let mut next = || found.next().flatten().unwrap_or_default();
        let (mut all, mut fields) = (next(), next());
        let count = all.len();
        let nth = refusal::target_of(action).and_then(|target| named(target).1);
        if let Some(nth) = nth {
            all = nth
                .checked_sub(1)
                .and_then(|at| all.get(at).copied())
                .into_iter()
                .collect();
            fields.clear();
        }
        Self { all, fields, count }
    }

    /// The view that an action is about, if nothing speaks [against it](refusal::before). A text field is found by itself among several
    /// views with the same words.
    fn the_one(&self) -> Option<u64> {
        match (&self.fields[..], &self.all[..]) {
            ([field], _) => Some(*field),
            (_, [view]) => Some(*view),
            _ => None,
        }
    }
}

/// How a tree calls a view, or the one around it that has a line. `path` has the view and all around it, from the inside out, and nothing
/// for no view.
fn name_of(path: &[u64], tree: &Tree) -> String {
    let mut lines = path.iter().filter_map(|view| tree.line_of(*view));
    match lines.next() {
        Some(line) => called(&line.view),
        None if path.is_empty() => String::new(),
        None => "something that can't be seen".to_owned(),
    }
}

/// What an action is about.
#[derive(Default)]
struct About {
    /// The view and all in it, so that nobody has to be told that they have the focus.
    inside: HashSet<u64>,
    /// The views around it, which are scrolled to show it.
    around: Vec<u64>,
}

impl About {
    fn of(action: &Action, found: &[u64], moment: &Moment) -> Self {
        let mut about = Self::default();
        let views = &moment.views;
        for (nth, view) in found.iter().enumerate() {
            let Some(at) = views.iter().position(|one| one.number == *view) else {
                continue;
            };
            let depth = views[at].depth;
            let inside = views[at + 1..].iter();
            let inside = inside.take_while(|view| view.depth > depth);
            about.inside.insert(*view);
            about.inside.extend(inside.map(|view| view.number));
            if nth == 0 && !matches!(action, Action::Scroll(..)) {
                let around = refusal::around(views, at).skip(1);
                about.around = around.map(|view| view.number).collect();
            }
        }
        about
    }
}
