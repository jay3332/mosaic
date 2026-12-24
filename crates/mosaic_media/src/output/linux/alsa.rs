//! ALSA, for systems without a sound server.

use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::path::Path;
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use crate::linux::dl::library;
use crate::output::{Device, Fill, Moment};
use crate::play::Frame;

const RATE: u32 = 48000;
const PLAYBACK: c_int = 0;
/// 32-bit floats in the order of this machine.
const FLOAT: c_int = if cfg!(target_endian = "little") {
    14
} else {
    15
};
/// The samples of the channels alternate.
const INTERLEAVED: c_int = 3;
/// How much is ahead, in microseconds.
const LATENCY: c_uint = 50_000;
/// How many frames are written at once.
const PIECE: usize = 512;

library! {
    Alsa c"libasound.so.2" {
        fn snd_pcm_open(*mut *mut c_void, *const c_char, c_int, c_int) -> c_int;
        fn snd_pcm_set_params(*mut c_void, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int;
        fn snd_pcm_writei(*mut c_void, *const c_void, c_ulong) -> c_long;
        fn snd_pcm_recover(*mut c_void, c_int, c_int) -> c_int;
        fn snd_pcm_delay(*mut c_void, *mut c_long) -> c_int;
        fn snd_pcm_drop(*mut c_void) -> c_int;
        fn snd_pcm_close(*mut c_void) -> c_int;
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

impl Pcm {
    fn open(alsa: &'static Alsa) -> Option<Self> {
        let mut handle = null_mut();
        // SAFETY: the pointer is valid, and the name is a C string.
        let result = unsafe { (alsa.snd_pcm_open)(&mut handle, c"default".as_ptr(), PLAYBACK, 0) };
        if result < 0 || handle.is_null() {
            return None;
        }
        let this = Self { alsa, handle };
        // SAFETY: it is open.
        let result =
            unsafe { (alsa.snd_pcm_set_params)(handle, FLOAT, INTERLEAVED, 2, RATE, 1, LATENCY) };
        (result >= 0).then_some(this)
    }

    /// Writes all of it, which takes as long as it sounds. `false` if the device is gone.
    fn write(&self, mut frames: &[Frame]) -> bool {
        while !frames.is_empty() {
            // SAFETY: the device is open, and there are so many frames.
            let written = unsafe {
                (self.alsa.snd_pcm_writei)(
                    self.handle,
                    frames.as_ptr().cast(),
                    frames.len() as c_ulong,
                )
            };
            if let Ok(written) = usize::try_from(written) {
                frames = &frames[written.min(frames.len())..];
                continue;
            }
            // It ran dry, or the computer has slept. SAFETY: the device is open.
            if unsafe { (self.alsa.snd_pcm_recover)(self.handle, written as c_int, 1) } < 0 {
                return false;
            }
        }
        true
    }

    /// How many frames were written and aren't heard yet.
    fn delay(&self) -> u32 {
        let mut delay = 0;
        // SAFETY: the device is open, and the pointer is valid.
        let result = unsafe { (self.alsa.snd_pcm_delay)(self.handle, &mut delay) };
        if result == 0 {
            u32::try_from(delay).unwrap_or(0)
        } else {
            0
        }
    }
}

struct Card {
    is_closing: Arc<AtomicBool>,
    is_lost: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Device for Card {
    fn rate(&self) -> u32 {
        RATE
    }

    fn is_lost(&self) -> bool {
        self.is_lost.load(Ordering::Relaxed)
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        self.is_closing.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            // The card may be needed again at once, and many can be open only once.
            let _ = thread.join();
        }
    }
}

/// Whether there could be a device. If not, the library would complain in the terminal.
fn is_likely() -> bool {
    let own = std::env::home_dir().is_some_and(|home| home.join(".asoundrc").exists());
    own || Path::new("/dev/snd").exists() || std::env::var_os("ALSA_CONFIG_PATH").is_some()
}

pub(super) fn open(fill: impl FnOnce() -> Fill) -> Option<Box<dyn Device>> {
    if !is_likely() {
        return None;
    }
    let pcm = Pcm::open(Alsa::get()?)?;
    let mut fill = fill();
    let (is_closing, is_lost) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    let (closing, lost) = (Arc::clone(&is_closing), Arc::clone(&is_lost));
    let run = move || {
        let mut frames = [[0.0; 2]; PIECE];
        while !closing.load(Ordering::Relaxed) {
            let moment = Moment {
                rate: RATE,
                latency: pcm.delay(),
                can_wait: false,
            };
            fill(&mut frames, moment);
            if !pcm.write(&frames) {
                lost.store(true, Ordering::Relaxed);
                return;
            }
        }
    };
    let thread = thread::Builder::new()
        .name("sound card".to_owned())
        .spawn(run)
        .ok()?;
    Some(Box::new(Card {
        is_closing,
        is_lost,
        thread: Some(thread),
    }))
}
