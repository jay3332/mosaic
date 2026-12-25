//! The clipboard in several forms at once, with `Clipboard.java`.
//!
//! Text and HTML are on it as they are. Whoever pastes something else asks the provider in there, which calls [`write`] on a thread of its own. What
//! others have copied is read on a thread, too, because they may take long. The system tells the user when a program reads that, but not when it only
//! looks at the types.

use std::ffi::c_int;
use std::io;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use jni::errors::Result;
use jni::objects::{JClass, JLongArray, JObject, JObjectArray, JString};
use jni::refs::Global;
use jni::sys::{jboolean, jint};
use jni::{Env, JavaVM, NativeMethod, jni_sig, jni_str, native_method};

use super::activity::strings;
use super::natives::{paths, string};
use super::{State, log};
use crate::clipboard::{Content, Form, MAX_BYTES, Offer, Source, forms_of, is_png};
use crate::event::{Notice, RequestId};
use crate::reactor::{self, Item};

const TEXT: &str = "text/plain";
const HTML: &str = "text/html";
const PNG: &str = "image/png";
/// That there are addresses, which usually lead to files.
const FILES: &str = "text/uri-list";

/// Begins the name of a type that is only there to know our own again.
const MARK: &str = "application/x-mosaic-copy-";

/// How long another program may do nothing, and how long it may take for all of it.
const PATIENCE: Duration = Duration::from_secs(20);
const LONGEST: Duration = Duration::from_secs(120);

/// What we have there.
struct Offered {
    number: u32,
    mark: String,
    offers: Arc<Vec<Offer>>,
    /// Which of these are made when somebody asks for them.
    promised: Vec<usize>,
}

static OFFERED: Mutex<Option<Offered>> = Mutex::new(None);
/// Counts the copies, so that one that took longer to make doesn't replace a newer one.
static COPIES: AtomicU32 = AtomicU32::new(0);

fn offered() -> MutexGuard<'static, Option<Offered>> {
    OFFERED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Text alone is there now, instead of what was still being made.
pub(super) fn forget() {
    COPIES.fetch_add(1, Ordering::Relaxed);
}

/// `Clipboard.java`, for all threads.
#[derive(Clone)]
struct Board {
    class: Arc<Global<JClass<'static>>>,
    context: Arc<Global<JObject<'static>>>,
}

impl Board {
    fn new(state: &State) -> Option<Self> {
        let (class, context) = state.activity.board()?;
        Some(Self {
            class: Arc::new(class),
            context: Arc::new(context),
        })
    }

    /// Runs something that uses Java, on any thread.
    fn with<R>(&self, call: impl FnOnce(&mut Env, &JClass, &JObject) -> Result<R>) -> Option<R> {
        let result = JavaVM::singleton().and_then(|vm| {
            vm.attach_current_thread(|env| call(env, &self.class, self.context.as_obj()))
        });
        result
            .inspect_err(|e| log(&format!("the clipboard failed: {e}")))
            .ok()
    }

    fn offer(&self, new: &Copy) -> Option<()> {
        self.with(|env, class, context| {
            // SAFETY: the class declares it, and `native_method` has checked that the function fits. Doing it again changes nothing.
            unsafe { env.register_native_methods(class, METHODS)? };
            let mark = env.new_string(&new.mark)?;
            let text = match &new.text {
                Some(text) => env.new_string(text)?,
                None => JString::null(),
            };
            let html = match &new.html {
                Some(html) => env.new_string(html)?,
                None => JString::null(),
            };
            let types = strings(env, &new.types)?;
            let files = strings(env, &new.files)?;
            let signature = jni_sig!(
                (context: android.content.Context, number: jint, mark: JString, text: JString, html: JString, types: [JString], files: [JString]) -> void
            );
            let arguments = [
                context.into(),
                (new.number as jint).into(),
                (&mark).into(),
                (&text).into(),
                (&html).into(),
                (&types).into(),
                (&files).into(),
            ];
            env.call_static_method(class, jni_str!("offer"), signature, &arguments)
                .map(drop)
        })
    }

    fn types(&self) -> Vec<String> {
        let types = self.with(|env, class, context| {
            let signature = jni_sig!((context: android.content.Context) -> [JString]);
            let types = env
                .call_static_method(class, jni_str!("types"), signature, &[context.into()])?
                .l()?;
            let types = env.cast_local::<JObjectArray<JString>>(types)?;
            let mut names = Vec::new();
            for i in 0..types.len(env)?.min(MOST_TYPES) {
                let name = types.get_element(env, i)?;
                names.extend(string(env, &name)?);
                env.delete_local_ref(name);
            }
            Ok(names)
        });
        types.unwrap_or_default()
    }

    fn text(&self, html: bool) -> Option<String> {
        self.with(|env, class, context| {
            let signature = jni_sig!((context: android.content.Context, html: jboolean) -> JString);
            let arguments = [context.into(), html.into()];
            let text = env
                .call_static_method(class, jni_str!("text"), signature, &arguments)?
                .l()?;
            let text = env.cast_local::<JString>(text)?;
            string(env, &text)
        })
        .flatten()
    }

    fn files(&self) -> Option<Content> {
        let files = self.with(|env, class, context| {
            let signature = jni_sig!((context: android.content.Context) -> [JString]);
            let files = env
                .call_static_method(class, jni_str!("files"), signature, &[context.into()])?
                .l()?;
            let files = env.cast_local::<JObjectArray<JString>>(files)?;
            paths(env, &files)
        })?;
        (!files.is_empty()).then_some(Content::Files(files))
    }

    /// The bytes of something with this type.
    fn bytes(&self, kind: &str) -> Option<Vec<u8>> {
        let [fd, start, len] = self
            .with(|env, class, context| {
                let kind = env.new_string(kind)?;
                let signature =
                    jni_sig!((context: android.content.Context, kind: JString) -> [jlong]);
                let arguments = [context.into(), (&kind).into()];
                let found = env
                    .call_static_method(class, jni_str!("open"), signature, &arguments)?
                    .l()?;
                if found.is_null() {
                    return Ok(None);
                }
                let mut numbers = [0; 3];
                env.cast_local::<JLongArray>(found)?
                    .get_region(env, 0, &mut numbers)?;
                Ok(Some(numbers))
            })
            .flatten()?;
        // SAFETY: Java has given it away.
        let from =
            unsafe { <std::os::fd::OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(fd as c_int) };
        // Fails for a pipe, which begins where it is.
        if start > 0 {
            // SAFETY: the descriptor is open.
            unsafe { libc::lseek64(fd as c_int, start, libc::SEEK_SET) };
        }
        let most = usize::try_from(len).unwrap_or(MAX_BYTES);
        pour_in(std::os::fd::AsRawFd::as_raw_fd(&from), most).ok()
    }
}

/// More forms than this are of no use to anybody.
const MOST_TYPES: usize = 256;

/// What Java puts on the clipboard.
struct Copy {
    number: u32,
    mark: String,
    text: Option<String>,
    html: Option<String>,
    types: Vec<String>,
    files: Vec<String>,
}

pub(super) fn offer(state: &State, offers: Vec<Offer>) {
    let Some(board) = Board::new(state) else {
        return;
    };
    let number = COPIES.fetch_add(1, Ordering::Relaxed) + 1;
    // The clipboard wants to have these now.
    let is_now = |offer: &Offer| matches!(offer.form, Form::Text | Form::Html | Form::Files);
    let mut are_ready = offers.iter().filter(|offer| is_now(offer));
    let are_ready = are_ready.all(|offer| matches!(offer.source, Source::Ready(_)));
    let put = move || {
        let start = SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default();
        let mut new = Copy {
            number,
            mark: format!("{MARK}{:x}-{:x}", std::process::id(), start.as_nanos()),
            text: None,
            html: None,
            types: Vec::new(),
            files: Vec::new(),
        };
        let mut promised = Vec::new();
        for (index, offer) in offers.iter().enumerate() {
            if offers[..index].iter().any(|o| o.form == offer.form) {
                continue;
            }
            let later = match &offer.form {
                Form::Png => Some(PNG),
                Form::Other(name) => Some(&**name),
                _ => None,
            };
            if let Some(name) = later {
                promised.push(index);
                new.types.push(name.to_owned());
                continue;
            }
            match offer.content().as_deref() {
                Some(Content::Text(text)) => new.text = Some(text.clone()),
                Some(Content::Html(html)) => new.html = Some(html.clone()),
                Some(Content::Files(files)) => {
                    let files = files.iter().filter_map(|f| f.to_str());
                    new.files = files.map(str::to_owned).collect();
                }
                _ => {}
            }
        }
        if COPIES.load(Ordering::Relaxed) != number {
            return;
        }
        *offered() = Some(Offered {
            number,
            mark: new.mark.clone(),
            offers: Arc::new(offers),
            promised,
        });
        board.offer(&new);
    };
    if are_ready {
        put();
    } else {
        std::thread::spawn(put);
    }
}

/// What we have there, if these types say that it is ours.
fn own(types: &[String]) -> Option<Arc<Vec<Offer>>> {
    offered()
        .as_ref()
        .filter(|own| types.contains(&own.mark))
        .map(|own| own.offers.clone())
}

/// The forms of these types, each once.
fn forms(types: &[String]) -> Vec<Form> {
    let mut forms = Vec::new();
    let mut add = |form: Form| {
        if form.is_usable() && !forms.contains(&form) {
            forms.push(form);
        }
    };
    for name in types.iter().filter(|name| !name.starts_with(MARK)) {
        match &**name {
            TEXT => add(Form::Text),
            HTML => {
                add(Form::Html);
                // The system has it with all HTML, and doesn't always say so.
                add(Form::Text);
            }
            PNG => add(Form::Png),
            FILES => add(Form::Files),
            name => add(Form::Other(name.to_owned())),
        }
    }
    forms
}

pub(super) fn list(state: &State, request: RequestId) {
    let types = Board::new(state).map_or_else(Vec::new, |board| board.types());
    let forms = own(&types).map_or_else(|| forms(&types), |offers| forms_of(&offers));
    reactor::queue(Item::Notice(Notice::ClipboardForms(request, forms)));
}

pub(super) fn read(state: &State, request: RequestId, form: Form) {
    let board = Board::new(state);
    let own = board.as_ref().and_then(|board| own(&board.types()));
    let wake = state.wake.clone();
    let (told, answer) = channel();
    std::thread::spawn(move || {
        let content = match own {
            Some(offers) => {
                let offer = offers.iter().find(|offer| offer.form == form);
                offer.and_then(Offer::content).map(Arc::unwrap_or_clone)
            }
            None => board.and_then(|board| read_other(&board, form)),
        };
        // Too late when nobody waits any more.
        let _ = told.send(content);
    });
    // Another program can hold up the first thread for as long as it likes.
    std::thread::spawn(move || {
        let content = answer.recv_timeout(LONGEST + PATIENCE).ok().flatten();
        wake.run(move || {
            let notice = Notice::ClipboardContent(request, content);
            reactor::queue(Item::Notice(notice));
        });
    });
}

fn read_other(board: &Board, form: Form) -> Option<Content> {
    Some(match form {
        Form::Text => Content::Text(board.text(false)?),
        Form::Html => Content::Html(board.text(true)?),
        Form::Files => board.files()?,
        Form::Png => Content::Png(board.bytes(PNG).filter(|bytes| is_png(bytes))?),
        Form::Other(name) => {
            let bytes = board.bytes(&name)?;
            Content::Other(name, bytes)
        }
    })
}

#[rustfmt::skip]
const METHODS: &[NativeMethod] = &[
    native_method! { static fn write(number: jint, index: jint, descriptor: jint) -> jboolean },
];

/// Another program wants this. On a thread of the provider.
fn write(_: &mut Env, _: JClass, number: jint, index: jint, descriptor: jint) -> Result<jboolean> {
    let offer = offered()
        .as_ref()
        .filter(|own| own.number == number as u32)
        .and_then(|own| Some(own.offers[*own.promised.get(index as usize)?].clone()));
    let content = offer.and_then(|offer| offer.content());
    let is_written = match content.as_deref() {
        Some(Content::Png(bytes) | Content::Other(_, bytes)) => pour_out(descriptor, bytes).is_ok(),
        _ => false,
    };
    Ok(is_written)
}

/// Waits until a descriptor is ready for this, but not longer than one may take.
fn wait(fd: c_int, events: libc::c_short, start: Instant) -> io::Result<()> {
    let left = LONGEST.saturating_sub(start.elapsed()).min(PATIENCE);
    let mut one = libc::pollfd {
        fd,
        events,
        revents: 0,
    };
    // SAFETY: one valid structure.
    match unsafe { libc::poll(&raw mut one, 1, left.as_millis() as c_int) } {
        0 => Err(io::ErrorKind::TimedOut.into()),
        n if n < 0 => again(),
        _ => Ok(()),
    }
}

/// The last call has failed, which is fine if it only has to be made again.
fn again() -> io::Result<()> {
    let error = io::Error::last_os_error();
    match error.kind() {
        io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock => Ok(()),
        _ => Err(error),
    }
}

/// Reads and writes don't wait from now on.
fn unblock(fd: c_int) {
    // SAFETY: the descriptor is open.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
    }
}

/// Writes all of it.
fn pour_out(fd: c_int, mut bytes: &[u8]) -> io::Result<()> {
    let start = Instant::now();
    unblock(fd);
    while !bytes.is_empty() {
        wait(fd, libc::POLLOUT, start)?;
        // SAFETY: the descriptor is open, and there are as many bytes as is said.
        let n = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
        if n < 0 {
            again()?;
        } else {
            bytes = &bytes[n as usize..];
        }
    }
    Ok(())
}

/// Reads until the end, or so many bytes. What is too long isn't read at all.
fn pour_in(fd: c_int, most: usize) -> io::Result<Vec<u8>> {
    let start = Instant::now();
    unblock(fd);
    let mut all = Vec::new();
    let mut piece = vec![0; 1 << 16];
    while all.len() < most {
        wait(fd, libc::POLLIN, start)?;
        let room = piece.len().min(most - all.len());
        // SAFETY: the descriptor is open, and there is as much room as is said.
        let n = unsafe { libc::read(fd, piece.as_mut_ptr().cast(), room) };
        match n {
            0 => return Ok(all),
            n if n < 0 => again()?,
            n => all.extend_from_slice(&piece[..n as usize]),
        }
        if all.len() >= MAX_BYTES {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
    }
    Ok(all)
}
