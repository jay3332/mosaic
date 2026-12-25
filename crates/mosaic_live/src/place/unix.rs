//! Sockets in a folder that only its owner can open. Their names are numbers.

use std::fs::{self, DirBuilder};
use std::io::{self, ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::Nobody;
use crate::wire::Timed;

/// `/run/user/1000/mosaic` where the system makes one for each user, and else `/tmp/mosaic-1000`. Not what variables say: a tool is often
/// started in another way than the program.
#[cfg(not(target_os = "macos"))]
pub(crate) fn folders() -> Vec<PathBuf> {
    let user = user();
    let run = PathBuf::from(format!("/run/user/{user}"));
    let of_system = is_mine(&run).unwrap_or(false).then(|| run.join("mosaic"));
    let shared = PathBuf::from(format!("/tmp/mosaic-{user}"));
    of_system.into_iter().chain([shared]).collect()
}

/// In the folder for temporary files that the system makes for each user.
#[cfg(target_os = "macos")]
pub(crate) fn folders() -> Vec<PathBuf> {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let mut path = vec![0_u8; libc::PATH_MAX as usize];
    // SAFETY: the system writes at most as many bytes as it is told, and `path` has that many.
    let length = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_TEMP_DIR,
            path.as_mut_ptr().cast(),
            path.len(),
        )
    };
    let shared = PathBuf::from(format!("/tmp/mosaic-{}", user()));
    if length < 2 || length > path.len() {
        return vec![shared];
    }
    // Without the zero at the end.
    path.truncate(length - 1);
    vec![
        PathBuf::from(OsString::from_vec(path)).join("mosaic"),
        shared,
    ]
}

fn user() -> u32 {
    // SAFETY: it only gives a number, and can't fail.
    unsafe { libc::geteuid() }
}

/// Whether something is a folder of this user, and no link to one.
fn is_mine(folder: &Path) -> io::Result<bool> {
    let about = fs::symlink_metadata(folder)?;
    Ok(about.is_dir() && about.uid() == user())
}

/// Makes the folder if it isn't there, and makes sure that nobody else can put anything into it.
pub(crate) fn prepare(folder: &Path) -> io::Result<()> {
    match DirBuilder::new().mode(0o700).create(folder) {
        Err(why) if why.kind() != ErrorKind::AlreadyExists => return Err(why),
        _ => {}
    }
    check(folder)
}

fn check(folder: &Path) -> io::Result<()> {
    let is_closed = fs::symlink_metadata(folder)?.mode() & 0o077 == 0;
    if is_mine(folder)? && is_closed {
        return Ok(());
    }
    let why = "it has to be a folder that only you can open";
    Err(io::Error::new(ErrorKind::PermissionDenied, why))
}

/// The numbers that something waits at, or has waited: a program that was killed leaves its own behind. Nothing if there is no folder.
pub(crate) fn waiting(folder: &Path) -> io::Result<Vec<u32>> {
    match check(folder) {
        Err(why) if why.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        result => result?,
    }
    let mut numbers = Vec::new();
    for entry in fs::read_dir(folder)? {
        let name = entry?.file_name();
        numbers.extend(name.to_str().and_then(|name| name.parse::<u32>().ok()));
    }
    numbers.sort_unstable();
    Ok(numbers)
}

/// Waits for tools in a folder that is [ready](prepare). Whoever calls this has made sure that nobody else waits at this number.
pub(crate) fn listen(folder: &Path, number: u32) -> io::Result<Listener> {
    let path = folder.join(number.to_string());
    match fs::remove_file(&path) {
        Err(why) if why.kind() != ErrorKind::NotFound => return Err(why),
        _ => {}
    }
    Ok(Listener {
        socket: UnixListener::bind(&path)?,
        path,
        is_over: AtomicBool::new(false),
    })
}

/// Goes to the program with this number.
pub(crate) fn connect(folder: &Path, number: u32) -> Result<Stream, Nobody> {
    check(folder).map_err(|why| match why.kind() {
        ErrorKind::NotFound => Nobody::Gone,
        _ => Nobody::Failed(why),
    })?;
    let socket = UnixStream::connect(folder.join(number.to_string()));
    let socket = socket.map_err(|why| match why.kind() {
        ErrorKind::NotFound | ErrorKind::ConnectionRefused => Nobody::Gone,
        _ => Nobody::Failed(why),
    })?;
    match is_same_user(&socket) {
        Ok(true) => Ok(Stream(socket)),
        Ok(false) => Err(Nobody::Stranger),
        Err(why) => Err(Nobody::Failed(why)),
    }
}

/// Whether the other side is a program of the same user.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn is_same_user(socket: &UnixStream) -> io::Result<bool> {
    let mut about = libc::ucred {
        pid: 0,
        uid: u32::MAX,
        gid: u32::MAX,
    };
    let mut length = size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: `about` is what this option gives, and `length` says how large it is.
    let result = unsafe {
        libc::getsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut about).cast(),
            &raw mut length,
        )
    };
    match result {
        0 => Ok(about.uid == user()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// Whether the other side is a program of the same user.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn is_same_user(socket: &UnixStream) -> io::Result<bool> {
    let (mut uid, mut gid) = (u32::MAX, u32::MAX);
    // SAFETY: both places are there to be written to, and the socket is open.
    let result = unsafe { libc::getpeereid(socket.as_raw_fd(), &raw mut uid, &raw mut gid) };
    match result {
        0 => Ok(uid == user()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// A place at which a program waits for tools. Tools don't find it any more when this is gone.
#[derive(Debug)]
pub(crate) struct Listener {
    socket: UnixListener,
    path: PathBuf,
    is_over: AtomicBool,
}

impl Listener {
    /// Waits for a tool of the same user. `None` after [`end`](Self::end).
    pub fn accept(&self) -> io::Result<Option<Stream>> {
        loop {
            let (socket, _) = self.socket.accept()?;
            if self.is_over.load(Ordering::SeqCst) {
                return Ok(None);
            }
            if is_same_user(&socket).unwrap_or(false) {
                return Ok(Some(Stream(socket)));
            }
        }
    }

    /// Ends [`accept`](Self::accept) in the thread that is in it.
    pub fn end(&self) {
        self.is_over.store(true, Ordering::SeqCst);
        // It looks around when somebody comes.
        let _ = UnixStream::connect(&self.path);
        let _ = fs::remove_file(&self.path);
    }
}

/// A line to the other side.
#[derive(Debug)]
pub(crate) struct Stream(UnixStream);

impl Stream {
    /// The same line for another thread.
    pub fn another(&self) -> io::Result<Self> {
        self.0.try_clone().map(Self)
    }

    /// Ends it for both sides.
    pub fn end(&self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

impl Read for Stream {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        self.0.read(to)
    }
}

impl Write for Stream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Timed for Stream {
    fn wait_at_most(&mut self, time: Option<Duration>) -> io::Result<()> {
        // No time at all would be for ever.
        let time = time.map(|time| time.max(Duration::from_millis(1)));
        match self.0.set_read_timeout(time) {
            // macOS changes nothing about a socket any more when the other side is gone. What that one has said can still be read, and
            // nothing waits after it.
            Err(why) if why.kind() == ErrorKind::InvalidInput => Ok(()),
            result => result,
        }
    }
}
