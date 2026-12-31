//! The state of the library: one for the program, used by one thread.
//!
//! The program calls into the library while the library calls the program, for example to set a text while a scene waits for a turn to be
//! over. So nothing here is borrowed while code of the program runs: every function of the interface borrows for itself, with [`with`]. A
//! scene that waits lends itself out: [`Window::now`] is the way to it for the time being.

use std::cell::{Cell, RefCell, UnsafeCell};
use std::collections::{BTreeSet, HashMap};
use std::hint::black_box;
use std::path::PathBuf;
use std::ptr;

use mosaic_abi::Part;
use mosaic_scene::{NodeId, Ruler, Scene};

use crate::abi::{App, Frame, Surroundings};
use crate::carry::LetGo;
use crate::images::Images;
use crate::nodes::{Cx, Entry, Nodes, Number, Themed};
use crate::ops::Ops;
use crate::services::Wish;
use crate::services::clock::{Fake, Random};
use crate::services::storage::Problem;
use crate::styles::{Known, Sheet};

/// Something that only the main thread uses.
pub(crate) struct Main<T>(UnsafeCell<T>);

// SAFETY: only the thread that runs `mos_main` calls anything here: everything in `mosaic.h` says so, and what the library does on other
// threads doesn't use these.
unsafe impl<T> Sync for Main<T> {}

impl<T> Main<T> {
    pub const fn new(value: T) -> Self {
        Self(UnsafeCell::new(value))
    }
}

impl<T> std::ops::Deref for Main<T> {
    type Target = T;
    fn deref(&self) -> &T {
        // SAFETY: only shared references are made.
        unsafe { &*self.0.get() }
    }
}

/// What only some programs have the code for. Whatever needs it sets this.
///
/// The optimizer sees the whole library. It would find that only one thing is ever set, put that into the place of each call, and every program would
/// have the code. So it isn't told what is set.
#[cfg_attr(
    not(any(feature = "desktop", target_family = "wasm")),
    allow(dead_code)
)]
pub(crate) struct Hook<T>(Main<Cell<Option<T>>>);

#[cfg_attr(
    not(any(feature = "desktop", target_family = "wasm")),
    allow(dead_code)
)]
impl<T: Copy> Hook<T> {
    pub const fn new() -> Self {
        Self(Main::new(Cell::new(None)))
    }

    pub fn set(&self, value: T) {
        self.0.set(Some(black_box(value)));
    }

    pub fn get(&self) -> Option<T> {
        self.0.get()
    }
}

static STATE: Main<RefCell<Option<Runtime>>> = Main::new(RefCell::new(None));

/// A window with what it shows.
pub(crate) struct Window {
    /// Made by `Box::into_raw`. Null when it was freed: then the place can have another window.
    scene: *mut Scene,
    /// The scene, as long as it isn't at work; or what it lends to the program while it waits. Null while nobody may change it.
    now: *mut Scene,
    /// The main component. Null before it was made and after it was closed.
    pub frame: *mut Frame,
    pub root: Number,
    pub known: Known,
    pub around: Surroundings,
    /// As far as the platform tells. It counts only while the window can be seen: see `active` of what is around it.
    pub has_keyboard: bool,
    /// Measures texts with the fonts of the scene, also while that is at work.
    pub ruler: Ruler,
    /// The state of the fonts that the program knows.
    generation: u32,
}

/// What `focus.to` and `focus.clear` want when the turn is over.
pub(crate) enum Focus {
    /// Inside of the first of these nodes, among those that its instance has named, or else of the next one. All, if the instance is null.
    To(Vec<(Number, Cx)>, mosaic_scene::Str),
    Clear,
    /// To what had it last outside of this node, which can be gone.
    Back(Number),
}

pub(crate) struct Runtime {
    pub app: &'static App,
    pub sheet: Sheet,
    pub nodes: Nodes,
    pub windows: Vec<Window>,
    /// The app can open its other windows. Otherwise the first one shows what is in them.
    pub has_windows: bool,
    /// Who keeps the things in space of a window, once the program shows some.
    #[cfg(feature = "space")]
    pub space: Option<fn() -> Box<dyn mosaic_abi::Space>>,
    /// Measures texts while there is no window.
    pub ruler: Option<Ruler>,
    pub images: Images,
    /// By key, the shaders of drawings that say where they stop.
    #[cfg(feature = "gpu")]
    pub shaders: HashMap<u64, &'static crate::abi::Shader>,
    pub ops: Ops,
    /// The time of the platform's clock in ms. It stands still while the program runs.
    pub time: f64,
    /// The time of the newest frame of any window.
    pub last_frame: f64,
    /// The same as a time since 1970, once the program has asked for it.
    pub epoch: Option<f64>,
    pub focus: Option<Focus>,
    /// What the front has to do for the program.
    pub wishes: Vec<Wish>,
    /// Whether the program hears of new sizes in a turn that isn't over.
    pub is_sizing: bool,
    /// Instances that heard of another size than their first in this frame.
    pub told: Vec<Cx>,
    /// Layouts of this frame that made the program do something.
    pub rounds: u32,
    /// The last of them did, too.
    pub goes_on: bool,
    pub storage_problem: Problem,
    pub random: Random,
    /// Time and random numbers of a test.
    pub fake: Option<Fake>,
    /// Where files and storage are, if not where the system wants them.
    pub data: Option<PathBuf>,
    /// What the user speaks, such as `en-US`.
    pub language: String,
    /// Which clocks this place has, once somebody has looked.
    pub zone: Option<crate::turns::Zone>,
    /// Whether a part of a window has its own theme.
    pub has_parts: bool,
    /// Whether a slot of a node depends on the theme.
    pub has_themed: bool,
    /// The nodes with lists whose items may be carried, by where the program counts the items.
    pub lists: HashMap<*const u32, Number>,
    pub last_drop: Option<LetGo>,
    /// What was said about lists that can't have places, with the place in the source.
    pub warned: BTreeSet<(u32, &'static str)>,
}

/// Uses the state.
///
/// # Panics
/// Before the start, or when code of the program runs inside of `f`: nothing here does that.
pub(crate) fn with<R>(f: impl FnOnce(&mut Runtime) -> R) -> R {
    let mut state = STATE.borrow_mut();
    #[cfg(feature = "test-host")]
    crate::test_host::begin(&mut state);
    f(state.as_mut().expect("the program has started"))
}

/// Whether the program has started, and hasn't ended.
pub(crate) fn is_started() -> bool {
    STATE.borrow().is_some()
}

/// Starts with an empty state, and forgets one that was there.
pub(crate) fn start(app: &'static App) {
    drop(STATE.replace(Some(new(app))));
}

pub(crate) fn new(app: &'static App) -> Runtime {
    Runtime {
        app,
        sheet: Sheet::new(app),
        nodes: Nodes::default(),
        windows: Vec::new(),
        has_windows: false,
        ruler: None,
        images: Images::default(),
        #[cfg(feature = "gpu")]
        shaders: HashMap::default(),
        ops: Ops::default(),
        time: 0.0,
        last_frame: 0.0,
        epoch: None,
        focus: None,
        wishes: Vec::new(),
        is_sizing: false,
        told: Vec::new(),
        rounds: 0,
        goes_on: false,
        storage_problem: Problem::None,
        random: Random::default(),
        fake: None,
        data: None,
        language: "en".to_owned(),
        zone: None,
        has_parts: false,
        has_themed: false,
        #[cfg(feature = "space")]
        space: None,
        lists: HashMap::new(),
        last_drop: None,
        warned: BTreeSet::new(),
    }
}

/// Frees everything.
pub(crate) fn end() {
    drop(STATE.replace(None));
}

#[cfg(feature = "embed")]
impl Runtime {
    /// Frees the scene of a window that is closed. Its place is free for another one.
    pub fn free_window(&mut self, place: usize) {
        let pictures = self.nodes.clear(place as u16);
        self.let_go(pictures);
        let window = &mut self.windows[place];
        window.root = 0;
        window.known = Known::default();
        window.now = ptr::null_mut();
        let scene = std::mem::replace(&mut window.scene, ptr::null_mut());
        // SAFETY: made by `Box::into_raw`. No code of the scene runs, and nobody finds it any more.
        drop(unsafe { Box::from_raw(scene) });
    }
}

impl Window {
    pub fn new(scene: Scene, around: Surroundings) -> Self {
        let ruler = scene.ruler();
        let scene = Box::into_raw(Box::new(scene));
        Self {
            generation: ruler.generation(),
            ruler,
            scene,
            now: scene,
            frame: ptr::null_mut(),
            root: 0,
            known: Known::default(),
            around,
            has_keyboard: true,
        }
    }

    /// The scene, unless it is at work.
    pub fn scene(&mut self) -> Option<&mut Scene> {
        // SAFETY: `now` is null, the scene of this window that nobody else uses, or what a call of `Host` has lent for the time that it takes.
        // There is only one reference at a time, because `self` is borrowed as long as it is used.
        unsafe { self.now.as_mut() }
    }

    /// The scene and what is known of it.
    pub fn both(&mut self) -> Option<(&mut Scene, &mut Known)> {
        // SAFETY: as in `scene`.
        Some((unsafe { self.now.as_mut() }?, &mut self.known))
    }

    /// Whether the fonts have changed since this was asked the last time.
    pub fn has_other_fonts(&mut self) -> bool {
        let now = self.ruler.generation();
        std::mem::replace(&mut self.generation, now) != now
    }

    /// Whether this is only a place for one.
    pub fn is_free(&self) -> bool {
        self.scene.is_null()
    }

    pub fn is_open(&self) -> bool {
        !self.frame.is_null()
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if !self.scene.is_null() {
            // SAFETY: made by `Box::into_raw`, and nothing uses it any more.
            drop(unsafe { Box::from_raw(self.scene) });
        }
    }
}

/// Lets a scene work, which can call the program. Until it is done, the program reaches it only through [`lent`].
pub(crate) fn at_work<R>(window: usize, f: impl FnOnce(&mut Scene) -> R) -> R {
    let scene = with(|rt| {
        let window = &mut rt.windows[window];
        // A test can look at a window in a handler, which has got the scene.
        let now = std::mem::replace(&mut window.now, ptr::null_mut());
        if now.is_null() { window.scene } else { now }
    });
    // SAFETY: windows are never taken out of the list while the program runs, so the scene is there; and while `now` is null or belongs to
    // `lent`, nobody else makes a reference to it.
    let result = f(unsafe { &mut *scene });
    with(|rt| {
        rt.windows[window].now = scene;
    });
    result
}

/// Runs `f`, which calls the program, while the scene of a window waits. What the program does with this window goes to `scene`.
pub(crate) fn lent<R>(window: usize, scene: &mut Scene, f: impl FnOnce() -> R) -> R {
    let scene: *mut Scene = scene;
    let before = with(|rt| std::mem::replace(&mut rt.windows[window].now, scene));
    let result = f();
    with(|rt| rt.windows[window].now = before);
    result
}

impl Runtime {
    /// The scene that a node belongs to, and its id there.
    pub fn at(&mut self, number: Number) -> Option<(&mut Scene, NodeId)> {
        let entry = self.nodes.get(number)?;
        let (window, node) = (usize::from(entry.window), entry.node?);
        Some((self.windows[window].scene()?, node))
    }

    /// The theme that is right for a window, with text of this size, and with more contrast or without.
    pub fn theme_for(&self, dark: bool, text_size: u8, high_contrast: bool) -> u16 {
        let app = self.app;
        let theme = match (crate::front::has_cells(), dark) {
            (true, true) => return app.terminal_dark_theme,
            (true, false) => return app.terminal_theme,
            (false, true) => app.dark_theme,
            (false, false) => app.light_theme,
        };
        let has_sizes = app.size_themes != app.contrast_themes;
        let sized = if has_sizes {
            u16::from(text_size) * app.size_themes
        } else {
            0
        };
        let more = if high_contrast {
            app.contrast_themes
        } else {
            0
        };
        theme + sized + more
    }

    /// The theme that a node uses, as a place in `mos_app.themes`.
    pub fn theme_at(&mut self, number: Number) -> u16 {
        let Some(entry) = self.nodes.get(number) else {
            return 0;
        };
        let (window, mut node) = (entry.window, entry.node);
        let place = usize::from(window);
        let mut parts = Vec::new();
        if self.has_parts {
            while let Some(id) = node {
                let entry = self
                    .nodes
                    .number(window, id)
                    .and_then(|n| self.nodes.get(n));
                if let Some(more) = entry.and_then(|entry| entry.more.as_ref()) {
                    parts.extend(more.theme);
                    parts.extend(more.themes_around.iter().map(|(_, theme)| *theme));
                }
                node = self.windows[place].scene().and_then(|s| s.parent(id));
            }
        }
        let theme = self.windows[place].known.theme;
        self.sheet.inside(theme, parts)
    }

    /// Computes the values of slots that depend on the theme again.
    pub fn themes_changed(&mut self) {
        if !self.has_themed {
            return;
        }
        let themed = |(number, entry): (Number, &Entry)| {
            let more = entry.more.as_ref()?;
            (!more.themed.is_empty()).then_some(number)
        };
        let nodes: Vec<Number> = self.nodes.iter().filter_map(themed).collect();
        for number in nodes {
            let count = self.nodes.more(number).map_or(0, |more| more.themed.len());
            (0..count).for_each(|at| self.set_themed(number, at));
        }
    }

    /// Gives a slot that depends on the theme its value.
    pub fn set_themed(&mut self, number: Number, at: usize) {
        let theme = self.theme_at(number);
        let Some((slot, themed)) = self
            .nodes
            .get(number)
            .and_then(|entry| entry.more.as_ref()?.themed.get(at))
        else {
            return;
        };
        let slot = *slot;
        let value = match themed {
            Themed::Use(wanted) => {
                let wanted = *wanted;
                self.sheet.value(theme, wanted)
            }
            Themed::Transition(transition, missing, leaves) => {
                let (mut transition, missing, leaves) = (transition.clone(), *missing, *leaves);
                let usual = self.sheet.usual_motion(theme, leaves);
                for (part, is_missing) in Part::ALL.into_iter().zip(missing) {
                    if is_missing {
                        *transition.motion.of_mut(part) = usual;
                    }
                }
                mosaic_scene::Value::Transition(transition.into())
            }
        };
        if let Some((scene, node)) = self.at(number) {
            scene.set(node, (slot >> 8) as u8, slot as u8, value);
        }
    }

    /// What has to be right before a scene goes on: called after the program has done something.
    pub fn tidy(&mut self) {
        self.move_focus();
        for window in &mut self.windows {
            if let Some((scene, known)) = window.both() {
                self.sheet.catch_up(known, scene);
            }
        }
        self.forget_pictures();
    }

    /// Gives the focus to where the turn wanted it.
    fn move_focus(&mut self) {
        match self.focus.take() {
            None => {}
            Some(Focus::Clear) => {
                let scenes = self.windows.iter_mut().filter_map(Window::scene);
                scenes.for_each(|scene| scene.focus(None, false));
            }
            Some(Focus::Back(inside)) => {
                let entry = self.nodes.get(inside);
                let found = entry.and_then(|entry| Some((usize::from(entry.window), entry.node?)));
                let window = match found {
                    Some((window, _)) => self.windows.get_mut(window),
                    None => self.windows.iter_mut().find(|window| window.is_open()),
                };
                if let Some(scene) = window.and_then(Window::scene) {
                    scene.focus_back(found.map(|(_, node)| node));
                }
            }
            Some(Focus::To(places, id)) => {
                let id = mosaic_scene::Value::Str(id);
                for (inside, instance) in places {
                    if self.focus_in(inside, instance, &id) {
                        return;
                    }
                }
            }
        }
    }

    /// Gives the focus to the first node with this `id` that an instance has named, or the first one in it that can have it. Whether there is one.
    fn focus_in(&mut self, inside: Number, instance: Cx, id: &mosaic_scene::Value) -> bool {
        let inside = if inside == 0 {
            let open = self.windows.iter().find(|window| window.is_open());
            open.map_or(0, |window| window.root)
        } else {
            inside
        };
        let Some((window, node)) =
            (self.nodes.get(inside)).and_then(|entry| Some((entry.window, entry.node?)))
        else {
            return false;
        };
        let nodes = &self.nodes;
        let Some(scene) = self.windows[usize::from(window)].scene() else {
            return false;
        };
        let is_named = |node: NodeId| {
            let entry = nodes
                .number(window, node)
                .and_then(|number| nodes.get(number));
            let mut named = entry.iter().filter_map(|entry| entry.more.as_ref());
            instance.is_null() || named.any(|more| more.named.contains(&instance))
        };
        let mut work = vec![node];
        while let Some(node) = work.pop() {
            if scene.prop(node, mosaic_abi::PropId::Id) == *id && is_named(node) {
                scene.focus(Some(node), false);
                return true;
            }
            let start = work.len();
            work.extend(scene.children(node));
            work[start..].reverse();
        }
        false
    }
}
