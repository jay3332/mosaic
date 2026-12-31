//! A running program.

mod again;
mod carry;
mod cells;
mod changes;
mod commands;
mod convert;
mod cycles;
mod drive;
mod events;
mod frames;
mod items;
mod keep;
mod locale;
mod make;
mod names;
mod nodes;
mod open;
mod page;
mod pixels;
mod remove;
mod routes;
mod secrets;
mod services;
mod spent;
mod tasks;
mod tests;
mod theme;
mod time;
mod trace;
mod turns;
mod update;
mod windows;
mod works;

use std::any::Any;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use mosaic_base::{Idx, IndexVec, Span};
use mosaic_ir::stacks::{PileId, Stacks};
use mosaic_ir::{CellId, CompId, FuncId, Program, ServiceId, TokenId};
use mosaic_scene::{ImageRef, Picture, Ruler, Scene};
use mosaic_text::FontDb;

use crate::cells::Facts;
use crate::code::Chunk;
use crate::context::Outside;
use crate::drawing::Images;
use crate::exec::TICKS;
use crate::instance::{Level, Scope};
use crate::plan::{Plans, ProvidePlan};
use crate::platform::{OperationId, Platform};
use crate::stack::{Saved, Stack};
use crate::task::Task;
use crate::value::Image;
use crate::views::NodeView;
use crate::{Trap, Value};

pub(crate) use self::changes::Changes;
pub(crate) use self::convert::wants_motion;
pub(crate) use self::drive::Usual;
pub(crate) use self::events::FocusWish;
pub use self::keep::{CellRole, CellState, InstanceState, Lost, Restored, Snapshot};
pub use self::open::{Awaits, Open};
pub(crate) use self::secrets::is_secret;
pub use self::secrets::{HIDDEN, Secrets};
pub(crate) use self::spent::Counter;
pub use self::spent::{IsOwn, Spent, Took};
pub use self::trace::{Change, Ran, Seen, Sent, Turn, Updated, Writer};
pub use self::windows::{Look, WindowInfo};

use self::cells::Global;
use self::theme::InForce;
pub(crate) use self::windows::Seat;
use self::windows::{Around, Window};

/// The numbers of the connections for answers that come in parts.
#[derive(Default)]
pub(crate) struct HttpLines {
    pub last: i32,
    /// Those with which something was sent, and that nobody has closed.
    pub open: Vec<i32>,
}

/// A running program: its instances, tasks and windows.
///
/// It does nothing by itself. Whoever runs it calls [`start`](Self::start), passes [`input`](Self::input) on, asks for a
/// [`frame`](Self::frame) when something happened or is [due](Self::wake_at), and reports what operations of the [`Platform`] gave.
/// A program that stops stays as it is: see [`stopped`](Self::stopped).
pub struct Runtime {
    pub(crate) program: Rc<Program>,
    pub(crate) facts: Facts,
    pub(crate) code: Compiled,
    pub(crate) plans: Plans,
    /// Compiled `mount`s, which differ from other functions in what happens at their end.
    mounts: HashMap<FuncId, Rc<Chunk>>,
    platform: Box<dyn Platform>,
    fonts: Rc<dyn Fn() -> FontDb>,

    // What runs
    pub(crate) stack: Stack,
    /// For texts that are being joined.
    pub(crate) joined: String,
    pub(crate) ticks: u32,
    pub(crate) steps: u64,
    pub(crate) step_limit: Option<u64>,
    pixel_limit: Option<u64>,
    before_act: Option<BeforeAct>,
    /// Counts where steps are taken, if somebody wants to know. Then each one is a tick.
    pub(crate) counter: Option<Box<Counter>>,
    pub(crate) cancel: Arc<AtomicBool>,
    pub(crate) most_calls: usize,
    /// Where the native stack was when the runtime was entered, and how much of it may be used.
    pub(crate) stack_start: Option<usize>,
    pub(crate) stack_limit: usize,
    pub(crate) is_live: bool,
    stopped: Option<Trap>,
    /// What the app does when the program has stopped, until then.
    on_stop: Option<FuncId>,
    places: Option<Rc<dyn Fn(Span) -> String>>,

    // Values
    pub(crate) now: Changes,
    globals: Vec<Global>,
    images: Images,
    speech: locale::Speech,
    shaders: pixels::Shaders,
    shader_runner: Option<&'static (dyn Any + Send + Sync)>,
    spirv: Option<Translate>,
    /// The answers that come in parts.
    pub(crate) http_lines: HttpLines,
    /// The connections of `std/core/sockets.mos` that nobody has closed.
    pub(crate) sockets: Vec<i32>,
    /// What tokens are for the drawing whose pixels are being computed.
    given_tokens: Rc<[(TokenId, Value)]>,

    // The tree
    /// Services that aren't provided to only a part of the tree, in the order in which they were made.
    services: Vec<Rc<Scope>>,
    windows: Vec<Window>,
    /// The one that had the keyboard last.
    last_used: u32,
    /// What the windows of the app were before the program was changed.
    seats: Vec<Seat>,
    /// Measures texts for services without any window.
    ruler: Option<Ruler>,
    /// What the app or a test provides.
    root: Rc<Level>,
    /// Facts for services without any window. What it says about sight is so for any window.
    nowhere: Around,
    storage: windows::Storage,
    look: Look,
    /// Instances that give their page a title, in no order.
    titled: Vec<Weak<Scope>>,
    /// Instances that are gone, but that something may still hold on to.
    removed: Vec<Weak<Scope>>,
    removed_before: usize,
    /// What was removed and whose code still has to run, in this order.
    ending: VecDeque<remove::Removed>,
    /// What has stopped so far, while [all code ends](Self::end_all_code).
    pub(crate) stops: Option<Vec<Trap>>,
    /// The call that stopped last meanwhile, as it was then.
    pub(crate) stopped_in: Option<Saved>,
    /// Scopes and nodes that are about to go, for each removal that has begun behind those of the one around it.
    going: (Vec<Rc<Scope>>, Vec<Rc<NodeView>>),
    routes: Vec<Option<Rc<routes::Route>>>,

    // Themes
    theme_now: InForce,
    themes: Vec<Rc<theme::Table>>,
    themes_changed: u64,
    /// The pile for which the value of a token is made.
    computing: Option<PileId>,
    stacks: Rc<Stacks>,
    enter_token: Option<TokenId>,
    exit_token: Option<TokenId>,
    settle_token: Option<TokenId>,
    outermost: theme::Outermost,
    /// The app has other themes for terminals.
    is_terminal: bool,

    // Turns
    is_in_turn: bool,
    /// Rounds that this turn may still have.
    rounds_left: u32,
    /// What the program has begun by itself last, for saying what doesn't come to an end.
    begun: Option<turns::Begun>,
    /// The first thing that this round has put off.
    is_put_off: Option<turns::PutOff>,
    /// How many passes over the views there have been.
    pass: u32,
    has_worked: bool,
    ready: VecDeque<Rc<Task>>,
    /// The same for the code of a test itself.
    ready_outside: VecDeque<Rc<Task>>,
    /// Those that wait with `until`, the ones that have waited longest first.
    held: Vec<Rc<Task>>,
    /// Those that keep a window open with `window.closing`, with its number, in the order in which they began to wait.
    closing: Vec<(Rc<Task>, u32)>,
    /// Wishes for a full screen, or for its end, that have no answer yet: which operation it is, and the window.
    filling: Vec<(OperationId, u32, bool)>,
    /// How many of those in `closing` have gone on since the turn began to settle.
    let_go: u32,
    wanted_focus: Option<(FocusWish, Option<Rc<Scope>>)>,

    // Time and operations
    /// What the clock of the platform shows during this turn, in ms.
    time: f64,
    last_frame: f64,
    /// Numbers for timers and operations.
    numbers: u64,
    timers: time::Timers,
    /// What was there at once, and is given to those who wait in a later turn.
    known: VecDeque<(u64, Rc<Task>, Value)>,
    /// Keys that the program gives its window in the next turn, and whether they repeat. They have numbers as `known`.
    typed: VecDeque<(u64, Rc<Task>, usize, bool)>,
    /// The numbers of the gamepads that the program has heard of.
    pads: Vec<i32>,
    pad_held: drive::PadHeld,
    frame_waiters: Vec<Rc<Task>>,
    operations: BTreeMap<u64, open::Operation>,

    // Works in the background
    /// Those that haven't arrived, by the numbers that timers and operations have too: in the order in which they were started.
    works: BTreeMap<u64, works::Work>,
    /// The calls of the one that has begun. While it runs, this is the stack of everything else.
    work_stack: Stack,
    /// How long the one that runs may go on, if it may not run to its end.
    pub(crate) slice: Option<works::Slice>,
    /// What the one that runs has printed.
    printed: Option<Vec<String>>,
    /// The time at which they last had their part of a picture.
    sliced_at: f64,
    /// Works wait until somebody says so: see [`Runtime::hold_works`].
    holds_works: bool,

    // Frames
    /// Which window's scene is outside, while it calls.
    lent: Option<u32>,
    /// An empty scene that takes its place.
    spare: Option<Scene>,
    frame_rounds: u32,
    /// The turn in which instances hear of new sizes has begun.
    is_sizing: bool,
    /// How many frames there were.
    frame_count: u64,
    just_sized: Vec<Rc<Scope>>,
    /// Instances whose root view went away while the pointer, a press or the focus was in it.
    rootless: Vec<Weak<Scope>>,

    // Tests and tools
    usual: drive::Usual,
    /// A test runs, and not the app.
    is_test: bool,
    /// The next task is the body of a test.
    is_body: bool,
    /// Tasks without an instance: those that a test has started, which belong to it.
    loose: Vec<Rc<Task>>,
    /// What tests have in place of the implementations of the library.
    stand_ins: Vec<(ServiceId, CompId)>,
    clock_service: Option<ServiceId>,
    test_clock_comp: Option<CompId>,
    warnings: Vec<Warning>,
    last_drop: Option<carry::LetGo>,

    // Tools
    /// Paths for instances, once somebody wants them.
    names: Option<Box<names::Names>>,
    /// What new instances begin with, while the state of another run is brought back.
    keeping: Option<Box<keep::Keeping>>,
    /// Notes what happens, if somebody wants to know.
    recorder: Option<Box<trace::Recorder>>,
    watch: trace::Watch,
    /// What was in fields for passwords.
    secrets: secrets::Kept,
}

/// Makes words for Vulkan of both texts for OpenGL.
pub type Translate = fn([&str; 2]) -> Result<[Vec<u32>; 2], String>;

/// Gets the number of a window and its scene.
pub type BeforeAct = Rc<dyn Fn(u32, &Scene)>;

/// Settings of a [`Runtime`].
#[derive(Clone)]
pub struct Options {
    /// Makes the fonts for each window. [`FontDb::bundled`] if not set.
    pub fonts: Rc<dyn Fn() -> FontDb>,
    /// The program stops after about so many steps of its code, for running programs that may never end.
    pub step_limit: Option<u64>,
    /// A drawing whose function `pixel` would take more steps than this for all of its pixels isn't painted, for whoever
    /// measures what is around it and hasn't the time: see [`PixelFunction::Unseen`](mosaic_scene::PixelFunction::Unseen).
    pub pixel_limit: Option<u64>,
    /// Is called with a window of a test each time before the test does something with it, for whoever wants to know what came in between.
    pub before_act: Option<BeforeAct>,
    /// Counts the steps, for [`Runtime::take_spent`]. The function says which places are in the program and not in the library.
    pub counts: Option<IsOwn>,
    /// Notes every turn from the start, as after [`Runtime::trace`]. Only so is it known of the first change of each view whether it is one.
    pub traces: bool,
    /// Another thread can set this to stop the program.
    pub cancel: Arc<AtomicBool>,
    /// How many calls may be active at the same time.
    pub most_calls: usize,
    /// How many bytes of the stack of the thread may be used. 1000 computed values that need each other, which every program may have, take 2 MB.
    /// That is all that a thread has which doesn't ask for more, so the usual limit is lower.
    pub stack_limit: usize,
    /// Somebody uses the program while it runs, and it goes on between two pictures. So it may go on and on without any time passing: that is how
    /// `clock.sleep(0s)` does long work in pieces. Without this, as for a tool, it counts as endless and stops the program.
    pub is_live: bool,
    /// What the person prefers.
    pub look: Look,
    /// What runs shaders in the windows of the program: `mosaic_gpu::SHADERS`. Without it, the functions `pixel` of drawings run here.
    pub shaders: Option<&'static (dyn Any + Send + Sync)>,
    /// For testing the checker: runs the condition of a refinement type also where the checker has proved it, and stops with
    /// [`Code::Unsupported`](crate::Code::Unsupported) if it doesn't hold. Tests do, because it is on in builds with `debug_assertions`.
    /// Without it, nothing of this is in the code that runs.
    pub checks_proofs: bool,
    /// Makes their words for Vulkan: `mosaic_spirv::pixel`. Only those who paint with it need this.
    pub spirv: Option<Translate>,
    /// How a place in the source is written, `app.mos:12:3`, for `on stop` of the app. Without it, no place is known there.
    pub places: Option<Rc<dyn Fn(Span) -> String>>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            places: None,
            fonts: Rc::new(FontDb::bundled),
            step_limit: None,
            pixel_limit: None,
            before_act: None,
            counts: None,
            traces: false,
            cancel: Arc::default(),
            most_calls: 10_000,
            stack_limit: 1 << 20,
            is_live: false,
            look: Look::default(),
            shaders: None,
            checks_proofs: cfg!(debug_assertions),
            spirv: None,
        }
    }
}

impl fmt::Debug for Options {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Options {{ step_limit: {:?}, look: {:?} }}",
            self.step_limit, self.look
        )
    }
}

/// Something that is probably a mistake in the program, but doesn't stop it.
#[derive(Clone, Debug, PartialEq)]
pub struct Warning {
    /// For people.
    pub message: String,
    /// Where.
    pub span: Span,
}

/// Functions that were compiled because they were called.
#[derive(Default)]
pub(crate) struct Compiled(IndexVec<FuncId, Option<Rc<Chunk>>>);

impl Compiled {
    #[inline]
    pub(crate) fn get(&self, func: FuncId) -> Option<Rc<Chunk>> {
        self.0.raw.get(func.index())?.clone()
    }

    pub(crate) fn set(&mut self, func: FuncId, chunk: Rc<Chunk>) {
        while self.0.len() <= func.index() {
            self.0.push(None);
        }
        self.0[func] = Some(chunk);
    }
}

/// Where the values for the properties of a new instance come from.
pub(crate) enum Props<'a> {
    /// There are none.
    None,
    Values(&'a [(CellId, Value)]),
    /// Code of a `provide`, and the block that it belongs to.
    Plan(&'a ProvidePlan, Option<&'a Rc<Scope>>),
    /// The call that the root of the instance knows.
    Call,
}

impl Runtime {
    /// Prepares a program. Nothing of it runs yet.
    pub fn new(program: Rc<Program>, platform: Box<dyn Platform>, options: Options) -> Self {
        let (clock_service, test_clock_comp) = Self::find_clock(&program);
        let token = |name: &str| theme::token_named(&program, name);
        let look = options.look;
        let mut facts = Facts::new(&program);
        facts.checks_proofs = options.checks_proofs;
        let mut runtime = Self {
            facts,
            code: Compiled::default(),
            plans: Plans::default(),
            mounts: HashMap::new(),
            fonts: options.fonts,
            stack: Stack::default(),
            ticks: if options.counts.is_some() { 1 } else { TICKS },
            steps: 0,
            joined: String::new(),
            step_limit: options.step_limit,
            pixel_limit: options.pixel_limit,
            before_act: options.before_act,
            counter: options.counts.map(|is_own| Box::new(Counter::new(is_own))),
            cancel: options.cancel,
            most_calls: options.most_calls,
            stack_start: None,
            stack_limit: options.stack_limit,
            is_live: options.is_live,
            stopped: None,
            on_stop: None,
            places: options.places,
            now: Changes::default(),
            globals: program.globals.iter().map(|_| Global::default()).collect(),
            images: Images::default(),
            speech: locale::Speech::default(),
            shaders: pixels::Shaders::default(),
            shader_runner: options.shaders,
            spirv: options.spirv,
            given_tokens: Rc::new([]),
            services: Vec::new(),
            windows: Vec::new(),
            last_used: 0,
            seats: Vec::new(),
            ruler: None,
            root: Level::outermost(None, Vec::new()),
            storage: windows::Storage::default(),
            nowhere: Around {
                width: 0.0,
                height: 0.0,
                dark: look.dark,
                reduced_motion: look.reduced_motion,
                can_hover: look.can_hover,
                rtl: false,
                sight: windows::Sight::FRONT,
                fonts: 0,
                theme: None,
                changed: 0,
            },
            look,
            removed: Vec::new(),
            titled: Vec::new(),
            removed_before: 0,
            ending: VecDeque::new(),
            stops: None,
            stopped_in: None,
            going: Default::default(),
            routes: Vec::new(),
            theme_now: InForce::default(),
            themes: Vec::new(),
            themes_changed: 0,
            computing: None,
            stacks: Rc::new(Stacks::of(&program)),
            enter_token: token("motion.enter"),
            exit_token: token("motion.exit"),
            settle_token: token("motion.settle"),
            outermost: theme::Outermost::new(token),
            // What a program for the command line shows is in a terminal, too.
            is_terminal: platform.name() == "terminal"
                || program.app.as_ref().is_some_and(|app| app.is_command),
            is_in_turn: false,
            rounds_left: turns::ROUNDS,
            begun: None,
            is_put_off: None,
            pass: 0,
            has_worked: false,
            ready: VecDeque::new(),
            ready_outside: VecDeque::new(),
            held: Vec::new(),
            closing: Vec::new(),
            filling: Vec::new(),
            let_go: 0,
            wanted_focus: None,
            time: 0.0,
            last_frame: 0.0,
            numbers: 1,
            timers: time::Timers::default(),
            known: VecDeque::new(),
            pads: Vec::new(),
            pad_held: drive::PadHeld::default(),
            typed: VecDeque::new(),
            frame_waiters: Vec::new(),
            operations: BTreeMap::new(),
            works: BTreeMap::new(),
            work_stack: Stack::default(),
            slice: None,
            printed: None,
            sliced_at: f64::NEG_INFINITY,
            holds_works: false,
            lent: None,
            spare: None,
            frame_rounds: 0,
            is_sizing: false,
            frame_count: 0,
            just_sized: Vec::new(),
            rootless: Vec::new(),
            usual: drive::Usual::default(),
            is_test: false,
            is_body: false,
            loose: Vec::new(),
            stand_ins: Vec::new(),
            clock_service,
            test_clock_comp,
            warnings: Vec::new(),
            last_drop: None,
            names: None,
            keeping: None,
            recorder: None,
            http_lines: HttpLines::default(),
            sockets: Vec::new(),
            watch: Default::default(),
            secrets: Default::default(),
            platform,
            program,
        };
        runtime.nowhere.rtl = runtime.is_right_to_left(look);
        if options.traces {
            runtime.trace();
        }
        runtime
    }

    /// Only for trying library functions.
    #[cfg(test)]
    pub(crate) fn bare(program: Program, platform: impl Platform) -> Self {
        Self::new(Rc::new(program), Box::new(platform), Options::default())
    }

    /// What the whole program has.
    #[cfg(test)]
    pub(crate) fn top_level(&self) -> Rc<Level> {
        self.root.clone()
    }

    /// The program calls from here on: how deep they may go counts from this place.
    pub(crate) fn enter(&mut self) {
        let here = 0u8;
        self.stack_start = Some(std::ptr::from_ref(&here).addr());
    }

    /// The program that runs.
    pub fn program(&self) -> &Program {
        &self.program
    }

    /// The world around it.
    pub fn platform(&mut self) -> &mut dyn Platform {
        &mut *self.platform
    }

    /// Why the program has stopped, if it has. Nothing of it runs any more then.
    pub fn stopped(&self) -> Option<&Trap> {
        self.stopped.as_ref()
    }

    /// What is probably wrong with the program.
    pub fn warnings(&mut self) -> &[Warning] {
        self.take_pixel_stops();
        &self.warnings
    }

    fn warn(&mut self, warning: Warning) {
        self.warnings.push(warning);
    }

    /// What the library says to whoever writes the program, once for each place.
    pub(crate) fn advise(&mut self, words: &str, span: Span) {
        let warning = Warning {
            message: words.to_owned(),
            span,
        };
        if !self.warnings.iter().any(|known| known.span == span) {
            self.warn(warning);
        }
    }

    /// About how many steps the code of the program took so far.
    pub fn steps(&self) -> u64 {
        self.steps + u64::from(self.stride() - self.ticks)
    }

    /// How many steps there are from one tick to the next.
    pub(crate) fn stride(&self) -> u32 {
        if self.counter.is_some() { 1 } else { TICKS }
    }

    /// Calls a function that is outside of any component, without a turn around it: for tools and measurements. An `async` one gives a
    /// task.
    ///
    /// # Errors
    /// With the reason when the function stops.
    pub fn call(&mut self, func: FuncId, args: &mut [Value]) -> Result<Value, Trap> {
        self.enter();
        let chunk = self.compiled(func)?;
        if chunk.is_async {
            return self
                .start_task(chunk, None, &[], args, None)
                .map(Value::Task);
        }
        self.call_chunk(chunk, None, &[], args, &mut Outside::Nothing)
    }

    /// Gives all windows a picture that the platform didn't have at hand, or says with nothing that there is none.
    pub fn set_picture(&mut self, image: ImageRef, picture: Option<Picture>) {
        let mut is_shown = false;
        for window in &mut self.windows {
            is_shown |= window.scene.set_image(image, picture.clone());
            window.is_stale = true;
        }
        let source = self.images.get(image).cloned();
        if let Some(source) = source.filter(|source| matches!(**source, Image::Live(_)))
            && !is_shown
        {
            // Whoever shows it again asks for it again.
            for window in &mut self.windows {
                window.scene.set_image(image, None);
            }
            self.platform.unseen(image, &source);
        }
    }

    /// Text for people that shows a value of a type of the program.
    pub fn show_value(&self, ty: mosaic_ir::TyId, value: &Value) -> String {
        crate::value::show(&self.program, ty, value)
    }

    pub(crate) fn images(&mut self) -> &mut Images {
        &mut self.images
    }

    /// Calls a function in a foreign library.
    pub(crate) fn foreign(
        &mut self,
        library: mosaic_ir::ExternId,
        function: u32,
        arguments: &[Value],
    ) -> Result<Value, Trap> {
        let function = crate::foreign::Name::new(&self.program, library, function);
        self.platform.foreign(&function, arguments)
    }

    fn compiled_mount(&mut self, func: FuncId) -> Result<Rc<Chunk>, Trap> {
        if let Some(chunk) = self.mounts.get(&func) {
            return Ok(chunk.clone());
        }
        let program = self.program.clone();
        let source = crate::compile::Source {
            program: &program,
            facts: &self.facts,
        };
        let chunk = Rc::new(crate::compile::mount(source, func)?);
        self.mounts.insert(func, chunk.clone());
        Ok(chunk)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        // Instances, tasks and functions refer to each other.
        for top in self.tops() {
            top.dissolve();
        }
        for scope in std::mem::take(&mut self.removed)
            .iter()
            .filter_map(Weak::upgrade)
        {
            scope.dissolve();
        }
        self.root.dissolve();
    }
}

impl fmt::Debug for Runtime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a program with {} windows, stopped: {:?}",
            self.windows().count(),
            self.stopped
        )
    }
}
