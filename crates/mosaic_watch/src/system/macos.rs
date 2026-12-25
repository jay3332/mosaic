//! FSEvents, with one stream for all places and everything below them, and kqueue for the links on the way to them, which a stream can't follow.

use std::collections::BTreeSet;
use std::ffi::{CStr, CString, OsStr, c_char, c_int, c_void};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use std::{fs, mem, thread};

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
    retain: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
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
const ANYTHING: u32 = 0x1 | 0x2 | 0x4 | 0x8 | ROOT | 0x40 | 0x80;
/// Something else is at the path that the stream follows, or at one above it.
const ROOT: u32 = 0x20;
/// The end of messages from before, which nobody has asked for.
const BEFORE_IS_DONE: u32 = 0x10;
const RENAMED: u32 = 0x800;
/// It comes when a program closes a file that it has written.
const WRITTEN: u32 = 0x1000;
const IS_FOLDER: u32 = 0x2_0000;
const IS_LINK: u32 = 0x4_0000;

/// What happens to a link itself. It never leads somewhere else in its life: another one takes its place.
const LINK: u32 = libc::NOTE_DELETE | libc::NOTE_RENAME | libc::NOTE_REVOKE;

/// The numbers of what others put into the queue: the stream has told something, and somebody has rung.
const ARRIVED: usize = 0;
const RUNG: usize = 1;

/// More messages than this aren't kept while nobody listens.
const MOST: usize = 16_384;

/// How often it begins anew when something changes while it looks for what to follow.
const TRIES: usize = 5;

#[derive(Debug)]
pub(crate) struct System {
    bell: Bell,
    stream: Option<Stream>,
    places: Vec<Place>,
    /// Sorted by their paths. There can be thousands of them, and for each message this looks for the few that it is about.
    roots: Vec<Root>,
    /// They are in the queue as long as they are open.
    links: Vec<(PathBuf, OwnedFd)>,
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

impl Root {
    fn is_like(&self, other: &Self) -> bool {
        self.path == other.path
            && self.place.path == other.place.path
            && self.is_inside == other.is_inside
    }

    /// Whether this is about one file, which is looked for where it always was.
    fn is_same_file(&self) -> bool {
        let place = &self.place.path;
        let is_other =
            fs::symlink_metadata(place).is_ok_and(|data| data.is_symlink() || data.is_dir());
        let (Some(folder), Some(name)) = (place.parent(), place.file_name()) else {
            return false;
        };
        let folder = fs::canonicalize(folder);
        !self.is_inside && !is_other && folder.is_ok_and(|folder| folder.join(name) == self.path)
    }
}

/// What the stream has told, and the queue of the system on which somebody waits for it.
#[derive(Clone, Debug)]
pub(crate) struct Bell(Arc<Arrived>);

#[derive(Debug)]
struct Arrived {
    /// Nothing if the system doesn't give one, because the program has too many open files.
    queue: Option<OwnedFd>,
    messages: Mutex<Vec<(PathBuf, u32)>>,
}

impl Bell {
    fn new() -> Self {
        // SAFETY: it has no conditions, and the result is checked before it is used.
        let queue = unsafe { libc::kqueue() };
        // SAFETY: the system has just made it, and nobody else has it.
        let queue = (queue >= 0).then(|| unsafe { OwnedFd::from_raw_fd(queue) });
        let is_new = |number| {
            let how = libc::EV_ADD | libc::EV_CLEAR;
            change(queue.as_ref(), number, libc::EVFILT_USER, how, 0)
        };
        let is_ready = is_new(ARRIVED) && is_new(RUNG);
        Self(Arc::new(Arrived {
            queue: queue.filter(|_| is_ready),
            messages: Mutex::default(),
        }))
    }

    pub fn ring(&self) {
        self.0.signal(RUNG);
    }
}

impl Arrived {
    fn messages(&self) -> MutexGuard<'_, Vec<(PathBuf, u32)>> {
        self.messages.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn signal(&self, number: usize) {
        change(
            self.queue.as_ref(),
            number,
            libc::EVFILT_USER,
            0,
            libc::NOTE_TRIGGER,
        );
    }
}

/// Changes something that a queue waits for. Gives whether that was possible.
fn change(queue: Option<&OwnedFd>, number: usize, filter: i16, how: u16, what: u32) -> bool {
    let event = libc::kevent {
        ident: number,
        filter,
        flags: how,
        fflags: what,
        data: 0,
        udata: null_mut(),
    };
    // SAFETY: it reads one event, and there is no room for others, so it doesn't wait for any.
    queue.is_some_and(|queue| unsafe {
        libc::kevent(queue.as_raw_fd(), &event, 1, null_mut(), 0, null()) >= 0
    })
}

impl System {
    pub fn new() -> Self {
        Self {
            bell: Bell::new(),
            stream: None,
            places: Vec::new(),
            roots: Vec::new(),
            links: Vec::new(),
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

    /// How many streams and links there are.
    #[cfg(test)]
    pub fn folder_count(&self) -> usize {
        usize::from(self.stream.is_some()) + self.links.len()
    }

    /// Finds again what has to be followed. Gives whether there is a new stream, which doesn't know what the old one had still to tell.
    fn follow_again(&mut self) -> bool {
        let mut is_new = false;
        for _ in 0..TRIES {
            // Those from before stay open until the new ones are.
            let _links = mem::take(&mut self.links);
            let roots = mem::take(&mut self.roots);
            // Without a queue nobody could end a wait, so there must be a limit for it.
            self.hears_all = self.bell.0.queue.is_some();
            let places = mem::take(&mut self.places);
            for place in &places {
                follow(place, self);
            }
            self.places = places;
            self.roots.sort_by(|a, b| a.path.cmp(&b.path));
            let is_same = roots.len() == self.roots.len()
                && roots.iter().zip(&self.roots).all(|(a, b)| a.is_like(b));
            if is_same && (self.stream.is_some() || roots.is_empty()) {
                return is_new;
            }
            // It tells what happens from now on, and another turn finds what has changed until now.
            let paths = self.roots.iter().map(|root| root.path.as_path());
            self.stream = Stream::new(paths, &self.bell);
            is_new = true;
        }
        self.hears_all = false;
        is_new
    }

    /// The roots with exactly this path.
    fn roots_at(&self, path: &Path) -> &[Root] {
        let from = self
            .roots
            .partition_point(|root| root.path.as_path() < path);
        let rest = &self.roots[from..];
        &rest[..rest.partition_point(|root| root.path == path)]
    }

    /// Understands one message. Gives whether the places have to be found again.
    fn hear(&mut self, path: &Path, what: u32, told: &mut Told) -> bool {
        if what & BEFORE_IS_DONE != 0 {
            return false;
        }
        let is_there = || fs::symlink_metadata(path).is_ok();
        if what & ANYTHING != 0 {
            let own = self.roots_at(path);
            let is_file =
                what & ANYTHING == ROOT && !own.is_empty() && own.iter().all(Root::is_same_file);
            if is_file {
                own.iter()
                    .for_each(|root| told.add(root.place.path.clone(), is_there()));
                return false;
            }
            told.add_all();
            // It may still wait for what isn't there any more.
            self.stream = None;
            return true;
        }
        let is_folder = what & IS_FOLDER != 0;
        let is_done = what & (WRITTEN | RENAMED) != 0 && !is_folder && is_there();
        let mut must_follow = false;
        for root in path.ancestors().flat_map(|path| self.roots_at(path)) {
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
            told.add(told_as, is_done);
        }
        must_follow
    }

    /// Waits until something was told or the bell rings, or until `limit` is over.
    pub fn wait(&mut self, limit: Option<Duration>, told: &mut Told) {
        // SAFETY: zeros are a value of it.
        let mut events: [libc::kevent; 16] = unsafe { mem::zeroed() };
        let count = match &self.bell.0.queue {
            Some(queue) => {
                let limit = limit.map(|limit| libc::timespec {
                    // It refuses numbers that are much larger.
                    tv_sec: limit.as_secs().min(100_000_000) as _,
                    tv_nsec: limit.subsec_nanos() as _,
                });
                let limit = limit.as_ref().map_or(null(), |limit| limit as *const _);
                let most = events.len() as c_int;
                // SAFETY: there is room for so many events, and the limit is there until this returns. If a signal ends it, nothing was told,
                // and whoever has called it goes on waiting.
                unsafe {
                    libc::kevent(
                        queue.as_raw_fd(),
                        null(),
                        0,
                        events.as_mut_ptr(),
                        most,
                        limit,
                    )
                }
            }
            None => {
                thread::sleep(limit.unwrap_or(Duration::MAX));
                0
            }
        };
        #[cfg(test)]
        {
            self.turns += 1;
        }
        let mut must_follow = false;
        for event in &events[..count.max(0) as usize] {
            if event.filter == libc::EVFILT_VNODE {
                must_follow = true;
                told.add_all();
            } else if event.ident == RUNG {
                told.is_woken = true;
            } else {
                let messages = mem::take(&mut *self.bell.0.messages());
                for (path, what) in messages {
                    must_follow |= self.hear(&path, what, told);
                }
            }
        }
        if must_follow && self.follow_again() {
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
        self.hears_all &= is_local(&folder);
        let mut path = folder.join(name);
        if fs::symlink_metadata(&path).is_ok_and(|data| data.is_symlink()) {
            self.follow_link(path);
            return;
        }
        // Upper and lower case can be others on the disk.
        if let Ok(found) = fs::canonicalize(&path)
            && found.parent() == Some(&folder)
        {
            path = found;
        }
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

impl System {
    /// Waits for the end of a link. A stream would follow what is at its other end.
    fn follow_link(&mut self, path: PathBuf) {
        if self.links.iter().any(|(other, _)| *other == path) {
            return;
        }
        let how = libc::O_EVTONLY | libc::O_SYMLINK | libc::O_CLOEXEC;
        let Ok(name) = CString::new(path.as_os_str().as_bytes()) else {
            return;
        };
        // SAFETY: the name ends with a zero, and the result is checked before it is used.
        let link = unsafe { libc::open(name.as_ptr(), how) };
        // SAFETY: the system has just made it, and nobody else has it.
        let link = (link >= 0).then(|| unsafe { OwnedFd::from_raw_fd(link) });
        let is_followed = link.as_ref().is_some_and(|link| {
            let number = link.as_raw_fd() as usize;
            let how = libc::EV_ADD | libc::EV_CLEAR;
            change(
                self.bell.0.queue.as_ref(),
                number,
                libc::EVFILT_VNODE,
                how,
                LINK,
            )
        });
        match link {
            Some(link) if is_followed => self.links.push((path, link)),
            // Too many open files. If the link is gone by now, the next turn or message shows it.
            _ => self.hears_all = false,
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
        // Each only once.
        let names: BTreeSet<CString> = names.collect::<Result<_, _>>().ok()?;
        if names.is_empty() {
            return None;
        }
        // SAFETY: the names end with a zero, and strings and arrays are given back. The stream takes a share of the bell for itself, and gives
        // it back when it is gone, also if it can't be made after all.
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
                info: Arc::as_ptr(&bell.0).cast(),
                retain: Some(share),
                release: Some(give_back),
                describe: null(),
            };
            let stream = FSEventStreamCreate(null(), arrive, &context, list, SINCE_NOW, 0.0, HOW);
            CFRelease(list);
            if stream.is_null() {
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

unsafe extern "C" fn share(bell: *const c_void) -> *const c_void {
    // SAFETY: it is a pointer from an `Arc` that is there while this runs.
    unsafe { Arc::increment_strong_count(bell.cast::<Arrived>()) };
    bell
}

unsafe extern "C" fn give_back(bell: *const c_void) {
    // SAFETY: `share` was called for it before.
    unsafe { Arc::decrement_strong_count(bell.cast::<Arrived>()) };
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
            &*bell.cast::<Arrived>(),
            std::slice::from_raw_parts(paths.cast::<*const c_char>(), count),
            std::slice::from_raw_parts(what, count),
        )
    };
    let mut messages = bell.messages();
    for (path, what) in paths.iter().zip(what) {
        if messages.len() >= MOST {
            messages.clear();
            messages.push((PathBuf::new(), ANYTHING));
            break;
        }
        // SAFETY: each is a string that ends with a zero.
        let path = unsafe { CStr::from_ptr(*path) };
        messages.push((OsStr::from_bytes(path.to_bytes()).into(), *what));
    }
    drop(messages);
    bell.signal(ARRIVED);
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    /// Waits until this many have a share of the bell. The system may keep its own for a moment longer.
    #[track_caller]
    fn shares(bell: &Bell, wanted: usize) {
        let start = Instant::now();
        while Arc::strong_count(&bell.0) != wanted {
            let count = Arc::strong_count(&bell.0);
            assert!(start.elapsed().as_secs() < 20, "{count} have a share");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_stream_gives_back_its_share() {
        let bell = Bell::new();
        let folder = std::env::temp_dir();
        for _ in 0..50 {
            let stream = Stream::new([folder.as_path()].into_iter(), &bell);
            assert!(stream.is_some() && Arc::strong_count(&bell.0) > 1);
            drop(stream);
            shares(&bell, 1);
        }
        assert!(Stream::new(std::iter::empty(), &bell).is_none());
        shares(&bell, 1);
    }
}
