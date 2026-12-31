//! A program that runs for a tool.

use std::fmt;
use std::rc::Rc;

use mosaic_base::json::Json;
use mosaic_ir::stacks::PileId;
use mosaic_ir::{CellId, CompId, Program, TokenId, TyId};
use mosaic_paint::{Pixmap, Renderer, png};
use mosaic_scene::{Called, Checks, Host, Input, Line, NodeId, Problem, Scene, Size};

use super::action::{Action, Target};
use super::outside::{Player, Recorder};
use super::recording::{Recording, Step};
use super::sample::sample;
use crate::context::Outside;
use crate::data::Data;
use crate::platform::Platform;
use crate::runtime::{Restored, Seat, Secrets, Snapshot, Turn, Usual};
use crate::testing::{self, Act, Item};
use crate::value::Theme;
use crate::{Code, Cx, Look, Options, Runtime, Trap, Value};

/// What to run, and what is around it.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    /// The component, by its name or its whole path, or the app of the program.
    pub component: Option<String>,
    /// Properties of the component.
    pub props: Vec<(String, Given)>,
    /// Makes up values for properties that need one and aren't given.
    pub samples: bool,
    /// The size of the window in px.
    pub size: Size,
    /// Device pixels for each px.
    pub scale: f32,
    /// What the person prefers.
    pub look: Look,
    /// The name of a theme, in place of the themes of the app.
    pub theme: Option<String>,
    /// Values for tokens such as `color.accent`, in every theme.
    pub tokens: Vec<(String, Data)>,
    /// Services by name, each with the component that implements it where the program provides nothing itself.
    pub services: Vec<(String, String)>,
    /// Motion takes no time, as in tests.
    pub still: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            component: None,
            props: Vec::new(),
            samples: true,
            size: Size::new(1280.0, 800.0),
            scale: 1.0,
            look: Look::default(),
            theme: None,
            tokens: Vec::new(),
            services: Vec::new(),
            still: true,
        }
    }
}

/// A value from outside of the program.
#[derive(Clone, Debug, PartialEq)]
pub enum Given {
    /// As `json.decode` reads it.
    Json(Json),
    /// Exactly this.
    Data(Data),
}

/// Something that whoever calls asked for and can't have, as opposed to a mistake in the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wrong(pub String);

impl fmt::Display for Wrong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Wrong {}

/// A program that runs without a display. Its time stands still unless somebody lets it [pass](Self::advance).
pub struct Session {
    pub(super) runtime: Runtime,
    program: Rc<Program>,
    setup: Setup,
    options: Options,
    window: u32,
    /// The setup at the start and what was done, if somebody wants to know.
    steps: Option<(Setup, Vec<Step>)>,
}

/// What a program goes on from.
struct From<'a> {
    snapshot: &'a Snapshot,
    with_loads: bool,
    now: f64,
    numbers: u64,
    seats: Vec<Seat>,
}

impl Session {
    /// Starts a program, and lets it go on until it waits for something. If it stops, that is in [`stopped`](Self::stopped).
    ///
    /// Name the component in [`MonoOptions::roots`](mosaic_ir::mono::MonoOptions::roots) when making the program: one that nothing uses is
    /// left out otherwise, and in an optimized program a property that always has the same value isn't one anymore.
    ///
    /// # Errors
    /// When the setup names something that doesn't exist or doesn't fit.
    pub fn start(
        program: Rc<Program>,
        platform: Box<dyn Platform>,
        setup: Setup,
        options: Options,
    ) -> Result<Self, Wrong> {
        Self::begin(program, platform, setup, options, None)
    }

    /// The same, and notes everything for [`recording`](Self::recording).
    ///
    /// # Errors
    /// As for [`start`](Self::start).
    pub fn record(
        program: Rc<Program>,
        platform: Box<dyn Platform>,
        setup: Setup,
        options: Options,
    ) -> Result<Self, Wrong> {
        let platform = Box::new(Recorder::new(platform));
        let mut session = Self::begin(program, platform, setup, options, None)?;
        session.steps = Some((session.setup.clone(), Vec::new()));
        Ok(session)
    }

    /// Does everything again that was recorded. What comes from outside of the program comes from the recording.
    ///
    /// # Errors
    /// As for [`start`](Self::start), or when the program asks for something else than it did then. That can only be if it is another program.
    pub fn replay(
        program: Rc<Program>,
        recording: &Recording,
        options: Options,
    ) -> Result<Self, Wrong> {
        let platform = Box::new(Player::new(recording.outside.clone()));
        let setup = recording.setup.clone();
        let mut session = Self::begin(program, platform, setup, options, None)?;
        for step in &recording.steps {
            session.step(step)?;
        }
        let platform: &mut dyn std::any::Any = session.runtime.platform();
        match platform.downcast_mut::<Player>().map(Player::strayed) {
            Some(Some(message)) => Err(Wrong(message)),
            _ => Ok(session),
        }
    }

    /// Runs a test of the program, and stays where its last line has left everything, or where it has failed: why is in
    /// [`stopped`](Self::stopped) then. What it has rendered are the windows, of which there may be none.
    ///
    /// The test runs as it always does, but with the theme, the tokens and the services of the setup. Whoever wants to see another size or
    /// other colors changes them afterwards. The session has the time of the test, so [`advance`](Self::advance) is for the clock of the
    /// window. The platform should be one like [`Memory`](crate::platform::Memory), and a new one each time.
    ///
    /// # Errors
    /// When the setup names something that doesn't exist or doesn't fit.
    pub fn after_test(
        program: Rc<Program>,
        test: usize,
        platform: &dyn Fn() -> Box<dyn Platform>,
        setup: Setup,
        options: Options,
    ) -> Result<Self, Wrong> {
        Self::end_of_test(program, test, platform, setup, options, false)
    }

    /// The same for a test of which somebody has seen [with this](Self::after_test) that it passes. It only runs once, and not again to find out
    /// whether its end fails.
    ///
    /// # Errors
    /// As for [`after_test`](Self::after_test).
    pub fn after_passing_test(
        program: Rc<Program>,
        test: usize,
        platform: &dyn Fn() -> Box<dyn Platform>,
        setup: Setup,
        options: Options,
    ) -> Result<Self, Wrong> {
        Self::end_of_test(program, test, platform, setup, options, true)
    }

    fn end_of_test(
        program: Rc<Program>,
        test: usize,
        platform: &dyn Fn() -> Box<dyn Platform>,
        setup: Setup,
        options: Options,
        passes: bool,
    ) -> Result<Self, Wrong> {
        let start = |options: Options| {
            let mut runtime = Runtime::new(program.clone(), platform(), options);
            runtime.want_names();
            surround(&mut runtime, &program, &setup)?;
            Ok(runtime)
        };
        let mut runtime = start(options.clone())?;
        runtime.run_test_until_end(test);
        if !passes && runtime.stopped().is_none() && runtime.has_last_words() {
            // At its end a test removes what is to be seen here, so another one finds out whether that fails.
            let options = Options {
                before_act: None,
                ..options.clone()
            };
            if let Err(trap) = start(options)?.run_test(test) {
                runtime.fail_test(trap);
            }
        }
        let window = runtime.windows().next().unwrap_or(0);
        // That is what windows of tests have.
        let setup = Setup {
            scale: 1.0,
            ..setup
        };
        Ok(Self {
            runtime,
            program,
            setup,
            options,
            window,
            steps: None,
        })
    }

    fn begin(
        program: Rc<Program>,
        platform: Box<dyn Platform>,
        setup: Setup,
        options: Options,
        from: Option<&From<'_>>,
    ) -> Result<Self, Wrong> {
        let mut options = options;
        options.look = setup.look;
        let mut runtime = Runtime::new(program.clone(), platform, options.clone());
        let comp = match &setup.component {
            Some(name) => Some(component(&program, name)?),
            None => None,
        };
        // Items that are made without a name never get one.
        runtime.want_names();
        surround(&mut runtime, &program, &setup)?;
        let props = match comp {
            Some(comp) => {
                if setup.samples {
                    contexts(&mut runtime);
                }
                properties(&mut runtime, comp, &setup)?
            }
            None => Vec::new(),
        };
        let now = from.map_or(0.0, |from| from.now);
        if let Some(from) = from {
            runtime.keep(from.snapshot, from.with_loads);
            runtime.count_from(from.numbers);
            runtime.take_seats(from.seats.clone());
        }
        match comp {
            Some(comp) => {
                runtime.wake(now);
                runtime.open(comp, props);
            }
            None => runtime.start(None, now),
        }
        let mut session = Self {
            runtime,
            program,
            setup,
            options,
            window: 0,
            steps: None,
        };
        session.fit(None);
        let _ = session.runtime.settle_now();
        Ok(session)
    }

    /// Opens all windows of the app, so that each can be looked at. By itself a program has only the first one.
    pub fn open_windows(&mut self) {
        let mut others = 1..;
        while others.next().is_some_and(|at| self.runtime.open_window(at)) {}
        self.fit(None);
        let _ = self.runtime.settle_now();
    }

    /// Tells every window how large it is: as it was, or all of them like this.
    fn fit(&mut self, size: Option<Size>) {
        for window in self.runtime.windows().collect::<Vec<_>>() {
            let input = Input::Resize {
                size: size.unwrap_or(self.runtime.window_size(window)),
                scale: self.setup.scale,
                insets: [0.0; 4],
            };
            self.runtime.input(window, input);
        }
    }

    /// Everything that was done since the start, if this session is [recorded](Self::record) and still has its first program.
    pub fn recording(&mut self) -> Option<Recording> {
        let (setup, steps) = self.steps.clone()?;
        let platform: &mut dyn std::any::Any = self.runtime.platform();
        Some(Recording {
            setup,
            steps,
            outside: platform.downcast_mut::<Recorder>()?.answers(),
        })
    }

    fn note(&mut self, step: impl FnOnce() -> Step) {
        if let Some((_, steps)) = &mut self.steps {
            steps.push(step());
        }
    }

    fn step(&mut self, step: &Step) -> Result<(), Wrong> {
        // Actions that fail did so the first time too.
        match step {
            Step::Input(window, input) => {
                self.window = *window;
                self.input(input.clone());
            }
            Step::Pass(ms) => drop(self.advance(*ms)),
            Step::Act(window, action) => {
                self.window = *window;
                drop(self.act(action));
            }
            Step::Look(look) => self.set_look(*look),
            Step::Travelled => self.travelled(),
            Step::Close(window, by_program) => drop(self.may_close(*window, *by_program)),
            Step::Open(address) => drop(self.open_place(address)),
            Step::Size(size) => self.resize(*size),
            Step::Restore(snapshot) => drop(self.restore(snapshot)?),
        }
        Ok(())
    }

    // What happens

    /// Does what a person would do, and lets the program go on until it waits for something.
    ///
    /// # Errors
    /// When there is no such view, or it can't be used like this: the message says what there is. The session goes on then. When the program
    /// has stopped, that is the error.
    pub fn act(&mut self, action: &Action) -> Result<(), Trap> {
        let window = self.window;
        self.note(|| Step::Act(window, action.clone()));
        self.is_running()?;
        action.run(self)?;
        self.is_running()
    }

    /// Something happened to the window. True if something in it had a use for it.
    pub fn input(&mut self, input: Input) -> bool {
        let window = self.window;
        self.note(|| Step::Input(window, input.clone()));
        let is_used = self.runtime.input(window, input);
        let _ = self.runtime.settle_now();
        is_used
    }

    /// Lets time pass, in ms. Timers, answers and motion come at their time.
    ///
    /// # Errors
    /// When the program stops, or has stopped before.
    pub fn advance(&mut self, ms: f64) -> Result<(), Trap> {
        self.note(|| Step::Pass(ms));
        self.pass(ms)
    }

    pub(super) fn pass(&mut self, ms: f64) -> Result<(), Trap> {
        self.is_running()?;
        match self.runtime.has_test() {
            true if self.runtime.has_clock() => self.runtime.pass_in(self.window, ms),
            true => self.runtime.pass_without_clock(self.window, ms),
            false => self.runtime.pass(ms),
        }
    }

    /// From now on, motion in the window takes time, also if a test has rendered it without.
    pub fn let_move(&mut self) {
        self.runtime.let_move(self.window);
    }

    /// Changes a property of the component that is shown, or a state of any instance: `App/Page/[2]/Row.draft`, with its path as in a
    /// [`Snapshot`].
    ///
    /// # Errors
    /// When there is no such property or state, the value doesn't fit, or the program stops.
    pub(super) fn give(&mut self, name: &str, value: &Given) -> Result<(), Trap> {
        let wrong = |message: String| Trap::new(Code::TestNotFound, message);
        if let Some((path, name)) = name.rsplit_once('.') {
            let Some((scope, index, ty)) = self.runtime.state_at(path, name) else {
                return Err(wrong(format!("there is no state `{name}` in `{path}`")));
            };
            let value = given(&mut self.runtime, ty, value)
                .map_err(|Wrong(why)| wrong(format!("this can't be `{name}`: {why}")))?;
            self.runtime.write_state(&scope, index, value)?;
            return self.runtime.settle_now();
        }
        let Some(comp) = self.component() else {
            return Err(wrong("nothing is shown".to_owned()));
        };
        let Some(cell) = self.runtime.property_of(comp, name) else {
            return Err(wrong(self.runtime.no_property(comp, name)));
        };
        let ty = self.program.comps[comp].cells[cell].ty;
        let value = given(&mut self.runtime, ty, value)
            .map_err(|Wrong(why)| wrong(format!("this can't be `{name}`: {why}")))?;
        self.runtime.give_property(self.window, name, value)?;
        self.runtime.settle_now()
    }

    /// Goes back to the place before, as the button of a phone or a browser does it.
    ///
    /// # Errors
    /// When there is no place before, or the program stops.
    pub(super) fn go_back(&mut self) -> Result<(), Trap> {
        self.runtime.go_back()?;
        self.runtime.settle_now()
    }

    /// Presses a button of a gamepad: see [`Runtime::press_pad`].
    pub(super) fn press_pad(&mut self, button: i32) -> Result<(), Trap> {
        self.runtime.press_pad(button)
    }

    /// The same without letting it go: see [`Runtime::hold_pad`].
    pub(super) fn hold_pad(&mut self, button: i32) -> Result<(), Trap> {
        self.runtime.hold_pad(button)
    }

    /// Lets go of a button that [`hold_pad`](Self::hold_pad) holds.
    pub(super) fn release_pad(&mut self, button: i32) -> Result<(), Trap> {
        self.runtime.release_pad(button)
    }

    /// Changes what the person prefers.
    pub fn set_look(&mut self, look: Look) {
        self.setup.look = look;
        self.note(|| Step::Look(look));
        self.runtime.set_look(look);
        let _ = self.runtime.settle_now();
    }

    /// Gives tokens other values while the program runs, as [`Setup::tokens`] does it from the start, in place of those that were given before.
    /// A recording doesn't know of it.
    ///
    /// # Errors
    /// When there is no such token, or the value isn't one for it.
    pub fn set_tokens(&mut self, given: Vec<(String, Data)>) -> Result<(), Wrong> {
        let tokens = tokens(&mut self.runtime, &self.program, &given)?;
        self.setup.tokens = given;
        self.runtime.set_tokens(tokens);
        let _ = self.runtime.settle_now();
        Ok(())
    }

    /// Has the person go to another time zone.
    pub fn travelled(&mut self) {
        self.note(|| Step::Travelled);
        self.runtime.travelled();
        let _ = self.runtime.settle_now();
    }

    /// Somebody wants to close a window: see [`Runtime::may_close`].
    pub fn may_close(&mut self, window: u32, by_program: bool) -> bool {
        self.note(|| Step::Close(window, by_program));
        let may = self.runtime.may_close(window, by_program);
        let _ = self.runtime.settle_now();
        may
    }

    /// Follows a link from outside to a place in the program. False if it leads nowhere.
    pub fn open_place(&mut self, address: &str) -> bool {
        self.note(|| Step::Open(address.to_owned()));
        let is_place = self.runtime.open_place(address);
        let _ = self.runtime.settle_now();
        is_place
    }

    /// Changes the size of all windows.
    pub fn resize(&mut self, size: Size) {
        self.note(|| Step::Size(size));
        self.resize_now(size);
    }

    /// Changes how many device pixels there are for each px. A [recording](Self::recording) keeps the number of the start.
    pub fn rescale(&mut self, scale: f32) {
        if self.setup.scale != scale {
            self.setup.scale = scale;
            self.fit(None);
            let _ = self.runtime.settle_now();
        }
    }

    pub(super) fn resize_now(&mut self, size: Size) {
        self.setup.size = size;
        self.fit(Some(size));
        let _ = self.runtime.settle_now();
    }

    // Going back, and going on with something else

    /// The state of the program by itself.
    pub fn snapshot(&mut self) -> Snapshot {
        self.runtime.snapshot()
    }

    /// Goes back to a state, or on to one of another session with the same setup. Tasks and timers that were under way then aren't: the
    /// program starts with this state, and its `mount`s run again.
    ///
    /// # Errors
    /// Never for a snapshot of the same program.
    pub fn restore(&mut self, snapshot: &Snapshot) -> Result<Restored, Wrong> {
        self.note(|| Step::Restore(Box::new(snapshot.clone())));
        let steps = self.steps.take();
        let restored = self.go_on_with(self.program.clone(), self.setup.clone(), Some(snapshot));
        self.steps = steps;
        restored
    }

    /// Goes on with a changed program. State stays where a component with the same path has a state with the same name and type; what is
    /// lost is in the result. Everything else is made anew: what loads loads again, and `mount`s run again. A recording ends here.
    ///
    /// Before that, what the old program has under way ends as if everything was removed: tasks are cancelled, `disappear` is told, and `defer`s run. So
    /// a state that a `defer` sets back is set back. What stops there is in the result, too.
    ///
    /// # Errors
    /// When the changed program doesn't have what the setup names. The session goes on with the old one then.
    pub fn reload(&mut self, program: Rc<Program>) -> Result<Restored, Wrong> {
        self.reload_with(program, self.setup.clone())
    }

    /// The same with something else around the program: other properties, another theme.
    ///
    /// # Errors
    /// As for [`reload`](Self::reload).
    pub fn reload_with(&mut self, program: Rc<Program>, setup: Setup) -> Result<Restored, Wrong> {
        self.go_on_with(program, setup, None)
    }

    /// Without a snapshot, it goes on with the state that there is now.
    fn go_on_with(
        &mut self,
        program: Rc<Program>,
        setup: Setup,
        given: Option<&Snapshot>,
    ) -> Result<Restored, Wrong> {
        // Finds out whether it can start at all, while there is still a way back.
        let mut trial = Runtime::new(
            program.clone(),
            Box::new(crate::platform::Nowhere::default()),
            self.options.clone(),
        );
        surround(&mut trial, &program, &setup)?;
        if let Some(name) = &setup.component {
            properties(&mut trial, component(&program, name)?, &setup)?;
        }
        drop(trial);
        let with_loads = given.is_some();
        let (mut stops, mut own) = (Vec::new(), None);
        let snapshot: &Snapshot = match given {
            Some(given) => given,
            None => {
                stops = self.runtime.end_all_code();
                own.insert(self.snapshot())
            }
        };
        let (window, now) = (self.window, self.runtime.time_now());
        let is_traced = self.runtime.is_recorded();
        let turns = self.runtime.take_turns();
        // A snapshot says nothing about windows. Going back to one opens all of them, as at the start.
        let seats = match with_loads {
            true => Vec::new(),
            false => self.runtime.seats(),
        };
        let from = From {
            snapshot,
            with_loads,
            now,
            numbers: self.runtime.numbers(),
            seats,
        };
        let mut next = Self::begin(
            program,
            self.runtime.take_platform(),
            setup,
            self.options.clone(),
            Some(&from),
        )?;
        let restored = Restored {
            stops,
            ..next.runtime.stop_keeping()
        };
        next.runtime.keep_places(snapshot);
        next.runtime.go_on_hiding(&self.runtime);
        let _ = next.runtime.settle_now();
        if is_traced {
            next.runtime.trace();
            next.runtime.add_turns(turns);
        }
        if next.runtime.windows().any(|open| open == window) {
            next.window = window;
        }
        *self = next;
        Ok(restored)
    }

    // What there is to see

    /// Why the program has stopped, if it has.
    pub fn stopped(&self) -> Option<&Trap> {
        self.runtime.stopped()
    }

    /// The program stops with [`Code::Interrupted`] once its code has taken about so many more steps. Gives the limit that it had, for
    /// [`limit_steps`](Self::limit_steps).
    pub fn allow_steps(&mut self, steps: u64) -> Option<u64> {
        let most = self.runtime.steps().saturating_add(steps);
        self.runtime.step_limit.replace(most)
    }

    /// How many steps the code has taken since the start.
    pub fn steps(&self) -> u64 {
        self.runtime.steps()
    }

    /// How many steps the code may take since the start.
    pub fn limit_steps(&mut self, most: Option<u64>) {
        self.runtime.step_limit = most;
    }

    fn is_running(&self) -> Result<(), Trap> {
        self.runtime.stopped().cloned().map_or(Ok(()), Err)
    }

    /// From now on, notes what happens and why.
    pub fn trace(&mut self) {
        self.runtime.trace();
    }

    /// Notes nothing any more, which costs time and memory. What nobody has taken is gone.
    pub fn stop_tracing(&mut self) {
        self.runtime.stop_tracing();
    }

    /// What has happened since the last call or since [`trace`](Self::trace).
    pub fn take_turns(&mut self) -> Vec<Turn> {
        self.runtime.take_turns()
    }

    /// What was typed into fields for passwords, to keep it out of what others hear.
    pub fn secrets(&self) -> Secrets {
        self.runtime.secrets()
    }

    /// Whether what is typed into a view of the window is a password.
    pub fn is_secret(&self, node: NodeId) -> bool {
        self.runtime.is_secret(self.window, node)
    }

    /// The program that runs.
    pub fn program(&self) -> &Rc<Program> {
        &self.program
    }

    /// What is around the program now.
    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    /// The runtime itself.
    pub fn runtime(&mut self) -> &mut Runtime {
        &mut self.runtime
    }

    /// The platform that the session was started with, if it is of this type.
    pub fn platform<T: Platform>(&mut self) -> Option<&mut T> {
        let platform: &mut dyn std::any::Any = self.runtime.platform();
        if platform.is::<Recorder>() {
            let inner: &mut dyn std::any::Any = platform.downcast_mut::<Recorder>()?.inner();
            return inner.downcast_mut();
        }
        platform.downcast_mut()
    }

    /// The value of a token such as `font.body` in the theme of the window. Nothing if there is no such token, or its value stops.
    pub fn token(&mut self, name: &str) -> Option<Data> {
        let mut tokens = self.program.tokens.iter_enumerated();
        let (id, token) = tokens.find(|(_, token)| token.name.as_str() == name)?;
        let value = self.runtime.token_at(None, id).ok()?;
        Data::of(&self.program, token.ty, &value)
    }

    /// The time of the program, in ms since its start.
    pub fn now(&self) -> f64 {
        self.runtime.time_now()
    }

    /// When something happens by itself, in ms since the start. Nothing if the program waits for a person or an answer.
    pub fn next(&self) -> Option<f64> {
        self.runtime.next_moment_at()
    }

    /// When code of the program goes on by itself. Unlike [`next`](Self::next) this isn't about what only moves on the screen.
    pub fn next_code(&self) -> Option<f64> {
        self.runtime.next_code_at()
    }

    /// Whether something goes on in the window by itself within so many ms: code that waits for a time, or motion, also what repeats.
    pub fn goes_on_within(&mut self, ms: f64) -> bool {
        let motion = self.scene().in_motion();
        if !(motion.ending.is_empty() && motion.endless.is_empty()) {
            return true;
        }
        let after = match self.runtime.has_test() {
            true => self.runtime.next_moment_in(self.window),
            false => self.next().map(|at| at - self.now()),
        };
        after.is_some_and(|after| after <= ms)
    }

    /// The numbers of the open windows.
    pub fn windows(&self) -> Vec<u32> {
        self.runtime.windows().collect()
    }

    /// The window that everything is about.
    pub fn window(&self) -> u32 {
        self.window
    }

    /// The window that everything is about from now on. False if it isn't open.
    pub fn use_window(&mut self, window: u32) -> bool {
        let is_open = self.runtime.windows().any(|open| open == window);
        if is_open {
            self.window = window;
        }
        is_open
    }

    /// The component that the window shows.
    pub fn component(&self) -> Option<CompId> {
        self.runtime.shown(self.window)
    }

    /// All components that the window shows, from the outside to the inside, and the themes that are in force around each of them.
    pub fn piles(&self) -> Vec<(CompId, PileId)> {
        self.runtime.piles_of(self.window)
    }

    /// Where the view of a node is in the source.
    pub fn source_of(&self, node: NodeId) -> Option<mosaic_base::Span> {
        self.runtime.span_of(self.window, node)
    }

    /// The properties of the component that is shown, each with its value as [`Given::Json`] takes it. The value is missing if JSON can't
    /// say it, as for a function, or if nobody has needed the default yet.
    pub fn properties(&self) -> Vec<(CellId, Option<Json>)> {
        let Some(comp) = self.component() else {
            return Vec::new();
        };
        let program = &self.program;
        let props = program.comps[comp].props.iter().map(|prop| {
            let ty = program.comps[comp].cells[prop.cell].ty;
            let value = self.runtime.property_value(self.window, prop.cell);
            let json = value.and_then(|value| {
                let text = crate::json::text_of(program, ty, &value).ok()?;
                Json::parse(&text).ok()
            });
            (prop.cell, json)
        });
        props.collect()
    }

    /// Every place that says something about the view of a node: where it is written, and if it is the root of a component, where that
    /// is used, and so on, from the inside to the outside.
    pub fn sources_of(&self, node: NodeId) -> Vec<mosaic_base::Span> {
        self.runtime.spans_of(self.window, node)
    }

    /// Where the component is used that has the view of a node, and the one around that, and so on, from the inside to the outside.
    pub fn users_of(&self, node: NodeId) -> Vec<mosaic_base::Span> {
        self.runtime.users_of(self.window, node)
    }

    /// The scene of the window.
    pub fn scene(&mut self) -> &mut Scene {
        self.runtime.window_scene(self.window)
    }

    /// What is on the screen as a tree with places, sizes and words, where components have their names.
    pub fn tree(&self) -> String {
        self.runtime.tree_of(self.window)
    }

    /// The same as values, to give it another form. `name` gets the components whose outermost view something is, from the
    /// outermost to the innermost. Everything is where it comes to rest, and what is on its way out is gone, so this doesn't depend on
    /// how far a motion is.
    pub fn lines(&mut self, name: &mut dyn FnMut(&[CompId]) -> Option<Called>) -> Vec<Line> {
        self.runtime.lines_at_rest(self.window, name)
    }

    /// Every view that a target could mean, in the order of the screen. An action needs exactly one.
    pub fn find(&mut self, target: &Target) -> Vec<NodeId> {
        target.all(self.scene())
    }

    /// Every text field that is called this, or says this while it is empty, in the order of the screen.
    pub fn fields(&mut self, text: &str) -> Vec<NodeId> {
        super::action::fields(self.scene(), text)
    }

    /// What assistive technology sees. [`show_items`](super::show_items) makes text of it.
    pub fn items(&mut self) -> Vec<Item> {
        testing::items(self.scene())
    }

    /// What people will have trouble with once nothing moves anymore. With `touch`, controls have to be large enough for fingers.
    pub fn problems(&mut self, touch: bool) -> Vec<Problem> {
        self.checked(Checks {
            touch,
            ..Checks::default()
        })
    }

    /// The same, where each view with a problem comes by itself.
    pub fn each_problem(&mut self) -> Vec<Problem> {
        self.checked(Checks {
            each: true,
            ..Checks::default()
        })
    }

    fn checked(&mut self, checks: Checks) -> Vec<Problem> {
        let checks = Checks {
            in_cells: self.runtime.is_in_terminal(),
            ..checks
        };
        let commands = self.runtime.commands_in(self.window);
        let look = |scene: &mut Scene| {
            scene.know_commands(commands);
            scene.problems(checks)
        };
        self.runtime.at_rest(self.window, look)
    }

    /// Whether the window has dark colors, because the person prefers them or a test has asked for them.
    pub fn is_dark(&self) -> bool {
        self.runtime.is_dark_in(self.window)
    }

    /// Where the `router` of the program is: `/message/1`. Nothing if it doesn't use it.
    pub fn place(&self) -> Option<String> {
        self.runtime.place()
    }

    /// The picture of the window, with as many device pixels for each px as it has.
    pub fn picture(&mut self) -> Pixmap {
        let scene = self.scene();
        let scale = scene.scale();
        paint(scene, scale)
    }

    /// The same down to a height in px, for a window with nothing below it, and with everything where it comes to rest.
    pub fn picture_down_to(&mut self, height: f32) -> Pixmap {
        self.runtime.at_rest(self.window, |scene| {
            let whole = scene.window_size();
            let size = Size::new(whole.width, height.min(whole.height));
            paint_part(scene, size, scene.scale())
        })
    }

    /// Looks at the scene of the window while everything in it is where it comes to rest, for whoever paints it in another way.
    pub fn at_rest<R>(&mut self, look: impl FnOnce(&mut Scene) -> R) -> R {
        self.runtime.at_rest(self.window, look)
    }

    /// The same as a PNG file.
    pub fn png(&mut self) -> Vec<u8> {
        png::encode(&self.picture())
    }
}

/// Paints a scene as of its last frame.
pub(crate) fn paint(scene: &mut Scene, scale: f32) -> Pixmap {
    let size = scene.window_size();
    paint_part(scene, size, scale)
}

/// Paints the upper left corner of a scene.
fn paint_part(scene: &mut Scene, Size { width, height }: Size, scale: f32) -> Pixmap {
    let side = |side: f32| (side * scale).round().max(0.0) as u32;
    let mut picture = Pixmap::new(side(width), side(height));
    let area = picture.bounds();
    let mut renderer = Renderer::new();
    scene.paint(&mut renderer.paint(&mut picture, area), area);
    picture
}

impl testing::Window for Session {
    fn scene(&mut self) -> Result<&mut Scene, Trap> {
        Ok(Session::scene(self))
    }

    fn act(&mut self, act: &mut Act<'_>) -> Result<(), Trap> {
        let time = self.runtime.time_now();
        self.runtime.lend(
            self.window,
            &mut |scene: &mut Scene, host: &mut dyn Host| {
                act(scene, host, time);
            },
        );
        self.runtime.settle_now()
    }

    fn pass(&mut self, by: f64) -> Result<(), Trap> {
        Session::pass(self, by)
    }
}

/// A component by its name or path.
fn component(program: &Program, name: &str) -> Result<CompId, Wrong> {
    let views = || {
        let all = program.comps.iter_enumerated();
        all.filter(|(id, _)| Runtime::is_view(program, *id))
    };
    if let Some((id, _)) = views().find(|(_, comp)| comp.path.as_str() == name) {
        return Ok(id);
    }
    let found: Vec<_> = views()
        .filter(|(_, comp)| comp.name.as_str() == name)
        .collect();
    match found[..] {
        [(id, _)] => Ok(id),
        [] => {
            let mut names: Vec<_> = views()
                .filter(|(_, comp)| !comp.name.as_str().contains('$'))
                .map(|(_, comp)| comp.name.as_str())
                .collect();
            names.sort_unstable();
            names.dedup();
            Err(Wrong(format!(
                "there is no component `{name}`. There are: {}",
                names.join(", ")
            )))
        }
        _ => {
            let paths: Vec<_> = found.iter().map(|(_, comp)| comp.path.as_str()).collect();
            Err(Wrong(format!(
                "several components are called `{name}`: {}",
                paths.join(", ")
            )))
        }
    }
}

/// Gives a runtime what is around its program.
/// The values that somebody gives tokens, by their names or the start of them.
fn tokens(
    runtime: &mut Runtime,
    program: &Program,
    given: &[(String, Data)],
) -> Result<Vec<(TokenId, Value)>, Wrong> {
    let mut tokens = Vec::new();
    for (name, value) in given {
        let is_it = |token: &str| {
            token
                .strip_prefix(name.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        let wanted: Vec<_> = program
            .tokens
            .iter_enumerated()
            .filter(|(_, token)| is_it(token.name.as_str()))
            .map(|(id, token)| (id, token.ty))
            .collect();
        if wanted.is_empty() {
            return Err(Wrong(format!("there is no token `{name}`")));
        }
        for (id, ty) in wanted {
            let value = runtime
                .value_of(ty, value)
                .map_err(|why| Wrong(format!("this can't be the token `{name}`: {why}")))?;
            tokens.push((id, value));
        }
    }
    Ok(tokens)
}

fn surround(runtime: &mut Runtime, program: &Program, setup: &Setup) -> Result<(), Wrong> {
    let theme = match &setup.theme {
        None => None,
        Some(name) => {
            let mut themes = program.themes.iter_enumerated();
            let found = themes.find(|(_, theme)| theme.name.as_str() == name);
            let Some((id, _)) = found else {
                let names: Vec<_> = program.themes.iter().map(|t| t.name.as_str()).collect();
                return Err(Wrong(format!(
                    "there is no theme `{name}`. There are: {}",
                    names.join(", ")
                )));
            };
            Some(Theme {
                id,
                dark: setup.look.dark.then_some(true),
            })
        }
    };
    let tokens = tokens(runtime, program, &setup.tokens)?;
    for (service, implementation) in &setup.services {
        let found = program
            .services
            .iter_enumerated()
            .find(|(_, s)| s.name.as_str() == service);
        let Some((id, _)) = found else {
            return Err(Wrong(format!("there is no service `{service}`")));
        };
        let implements =
            |comp: &mosaic_ir::Component| comp.implements.as_ref().is_some_and(|i| i.service == id);
        let comp = program
            .comps
            .iter_enumerated()
            .find(|(_, comp)| comp.name.as_str() == implementation && implements(comp));
        let Some((comp, _)) = comp else {
            let known = program.comps.iter().filter(|comp| implements(comp));
            let known: Vec<_> = known.map(|comp| comp.name.as_str()).collect();
            return Err(Wrong(format!(
                "`{implementation}` doesn't implement the service `{service}`. These do: {}",
                known.join(", ")
            )));
        };
        let comp_of = &program.comps[comp];
        if let Some(prop) = comp_of.props.iter().find(|prop| prop.default.is_none()) {
            let cell = &comp_of.cells[prop.cell];
            return Err(Wrong(format!(
                "`{implementation}` can't take the place of `{service}` here, because nothing gives it a value for `{}`, a `{}`. Give the \
                 property a default, or write a service without it for this",
                cell.name,
                mosaic_ir::print::ty(program, cell.ty)
            )));
        }
        runtime.stand_in(id, comp);
    }
    runtime.set_usual(Usual {
        size: setup.size,
        theme,
        tokens,
        is_still: setup.still,
    });
    Ok(())
}

/// Makes up values for contexts that only what is around a component could provide. Where there is no way to, as for functions, the program stops
/// when something reads it.
fn contexts(runtime: &mut Runtime) {
    let program = runtime.program.clone();
    for (id, context) in program.contexts.iter_enumerated() {
        if !context.is_required() {
            continue;
        }
        let made_up = sample(runtime, context.ty, context.name.as_str());
        if let Some(value) = made_up.and_then(|data| runtime.value_of(context.ty, &data).ok()) {
            runtime.give_context(id, value);
        }
    }
}

/// The values for the properties of a component.
fn properties(
    runtime: &mut Runtime,
    comp: CompId,
    setup: &Setup,
) -> Result<Vec<(CellId, Value)>, Wrong> {
    let program = runtime.program.clone();
    let mut props = Vec::new();
    for (name, value) in &setup.props {
        let Some(cell) = runtime.property_of(comp, name) else {
            return Err(Wrong(runtime.no_property(comp, name)));
        };
        let value = given(runtime, program.comps[comp].cells[cell].ty, value)
            .map_err(|Wrong(why)| Wrong(format!("this can't be `{name}`: {why}")))?;
        props.push((cell, value));
    }
    for prop in &program.comps[comp].props {
        if prop.default.is_some() || props.iter().any(|(cell, _)| *cell == prop.cell) {
            continue;
        }
        let cell = &program.comps[comp].cells[prop.cell];
        let made_up = setup
            .samples
            .then(|| sample(runtime, cell.ty, cell.name.as_str()))
            .flatten();
        let Some(value) = made_up.and_then(|data| runtime.value_of(cell.ty, &data).ok()) else {
            return Err(Wrong(format!(
                "`{}` needs a value for `{}`, a `{}`",
                program.comps[comp].name,
                cell.name,
                mosaic_ir::print::ty(&program, cell.ty)
            )));
        };
        props.push((prop.cell, value));
    }
    Ok(props)
}

/// Makes a value of a type of the program.
fn given(runtime: &mut Runtime, ty: TyId, value: &Given) -> Result<Value, Wrong> {
    match value {
        Given::Data(data) => runtime.value_of(ty, data).map_err(Wrong),
        Given::Json(json) => {
            let mut cx = Cx {
                runtime,
                outside: Outside::Nothing,
                scope: None,
                func: mosaic_ir::FuncId(0),
                span: Default::default(),
            };
            let read = crate::json::decode(&mut cx, ty, &json.to_string(), Default::default());
            match read.map_err(|trap| Wrong(trap.message().to_owned()))? {
                Value::Enum(0, parts) => Ok(parts.as_slice()[0].clone()),
                Value::Enum(_, parts) => Err(Wrong(json_error(parts.as_slice()))),
                _ => unreachable!("`decode` gives a `Result`"),
            }
        }
    }
}

/// A `JsonError` in words.
fn json_error(parts: &[Value]) -> String {
    let texts = |value: &Value| match value {
        Value::Struct(parts) => {
            let texts = parts.as_slice().iter().filter_map(|part| match part {
                Value::Str(text) if !text.is_empty() => Some(text.to_string()),
                _ => None,
            });
            texts.collect::<Vec<_>>().join(" at ")
        }
        other => format!("{other:?}"),
    };
    parts.iter().map(texts).collect::<Vec<_>>().join(", ")
}
