//! Services of Android, which are written in Java: `android/java/dev/mosaic/Services.java`, which has to be in the program's package. The files beside
//! it are only there for programs that use them. The Java of the shell starts the program, and this connects both with the C program. A library for
//! other programs has the classes in a package of its own.

#[cfg(any(feature = "desktop", feature = "embed"))]
use std::ffi::c_void;
use std::ffi::{CString, c_char, c_int};
use std::path::PathBuf;
use std::sync::OnceLock;

#[cfg(any(feature = "desktop", feature = "embed"))]
use jni::EnvUnowned;
use jni::errors::Result;
#[cfg(any(feature = "desktop", feature = "embed"))]
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JByteArray, JClass, JIntArray, JObject, JObjectArray, JString};
use jni::refs::Global;
use jni::{Env, JavaVM, jni_sig, jni_str};

use mosaic_abi::Spoken;

use super::http::{Call, Reply};
use crate::ops::HttpProblem;
#[cfg(feature = "desktop")]
use crate::ops::{Answer, Arrival, Sharing, Ticket, arrive};

#[cfg(feature = "desktop")]
unsafe extern "C" {
    /// The one of the program, which calls `mos_main`.
    fn main(argc: c_int, argv: *const *const c_char) -> c_int;
}

/// `dev.mosaic.Services`. Threads of the library couldn't find it: they don't know the classes of the program.
static CLASS: OnceLock<Global<JClass<'static>>> = OnceLock::new();

/// Called by the activity on the main thread.
#[cfg(feature = "desktop")]
#[unsafe(no_mangle)]
extern "system" fn Java_dev_mosaic_MosaicActivity_main(env: *mut c_void, class: *mut c_void) {
    fn start() {
        let arguments = [std::ptr::null()];
        // SAFETY: the program has this function, and it isn't running.
        unsafe { main(0, arguments.as_ptr()) };
    }
    // SAFETY: the environment is the one of this call.
    let mut own = unsafe { EnvUnowned::from_raw(env.cast()) };
    own.with_env(|env| -> Result<()> {
        let services = env.find_class(jni_str!("dev/mosaic/Services"))?;
        introduce(env, services)
    })
    .resolve::<ThrowRuntimeExAndDefault>();
    // SAFETY: the activity declares it as a static native method without arguments.
    unsafe { mosaic_shell::android_start(env, class, start) }
}

/// Called when Java loads a library for other programs: see `java.h`.
#[cfg(feature = "embed")]
#[unsafe(no_mangle)]
extern "C" fn mos_library_java(env: *mut c_void, services: *mut c_void) {
    // SAFETY: the environment is the one of this call.
    let mut own = unsafe { EnvUnowned::from_raw(env.cast()) };
    own.with_env(|env| -> Result<()> {
        // SAFETY: it is a reference to a class, which the caller keeps as long as this runs.
        let services = unsafe { JClass::from_raw(env, services.cast()) };
        introduce(env, services)
    })
    .resolve::<ThrowRuntimeExAndDefault>();
}

/// Gets to know the class with the services, and lets it get to know the program.
#[cfg(any(feature = "desktop", feature = "embed"))]
fn introduce(env: &mut Env, services: JClass) -> Result<()> {
    if CLASS.get().is_none() {
        env.call_static_method(&services, jni_str!("start"), jni_sig!(() -> void), &[])?;
        let _ = CLASS.set(env.new_global_ref(services)?);
    }
    Ok(())
}

/// Calls something in Java. What it throws ends in the log.
pub(super) fn java<R>(call: impl FnOnce(&mut Env, &JClass) -> Result<R>) -> Option<R> {
    let class = CLASS.get()?;
    let result =
        JavaVM::singleton().and_then(|vm| vm.attach_current_thread(|env| call(env, class)));
    result
        .inspect_err(|error| log(&format!("a service failed: {error}")))
        .ok()
}

/// A class that only some programs have in their package. `mosaic_bundle` has the list, and `Uses` in `mosaic_tools` says who needs which.
struct Part(&'static str, OnceLock<Global<JClass<'static>>>);

#[cfg(any(feature = "microphone", feature = "camera"))]
static ASKING: Part = Part("Asking", OnceLock::new());
static MESSAGES: Part = Part("Messages", OnceLock::new());
static VOICE: Part = Part("Voice", OnceLock::new());
static WEB: Part = Part("Web", OnceLock::new());

impl Part {
    fn java<R>(&self, call: impl FnOnce(&mut Env, &JClass) -> Result<R>) -> Option<R> {
        java(|env, services| {
            if let Some(class) = self.1.get() {
                return call(env, class);
            }
            let name = env.new_string(self.0)?;
            let signature = jni_sig!((name: JString) -> java.lang.Class);
            let arguments = [(&name).into()];
            let class =
                env.call_static_method(services, jni_str!("part"), signature, &arguments)?;
            let class = env.cast_local::<JClass>(class.l()?)?;
            let class = env.new_global_ref(class)?;
            call(env, self.1.get_or_init(|| class))
        })
    }
}

/// A line for developers.
pub(crate) fn log(line: &str) {
    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }
    const INFO: c_int = 4;
    let line = CString::new(line.replace('\0', "")).unwrap_or_default();
    // SAFETY: both end with 0.
    unsafe { __android_log_write(INFO, c"mosaic".as_ptr(), line.as_ptr()) };
}

pub(crate) fn files_folder() -> Option<PathBuf> {
    java(|env, class| {
        let path = env
            .call_static_method(class, jni_str!("files"), jni_sig!(() -> JString), &[])?
            .l()?;
        let path = env.cast_local::<JString>(path)?;
        Ok(path.try_to_string(env)?.into())
    })
}

pub(crate) fn ask() -> bool {
    MESSAGES
        .java(|env, class| {
            env.call_static_method(class, jni_str!("ask"), jni_sig!(() -> jboolean), &[])?
                .z()
        })
        .unwrap_or(false)
}

/// Whether the program may use the microphone. It asks the person and waits for the answer. Somebody who has said no once reads the `reason` before.
#[cfg(feature = "microphone")]
pub(crate) fn ask_to_record(reason: &str) -> bool {
    ask_with_reason(jni_str!("askToRecord"), reason)
}

/// The same for the camera.
#[cfg(feature = "camera")]
pub(crate) fn ask_to_see(reason: &str) -> bool {
    ask_with_reason(jni_str!("askToSee"), reason)
}

/// By how many quarters the screen is turned, as `Surface` counts them.
#[cfg(feature = "camera")]
pub(crate) fn turned() -> u8 {
    ASKING
        .java(|env, class| {
            env.call_static_method(class, jni_str!("turned"), jni_sig!(() -> jint), &[])?
                .i()
        })
        .map_or(0, |quarters| (quarters & 3) as u8)
}

#[cfg(any(feature = "microphone", feature = "camera"))]
fn ask_with_reason(method: &jni::strings::JNIStr, reason: &str) -> bool {
    ASKING
        .java(|env, class| {
            let reason = env.new_string(reason)?;
            env.call_static_method(
                class,
                method,
                jni_sig!((reason: JString) -> jboolean),
                &[(&reason).into()],
            )?
            .z()
        })
        .unwrap_or(false)
}

/// Reads a text aloud, until it is over or stopped. On a thread that has time.
pub(super) fn speak(text: &str, language: &str, stop: &mosaic_speech::Stop) -> Spoken {
    let begun = VOICE.java(|env, class| {
        let (text, language) = (env.new_string(text)?, env.new_string(language)?);
        env.call_static_method(
            class,
            jni_str!("speak"),
            jni_sig!((text: JString, language: JString) -> jint),
            &[(&text).into(), (&language).into()],
        )?
        .i()
    });
    let number = match begun {
        Some(number) if number < 0 => number,
        other => return of_java(other),
    };
    loop {
        if stop.is_set() {
            VOICE.java(|env, class| {
                env.call_static_method(
                    class,
                    jni_str!("hush"),
                    jni_sig!((number: jint) -> void),
                    &[number.into()],
                )?;
                Ok(())
            });
            return Spoken::Done;
        }
        let how = VOICE.java(|env, class| {
            env.call_static_method(
                class,
                jni_str!("spoken"),
                jni_sig!((number: jint) -> jint),
                &[number.into()],
            )?
            .i()
        });
        if how != Some(-1) {
            return of_java(how);
        }
        std::thread::sleep(mosaic_speech::PAUSE);
    }
}

fn of_java(how: Option<i32>) -> Spoken {
    how.and_then(|how| Spoken::from_u8(how.try_into().ok()?))
        .unwrap_or(Spoken::Failed)
}

/// A file that comes with the program. It isn't in a folder: it is still in the package.
pub(crate) fn read_asset(name: &str) -> Option<Vec<u8>> {
    java(|env, class| {
        let name = env.new_string(name)?;
        let found = env
            .call_static_method(
                class,
                jni_str!("asset"),
                jni_sig!((name: JString) -> jbyte[]),
                &[(&name).into()],
            )?
            .l()?;
        if found.is_null() {
            return Ok(None);
        }
        let bytes = env.cast_local::<JByteArray>(found)?;
        env.convert_byte_array(bytes).map(Some)
    })
    .flatten()
}

pub(crate) fn notify(_: &str, title: &str, text: &str) -> bool {
    MESSAGES
        .java(|env, class| {
            let (title, text) = (env.new_string(title)?, env.new_string(text)?);
            env.call_static_method(
                class,
                jni_str!("show"),
                jni_sig!((title: JString, text: JString) -> jboolean),
                &[(&title).into(), (&text).into()],
            )?
            .z()
        })
        .unwrap_or(false)
}

#[cfg(feature = "desktop")]
pub(crate) fn share(ticket: Ticket, title: &str, text: &str, url: &str) -> bool {
    let is_open = java(|env, class| {
        let title = env.new_string(title)?;
        let (text, url) = (env.new_string(text)?, env.new_string(url)?);
        env.call_static_method(
            class,
            jni_str!("share"),
            jni_sig!((title: JString, text: JString, url: JString) -> jboolean),
            &[(&title).into(), (&text).into(), (&url).into()],
        )?
        .z()
    })
    .unwrap_or(false);
    if is_open {
        // What becomes of it isn't told.
        arrive(Arrival::Answer(ticket, Answer::Shared(Sharing::Shared)));
    }
    is_open
}

/// What Java has thrown, as a problem of a request.
fn problem(env: &mut Env, class: &JClass) -> Result<HttpProblem> {
    let Some(error) = env.exception_occurred() else {
        return Ok(HttpProblem::Failed("Java isn't there".to_owned()));
    };
    env.exception_clear();
    let kind = env
        .call_static_method(
            class,
            jni_str!("kind"),
            jni_sig!((error: java.lang.Throwable) -> jint),
            &[(&error).into()],
        )?
        .i()?;
    let text = env
        .call_method(&error, jni_str!("toString"), jni_sig!(() -> JString), &[])?
        .l()?;
    let text = env.cast_local::<JString>(text)?.try_to_string(env)?;
    Ok(match kind {
        0 => HttpProblem::Offline,
        1 => HttpProblem::Timeout,
        _ => HttpProblem::Failed(text),
    })
}

fn request<'a>(env: &mut Env<'a>, class: &JClass, call: &Call, number: i32) -> Result<JObject<'a>> {
    let url = env.new_string(&call.url)?;
    let method = env.new_string(call.method)?;
    let headers = env.new_object_array(
        call.headers.len() as i32 * 2,
        jni_str!("java/lang/String"),
        JObject::null(),
    )?;
    let words = call.headers.iter().flat_map(|(name, value)| [name, value]);
    for (at, word) in words.enumerate() {
        let word = env.new_string(word)?;
        headers.set_element(env, at, &word)?;
        env.delete_local_ref(word);
    }
    let body = env.byte_array_from_slice(&call.body)?;
    let timeout = call.timeout.clamp(1.0, 1e9) as i32;
    let redirects: jni::sys::jboolean = call.redirects;
    env.call_static_method(
        class,
        jni_str!("send"),
        jni_sig!((url: JString, method: JString, headers: [JString], body: [jbyte], timeout: jint, redirects: jboolean, most: jint, number: jint) -> [java.lang.Object]),
        &[
            (&url).into(),
            (&method).into(),
            (&headers).into(),
            (&body).into(),
            timeout.into(),
            redirects.into(),
            i32::try_from(call.most).unwrap_or(i32::MAX).into(),
            number.into(),
        ],
    )?
    .l()
}

fn read(env: &mut Env, answer: JObject) -> Result<Reply> {
    let answer = env.cast_local::<JObjectArray<JObject>>(answer)?;
    let status = answer.get_element(env, 0)?;
    let status = env.cast_local::<JIntArray>(status)?;
    let mut number = [0];
    status.get_region(env, 0, &mut number)?;
    let words = answer.get_element(env, 1)?;
    let words = env.cast_local::<JObjectArray<JString>>(words)?;
    let mut headers = Vec::new();
    for at in 0..words.len(env)? / 2 {
        let (name, value) = (
            words.get_element(env, at * 2)?,
            words.get_element(env, at * 2 + 1)?,
        );
        headers.push((name.try_to_string(env)?, value.try_to_string(env)?));
        env.delete_local_ref(name);
        env.delete_local_ref(value);
    }
    let body = answer.get_element(env, 2)?;
    let body = env.cast_local::<JByteArray>(body)?;
    let url = answer.get_element(env, 3)?;
    let url = env.cast_local::<JString>(url)?;
    Ok(Reply {
        status: number[0],
        headers,
        body: env.convert_byte_array(body)?,
        url: url.try_to_string(env)?,
    })
}

fn no_java<T>() -> std::result::Result<T, HttpProblem> {
    Err(HttpProblem::Failed("Java isn't there".to_owned()))
}

/// With a number of [`begin`], the body isn't in the reply: [`next`] gives it. Otherwise 0.
pub(super) fn send(call: &Call, number: i32) -> std::result::Result<Reply, HttpProblem> {
    let result = WEB.java(|env, class| match request(env, class, call, number) {
        Ok(answer) => read(env, answer).map(Ok),
        Err(_) => problem(env, class).map(Err),
    });
    result.unwrap_or_else(no_java)
}

/// The number for an answer in parts.
pub(super) fn begin() -> std::result::Result<i32, HttpProblem> {
    let number = WEB.java(|env, class| {
        env.call_static_method(class, jni_str!("begin"), jni_sig!(() -> jint), &[])?
            .i()
    });
    number.map_or_else(no_java, Ok)
}

/// How many bytes of the body have left that goes with this number.
pub(super) fn sent(number: i32) -> u64 {
    let count = WEB.java(|env, class| {
        env.call_static_method(
            class,
            jni_str!("sent"),
            jni_sig!((number: jint) -> jint),
            &[number.into()],
        )?
        .i()
    });
    count.map_or(0, |count| count.max(0) as u64)
}

/// Waits for more of an answer. Nothing at its end.
pub(super) fn next(number: i32) -> std::result::Result<Vec<u8>, HttpProblem> {
    let result = WEB.java(|env, class| {
        let part = env.call_static_method(
            class,
            jni_str!("next"),
            jni_sig!((number: jint) -> [jbyte]),
            &[number.into()],
        );
        let Ok(part) = part else {
            return problem(env, class).map(Err);
        };
        let part = env.cast_local::<JByteArray>(part.l()?)?;
        env.convert_byte_array(part).map(Ok)
    });
    result.unwrap_or_else(no_java)
}

/// Ends an answer in parts, also while another thread waits for something of it.
pub(super) fn close(number: i32) {
    WEB.java(|env, class| {
        env.call_static_method(
            class,
            jni_str!("close"),
            jni_sig!((number: jint) -> void),
            &[number.into()],
        )?;
        Ok(())
    });
}
