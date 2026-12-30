//! What the activity tells: the methods that are declared `native` in `MosaicActivity.java`.

use std::ffi::c_void;
use std::path::PathBuf;
use std::rc::Rc;

use jni::errors::{Error, Result, ThrowRuntimeExAndDefault};
use jni::objects::{JClass, JObject, JObjectArray, JString};
use jni::sys::{jboolean, jdouble, jfloat, jint, jlong};
use jni::{Env, EnvUnowned, NativeMethod, native_method};
use mosaic_abi::{NoLocation, Place};

use super::activity::Activity;
use super::input::{RawKey, RawPointer, key as read_key, modifiers, pointer as read_pointer};
use super::surface::Surface;
use super::window::Window;
use super::{APPEARANCE, State, end, log, start, state};
use crate::event::{
    self, Appearance, Drop, Event, Ime, Notice, NotificationEvent, PointerPhase, RequestId, Wheel,
    WheelPhase, WheelUnit,
};
use crate::field::Field;
use crate::geometry::{Insets, Metrics, Point};
use crate::key::NamedKey;
use crate::reactor::{self, Item};

// The order and the types have to be those of the activity: `tests/android.rs` compares them.
#[rustfmt::skip]
const METHODS: &[NativeMethod] = &[
    native_method! { fn created(density: jfloat, width: jint, height: jint) },
    native_method! { fn destroyed() },
    native_method! { fn insets(density: jfloat, left: jint, top: jint, right: jint, bottom: jint, keyboard: jint) },
    native_method! { fn surface(new: android.view.Surface, width: jint, height: jint) },
    native_method! { fn frame(time: jlong, rate: jfloat) },
    native_method! { fn started(on: jboolean) },
    native_method! { fn focused(on: jboolean) },
    native_method! { fn low_memory() },
    native_method! { fn appearance(dark: jboolean, reduced_motion: jboolean, high_contrast: jboolean, accent: jint, text_scale: jfloat, language: JString) },
    native_method! { fn opened(address: JString) },
    native_method! { fn clipboard(request: jint, text: JString) },
    native_method! { fn chosen(request: jint, paths: [JString]) },
    native_method! { fn notification(number: jint, event: jint) },
    native_method! { fn location_allowed(why: jint) },
    native_method! { fn located(why: jint, latitude: jdouble, longitude: jdouble, accuracy: jdouble, time: jlong) },
    native_method! { fn place(address: JString) },
    native_method! { fn dragged(phase: jint, x: jfloat, y: jfloat, paths: [JString], text: JString) },
    native_method! { fn pointer(
        phase: jint, tool: jint, id: jint, x: jfloat, y: jfloat, pressure: jfloat, tilt: jfloat, orientation: jfloat,
        buttons: jint, button: jint, meta: jint, time: jlong
    ) },
    native_method! { fn scroll(dx: jfloat, dy: jfloat, x: jfloat, y: jfloat, meta: jint, time: jlong) },
    native_method! { fn key(
        down: jboolean, code: jint, scan: jint, typed: JString, own: JString, plain: JString, dead: jboolean, meta: jint,
        repeat: jboolean, time: jlong
    ) -> jboolean },
    native_method! { fn commit(text: JString, caret: jint) },
    native_method! { fn compose(text: JString, caret: jint) },
    native_method! { fn compose_range(start: jint, end: jint) },
    native_method! { fn finish_composing() },
    native_method! { fn delete_around(before: jint, after: jint) },
    native_method! { fn select(start: jint, end: jint) },
    native_method! { fn field_text() -> JString },
    native_method! { fn field_range(composing: jboolean) -> jlong },
    native_method! { fn node_info(host: android.view.View, id: jint) -> android.view.accessibility.AccessibilityNodeInfo },
    native_method! { fn node_focus(host: android.view.View, kind: jint) -> android.view.accessibility.AccessibilityNodeInfo },
    native_method! { fn node_action(host: android.view.View, id: jint, action: jint, arguments: android.os.Bundle) -> jboolean },
    native_method! { fn node_hover(host: android.view.View, action: jint, x: jfloat, y: jfloat) -> jboolean },
];

/// Used by [`android_main!`](crate::android_main): connects the activity's class with this library, and calls the program's main function.
///
/// # Safety
/// The first two are the arguments of a static native method of `dev.mosaic.MosaicActivity`.
#[doc(hidden)]
pub unsafe fn android_start(env: *mut c_void, class: *mut c_void, main: fn()) {
    // SAFETY: the environment is the one of the call.
    let mut env = unsafe { EnvUnowned::from_raw(env.cast()) };
    env.with_env(|env| -> Result<()> {
        // SAFETY: a reference to the class, which is valid during the call. All methods belong to objects, and `native_method` has checked that the
        // functions fit their signatures.
        unsafe {
            let class = JClass::from_raw(env, class.cast());
            env.register_native_methods(&class, METHODS)?;
        }
        main();
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// The program of this activity. None for one that is on its way out while its successor runs already.
fn program(env: &Env, activity: &JObject) -> Option<Rc<State>> {
    state().filter(|s| s.activity.is(env, activity))
}

/// Its window.
fn window(env: &Env, activity: &JObject) -> Option<(Rc<State>, Rc<Window>)> {
    let state = program(env, activity)?;
    let window = state.any_window()?;
    Some((state, window))
}

pub(super) fn string(env: &Env, text: &JString) -> Result<Option<String>> {
    if text.is_null() {
        Ok(None)
    } else {
        text.try_to_string(env).map(Some)
    }
}

pub(super) fn paths(env: &mut Env, list: &JObjectArray<JString>) -> Result<Vec<PathBuf>> {
    if list.is_null() {
        return Ok(Vec::new());
    }
    let mut paths = Vec::new();
    for i in 0..list.len(env)? {
        let path = list.get_element(env, i)?;
        paths.push(path.try_to_string(env)?.into());
        env.delete_local_ref(path);
    }
    Ok(paths)
}

fn created(env: &mut Env, this: JObject, density: jfloat, width: jint, height: jint) -> Result<()> {
    let metrics = Metrics::from_pixels(width.max(0) as u32, height.max(0) as u32, density);
    let activity = Activity::new(env, &this)?;
    if let Err(error) = start(activity, metrics) {
        log(&format!("can't start: {error}"));
        end();
        Activity::new(env, &this)?.finish();
    }
    Ok(())
}

fn destroyed(env: &mut Env, this: JObject) -> Result<()> {
    if program(env, &this).is_some() {
        end();
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)] // They are what the activity declares.
fn insets(
    env: &mut Env,
    this: JObject,
    density: jfloat,
    left: jint,
    top: jint,
    right: jint,
    bottom: jint,
    keyboard: jint,
) -> Result<()> {
    if let Some(state) = program(env, &this) {
        let Metrics { width, height, .. } = state.metrics.get();
        let logical = |pixels: jint| pixels as f32 / density;
        state.set_metrics(Metrics {
            safe_area: Insets {
                top: logical(top),
                right: logical(right),
                bottom: logical(bottom),
                left: logical(left),
            },
            keyboard: logical(keyboard),
            ..Metrics::from_pixels(width, height, density)
        });
    }
    Ok(())
}

fn surface(env: &mut Env, this: JObject, new: JObject, width: jint, height: jint) -> Result<()> {
    let Some(state) = program(env, &this) else {
        return Ok(());
    };
    if new.is_null() {
        // A program that draws with a GPU has to stop before this returns.
        if !state.suspended.replace(true) {
            reactor::post(Item::Notice(Notice::Suspended));
        }
        state.surface.take();
        // It can be drawn again, and others need the memory now.
        state.picture.borrow_mut().clear();
        return Ok(());
    }
    state.surface.replace(Surface::new(env, &new));
    state.picture.borrow_mut().invalidate();
    state.update_suspended();
    let old = state.metrics.get();
    state.set_metrics(Metrics {
        safe_area: old.safe_area,
        keyboard: old.keyboard,
        ..Metrics::from_pixels(width.max(0) as u32, height.max(0) as u32, old.scale)
    });
    if let Some(window) = state.any_window() {
        window.request_frame(&state);
    }
    Ok(())
}

fn frame(env: &mut Env, this: JObject, time: jlong, rate: jfloat) -> Result<()> {
    if let Some((state, window)) = window(env, &this) {
        let period = 1000.0 / f64::from(rate.clamp(10.0, 1000.0));
        if time == 0 {
            state.picture.borrow_mut().invalidate();
            window.draw(&state, Window::soon(period));
        } else {
            // This picture is put together with the others in the next period, and shown in the one after.
            window.on_frame(&state, time as f64 / 1e6 + 2.0 * period);
        }
    }
    Ok(())
}

fn started(env: &mut Env, this: JObject, on: jboolean) -> Result<()> {
    if let Some(state) = program(env, &this) {
        state.started.set(on);
        // Coming back, it waits for the surface.
        if !on || state.surface.borrow().is_some() {
            state.update_suspended();
        }
        if let Some(window) = state.any_window() {
            window.change_state(|s| s.hidden = !on);
        }
    }
    Ok(())
}

fn focused(env: &mut Env, this: JObject, on: jboolean) -> Result<()> {
    if let Some((_, window)) = window(env, &this) {
        if !on {
            window.set_modifiers(modifiers(0));
        }
        window.event(Event::Focus(on));
    }
    Ok(())
}

fn low_memory(env: &mut Env, this: JObject) -> Result<()> {
    if program(env, &this).is_some() {
        reactor::post(Item::Notice(Notice::LowMemory));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)] // They are what the activity declares.
fn appearance(
    env: &mut Env,
    _: JObject,
    dark: jboolean,
    reduced_motion: jboolean,
    high_contrast: jboolean,
    accent: jint,
    text_scale: jfloat,
    language: JString,
) -> Result<()> {
    let new = Appearance {
        dark,
        reduced_motion,
        high_contrast,
        language: string(env, &language)?
            .filter(|l| l != "und")
            .unwrap_or_else(|| "en".into()),
        // 0 when there is none. Colors of the system are opaque.
        accent: (accent != 0).then(|| {
            let [_, red, green, blue] = accent.to_be_bytes();
            [red, green, blue]
        }),
        text_scale: event::text_scale(text_scale),
        ..Appearance::default()
    };
    if APPEARANCE.replace(new.clone()) != new && state().is_some() {
        reactor::post(Item::Notice(Notice::Appearance));
    }
    Ok(())
}

fn opened(env: &mut Env, this: JObject, address: JString) -> Result<()> {
    if let (Some(_), Some(address)) = (program(env, &this), string(env, &address)?) {
        reactor::post(Item::Notice(Notice::Open(vec![address])));
    }
    Ok(())
}

fn clipboard(env: &mut Env, this: JObject, request: jint, text: JString) -> Result<()> {
    let text = string(env, &text)?;
    if program(env, &this).is_some() {
        reactor::post(Item::Notice(Notice::Clipboard(
            RequestId(request as u32),
            text,
        )));
    }
    Ok(())
}

fn chosen(env: &mut Env, this: JObject, request: jint, files: JObjectArray<JString>) -> Result<()> {
    let files = paths(env, &files)?;
    if program(env, &this).is_some() {
        reactor::post(Item::Notice(Notice::Dialog(
            RequestId(request as u32),
            files,
        )));
    }
    Ok(())
}

/// Why there is no place, or none if there is one. The numbers are those of `Position.java`.
fn no_location(why: jint) -> Option<NoLocation> {
    Some(match why {
        0 => return None,
        1 => NoLocation::Refused,
        2 => NoLocation::Unsupported,
        _ => NoLocation::Unavailable,
    })
}

fn location_allowed(env: &mut Env, this: JObject, why: jint) -> Result<()> {
    if program(env, &this).is_some() {
        let answer = no_location(why).map_or(Ok(()), Err);
        reactor::post(Item::Notice(Notice::LocationAllowed(answer)));
    }
    Ok(())
}

fn located(
    env: &mut Env,
    this: JObject,
    why: jint,
    latitude: jdouble,
    longitude: jdouble,
    accuracy: jdouble,
    time: jlong,
) -> Result<()> {
    if program(env, &this).is_some() {
        let found = match no_location(why) {
            Some(why) => Some(Err(why)),
            None => Place::checked(latitude, longitude, accuracy, time as f64).map(Ok),
        };
        if let Some(found) = found {
            reactor::post(Item::Notice(Notice::Location(found)));
        }
    }
    Ok(())
}

/// The numbers of events are those of `Notes.java`.
fn notification(env: &mut Env, this: JObject, number: jint, event: jint) -> Result<()> {
    let event = match event {
        0 => NotificationEvent::Shown,
        1 => NotificationEvent::Refused,
        2 => NotificationEvent::Clicked,
        3 => NotificationEvent::Closed,
        -1 => NotificationEvent::Planned,
        -2 => NotificationEvent::Unplanned,
        button => NotificationEvent::Action(button as usize - 4),
    };
    if program(env, &this).is_some() {
        let request = RequestId(number as u32);
        reactor::post(Item::Notice(Notice::Notification(request, event)));
    }
    Ok(())
}

fn place(env: &mut Env, this: JObject, place: JString) -> Result<()> {
    if let (Some(_), Some(place)) = (program(env, &this), string(env, &place)?) {
        reactor::post(Item::Notice(Notice::Place(place)));
    }
    Ok(())
}

fn dragged(
    env: &mut Env,
    this: JObject,
    phase: jint,
    x: jfloat,
    y: jfloat,
    files: JObjectArray<JString>,
    text: JString,
) -> Result<()> {
    let (files, text) = (paths(env, &files)?, string(env, &text)?);
    if let Some((state, window)) = window(env, &this) {
        let scale = state.metrics.get().scale;
        let position = Point::new(x / scale, y / scale);
        window.event(Event::Drop(match phase {
            0 => Drop::Over(position),
            1 => Drop::Left,
            _ => Drop::Dropped {
                position,
                files,
                text,
            },
        }));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)] // They are what the activity declares.
fn pointer(
    env: &mut Env,
    this: JObject,
    phase: jint,
    tool: jint,
    id: jint,
    x: jfloat,
    y: jfloat,
    pressure: jfloat,
    tilt: jfloat,
    orientation: jfloat,
    buttons: jint,
    button: jint,
    meta: jint,
    time: jlong,
) -> Result<()> {
    let Some((state, window)) = window(env, &this) else {
        return Ok(());
    };
    let raw = RawPointer {
        phase,
        tool,
        id,
        x,
        y,
        pressure,
        tilt,
        orientation,
        buttons,
        button,
        meta,
        time: time as f64,
    };
    let mut held = window.buttons.get();
    let pointer = read_pointer(&raw, state.metrics.get().scale, &mut held);
    window.buttons.set(held);
    if pointer.phase == PointerPhase::Down {
        window.text.touched();
    }
    window.set_modifiers(pointer.modifiers);
    window.event(Event::Pointer(pointer));
    Ok(())
}

#[allow(clippy::too_many_arguments)] // They are what the activity declares.
fn scroll(
    env: &mut Env,
    this: JObject,
    dx: jfloat,
    dy: jfloat,
    x: jfloat,
    y: jfloat,
    meta: jint,
    time: jlong,
) -> Result<()> {
    /// The lines that a notch scrolls.
    const LINES: f32 = 3.0;
    if let Some((state, window)) = window(env, &this) {
        let scale = state.metrics.get().scale;
        let modifiers = modifiers(meta);
        window.set_modifiers(modifiers);
        window.event(Event::Wheel(Wheel {
            // Up is positive here.
            delta: Point::new(dx * LINES, -dy * LINES),
            unit: WheelUnit::Lines,
            phase: WheelPhase::Single,
            position: Point::new(x / scale, y / scale),
            modifiers,
            time: time as f64,
        }));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)] // They are what the activity declares.
fn key(
    env: &mut Env,
    this: JObject,
    down: jboolean,
    code: jint,
    scan: jint,
    typed: JString,
    own: JString,
    plain: JString,
    dead: jboolean,
    meta: jint,
    repeat: jboolean,
    time: jlong,
) -> Result<jboolean> {
    let text = |text: &JString| Ok::<_, Error>(string(env, text)?.unwrap_or_default());
    let (typed, own, plain) = (text(&typed)?, text(&own)?, text(&plain)?);
    let Some((_, window)) = window(env, &this) else {
        return Ok(false);
    };
    let raw = RawKey {
        down,
        code,
        scan,
        typed: &typed,
        own: &own,
        plain: &plain,
        dead,
        meta,
        repeat,
        time: time as f64,
    };
    let Some(key) = read_key(&raw) else {
        return Ok(false);
    };
    let is_modifier = matches!(
        key.named,
        NamedKey::Shift
            | NamedKey::Control
            | NamedKey::Alt
            | NamedKey::AltGraph
            | NamedKey::Meta
            | NamedKey::CapsLock
    );
    if down && !is_modifier {
        // The input method doesn't want it, so what was being composed stays as it is, and the key comes after it.
        window.text.finish(|event| window.event(Event::Ime(event)));
        window.text.typed();
    }
    window.set_modifiers(key.modifiers);
    window.event(Event::Key(key));
    Ok(true)
}

/// Changes the text field, and tells the program.
fn edit(env: &Env, this: &JObject, change: impl FnOnce(&Window, &dyn Fn(Ime))) {
    if let Some((_, window)) = window(env, this) {
        change(&window, &|event| window.event(Event::Ime(event)));
    }
}

fn commit(env: &mut Env, this: JObject, text: JString, caret: jint) -> Result<()> {
    let text = string(env, &text)?.unwrap_or_default();
    edit(env, &this, |window, tell| {
        window.text.commit(&text, caret, tell)
    });
    Ok(())
}

fn compose(env: &mut Env, this: JObject, text: JString, caret: jint) -> Result<()> {
    let text = string(env, &text)?.unwrap_or_default();
    edit(env, &this, |window, tell| {
        window.text.compose(&text, caret, tell)
    });
    Ok(())
}

fn compose_range(env: &mut Env, this: JObject, start: jint, end: jint) -> Result<()> {
    edit(env, &this, |window, tell| {
        window.text.compose_range(start, end, tell)
    });
    Ok(())
}

fn finish_composing(env: &mut Env, this: JObject) -> Result<()> {
    edit(env, &this, |window, tell| window.text.finish(tell));
    Ok(())
}

fn delete_around(env: &mut Env, this: JObject, before: jint, after: jint) -> Result<()> {
    edit(env, &this, |window, tell| {
        window.text.delete_around(before, after, tell)
    });
    Ok(())
}

fn select(env: &mut Env, this: JObject, start: jint, end: jint) -> Result<()> {
    edit(env, &this, |window, tell| {
        window.text.select(start, end, tell)
    });
    Ok(())
}

fn field_text<'local>(env: &mut Env<'local>, this: JObject<'local>) -> Result<JString<'local>> {
    let text = window(env, &this).and_then(|(_, w)| w.text.read(Field::document));
    env.new_string(text.unwrap_or_default())
}

fn field_range(env: &mut Env, this: JObject, composing: jboolean) -> Result<jlong> {
    let range = window(env, &this).and_then(|(_, window)| {
        window
            .text
            .read(|f| {
                if composing {
                    f.marked()
                } else {
                    Some(f.selected())
                }
            })
            .flatten()
    });
    Ok(range.map_or(-1, |r| (r.start as jlong) << 32 | r.end as jlong))
}

#[cfg(feature = "accessibility")]
fn node_info<'local>(
    env: &mut Env<'local>,
    this: JObject<'local>,
    host: JObject<'local>,
    id: jint,
) -> Result<JObject<'local>> {
    let Some((_, window)) = window(env, &this) else {
        return Ok(JObject::null());
    };
    let mut adapter = window.adapter.borrow_mut();
    adapter.create_accessibility_node_info(&mut window.activation(), env, &host, id)
}

#[cfg(feature = "accessibility")]
fn node_focus<'local>(
    env: &mut Env<'local>,
    this: JObject<'local>,
    host: JObject<'local>,
    kind: jint,
) -> Result<JObject<'local>> {
    let Some((_, window)) = window(env, &this) else {
        return Ok(JObject::null());
    };
    let mut adapter = window.adapter.borrow_mut();
    adapter.find_focus(&mut window.activation(), env, &host, kind)
}

#[cfg(feature = "accessibility")]
fn node_action(
    env: &mut Env,
    this: JObject,
    _host: JObject,
    id: jint,
    action: jint,
    arguments: JObject,
) -> Result<jboolean> {
    let Some((state, window)) = window(env, &this) else {
        return Ok(false);
    };
    let Some(action) = accesskit_android::PlatformAction::from_java(env, action, &arguments)?
    else {
        return Ok(false);
    };
    let events = window.adapter.borrow_mut().perform_action(
        &mut super::window::Actions(window.id),
        id,
        &action,
    );
    let done = events.is_some();
    if let Some(events) = events {
        state.activity.raise(events);
    }
    reactor::drain();
    Ok(done)
}

#[cfg(feature = "accessibility")]
fn node_hover(
    env: &mut Env,
    this: JObject,
    _host: JObject,
    action: jint,
    x: jfloat,
    y: jfloat,
) -> Result<jboolean> {
    let Some((state, window)) = window(env, &this) else {
        return Ok(false);
    };
    let events = window
        .adapter
        .borrow_mut()
        .on_hover_event(&mut window.activation(), action, x, y);
    let done = events.is_some();
    if let Some(events) = events {
        state.activity.raise(events);
    }
    Ok(done)
}

#[cfg(not(feature = "accessibility"))]
fn node_info<'local>(
    _: &mut Env<'local>,
    _: JObject<'local>,
    _: JObject<'local>,
    _: jint,
) -> Result<JObject<'local>> {
    Ok(JObject::null())
}

#[cfg(not(feature = "accessibility"))]
fn node_focus<'local>(
    _: &mut Env<'local>,
    _: JObject<'local>,
    _: JObject<'local>,
    _: jint,
) -> Result<JObject<'local>> {
    Ok(JObject::null())
}

#[cfg(not(feature = "accessibility"))]
fn node_action(
    _: &mut Env,
    _: JObject,
    _: JObject,
    _: jint,
    _: jint,
    _: JObject,
) -> Result<jboolean> {
    Ok(false)
}

#[cfg(not(feature = "accessibility"))]
fn node_hover(
    _: &mut Env,
    _: JObject,
    _: JObject,
    _: jint,
    _: jfloat,
    _: jfloat,
) -> Result<jboolean> {
    Ok(false)
}
