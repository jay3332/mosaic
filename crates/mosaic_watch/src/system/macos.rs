//! FSEvents. One stream follows all places with everything below them, and says which files it is about.

use std::ffi::{CStr, CString, OsStr, c_char, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::null;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use std::{fs, mem};

use crate::follow::{Follow, follow};
use crate::{Place, Told, is_hidden};

type Object = *const c_void;
type Callback =
    unsafe extern "C" fn(Object, *mut c_void, usize, *mut c_void, *const u32, *const u64);

/// What a stream knows of its owner.
#[repr(C)]
struct Context {
    version: isize,
    info: *const c_void,
    retain: Object,
    release: Option<unsafe extern "C" fn(*const c_void)>,
    describe: Object,
}

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn FSEventStreamCreate(
        allocator: Object,
        callback: Callback,
        context: *const Context,
        paths: Object,
        since: u64,
        latency: f64,
        flags: u32,
    ) -> *mut c_void;
    fn FSEventStreamSetDispatchQueue(stream: *mut c_void, queue: *mut c_void);
    fn FSEventStreamStart(stream: *mut c_void) -> u8;
    fn FSEventStreamStop(stream: *mut c_void);
    fn FSEventStreamInvalidate(stream: *mut c_void);
    fn FSEventStreamRelease(stream: *mut c_void);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeArrayCallBacks: [usize; 5];
    fn CFStringCreateWithFileSystemRepresentation(allocator: Object, path: *const c_char)
    -> Object;
    fn CFArrayCreate(
        allocator: Object,
        values: *const Object,
        count: isize,
        callbacks: *const [usize; 5],
    ) -> Object;
    fn CFRelease(object: Object);
}

unsafe extern "C" {
    fn dispatch_queue_create(name: *const c_char, how: Object) -> *mut c_void;
    fn dispatch_sync_f(
        queue: *mut c_void,
        with: *mut c_void,
        work: unsafe extern "C" fn(*mut c_void),
    );
    fn dispatch_release(object: *mut c_void);
}

/// From now on, and not from an earlier message.
const SINCE_NOW: u64 = u64::MAX;
/// The first message comes at once, folders above the places are followed too, and messages are about files instead of folders.
const HOW: u32 = 0x2 | 0x4 | 0x10;

/// Messages were lost, a folder above has another name, or a disk came or went.
const ANYTHING: u32 = 0x1 | 0x2 | 0x4 | 0x8 | 0x20 | 0x40 | 0x80;
/// The end of messages from before, which nobody has asked for.
const BEFORE_IS_DONE: u32 = 0x10;
const RENAMED: u32 = 0x800;
/// It comes when a program closes a file that it has written.
const WRITTEN: u32 = 0x1000;
const IS_FOLDER: u32 = 0x2_0000;
const IS_LINK: u32 = 0x4_0000;

/// More messages than this aren't kept while nobody listens.
const MOST: usize = 16_384;

#[derive(Debug)]
pub(crate) struct System {
    bell: Bell,
    stream: Option<Stream>,
    places: Vec<Place>,
    roots: Vec<Root>,
    hears_all: bool,
    /// How often the system has let it go on.
    #[cfg(test)]
    pub turns: usize,
}

/// Something that the stream follows.
#[derive(Debug)]
struct Root {
    /// As the disk spells it.
    path: PathBuf,
    place: Place,
    /// What is below it counts. Otherwise only what happens to itself.
    is_inside: bool,
}

/// What has arrived, and somebody who waits for it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Bell(Arc<(Mutex<Arrived>, Condvar)>);

#[derive(Debug, Default)]
struct Arrived {
    messages: Vec<(PathBuf, u32)>,
    has_rung: bool,
}

impl Bell {
    fn arrived(&self) -> MutexGuard<'_, Arrived> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn ring(&self) {
        self.arrived().has_rung = true;
        self.0.1.notify_one();
    }
}

impl System {
    pub fn new() -> Self {
        Self {
            bell: Bell::default(),
            stream: None,
            places: Vec::new(),
            roots: Vec::new(),
            hears_all: false,
            #[cfg(test)]
            turns: 0,
        }
    }

    pub fn follow(&mut self, places: Vec<Place>) {
        self.places = places;
        self.follow_again();
    }

    pub fn hears_all(&self) -> bool {
        self.hears_all
    }

    pub fn bell(&self) -> Bell {
        self.bell.clone()
    }

    fn follow_again(&mut self) {
        self.roots.clear();
        self.hears_all = true;
        let places = mem::take(&mut self.places);
        for place in &places {
            follow(place, self);
        }
        self.places = places;
        if self.roots.is_empty() {
            self.stream = None;
            return;
        }
        let paths = self.roots.iter().map(|root| root.path.as_path());
        self.stream = Stream::new(paths, &self.bell);
        self.hears_all &= self.stream.is_some();
    }

    /// Understands one message. Gives whether the places have to be found again.
    fn hear(&self, path: &Path, what: u32, told: &mut Told) -> bool {
        if what & ANYTHING != 0 {
            return true;
        }
        if what & BEFORE_IS_DONE != 0 {
            return false;
        }
        let is_folder = what & IS_FOLDER != 0;
        let mut must_follow = false;
        for root in &self.roots {
            let Ok(rest) = path.strip_prefix(&root.path) else {
                continue;
            };
            let is_itself = rest.as_os_str().is_empty();
            let told_as = if is_itself && !root.is_inside {
                root.place.path.clone()
            } else if !is_itself && root.is_inside && !rest.iter().any(is_hidden) {
                let path = root.place.path.join(rest);
                if !is_folder && !(root.place.counts)(&path) {
                    continue;
                }
                path
            } else {
                continue;
            };
            must_follow |= what & IS_LINK != 0 || is_itself && is_folder;
            let is_done = what & (WRITTEN | RENAMED) != 0 && fs::symlink_metadata(path).is_ok();
            told.add(told_as, is_done && !is_folder);
        }
        must_follow
    }

    /// Waits until something was told or the bell rings, or until `limit` is over.
    pub fn wait(&mut self, limit: Option<Duration>, told: &mut Told) {
        let mut arrived = self.bell.arrived();
        if arrived.messages.is_empty() && !arrived.has_rung {
            let waiting = &self.bell.0.1;
            arrived = match limit {
                None => waiting
                    .wait(arrived)
                    .unwrap_or_else(PoisonError::into_inner),
                Some(limit) => {
                    let over = waiting.wait_timeout(arrived, limit);
                    over.unwrap_or_else(PoisonError::into_inner).0
                }
            };
        }
        told.is_woken = mem::take(&mut arrived.has_rung);
        let messages = mem::take(&mut arrived.messages);
        drop(arrived);
        #[cfg(test)]
        {
            self.turns += 1;
        }
        let mut must_follow = false;
        for (path, what) in messages {
            must_follow |= self.hear(&path, what, told);
        }
        if must_follow {
            self.follow_again();
            // The new stream doesn't know what the old one had still to tell.
            told.add_all();
        }
    }
}

impl Follow for System {
    fn entry(&mut self, folder: &Path, name: &OsStr, place: &Place) {
        // Links there, such as `/tmp`, are the system's own, and lead to folders in which others work.
        if folder.parent().is_none() {
            return;
        }
        let folder = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_owned());
        let mut path = folder.join(name);
        // Upper and lower case can be others on the disk. For a link, this gives the file that it leads to.
        if let Ok(found) = fs::canonicalize(&path)
            && found.parent() == Some(&folder)
        {
            path = found;
        }
        self.hears_all &= is_local(&folder);
        self.roots.push(Root {
            path,
            place: place.clone(),
            is_inside: false,
        });
    }

    fn above(&mut self, _: &Path) {}

    fn inside(&mut self, folder: &Path, place: &Place, is_top: bool) {
        self.hears_all &= is_local(folder);
        if is_top {
            self.roots.push(Root {
                path: fs::canonicalize(folder).unwrap_or_else(|_| folder.to_owned()),
                place: place.clone(),
                is_inside: true,
            });
        }
    }
}

/// Whether nobody else can change files here.
fn is_local(folder: &Path) -> bool {
    let Ok(name) = CString::new(folder.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: zeros are a value of it.
    let mut about: libc::statfs = unsafe { mem::zeroed() };
    // SAFETY: the name ends with a zero, and there is room for the answer.
    let is_known = unsafe { libc::statfs(name.as_ptr(), &mut about) } == 0;
    // A folder that isn't there any more says nothing about the others.
    !is_known || about.f_flags & libc::MNT_LOCAL as u32 != 0
}

/// A stream of messages, with the queue on which they arrive.
#[derive(Debug)]
struct Stream {
    stream: *mut c_void,
    queue: *mut c_void,
}

// SAFETY: both may be used from any thread, one after the other.
unsafe impl Send for Stream {}

impl Stream {
    fn new<'a>(paths: impl Iterator<Item = &'a Path>, bell: &Bell) -> Option<Self> {
        let names = paths.map(|path| CString::new(path.as_os_str().as_bytes()));
        let names: Vec<CString> = names.collect::<Result<_, _>>().ok()?;
        // SAFETY: the names end with a zero, and strings and arrays are given back. The context has a share of the bell, which `forget` takes
        // back when the stream is gone.
        unsafe {
            let strings = names
                .iter()
                .map(|name| CFStringCreateWithFileSystemRepresentation(null(), name.as_ptr()));
            let strings: Vec<Object> = strings.filter(|string| !string.is_null()).collect();
            let all = strings.len() == names.len();
            let list = CFArrayCreate(
                null(),
                strings.as_ptr(),
                strings.len() as isize,
                &raw const kCFTypeArrayCallBacks,
            );
            strings.into_iter().for_each(|string| CFRelease(string));
            if list.is_null() {
                return None;
            }
            let context = Context {
                version: 0,
                info: Arc::into_raw(bell.0.clone()).cast(),
                retain: null(),
                release: Some(forget),
                describe: null(),
            };
            let stream = FSEventStreamCreate(null(), arrive, &context, list, SINCE_NOW, 0.0, HOW);
            CFRelease(list);
            if stream.is_null() {
                forget(context.info);
                return None;
            }
            let queue = dispatch_queue_create(c"mosaic files".as_ptr(), null());
            FSEventStreamSetDispatchQueue(stream, queue);
            let is_started = FSEventStreamStart(stream) != 0;
            let made = Self { stream, queue };
            (all && is_started).then_some(made)
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: it is stopped where messages arrive, so none is on its way at that moment, and none comes later.
        unsafe {
            dispatch_sync_f(self.queue, self.stream, end);
            dispatch_release(self.queue);
        }
    }
}

unsafe extern "C" fn end(stream: *mut c_void) {
    // SAFETY: only `drop` calls this, and nobody uses the stream after it.
    unsafe {
        FSEventStreamStop(stream);
        FSEventStreamInvalidate(stream);
        FSEventStreamRelease(stream);
    }
}

unsafe extern "C" fn forget(bell: *const c_void) {
    // SAFETY: it is what `into_raw` gave to the stream.
    drop(unsafe { Arc::from_raw(bell.cast::<(Mutex<Arrived>, Condvar)>()) });
}

unsafe extern "C" fn arrive(
    _: Object,
    bell: *mut c_void,
    count: usize,
    paths: *mut c_void,
    what: *const u32,
    _: *const u64,
) {
    // SAFETY: the stream has a share of the bell, and gives as many paths and numbers as it says.
    let (bell, paths, what) = unsafe {
        (
            &*bell.cast::<(Mutex<Arrived>, Condvar)>(),
            std::slice::from_raw_parts(paths.cast::<*const c_char>(), count),
            std::slice::from_raw_parts(what, count),
        )
    };
    let mut arrived = bell.0.lock().unwrap_or_else(PoisonError::into_inner);
    for (path, what) in paths.iter().zip(what) {
        if arrived.messages.len() >= MOST {
            arrived.messages.clear();
            arrived.messages.push((PathBuf::new(), ANYTHING));
            break;
        }
        // SAFETY: each is a string that ends with a zero.
        let path = unsafe { CStr::from_ptr(*path) };
        arrived
            .messages
            .push((OsStr::from_bytes(path.to_bytes()).into(), *what));
    }
    bell.1.notify_one();
}
