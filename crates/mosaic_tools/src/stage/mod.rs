//! A stage: a component, or a whole app, that runs without a window, to be looked at and used by tools.
//!
//! Everything that shows a program begins here: `mosaic tree`, `render`, `try`, editors, and the server for agents.
//!
//! 1. [`open`] finds what somebody means with `counter.mos`, `InviteRow` or `/message/1`: a [`Workspace`] and a [`Subject`].
//! 2. [`Surroundings`] say what is around it: properties, size, dark, theme, language, stand-ins for services, time.
//! 3. [`Stage::open`] checks the program, starts it, and lets it go on until it waits for something.
//!
//! ```
//! use mosaic_tools::Workspace;
//! use mosaic_tools::stage::{Extent, Stage, Subject, Surroundings};
//!
//! let mut workspace = Workspace::in_memory("app");
//! workspace.set_modules(&[("greeting.mos", "\
//! export component Greeting {
//!   property name: string
//!   \"Hello, $name\"
//! }
//! ")]);
//! let subject = Subject::find(&workspace, "Greeting")?;
//! let around = Surroundings { size: Some(Extent { width: 200.0, height: None }), ..Surroundings::default() };
//! let mut stage = Stage::open(&workspace, &subject, &around)?;
//! assert!(stage.stop().is_none());
//! assert!(stage.session().tree().contains("\"Hello, Ana de Vries\""));
//! // Nobody has said what the name is, so it was made up, and is the same every time.
//! assert_eq!(stage.samples()[0].0, "name");
//!
//! // Another one with the same program, which isn't checked again.
//! let dark = Surroundings { dark: true, ..around };
//! let mut other = Stage::open(&workspace, &subject, &dark)?;
//! assert!(other.session().picture() != stage.session().picture());
//!
//! // After an edit, the state stays.
//! workspace.set_modules(&[("greeting.mos", "\
//! export component Greeting {
//!   property name: string
//!   \"Good morning, $name\"
//! }
//! ")]);
//! stage.reload(&workspace)?;
//! assert!(stage.session().tree().contains("Good morning"));
//! # Ok::<_, mosaic_tools::stage::Refusal>(())
//! ```
//!
//! # What a stage promises
//!
//! - **The same every time.** Clocks, random numbers and made-up values are always the same, and nothing depends on the
//!   machine.
//! - **Nothing gets out.** The network, files and foreign code are never reached. Only the program's own pictures are read, those
//!   of `asset`. What the program asked for is in [`Stage::unanswered`], and what waits for it shows how it waits. A stand-in
//!   answers: `services` in the surroundings.
//! - **It ends.** Code that never ends is stopped, and [`Stage::stop`] says where.
//! - **Only what matters counts.** A program with errors isn't run, and [`Refusal::Errors`] leads to what `mosaic check` says.
//!   But errors in files that the subject doesn't need, directly or through others, don't prevent it: it runs without those
//!   files, and [`Play::left_out`] names them.
//!
//! # What it costs
//!
//! Checking is what takes time, and happens once after each change: the [`Workspace`] keeps the result, of which every stage only
//! copies what its subject reaches. Of the library, only what the program uses is checked at all.
//!
//! # For what comes later
//!
//! - `mosaic run` has windows and a world outside of its own, so it takes the [`Play`] and not the stage.
//! - `mosaic approve` needs what [`crate::test`] finds. Tests make a program of their own, because they need no subject.
//! - A test called `sample` is to give values for properties, in place of those made from types.

mod notes;
mod offstage;
mod render;
mod script;
mod seen;
mod subject;
mod surroundings;
#[cfg(test)]
mod tests;
mod tree;
mod trying;

use mosaic_base::Span;
use mosaic_interp::data::Data;
use mosaic_interp::tools::{Action, Restored, Session, sample};
use mosaic_interp::{Code, Options};
use mosaic_scene::{Problem, ProblemKind, Size};

pub use notes::{Notes, Stop};
pub use offstage::Offstage;
pub use render::{File, Film, Picture, Place, Rendered, SIDE, Shot, Shots};
pub use script::Play;
pub(crate) use script::Script;
pub use seen::{Seen, Sight};
pub use subject::{Subject, components, open, stand_ins, themes};
pub use surroundings::{Extent, Setting, Surroundings, Time};
pub use tree::{More, Tree, TreeLine};
pub use trying::{
    Attempt, Changes, Happened, Moved, Part, SentEvent, StateChange, Step, Steps, Told, Tried,
    ViewChange,
};

use crate::answer::{Answer, Failure};
use crate::report::View;
use crate::workspace::Workspace;

/// How high a window is before anybody knows what is in it: like a phone.
const HIGH: f32 = 844.0;
/// The most pixels that a window has from side to side and from top to bottom. A picture of the largest needs 1 GB.
pub(crate) const MOST: f32 = 16_384.0;

/// Steps of the program after which it counts as endless. That is about a second.
const STEPS: u64 = 100_000_000;

/// How long motion has to come to rest before a look, in ms. What still moves then moves for ever.
const REST: f64 = 1000.0;
/// The time between two pictures on most displays.
const FRAME: f64 = 1000.0 / 60.0;

/// Why something can't be shown.
#[derive(Clone, Debug)]
pub enum Refusal {
    /// Something was asked for that isn't there or makes no sense.
    Failure(Failure),
    /// The program has errors. [`Workspace::report`] with this view has them.
    Errors(View),
}

impl Refusal {
    /// The answer to give in place of what was asked for. For errors, it is that of `mosaic check`.
    pub fn answer<'a>(&'a self, workspace: &'a Workspace) -> Box<dyn Answer + 'a> {
        match self {
            Self::Failure(failure) => Box::new(failure.clone()),
            Self::Errors(view) => Box::new(workspace.report(*view)),
        }
    }
}

impl From<Failure> for Refusal {
    fn from(failure: Failure) -> Self {
        Self::Failure(failure)
    }
}

/// A program that runs without a window. The [module](self) says more.
///
/// Its [session](Self::session) does the rest: it takes actions, lets time pass, and gives trees, pictures and problems.
pub struct Stage {
    play: Play,
    session: Session,
}

impl Stage {
    /// Shows something of a program, which goes on until it waits. If it stops, that is in [`Self::stop`].
    pub fn open(
        workspace: &Workspace,
        subject: &Subject,
        around: &Surroundings,
    ) -> Result<Self, Refusal> {
        Ok(Self::of(Play::new(workspace, subject, around)?)?)
    }

    /// Shows what is ready.
    pub fn of(mut play: Play) -> Result<Self, Failure> {
        let mut session = start(&play)?;
        if play.around.text_scale != 1.0 {
            play.setup.tokens = larger_text(&mut session, play.around.text_scale);
            session = start(&play)?;
        }
        let mut stage = Self { play, session };
        stage.fit();
        stage.prepare()?;
        Ok(stage)
    }

    /// Does what is to be done before anybody looks, and lets what moves because of it come to rest.
    fn prepare(&mut self) -> Result<(), Failure> {
        let steps = Steps::read(&self.play.around.after)?.all;
        for told in &steps {
            if let Err(trap) = self.session.act(&told.action) {
                if self.session.stopped().is_some() {
                    break;
                }
                // The first line says what is wrong, and the others what is on the screen.
                let mut lines = trap.message().lines();
                let why = lines.next().unwrap_or_default();
                let failure = Failure::usage(format!("`{}` can't be done: {why}", told.text));
                return Err(lines.fold(failure, Failure::hint));
            }
            if matches!(told.action, Action::Focus(_)) {
                // Whoever wants to see what has the focus wants to see how it shows that.
                let scene = self.session.scene();
                let node = scene.focused();
                scene.focus(node, true);
            }
        }
        if steps.is_empty() {
            return Ok(());
        }
        let end = self.session.now() + REST;
        while let Some(next) = self.session.next()
            && self.session.next_code().is_none_or(|code| next < code)
            && next < end
        {
            let wait = (next - self.session.now()).max(FRAME);
            if self.session.advance(wait).is_err() {
                break;
            }
        }
        let is_resized = |told: &Told| matches!(told.action, Action::Resize(_));
        if !steps.iter().any(is_resized) {
            self.fit();
        }
        Ok(())
    }

    /// Makes the window as high as what is in it, if nobody said how high it is.
    fn fit(&mut self) {
        if self.play.size().height.is_none() {
            let most = (MOST / self.play.around.scale).floor();
            let size = Size::new(
                self.play.setup.size.width,
                height(&mut self.session).min(most),
            );
            self.session.resize(size);
        }
    }

    /// Goes on with the program as it is now, after a change in the workspace. State stays where it still fits, as in
    /// [`Session::reload`]. If this fails, nothing has happened to the stage.
    pub fn reload(&mut self, workspace: &Workspace) -> Result<Restored, Refusal> {
        let play = Play::new(workspace, &self.play.subject, &self.play.around)?;
        let restored = self.session.reload(play.program.clone());
        let restored = restored.map_err(|wrong| Failure::usage(wrong.to_string()))?;
        let tokens = std::mem::take(&mut self.play.setup.tokens);
        self.play = play;
        self.play.setup.tokens = tokens;
        if self.play.size().height.is_none() {
            // What fills the window would be as high as it was before.
            self.session.resize(self.play.setup.size);
            self.fit();
        }
        Ok(restored)
    }

    /// The program that runs.
    pub fn session(&mut self) -> &mut Session {
        &mut self.session
    }

    /// What is shown, and what is around it.
    pub fn play(&self) -> &Play {
        &self.play
    }

    /// What is outside of the program: its files, what it has printed, and what it waits for.
    pub fn outside(&mut self) -> &mut Offstage {
        let outside = self.session.platform();
        outside.expect("a stage begins with it, and a session keeps its platform")
    }

    /// What is shown, for a heading: `InviteRow`, or `Mail /message/1` for an app. With several windows also the title of this
    /// one if the program gave it one, or its name in the program.
    pub fn name(&mut self) -> String {
        let mut name = match (&self.play.subject, &self.play.program.app) {
            (Subject::App(place), Some(app)) => match place {
                Some(place) => format!("{} {place}", app.name),
                None => app.name.to_string(),
            },
            (subject, _) => subject.to_string(),
        };
        if self.session.windows().len() > 1 {
            let window = self.session.window();
            let titles = &self.outside().memory.titles;
            let title = titles.iter().rev().find(|(of, _)| *of == window);
            if let Some((_, title)) = title {
                name.push_str(&format!(" {title:?}"));
            } else if let Some(app) = &self.play.program.app
                && let Some(declared) = app.windows.get(window as usize)
            {
                name.push_str(&format!(" {}", declared.name));
            }
        }
        name
    }

    /// What is on the window of the session.
    pub fn tree(&self) -> Tree {
        Tree::of(&self.session, &self.play)
    }

    /// What is wrong on that window, and what isn't as it would be outside.
    pub fn notes(&mut self) -> Notes {
        let window = self.session.scene().root();
        let is_component = matches!(self.play.subject, Subject::Component { .. });
        let problems = self.session.problems(self.play.around.touch).into_iter();
        // The window is just as large as a component that is shown by itself, which leaves no room for a ring around it.
        let is_cut = |problem: &Problem| {
            problem.kind == ProblemKind::FocusRing && problem.other == Some(window)
        };
        let problems = problems.filter(|problem| !(is_component && is_cut(problem)));
        let problems = problems.map(|problem| {
            // Where it is written, or used if it is of the library, says most about what is wrong.
            let places = self.session.sources_of(problem.node);
            let is_own = |span: &&Span| self.play.is_own(**span);
            let place = places.iter().find(is_own).or(places.last());
            (problem, place.copied())
        });
        let problems = problems.collect();
        let made_up = self.samples().into_iter();
        Notes {
            problems,
            stop: self.stop(),
            made_up: made_up
                .map(|(name, value)| (name, value.to_string()))
                .collect(),
            unanswered: self.unanswered(),
            printed: self.outside().memory.printed.clone(),
            left_out: self.play.left_out.clone(),
            sources: self.play.sources.clone(),
        }
    }

    /// Why the program has stopped, if it has.
    pub fn stop(&self) -> Option<Stop> {
        let trap = self.session.stopped()?;
        let message = match trap.code() {
            Code::Interrupted => "this doesn't end, or needs far too long".to_owned(),
            _ => trap.message().to_owned(),
        };
        let hint = match trap.code() {
            Code::Unsupported => self.play.missing(&message),
            _ => None,
        };
        Some(Stop {
            code: trap.code().name(),
            message,
            hint,
            // Something without a place in the program has an empty one.
            span: trap.span().filter(|span| *span != Span::default()),
        })
    }

    /// Values that were made up because nobody gave them: properties by name.
    pub fn samples(&mut self) -> Vec<(String, Data)> {
        let program = self.play.program.clone();
        let path = self.play.setup.component.as_deref();
        let Some(comp) = program
            .comps
            .iter()
            .find(|comp| Some(comp.path.as_str()) == path)
        else {
            return Vec::new();
        };
        let props = comp.props.iter().filter(|prop| prop.default.is_none());
        let cells = props.map(|prop| &comp.cells[prop.cell]);
        let given = &self.play.around.props;
        let open = cells.filter(|cell| !given.iter().any(|(name, _)| cell.name == name.as_str()));
        let open: Vec<_> = open.map(|cell| (cell.name.to_string(), cell.ty)).collect();
        let runtime = self.session.runtime();
        let sampled = open.into_iter().filter_map(|(name, ty)| {
            let value = sample(runtime, ty, &name)?;
            Some((name, value))
        });
        sampled.collect()
    }

    /// What the program has asked for outside of itself and got no answer to: `GET https://example.com/people`.
    pub fn unanswered(&mut self) -> Vec<String> {
        self.outside().unanswered.clone()
    }

    /// Where something is in the source: `src/main.mos:12:3`.
    pub fn place(&self, span: Span) -> String {
        self.play.sources.locate(span)
    }
}

fn start(play: &Play) -> Result<Session, Failure> {
    let mut platform = Box::new(Offstage::new(&play.around));
    platform.assets = play.places.clone();
    let options = Options {
        step_limit: Some(STEPS),
        ..Options::default()
    };
    let session = Session::start(play.program.clone(), platform, play.setup.clone(), options);
    session.map_err(|wrong| Failure::usage(wrong.to_string()))
}

/// How high the window has to be for what is in it, for an [`Extent`] without a height. In front of it can be anything, which gets the
/// usual height. The window should have [`Setup::size`](mosaic_interp::tools::Setup::size) of the [`Play`] while this is asked: what
/// fills it is as high as it is.
pub fn height(session: &mut Session) -> f32 {
    match bottom(session) {
        Some(lowest) if lowest >= 1.0 => lowest.ceil(),
        _ => HIGH,
    }
}

/// How far what is in the window reaches down. Nothing if something is in front of it.
fn bottom(session: &mut Session) -> Option<f32> {
    let scene = session.scene();
    let bottom = |node| scene.rect(node).map(|(at, size)| at.y + size.height);
    let lowest = scene
        .children(scene.root())
        .filter_map(bottom)
        .fold(0.0, f32::max);
    scene.open_layers().next().is_none().then_some(lowest)
}

/// The tokens for text and controls with larger sizes, for [`Setup::tokens`](mosaic_interp::tools::Setup::tokens). The program has to
/// have its own ones when this is asked.
pub fn larger_text(session: &mut Session, scale: f32) -> Vec<(String, Data)> {
    let program = session.program().clone();
    let names = program.tokens.iter().map(|token| token.name.as_str());
    let scale = |value: &mut Data| {
        if let Data::Float(size) = value {
            *size = (*size * f64::from(scale) * 2.0).round() / 2.0;
        }
    };
    let mut tokens = Vec::new();
    for name in names.filter(|name| name.starts_with("font.") || name.starts_with("control.")) {
        let Some(mut value) = session.token(name) else {
            continue;
        };
        match &mut value {
            Data::Struct(_, fields) => {
                let sizes = fields
                    .iter_mut()
                    .filter(|(name, _)| matches!(name.as_str(), "size" | "line"));
                sizes.for_each(|(_, value)| scale(value));
            }
            value => scale(value),
        }
        tokens.push((name.to_owned(), value));
    }
    tokens
}
