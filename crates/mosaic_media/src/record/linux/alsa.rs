//! ALSA, for systems without a sound server.

use std::ffi::{CStr, c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::path::Path;
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use super::super::{Device, RATE, Refusal, Take};
use crate::dl::library;
use crate::threads;

const CAPTURE: c_int = 1;
/// 32-bit floats in the order of this machine.
const FLOAT: c_int = if cfg!(target_endian = "little") {
    14
} else {
    15
};
/// The samples of the channels alternate.
const INTERLEAVED: c_int = 3;
/// How much fits into the buffer, in microseconds.
const LATENCY: c_uint = 100_000;
/// How many samples are read at once: 20 ms.
const PIECE: usize = RATE as usize / 50;

library! {
    Alsa c"libasound.so.2" {
        fn snd_pcm_open(*mut *mut c_void, *const c_char, c_int, c_int) -> c_int;
        fn snd_pcm_set_params(*mut c_void, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int;
        fn snd_pcm_readi(*mut c_void, *mut c_void, c_ulong) -> c_long;
        fn snd_pcm_recover(*mut c_void, c_int, c_int) -> c_int;
        fn snd_pcm_drop(*mut c_void) -> c_int;
        fn snd_pcm_close(*mut c_void) -> c_int;
        fn snd_strerror(c_int) -> *const c_char;
    }
}

struct Pcm {
    alsa: &'static Alsa,
    handle: *mut c_void,
}

// SAFETY: one thread at a time uses it.
unsafe impl Send for Pcm {}

impl Drop for Pcm {
    fn drop(&mut self) {
        // SAFETY: it is open, and nobody uses it after this.
        unsafe {
            (self.alsa.snd_pcm_drop)(self.handle);
            (self.alsa.snd_pcm_close)(self.handle);
        }
    }
}

fn why(alsa: &Alsa, number: c_int) -> Refusal {
    match -number {
        libc::EACCES | libc::EPERM => Refusal::Refused,
        libc::ENOENT | libc::ENODEV | libc::ENXIO => Refusal::NotFound,
        _ => {
            // SAFETY: the library has a text for every number.
            let text = unsafe { CStr::from_ptr((alsa.snd_strerror)(number)) };
            Refusal::Failed(text.to_string_lossy().into_owned())
        }
    }
}

impl Pcm {
    fn open(alsa: &'static Alsa) -> Result<Self, Refusal> {
        let mut handle = null_mut();
        // SAFETY: the pointer is valid, and the name is a C string.
        let result = unsafe { (alsa.snd_pcm_open)(&mut handle, c"default".as_ptr(), CAPTURE, 0) };
        if result < 0 || handle.is_null() {
            return Err(why(alsa, result));
        }
        let this = Self { alsa, handle };
        // SAFETY: it is open.
        let result =
            unsafe { (alsa.snd_pcm_set_params)(handle, FLOAT, INTERLEAVED, 1, RATE, 1, LATENCY) };
        if result < 0 {
            return Err(why(alsa, result));
        }
        Ok(this)
    }

    /// Reads the next samples, which takes as long as they do. `None` if the device is gone.
    fn read(&self, samples: &mut [f32]) -> Option<usize> {
        // SAFETY: the device is open, and there is room for so many.
        let count = unsafe {
            (self.alsa.snd_pcm_readi)(
                self.handle,
                samples.as_mut_ptr().cast(),
                samples.len() as c_ulong,
            )
        };
        if let Ok(count) = usize::try_from(count) {
            return Some(count);
        }
        // The computer was too slow, or it has slept. SAFETY: the device is open.
        let result = unsafe { (self.alsa.snd_pcm_recover)(self.handle, count as c_int, 1) };
        (result >= 0).then_some(0)
    }
}

struct Card {
    is_closing: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Device for Card {
    fn is_lost(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        self.is_closing.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            // What it still reads belongs to the recording, and many cards can be open only once.
            let _ = thread.join();
        }
    }
}

/// Whether there could be a device. If not, the library would complain in the terminal.
fn is_likely() -> bool {
    let own = std::env::home_dir().is_some_and(|home| home.join(".asoundrc").exists());
    own || Path::new("/dev/snd").exists() || std::env::var_os("ALSA_CONFIG_PATH").is_some()
}

pub(super) fn open(mut take: Take) -> Result<Box<dyn Device>, Refusal> {
    if !is_likely() {
        return Err(Refusal::NotFound);
    }
    let pcm = Pcm::open(Alsa::get().ok_or(Refusal::Unsupported)?)?;
    let is_closing = Arc::new(AtomicBool::new(false));
    let closing = Arc::clone(&is_closing);
    let run = move || {
        let mut samples = [0.0; PIECE];
        while !closing.load(Ordering::Relaxed) {
            let Some(count) = pcm.read(&mut samples) else {
                return;
            };
            take(&samples[..count]);
        }
    };
    let thread = threads::begin("sound card", Box::new(run));
    let thread = thread.ok_or_else(|| Refusal::Failed("no thread".to_owned()))?;
    Ok(Box::new(Card {
        is_closing,
        thread: Some(thread),
    }))
}
