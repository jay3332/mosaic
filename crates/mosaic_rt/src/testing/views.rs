//! What a test does with the windows that it renders: `TestView` and `Found`.

use std::ffi::c_void;
use std::path::Path;

use mosaic_abi::{Interaction, NodeKind, Role, Tristate};
use mosaic_paint::{Pixmap, Renderer};
use mosaic_scene::{
    DropItem, FileEntry, Host, Input, Modifiers, NamedKey, NodeId, Point, Scene, Size, Str, System,
};

use super::hands::{self, Act, Hands, Window};
use super::text::{spoken, text};
use super::tree::{self, describe};
use super::{
    At, Code, Look, Shown, Trap, busy, do_what_is_left, follow_test, leave_test, state, time,
};
use crate::abi::{self, Frame, List, Opt, Surroundings, TextRef, c_text};
use crate::core::{borrow, give_list, give_new};
use crate::host::Program;
use crate::runtime::{at_work, with};
use crate::turns;

/// `mos_view`
#[repr(C)]
pub(crate) struct View {
    kind: *const c_void,
    of: *mut c_void,
}

/// `mos_bounds`
#[repr(C)]
pub(crate) struct Bounds {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Bounds {
    fn new(corner: Point, size: Size) -> Self {
        Self {
            x: corner.x.into(),
            y: corner.y.into(),
            width: size.width.into(),
            height: size.height.into(),
        }
    }
}

/// `mos_painted`
#[repr(C)]
pub(crate) struct Painted {
    bounds: Bounds,
    opacity: f64,
    scale: f64,
    rotate: f64,
}

/// How long something may move before [`mos_test_settle`] gives up, in ms.
const SETTLES: f64 = 10_000.0;

unsafe extern "C" {
    fn mos_test_make(
        view: View,
        level: *const c_void,
        root: u32,
        around: *const Surroundings,
    ) -> *mut Frame;
    fn mos_test_end_services(view: u32);
    fn mos_test_open_again(view: u32, root: u32, around: *const Surroundings) -> *mut Frame;
}

/// The keys that `NamedKey` has in programs, in their order.
const KEYS: [NamedKey; 30] = {
    use NamedKey::*;
    [
        Character, Enter, Tab, Space, Escape, Backspace, Delete, Up, Down, Left, Right, Home, End,
        PageUp, PageDown, Insert, Menu, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, Other,
    ]
};

/// A window of a test, for [`Hands`].
struct Rendered(usize);

impl Rendered {
    /// Uses the hands of a person.
    fn hands(window: usize, at: At, f: impl FnOnce(&mut Hands<'_>) -> Result<(), Trap>) {
        f(&mut Hands::new(&mut Self(window))).unwrap_or_else(|trap| trap.stop(at));
    }
}

impl Window for Rendered {
    fn scene(&mut self) -> Result<&mut Scene, Trap> {
        follow_test()?;
        let scene = with(|rt| rt.windows[self.0].scene().map(std::ptr::from_mut));
        // The code of a test, and what it has spawned, runs while the scene waits, and a handler has got it from the scene.
        let scene = scene.ok_or_else(|| {
            let message = "a view that is at work can't be looked at";
            Trap::new(Code::Unsupported, message)
        })?;
        // SAFETY: the scene stays until the end, also when its window has closed. Nobody else uses it while somebody looks at it here,
        // because only `act` lets the program run, and that needs the only reference to `self`.
        Ok(unsafe { &mut *scene })
    }

    fn act(&mut self, act: &mut Act<'_>) -> Result<(), Trap> {
        leave_test()?;
        let time = time::of_window(self.0);
        busy(|| {
            turns::act(self.0, |scene, host| {
                act(scene, host as &mut dyn Host, time)
            })
        });
        state(|state| state.windows[self.0].is_stale = true);
        do_what_is_left().map(drop)
    }

    fn pass(&mut self, by: f64) -> Result<(), Trap> {
        leave_test()?;
        time::pass_in(self.0, by)
    }
}

/// The window of a `TestView`.
fn window_of(view: u32) -> usize {
    state(|state| state.views[view as usize])
}

/// Looks at a window.
fn see<R>(window: usize, at: At, f: impl FnOnce(&mut Scene) -> Result<R, Trap>) -> R {
    let mut window = Rendered(window);
    let result = window.scene().and_then(f);
    result.unwrap_or_else(|trap| trap.stop(at))
}

/// The number for a view that was found.
fn number(window: usize, node: NodeId) -> u32 {
    state(|state| {
        let found = (window, node);
        let known = state.found.iter().position(|other| *other == found);
        known.unwrap_or_else(|| {
            state.found.push(found);
            state.found.len() - 1
        }) as u32
    })
}

/// The window and the view of a number, which must still be in it.
fn found(of: u32, at: At) -> (usize, NodeId) {
    let (window, node) = state(|state| state.found[of as usize]);
    let is_open = with(|rt| rt.windows[window].is_open());
    see(window, at, |scene| {
        if is_open && tree::is_there(scene, node) {
            Ok(())
        } else {
            Err(Trap::new(Code::TestGone, "this view has been removed"))
        }
    });
    (window, node)
}

/// Answers a question about a view.
fn look<R>(of: u32, at: At, f: impl FnOnce(&Scene, NodeId) -> R) -> R {
    let (window, node) = found(of, at);
    see(window, at, |scene| Ok(f(scene, node)))
}

/// Looks at a window with everything where it is without motion.
fn see_at_rest<R>(window: usize, at: At, f: impl FnOnce(&Scene) -> R) -> R {
    if state(|state| state.windows[window].is_moving) {
        at_work(window, |scene| {
            scene.at_rest(&mut Program { window }, |scene| f(scene))
        })
    } else {
        see(window, at, |scene| Ok(f(scene)))
    }
}

/// Does something with a view.
fn touch(of: u32, at: At, f: impl FnOnce(&mut Hands<'_>, NodeId) -> Result<(), Trap>) {
    let (window, node) = found(of, at);
    Rendered::hands(window, at, |hands| f(hands, node));
}

fn role(case: u32) -> Role {
    Role::from_u8(case as u8).expect("the cases of `Role` are those of the scene")
}

fn point(x: f64, y: f64) -> Point {
    Point::new(x as f32, y as f32)
}

/// What a test has around everything that it does.
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_look_set(look: Look) {
    state(|state| state.look = look);
}

/// `render`
///
/// # Safety
/// `given` is a view of the program that this takes over, and `level` one of its levels.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_test_render(
    given: View,
    width: f64,
    height: f64,
    look: Look,
    level: *const c_void,
    at: At,
) -> u32 {
    if let Err(trap) = leave_test() {
        trap.stop(at);
    }
    let usual = state(|state| state.look);
    let or = |given: i8, usual: i8| if given >= 0 { given > 0 } else { usual > 0 };
    let dark = or(look.dark, usual.dark);
    let themes = [look.theme, usual.theme].into_iter();
    let theme = themes.filter_map(|theme| u16::try_from(theme).ok()).next();
    let size = Size::new(width as f32, height as f32);
    let around = with(|rt| {
        let theme = theme.unwrap_or_else(|| rt.theme_for(dark, 0, false));
        Surroundings {
            window_width: size.width.into(),
            window_height: size.height.into(),
            dark: rt.sheet.is_dark(theme),
            reduced_motion: or(look.reduced_motion, usual.reduced_motion),
            right_to_left: or(look.right_to_left, usual.right_to_left),
            theme,
            // A window of a test has a mouse, unless the test says otherwise.
            can_hover: [look.can_hover, usual.can_hover]
                .into_iter()
                .find(|&can| can >= 0)
                != Some(0),
            fonts: 0,
            storage_problem: rt.storage_problem as u8,
            visible: true,
            active: true,
            typing: false,
            full_screen: false,
        }
    });
    let view = state(|state| {
        state.views.push(0);
        state.views.len() - 1
    });
    // SAFETY: the caller promises both, and no turn runs.
    let open = |root, around| unsafe { mos_test_make(given, level, root, around) };
    let is_moving = or(look.motion, usual.motion);
    show(view, is_moving, around, open).unwrap_or_else(|trap| trap.stop(at));
    view as u32
}

/// Opens a window for a `TestView`.
fn show(
    view: usize,
    is_moving: bool,
    around: Surroundings,
    open: impl FnOnce(u32, *const Surroundings) -> *mut Frame,
) -> Result<(), Trap> {
    let mut scene = crate::front::new_scene();
    scene.set_system(System::Other);
    scene.set_still(!is_moving);
    state(|state| {
        state.views[view] = state.windows.len();
        state.windows.push(Shown {
            next: None,
            seen: 0,
            is_stale: true,
            is_moving,
        });
    });
    let size = Size::new(around.window_width as f32, around.window_height as f32);
    let window = busy(|| turns::open_with(scene, resize(size), around, open));
    if is_moving {
        // Its time has to be known from the first frame on.
        time::know(window);
    }
    do_what_is_left().map(drop)
}

/// `view.restart()`: closes the program and opens it again. The new window is as large as the old one was.
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_restart(view: u32, at: At) {
    let restart = || {
        do_what_is_left()?;
        let window = window_of(view);
        let around = Surroundings {
            visible: true,
            active: true,
            typing: false,
            full_screen: false,
            ..with(|rt| rt.windows[window].around)
        };
        let is_moving = state(|state| state.windows[window].is_moving);
        busy(|| {
            turns::close(window);
            // SAFETY: the window has closed, and no turn runs.
            unsafe { mos_test_end_services(view) };
            crate::host::turn_is_over();
        });
        show(view as usize, is_moving, around, |root, around| {
            // SAFETY: as before.
            unsafe { mos_test_open_again(view, root, around) }
        })
    };
    restart().unwrap_or_else(|trap: Trap| trap.stop(at));
}

/// Windows of tests have one device pixel for each px.
fn resize(size: Size) -> Input {
    Input::Resize {
        size,
        scale: 1.0,
        insets: [0.0; 4],
    }
}

/// `view.settle()`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_settle(view: u32, at: At) {
    settle(window_of(view), at).unwrap_or_else(|trap| trap.stop(at));
}

/// Lets time pass until nothing moves but what repeats forever.
fn settle(window: usize, at: At) -> Result<(), Trap> {
    do_what_is_left()?;
    let mut left = SETTLES;
    while see(window, at, |scene| Ok(scene.is_moving())) {
        if left <= 0.0 {
            let mut names = see(window, at, |scene| {
                let views: Vec<_> = scene.moving_views().collect();
                Ok(Vec::from_iter(
                    views.iter().map(|view| hands::name(scene, *view)),
                ))
            });
            names.sort_unstable();
            names.dedup();
            let message = format!(
                "after {}s, something still moves: {}",
                SETTLES / 1000.0,
                names.join(", ")
            );
            return Err(Trap::new(Code::TestWaits, message));
        }
        time::pass_in(window, time::TEST_FRAME)?;
        left -= time::TEST_FRAME;
    }
    Ok(())
}

/// `view.resize(…)`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_resize(view: u32, width: f64, height: f64, at: At) {
    let size = resize(Size::new(width as f32, height as f32));
    tell(window_of(view), size, at);
}

/// Tells the window of a test something that isn't only for its scene, and lets the program run until it is idle.
fn tell(window: usize, input: Input, at: At) {
    let change = || {
        leave_test()?;
        busy(|| turns::input(window, input));
        state(|state| state.windows[window].is_stale = true);
        do_what_is_left().map(drop)
    };
    change().unwrap_or_else(|trap: Trap| trap.stop(at));
}

/// `view.find(…)`
///
/// # Safety
/// `label` is a string of the program.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_test_find(view: u32, case: u32, label: TextRef, at: At) -> u32 {
    // SAFETY: the caller promises it.
    find(
        window_of(view),
        None,
        role(case),
        unsafe { borrow(label) },
        at,
    )
}

/// The one view with a role and a label, in the whole window or inside of one view.
fn find(window: usize, inside: Option<NodeId>, role: Role, label: &str, at: At) -> u32 {
    let name = role.name();
    let what = if label.is_empty() {
        name.to_owned()
    } else {
        format!("{name} {label:?}")
    };
    let found = see(window, at, |scene| {
        tree::find(scene, inside, role, label).only(&what)
    });
    number(window, found)
}

/// `view.find_all(…)`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_find_all(view: u32, case: u32, at: At) -> *mut List<u32> {
    find_all(window_of(view), None, role(case), at)
}

/// Every view with a role, in the whole window or inside of one view.
fn find_all(window: usize, inside: Option<NodeId>, role: Role, at: At) -> *mut List<u32> {
    let all = see(window, at, |scene| Ok(tree::find_all(scene, inside, role)));
    give_list(all.into_iter().map(|node| number(window, node)))
}

/// `view.by_id(…)`
///
/// # Safety
/// `id` is a string of the program.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_test_by_id(view: u32, id: TextRef, at: At) -> u32 {
    // SAFETY: the caller promises it.
    let (window, id) = (window_of(view), unsafe { borrow(id) });
    number(window, see(window, at, |scene| tree::by_id(scene, id)))
}

/// `view.has(…)`
///
/// # Safety
/// `label` is a string of the program.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_test_has(view: u32, case: u32, label: TextRef, at: At) -> bool {
    // SAFETY: the caller promises it.
    let label = unsafe { borrow(label) };
    see(window_of(view), at, |scene| {
        let found = tree::find(scene, None, role(case), label).found;
        Ok(!found.is_empty())
    })
}

/// `view.text`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_text(view: u32, at: At) -> TextRef {
    give_new(&see(window_of(view), at, |scene| Ok(text(scene, None))))
}

/// `view.announced`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_announced(view: u32, at: At) -> *mut List<TextRef> {
    let said = see(window_of(view), at, |scene| {
        let said = scene.announced().iter();
        Ok(said.map(|words| words.to_string()).collect::<Vec<_>>())
    });
    give_list(said.iter().map(|words| give_new(words)))
}

/// `view.spoken`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_spoken(view: u32, at: At) -> *mut List<TextRef> {
    let lines = see(window_of(view), at, |scene| Ok(spoken(scene)));
    give_list(lines.iter().map(|line| give_new(line)))
}

/// A key with a name, and what it types.
fn key_of(case: u32) -> (NamedKey, &'static str) {
    let named = KEYS[case as usize];
    (named, if named == NamedKey::Space { " " } else { "" })
}

/// `view.press(…)`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_press(
    view: u32,
    key: u32,
    shift: bool,
    control: bool,
    alt: bool,
    meta: bool,
    at: At,
) {
    let (named, text) = key_of(key);
    let modifiers = Modifiers {
        shift,
        control,
        alt,
        meta,
    };
    Rendered::hands(window_of(view), at, |hands| {
        hands.press(named, text, modifiers)
    });
}

/// `view.hold(…)`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_hold(
    view: u32,
    key: u32,
    shift: bool,
    control: bool,
    alt: bool,
    meta: bool,
    at: At,
) {
    let (named, text) = key_of(key);
    let modifiers = Modifiers {
        shift,
        control,
        alt,
        meta,
    };
    Rendered::hands(window_of(view), at, |hands| {
        hands.hold(named, text, modifiers)
    });
}

/// `view.release(…)`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_release(view: u32, key: u32, at: At) {
    let (named, text) = key_of(key);
    Rendered::hands(window_of(view), at, |hands| hands.release(named, text));
}

/// `view.hide()`: the window is in the background.
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_hide(view: u32, at: At) {
    tell(window_of(view), Input::WindowShown(false), at);
}

/// `view.show()`: it is in front again, with the keyboard.
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_show(view: u32, at: At) {
    tell(window_of(view), Input::WindowShown(true), at);
}

/// `view.close()`: whether nothing keeps the window open.
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_close(view: u32, at: At) -> bool {
    let window = window_of(view);
    let ask = || {
        leave_test()?;
        do_what_is_left()?;
        let mut is_free = true;
        busy(|| is_free = turns::tell_closing(|of| of == window));
        state(|state| state.windows[window].is_stale = true);
        do_what_is_left()?;
        Ok(is_free)
    };
    ask().unwrap_or_else(|trap: Trap| trap.stop(at))
}

/// `view.open(…)`
///
/// # Safety
/// `address` is a string of the program.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_test_open(view: u32, address: TextRef, at: At) -> bool {
    // SAFETY: the caller promises it.
    let address = unsafe { borrow(address) };
    from_outside(view, at, |window| turns::arrive_by_scheme(window, address))
}

/// `notifications.answer(.opened)`, for a message that leads to this place. Without a view, nobody sees it.
///
/// # Safety
/// `place` is a string of the program.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_test_lead(place: TextRef) {
    // SAFETY: the caller promises it.
    let place = unsafe { borrow(place) };
    let (last, at) = state(|state| (state.views.len().checked_sub(1), state.at));
    if let Some(view) = last {
        from_outside(view as u32, at, |window| {
            turns::lead_in(window, place);
            true
        });
    }
}

/// `view.open_files(…)`
///
/// # Safety
/// `paths` is a list of strings of the program.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_test_open_files(
    view: u32,
    paths: *const List<TextRef>,
    at: At,
) {
    // SAFETY: the caller promises it. The program only borrows the list.
    from_outside(view, at, |window| unsafe {
        turns::arrive_files(window, paths.cast_mut())
    });
}

/// The system does something with the program that a window shows.
fn from_outside(view: u32, at: At, tell: impl FnOnce(usize) -> bool) -> bool {
    let window = window_of(view);
    let tell = || {
        leave_test()?;
        do_what_is_left()?;
        let mut is_told = false;
        busy(|| is_told = tell(window));
        state(|state| state.windows[window].is_stale = true);
        do_what_is_left()?;
        Ok(is_told)
    };
    tell().unwrap_or_else(|trap: Trap| trap.stop(at))
}

/// `view.shortcut(…)`
///
/// # Safety
/// `text` is a string of the program.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_test_shortcut(view: u32, text: TextRef, shift: bool, at: At) {
    // SAFETY: the caller promises it.
    let text = unsafe { borrow(text) };
    Rendered::hands(window_of(view), at, |hands| hands.shortcut(text, shift));
}

/// `view.press_text(…)`
///
/// # Safety
/// `text` is a string of the program.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_test_press_text(
    view: u32,
    text: TextRef,
    shift: bool,
    control: bool,
    alt: bool,
    meta: bool,
    at: At,
) {
    // SAFETY: the caller promises it.
    let text = unsafe { borrow(text) };
    let modifiers = Modifiers {
        shift,
        control,
        alt,
        meta,
    };
    Rendered::hands(window_of(view), at, |hands| {
        hands.press_text(text, modifiers)
    });
}

/// `view.type(…)`
///
/// # Safety
/// `text` is a string of the program.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_test_type(view: u32, text: TextRef, at: At) {
    // SAFETY: the caller promises it.
    let text = unsafe { borrow(text) };
    Rendered::hands(window_of(view), at, |hands| hands.type_text(text));
}

/// `view.select(…)`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_test_select(view: u32, from: i32, to: i32, at: At) {
    let place = |at: i32| u32::try_from(at).unwrap_or(0);
    Rendered::hands(window_of(view), at, |hands| {
        hands.select(place(from), place(to))
    });
}

/// `view.compose(…)`
///
/// # Safety
/// `text` is a string of the program.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_test_compose(view: u32, text: TextRef, at: At) {
    // SAFETY: the caller promises it.
    let text = unsafe { borrow(text) };
    Rendered::hands(window_of(view), at, |hands| hands.compose(text));
}

/// `view.finish(…)`
///
/// # Safety
/// `text` is a string of the program.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_test_finish(view: u32, text: TextRef, at: At) {
    // SAFETY: the caller promises it.
    let text = unsafe { borrow(text) };
    Rendered::hands(window_of(view), at, |hands| hands.finish(text));
}

/// `view.matches_picture(…)`: the picture is beside the file of the test.
///
/// # Safety
/// `name` is a string of the program.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_test_matches_picture(view: u32, name: TextRef, at: At) -> bool {
    let picture = see(window_of(view), at, |scene| {
        let Size { width, height } = scene.window_size();
        let [width, height] = [width, height].map(|side| side.round().max(0.0) as u32);
        let mut picture = Pixmap::new(width, height);
        let area = picture.bounds();
        scene.paint(&mut Renderer::new().paint(&mut picture, area), area);
        Ok(picture)
    });
    // SAFETY: the caller promises it, and the program has a name for each file with a test.
    let (name, file) = unsafe {
        let file = *with(|rt| rt.app).files.add((at >> 20) as usize);
        (borrow(name), c_text(file))
    };
    let folder = Path::new(file).parent().unwrap_or(Path::new(""));
    compare(folder, name, &picture).unwrap_or_else(|error| {
        let message = format!("the picture {name:?} can't be compared: {error}");
        Trap::new(Code::TestOutside, message).stop(at)
    })
}

/// True if all pixels are those of `name.png`, or if there is no such file: then it is made, and is right from now on. If they aren't, the picture
/// is written to `name.new.png`.
fn compare(folder: &Path, name: &str, picture: &Pixmap) -> std::io::Result<bool> {
    use std::io::{Error, ErrorKind};
    let is_inside = Path::new(name)
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)));
    if name.is_empty() || !is_inside {
        let message = format!("{name:?} can't be the name of a picture");
        return Err(Error::new(ErrorKind::InvalidInput, message));
    }
    let encoded = crate::front::encode(picture);
    let file = folder.join(format!("{name}.png"));
    let approved = match std::fs::read(&file) {
        Ok(approved) => approved,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            write(&file, &encoded)?;
            return Ok(true);
        }
        Err(error) => return Err(error),
    };
    let pixels = |file: &[u8]| {
        mosaic_image::decode(file, mosaic_image::Options::default())
            .map_err(|error| Error::new(ErrorKind::InvalidData, format!("{error:?}")))
    };
    let is_same = pixels(&approved)? == pixels(&encoded)?;
    if !is_same {
        write(&folder.join(format!("{name}.new.png")), &encoded)?;
    }
    Ok(is_same)
}

/// Writes a file so that nobody ever sees a part of it: tests run at the same time.
fn write(file: &Path, content: &[u8]) -> std::io::Result<()> {
    let part = file.with_extension(format!("{}.part", std::process::id()));
    std::fs::write(&part, content)?;
    std::fs::rename(&part, file)
}

/// `found.click(…)`: in the middle, or at a place in it if `is_at`.
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_click(of: u32, is_at: bool, x: f64, y: f64, at: At) {
    let spot = is_at.then(|| point(x, y));
    touch(of, at, |hands, node| hands.click_at(node, spot));
}

/// `found.context_menu(…)`: at the same places.
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_context_menu(of: u32, is_at: bool, x: f64, y: f64, at: At) {
    let spot = is_at.then(|| point(x, y));
    touch(of, at, |hands, node| hands.context_menu(node, spot));
}

/// `found.double_click()`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_double_click(of: u32, at: At) {
    touch(of, at, |hands, node| hands.click(node, 2));
}

/// `found.hover()`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_hover(of: u32, at: At) {
    touch(of, at, |hands, node| hands.hover(node).map(drop));
}

/// `found.focus()`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_focus(of: u32, at: At) {
    touch(of, at, |hands, node| hands.focus(node));
}

/// `found.type(…)`: in place of what is in the text field.
///
/// # Safety
/// `text` is a string of the program.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_found_type(of: u32, text: TextRef, at: At) {
    let (window, node) = found(of, at);
    let field = see(window, at, |scene| hands::text_field(scene, node));
    // SAFETY: the caller promises it.
    let text = unsafe { borrow(text) };
    Rendered::hands(window, at, |hands| hands.fill(field, text));
}

/// `found.drag(…)`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_drag(of: u32, x: f64, y: f64, over: f64, to: Opt<u32>, at: At) {
    let to = to.get().map(|to| found(*to, at).1);
    touch(of, at, |hands, node| {
        hands.drag(node, point(x, y), to, over)
    });
}

/// `found.drop(…)`
///
/// # Safety
/// `items` is a list of the program with the `DropItem`s of the library.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_found_drop(of: u32, items: *const List<abi::DropItem>, at: At) {
    // SAFETY: the caller promises it.
    let items = unsafe { items_of(items) };
    touch(of, at, |hands, node| hands.drop(node, &items));
}

/// # Safety
/// It is a list of the program with the `DropItem`s of the library.
unsafe fn items_of(items: *const List<abi::DropItem>) -> Vec<DropItem> {
    // SAFETY: the caller promises it.
    unsafe { List::items(items) }
        .iter()
        .map(|item| match item.tag {
            // SAFETY: the parts of an item are strings and lists of the program too.
            0 => DropItem::Text(Str::new(unsafe { borrow(item.value.text) })),
            // SAFETY: as above.
            2 => DropItem::Picture(unsafe { List::items(item.value.picture) }.into()),
            _ => {
                // SAFETY: as above.
                let file = unsafe { item.value.file };
                DropItem::File(FileEntry {
                    // SAFETY: as above.
                    path: Str::new(unsafe { borrow(file.path) }),
                    // SAFETY: as above.
                    name: Str::new(unsafe { borrow(file.name) }),
                    size: file.size.max(0).cast_unsigned(),
                    changed: file.changed.has.then_some(file.changed.value),
                    is_folder: file.is_folder,
                })
            }
        })
        .collect()
}

/// `view.paste(…)`
///
/// # Safety
/// `items` is a list of the program with the `DropItem`s of the library.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_test_paste(
    view: u32,
    items: *const List<abi::DropItem>,
    at: At,
) {
    // SAFETY: the caller promises it.
    let items = unsafe { items_of(items) };
    Rendered::hands(window_of(view), at, |hands| hands.paste(&items));
}

/// `found.scroll(…)`
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub(crate) extern "C" fn mos_found_scroll(
    of: u32,
    x: f64,
    y: f64,
    shift: bool,
    control: bool,
    alt: bool,
    meta: bool,
    at: At,
) {
    let modifiers = Modifiers {
        shift,
        control,
        alt,
        meta,
    };
    touch(of, at, |hands, node| {
        hands.scroll(node, point(x, y), modifiers)
    });
}

/// `found.pinch(…)`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_pinch(of: u32, times: f64, at: At) {
    touch(of, at, |hands, node| hands.pinch(node, times as f32));
}

/// `found.pull(…)`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_pull(of: u32, by: f64, at: At) {
    touch(of, at, |hands, node| hands.pull(node, by as f32));
}

/// `found.find(…)`
///
/// # Safety
/// `label` is a string of the program.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn mos_found_find(of: u32, case: u32, label: TextRef, at: At) -> u32 {
    let (window, node) = found(of, at);
    // SAFETY: the caller promises it.
    let label = unsafe { borrow(label) };
    find(window, Some(node), role(case), label, at)
}

/// `found.find_all(…)`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_find_all(of: u32, case: u32, at: At) -> *mut List<u32> {
    let (window, node) = found(of, at);
    find_all(window, Some(node), role(case), at)
}

/// `found.text`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_text(of: u32, at: At) -> TextRef {
    give_new(&look(of, at, |scene, node| text(scene, Some(node))))
}

/// `found.label`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_label(of: u32, at: At) -> TextRef {
    give_new(&look(of, at, |scene, node| describe(scene, node).label))
}

/// `found.value`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_value(of: u32, at: At) -> TextRef {
    give_new(&look(of, at, |scene, node| describe(scene, node).value))
}

/// `found.checked`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_checked(of: u32, at: At) -> bool {
    look(of, at, |scene, node| {
        describe(scene, node).checked == Tristate::On
    })
}

/// `found.selected`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_selected(of: u32, at: At) -> bool {
    look(of, at, |scene, node| describe(scene, node).selected)
}

/// `found.disabled`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_disabled(of: u32, at: At) -> bool {
    look(of, at, |scene, node| scene.is(node, Interaction::Disabled))
}

/// `found.focused`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_focused(of: u32, at: At) -> bool {
    look(of, at, |scene, node| scene.is(node, Interaction::Focused))
}

/// `found.bounds`
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_bounds(of: u32, at: At) -> Bounds {
    let (window, node) = found(of, at);
    let place = see_at_rest(window, at, |scene| tree::place(scene, node));
    let Some((corner, size)) = place else {
        Trap::new(Code::TestGone, "this view isn't shown, so it has no bounds").stop(at)
    };
    Bounds::new(corner, size)
}

/// `found.shown`: how it is painted, also while it leaves.
#[unsafe(no_mangle)]
pub(crate) extern "C" fn mos_found_shown(of: u32, at: At) -> Painted {
    let (window, node) = state(|state| state.found[of as usize]);
    let is_open = with(|rt| rt.windows[window].is_open());
    see(window, at, |scene| {
        let shown = scene.shown(node).filter(|_| is_open);
        let shown = shown
            .ok_or_else(|| Trap::new(Code::TestGone, "this view isn't on the screen any more"))?;
        // A link in a text has no box of its own. What is around its letters is known.
        let letters = (scene.kind(node) == Some(NodeKind::Span)).then(|| tree::place(scene, node));
        let (corner, size) = letters.flatten().unwrap_or((shown.at, shown.size));
        Ok(Painted {
            bounds: Bounds::new(corner, size),
            opacity: shown.opacity.into(),
            scale: shown.scale.into(),
            rotate: shown.rotate.into(),
        })
    })
}
