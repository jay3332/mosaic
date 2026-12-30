//! Recordings, as `microphone` in `std/core/media.mos` asks for them. [`mosaic_media`] makes them, in programs that record something.

use crate::abi::{Heard, Op, TextRef};
#[cfg(feature = "microphone")]
use crate::core::borrow;
use crate::core::{give_bytes, give_new};
use crate::ops::{Answer, Arrival, Give, Ticket, arrive, done};
use crate::runtime::with;

/// The numbers of cases of `Sense` in the library.
#[cfg_attr(not(feature = "microphone"), allow(dead_code))]
mod what {
    pub const BEGUN: u8 = 0;
    pub const LEVEL: u8 = 1;
    pub const DONE: u8 = 2;
    pub const REFUSED: u8 = 3;
    pub const UNSUPPORTED: u8 = 4;
    pub const NOT_FOUND: u8 = 5;
    pub const CANCELLED: u8 = 6;
    pub const FAILED: u8 = 7;
    pub const SILENT: u8 = 8;
}

/// On any thread.
fn answer(ticket: Ticket, what: u8, level: f64, place: f64, data: Vec<u8>, text: String) {
    let give = move |op| {
        let heard = Heard {
            what,
            level,
            place,
            data: give_bytes(&data),
            text: give_new(&text),
        };
        done(op, heard);
    };
    arrive(Arrival::Answer(ticket, Answer::Other(Give(Box::new(give)))));
}

/// Tests and programs that nobody sees hear nothing, and their recordings go by the clock.
fn is_seen() -> bool {
    with(|rt| rt.fake.is_none())
}

#[cfg(feature = "microphone")]
mod device {
    use std::sync::{Mutex, PoisonError};
    use std::time::Duration;

    use mosaic_media::{Captured, Microphone, Recordings, Refusal};

    use super::{answer, what};
    use crate::abi::c_text;
    use crate::ops::Ticket;
    use crate::runtime::with;

    static ALL: Mutex<Option<Recordings>> = Mutex::new(None);

    /// Does something with the recordings. Nothing of the program runs meanwhile.
    pub fn recordings<R>(f: impl FnOnce(&mut Recordings) -> R) -> R {
        let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
        f(all.get_or_insert_with(|| {
            #[cfg(not(target_family = "wasm"))]
            {
                crate::ops::at_end(close);
                crate::stop::at_stop(hush);
            }
            #[cfg(target_os = "android")]
            mosaic_media::ask_with(ask);
            let app = with(|rt| rt.app);
            // SAFETY: the program has it as long as it runs.
            Recordings::new(unsafe { c_text(app.title) }, tell)
        }))
    }

    /// The device is closed when the program ends.
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    fn close() {
        let all = ALL.lock().unwrap_or_else(PoisonError::into_inner).take();
        drop(all);
    }

    /// The same for a program that has stopped, perhaps in the middle of a call.
    #[cfg(not(target_family = "wasm"))]
    fn hush() {
        let all = ALL.try_lock().ok().and_then(|mut all| all.take());
        drop(all);
    }

    /// Why the program wants to record, in its own words.
    #[cfg(target_os = "android")]
    static REASON: Mutex<String> = Mutex::new(String::new());

    /// Asks the person. It runs on a thread that may wait.
    #[cfg(target_os = "android")]
    fn ask() -> bool {
        let reason = (REASON.lock().unwrap_or_else(PoisonError::into_inner)).clone();
        crate::services::android::ask_to_record(&reason)
    }

    /// Notes the reason. Only Android leaves it to the program to show it.
    pub fn give_reason(reason: &str) {
        #[cfg(target_os = "android")]
        reason.clone_into(&mut REASON.lock().unwrap_or_else(PoisonError::into_inner));
        #[cfg(not(target_os = "android"))]
        let _ = reason;
    }

    /// Where the sound comes from, or nothing where only the clock goes on.
    pub fn source() -> Option<Microphone> {
        if super::is_seen() {
            return Some(Microphone::System);
        }
        #[cfg(feature = "headless")]
        if let Some(path) = crate::front::var("MOSAIC_MICROPHONE") {
            return Some(from_file(path.as_ref()));
        }
        None
    }

    /// `MOSAIC_MICROPHONE`: what a program without a window hears, a WAV file as the microphone gives it.
    #[cfg(feature = "headless")]
    fn from_file(path: &std::path::Path) -> Microphone {
        match std::fs::read(path) {
            Ok(file) => {
                let (samples, _) = file.get(44..).unwrap_or_default().as_chunks::<2>();
                let samples = samples
                    .iter()
                    .map(|s| f32::from(i16::from_le_bytes(*s)) / 32_768.0);
                Microphone::Memory(samples.collect())
            }
            Err(_) => Microphone::Nothing(Refusal::NotFound),
        }
    }

    pub fn time(ms: f64) -> Duration {
        Duration::try_from_secs_f64(ms / 1000.0).unwrap_or(Duration::from_secs(1 << 30))
    }

    /// On any thread.
    fn tell(ticket: Ticket, news: Captured) {
        let ms = |length: Duration| length.as_secs_f64() * 1000.0;
        let only = |what| (what, 0.0, 0.0, Vec::new(), String::new());
        let (what, level, place, data, text) = match news {
            Captured::Begun => only(what::BEGUN),
            Captured::Level(level, place) => {
                let (level, place) = (level.into(), ms(place));
                (what::LEVEL, level, place, Vec::new(), String::new())
            }
            Captured::Done(data, place) => (what::DONE, 0.0, ms(place), data, String::new()),
            Captured::Failed(Refusal::Refused) => only(what::REFUSED),
            Captured::Failed(Refusal::Unsupported) => only(what::UNSUPPORTED),
            Captured::Failed(Refusal::NotFound) => only(what::NOT_FOUND),
            Captured::Failed(Refusal::Failed(why)) => (what::FAILED, 0.0, 0.0, Vec::new(), why),
            Captured::Cancelled => only(what::CANCELLED),
        };
        answer(ticket, what, level, place, data, text);
    }
}

/// `microphone.open`
///
/// # Safety
/// `reason` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_microphone_open(number: i32, at_most: f64, reason: TextRef) {
    #[cfg(feature = "microphone")]
    if let Some(source) = device::source() {
        // SAFETY: the caller promises it.
        device::give_reason(unsafe { borrow(reason) });
        device::recordings(|all| all.open(number, source, device::time(at_most)));
    }
    let _ = (number, at_most, reason);
}

/// `microphone.close`
#[unsafe(no_mangle)]
pub extern "C" fn mos_microphone_close(number: i32, keep: bool) {
    #[cfg(feature = "microphone")]
    if device::source().is_some() {
        device::recordings(|all| all.close(number, keep));
    }
    let _ = (number, keep);
}

/// `microphone.news`
#[unsafe(no_mangle)]
pub extern "C" fn mos_microphone_news(op: *mut Op, number: i32) {
    let ticket = with(|rt| rt.ops.add_listening(op));
    #[cfg(feature = "microphone")]
    if device::source().is_some() {
        return device::recordings(|all| all.news(number, ticket));
    }
    let _ = number;
    let what = if is_seen() {
        what::UNSUPPORTED
    } else {
        what::SILENT
    };
    answer(ticket, what, 0.0, 0.0, Vec::new(), String::new());
}
