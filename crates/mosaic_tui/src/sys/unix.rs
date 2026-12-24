//! Terminals on Unix: termios, signals and a pipe to wake up from.

use std::fs::File;
use std::io::{self, IsTerminal};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Once};

use super::{Size, Woken};

/// Signals that arrived, one bit each: see [`NOTED`].
static ARRIVED: AtomicU32 = AtomicU32::new(0);
/// The end of the pipe that signals are written to.
static PIPE: AtomicI32 = AtomicI32::new(-1);
/// The terminal is not as the program found it.
static CHANGED: AtomicBool = AtomicBool::new(false);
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

/// Writes everything, also if a signal comes in between. Can be called from a signal handler.
fn write_all(fd: RawFd, mut bytes: &[u8]) -> io::Result<()> {
    while !bytes.is_empty() {
        // SAFETY: the pointer and the length are those of a slice.
        let written = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
        if written >= 0 {
            bytes = &bytes[written as usize..];
            continue;
        }
        let error = io::Error::last_os_error();
        match error.kind() {
            io::ErrorKind::Interrupted => {}
            io::ErrorKind::WouldBlock => {
                // Someone else made it non-blocking.
                let mut poll = libc::pollfd {
                    fd,
                    events: libc::POLLOUT,
                    revents: 0,
                };
                // SAFETY: the pointer is to one of them, as the length says.
                unsafe { libc::poll(&mut poll, 1, 1000) };
            }
            _ => return Err(error),
        }
    }
    Ok(())
}

/// Brings the terminal back to what it was. Can be called at any time, from any thread, and from signal handlers. Does
/// nothing if there is nothing to do.
pub(crate) fn restore() {
    if !CHANGED.swap(false, Ordering::AcqRel) {
        return;
    }
    let fd = OUTPUT.load(Ordering::Acquire);
    let (bytes, len) = (
        CLEANUP.load(Ordering::Acquire),
        CLEANUP_LEN.load(Ordering::Acquire),
    );
    if !bytes.is_null() {
        // SAFETY: `set_cleanup` stored the pointer and length of a leaked slice, longer ones after the pointer to them.
        let bytes = unsafe { std::slice::from_raw_parts(bytes, len) };
        let _ = write_all(fd, bytes);
    }
    let modes = MODES.load(Ordering::Acquire);
    if !modes.is_null() {
        // SAFETY: `open` stored a leaked box, and nothing changes what is in it.
        unsafe { libc::tcsetattr(fd, libc::TCSADRAIN, modes) };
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

/// What a handler is that wants to know more than the signal.
type Handler = extern "C" fn(i32, *const libc::siginfo_t, *mut libc::c_void);

extern "C" fn crash(signal: i32, info: *const libc::siginfo_t, context: *mut libc::c_void) {
    restore();
    let before = CRASHES
        .iter()
        .position(|s| *s == signal)
        .map_or(std::ptr::null_mut(), |n| BEFORE[n].load(Ordering::Acquire));
    // SAFETY: these functions may be called from a signal handler, and the pointer is null or to a leaked box. Its
    // handler gets what the system would have given it, and is one of this kind if the flag says so.
    unsafe {
        // The one of the standard library says that the stack is full, and doesn't return then.
        if let Some(before) = before.as_ref()
            && before.sa_flags & libc::SA_SIGINFO != 0
        {
            std::mem::transmute::<usize, Handler>(before.sa_sigaction)(signal, info, context);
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

/// Handles signals that the program waits for, or no longer.
fn handle_signals(on: bool) {
    let noted = action(note as *const (), libc::SA_RESTART);
    for signal in NOTED {
        // SAFETY: the action is valid, and its handler only calls functions that are allowed there.
        unsafe {
            if on {
                let mut before: libc::sigaction = std::mem::zeroed();
                libc::sigaction(signal, std::ptr::null(), &mut before);
                // `nohup` and the like have a reason.
                let is_end = matches!(signal, libc::SIGHUP | libc::SIGINT | libc::SIGQUIT);
                if is_end && before.sa_sigaction == libc::SIG_IGN {
                    continue;
                }
                libc::sigaction(signal, &noted, std::ptr::null_mut());
            } else {
                libc::signal(signal, libc::SIG_DFL);
            }
        }
    }
}

/// Wakes a waiting [`Terminal`] from any thread.
pub(crate) struct Wake {
    fd: OwnedFd,
    is_set: AtomicBool,
}

impl Wake {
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
    /// Opened if the standard input or output is something else.
    _own: Option<File>,
    pipe: OwnedFd,
    wake: Arc<Wake>,
    /// The modes that it had, and those for the program.
    before: &'static libc::termios,
    raw: libc::termios,
}

impl Terminal {
    /// Whether the output of the program goes to a terminal.
    pub fn is_there() -> bool {
        io::stdout().is_terminal()
    }

    /// Takes over the terminal. Nothing is sent to it yet.
    pub fn open() -> io::Result<Self> {
        let output = libc::STDOUT_FILENO;
        let (input, own) = if io::stdin().is_terminal() {
            (libc::STDIN_FILENO, None)
        } else {
            // What the program is given through a pipe is its own business.
            let tty = File::open("/dev/tty")?;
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
        // They are needed until the very end, whatever that is.
        let before: &'static libc::termios = Box::leak(Box::new(before));
        MODES.store(std::ptr::from_ref(before).cast_mut(), Ordering::Release);
        install();
        handle_signals(true);
        Ok(Self {
            input,
            output,
            _own: own,
            pipe,
            wake: Arc::new(Wake {
                fd: writer,
                is_set: AtomicBool::new(false),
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
        check(unsafe { libc::tcsetattr(self.output, libc::TCSADRAIN, &self.raw) })?;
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

    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        write_all(self.output, bytes)
    }

    /// Appends what can be read now. False if there will never be anything again.
    pub fn read(&mut self, to: &mut Vec<u8>) -> io::Result<bool> {
        let mut buffer = [0; 4096];
        // SAFETY: the pointer and the length are those of the buffer.
        let count = unsafe { libc::read(self.input, buffer.as_mut_ptr().cast(), buffer.len()) };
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

    /// Waits until something happens, or some milliseconds have passed.
    pub fn wait(&mut self, ms: Option<f64>) -> io::Result<Woken> {
        let (input, pipe) = (self.input, self.pipe.as_raw_fd());
        let (has_input, has_signal) = match wait_for([input, pipe], ms) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => (false, true),
            other => {
                let [input, pipe] = other?;
                (input, pipe)
            }
        };
        let mut out = Woken {
            input: has_input,
            ..Woken::default()
        };
        // One can come after the files were looked at.
        if !has_signal && ARRIVED.load(Ordering::Acquire) == 0 {
            return Ok(out);
        }
        let mut buffer = [0_u8; 64];
        // SAFETY: the pointer and the length are those of the buffer. It doesn't block.
        while unsafe { libc::read(pipe, buffer.as_mut_ptr().cast(), buffer.len()) } > 0 {}
        out.woken = self.wake.is_set.swap(false, Ordering::AcqRel);
        let arrived = ARRIVED.swap(0, Ordering::AcqRel);
        let has = |n: usize| arrived >> n & 1 != 0;
        (out.resized, out.suspend, out.resumed) = (has(0), has(1), has(2));
        // What came while the program was stopped was for the shell, which has read it: to read now could wait forever. If there is more, it
        // is still there the next time.
        out.input &= !out.resumed;
        out.ended = (ENDS..NOTED.len()).find(|n| has(*n)).map(|n| NOTED[n]);
        Ok(out)
    }

    /// Stops the program until someone continues it. The terminal has to be clean.
    pub fn stop(&mut self) {
        // All of the job, as the terminal itself would do it: also a pipe that it is in.
        // SAFETY: neither has conditions. The first lets the signal stop the program as if it knew nothing of it.
        unsafe {
            libc::signal(libc::SIGTSTP, libc::SIG_DFL);
            libc::kill(0, libc::SIGTSTP);
        }
        // Here it goes on.
        handle_signals(true);
        ARRIVED.fetch_and(!0b111, Ordering::AcqRel);
        let mut now = *self.before;
        // SAFETY: the pointer is to a complete structure.
        if unsafe { libc::tcgetattr(self.output, &mut now) } == 0 {
            // The shell may have changed it.
            self.raw.c_cflag = now.c_cflag;
        }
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
        handle_signals(false);
        PIPE.store(-1, Ordering::Release);
    }
}

/// Which of the files have something to read.
#[cfg(not(target_vendor = "apple"))]
fn wait_for(files: [RawFd; 2], ms: Option<f64>) -> io::Result<[bool; 2]> {
    let mut polls = files.map(|fd| libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    });
    let ms = ms.map_or(-1, |ms| ms.ceil().clamp(0.0, 1e9) as i32);
    // SAFETY: the pointer is to two of them, as the length says.
    check(unsafe { libc::poll(polls.as_mut_ptr(), 2, ms) })?;
    Ok(polls.map(|poll| poll.revents != 0))
}

/// The same. `poll` doesn't work for terminals there.
#[cfg(target_vendor = "apple")]
fn wait_for(files: [RawFd; 2], ms: Option<f64>) -> io::Result<[bool; 2]> {
    if files.iter().any(|fd| *fd >= libc::FD_SETSIZE as RawFd) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    // SAFETY: a set of files is a plain structure for which all zeros are valid, and all files fit, as was checked. The
    // pointers are to what is on the stack here, or null.
    unsafe {
        let mut set: libc::fd_set = std::mem::zeroed();
        files.iter().for_each(|fd| libc::FD_SET(*fd, &mut set));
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
        check(libc::select(
            files[0].max(files[1]) + 1,
            &mut set,
            none,
            none,
            time,
        ))?;
        Ok(files.map(|fd| libc::FD_ISSET(fd, &set)))
    }
}
