//! Terminals on Unix: termios, signals and a pipe to wake up from.

use std::fs::File;
use std::io::{self, IsTerminal};
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError};

use super::{Size, Woken};
use crate::app::{interrupts, now};

/// Signals that arrived, one bit each: see [`NOTED`].
static ARRIVED: AtomicU32 = AtomicU32::new(0);
/// The end of the pipe that signals are written to.
static PIPE: AtomicI32 = AtomicI32::new(-1);
/// The terminal is not as the program found it.
static CHANGED: AtomicBool = AtomicBool::new(false);
/// Input that nobody has read is dropped then: moves of the mouse would be typed into the shell.
static DROPS: AtomicBool = AtomicBool::new(false);
/// Where to write, and what, so that it is again.
static OUTPUT: AtomicI32 = AtomicI32::new(-1);
static CLEANUP: AtomicPtr<u8> = AtomicPtr::new(std::ptr::null_mut());
static CLEANUP_LEN: AtomicUsize = AtomicUsize::new(0);
static MODES: AtomicPtr<libc::termios> = AtomicPtr::new(std::ptr::null_mut());

/// Signals that the program waits for. The last ones end it.
const NOTED: [i32; 8] = [
    libc::SIGWINCH,
    libc::SIGTSTP,
    libc::SIGCONT,
    libc::SIGHUP,
    libc::SIGINT,
    libc::SIGQUIT,
    libc::SIGTERM,
    libc::SIGUSR1,
];
const STOPS: usize = 1;
const CONTINUED: usize = 2;
const ENDS: usize = 3;

/// Signals after which nothing goes on.
const CRASHES: [i32; 5] = [
    libc::SIGSEGV,
    libc::SIGBUS,
    libc::SIGILL,
    libc::SIGFPE,
    libc::SIGABRT,
];

/// What would have been done after a crash.
static BEFORE: [AtomicPtr<libc::sigaction>; 5] =
    [const { AtomicPtr::new(std::ptr::null_mut()) }; 5];

fn check(result: i32) -> io::Result<i32> {
    match result {
        -1 => Err(io::Error::last_os_error()),
        n => Ok(n),
    }
}

/// How long the terminal can take nothing at all before it is given up, in steps of [`STEP`].
const STEPS: u32 = 100;
/// Milliseconds.
const STEP: u32 = 10;

/// Writes what the file takes without waiting, and returns how much that is. Can be called from a signal handler.
fn write_some(fd: RawFd, bytes: &[u8]) -> io::Result<usize> {
    let mut done = 0;
    while done < bytes.len() {
        let rest = &bytes[done..];
        // SAFETY: the pointer and the length are those of a slice.
        let written = unsafe { libc::write(fd, rest.as_ptr().cast(), rest.len()) };
        if written >= 0 {
            done += written as usize;
            continue;
        }
        let error = io::Error::last_os_error();
        match error.kind() {
            io::ErrorKind::Interrupted => {}
            io::ErrorKind::WouldBlock => break,
            _ => return Err(error),
        }
    }
    Ok(done)
}

/// Writes everything, unless the terminal takes nothing for a second. Returns whether it did. Can be called from a signal
/// handler.
fn write_in_time(fd: RawFd, mut bytes: &[u8]) -> io::Result<bool> {
    let mut left = STEPS;
    loop {
        let written = write_some(fd, bytes)?;
        bytes = &bytes[written..];
        if bytes.is_empty() {
            return Ok(true);
        }
        left = if written > 0 { STEPS } else { left - 1 };
        if left == 0 {
            return Ok(false);
        }
        let time = libc::timespec {
            tv_sec: 0,
            tv_nsec: libc::c_long::from(STEP as i32) * 1_000_000,
        };
        // SAFETY: the pointer is to a time; what is left of it doesn't matter.
        unsafe { libc::nanosleep(&time, std::ptr::null_mut()) };
    }
}

/// Whether another program has the terminal: the shell does while this one is stopped, or goes on in the background.
fn is_in_background(fd: RawFd) -> bool {
    // SAFETY: both only return numbers.
    unsafe {
        let owner = libc::tcgetpgrp(fd);
        owner > 0 && owner != libc::getpgrp()
    }
}

/// Whether this program has the terminal of the standard output, and not another one or the shell. Changing the terminal would stop it
/// otherwise.
pub(crate) fn is_in_front() -> bool {
    !is_in_background(libc::STDOUT_FILENO)
}

/// Brings the terminal back to what it was. Can be called at any time, from any thread, and from signal handlers. Does
/// nothing if there is nothing to do.
pub(crate) fn restore() {
    if !CHANGED.swap(false, Ordering::AcqRel) {
        return;
    }
    let fd = OUTPUT.load(Ordering::Acquire);
    if is_in_background(fd) {
        // It is as the other one wants it.
        return;
    }
    let (bytes, len) = (
        CLEANUP.load(Ordering::Acquire),
        CLEANUP_LEN.load(Ordering::Acquire),
    );
    if !bytes.is_null() {
        // SAFETY: `set_cleanup` stored the pointer and length of a leaked slice, longer ones after the pointer to them.
        let bytes = unsafe { std::slice::from_raw_parts(bytes, len) };
        let is_stuck = matches!(write_in_time(fd, bytes), Ok(false));
        if is_stuck && cfg!(target_vendor = "apple") {
            // The system wouldn't let the program end before the terminal has taken all that was written.
            // SAFETY: it has no conditions.
            unsafe { libc::tcflush(fd, libc::TCOFLUSH) };
        }
    }
    let modes = MODES.load(Ordering::Acquire);
    if !modes.is_null() {
        // SAFETY: `open` stored a leaked box, and nothing changes what is in it. Neither waits for a terminal that takes
        // nothing.
        unsafe {
            if DROPS.load(Ordering::Acquire) {
                libc::tcflush(fd, libc::TCIFLUSH);
            }
            libc::tcsetattr(fd, libc::TCSANOW, modes);
        }
    }
}

/// Lets the program look at what happened, such as [`restore`] in another thread.
pub(crate) fn nudge() {
    let fd = PIPE.load(Ordering::Acquire);
    if fd >= 0 {
        wake(fd);
    }
}

extern "C" fn restore_at_exit() {
    restore();
}

extern "C" fn note(signal: i32) {
    let Some(bit) = NOTED.iter().position(|s| *s == signal) else {
        return;
    };
    ARRIVED.fetch_or(1 << bit, Ordering::AcqRel);
    wake(PIPE.load(Ordering::Acquire));
}

fn wake(fd: RawFd) {
    // SAFETY: errno belongs to this thread; what the signal interrupted may still want to read it.
    unsafe {
        let errno = errno();
        let before = *errno;
        // A full pipe wakes as well.
        libc::write(fd, [1_u8].as_ptr().cast(), 1);
        *errno = before;
    }
}

/// # Safety
/// None is needed: the pointer is valid as long as the thread runs.
unsafe fn errno() -> *mut i32 {
    // SAFETY: these functions have no conditions.
    unsafe {
        #[cfg(any(target_os = "linux", target_os = "emscripten", target_os = "redox"))]
        return libc::__errno_location();
        #[cfg(any(target_vendor = "apple", target_os = "freebsd"))]
        return libc::__error();
        #[cfg(any(target_os = "android", target_os = "netbsd", target_os = "openbsd"))]
        return libc::__errno();
        #[cfg(target_os = "dragonfly")]
        return libc::__errno_location();
        #[cfg(any(target_os = "illumos", target_os = "solaris"))]
        return libc::___errno();
    }
}

/// What a handler is that wants to know more than the signal, and one that doesn't.
type Handler = extern "C" fn(i32, *const libc::siginfo_t, *mut libc::c_void);
type OldHandler = extern "C" fn(i32);

extern "C" fn crash(signal: i32, info: *const libc::siginfo_t, context: *mut libc::c_void) {
    restore();
    let before = CRASHES
        .iter()
        .position(|s| *s == signal)
        .map_or(std::ptr::null_mut(), |n| BEFORE[n].load(Ordering::Acquire));
    // SAFETY: these functions may be called from a signal handler, and the pointer is null or to a leaked box. Its
    // handler gets what the system would have given it, and is one of the kind that the flag says.
    unsafe {
        // The one of the standard library says that the stack is full, and doesn't return then.
        if let Some(before) = before.as_ref()
            && ![libc::SIG_DFL, libc::SIG_IGN].contains(&before.sa_sigaction)
        {
            if before.sa_flags & libc::SA_SIGINFO != 0 {
                let handler = std::mem::transmute::<usize, Handler>(before.sa_sigaction);
                handler(signal, info, context);
            } else {
                std::mem::transmute::<usize, OldHandler>(before.sa_sigaction)(signal);
            }
        }
        libc::signal(signal, libc::SIG_DFL);
        // A real crash happens again when this returns. One that someone sent doesn't, and macOS tells no difference.
        // The signal is blocked until then.
        if cfg!(target_vendor = "apple") || info.is_null() || (*info).si_code <= 0 {
            libc::raise(signal);
        }
    }
}

/// `handler` takes what `flags` say.
fn action(handler: *const (), flags: i32) -> libc::sigaction {
    // SAFETY: all zeros are a valid value of this plain structure.
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    action.sa_sigaction = handler as usize;
    action.sa_flags = flags;
    // SAFETY: the pointer is to a set that is there.
    unsafe { libc::sigemptyset(&mut action.sa_mask) };
    action
}

/// Prepares for signals and the end of the program, once.
fn install() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let crash = action(crash as *const (), libc::SA_ONSTACK | libc::SA_SIGINFO);
        for (signal, before) in CRASHES.iter().zip(&BEFORE) {
            // SAFETY: as above; the handler only calls functions that are allowed there.
            let mut old: libc::sigaction = unsafe { std::mem::zeroed() };
            // SAFETY: both pointers are valid.
            if unsafe { libc::sigaction(*signal, &crash, &mut old) } == 0 {
                before.store(Box::into_raw(Box::new(old)), Ordering::Release);
            }
        }
        // SAFETY: the function can be called when a program ends. It does nothing if all is well.
        unsafe { libc::atexit(restore_at_exit) };
    });
}

/// Handles signals that the program waits for. Returns what was done with them before.
fn note_signals() -> [libc::sigaction; NOTED.len()] {
    let noted = action(note as *const (), libc::SA_RESTART);
    NOTED.map(|signal| {
        // SAFETY: all zeros are a valid value of this plain structure, and the pointers are valid. The handler only calls
        // functions that are allowed there.
        unsafe {
            let mut before: libc::sigaction = std::mem::zeroed();
            libc::sigaction(signal, std::ptr::null(), &mut before);
            // `nohup` and the like have a reason.
            if before.sa_sigaction != libc::SIG_IGN || UNNOTICED.contains(&signal) {
                libc::sigaction(signal, &noted, std::ptr::null_mut());
            }
            before
        }
    })
}

/// Signals that do nothing by themselves, so nothing is lost if they were ignored.
const UNNOTICED: [i32; 2] = [libc::SIGWINCH, libc::SIGCONT];

/// Wakes a waiting [`Terminal`] from any thread.
pub(crate) struct Wake {
    fd: OwnedFd,
    is_set: AtomicBool,
    /// The terminal once more, because this can live longer than the [`Terminal`].
    input: Option<OwnedFd>,
    /// What another thread has read from it. It comes before what is still there.
    early: Mutex<Vec<u8>>,
}

/// As much as is read before the program asks for it. A longer text was pasted.
const MOST_EARLY: usize = 1 << 16;

impl Wake {
    /// Whether somebody has pressed Ctrl+C since the program has read last.
    pub fn is_interrupted(&self) -> bool {
        let Some(input) = &self.input else {
            return false;
        };
        let mut early = self.early();
        let before = early.len();
        while early.len() < MOST_EARLY
            && has_input(input.as_raw_fd())
            && matches!(read(input.as_raw_fd(), &mut early), Ok(true))
        {}
        let is_there = interrupts(&early) > 0;
        let has_more = early.len() > before;
        drop(early);
        if has_more {
            // The program may wait for the terminal already, which has nothing any more.
            self.wake();
        }
        is_there
    }

    fn early(&self) -> MutexGuard<'_, Vec<u8>> {
        self.early.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn wake(&self) {
        if !self.is_set.swap(true, Ordering::AcqRel) {
            wake(self.fd.as_raw_fd());
        }
    }
}

/// The terminal that the program runs in.
pub(crate) struct Terminal {
    input: RawFd,
    output: RawFd,
    /// Opened if the standard input is something else.
    _input: Option<File>,
    /// The same terminal as that output, see [`open_again`].
    _output: Option<File>,
    /// What it hasn't taken yet.
    left: Vec<u8>,
    /// Nothing can be written to it anymore.
    is_gone: bool,
    pipe: OwnedFd,
    wake: Arc<Wake>,
    /// What was done with signals before.
    signals: [libc::sigaction; NOTED.len()],
    /// The modes that it had, and those for the program.
    before: &'static libc::termios,
    raw: libc::termios,
}

/// Which output goes to a terminal: the standard one, or with `errors` that for mistakes if the standard one is something else.
fn shown_at(errors: bool) -> Option<RawFd> {
    if io::stdout().is_terminal() {
        return Some(libc::STDOUT_FILENO);
    }
    (errors && io::stderr().is_terminal()).then_some(libc::STDERR_FILENO)
}

/// Opens the terminal of an output once more, so that nothing ever waits for it. The output itself
/// can't be changed that way, as the shell has the same one. None if that isn't allowed, as after `su`; the program waits
/// for a slow terminal then.
fn open_again(output: RawFd, how: libc::c_int) -> Option<File> {
    let mut name = [0 as libc::c_char; 128];
    // SAFETY: the pointers and the length are those of the array, which ends with a zero then.
    let own = unsafe {
        if libc::ttyname_r(output, name.as_mut_ptr(), name.len()) != 0 {
            return None;
        }
        let how = how | libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_CLOEXEC;
        check(libc::open(name.as_ptr(), how)).ok()?
    };
    // SAFETY: it is new, and nobody else has it.
    let own = unsafe { File::from_raw_fd(own) };
    own.is_terminal().then_some(own)
}

impl Terminal {
    /// Whether the output of the program goes to a terminal, or with `errors` at least that for mistakes.
    pub fn is_there(errors: bool) -> bool {
        shown_at(errors).is_some()
    }

    /// Takes over the terminal. Nothing is sent to it yet. A program that has all of it needs the standard output there, and input that nobody
    /// reads is dropped in the end.
    pub fn open(full_screen: bool) -> io::Result<Self> {
        let place = shown_at(!full_screen).ok_or(io::ErrorKind::NotFound)?;
        let own_output = open_again(place, libc::O_WRONLY);
        let output = own_output.as_ref().map_or(place, AsRawFd::as_raw_fd);
        let (input, own_input) = if io::stdin().is_terminal() {
            (libc::STDIN_FILENO, None)
        } else {
            // What the program is given through a pipe is its own business.
            let tty = File::open("/dev/tty").or_else(|e| {
                // Nothing says that this is its terminal, but it is shown there.
                open_again(place, libc::O_RDONLY).ok_or(e)
            })?;
            (tty.as_raw_fd(), Some(tty))
        };
        // SAFETY: all zeros are a valid value of this plain structure.
        let mut before: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: the pointer is to a structure of that kind.
        check(unsafe { libc::tcgetattr(output, &mut before) })?;
        let mut raw = before;
        // SAFETY: the same.
        unsafe { libc::cfmakeraw(&mut raw) };
        raw.c_cc[libc::VMIN] = 1;
        raw.c_cc[libc::VTIME] = 0;

        let mut ends = [0; 2];
        // SAFETY: the pointer is to two numbers, as `pipe` wants.
        check(unsafe { libc::pipe(ends.as_mut_ptr()) })?;
        // SAFETY: both are new, and nobody else has them.
        let [pipe, writer] = ends.map(|fd| unsafe { OwnedFd::from_raw_fd(fd) });
        for fd in ends {
            // SAFETY: these only change flags of an open file.
            unsafe {
                libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
                let flags = libc::fcntl(fd, libc::F_GETFL);
                libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
            }
        }
        PIPE.store(writer.as_raw_fd(), Ordering::Release);
        ARRIVED.store(0, Ordering::Release);
        OUTPUT.store(output, Ordering::Release);
        DROPS.store(full_screen, Ordering::Release);
        // They are needed until the very end, whatever that is.
        let before: &'static libc::termios = Box::leak(Box::new(before));
        MODES.store(std::ptr::from_ref(before).cast_mut(), Ordering::Release);
        install();
        Ok(Self {
            input,
            output,
            _input: own_input,
            _output: own_output,
            left: Vec::new(),
            is_gone: false,
            signals: note_signals(),
            pipe,
            wake: Arc::new(Wake {
                fd: writer,
                is_set: AtomicBool::new(false),
                // SAFETY: it is open, and the new one belongs to nobody else.
                input: unsafe { BorrowedFd::borrow_raw(input) }
                    .try_clone_to_owned()
                    .ok(),
                early: Mutex::default(),
            }),
            before,
            raw,
        })
    }

    /// Whether something brought the terminal back to what it was, like a panic that the program caught.
    pub fn is_restored(&self) -> bool {
        !CHANGED.load(Ordering::Acquire)
    }

    /// Whether the Backspace key sends Ctrl+H, as the terminal told the system.
    pub fn swaps_erase(&self) -> bool {
        self.before.c_cc[libc::VERASE] == 0x08
    }

    pub fn waker(&self) -> Arc<Wake> {
        self.wake.clone()
    }

    /// Lets the program have every key, and sends something to the terminal. `cleanup` is sent when all is over, however
    /// that happens.
    pub fn enter(&mut self, bytes: &[u8], cleanup: &[u8]) -> io::Result<()> {
        self.set_cleanup(cleanup);
        CHANGED.store(true, Ordering::Release);
        // SAFETY: the pointer is to a complete structure.
        check(unsafe { libc::tcsetattr(self.output, libc::TCSANOW, &self.raw) })?;
        self.write(bytes)
    }

    /// Changes what is sent when all is over.
    pub fn set_cleanup(&mut self, bytes: &[u8]) {
        // A crash may be reading the old one, so it is never freed. This happens a few times at most.
        let bytes: &'static [u8] = bytes.to_vec().leak();
        CLEANUP_LEN.store(0, Ordering::Release);
        CLEANUP.store(bytes.as_ptr().cast_mut(), Ordering::Release);
        CLEANUP_LEN.store(bytes.len(), Ordering::Release);
    }

    pub fn size(&self) -> Size {
        // SAFETY: all zeros are a valid value of this plain structure.
        let mut size: libc::winsize = unsafe { std::mem::zeroed() };
        // SAFETY: the pointer is to a structure of the kind that this request fills.
        let result = unsafe { libc::ioctl(self.output, libc::TIOCGWINSZ, &mut size) };
        if result == -1 || size.ws_col == 0 || size.ws_row == 0 {
            return Size {
                columns: 80,
                rows: 24,
                cell: None,
            };
        }
        let (width, height) = (size.ws_xpixel / size.ws_col, size.ws_ypixel / size.ws_row);
        Size {
            columns: size.ws_col.into(),
            rows: size.ws_row.into(),
            cell: (width > 0 && height > 0).then_some((width.into(), height.into())),
        }
    }

    /// Sends something. What the terminal doesn't take at once is sent by [`wait`](Self::wait).
    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        if !self.left.is_empty() {
            self.left.extend_from_slice(bytes);
            return Ok(());
        }
        let sent = self.send(bytes)?;
        self.left.extend_from_slice(&bytes[sent..]);
        Ok(())
    }

    /// Sends as much as the terminal takes.
    fn send(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.is_gone || self.is_restored() {
            // Nobody sees it, or it isn't the program's anymore, and everything is painted again when it is.
            return Ok(bytes.len());
        }
        match write_some(self.output, bytes) {
            Err(e) if matches!(e.raw_os_error(), Some(libc::EIO | libc::ENXIO)) => {
                self.is_gone = true;
                Ok(bytes.len())
            }
            other => other,
        }
    }

    /// Whether it hasn't taken everything yet, so that more would only be seen late.
    pub fn is_behind(&self) -> bool {
        !self.left.is_empty()
    }

    /// Lets the terminal take the rest. False if it takes nothing for too long, or if something else has it; a part may be
    /// missing then.
    pub fn finish(&mut self) -> bool {
        let left = std::mem::take(&mut self.left);
        let is_there = !self.is_gone && !self.is_restored();
        left.is_empty() || is_there && write_in_time(self.output, &left).unwrap_or(false)
    }

    /// Drops what it hasn't taken yet.
    pub fn drop_rest(&mut self) {
        self.left.clear();
    }

    /// Appends what can be read now. False if there will never be anything again.
    pub fn read(&mut self, to: &mut Vec<u8>) -> io::Result<bool> {
        let mut early = self.wake.early();
        if !early.is_empty() {
            to.append(&mut early);
            return Ok(true);
        }
        read(self.input, to)
    }

    /// Waits until something happens, or some milliseconds have passed. Meanwhile it sends what is left.
    pub fn wait(&mut self, ms: Option<f64>) -> io::Result<Woken> {
        let end = ms.map(|ms| now() + ms);
        while !self.is_gone {
            let ms = match self.wake.early().is_empty() {
                true => end.map(|end| (end - now()).max(0.0)),
                false => Some(0.0),
            };
            let was_behind = self.is_behind();
            let files = Files {
                input: self.input,
                pipe: self.pipe.as_raw_fd(),
                output: was_behind.then_some(self.output),
            };
            let ready = match files.wait(ms) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => Ready {
                    pipe: true,
                    ..Ready::default()
                },
                other => other?,
            };
            if ready.output {
                let left = std::mem::take(&mut self.left);
                let sent = self.send(&left)?;
                self.left = left;
                self.left.drain(..sent);
            }
            if ready.input || ready.pipe || !ready.output || !self.is_behind() {
                return Ok(self.woken(ready));
            }
        }
        Ok(Woken {
            ended: Some(libc::SIGHUP),
            ..Woken::default()
        })
    }

    fn woken(&self, ready: Ready) -> Woken {
        let has_early = !self.wake.early().is_empty();
        let mut out = Woken {
            input: ready.input || has_early,
            ..Woken::default()
        };
        // One can come after the files were looked at.
        if !ready.pipe && ARRIVED.load(Ordering::Acquire) == 0 {
            return out;
        }
        let mut buffer = [0_u8; 64];
        let pipe = self.pipe.as_raw_fd();
        // SAFETY: the pointer and the length are those of the buffer. It doesn't block.
        while unsafe { libc::read(pipe, buffer.as_mut_ptr().cast(), buffer.len()) } > 0 {}
        out.woken = self.wake.is_set.swap(false, Ordering::AcqRel);
        let arrived = ARRIVED.swap(0, Ordering::AcqRel);
        let has = |n: usize| arrived >> n & 1 != 0;
        (out.resized, out.suspend, out.resumed) = (has(0), has(STOPS), has(CONTINUED));
        // What came while the program was stopped was for the shell, which has read it: to read now could wait forever. If
        // there is more, it is still there the next time.
        out.input &= has_early || !out.resumed && !out.suspend;
        out.ended = (ENDS..NOTED.len()).find(|n| has(*n)).map(|n| NOTED[n]);
        out
    }

    /// Whether somebody could continue the program if it stopped.
    pub fn can_stop(&self) -> bool {
        // A shell gives each job a group of its own. A program in the group that began the session has no shell around it, and the
        // system never stops it.
        // SAFETY: neither has conditions.
        let is_job = unsafe { libc::getpgrp() != libc::getsid(0) };
        is_job && self.signals[STOPS].sa_sigaction != libc::SIG_IGN
    }

    /// Stops the program until someone continues it. The terminal has to be clean. Returns the signal if it is the end
    /// instead: a shell continues a stopped program in the background to end it.
    pub fn stop(&mut self) -> Option<i32> {
        if self.can_stop() {
            ARRIVED.fetch_and(!(1 << CONTINUED), Ordering::AcqRel);
            // All of the job, as the terminal itself would do it: also a pipe that it is in.
            // SAFETY: neither has conditions. The first lets the signal stop the program as if it knew nothing of it.
            unsafe {
                libc::signal(libc::SIGTSTP, libc::SIG_DFL);
                libc::kill(0, libc::SIGTSTP);
            }
            // If this isn't the first thread, another one stops the program, maybe a little later. And if nobody could
            // continue it, the system doesn't let it stop.
            for _ in 0..STEPS / 4 {
                if ARRIVED.load(Ordering::Acquire) >> CONTINUED & 1 != 0 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(STEP.into()));
            }
            // Here it goes on.
            let noted = action(note as *const (), libc::SA_RESTART);
            // SAFETY: as in `note_signals`.
            unsafe { libc::sigaction(libc::SIGTSTP, &noted, std::ptr::null_mut()) };
        }
        let arrived = ARRIVED.fetch_and(!0b111, Ordering::AcqRel);
        let mut now = *self.before;
        // SAFETY: the pointer is to a complete structure.
        if unsafe { libc::tcgetattr(self.output, &mut now) } == 0 {
            // The shell may have changed it.
            self.raw.c_cflag = now.c_cflag;
        }
        let ended = (ENDS..NOTED.len()).find(|n| arrived >> n & 1 != 0);
        ended.map(|n| NOTED[n])
    }

    /// Ends the program the way in which the signal would have. Only returns for a signal that ends nothing.
    pub fn die(self, signal: i32) {
        restore();
        // SAFETY: neither has conditions.
        unsafe {
            libc::signal(signal, libc::SIG_DFL);
            libc::raise(signal);
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        restore();
        for (signal, before) in NOTED.iter().zip(&self.signals) {
            // SAFETY: that is what the system said was there.
            unsafe { libc::sigaction(*signal, before, std::ptr::null_mut()) };
        }
        PIPE.store(-1, Ordering::Release);
        OUTPUT.store(-1, Ordering::Release);
    }
}

/// Reads what there is. False if the terminal is gone.
fn read(input: RawFd, to: &mut Vec<u8>) -> io::Result<bool> {
    let mut buffer = [0; 4096];
    // SAFETY: the pointer and the length are those of the buffer.
    let count = unsafe { libc::read(input, buffer.as_mut_ptr().cast(), buffer.len()) };
    match usize::try_from(count) {
        Ok(0) => Ok(false),
        Ok(count) => {
            to.extend_from_slice(&buffer[..count]);
            Ok(true)
        }
        Err(_) => {
            let error = io::Error::last_os_error();
            match error.kind() {
                io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock => Ok(true),
                _ if error.raw_os_error() == Some(libc::EIO) => Ok(false),
                _ => Err(error),
            }
        }
    }
}

/// Whether there is something to read now.
fn has_input(input: RawFd) -> bool {
    let files = Files {
        input,
        pipe: input,
        output: None,
    };
    files.wait(Some(0.0)).is_ok_and(|ready| ready.input)
}

/// What to wait for.
struct Files {
    input: RawFd,
    pipe: RawFd,
    /// Only if there is something to write.
    output: Option<RawFd>,
}

/// Which of the [`Files`] have something to read, or take something.
#[derive(Clone, Copy, Debug, Default)]
struct Ready {
    input: bool,
    pipe: bool,
    output: bool,
}

impl Files {
    #[cfg(not(target_vendor = "apple"))]
    fn wait(&self, ms: Option<f64>) -> io::Result<Ready> {
        let poll = |fd: RawFd, events| libc::pollfd {
            fd,
            events,
            revents: 0,
        };
        let mut polls = [
            poll(self.input, libc::POLLIN),
            poll(self.pipe, libc::POLLIN),
            // One below 0 is left out.
            poll(self.output.unwrap_or(-1), libc::POLLOUT),
        ];
        let ms = ms.map_or(-1, |ms| ms.ceil().clamp(0.0, 1e9) as i32);
        // SAFETY: the pointer is to as many of them as the length says.
        check(unsafe { libc::poll(polls.as_mut_ptr(), polls.len() as _, ms) })?;
        let [input, pipe, output] = polls.map(|poll| poll.revents != 0);
        Ok(Ready {
            input,
            pipe,
            output,
        })
    }

    /// The same. `poll` doesn't work for terminals there.
    #[cfg(target_vendor = "apple")]
    fn wait(&self, ms: Option<f64>) -> io::Result<Ready> {
        let output = self.output.unwrap_or(-1);
        let last = self.input.max(self.pipe).max(output);
        if last >= libc::FD_SETSIZE as RawFd {
            return Err(io::ErrorKind::Unsupported.into());
        }
        // SAFETY: a set of files is a plain structure for which all zeros are valid, and all files fit, as was checked.
        // The pointers are to what is on the stack here, or null.
        unsafe {
            let mut reads: libc::fd_set = std::mem::zeroed();
            let mut writes: libc::fd_set = std::mem::zeroed();
            libc::FD_SET(self.input, &mut reads);
            libc::FD_SET(self.pipe, &mut reads);
            if output >= 0 {
                libc::FD_SET(output, &mut writes);
            }
            let mut time = libc::timeval {
                tv_sec: 0,
                tv_usec: 0,
            };
            let time = match ms {
                Some(ms) => {
                    let us = (ms.clamp(0.0, 1e9) * 1000.0).ceil() as i64;
                    time.tv_sec = (us / 1_000_000) as _;
                    time.tv_usec = (us % 1_000_000) as _;
                    &mut time as *mut _
                }
                None => std::ptr::null_mut(),
            };
            let none = std::ptr::null_mut();
            check(libc::select(last + 1, &mut reads, &mut writes, none, time))?;
            Ok(Ready {
                input: libc::FD_ISSET(self.input, &reads),
                pipe: libc::FD_ISSET(self.pipe, &reads),
                output: output >= 0 && libc::FD_ISSET(output, &writes),
            })
        }
    }
}

unsafe extern "C" {
    /// Finds out which time zone the system has now. Only some systems have it in `libc`.
    fn tzset();
}

pub(crate) fn utc_offset(at: f64) -> f64 {
    let seconds = (at / 1000.0).floor() as libc::time_t;
    // SAFETY: all zeros are valid for this plain structure, and `localtime_r` only writes to it. It may go on with the time zone
    // that was right when it was first called, unless `tzset` looks again. That reads the environment, which nothing here changes.
    unsafe {
        tzset();
        let mut parts: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&raw const seconds, &raw mut parts).is_null() {
            return 0.0;
        }
        parts.tm_gmtoff as f64 * 1000.0
    }
}
