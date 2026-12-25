//! `MediaSession`, the notification of a player and the sound that programs share, all written in Java:
//! `android/java/dev/mosaic/Media.java`, which has to be in the program's package.

use std::ffi::{CString, c_char, c_int, c_void};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use jni::errors::Result;
use jni::objects::{JByteArray, JClass, JClassLoader, JObject};
use jni::refs::Global;
use jni::sys::{jdouble, jint, jlong};
use jni::{Env, JavaVM, NativeMethod, jni_sig, jni_str};

use super::{Ask, Changed, Panel, Shown, Wish};

/// `dev.mosaic.Media`.
static CLASS: OnceLock<Global<JClass<'static>>> = OnceLock::new();

/// Who hears of what is asked for, by the number that Java has.
static ASKS: Mutex<Vec<(i64, Ask)>> = Mutex::new(Vec::new());

/// Called by Java on the main thread.
extern "system" fn asked(_: *mut c_void, _: *mut c_void, id: jlong, what: jint, value: jdouble) {
    let ask = {
        let asks = ASKS.lock().unwrap_or_else(PoisonError::into_inner);
        asks.iter()
            .find(|(own, _)| *own == id)
            .map(|(_, ask)| Arc::clone(ask))
    };
    if let (Some(ask), Some(wish)) = (ask, wish(what, value)) {
        ask(wish);
    }
}

/// The same numbers as in `Media.java`.
fn wish(what: i32, value: f64) -> Option<Wish> {
    Some(match what {
        0 => Wish::Resume,
        1 => Wish::Pause,
        2 => Wish::Stop,
        3 => Wish::Next,
        4 => Wish::Previous,
        5 => Wish::Seek(Duration::try_from_secs_f64(value).unwrap_or_default()),
        6 => Wish::Skip(value),
        _ => return None,
    })
}

/// Finds the class. A thread of a library doesn't know the classes of the program, but the program does.
fn class(env: &mut Env) -> Result<&'static Global<JClass<'static>>> {
    if let Some(class) = CLASS.get() {
        return Ok(class);
    }
    let program = env
        .call_static_method(
            jni_str!("android/app/ActivityThread"),
            jni_str!("currentApplication"),
            jni_sig!(() -> android.app.Application),
            &[],
        )?
        .l()?;
    let loader = env
        .call_method(
            &program,
            jni_str!("getClassLoader"),
            jni_sig!(() -> JClassLoader),
            &[],
        )?
        .l()?;
    let loader = env.cast_local::<JClassLoader>(loader)?;
    let name = env.new_string("dev.mosaic.Media")?;
    let class = JClass::for_name_with_loader(env, name, true, &loader)?;
    // SAFETY: the class declares it as a static method with these parameters, and the first two are what every such function
    // gets.
    unsafe {
        let asked = NativeMethod::from_raw_parts(
            jni_str!("asked"),
            jni_str!("(JID)V"),
            asked as *mut c_void,
        );
        env.register_native_methods(&class, &[asked])?;
    }
    let class = env.new_global_ref(class)?;
    Ok(CLASS.get_or_init(|| class))
}

/// Calls something in Java. What it throws ends in the log.
fn java<R>(call: impl FnOnce(&mut Env) -> Result<R>) -> Option<R> {
    let result = JavaVM::singleton().and_then(|vm| vm.attach_current_thread(call));
    result
        .inspect_err(|error| log(&format!("the controls of a player failed: {error}")))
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

/// The session of one player. There is nothing in Java while nothing is shown.
pub(super) struct Session {
    ask: Ask,
    made: Option<(i64, Global<JObject<'static>>)>,
}

impl Session {
    pub fn new(ask: Ask) -> Self {
        Self { ask, made: None }
    }

    /// Makes the one of Java, if it isn't there.
    fn make(&mut self) -> Option<&Global<JObject<'static>>> {
        if self.made.is_none() {
            let id = {
                let mut asks = ASKS.lock().unwrap_or_else(PoisonError::into_inner);
                let id = asks.iter().map(|(id, _)| id + 1).max().unwrap_or(1);
                asks.push((id, Arc::clone(&self.ask)));
                id
            };
            let made = java(|env| {
                let class = class(env)?;
                let made = env.new_object(class, jni_sig!((id: jlong) -> void), &[id.into()])?;
                env.new_global_ref(made)
            });
            match made {
                Some(made) => self.made = Some((id, made)),
                None => forget(id),
            }
        }
        self.made.as_ref().map(|(_, made)| made)
    }
}

fn forget(id: i64) {
    let mut asks = ASKS.lock().unwrap_or_else(PoisonError::into_inner);
    asks.retain(|(own, _)| *own != id);
}

impl Panel for Session {
    fn show(&mut self, shown: &Shown, changed: Changed) {
        /// The same as in `Media.java`.
        const RUNS: i32 = 1;
        const HAS_NEXT: i32 = 2;
        const HAS_PREVIOUS: i32 = 4;
        let is_new = self.made.is_none();
        let Some(made) = self.make() else {
            return;
        };
        let facts = [
            (shown.is_running, RUNS),
            (shown.has_next, HAS_NEXT),
            (shown.has_previous, HAS_PREVIOUS),
        ];
        let facts: i32 = facts.iter().filter(|(is, _)| *is).map(|(_, bit)| bit).sum();
        let millis = |time: Duration| i64::try_from(time.as_millis()).unwrap_or(i64::MAX);
        java(|env| {
            if changed.cover && !(is_new && shown.cover.is_none()) {
                let bytes = match &shown.cover {
                    Some(cover) => env.byte_array_from_slice(cover)?,
                    None => JByteArray::null(),
                };
                env.call_method(
                    made,
                    jni_str!("cover"),
                    jni_sig!((bytes: [jbyte]) -> void),
                    &[(&bytes).into()],
                )?;
            }
            let title = env.new_string(&shown.title)?;
            let by = env.new_string(&shown.by)?;
            let album = env.new_string(&shown.album)?;
            env.call_method(
                made,
                jni_str!("show"),
                jni_sig!((
                    title: JString,
                    by: JString,
                    album: JString,
                    length: jlong,
                    position: jlong,
                    speed: jfloat,
                    facts: jint
                ) -> void),
                &[
                    (&title).into(),
                    (&by).into(),
                    (&album).into(),
                    shown.length.map_or(-1, millis).into(),
                    millis(shown.position).into(),
                    (shown.speed as f32).into(),
                    facts.into(),
                ],
            )?;
            Ok(())
        });
    }

    fn hide(&mut self) {
        if let Some((id, made)) = self.made.take() {
            forget(id);
            java(|env| {
                env.call_method(&made, jni_str!("close"), jni_sig!(() -> void), &[])?;
                Ok(())
            });
        }
    }
}
