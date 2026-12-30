//! Reads texts aloud, for native programs and for the interpreter: one text at a time, as `speech` in `std/core/speech.mos` asks for them.
//!
//! Every system has voices for that, and nothing is linked for them. Android's are written in Java, where `mosaic_rt` has them.

#[cfg_attr(not(any(unix, windows)), allow(dead_code))]
#[cfg_attr(target_os = "android", allow(dead_code))]
mod tags;

#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
#[path = "system/dispatcher.rs"]
mod system;
#[cfg(windows)]
#[path = "system/windows.rs"]
mod system;
#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "system/apple.rs"]
mod system;
#[cfg(any(target_os = "android", not(any(unix, windows))))]
mod system {
    /// There is no voice here.
    pub(crate) fn speak(_: &str, _: &str, _: &crate::Stop) -> crate::Spoken {
        crate::Spoken::Unsupported
    }
}

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

pub use mosaic_abi::Spoken;

/// How often a voice that speaks looks whether it should stop.
pub const PAUSE: Duration = Duration::from_millis(50);

/// The voices that can still be heard.
static SPEAKING: Mutex<Vec<Arc<Stop>>> = Mutex::new(Vec::new());

fn speaking() -> MutexGuard<'static, Vec<Arc<Stop>>> {
    SPEAKING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Says that nobody wants to hear the text any more.
#[derive(Debug, Default)]
pub struct Stop(AtomicBool);

impl Stop {
    /// Whether that is so.
    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    fn set(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// A text that is read aloud on a thread of its own. When this is dropped, the voice stops.
#[derive(Debug)]
pub struct Voice(Arc<Stop>);

impl Voice {
    /// Begins to read. `language` is a tag such as `de` or `en-GB`. `done` hears how it ended, on the thread, unless this is dropped before.
    pub fn new(text: String, language: String, done: impl FnOnce(Spoken) + Send + 'static) -> Self {
        Self::with(system::speak, text, language, done)
    }

    /// The same with another voice, which ends soon after its [`Stop`] is set.
    pub fn with(
        speak: fn(&str, &str, &Stop) -> Spoken,
        text: String,
        language: String,
        done: impl FnOnce(Spoken) + Send + 'static,
    ) -> Self {
        let stop = Arc::new(Stop::default());
        let own = stop.clone();
        speaking().push(stop.clone());
        std::thread::spawn(move || {
            let spoken = speak(&text, &language, &own);
            speaking().retain(|other| !Arc::ptr_eq(other, &own));
            if !own.is_set() {
                done(spoken);
            }
        });
        Self(stop)
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        self.0.set();
    }
}

/// Stops all voices, for the end of a program. Some belong to another program, and would go on after it.
pub fn stop_all() {
    speaking().iter().for_each(|stop| stop.set());
    finish();
}

/// Waits a moment until those that were dropped are silent.
pub fn finish() {
    for _ in 0..50 {
        if !speaking().iter().any(|stop| stop.is_set()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::sync::mpsc::channel;

    use super::*;

    #[test]
    fn a_voice_tells_its_end_unless_it_is_dropped() {
        fn at_once(_: &str, _: &str, _: &Stop) -> Spoken {
            Spoken::NoVoice
        }
        fn until_dropped(_: &str, _: &str, stop: &Stop) -> Spoken {
            while !stop.is_set() {
                std::thread::sleep(Duration::from_millis(1));
            }
            Spoken::Done
        }
        let (tell, told) = channel();
        let other = tell.clone();
        let short = Voice::with(at_once, "a".into(), "de".into(), move |spoken| {
            let _ = tell.send(spoken);
        });
        assert_eq!(told.recv(), Ok(Spoken::NoVoice));
        drop(short);
        let long = Voice::with(until_dropped, "a".into(), "de".into(), move |spoken| {
            let _ = other.send(spoken);
        });
        drop(long);
        finish();
        assert!(told.recv().is_err(), "nobody wants to know it any more");
    }

    /// Where a computer has no voice or no loudspeaker, any answer is right. It only has to come.
    #[test]
    fn the_voice_of_this_computer_comes_to_an_end() {
        let (tell, told) = channel();
        let voice = Voice::new("one".into(), "en-US".into(), move |spoken| {
            let _ = tell.send(spoken);
        });
        let spoken = told.recv_timeout(Duration::from_secs(60));
        // Past what `cargo test` keeps to itself.
        let _ = writeln!(std::io::stderr(), "the voice of this computer: {spoken:?}");
        assert!(spoken.is_ok());
        drop(voice);
        finish();
    }
}
