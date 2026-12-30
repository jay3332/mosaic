//! For the tests of the core in `crates/mosaic_c/runtime/tests`: `tests/fake_scene.h` with the real scene behind it, so that the same programs
//! run with this library. Only with the feature `test-host`, which programs never have.

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_void};
use std::ops::Range;

use mosaic_abi::{EventId, Interaction, PropId};
use mosaic_scene::{EventData, Host, Input, NodeId, Scene, Size, Str, Value};
use mosaic_text::FontDb;

use crate::abi::{self, App, Surroundings, TextRef};
use crate::core::{mos_settle, mos_state_changed, mos_wake, mos_wake_at};
use crate::events::offer;
use crate::host::{Program, events_of, turn_is_over};
use crate::images::Made;
use crate::nodes::Number;
use crate::ops::{self, Answer, FrameWait};
use crate::runtime::{self, Main, Runtime, Window, at_work, with};
use crate::services;
use crate::services::clock::Fake;
use crate::stop::stop;
use crate::styles::Sheet;
use crate::turns;

unsafe extern "C" {
    static mos_program: *const App;
    /// Blocks that the program has. Tests are built with `MOS_COUNT_BLOCKS`.
    static mut mos_blocks: i64;
}

// The variables of the header. Only the one thread of a test uses them.
#[unsafe(no_mangle)]
static mut fake_log: bool = false;
#[unsafe(no_mangle)]
static mut fake_time: f64 = 0.0;
#[unsafe(no_mangle)]
static mut fake_stopping: Option<unsafe extern "C" fn(*const c_char)> = None;
#[unsafe(no_mangle)]
static mut fake_nodes: u32 = 0;
#[unsafe(no_mangle)]
static mut fake_made: u64 = 0;
#[unsafe(no_mangle)]
static mut fake_set: u64 = 0;
#[unsafe(no_mangle)]
static mut fake_same: u64 = 0;
#[unsafe(no_mangle)]
static mut fake_moved: u64 = 0;
#[unsafe(no_mangle)]
static mut fake_removed: u64 = 0;

/// Lazy columns, and the ranges of their items.
type Items = Vec<(Number, Vec<Range<u32>>)>;

/// A test of the core runs, and not a program with `mos_main`.
static IS_TEST: Main<Cell<bool>> = Main::new(Cell::new(false));
/// Blocks that windows need for themselves. A test that counts those of the program doesn't see them.
static OWN_BLOCKS: Main<Cell<i64>> = Main::new(Cell::new(0));
/// The styles that the program has given: it remembers their numbers when a test starts again.
static SHEET: Main<RefCell<Option<Sheet>>> = Main::new(RefCell::new(None));
/// The last value of each slot.
static VALUES: Main<RefCell<Vec<(Number, u32, Value)>>> = Main::new(RefCell::new(Vec::new()));
/// Items that the next layout wants of a lazy column.
static WANTED: Main<RefCell<Items>> = Main::new(RefCell::new(Vec::new()));
/// What `fake_states` has said of each node: the scene knows of no pointer.
static HOLDING: Main<RefCell<Vec<(Number, u32)>>> = Main::new(RefCell::new(Vec::new()));
/// How many items lazy columns have.
static TOTALS: Main<RefCell<Vec<(Number, u32)>>> = Main::new(RefCell::new(Vec::new()));

/// The program sets a slot.
pub(crate) fn note_set(node: Number, slot: u32, value: &Value) {
    if !IS_TEST.get() {
        return;
    }
    let mut values = VALUES.borrow_mut();
    let known = values.iter_mut().find(|v| v.0 == node && v.1 == slot);
    // SAFETY: only one thread.
    unsafe {
        fake_set += 1;
        match known {
            Some(known) if known.2 == *value => fake_same += 1,
            Some(known) => known.2 = value.clone(),
            None => values.push((node, slot, value.clone())),
        }
    }
}

pub(crate) fn note_removed(node: Number) {
    VALUES.borrow_mut().retain(|value| value.0 != node);
    TOTALS.borrow_mut().retain(|total| total.0 != node);
    WANTED.borrow_mut().retain(|wanted| wanted.0 != node);
}

pub(crate) fn note_moved() {
    // SAFETY: only one thread.
    unsafe { fake_moved += 1 };
}

pub(crate) fn note_items(node: Number, taken: u32, put: u32) {
    if !IS_TEST.get() {
        return;
    }
    let mut totals = TOTALS.borrow_mut();
    if let Some((_, total)) = totals.iter_mut().find(|(other, _)| *other == node) {
        *total = *total - taken + put;
    } else {
        totals.push((node, put));
    }
}

/// The program stops: a test may want to go on with something else.
pub(crate) fn note_stop(code: &str, line: &str) {
    let code = std::ffi::CString::new(code).expect("codes are words");
    // SAFETY: the test gave a function that wants a C string.
    unsafe {
        if let Some(stopping) = fake_stopping {
            stopping(code.as_ptr());
        }
    }
    if IS_TEST.get() {
        unsafe extern "C" {
            fn fflush(file: *mut c_void) -> std::ffi::c_int;
        }
        // SAFETY: null is all files: what the test has printed comes before this.
        unsafe { fflush(std::ptr::null_mut()) };
        println!("{line}");
        std::process::exit(0)
    }
}

/// Starts the library if the test hasn't, because it calls `mos_start` itself. The time is that of the test.
pub(crate) fn begin(state: &mut Option<Runtime>) {
    if state.is_none() {
        // SAFETY: the test has called `mos_start`.
        let mut new = runtime::new(unsafe { &*mos_program });
        if let Some(sheet) = SHEET.take() {
            new.sheet = sheet;
        }
        *state = Some(new);
        crate::core::share_text();
        IS_TEST.set(true);
    }
    if let Some(rt) = state
        && IS_TEST.get()
    {
        rt.fake.get_or_insert(Fake::NEW);
        // SAFETY: only one thread.
        rt.time = unsafe { fake_time };
    }
}

fn windows() -> usize {
    with(|rt| rt.windows.len())
}

/// How many pictures the library has.
#[unsafe(no_mangle)]
extern "C" fn fake_pictures() -> u32 {
    with(|rt| rt.images.count() as u32)
}

/// A picture that is being decoded until [`fake_picture_comes`].
#[unsafe(no_mangle)]
extern "C" fn fake_picture(number: u32) -> *mut abi::Image {
    crate::images::coming(number.to_string())
}

/// Another thread has decoded a picture, which has only this one color and is square. With a side of 0 it can't be shown.
///
/// # Safety
/// `image` is one of the program.
#[unsafe(no_mangle)]
unsafe extern "C" fn fake_picture_comes(image: *const abi::Image, side: u32) {
    let made = match side {
        0 => Made::Nothing,
        side => Made::Picture(mosaic_paint::Pixmap::new(side, side), None),
    };
    // SAFETY: the caller promises it.
    crate::images::came(unsafe { (*image).number }, made);
}

/// How wide the box of a node is.
#[unsafe(no_mangle)]
extern "C" fn fake_width(node: Number) -> f32 {
    with(|rt| {
        let entry = rt.nodes.get(node)?;
        let (window, node) = (usize::from(entry.window), entry.node?);
        Some(rt.windows[window].scene()?.rect(node)?.1.width)
    })
    .unwrap_or(-1.0)
}

/// A root node for a window.
#[unsafe(no_mangle)]
extern "C" fn fake_window() -> Number {
    // Starts the library, if this is the first call.
    // SAFETY: only one thread.
    let before = with(|_| unsafe { mos_blocks });
    let scene = Scene::new(FontDb::new());
    let root = scene.root();
    let window = with(|rt| {
        rt.windows.push(Window::new(scene, Surroundings::default()));
        let window = rt.windows.len() - 1;
        rt.windows[window].root = rt.nodes.add(window as u16, root, 0);
        rt.show_around(window);
        window
    });
    let size = Input::Resize {
        size: Size::new(800.0, 600.0),
        scale: 1.0,
        insets: [0.0; 4],
    };
    at_work(window, |scene| scene.input(size, &mut Program { window }));
    // SAFETY: only one thread.
    unsafe {
        OWN_BLOCKS.set(OWN_BLOCKS.get() + mos_blocks - before);
        mos_blocks = before;
    }
    with(|rt| rt.windows[window].root)
}

/// Removes every node and forgets all else.
#[unsafe(no_mangle)]
extern "C" fn fake_reset() {
    // SAFETY: only one thread.
    unsafe { mos_blocks += OWN_BLOCKS.replace(0) };
    let app = with(|rt| rt.app);
    SHEET.replace(Some(with(|rt| {
        std::mem::replace(&mut rt.sheet, Sheet::new(app))
    })));
    runtime::end();
    VALUES.borrow_mut().clear();
    WANTED.borrow_mut().clear();
    HOLDING.borrow_mut().clear();
    TOTALS.borrow_mut().clear();
    // SAFETY: only one thread.
    unsafe {
        fake_made = 0;
        fake_set = 0;
        fake_same = 0;
        fake_moved = 0;
        fake_removed = 0;
    }
}

/// The value of a text property, borrowed.
#[unsafe(no_mangle)]
extern "C" fn fake_text(node: Number, prop: u32) -> TextRef {
    let prop = PropId::from_u8(prop as u8);
    let value = with(|rt| {
        let (scene, id) = rt.at(node)?;
        Some(scene.prop(id, prop?))
    });
    match value {
        // The scene keeps it, so the pointer stays good without another owner.
        Some(Value::Str(text)) => {
            let raw = text.clone().into_raw();
            // SAFETY: `raw` was made right here.
            drop(unsafe { Str::from_raw(raw) });
            raw.cast_mut().cast()
        }
        _ => std::ptr::null_mut(),
    }
}

fn children(node: Number) -> Vec<Number> {
    with(|rt| {
        let Some(window) = rt.nodes.get(node).map(|entry| entry.window) else {
            return Vec::new();
        };
        let Some((scene, id)) = rt.at(node) else {
            return Vec::new();
        };
        let ids: Vec<NodeId> = scene.children(id).collect();
        ids.into_iter()
            .filter_map(|id| rt.nodes.number(window, id))
            .collect()
    })
}

#[unsafe(no_mangle)]
extern "C" fn fake_child(parent: Number, index: u32) -> Number {
    children(parent).get(index as usize).copied().unwrap_or(0)
}

/// Prints the kinds and texts of what is in a node.
#[unsafe(no_mangle)]
extern "C" fn fake_tree(root: Number, _: bool) {
    fn show(node: Number, depth: usize) {
        let line = with(|rt| {
            let (scene, id) = rt.at(node)?;
            let kind = scene.kind(id)?;
            let text = scene.prop(id, PropId::Text);
            Some((kind, text))
        });
        let Some((kind, text)) = line else { return };
        let text = match text {
            Value::Str(text) if !text.is_empty() => format!(" text=\"{}\"", text.as_str()),
            _ => String::new(),
        };
        println!("{:1$}{2:?}{text}", "", depth * 2, kind);
        children(node)
            .into_iter()
            .for_each(|child| show(child, depth + 1));
    }
    children(root).into_iter().for_each(|child| show(child, 0));
}

/// What comes after each turn: sizes and mounts.
#[unsafe(no_mangle)]
extern "C" fn fake_layout() {
    turn_is_over();
    // Which items are seen is up to the test and not to their sizes.
    let wanted = WANTED.borrow().clone();
    if !wanted.is_empty() {
        for (node, mut ranges) in wanted {
            let place = with(|rt| rt.nodes.get(node).map(|e| (usize::from(e.window), e.node)));
            if let Some((window, Some(id))) = place {
                let total = fake_total(node);
                for range in &mut ranges {
                    *range = range.start.min(total)..range.end.min(total);
                }
                at_work(window, |scene| Program { window }.items(scene, id, &ranges));
            }
        }
        return;
    }
    // SAFETY: only one thread.
    let now = unsafe { fake_time };
    for window in 0..windows() {
        let mut next = Some(now);
        for frame in 0.. {
            if next.is_none_or(|next| next > now) || turns::waits_for_frame() {
                break;
            }
            if frame == 100 {
                stop("turn.endless", "each frame is the reason for another one");
            }
            next = turns::frame(window, now).next;
            // A timer that is due waits for `fake_wait`.
            // SAFETY: only looks.
            if unsafe { mos_wake_at() } <= now {
                break;
            }
        }
    }
}

fn settle() {
    // SAFETY: the handlers have returned.
    unsafe { mos_settle() };
    turn_is_over();
}

/// An event at a node, which goes up until a handler takes it, and the rest of the turn.
///
/// # Safety
/// There is no data: a test that sends some needs the real input.
#[unsafe(no_mangle)]
unsafe extern "C" fn fake_send(node: Number, event: u32, data: *const c_void) -> bool {
    assert!(data.is_null(), "events with data come from real input");
    let Some(event) = EventId::from_u8(event as u8) else {
        return false;
    };
    let mut at = Some(node);
    while let Some(node) = at {
        let (disabled, listens, parent) = with(|rt| {
            let more = rt.nodes.get(node).and_then(|entry| entry.more.as_ref());
            let listens = more.is_some_and(|more| {
                more.listeners
                    .iter()
                    .any(|l| events_of(l).any(|other| other == event))
            });
            let window = rt.nodes.get(node).map_or(0, |entry| entry.window);
            let found = rt.at(node);
            let (disabled, parent) = found.map_or((true, None), |(scene, id)| {
                (scene.is(id, Interaction::Disabled), scene.parent(id))
            });
            let parent = parent.and_then(|parent| rt.nodes.number(window, parent));
            (disabled, listens, parent)
        });
        if disabled {
            return false;
        }
        if listens {
            offer(node, event, &EventData::None);
            settle();
            fake_layout();
            return true;
        }
        at = parent;
    }
    false
}

/// An event at a node and all around it that listen, each in a turn of its own.
///
/// # Safety
/// As for `fake_send`.
#[unsafe(no_mangle)]
unsafe extern "C" fn fake_send_all(node: Number, event: u32, data: *const c_void) {
    assert!(data.is_null(), "events with data come from real input");
    let Some(event) = EventId::from_u8(event as u8) else {
        return;
    };
    let path = with(|rt| {
        let mut path = vec![node];
        let window = rt.nodes.get(node).map_or(0, |entry| entry.window);
        while let Some((scene, id)) = rt.at(path[path.len() - 1])
            && let Some(parent) = scene.parent(id)
            && let Some(parent) = rt.nodes.number(window, parent)
        {
            path.push(parent);
        }
        path
    });
    for node in path {
        if with(|rt| rt.nodes.get(node).is_some()) {
            offer(node, event, &EventData::None);
            settle();
            fake_layout();
        }
    }
}

/// What holds for a node, if a test has said so.
pub(crate) fn holding(node: Option<Number>) -> Option<u32> {
    let all = HOLDING.borrow();
    all.iter()
        .find(|(of, _)| Some(*of) == node)
        .map(|one| one.1)
}

/// The pointer, a press or the focus came to a node or left it: a bit for each that holds now.
#[unsafe(no_mangle)]
extern "C" fn fake_states(node: Number, holds: u32) {
    HOLDING.borrow_mut().retain(|(of, _)| *of != node);
    HOLDING.borrow_mut().push((node, holds));
    let told = with(|rt| {
        let mut told = Vec::new();
        let askers = rt.nodes.more(node).map(|more| &mut more.askers);
        for asker in askers.into_iter().flatten() {
            let now = holds & asker.wants;
            if now != asker.holds {
                asker.holds = now;
                told.push((asker.cx, now));
            }
        }
        told
    });
    if told.is_empty() {
        return;
    }
    // SAFETY: as in `state_changed` of the real host.
    unsafe {
        for (cx, holds) in told {
            mos_state_changed(cx, holds);
        }
        mos_settle();
    }
}

/// From one frame to the next, as in `fake_scene.c`.
const FRAME_TIME: f64 = 16.0;

/// Lets time pass.
#[unsafe(no_mangle)]
extern "C" fn fake_wait(ms: f64) {
    // SAFETY: only one thread.
    let until = unsafe { fake_time } + ms;
    let mut rounds = 0;
    loop {
        if rounds == 100 {
            stop("turn.endless", "no time passes");
        }
        rounds += 1;
        for wish in services::wishes() {
            services::refuse(&wish);
        }
        turns::arrivals();
        // SAFETY: only one thread.
        let now = unsafe { fake_time };
        let frames = with(|rt| {
            let (due, rest) = std::mem::take(&mut rt.ops.frames)
                .into_iter()
                .partition(|wait| wait.since + FRAME_TIME <= now);
            rt.ops.frames = rest;
            let due: Vec<FrameWait> = due;
            due
        });
        let some_came = !frames.is_empty();
        for wait in frames {
            ops::finish(wait.ticket, Answer::Frame(now - wait.since));
        }
        if some_came {
            fake_layout();
            continue;
        }
        let frame = with(|rt| {
            let waits = rt.ops.frames.iter();
            waits.map(|wait| wait.since + FRAME_TIME).reduce(f64::min)
        });
        // SAFETY: only looks.
        let next = unsafe { mos_wake_at() };
        let next = frame.map_or(next, |frame| frame.min(next));
        if next > until || next.is_nan() {
            break;
        }
        // SAFETY: nothing of the program runs.
        unsafe {
            if next > fake_time {
                fake_time = next;
                rounds = 0;
            }
            mos_wake(fake_time);
        }
        turn_is_over();
        fake_layout();
    }
    // SAFETY: only one thread.
    unsafe { fake_time = until };
}

/// Which items of a lazy column the next layout wants.
///
/// # Safety
/// There are `count` ranges at `ranges`.
#[unsafe(no_mangle)]
unsafe extern "C" fn fake_ranges(node: Number, ranges: *const abi::Items, count: u32) {
    // SAFETY: the caller promises it.
    let ranges = unsafe { abi::slice(ranges, count as usize) };
    let mut wanted = WANTED.borrow_mut();
    wanted.retain(|(other, ..)| *other != node);
    wanted.push((
        node,
        ranges.iter().map(|range| range.from..range.to).collect(),
    ));
}

/// How many items a lazy column has.
#[unsafe(no_mangle)]
extern "C" fn fake_total(node: Number) -> u32 {
    let totals = TOTALS.borrow();
    totals
        .iter()
        .find(|(other, _)| *other == node)
        .map_or(0, |(_, total)| *total)
}

/// What a program brings along. The unit tests of this crate have none and never begin one, but they have to be linked.
#[cfg(test)]
mod without_program {
    use std::ptr;
    use std::sync::atomic::{AtomicI64, AtomicPtr};

    use crate::abi::App;

    #[unsafe(no_mangle)]
    static mos_program: AtomicPtr<App> = AtomicPtr::new(ptr::null_mut());
    #[unsafe(no_mangle)]
    static mos_blocks: AtomicI64 = AtomicI64::new(0);
}
