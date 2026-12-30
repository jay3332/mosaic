//! macOS and iOS: `AVSpeechSynthesizer`. Its framework is opened when somebody wants to hear something, so that other programs start without it.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::time::{Duration, Instant};

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{class, msg_send, msg_send_id};
use objc2_foundation::{NSArray, NSString};

use crate::{PAUSE, Spoken, Stop, tags};

const FRAMEWORK: &CStr = c"/System/Library/Frameworks/AVFoundation.framework/AVFoundation";

/// How long a voice may take until it begins.
const PATIENCE: Duration = Duration::from_secs(10);

unsafe extern "C" {
    fn dlopen(path: *const c_char, how: c_int) -> *mut c_void;
}

/// `dlopen` finds all names at once.
const RTLD_NOW: c_int = 2;

fn class_called(name: &str) -> Option<&'static AnyClass> {
    AnyClass::get(name).or_else(|| {
        // SAFETY: running the start of a framework of the system is what every program does that is linked with it.
        unsafe { dlopen(FRAMEWORK.as_ptr(), RTLD_NOW) };
        AnyClass::get(name)
    })
}

/// The voice that people have chosen for the language, or any that speaks it.
fn voice(language: &str) -> Option<Retained<AnyObject>> {
    let voices = class_called("AVSpeechSynthesisVoice")?;
    let named = |tag: &str| -> Option<Retained<AnyObject>> {
        // SAFETY: the message exists with these types since macOS 10.14 and iOS 7.
        unsafe { msg_send_id![voices, voiceWithLanguage: &*NSString::from_str(tag)] }
    };
    named(language).or_else(|| {
        // SAFETY: as above. All of them are voices, which have a language.
        unsafe {
            let all: Retained<NSArray<AnyObject>> = msg_send_id![voices, speechVoices];
            let language_of = |at: usize| -> String {
                let voice: Retained<AnyObject> = msg_send_id![&all, objectAtIndex: at];
                let language: Retained<NSString> = msg_send_id![&voice, language];
                language.to_string()
            };
            let known: Vec<String> = (0..all.len()).map(language_of).collect();
            let at = tags::best(language, known.iter().map(String::as_str))?;
            named(&known[at])
        }
    })
}

pub(crate) fn speak(text: &str, language: &str, stop: &Stop) -> Spoken {
    autoreleasepool(|_| {
        let synthesizer = class_called("AVSpeechSynthesizer");
        let Some((synthesizer, utterance)) = synthesizer.zip(class_called("AVSpeechUtterance"))
        else {
            return Spoken::Unsupported;
        };
        let Some(voice) = voice(language) else {
            return Spoken::NoVoice;
        };
        // SAFETY: the messages exist with these types since macOS 10.14 and iOS 13, and the objects are only used on this thread.
        unsafe {
            let utterance: Retained<AnyObject> = msg_send_id![
                msg_send_id![utterance, alloc],
                initWithString: &*NSString::from_str(text)
            ];
            let _: () = msg_send![&utterance, setVoice: &*voice];
            let synthesizer: Retained<AnyObject> = msg_send_id![synthesizer, new];
            // The system makes other sound quieter meanwhile, and louder again.
            #[cfg(target_os = "ios")]
            let _: () = msg_send![&synthesizer, setUsesApplicationAudioSession: false];
            let _: () = msg_send![&synthesizer, speakUtterance: &*utterance];
            let began = Instant::now();
            let mut has_spoken = false;
            loop {
                turn();
                let speaks: bool = msg_send![&synthesizer, isSpeaking];
                if stop.is_set() {
                    const AT_ONCE: isize = 0;
                    let _: bool = msg_send![&synthesizer, stopSpeakingAtBoundary: AT_ONCE];
                    return Spoken::Done;
                }
                if !speaks && has_spoken {
                    return Spoken::Done;
                }
                has_spoken |= speaks;
                if !has_spoken && began.elapsed() > PATIENCE {
                    return Spoken::Failed;
                }
            }
        }
    })
}

/// Lets a moment pass, in which the system may tell this thread something.
fn turn() {
    autoreleasepool(|_| {
        // SAFETY: both exist everywhere, and the loop is that of this thread.
        unsafe {
            let until: Retained<AnyObject> =
                msg_send_id![class!(NSDate), dateWithTimeIntervalSinceNow: 0.01_f64];
            let own: Retained<AnyObject> = msg_send_id![class!(NSRunLoop), currentRunLoop];
            let _: () = msg_send![&own, runUntilDate: &*until];
        }
    });
    // Without anything to listen to, the loop comes back at once.
    std::thread::sleep(PAUSE);
}
