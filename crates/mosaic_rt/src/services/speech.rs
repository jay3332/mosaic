//! `speech`: texts that are read aloud. [`mosaic_speech`] has the voices, but for those of Android and of pages.

use mosaic_abi::Spoken;

use crate::abi::{Op, TextRef};
use crate::core::borrow;
use crate::ops::{Answer, answer_later};

/// `speech.utter`
///
/// # Safety
/// Both are strings of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_speech_utter(op: *mut Op, text: TextRef, language: TextRef) {
    // Nobody hears it.
    if crate::front::is_headless() {
        return answer_later(op, Answer::Spoken(Spoken::Done));
    }
    // SAFETY: the caller promises it.
    let (text, language) = unsafe { (borrow(text), borrow(language)) };
    #[cfg(target_family = "wasm")]
    crate::front::web::read_aloud(op, text, language);
    #[cfg(not(target_family = "wasm"))]
    speak(op, text.to_owned(), language.to_owned());
}

#[cfg(not(target_family = "wasm"))]
fn speak(op: *mut Op, text: String, language: String) {
    use crate::ops::{Arrival, arrive};
    use crate::runtime::with;

    // Some voices belong to another program, and would go on after this one.
    static AT_END: std::sync::Once = std::sync::Once::new();
    AT_END.call_once(|| crate::ops::at_end(mosaic_speech::stop_all));

    let ticket = with(|rt| rt.ops.add(op));
    let done = move |spoken| arrive(Arrival::Answer(ticket, Answer::Spoken(spoken)));
    #[cfg(target_os = "android")]
    let voice = mosaic_speech::Voice::with(super::android::speak, text, language, done);
    #[cfg(not(target_os = "android"))]
    let voice = mosaic_speech::Voice::new(text, language, done);
    with(|rt| rt.ops.hold(ticket, Box::new(voice)));
}
