//! The program as a library of another one: `mosaic/view.h` in the runtime of `mosaic_c`, for `mosaic build --lib`.
//!
//! Each instance of a component is the root of a scene of its own. The core keeps the list of them, with what the other program has set
//! (`mosaic/library.h`), and says when one has to be made or removed. Here are their scenes, what drives them by hand, and the clock.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
#[cfg(not(feature = "desktop"))]
use std::time::Instant;

use mosaic_abi::Cursor;
use mosaic_scene::{
    Ask, Button, Input, Modifiers, Point, PointerAction, PointerKind, Size, Str, TextInputState,
};

use self::access::Tree;
use crate::abi::{App, Frame, Surroundings};
use crate::front::surface::Surface;
use crate::ops::{self, Answer, Arrival, Scheduled, Sharing};
use crate::runtime::{self, Main, at_work, with};
use crate::services::{self, Wish};
use crate::turns::{self, Appearance, Turns};

mod access;

/// `mos_guest`. The fields before are those of the core.
#[repr(C)]
pub(crate) struct Item {
    kind: *const c_void,
    next: *mut Item,
    frame: *mut Frame,
    given: u64,
    waiting: u64,
    is_gone: bool,
    is_over: bool,
}

unsafe extern "C" {
    static mos_guest_calls: u32;
    fn mos_guests_do();
    fn mos_guests_end();
    fn mos_guest_show(item: *mut Item, root: u32, around: *const Surroundings) -> *mut Frame;
}

/// What is known of an instance before and after it is made.
struct Shown {
    item: *mut Item,
    /// The place of its scene in the list of the runtime.
    place: Option<usize>,
    size: Size,
    scale: f32,
    surface: Surface,
    /// When the scene wants its next picture.
    next: Option<f64>,
    turns: Turns,
    /// The name of the pointer that it wants.
    cursor: CString,
    typing: Option<Typing>,
    tree: Tree,
}

impl Shown {
    /// The scene is another one, or gone.
    fn forget(&mut self) {
        self.cursor = c_string(Cursor::Arrow.name());
        self.typing = None;
        self.tree = Tree::default();
    }
}

/// The text field that has the focus, with its texts for C.
struct Typing {
    state: TextInputState,
    kind: CString,
    text: CString,
}

impl Typing {
    fn of(state: TextInputState) -> Self {
        Self {
            kind: c_string(state.kind.name()),
            text: c_string(&state.text),
            state,
        }
    }
}

/// `mosaic_field`.
#[repr(C)]
struct Field {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    kind: *const c_char,
    text: *const c_char,
    from: u32,
    to: u32,
    multiline: bool,
    enter_submits: bool,
}

/// A function of the other program, and what it gets.
type Call<F> = Option<(F, *mut c_void)>;

/// Input that came while the program called the other one, and the instance that it is for. It is null for all of them.
type Later = (*mut Item, Box<dyn FnOnce()>);

struct State {
    shown: Vec<Shown>,
    later: VecDeque<Later>,
    appearance: Appearance,
    language: Option<String>,
    clipboard: String,
    asks: Call<extern "C" fn(*mut c_void, *const c_char, *const c_char)>,
    clock: Clock,
    #[cfg(feature = "desktop")]
    windows: Vec<Window>,
}

/// What a window was asked for.
#[cfg(feature = "desktop")]
pub(crate) struct Window {
    pub item: *mut Item,
    /// Closes the one that there is, if this is `None`.
    pub open: Option<(String, Size)>,
}

static STATE: Main<RefCell<State>> = Main::new(RefCell::new(State {
    shown: Vec::new(),
    later: VecDeque::new(),
    appearance: Appearance {
        dark: false,
        reduced_motion: false,
        right_to_left: false,
        can_hover: !cfg!(any(target_os = "ios", target_os = "android")),
        // The program around it says nothing about the size of text and the contrast.
        text_size: 0,
        high_contrast: false,
    },
    language: None,
    clipboard: String::new(),
    asks: None,
    clock: Clock::New,
    #[cfg(feature = "desktop")]
    windows: Vec::new(),
}));

/// Uses the state. No code of either program runs in `f`.
fn state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(&mut STATE.borrow_mut())
}

// Time ----------------------------------------------------------------------------------------------------------------

/// Where the time comes from.
#[derive(Clone, Copy)]
enum Clock {
    /// Nobody has looked yet.
    New,
    /// The system: the time since then.
    #[cfg(not(feature = "desktop"))]
    Since(Instant),
    /// The other program has said it.
    Told(f64),
}

/// The time of the clock that counts.
fn now() -> f64 {
    state(|state| match state.clock {
        Clock::Told(ms) => ms,
        // Windows use the same one, so time goes on when they come and go.
        #[cfg(feature = "desktop")]
        Clock::New => mosaic_shell::now(),
        #[cfg(not(feature = "desktop"))]
        Clock::New => {
            state.clock = Clock::Since(Instant::now());
            0.0
        }
        #[cfg(not(feature = "desktop"))]
        Clock::Since(start) => start.elapsed().as_secs_f64() * 1000.0,
    })
}

// What the core calls ---------------------------------------------------------------------------------------------------

/// Starts the program, unless it runs already.
///
/// # Safety
/// `app` describes the program and stays as it is.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_library_begin(app: *const App) {
    if runtime::is_started() {
        return;
    }
    // SAFETY: the caller promises it.
    let app: &'static App = unsafe { &*app };
    crate::front::begin_library(app, state(|state| state.language.clone()));
    turns::pass_time(now());
}

/// Ends a turn.
#[unsafe(no_mangle)]
pub extern "C" fn mos_library_settle() {
    turns::settle();
}

/// Makes the scene of an instance, and the instance.
///
/// # Safety
/// The item is in the list of the core and has no instance.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_guest_open(item: *mut Item) {
    let (size, scale, appearance) = shown(item, |shown, state| {
        shown.turns = Turns::new();
        shown.next = Some(0.0);
        shown.forget();
        (shown.size, shown.scale, state)
    });
    let around = with(|rt| {
        let theme = rt.theme_for(
            appearance.dark,
            appearance.text_size,
            appearance.high_contrast,
        );
        Surroundings {
            window_width: size.width.into(),
            window_height: size.height.into(),
            dark: rt.sheet.is_dark(theme),
            reduced_motion: appearance.reduced_motion,
            right_to_left: appearance.right_to_left,
            theme,
            can_hover: appearance.can_hover,
            fonts: 0,
            storage_problem: rt.storage_problem as u8,
            visible: true,
            active: true,
            typing: false,
            full_screen: false,
        }
    });
    let place = turns::open_with(
        crate::front::new_scene(),
        resize(size, scale),
        around,
        // SAFETY: `root` is the one of the new scene, and `around` is there during the call.
        |root, around| unsafe { mos_guest_show(item, root, around) },
    );
    shown(item, |shown, _| shown.place = Some(place));
}

/// The instance goes, and nobody uses the item any more.
#[unsafe(no_mangle)]
pub extern "C" fn mos_guest_close(item: *mut Item) {
    let gone = state(|state| {
        // Another one can get the same address.
        state.later.retain(|(of, _)| *of != item);
        let at = state.shown.iter().position(|shown| shown.item == item)?;
        Some(state.shown.swap_remove(at))
    });
    if let Some(place) = gone.and_then(|shown| shown.place)
        && runtime::is_started()
    {
        turns::close(place);
        with(|rt| rt.free_window(place));
    }
}

/// Uses what is known of an item, which begins here.
fn shown<R>(item: *mut Item, f: impl FnOnce(&mut Shown, Appearance) -> R) -> R {
    state(|state| {
        let at = state.shown.iter().position(|shown| shown.item == item);
        let at = at.unwrap_or_else(|| {
            state.shown.push(Shown {
                item,
                place: None,
                size: Size::new(800.0, 600.0),
                scale: 1.0,
                surface: Surface::new(),
                next: Some(0.0),
                turns: Turns::new(),
                cursor: c_string(Cursor::Arrow.name()),
                typing: None,
                tree: Tree::default(),
            });
            state.shown.len() - 1
        });
        f(&mut state.shown[at], state.appearance)
    })
}

fn resize(size: Size, scale: f32) -> Input {
    Input::Resize {
        size,
        scale,
        insets: [0.0; 4],
    }
}

// What the other program calls ------------------------------------------------------------------------------------------

/// Whether the program runs and can go on: not while it calls the other one.
fn can_go_on() -> bool {
    is_running() && !is_calling()
}

fn is_running() -> bool {
    runtime::is_started() && !HAS_STOPPED.load(Ordering::Relaxed)
}

/// Whether the program is in a call of a function of the other one.
fn is_calling() -> bool {
    // SAFETY: only the thread of the program changes it.
    unsafe { mos_guest_calls != 0 }
}

/// Keeps something until the call is over that the program is in.
fn keep(item: *mut Item, act: impl FnOnce() + 'static) {
    state(|state| state.later.push_back((item, Box::new(act))));
    #[cfg(feature = "desktop")]
    ops::wake();
}

/// Does what was set and wanted since the last time, in the order in which it came. False if the program can't go on now.
pub(crate) fn follow() -> bool {
    if !can_go_on() {
        return false;
    }
    loop {
        // SAFETY: nothing of the program runs.
        unsafe { mos_guests_do() };
        let Some((_, act)) = state(|state| state.later.pop_front()) else {
            return true;
        };
        act();
    }
}

/// The same at the time that it is now.
fn go_on() -> bool {
    if can_go_on() {
        turns::pass_time(now());
    }
    follow()
}

/// The place of the scene of an instance, once there is one.
pub(crate) fn place_of(item: *mut Item) -> Option<usize> {
    state(|state| {
        let mut all = state.shown.iter();
        all.find(|shown| shown.item == item)?.place
    })
}

/// Whether this one wasn't freed.
#[cfg(feature = "desktop")]
pub(crate) fn is_there(item: *mut Item) -> bool {
    state(|state| state.shown.iter().any(|shown| shown.item == item))
}

/// What comes after input and time: more of what was set meanwhile, and what the program wants from the system.
fn after() {
    loop {
        follow();
        let places: Vec<_> =
            state(|state| state.shown.iter().filter_map(|shown| shown.place).collect());
        let asks = places.into_iter().flat_map(|place| {
            let asks = at_work(place, mosaic_scene::Scene::take_asks);
            asks.into_iter().map(move |ask| (place, ask))
        });
        let asks: Vec<_> = asks.collect();
        let wishes = services::wishes();
        if asks.is_empty() && wishes.is_empty() {
            return;
        }
        for (place, ask) in asks {
            match ask {
                Ask::Copy(text) => tell("copy", &text),
                Ask::Open(url) => tell("open", &url),
                Ask::Paste { .. } => {
                    let text = clipboard();
                    turns::input(place, Input::Paste(Str::new(&text)));
                }
                Ask::Cursor(cursor) => {
                    in_place(place, |shown| shown.cursor = c_string(cursor.name()));
                }
                Ask::TextInput(field) => {
                    in_place(place, |shown| shown.typing = field.map(Typing::of));
                }
            }
        }
        wishes.into_iter().for_each(fulfill);
    }
}

/// Uses what is known of the instance with this scene.
fn in_place(place: usize, f: impl FnOnce(&mut Shown)) {
    state(|state| {
        let mut all = state.shown.iter_mut();
        if let Some(shown) = all.find(|shown| shown.place == Some(place)) {
            f(shown);
        }
    });
}

fn clipboard() -> String {
    state(|state| state.clipboard.clone())
}

fn fulfill(wish: Wish) {
    // The program goes on in the next round, and not in the middle of this one.
    let answer = |ticket, answer| ops::arrive(Arrival::Answer(ticket, answer));
    match wish {
        Wish::Title(_, title) => tell("title", &title),
        // It is a part of another program, which has its own windows.
        Wish::Window(_) => {}
        Wish::Close(_) => tell("close", ""),
        Wish::OpenUrl(url) => tell("open", &url),
        Wish::Tap(tap) => tell("tap", tap.name()),
        Wish::Copy { ticket, text } => {
            tell("copy", &text);
            answer(ticket, Answer::Done(true));
        }
        Wish::Paste(ticket) => {
            let text = Some(clipboard()).filter(|text| !text.is_empty());
            answer(ticket, Answer::Text(text));
        }
        // The other program only gives and takes text.
        Wish::PastePicture(ticket) => answer(ticket, Answer::Picture(None)),
        Wish::CopyPicture { ticket, .. } => answer(ticket, Answer::Done(false)),
        // Nobody can choose anything here.
        Wish::Choose { ticket, .. } | Wish::Pick { ticket, .. } => {
            answer(ticket, Answer::Files(Vec::new()));
        }
        Wish::SaveAs { ticket, .. } => answer(ticket, Answer::Done(false)),
        // The window belongs to the other program.
        Wish::FullScreen { ticket, .. } => answer(ticket, Answer::Done(false)),
        Wish::AskToNotify(ticket) => answer(ticket, Answer::Done(true)),
        // The other program only hears of what is to be shown now.
        Wish::Plan(ticket, _) => answer(ticket, Answer::Scheduled(Scheduled::Refused)),
        Wish::Withdraw(_) => {}
        // It can't say either what somebody does with one.
        Wish::Message(message) => {
            tell("notify", &format!("{}\n{}", message.title, message.text));
            if let services::messages::Tells::Shown(ticket) = message.tells {
                answer(ticket, Answer::Done(true));
            }
        }
        Wish::Notify {
            ticket,
            title,
            text,
        } => {
            tell("notify", &format!("{title}\n{text}"));
            answer(ticket, Answer::Done(true));
        }
        Wish::Share {
            ticket,
            text,
            title,
            url,
        } => {
            let parts = [title, text, url];
            let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
            tell("share", &parts.join("\n"));
            answer(ticket, Answer::Shared(Sharing::Shared));
        }
    }
}

/// Tells the other program what the program wants.
fn tell(what: &str, text: &str) {
    if what == "copy" {
        set_clipboard(text);
    }
    if let Some((call, context)) = state(|state| state.asks) {
        let (what, text) = (c_string(what), c_string(text));
        call(context, what.as_ptr(), text.as_ptr());
    }
}

/// The text up to the first zero in it.
fn c_string(text: &str) -> CString {
    let text = text.split('\0').next().unwrap_or("");
    CString::new(text).unwrap_or_default()
}

fn set_clipboard(text: &str) {
    state(|state| text.clone_into(&mut state.clipboard));
}

/// A text from the other program. Nothing for null and for what isn't UTF-8.
///
/// # Safety
/// It ends with a zero, and stays as it is during the call.
unsafe fn text_of<'a>(text: *const c_char) -> Option<&'a str> {
    if text.is_null() {
        return None;
    }
    // SAFETY: the caller promises it.
    unsafe { CStr::from_ptr(text) }.to_str().ok()
}

/// Gives input to an instance, and says whether something had a use for it. While the program calls the other one, that isn't known yet: the input
/// counts as used, and comes when the call is over.
fn input(item: *mut Item, input: impl FnOnce(f64) -> Input + 'static) -> bool {
    act(item, |place, time| turns::input(place, input(time)))
}

/// The same for anything that is done to the scene of an instance at a time.
fn act(item: *mut Item, act: impl FnOnce(usize, f64) -> bool + 'static) -> bool {
    let act = move || {
        let time = with(|rt| rt.time);
        place_of(item).is_some_and(|place| act(place, time))
    };
    if is_running() && is_calling() {
        keep(item, move || _ = act());
        return true;
    }
    if !go_on() {
        return false;
    }
    let used = act();
    after();
    used
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_update() -> f64 {
    if !go_on() {
        return 0.0;
    }
    turns::timers();
    turns::arrivals();
    after();
    if ops::has_arrivals() {
        return 0.0;
    }
    let now = with(|rt| rt.time);
    turns::timer_at().map_or(f64::INFINITY, |at| (at - now).max(0.0))
}

/// The function that wakes the other program. It says that this is possible from every thread.
struct Wake(extern "C" fn(*mut c_void), *mut c_void);

// SAFETY: whoever gives it promises this: see `mosaic/view.h`.
unsafe impl Send for Wake {}

static WAKE: Mutex<Option<Wake>> = Mutex::new(None);

/// Something has arrived, on any thread.
pub(crate) fn wake() {
    // The function can ask for another one, so nothing is held while it runs.
    let wake = {
        let wake = WAKE.lock().unwrap_or_else(PoisonError::into_inner);
        wake.as_ref().map(|wake| (wake.0, wake.1))
    };
    if let Some((call, context)) = wake {
        call(context);
    }
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_on_wake(call: Option<extern "C" fn(*mut c_void)>, context: *mut c_void) {
    *WAKE.lock().unwrap_or_else(PoisonError::into_inner) = call.map(|call| Wake(call, context));
}

/// The function that hears why the process ends, and what it gets.
struct Stop(
    extern "C" fn(*mut c_void, *const c_char, *const c_char),
    *mut c_void,
);

// SAFETY: whoever gives it promises this: see `mosaic/view.h`.
unsafe impl Send for Stop {}

static STOP: Mutex<Option<Stop>> = Mutex::new(None);

/// The program is in the middle of something that it can't finish, so nothing of it runs again.
static HAS_STOPPED: AtomicBool = AtomicBool::new(false);

/// The process ends when this returns.
pub(crate) fn stopped(code: &str, text: &str) {
    HAS_STOPPED.store(true, Ordering::Relaxed);
    let stop = STOP.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(Stop(call, context)) = stop {
        let (code, text) = (c_string(code), c_string(text));
        call(context, code.as_ptr(), text.as_ptr());
    }
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_on_stop(
    call: Option<extern "C" fn(*mut c_void, *const c_char, *const c_char)>,
    context: *mut c_void,
) {
    *STOP.lock().unwrap_or_else(PoisonError::into_inner) = call.map(|call| Stop(call, context));
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_set_time(ms: f64) {
    if ms.is_finite() {
        state(|state| state.clock = Clock::Told(ms));
    }
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_set_appearance(dark: bool, reduced_motion: bool, right_to_left: bool) {
    change_appearance(|appearance| {
        appearance.dark = dark;
        appearance.reduced_motion = reduced_motion;
        appearance.right_to_left = right_to_left;
    });
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_set_can_hover(can_hover: bool) {
    change_appearance(|appearance| appearance.can_hover = can_hover);
}

fn change_appearance(change: impl FnOnce(&mut Appearance)) {
    let new = state(|state| {
        change(&mut state.appearance);
        state.appearance
    });
    if is_running() && is_calling() {
        keep(std::ptr::null_mut(), move || turns::appearance(new));
    } else if go_on() {
        turns::appearance(new);
        after();
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn mosaic_set_language(language: *const c_char) {
    // SAFETY: the caller promises that it is a text.
    let language = unsafe { text_of(language) }.map(str::to_owned);
    state(|state| state.language = language);
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_on_ask(
    call: Option<extern "C" fn(*mut c_void, *const c_char, *const c_char)>,
    context: *mut c_void,
) {
    state(|state| state.asks = call.map(|call| (call, context)));
}

#[unsafe(no_mangle)]
unsafe extern "C" fn mosaic_set_clipboard(text: *const c_char) {
    // SAFETY: the caller promises that it is a text.
    set_clipboard(unsafe { text_of(text) }.unwrap_or(""));
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_end() {
    if !can_go_on() {
        return;
    }
    turns::end();
    // SAFETY: nothing of the program is left.
    unsafe { mos_guests_end() };
    state(|state| {
        for shown in &mut state.shown {
            shown.place = None;
            shown.forget();
        }
        state.clock = Clock::New;
    });
    runtime::end();
    ops::finish_line();
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_resize(item: *mut Item, width: f32, height: f32, scale: f32) {
    let is_size = |x: f32| (0.0..=16_384.0).contains(&x);
    if !is_size(width) || !is_size(height) || !(0.1..=16.0).contains(&scale) {
        return;
    }
    let size = Size::new(width, height);
    shown(item, |shown, _| (shown.size, shown.scale) = (size, scale));
    input(item, move |_| resize(size, scale));
}

fn modifiers(bits: c_int) -> Modifiers {
    Modifiers {
        shift: bits & 1 != 0,
        control: bits & 2 != 0,
        alt: bits & 4 != 0,
        meta: bits & 8 != 0,
    }
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_pointer(
    item: *mut Item,
    action: c_int,
    x: f32,
    y: f32,
    kind: c_int,
    id: c_int,
    button: c_int,
    held: c_int,
) -> bool {
    let action = match action {
        0 => PointerAction::Move,
        1 => PointerAction::Down,
        2 => PointerAction::Up,
        3 => PointerAction::Leave,
        4 => PointerAction::Cancel,
        _ => return false,
    };
    input(item, move |time| Input::Pointer {
        time,
        action,
        position: Point::new(x, y),
        kind: match kind {
            1 => PointerKind::Touch,
            2 => PointerKind::Pen,
            _ => PointerKind::Mouse,
        },
        id,
        button: match button {
            1 => Button::Secondary,
            2 => Button::Middle,
            _ => Button::Primary,
        },
        pressure: 1.0,
        modifiers: modifiers(held),
    })
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_scroll(
    item: *mut Item,
    x: f32,
    y: f32,
    right: f32,
    down: f32,
    held: c_int,
) -> bool {
    input(item, move |time| Input::Wheel {
        time,
        position: Point::new(x, y),
        delta: Point::new(right, down),
        precise: true,
        modifiers: modifiers(held),
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn mosaic_key(item: *mut Item, key: *const c_char) -> bool {
    // SAFETY: the caller promises that it is a text.
    let key = unsafe { text_of(key) }.and_then(|name| {
        let key = crate::front::key_called(name);
        key.inspect_err(|why| crate::stop::warn("platform.key", why))
            .ok()
    });
    key.is_some_and(|key| {
        let up = key.clone();
        let is_used = act(item, move |place, time| {
            // Behind the last view the other program goes on. A window of its own goes round.
            let leave = |leaves| at_work(place, |scene| scene.set_tab_leaves(leaves));
            leave(true);
            let is_used = turns::input(place, Input::Key { time, key });
            // The key may have closed it.
            if place_of(item) == Some(place) {
                leave(false);
            }
            is_used
        });
        input(item, move |time| Input::KeyUp { time, key: up });
        is_used
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn mosaic_type(item: *mut Item, text: *const c_char) -> bool {
    // SAFETY: the caller promises that it is a text.
    let text = unsafe { text_of(text) };
    text.map(Str::new)
        .is_some_and(|text| input(item, move |_| Input::Text(text)))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn mosaic_compose(
    item: *mut Item,
    text: *const c_char,
    from: u32,
    to: u32,
) -> bool {
    // SAFETY: the caller promises that it is a text or null.
    let text = Str::new(unsafe { text_of(text) }.unwrap_or(""));
    input(item, move |_| Input::Compose {
        text,
        over: None,
        selection: Some((from, to)),
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn mosaic_replace(
    item: *mut Item,
    from: u32,
    to: u32,
    text: *const c_char,
) -> bool {
    // SAFETY: the caller promises that it is a text.
    let text = unsafe { text_of(text) };
    text.is_some_and(|text| {
        let text = Str::new(text);
        input(item, move |_| Input::Replace { from, to, text })
    })
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_select(item: *mut Item, from: u32, to: u32) -> bool {
    input(item, move |_| Input::Select(from, to))
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_cursor(item: *mut Item) -> *const c_char {
    shown(item, |shown, _| shown.cursor.as_ptr())
}

/// # Safety
/// There is room for a field, or it is null.
#[unsafe(no_mangle)]
unsafe extern "C" fn mosaic_text_field(item: *mut Item, field: *mut Field) -> bool {
    shown(item, |shown, _| {
        let Some(typing) = &shown.typing else {
            return false;
        };
        // SAFETY: the caller promises it.
        if let Some(to) = unsafe { field.as_mut() } {
            let (at, size) = typing.state.caret;
            *to = Field {
                x: at.x,
                y: at.y,
                width: size.width,
                height: size.height,
                kind: typing.kind.as_ptr(),
                text: typing.text.as_ptr(),
                from: typing.state.selection.0,
                to: typing.state.selection.1,
                multiline: typing.state.multiline,
                enter_submits: typing.state.enter_submits,
            };
        }
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_focus(item: *mut Item, has_focus: bool) {
    input(item, move |_| Input::WindowFocus(has_focus));
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_blur(item: *mut Item) {
    input(item, |_| Input::LeaveFocus);
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_visible(item: *mut Item, is_visible: bool) {
    input(item, move |_| Input::WindowShown(is_visible));
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_frame(item: *mut Item) -> bool {
    if !go_on() {
        return false;
    }
    turns::arrivals();
    let Some(place) = place_of(item) else {
        return false;
    };
    let now = with(|rt| rt.time);
    let frame = turns::frame(place, now);
    let is_other = shown(item, |shown, _| {
        shown.next = frame.next;
        shown.turns.have_passed();
        let mut is_other = false;
        at_work(place, |scene| {
            let pixels = |x: f32| (x * scene.scale()).round().max(1.0) as u32;
            let size = scene.window_size();
            let size = (pixels(size.width), pixels(size.height));
            shown
                .surface
                .paint(scene, &frame, size, |_| is_other = true);
        });
        is_other
    });
    after();
    is_other
}

#[unsafe(no_mangle)]
extern "C" fn mosaic_next_frame(item: *mut Item) -> f64 {
    if !go_on() {
        return 0.0;
    }
    if place_of(item).is_none() {
        return f64::INFINITY;
    }
    let now = with(|rt| rt.time);
    let is_waiting = turns::waits_for_frame();
    shown(item, |shown, _| {
        if shown.turns.are_passed() || is_waiting {
            return 0.0;
        }
        shown
            .next
            .map_or(f64::INFINITY, |next| (next - now).max(0.0))
    })
}

/// # Safety
/// There is room for both numbers, or they are null.
#[unsafe(no_mangle)]
unsafe extern "C" fn mosaic_pixels(
    item: *mut Item,
    width: *mut u32,
    height: *mut u32,
) -> *const u8 {
    let (at, size) = state(|state| {
        let shown = state.shown.iter().find(|shown| shown.item == item);
        let pixmap = shown.map(|shown| &shown.surface.pixmap);
        let pixmap = pixmap.filter(|pixmap| !pixmap.pixels().is_empty());
        pixmap.map_or((std::ptr::null(), (0, 0)), |pixmap| {
            (
                pixmap.pixels().as_ptr().cast(),
                (pixmap.width(), pixmap.height()),
            )
        })
    });
    for (to, value) in [(width, size.0), (height, size.1)] {
        // SAFETY: the caller promises it.
        if let Some(to) = unsafe { to.as_mut() } {
            *to = value;
        }
    }
    at
}

/// # Safety
/// There is room for both numbers, or they are null.
#[unsafe(no_mangle)]
unsafe extern "C" fn mosaic_natural(item: *mut Item, width: *mut f32, height: *mut f32) {
    let place = if can_go_on() { place_of(item) } else { None };
    let size = place.map_or(Size::new(0.0, 0.0), |place| {
        at_work(place, |scene| {
            let of_root = scene.natural_size(scene.root());
            of_root.map_or(Size::new(0.0, 0.0), |(size, _)| size)
        })
    });
    for (to, value) in [(width, size.width), (height, size.height)] {
        // SAFETY: the caller promises it.
        if let Some(to) = unsafe { to.as_mut() } {
            *to = value;
        }
    }
}

// Accessibility -----------------------------------------------------------------------------------------------------------

/// # Safety
/// There is room for a tree, or it is null.
#[unsafe(no_mangle)]
unsafe extern "C" fn mosaic_access(item: *mut Item, tree: *mut access::Told) -> bool {
    let place = if can_go_on() { place_of(item) } else { None };
    // SAFETY: the caller promises it.
    let tree = unsafe { tree.as_mut() };
    if tree.is_none() {
        if let Some(place) = place {
            at_work(place, mosaic_scene::Scene::end_access);
        }
        shown(item, |shown, _| shown.tree = Tree::default());
        return false;
    }
    let new = place.and_then(|place| at_work(place, Tree::update));
    let is_new = new.is_some();
    shown(item, |shown, _| {
        match new {
            Some(new) => shown.tree = new,
            None => shown.tree.was_told(),
        }
        if let Some(to) = tree {
            *to = shown.tree.told();
        }
    });
    is_new
}

#[unsafe(no_mangle)]
unsafe extern "C" fn mosaic_assist(
    item: *mut Item,
    node: u64,
    action: c_int,
    text: *const c_char,
) -> bool {
    // SAFETY: the caller promises that it is a text or null.
    let text = unsafe { text_of(text) };
    access::action(action, text)
        .is_some_and(|action| input(item, move |_| Input::Assist { node, action }))
}

// Windows -----------------------------------------------------------------------------------------------------------------

/// # Safety
/// The title is a text or null.
#[cfg(feature = "desktop")]
#[unsafe(no_mangle)]
unsafe extern "C" fn mosaic_open_window(
    item: *mut Item,
    title: *const c_char,
    width: f32,
    height: f32,
) {
    // SAFETY: the caller promises it.
    let title = unsafe { text_of(title) }.unwrap_or("").to_owned();
    shown(item, |_, _| ());
    let open = Some((title, Size::new(width, height)));
    state(|state| state.windows.push(Window { item, open }));
    crate::ops::wake();
}

#[cfg(feature = "desktop")]
#[unsafe(no_mangle)]
extern "C" fn mosaic_close_window(item: *mut Item) {
    state(|state| state.windows.push(Window { item, open: None }));
    crate::ops::wake();
}

/// The windows that were asked for since the last time.
#[cfg(feature = "desktop")]
pub(crate) fn windows() -> Vec<Window> {
    state(|state| std::mem::take(&mut state.windows))
}

/// The window of an instance has this size.
#[cfg(feature = "desktop")]
pub(crate) fn sized(item: *mut Item, size: Size, scale: f32) {
    shown(item, |shown, _| (shown.size, shown.scale) = (size, scale));
}

/// What the system says about all programs.
#[cfg(feature = "desktop")]
pub(crate) fn set_appearance(new: Appearance) {
    state(|state| state.appearance = new);
}

#[cfg(feature = "desktop")]
#[unsafe(no_mangle)]
extern "C" fn mosaic_run() -> c_int {
    if !can_go_on() {
        return 1;
    }
    let code = crate::front::run_library();
    ops::finish_line();
    code
}
