//! Android gives gamepads as events of the window in front: `android/java/dev/mosaic/Gamepads.java`, which has to be in the program's package.

use std::collections::BTreeMap;
use std::ffi::{CString, c_char, c_int, c_void};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};

use jni::errors::{Result, ThrowRuntimeExAndDefault};
use jni::objects::{JClass, JClassLoader, JObject, JString};
use jni::refs::Global;
use jni::sys::{jboolean, jfloat, jint, jlong};
use jni::{Env, EnvUnowned, JavaVM, NativeMethod, jni_sig, jni_str};

use crate::kinds::kind_of;
use crate::shared::{Desk, Pad};
use crate::tables::{Hand, place_of_key};
use crate::{Axes, News};

/// `dev.mosaic.Gamepads`.
static CLASS: OnceLock<Global<JClass<'static>>> = OnceLock::new();

struct Known {
    pads: BTreeMap<u64, (Pad, Hand)>,
    /// Who wants to know.
    desks: Vec<Weak<Desk>>,
}

static KNOWN: Mutex<Known> = Mutex::new(Known {
    pads: BTreeMap::new(),
    desks: Vec::new(),
});

fn known() -> MutexGuard<'static, Known> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Tells everybody, who may ask at once. True if somebody wants to know.
fn tell(what: impl Fn(&Desk)) -> bool {
    let desks: Vec<_> = known().desks.iter().filter_map(Weak::upgrade).collect();
    let mut is_wanted = false;
    for desk in desks {
        what(&desk);
        is_wanted |= desk.goes_on();
    }
    is_wanted
}

/// Changes how one is held.
fn change(id: jint, f: impl FnOnce(&mut Hand)) -> bool {
    let id = id as u64;
    let axes: Axes = {
        let mut known = known();
        let Some((pad, hand)) = known.pads.get_mut(&id) else {
            return false;
        };
        f(hand);
        pad.axes = hand.axes();
        pad.axes
    };
    tell(|desk| desk.moved(id, axes))
}

fn found() {
    let pads = known().pads.clone();
    let here: BTreeMap<_, _> = pads.into_iter().map(|(id, (pad, _))| (id, pad)).collect();
    tell(|desk| desk.found(here.clone()));
}

// Java calls these on the main thread.

extern "system" fn came<'l>(
    mut env: EnvUnowned<'l>,
    _: JClass<'l>,
    id: jint,
    maker: jint,
    name: JString<'l>,
    can_rumble: jboolean,
    has_triggers: jboolean,
) {
    env.with_env(|env| -> Result<()> {
        let name = name.try_to_string(env)?;
        let pad = Pad {
            kind: kind_of(maker as u16, &name),
            name,
            can_rumble,
            axes: Axes::default(),
        };
        let hand = Hand::new(has_triggers);
        known().pads.insert(id as u64, (pad, hand));
        found();
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

extern "system" fn gone(_: *mut c_void, _: *mut c_void, id: jint) {
    known().pads.remove(&(id as u64));
    found();
}

extern "system" fn looked(_: *mut c_void, _: *mut c_void) {
    found();
}

extern "system" fn key(
    _: *mut c_void,
    _: *mut c_void,
    id: jint,
    code: jint,
    is_down: jboolean,
) -> jboolean {
    // What isn't on a gamepad goes where all keys go.
    place_of_key(code).is_some_and(|place| change(id, |hand| hand.press(place, is_down)))
}

extern "system" fn moved(
    _: *mut c_void,
    _: *mut c_void,
    id: jint,
    x: jfloat,
    y: jfloat,
    right_x: jfloat,
    right_y: jfloat,
    left: jfloat,
    right: jfloat,
    across: jfloat,
    along: jfloat,
) -> jboolean {
    change(id, |hand| {
        hand.sticks = [x, y, right_x, right_y].map(f64::from);
        hand.pulled = [left, right].map(f64::from);
        hand.cross = [across, along];
    })
}

/// The program, which knows its own classes. A thread of a library doesn't.
fn program<'l>(env: &mut Env<'l>) -> Result<JObject<'l>> {
    env.call_static_method(
        jni_str!("android/app/ActivityThread"),
        jni_str!("currentApplication"),
        jni_sig!(() -> android.app.Application),
        &[],
    )?
    .l()
}

fn class(env: &mut Env) -> Result<&'static Global<JClass<'static>>> {
    if let Some(class) = CLASS.get() {
        return Ok(class);
    }
    let program = program(env)?;
    let loader = env
        .call_method(
            &program,
            jni_str!("getClassLoader"),
            jni_sig!(() -> JClassLoader),
            &[],
        )?
        .l()?;
    let loader = env.cast_local::<JClassLoader>(loader)?;
    let name = env.new_string("dev.mosaic.Gamepads")?;
    let class = JClass::for_name_with_loader(env, name, true, &loader)?;
    // SAFETY: the class declares them as static methods with these parameters, and the first two are what every such function gets.
    unsafe {
        let methods = [
            NativeMethod::from_raw_parts(
                jni_str!("came"),
                jni_str!("(IILjava/lang/String;ZZ)V"),
                came as *mut c_void,
            ),
            NativeMethod::from_raw_parts(jni_str!("gone"), jni_str!("(I)V"), gone as *mut c_void),
            NativeMethod::from_raw_parts(
                jni_str!("looked"),
                jni_str!("()V"),
                looked as *mut c_void,
            ),
            NativeMethod::from_raw_parts(jni_str!("key"), jni_str!("(IIZ)Z"), key as *mut c_void),
            NativeMethod::from_raw_parts(
                jni_str!("moved"),
                jni_str!("(IFFFFFFFF)Z"),
                moved as *mut c_void,
            ),
        ];
        env.register_native_methods(&class, &methods)?;
    }
    let class = env.new_global_ref(class)?;
    Ok(CLASS.get_or_init(|| class))
}

/// Calls something in Java. What it throws ends in the log.
fn java<R>(call: impl FnOnce(&mut Env) -> Result<R>) -> Option<R> {
    let result = JavaVM::singleton().and_then(|vm| vm.attach_current_thread(call));
    result
        .inspect_err(|error| log(&format!("no gamepads: {error}")))
        .ok()
}

/// A line for developers.
fn log(line: &str) {
    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }
    const WARNING: c_int = 5;
    let line = CString::new(line.replace('\0', "")).unwrap_or_default();
    // SAFETY: both end with 0.
    unsafe { __android_log_write(WARNING, c"mosaic".as_ptr(), line.as_ptr()) };
}

/// Shakes those that are asked for.
#[derive(Default)]
pub(crate) struct Bell;

impl Bell {
    #[allow(clippy::unused_self, reason = "as on other systems")]
    pub fn ring(&self) {
        let desks: Vec<_> = known().desks.iter().filter_map(Weak::upgrade).collect();
        for shake in desks.iter().flat_map(|desk| desk.shakes()) {
            // Android has one number for both motors.
            let force = shake.strong.max(shake.weak).clamp(0.0, 1.0);
            let (time, force) = (shake.ms.max(0.0) as jlong, (force * 255.0).round() as jint);
            java(|env| {
                let class = class(env)?;
                env.call_static_method(
                    class,
                    jni_str!("shake"),
                    jni_sig!((id: jint, time: jlong, force: jint) -> void),
                    &[(shake.device as jint).into(), time.into(), force.into()],
                )?;
                Ok(())
            });
        }
    }
}

pub(crate) fn begin(desk: &Arc<Desk>) {
    {
        let mut known = known();
        (known.desks).retain(|other| {
            other
                .upgrade()
                .is_some_and(|other| !Arc::ptr_eq(&other, desk))
        });
        known.desks.push(Arc::downgrade(desk));
    }
    let started = java(|env| {
        let program = program(env)?;
        let class = class(env)?;
        env.call_static_method(
            class,
            jni_str!("start"),
            jni_sig!((app: android.app.Application) -> void),
            &[(&program).into()],
        )?;
        Ok(())
    });
    if started.is_none() {
        // A library for other programs doesn't bring the class along.
        desk.failed(News::Unsupported);
    }
}
