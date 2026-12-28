//! Named pipes that only their user can open. The names have the user and the folder in them, and end with a number.
//!
//! The names of pipes belong to the whole computer, so another user could take one first. So the tool looks whom the pipe belongs to,
//! and doesn't let the other side act as this user.

use std::fs;
use std::io::{self, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    ERROR_BROKEN_PIPE, ERROR_FILE_NOT_FOUND, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_BUSY,
    ERROR_PIPE_CONNECTED, ERROR_PIPE_NOT_CONNECTED, GENERIC_READ, GENERIC_WRITE, GetLastError,
    HANDLE, INVALID_HANDLE_VALUE, LocalFree, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, OWNER_SECURITY_INFORMATION, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
    PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
};
use windows_sys::Win32::System::IO::{
    CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    WaitNamedPipeW,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, INFINITE, OpenProcessToken,
};

use super::Nobody;
use crate::wire::Timed;

/// What a pipe keeps until the other side takes it, in bytes.
const ROOM: u32 = 1 << 16;
/// How often and how long to wait for a program that talks to another tool at this moment, in ms.
const TRIES: u32 = 10;
const TRY: u32 = 100;

/// Where the numbers of programs are kept.
pub(crate) fn folders() -> Vec<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    vec![local.unwrap_or_else(std::env::temp_dir).join("Mosaic")]
}

/// Text as the system takes it, with a zero at the end.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A text of the system up to its zero, which is given back.
///
/// # Safety
/// `text` comes from a function that says that `LocalFree` frees it, and nobody uses it after this.
unsafe fn taken(text: *mut u16) -> String {
    // SAFETY: as above, there is a zero at its end.
    let units = unsafe {
        let length = (0..).take_while(|at| *text.add(*at) != 0).count();
        std::slice::from_raw_parts(text, length)
    };
    let out = String::from_utf16_lossy(units);
    // SAFETY: as above.
    unsafe { LocalFree(text.cast()) };
    out
}

/// A user as text: `S-1-5-21-…`.
///
/// # Safety
/// `sid` is one.
unsafe fn name_of(sid: PSID) -> io::Result<String> {
    let mut text = null_mut();
    // SAFETY: `sid` is one, and `text` is written if it works.
    if unsafe { ConvertSidToStringSidW(sid, &raw mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: that function says so.
    Ok(unsafe { taken(text) })
}

/// The user of this program.
fn user() -> io::Result<String> {
    let mut token: HANDLE = null_mut();
    // SAFETY: the handle of this process is always there, and `token` is written if it works.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: it was just opened, and nobody else has it.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    // Numbers of 8 bytes, because what comes begins with an address.
    let mut about = [0_u64; 32];
    let mut length = 0;
    // SAFETY: the system writes at most as many bytes as it is told, and `about` has that many.
    let result = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            about.as_mut_ptr().cast(),
            size_of_val(&about) as u32,
            &raw mut length,
        )
    };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: this is what `TokenUser` gives, and what it leads to is in `about` too.
    unsafe { name_of((*about.as_ptr().cast::<TOKEN_USER>()).User.Sid) }
}

/// The user whom a pipe belongs to.
fn owner(pipe: &OwnedHandle) -> io::Result<String> {
    let (mut owner, mut all) = (null_mut(), null_mut());
    // SAFETY: the pipe is open. `owner` leads into `all`, which is freed after it was read.
    unsafe {
        let error = GetSecurityInfo(
            pipe.as_raw_handle(),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &raw mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &raw mut all,
        );
        if error != 0 {
            return Err(io::Error::from_raw_os_error(error as i32));
        }
        let name = name_of(owner);
        LocalFree(all);
        name
    }
}

/// What all pipes of a user for a folder begin with. Without the folder, programs of a test would be among the others.
fn start(folder: &Path) -> io::Result<String> {
    let name = folder.to_string_lossy().to_lowercase();
    // FNV-1a. It only has to be the same in every program.
    let hash = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    Ok(format!("mosaic-{}-{hash:016x}-", user()?))
}

fn path(folder: &Path, number: u32) -> io::Result<Vec<u16>> {
    Ok(wide(&format!(r"\\.\pipe\{}{number}", start(folder)?)))
}

/// The numbers that a program waits at.
pub(crate) fn waiting(folder: &Path) -> io::Result<Vec<u32>> {
    let start = start(folder)?;
    let mut numbers = Vec::new();
    for entry in fs::read_dir(r"\\.\pipe\")? {
        let name = entry?.file_name();
        let number = name.to_str().and_then(|name| name.strip_prefix(&start));
        numbers.extend(number.and_then(|number| number.parse::<u32>().ok()));
    }
    numbers.sort_unstable();
    // There is one for each tool that a program talks to.
    numbers.dedup();
    Ok(numbers)
}

/// Makes the folder for the numbers if it isn't there. It is in one that belongs to the user.
pub(crate) fn prepare(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)
}

/// Waits for tools at a number.
pub(crate) fn listen(folder: &Path, number: u32) -> io::Result<Listener> {
    let path = path(folder, number)?;
    let next = instance(&path, FILE_FLAG_FIRST_PIPE_INSTANCE)?;
    Ok(Listener {
        path,
        next: Mutex::new(Some(next)),
        is_over: AtomicBool::new(false),
    })
}

/// A pipe for one tool, which only this user can open.
fn instance(path: &[u16], first: u32) -> io::Result<OwnedHandle> {
    let user = user()?;
    let rights = wide(&format!("O:{user}D:P(A;;GA;;;{user})"));
    let mut descriptor = null_mut();
    // SAFETY: `rights` ends with a zero, and `descriptor` is written if it works.
    let result = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            rights.as_ptr(),
            SDDL_REVISION_1,
            &raw mut descriptor,
            null_mut(),
        )
    };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    let security = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    // SAFETY: `path` ends with a zero, and `descriptor` is there until the call is over. The handle belongs to nobody else.
    unsafe {
        let pipe = CreateNamedPipeW(
            path.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | first,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            ROOM,
            ROOM,
            0,
            &raw const security,
        );
        let error = io::Error::last_os_error();
        LocalFree(descriptor);
        opened(pipe).ok_or(error)
    }
}

/// # Safety
/// The handle belongs to nobody else.
unsafe fn opened(handle: HANDLE) -> Option<OwnedHandle> {
    // SAFETY: as above.
    (handle != INVALID_HANDLE_VALUE).then(|| unsafe { OwnedHandle::from_raw_handle(handle) })
}

/// Goes to the program with this number.
pub(crate) fn connect(folder: &Path, number: u32) -> Result<Stream, Nobody> {
    let path = path(folder, number).map_err(Nobody::Failed)?;
    let pipe = open(&path)?;
    let is_same_user = owner(&pipe).and_then(|owner| Ok(owner == user()?));
    match is_same_user {
        Ok(true) => Ok(Stream { pipe, wait: None }),
        Ok(false) => Err(Nobody::Stranger),
        Err(why) => Err(Nobody::Failed(why)),
    }
}

fn open(path: &[u16]) -> Result<OwnedHandle, Nobody> {
    for _ in 0..TRIES {
        // SAFETY: `path` ends with a zero. The handle belongs to nobody else.
        let pipe = unsafe {
            opened(CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                null_mut(),
            ))
        };
        if let Some(pipe) = pipe {
            return Ok(pipe);
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error().map(|code| code as u32) {
            Some(ERROR_FILE_NOT_FOUND) => return Err(Nobody::Gone),
            // Another tool came first, and the program is about to wait again.
            Some(ERROR_PIPE_BUSY) => {
                // SAFETY: `path` ends with a zero.
                unsafe { WaitNamedPipeW(path.as_ptr(), TRY) };
            }
            _ => return Err(Nobody::Failed(error)),
        }
    }
    let busy = io::Error::from_raw_os_error(ERROR_PIPE_BUSY as i32);
    Err(Nobody::Failed(busy))
}

/// A number at which a program waits for tools.
#[derive(Debug)]
pub(crate) struct Listener {
    path: Vec<u16>,
    /// The pipe for the next tool. There is always one, so that nobody else can take the name.
    next: Mutex<Option<OwnedHandle>>,
    is_over: AtomicBool,
}

impl Listener {
    /// Waits for a tool, which can only be one of the same user. `None` after [`end`](Self::end).
    pub fn accept(&self) -> io::Result<Option<Stream>> {
        let next = |pipe| {
            let mut next = self
                .next
                .lock()
                .unwrap_or_else(|broken| broken.into_inner());
            std::mem::replace(&mut *next, pipe)
        };
        let pipe = match next(None) {
            Some(pipe) => pipe,
            None => instance(&self.path, 0)?,
        };
        let handle = pipe.as_raw_handle();
        // SAFETY: the pipe is open until the wait is over.
        let result = finish(handle, None, |about| unsafe {
            ConnectNamedPipe(handle, about)
        });
        match result.map_err(|why| (why.raw_os_error().map(|code| code as u32), why)) {
            // It came before anybody waited, or is gone already.
            Ok(_) | Err((Some(ERROR_PIPE_CONNECTED | ERROR_NO_DATA), _)) => {}
            Err((_, why)) => return Err(why),
        }
        if self.is_over.load(Ordering::SeqCst) {
            return Ok(None);
        }
        next(instance(&self.path, 0).ok());
        Ok(Some(Stream { pipe, wait: None }))
    }

    /// Ends [`accept`](Self::accept) in the thread that is in it.
    pub fn end(&self) {
        self.is_over.store(true, Ordering::SeqCst);
        // It looks around when somebody comes.
        let _ = open(&self.path);
    }
}

/// A line to the other side.
#[derive(Debug)]
pub(crate) struct Stream {
    pipe: OwnedHandle,
    wait: Option<Duration>,
}

impl Stream {
    /// The same line for another thread.
    pub fn another(&self) -> io::Result<Self> {
        Ok(Self {
            pipe: self.pipe.try_clone()?,
            wait: None,
        })
    }

    /// Ends it for both sides.
    pub fn end(&self) {
        let handle = self.pipe.as_raw_handle();
        // SAFETY: the pipe is open. On the side of a tool the second call only fails.
        unsafe {
            CancelIoEx(handle, null());
            DisconnectNamedPipe(handle);
        }
    }
}

impl Read for Stream {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        let handle = self.pipe.as_raw_handle();
        let length = u32::try_from(to.len()).unwrap_or(u32::MAX);
        // SAFETY: `finish` comes back when the system doesn't write into `to` any more.
        finish(handle, self.wait, |about| unsafe {
            ReadFile(handle, to.as_mut_ptr(), length, null_mut(), about)
        })
        .or_else(no_more)
    }
}

impl Write for Stream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let handle = self.pipe.as_raw_handle();
        let length = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
        // SAFETY: `finish` comes back when the system doesn't read from `bytes` any more.
        finish(handle, None, |about| unsafe {
            WriteFile(handle, bytes.as_ptr(), length, null_mut(), about)
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Timed for Stream {
    fn wait_at_most(&mut self, time: Option<Duration>) -> io::Result<()> {
        self.wait = time;
        Ok(())
    }
}

/// The other side has closed the pipe, which is the end and no error.
fn no_more(why: io::Error) -> io::Result<usize> {
    match why.raw_os_error().map(|code| code as u32) {
        Some(ERROR_BROKEN_PIPE | ERROR_PIPE_NOT_CONNECTED) => Ok(0),
        _ => Err(why),
    }
}

/// Begins something that takes time, and waits for its end: how many bytes there were. The system has nothing to do with it any more when
/// this comes back.
fn finish(
    handle: HANDLE,
    wait: Option<Duration>,
    begin: impl FnOnce(*mut OVERLAPPED) -> i32,
) -> io::Result<usize> {
    // SAFETY: an event without a name. The handle belongs to nobody else.
    let event = unsafe { CreateEventW(null(), 1, 0, null()) };
    if event.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: as above.
    let event = unsafe { OwnedHandle::from_raw_handle(event) };
    let mut about = OVERLAPPED {
        hEvent: event.as_raw_handle(),
        ..OVERLAPPED::default()
    };
    let about: *mut OVERLAPPED = &raw mut about;
    if begin(about) == 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
            return Err(error);
        }
    }
    let ms = wait.map_or(INFINITE, |wait| {
        u32::try_from(wait.as_millis().max(1)).unwrap_or(INFINITE - 1)
    });
    let mut count = 0;
    // SAFETY: `about` belongs to what was begun with this handle, and stays until that is over: either here, or after it was canceled.
    unsafe {
        if GetOverlappedResultEx(handle, about, &raw mut count, ms, 0) != 0 {
            return Ok(count as usize);
        }
        if GetLastError() != WAIT_TIMEOUT {
            return Err(io::Error::last_os_error());
        }
        CancelIoEx(handle, about);
        // It can have come at the last moment.
        match GetOverlappedResult(handle, about, &raw mut count, 1) {
            0 => Err(io::ErrorKind::TimedOut.into()),
            _ => Ok(count as usize),
        }
    }
}
