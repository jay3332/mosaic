//! A stage: a component, or a whole app, that runs without a window, to be looked at and used by tools.
//!
//! Everything that shows a program begins here: `mosaic tree`, `render`, `try`, editors, and the server for agents.
//!
//! 1. [`open`] finds what somebody means with `counter.mos`, `InviteRow` or `/message/1`: a [`Workspace`] and a [`Subject`]. [`open_test`]
//!    finds a test, of which the stage shows the end.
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

mod fonts;
mod logged;
mod notes;
mod offstage;
mod outside;
mod render;
mod script;
mod seen;
mod states;
mod subject;
mod surroundings;
mod tested;
#[cfg(test)]
mod tests;
mod tree;
mod trying;

use std::collections::HashMap;
use std::rc::Rc;

use mosaic_base::Span;
use mosaic_interp::data::Data;
use mosaic_interp::platform::OperationId;
use mosaic_interp::tools::{
    Action, Beside, Goes, IsOwn, Restored, Session, sample, without_secrets,
};
use mosaic_interp::{Code, Look, Options};
use mosaic_live::{Act, Lost, Moment, Pixels, Program, Question, Refused, Stop, Wait, Waited};
use mosaic_paint::Pixmap;
use mosaic_scene::{Input, Size};

pub use fonts::OwnFonts;
pub use logged::Lines;
pub use notes::Notes;
pub(crate) use notes::stop_text;
pub use offstage::Offstage;
pub use render::{File, Film, Picture, Place, Rendered, SIDE, Shot, Shots};
pub use script::{Play, is_only_in_cells};
pub(crate) use script::{Ready, Script, Watcher};
pub use seen::{Seen, Sight};
pub use states::States;
pub use subject::{Subject, components, open, stand_ins, themes};
pub use surroundings::{Extent, Setting, Surroundings, Time};
pub use tested::{open_test, test_names};
pub use tree::{More, Tree, TreeLine};
pub use trying::{Attempt, Came, Changes, Moved, Part, Step, Steps, Told, Tried, ViewChange};
pub(crate) use trying::{called, parts};

use self::outside::Known;
use self::tested::Section;
use crate::answer::{Answer, Failure};
use crate::live::{self, Journal, Origin};
use crate::report::View;
use crate::workspace::Workspace;

/// How high a window is before anybody knows what is in it: like a phone.
const HIGH: f32 = 844.0;
/// The most pixels that a window has from side to side and from top to bottom. A picture of the largest needs 1 GB.
pub(crate) const MOST: f32 = 16_384.0;

/// Steps of the program after which it counts as endless. That is about a second.
const STEPS: u64 = 100_000_000;

/// How much of its stack a program may use: enough for the deepest of programs. The command and the server for agents give their threads 128 MB.
const STACK_LIMIT: usize = 32 << 20;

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
/// Its [session](Self::session) does the rest: it takes actions, lets time pass, and gives trees, pictures and problems. As a [`Program`]
/// it answers the same questions as one that is running. Its time stands still until somebody waits.
pub struct Stage {
    play: Play,
    session: Session,
    /// The window gets higher when something in it needs that, because nobody said how high it is and somebody tries the program.
    grows: bool,
    /// What went out of the program, as far as it is in the journal already.
    known: Known,
    journal: Journal,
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
        let is_test = matches!(play.subject, Subject::Test { .. });
        if play.around.text_scale != 1.0 && !is_test {
            play.setup.tokens = larger_text(&mut session, play.around.text_scale);
            session = start(&play)?;
        }
        let mut stage = Self {
            play,
            session,
            grows: false,
            known: Known::default(),
            journal: Journal::default(),
        };
        match stage.has_test() {
            true => stage.show_end()?,
            false => stage.fit(),
        }
        stage.prepare()?;
        Ok(stage)
    }

    /// The same for whoever only looks: the app has all of its windows open, also those that nobody has asked for yet. After steps it has what
    /// these lead to.
    pub fn to_look_at(play: Play) -> Result<Self, Failure> {
        let mut stage = Self::of(play)?;
        if matches!(stage.play.subject, Subject::App(_)) && stage.play.around.after.is_empty() {
            stage.session.open_windows();
            stage.fit();
            stage.fit_others();
        }
        Ok(stage)
    }

    /// Gives each window but the first the size that it has in the `app`, unless somebody has said how large all of them are.
    fn fit_others(&mut self) {
        if self.play.around.size.is_some() || self.play.is_in_cells() {
            return;
        }
        let first = self.session.window();
        let scale = self.session.setup().scale;
        for window in self.session.windows() {
            if window != first {
                let Extent { width, height } = self.play.size_of_window(window as usize);
                self.session.use_window(window);
                self.session.input(Input::Resize {
                    size: Size::new(width, height.unwrap_or(HIGH)),
                    scale,
                    insets: [0.0; 4],
                });
            }
        }
        self.session.use_window(first);
    }

    /// Whether this is the end of a test.
    pub(crate) fn has_test(&self) -> bool {
        matches!(self.play.subject, Subject::Test { .. })
    }

    /// Whether this is a test that has failed. It stays where that was, whatever is around it.
    pub fn has_failed_test(&self) -> bool {
        self.has_test() && self.session.stopped().is_some()
    }

    /// Shows the end of the same test with something else around it, as a person would change that. The test doesn't run again.
    pub(crate) fn go_on_in(&mut self, play: Play) -> Result<(), Failure> {
        self.play = play;
        self.show_end()
    }

    /// Gives the windows that a test has left what somebody wants to see around them. The test had what it has with `mosaic test`, so this
    /// doesn't change whether it passes.
    fn show_end(&mut self) -> Result<(), Failure> {
        let windows = self.session.windows();
        let Some(first) = windows.first() else {
            let trap = self.session.stopped();
            return Err(tested::nothing(&self.play, trap, &self.play.sources));
        };
        let around = self.play.around.clone();
        if self.has_failed_test() {
            // None of its code runs any more, so nothing can change.
            self.play.around = Surroundings {
                theme: around.theme,
                scale: around.scale,
                touch: around.touch,
                ..Surroundings::default()
            };
        } else {
            self.session.set_look(Look {
                dark: around.dark,
                reduced_motion: around.reduced_motion,
                rtl: around.rtl,
                can_hover: !around.touch,
                // `larger_text` makes it larger, also in programs that don't follow the person.
                text_size: 0,
                high_contrast: false,
            });
            // From its own ones, and not from those that are larger already.
            if !self.session.setup().tokens.is_empty() {
                set_tokens(&mut self.session, Vec::new())?;
            }
            if around.text_scale != 1.0 {
                let tokens = larger_text(&mut self.session, around.text_scale);
                set_tokens(&mut self.session, tokens)?;
            }
            if let Some(size) = around.size {
                let height = size.height.unwrap_or(HIGH);
                self.session.resize(Size::new(size.width, height));
                self.fit();
            }
        }
        // It can have asked for dark colors itself.
        self.play.around.dark = windows.iter().all(|window| {
            self.session.use_window(*window);
            self.session.is_dark()
        });
        self.session.use_window(*first);
        if self.windows().is_empty()
            && let Subject::Test { name, inside, .. } = &mut self.play.subject
            && let Some((_, component)) = inside.take()
            && self.session.stopped().is_none()
        {
            let message =
                format!("`{component}` isn't on the screen at the end of the test `{name}`");
            return Err(Failure::usage(message).hint("Without a component, all of it is shown."));
        }
        Ok(())
    }

    /// The windows that there is something to be seen of: all, or of a test those that have the component that is meant.
    pub fn windows(&mut self) -> Vec<u32> {
        let mut windows = self.session.windows();
        if matches!(
            self.play.subject,
            Subject::Test {
                inside: Some(_),
                ..
            }
        ) {
            let now = self.session.window();
            windows.retain(|window| {
                self.session.use_window(*window);
                self.part().is_some()
            });
            self.session.use_window(now);
        }
        windows
    }

    /// The width and the height of what is shown of the window of the session.
    pub fn size(&mut self) -> (f32, f32) {
        match self.part() {
            Some(part) => (part.width, part.height),
            None => {
                let size = self.session.scene().window_size();
                (size.width, size.height)
            }
        }
    }

    /// The picture of that as a PNG file, with so many pixels for each px.
    pub fn png(&mut self, scale: f32) -> Vec<u8> {
        mosaic_paint::png::encode(&self.picture(scale, None))
    }

    /// The picture of what is shown of the window of the session, all of it or down to a height in px.
    pub(crate) fn picture(&mut self, scale: f32, down_to: Option<f32>) -> Pixmap {
        if self.play.is_in_cells() {
            // Its own pixels are those of a window with one for each px.
            let height = down_to.unwrap_or(self.size().1);
            return render::in_cells(&mut self.session, height, scale);
        }
        self.session.rescale(scale);
        let part = self.part();
        let (_, height) = self.size();
        let height = down_to.unwrap_or(height);
        match part {
            Some(part) => {
                let picture = self.session.picture_down_to(part.down_to(height));
                part.cut(&picture, scale, height)
            }
            None => self.session.picture_down_to(height),
        }
    }

    /// Where the component is that is meant of a test, in the window of the session.
    fn part(&mut self) -> Option<Section> {
        match &self.play.subject {
            Subject::Test {
                inside: Some(inside),
                ..
            } => Section::of(&mut self.session, &self.play.sources, inside),
            _ => None,
        }
    }

    /// Does what is to be done before anybody looks, and lets what moves because of it come to rest.
    fn prepare(&mut self) -> Result<(), Failure> {
        let steps = Steps::read(&self.play.around.after)?.all;
        let mut aloud = Vec::new();
        for told in &steps {
            let (done, text) = live::act_aloud(&mut self.session, &told.action);
            aloud.push(text);
            if let Err(trap) = done {
                if self.session.stopped().is_some() {
                    break;
                }
                // The first line says what is wrong, and the others what is on the screen.
                let secrets = self.session.secrets();
                let message = without_secrets(&secrets, trap.message());
                let mut lines = message.lines();
                let why = lines.next().unwrap_or_default();
                let is_one_of_several = why.contains(" views where one ");
                let failure =
                    Failure::usage(format!("`{}` can't be done: {why}", aloud[aloud.len() - 1]));
                let failure = lines.fold(failure, Failure::hint);
                return Err(match is_one_of_several {
                    true => failure
                        .hint("A number after the name takes one of them: `button \"Save\" 2`"),
                    false => failure,
                });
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
        if !steps.iter().map(|told| &told.text).eq(&aloud) {
            self.play.around.aloud = Some(aloud.join("; "));
        }
        let end = self.session.now() + REST;
        // What moves in a test goes by a clock of its own, and is told where it comes to rest anyway.
        while !self.has_test()
            && let Some(next) = self.session.next()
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

    /// Makes the window as high as what is in it, if nobody said how high it is. Several get the height of the highest.
    fn fit(&mut self) {
        if self.play.size().height.is_none() {
            let most = (MOST / self.play.around.scale).floor();
            let now = self.session.window();
            let mut highest: f32 = 1.0;
            for window in self.session.windows() {
                self.session.use_window(window);
                highest = highest.max(height(&mut self.session));
            }
            self.session.use_window(now);
            let size = Size::new(self.play.setup.size.width, highest.min(most));
            self.session.resize(size);
        }
    }

    /// Goes on with the program as it is now, after a change in the workspace. State stays where it still fits, as in
    /// [`Session::reload`]. If this fails, nothing has happened to the stage.
    pub fn reload(&mut self, workspace: &Workspace) -> Result<Restored, Refusal> {
        let play = Play::new(workspace, &self.play.subject, &self.play.around)?;
        if self.has_test() {
            *self = Self::of(play)?;
            return Ok(Restored::default());
        }
        let restored = self.session.reload(play.program.clone());
        let restored = restored.map_err(|wrong| Failure::usage(wrong.to_string()))?;
        self.journal.clear();
        let tokens = std::mem::take(&mut self.play.setup.tokens);
        self.play = play;
        self.play.setup.tokens = tokens;
        self.refit();
        Ok(restored)
    }

    /// The same after something has changed: what fills the window would be as high as it was before, and what can shrink would do so.
    pub(crate) fn refit(&mut self) {
        if self.play.size().height.is_none() {
            self.session.resize(self.play.setup.size);
            self.fit();
        }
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
        outside(&mut self.session)
    }

    /// What is shown, for a heading: `InviteRow`, or `Mail /message/1` for an app. With several windows also the title of this
    /// one if the program gave it one, or its name in the program.
    pub fn name(&mut self) -> String {
        heading(&self.answer(&Question::default()))
    }

    /// What is on the window of the session.
    pub fn tree(&mut self) -> Tree {
        let question = Question {
            look: Some(seen::ALL),
            ..Question::default()
        };
        Tree::of(&self.answer(&question).views)
    }

    /// The same with a line for each of several views in a row that are the same.
    pub(crate) fn every_view(&mut self) -> Tree {
        let question = Question {
            look: Some(seen::ALL),
            ..Question::default()
        };
        Tree::with_all(&self.answer(&question).views)
    }

    /// Whether a place is in the program, or in the file that somebody looks at, and not in the library.
    pub(crate) fn is_own(&self, span: Span) -> bool {
        origin(&self.play).is_own(span)
    }

    /// What is wrong on that window, and what isn't as it would be outside.
    pub fn notes(&mut self) -> Notes {
        let question = Question {
            notes: true,
            ..Question::default()
        };
        Notes::of(&mut self.answer(&question))
    }

    /// Why the program has stopped, if it has.
    pub fn stop(&self) -> Option<Stop> {
        let trap = self.session.stopped()?;
        let stop = origin(&self.play).stop(trap);
        if self.has_test() {
            let (message, hint) = tested::why(trap, &self.play.sources);
            let hint: Vec<String> = stop.hint.into_iter().chain(hint).collect();
            return Some(Stop {
                message,
                hint: (!hint.is_empty()).then(|| hint.join("; ")),
                ..stop
            });
        }
        let hint = match trap.code() {
            Code::Unsupported => self.play.missing(&stop.message),
            _ => None,
        };
        let hint = hint.or(stop.hint);
        Some(Stop { hint, ..stop })
    }

    /// What there is to say about the window of the session, without doing anything.
    fn answer(&mut self, question: &Question) -> Moment {
        let turns = self.session.take_turns();
        let mut news = Vec::new();
        if let Some(since) = question.since {
            // Nobody else asks a stage.
            self.journal.forget(since);
            news = self.known.news(outside(&mut self.session));
        }
        self.journal.add(turns, news);
        let part = self.part();
        let mut question = question.clone();
        if let (Some(part), Some(look)) = (&part, &mut question.look) {
            look.inside = Some(part.view.to_u64());
        }
        let origin = origin(&self.play);
        let mut moment = live::tell(&mut self.session, origin, &self.journal, &question);
        if let Some(part) = &part {
            part.narrow(&mut moment, &mut self.session);
        }
        self.name_windows(&mut moment);
        moment.is_still = true;
        moment.stop = self.stop();
        moment.name = match (&self.play.subject, &self.play.program.app) {
            (Subject::App(place), Some(app)) => match place {
                Some(place) => format!("{} {place}", app.name),
                None => app.name.to_string(),
            },
            (subject, _) => subject.to_string(),
        };
        let titles = &self.outside().memory.titles;
        for window in &mut moment.windows {
            let title = titles.iter().rev().find(|(of, _)| *of == window.number);
            window.title = title.map_or(String::new(), |(_, title)| title.to_string());
        }
        if question.notes {
            let made_up = self.samples().into_iter();
            let made_up = made_up.map(|(name, value)| (name, value.to_string()));
            moment.made_up = made_up.collect();
            moment.waits_for = self.unanswered();
            moment.printed.clone_from(&self.outside().memory.printed);
            moment.left_out_files.clone_from(&self.play.left_out);
        }
        live::hide(&self.session, &mut moment);
        moment
    }

    /// Leaves only the windows that there is something to be seen of, with the size of that, and tells those apart that a test has made of the
    /// same component.
    fn name_windows(&mut self, moment: &mut Moment) {
        if !self.has_test() {
            return;
        }
        let shown = self.windows();
        moment.windows.retain(|one| shown.contains(&one.number));
        let now = self.session.window();
        let mut names: Vec<String> = Vec::new();
        for window in &mut moment.windows {
            self.session.use_window(window.number);
            if let Some(part) = self.part() {
                window.size = [part.width, part.height];
                window.bottom = window.bottom.map(|_| part.height);
            }
            let same = names.iter().filter(|name| **name == window.name).count();
            names.push(window.name.clone());
            if same > 0 {
                window.name.push_str(&format!(" {}", same + 1));
            }
        }
        self.session.use_window(now);
    }

    /// Gets ready for somebody who does something with the program and wants to know what comes of it. If nobody said how high the window
    /// is, it gets as high as a phone at least, because menus and dialogs need room.
    fn begin_try(&mut self) {
        self.grows = self.play.size().height.is_none();
        self.grow(HIGH);
        self.session.trace();
    }

    /// Makes the window as high as what is in it, but not lower than this, if it [grows](Self::grows).
    fn grow(&mut self, least: f32) {
        if !self.grows {
            return;
        }
        let bottoms = self.tree().lines.into_iter().filter_map(|line| {
            let is_first = line.view.depth == 1;
            match line.view.place {
                mosaic_scene::Place::At(at, size) if is_first => Some(at.y + size.height),
                _ => None,
            }
        });
        let most = (MOST / self.play.around.scale).floor();
        let high = bottoms.fold(least, f32::max).ceil().min(most);
        let size = self.session.scene().window_size();
        if size.height != high {
            self.session.resize(Size::new(size.width, high));
        }
    }

    /// Lets time pass, and says what came of it if somebody waits for something. If the program stops meanwhile, that is in
    /// [`stop`](Self::stop).
    fn wait(&mut self, wait: &Wait) -> Option<Waited> {
        let Some(lookout) = live::lookout(wait, self.session.now()) else {
            let _ = self.session.advance(wait.within);
            return None;
        };
        let waited = self.session.wait_for(lookout, Beside::default());
        // Nobody answers here, so these are all that there are.
        let ids = waited.going.iter().filter_map(|going| match going.what {
            Goes::Answer(number) => Some(number),
            _ => None,
        });
        let ids: Vec<u64> = ids.collect();
        let outside = self.outside();
        let named = ids.into_iter().filter_map(|number| {
            let what = outside.request(OperationId(number))?;
            Some((number, what.to_owned()))
        });
        let named: HashMap<u64, String> = named.collect();
        let origin = origin(&self.play);
        let asked = |number| named.get(&number).cloned();
        Some(live::waited(
            &mut self.session,
            origin,
            waited,
            &asked,
            Vec::new(),
        ))
    }

    /// Closes the windows that the program asked to close, as a system does it.
    fn close_windows(&mut self) {
        let asked = self.outside().memory.closed.clone();
        for window in asked {
            if self.session.windows().contains(&window) {
                self.session.runtime().close(window);
            }
        }
    }

    /// Values that were made up because nobody gave them: properties by name, and contexts that something reads.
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
        let mut open: Vec<_> = open.map(|cell| (cell.name.to_string(), cell.ty)).collect();
        let runtime = self.session.runtime();
        for (id, context) in program.contexts.iter_enumerated() {
            if context.is_required() && runtime.is_context_read(id) {
                open.push((context.name.to_string(), context.ty));
            }
        }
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

impl Program for Stage {
    fn ask(&mut self, question: &Question) -> Result<Moment, Lost> {
        let act = question.act.as_ref();
        let first = self.windows().first().copied();
        if let Some(window) = question.window.or(first)
            && !self.session.use_window(window)
            && window != self.session.window()
        {
            // The numbers of views mean something else in another window.
            let refused = act.map(|_| Refused {
                why: "this window isn't open any more".to_owned(),
                is_gone: true,
                ..Refused::default()
            });
            return Ok(Moment {
                window,
                refused,
                ..self.answer(&Question::default())
            });
        }
        let origin = origin(&self.play);
        let acted = act.map(|act| live::act(&mut self.session, origin, act));
        let acted = acted.unwrap_or_default();
        let waited = question.wait.as_ref().and_then(|wait| self.wait(wait));
        if act.is_some() || question.wait.is_some() {
            // Somebody has said now how high it is.
            self.grows &= !matches!(act, Some(Act::Resize(_)));
            let size = self.session.scene().window_size();
            self.grow(size.height);
            self.close_windows();
        }
        let mut moment = self.answer(question);
        (moment.refused, moment.is_secret) = (acted.refused, acted.is_secret);
        moment.waited = waited;
        live::hide(&self.session, &mut moment);
        if let Some(paint) = &question.paint {
            let scale = paint.scale.unwrap_or(self.play.around.scale);
            let picture = self.picture(scale, paint.down_to);
            moment.picture = Some(Pixels {
                width: picture.width(),
                height: picture.height(),
                scale,
                data: picture.bytes().to_vec(),
            });
        }
        Ok(moment)
    }
}

fn outside(session: &mut Session) -> &mut Offstage {
    let outside = session.platform();
    outside.expect("a stage begins with it, and a session keeps its platform")
}

/// Where the program of a stage comes from.
fn origin(play: &Play) -> Origin<'_> {
    let looked_at = match &play.subject {
        Subject::Component { file, .. } => Some(file.as_str()),
        Subject::App(_) | Subject::Test { .. } => None,
    };
    Origin {
        sources: &play.sources,
        looked_at,
        // The window is just as large as a component that is shown by itself.
        fits: looked_at.is_some(),
        touch: play.around.touch,
    }
}

/// What a window is called: `InviteRow`, or `Mail /message/1` for an app. With several windows also the title of this one if the program gave
/// it one, or its name in the program.
fn heading(moment: &Moment) -> String {
    let mut windows = moment.windows.iter();
    let window = windows.find(|one| one.number == moment.window);
    let mut heading = moment.name.clone();
    match window.filter(|_| moment.windows.len() > 1) {
        Some(window) if !window.title.is_empty() => {
            heading.push_str(&format!(" {:?}", window.title))
        }
        Some(window) if !window.name.is_empty() => heading.push_str(&format!(" {}", window.name)),
        _ => {}
    }
    heading
}

/// What a program says about what is around it.
fn around(moment: &Moment) -> Surroundings {
    let given = moment.around.iter();
    let given = given.map(|(name, value)| (name.as_str(), value.as_str()));
    // A newer program can say more than what is known here.
    let all = Surroundings::read(given).unwrap_or_default();
    all.into_iter().next().unwrap_or_default()
}

fn start(play: &Play) -> Result<Session, Failure> {
    let in_cells = play.is_in_cells();
    let mut platform = Box::new(Offstage::new(&play.around, in_cells));
    platform.assets = play.places.clone();
    platform.is_alone = play.setup.component.is_some();
    let usual = Options::default();
    let counts = play.counts.then(|| -> IsOwn {
        let sources = play.sources.clone();
        Rc::new(move |place| !sources.file(place.file).path.starts_with("std/"))
    });
    let options = Options {
        step_limit: Some(STEPS),
        pixel_limit: play.pixel_limit,
        before_act: play.before_act.clone().map(|watcher| watcher.0),
        counts,
        traces: play.traces,
        stack_limit: STACK_LIMIT,
        fonts: match in_cells {
            true => Rc::new(render::terminal_fonts),
            false => OwnFonts::among(&play.places).with(usual.fonts.clone()),
        },
        ..usual
    };
    if let Subject::Test { .. } = play.subject {
        return tested::run(play, options);
    }
    let mut setup = play.setup.clone();
    if in_cells {
        setup.scale = 1.0;
    }
    let session = Session::start(play.program.clone(), platform, setup, options);
    session.map_err(|wrong| Failure::usage(wrong.to_string()))
}

/// How high the window has to be for what is in it, for an [`Extent`] without a height. In front of it can be anything, which gets the
/// usual height. The window should have [`Setup::size`](mosaic_interp::tools::Setup::size) of the [`Play`] while this is asked: what
/// fills it is as high as it is.
pub fn height(session: &mut Session) -> f32 {
    match live::bottom(session) {
        Some(lowest) if lowest >= 1.0 => lowest.ceil(),
        _ => HIGH,
    }
}

fn set_tokens(session: &mut Session, tokens: Vec<(String, Data)>) -> Result<(), Failure> {
    let done = session.set_tokens(tokens);
    done.map_err(|wrong| Failure::usage(wrong.to_string()))
}

/// The tokens for text and controls with larger sizes, for [`Setup::tokens`](mosaic_interp::tools::Setup::tokens). The program has to
/// have its own ones when this is asked.
pub fn larger_text(session: &mut Session, scale: f32) -> Vec<(String, Data)> {
    let program = session.program().clone();
    let names = program.tokens.iter().map(|token| token.name.as_str());
    let scale = f64::from(scale);
    let make_larger = |value: &mut Data, scale: f64| {
        if let Data::Float(length) = value {
            *length = (*length * scale * 2.0).round() / 2.0;
        }
    };
    let mut tokens = Vec::new();
    for name in names.filter(|name| name.starts_with("font.") || name.starts_with("control.")) {
        let Some(mut value) = session.token(name) else {
            continue;
        };
        match &mut value {
            Data::Struct(_, fields) => {
                let size = fields.iter().find(|(name, _)| name == "size");
                let Some((_, Data::Float(size))) = size else {
                    continue;
                };
                // As in a program that follows the person.
                let scale = mosaic_abi::font_scale(*size, scale);
                let sizes = fields
                    .iter_mut()
                    .filter(|(name, _)| matches!(name.as_str(), "size" | "line"));
                sizes.for_each(|(_, value)| make_larger(value, scale));
            }
            value => make_larger(value, scale),
        }
        tokens.push((name.to_owned(), value));
    }
    tokens
}
