//! What every front does with the program: opening windows, input, frames, time and results that arrive, always in the same order.

use mosaic_abi::Address;
#[cfg(any(
    feature = "desktop",
    feature = "headless",
    feature = "terminal",
    feature = "embed",
    target_family = "wasm"
))]
use mosaic_scene::System;
#[cfg(any(feature = "desktop", target_family = "wasm"))]
use mosaic_scene::{DropItem, Str};
use mosaic_scene::{Frame, Input, Scene, Size};

use crate::abi::{self, Surroundings};
#[cfg(feature = "command-line")]
use crate::core::mos_mounted;
#[cfg(any(
    feature = "desktop",
    feature = "headless",
    feature = "terminal",
    feature = "command-line",
    target_family = "wasm"
))]
use crate::core::mos_window_open;
use crate::core::{
    give_new, mos_end, mos_settle, mos_surroundings_set, mos_wake, mos_wake_at, take, turn,
};
use crate::host::Program;
use crate::ops::{self, Answer, Arrival, FrameWait};
use crate::runtime::{Window, at_work, with};
use crate::services::clock;

/// Layouts of one frame that may make the program do something. A program that needs more never comes to an end.
const ROUNDS: u32 = 100;

/// The clock of the platform has come this far. It never goes back.
pub(crate) fn pass_time(now: f64) {
    with(|rt| {
        if now > rt.time {
            rt.time = now;
        }
        rt.epoch = None;
    });
}

/// The keys and habits of the system. A program without a display has the same ones everywhere.
#[cfg(any(
    feature = "desktop",
    feature = "headless",
    feature = "terminal",
    feature = "embed",
    target_family = "wasm"
))]
pub(crate) fn system() -> System {
    if with(|rt| rt.fake.is_some()) {
        System::Other
    } else if cfg!(target_vendor = "apple") {
        System::Apple
    } else if cfg!(windows) {
        System::Windows
    } else {
        System::Other
    }
}

/// Whether windows run from right to left. That is a matter of the language that the program shows, and not of that of the system.
#[cfg_attr(
    not(any(feature = "desktop", feature = "headless", feature = "terminal")),
    allow(dead_code)
)]
pub(crate) fn is_rtl() -> bool {
    let ask = with(|rt| rt.app.right_to_left);
    // SAFETY: the program has started, and nothing of it runs.
    ask.is_some_and(|ask| unsafe { ask() })
}

/// What the user wants from all programs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Appearance {
    pub dark: bool,
    pub reduced_motion: bool,
    pub right_to_left: bool,
    pub can_hover: bool,
    /// The size of text that the user wants, a step of [`mosaic_abi::TEXT_SIZES`]. A program with `text_scale = 1` doesn't follow it.
    pub text_size: u8,
    /// The user wants more contrast.
    pub high_contrast: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            dark: false,
            reduced_motion: false,
            right_to_left: false,
            can_hover: true,
            text_size: 0,
            high_contrast: false,
        }
    }
}

/// Opens the first window of the app, whose content has this size.
#[cfg(any(feature = "headless", feature = "terminal", target_family = "wasm"))]
pub(crate) fn open(scene: Scene, size: Input, appearance: Appearance) {
    open_all([(0, scene, size)], appearance);
}

/// Opens windows of the app in one turn, each with its number there and the size of its content. Gives their places in the list of windows.
#[cfg(any(
    feature = "desktop",
    feature = "headless",
    feature = "terminal",
    target_family = "wasm"
))]
pub(crate) fn open_all(
    windows: impl IntoIterator<Item = (u16, Scene, Input)>,
    appearance: Appearance,
) -> Vec<usize> {
    let one = |(number, scene, size)| open_one(number, scene, size, appearance);
    let places = windows.into_iter().map(one).collect();
    settle();
    places
}

#[cfg(any(
    feature = "desktop",
    feature = "headless",
    feature = "terminal",
    target_family = "wasm"
))]
fn open_one(number: u16, mut scene: Scene, size: Input, appearance: Appearance) -> usize {
    let Input::Resize { size: content, .. } = size else {
        unreachable!("a window opens with a size")
    };
    scene.set_system(system());
    let around = with(|rt| {
        let theme = rt.theme_for(
            appearance.dark,
            appearance.text_size,
            appearance.high_contrast,
        );
        Surroundings {
            window_width: content.width.into(),
            window_height: content.height.into(),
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
    make_window(scene, size, around, |root, around| {
        // SAFETY: the program has this window, and nothing of it runs.
        unsafe { mos_window_open(number.into(), root, around) }
    })
}

/// Begins a program that shows nothing: its window has neither a scene nor a root node, so nothing can be put into it.
#[cfg(feature = "command-line")]
pub(crate) fn open_unseen() {
    let around = with(|rt| {
        let theme = rt.theme_for(false, 0, false);
        Surroundings {
            window_width: 0.0,
            window_height: 0.0,
            dark: rt.sheet.is_dark(theme),
            reduced_motion: true,
            right_to_left: false,
            theme,
            can_hover: false,
            fonts: 0,
            storage_problem: rt.storage_problem as u8,
            // As in the interpreter, where a program without a window doesn't wait for somebody to look.
            visible: true,
            active: true,
            typing: false,
            full_screen: false,
        }
    });
    // SAFETY: the program has this window, and nothing of it runs.
    unsafe { mos_window_open(0, 0, &raw const around) };
    settle();
    // There is no layout after which it is there.
    // SAFETY: nothing of the program runs.
    if unsafe { mos_mounted() } {
        crate::host::turn_is_over();
    }
}

/// Opens a window whose content the program makes with a function: for a root node, and with what is around it. Gives its place in the list.
#[cfg(any(feature = "test", feature = "embed"))]
pub(crate) fn open_with(
    scene: Scene,
    size: Input,
    around: Surroundings,
    make: impl FnOnce(u32, *const Surroundings) -> *mut abi::Frame,
) -> usize {
    let window = make_window(scene, size, around, make);
    settle();
    window
}

fn make_window(
    scene: Scene,
    size: Input,
    around: Surroundings,
    make: impl FnOnce(u32, *const Surroundings) -> *mut abi::Frame,
) -> usize {
    let window = with(|rt| {
        let root = scene.root();
        let new = Window::new(scene, around);
        let place = match rt.windows.iter().position(Window::is_free) {
            Some(place) => {
                rt.windows[place] = new;
                place
            }
            None => {
                rt.windows.push(new);
                rt.windows.len() - 1
            }
        };
        rt.windows[place].root = rt.nodes.add(place as u16, root, 0);
        rt.show_around(place);
        place
    });
    at_work(window, |scene| scene.input(size, &mut Program { window }));
    let (root, around) = with(|rt| (rt.windows[window].root, rt.windows[window].around));
    let frame = make(root, &raw const around);
    with(|rt| rt.windows[window].frame = frame);
    window
}

/// Closes a window while others stay open, which is a turn.
#[cfg(any(
    feature = "desktop",
    feature = "test",
    feature = "embed",
    all(feature = "command-line", feature = "terminal")
))]
pub(crate) fn close(window: usize) {
    let frame = with(|rt| std::mem::replace(&mut rt.windows[window].frame, std::ptr::null_mut()));
    if !frame.is_null() {
        // SAFETY: the window was open, and nothing of the program runs.
        unsafe { crate::core::mos_window_closed(frame) };
        crate::host::turn_is_over();
    }
}

/// Ends a turn, and does what it has left for the library.
pub(crate) fn settle() {
    // SAFETY: the function of the program that began the turn has returned.
    unsafe { mos_settle() };
    crate::host::turn_is_over();
}

impl crate::runtime::Runtime {
    /// Tells the scene of a window what is around it.
    pub(crate) fn show_around(&mut self, window: usize) {
        let window = &mut self.windows[window];
        let around = window.around;
        if let Some((scene, known)) = window.both() {
            scene.set_reduced_motion(around.reduced_motion);
            scene.set_can_hover(around.can_hover);
            scene.set_rtl(around.right_to_left);
            self.sheet.use_theme(around.theme, known, scene);
        }
    }
}

/// Tells the program that something around a window is different, which is a turn.
fn tell_around(frame: *mut abi::Frame, around: &Surroundings) {
    // SAFETY: the window is open, and nothing of the program runs.
    unsafe { mos_surroundings_set(frame, around) };
    settle();
}

/// The user wants something else from all programs. Each window has a turn.
pub(crate) fn appearance(new: Appearance) {
    for window in 0..with(|rt| rt.windows.len()) {
        let (theme, dark) = with(|rt| {
            let theme = rt.theme_for(new.dark, new.text_size, new.high_contrast);
            (theme, rt.sheet.is_dark(theme))
        });
        let changed = with(|rt| {
            let this = &mut rt.windows[window];
            let before = this.around;
            this.around = Surroundings {
                dark,
                reduced_motion: new.reduced_motion,
                right_to_left: new.right_to_left,
                theme,
                can_hover: new.can_hover,
                ..before
            };
            if this.around == before || !this.is_open() {
                return None;
            }
            let told = (this.frame, this.around);
            rt.show_around(window);
            rt.themes_changed();
            Some(told)
        });
        if let Some((frame, around)) = changed {
            tell_around(frame, &around);
        }
    }
}

/// Tells the program if texts have other sizes in a window than before, because it has other fonts. That is a turn.
fn notice_fonts(window: usize) {
    let changed = with(|rt| {
        let this = &mut rt.windows[window];
        if !this.is_open() || !this.has_other_fonts() {
            return None;
        }
        this.around.fonts = this.around.fonts.wrapping_add(1);
        Some((this.frame, this.around))
    });
    if let Some((frame, around)) = changed {
        tell_around(frame, &around);
    }
}

/// Tells the program whether values can be stored. Each window has a turn.
pub(crate) fn storage_problem() {
    for window in 0..with(|rt| rt.windows.len()) {
        let changed = with(|rt| {
            let now = rt.storage_problem as u8;
            let this = &mut rt.windows[window];
            let before = std::mem::replace(&mut this.around.storage_problem, now);
            (this.is_open() && before != now).then_some((this.frame, this.around))
        });
        if let Some((frame, around)) = changed {
            tell_around(frame, &around);
        }
    }
}

/// Somebody wants to close a window. True if that may be done. If not, something in it waits with `window.closing()`, and has heard of it now, in
/// a turn for each. With the first window all others close too, so those count as well.
///
/// `by_program` is for `window.close()`: the program doesn't ask itself about the window that it closes.
#[cfg(any(feature = "desktop", feature = "terminal", feature = "headless"))]
pub(crate) fn may_close(window: usize, by_program: bool) -> bool {
    let is_last = window == 0
        || with(|rt| {
            let mut windows = rt.windows.iter().enumerate();
            windows.all(|(at, other)| at == window || !other.is_open())
        });
    tell_closing(|of| (is_last || of == window) && !(by_program && of == window))
}

/// Lets go on what waits with `window.closing()` in some of the windows. True if nothing did.
#[cfg(any(
    feature = "desktop",
    feature = "terminal",
    feature = "headless",
    feature = "test"
))]
pub(crate) fn tell_closing(is_meant: impl Fn(usize) -> bool) -> bool {
    let told = with(|rt| rt.ops.take_closing(is_meant));
    let is_free = told.is_empty();
    for ticket in told {
        ops::finish(ticket, ops::Answer::Changed);
    }
    is_free
}

/// Changes whether a window can be seen, has the keyboard or fills the screen, and tells the program, which is a turn. Nothing has the keyboard that can't be seen.
fn sight(window: usize, change: impl FnOnce(&mut Window)) {
    let changed = with(|rt| {
        let this = &mut rt.windows[window];
        let before = this.around;
        change(this);
        this.around.active = this.around.visible && this.has_keyboard;
        (this.is_open() && this.around != before).then_some((this.frame, this.around))
    });
    if let Some((frame, around)) = changed {
        tell_around(frame, &around);
    }
}

/// A field in a window has got the focus, or has lost it, which is a turn. The scene is lent to the program.
pub(crate) fn typing(window: usize, is_typing: bool) {
    let changed = with(|rt| {
        let this = &mut rt.windows[window];
        this.around.typing = is_typing;
        this.is_open().then_some((this.frame, this.around))
    });
    if let Some((frame, around)) = changed {
        tell_around(frame, &around);
    }
}

/// A window has got the keyboard, so no other one has it: those that opened behind it never hear that they have lost it.
#[cfg(feature = "desktop")]
pub(crate) fn others_lose_keyboard(window: usize) {
    for other in 0..with(|rt| rt.windows.len()) {
        if other != window {
            sight(other, |this| this.has_keyboard = false);
        }
    }
}

/// The program goes to the background with all of its windows, or comes back.
#[cfg(feature = "desktop")]
pub(crate) fn all_shown(on: bool) {
    for window in 0..with(|rt| rt.windows.len()) {
        input(window, Input::WindowShown(on));
    }
}

/// Something happened to a window. False if nothing in it had a use for it.
pub(crate) fn input(window: usize, input: Input) -> bool {
    if !is_open(window) {
        return false;
    }
    if let Input::Resize { size, .. } = &input {
        let size: Size = *size;
        let changed = with(|rt| {
            let this = &mut rt.windows[window];
            let before = this.around;
            this.around.window_width = size.width.into();
            this.around.window_height = size.height.into();
            (this.around != before).then_some((this.frame, this.around))
        });
        if let Some((frame, around)) = changed {
            tell_around(frame, &around);
        }
    }
    match input {
        Input::WindowFocus(on) => sight(window, |this| this.has_keyboard = on),
        Input::WindowShown(on) => sight(window, |this| this.around.visible = on),
        Input::WindowFull(on) => sight(window, |this| this.around.full_screen = on),
        _ => {}
    }
    act(window, |scene, program| scene.input(input, program))
}

/// A key that nothing in a window has used, for the menus of the first one: see [`Scene::leaves_to_menus`].
#[cfg(feature = "desktop")]
pub(crate) fn key_for_menus(window: usize, key: &mosaic_scene::Key) -> bool {
    window != 0
        && is_open(window)
        && is_open(0)
        && at_work(window, |scene| scene.leaves_to_menus(key))
        && act(0, |scene, program| scene.key_for_menus(key, program))
}

/// Does something with a scene, which can call the program, and then follows the links that this has pressed.
pub(crate) fn act<R>(window: usize, f: impl FnOnce(&mut Scene, &mut Program) -> R) -> R {
    let (result, places) = at_work(window, |scene| {
        let result = f(scene, &mut Program { window });
        (result, scene.take_places())
    });
    for place in places {
        open_place(window, &place);
    }
    with(|rt| rt.tidy());
    result
}

/// Shows a place in the program, such as `/notes/7`: somebody has followed a link to it in this window. False if the address isn't one of a
/// place, or the program has no routes.
fn open_place(window: usize, address: &str) -> bool {
    match Address::read(address) {
        Some(Address::Inside(path)) => tell_place(window, path, |app| app.push),
        _ => false,
    }
}

/// The same for somebody outside of the program, who can also give an address with one of its schemes, as in `notes:/notes/7`.
#[cfg(any(feature = "desktop", feature = "headless", feature = "terminal"))]
pub(crate) fn arrive(window: usize, address: &str) -> bool {
    match Address::read(address) {
        Some(Address::Inside(path)) => arrive_at(window, path),
        _ => arrive_by_scheme(window, address),
    }
}

/// The system opens an address of the program, in this window. False if it has another scheme, or the program has no routes and doesn't wait for one.
#[cfg(any(
    feature = "desktop",
    feature = "terminal",
    feature = "headless",
    feature = "test"
))]
pub(crate) fn arrive_by_scheme(window: usize, address: &str) -> bool {
    let place = with(|rt| rt.app.place_of(address));
    place.is_some_and(|place| arrive_at(window, &format!("/{place}")))
}

#[cfg(any(
    feature = "desktop",
    feature = "terminal",
    feature = "headless",
    feature = "test",
    target_family = "wasm"
))]
fn arrive_at(window: usize, path: &str) -> bool {
    tell_place(window, path, |app| app.arrive.or(app.push))
}

/// Somebody has clicked a message that leads to this place. Anything else than a place in the program shows nothing.
#[cfg(any(feature = "desktop", target_family = "wasm"))]
pub(crate) fn lead(place: &str) {
    lead_in(0, place);
}

#[cfg(any(feature = "desktop", feature = "test", target_family = "wasm"))]
pub(crate) fn lead_in(window: usize, place: &str) {
    if let Some(Address::Inside(path)) = Address::read(place)
        && path.starts_with('/')
    {
        arrive_at(window, path);
    }
}

fn tell_place(
    window: usize,
    path: &str,
    how: impl FnOnce(&abi::App) -> Option<unsafe extern "C" fn(*mut abi::Frame, abi::TextRef)>,
) -> bool {
    let (tell, frame) = with(|rt| (how(rt.app), frame_of(rt.windows.get(window))));
    let Some(tell) = tell else {
        return false;
    };
    let path = give_new(path);
    // SAFETY: nothing of the program runs. The text is only lent to it, so it is freed here.
    unsafe {
        tell(frame, path);
        drop(take(path));
    }
    settle();
    true
}

/// A person goes back in this window with the button or the gesture of a phone. False if there is nowhere to go, or the program has no places. With
/// `only_asks`, it stays where it is.
#[cfg(any(feature = "desktop", feature = "headless"))]
pub(crate) fn step_back(window: usize, only_asks: bool) -> bool {
    let (step, frame) = with(|rt| (rt.app.step_back, frame_of(rt.windows.get(window))));
    let Some(step) = step else {
        return false;
    };
    // SAFETY: nothing of the program runs.
    let is_somewhere = unsafe { step(frame, only_asks) };
    if !only_asks {
        settle();
    }
    is_somewhere
}

fn frame_of(window: Option<&Window>) -> *mut abi::Frame {
    window.map_or(std::ptr::null_mut(), |window| window.frame)
}

/// The system opens these files with the program. False if the program never asks for files.
///
/// # Safety
/// `paths` is a list of strings of the program, and is only lent.
#[cfg(any(
    feature = "desktop",
    feature = "terminal",
    feature = "headless",
    feature = "test"
))]
pub(crate) unsafe fn arrive_files(window: usize, paths: *mut abi::List<abi::TextRef>) -> bool {
    let (tell, frame) = with(|rt| (rt.app.arrive_files, frame_of(rt.windows.get(window))));
    let Some(tell) = tell else {
        return false;
    };
    // SAFETY: nothing of the program runs, and the caller promises the rest.
    unsafe { tell(frame, paths) };
    settle();
    true
}

/// Which clocks this place has: how far they are from UTC in the winter and in the summer. And the day that they show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Zone {
    /// Two moments that are half a year apart.
    moments: [f64; 2],
    offsets: [f64; 2],
    /// The number of the day.
    day: i64,
    /// When the next one begins.
    midnight: f64,
    /// When to look again.
    next: f64,
}

/// Tells the program when this place has other clocks, as after a journey, or another day. While anything happens, it looks once in a second, and
/// it is woken at midnight.
fn follow_clocks(now: f64) {
    const HALF_A_YEAR: f64 = 182.0 * 86_400_000.0;
    let travelled = with(|rt| {
        let travelled = rt.app.travelled?;
        if rt.zone.is_some_and(|zone| now < zone.next) {
            return None;
        }
        let before = rt.zone;
        let moments = before.map_or_else(
            || {
                let now = clock::since_1970();
                [now, now + HALF_A_YEAR]
            },
            |zone| zone.moments,
        );
        let offsets = rt.offsets(moments);
        let day = rt.day();
        let midnight = now + day.left;
        rt.zone = Some(Zone {
            moments,
            offsets,
            day: day.number,
            midnight,
            next: midnight.min(now + 1000.0),
        });
        let before = before?;
        (before.offsets != offsets || before.day != day.number).then_some(travelled)
    });
    if let Some(travelled) = travelled {
        // SAFETY: nothing of the program runs.
        unsafe { travelled() };
        settle();
    }
}

/// Makes the next picture of a window.
pub(crate) fn frame(window: usize, now: f64) -> Frame {
    pass_time(now);
    frames();
    timers();
    layout(window, with(|rt| rt.time))
}

/// Goes on with what has waited for the next picture.
pub(crate) fn frames() {
    // What these start waits for the next frame, and that of another window at the same time isn't the next one.
    let waiting: Vec<FrameWait> = with(|rt| {
        let now = rt.time;
        rt.last_frame = now;
        let (due, rest) =
            (std::mem::take(&mut rt.ops.frames).into_iter()).partition(|wait| wait.last < now);
        rt.ops.frames = rest;
        due
    });
    let now = with(|rt| rt.time);
    for wait in waiting {
        ops::finish(wait.ticket, Answer::Frame(now - wait.since));
    }
}

/// Lays a window out for its next picture, and tells the program about new sizes until nothing changes any more.
pub(crate) fn layout(window: usize, now: f64) -> Frame {
    notice_fonts(window);
    with(|rt| {
        rt.rounds = 0;
        rt.goes_on = false;
        rt.told.clear();
        rt.tidy();
    });
    let frame = at_work(window, |scene| scene.frame(now, &mut Program { window }));
    let is_endless = with(|rt| {
        // What nodes showed before this frame may be free now.
        rt.forget_pictures();
        let goes_on = rt.goes_on || frame.next.is_some_and(|next| next <= now);
        rt.rounds >= ROUNDS && goes_on
    });
    if is_endless {
        crate::stop::stop(
            "turn.endless",
            "what the program does after a layout leads to another layout, without an end",
        );
    }
    frame
}

/// Runs what waits for a time that has come, each in a turn.
pub(crate) fn timers() {
    let now = with(|rt| rt.time);
    follow_clocks(now);
    // SAFETY: nothing of the program runs.
    if unsafe { mos_wake_at() } <= now {
        unsafe { mos_wake(now) };
        crate::host::turn_is_over();
    }
}

/// Gives the program what has arrived from other threads, each in a turn.
pub(crate) fn arrivals() {
    for arrival in ops::arrivals() {
        match arrival {
            Arrival::Answer(ticket, answer) => ops::finish(ticket, answer),
            Arrival::Called(ticket, block) => crate::foreign::finish(ticket, block),
            Arrival::Picture(number, made) => crate::images::came(number, made),
            #[cfg(any(feature = "picture", feature = "camera"))]
            Arrival::Frame(line, film) => crate::images::next_frame(line, film),
            Arrival::StorageProblem => storage_problem(),
            #[cfg(any(feature = "desktop", target_family = "wasm"))]
            Arrival::Drop(window, position, files, text) => {
                let mut items: Vec<_> = files.iter().map(ops::dropped_file).collect();
                let text = text.map(|text| DropItem::Text(Str::new(&text)));
                items.extend(text);
                input(window, Input::Drop { position, items });
            }
            #[cfg(feature = "desktop")]
            Arrival::Paste(window, files) => {
                let items = files.iter().map(ops::dropped_file).collect();
                input(window, Input::PasteItems(items));
            }
        }
    }
}

/// Whether the program waits for the next picture.
pub(crate) fn waits_for_frame() -> bool {
    with(|rt| !rt.ops.frames.is_empty())
}

/// When the first timer of the program is due: `None` for never.
pub(crate) fn timer_at() -> Option<f64> {
    // SAFETY: only looks.
    let timer = unsafe { mos_wake_at() };
    let midnight = with(|rt| rt.zone).map_or(f64::INFINITY, |zone| zone.midnight);
    let next = timer.min(midnight);
    next.is_finite().then_some(next)
}

/// When something has to happen without input: `None` for never.
pub(crate) fn wake_at() -> Option<f64> {
    if waits_for_frame() || ops::has_arrivals() {
        return Some(with(|rt| rt.time));
    }
    timer_at()
}

/// Whether a window is still there.
pub(crate) fn is_open(window: usize) -> bool {
    with(|rt| rt.windows.get(window).is_some_and(Window::is_open))
}

/// The end of the program: all windows, from the last to the first, and then the services.
pub(crate) fn end() {
    // SAFETY: nothing of the program runs, and it isn't called any more.
    unsafe { mos_end() };
    with(|rt| {
        for window in &mut rt.windows {
            window.frame = std::ptr::null_mut();
        }
    });
}

/// The windows of the app.
#[cfg(any(
    feature = "desktop",
    feature = "headless",
    feature = "terminal",
    target_family = "wasm"
))]
pub(crate) fn app_windows(app: &'static abi::App) -> &'static [abi::Window] {
    // SAFETY: the program has as many as it says.
    unsafe { abi::slice(app.windows, usize::from(app.window_count)) }
}

/// Tells whether turns happened since the last time.
pub(crate) struct Turns(u32);

impl Turns {
    pub fn new() -> Self {
        Self(turn())
    }

    /// The same, without forgetting them.
    #[cfg(feature = "embed")]
    pub fn are_passed(&self) -> bool {
        turn() != self.0
    }

    pub fn have_passed(&mut self) -> bool {
        let now = turn();
        std::mem::replace(&mut self.0, now) != now
    }
}
