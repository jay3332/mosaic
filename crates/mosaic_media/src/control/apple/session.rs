//! The audio session of an iPhone: whether this program is heard together with others, and what happens when a call comes.

use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send, msg_send_id};
use objc2_foundation::{NSNumber, NSString};

use crate::control::{Ask, Wish};
use crate::threads::{self, Sender, channel};

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVAudioSessionCategoryAmbient: &'static NSString;
    static AVAudioSessionCategoryPlayback: &'static NSString;
    #[cfg(feature = "record")]
    static AVAudioSessionCategoryPlayAndRecord: &'static NSString;
    static AVAudioSessionInterruptionNotification: &'static NSString;
    static AVAudioSessionInterruptionTypeKey: &'static NSString;
    static AVAudioSessionInterruptionOptionKey: &'static NSString;
    static AVAudioSessionRouteChangeNotification: &'static NSString;
    static AVAudioSessionRouteChangeReasonKey: &'static NSString;
}

/// The program plays music now, so others stop and the switch for silence doesn't count.
static IS_TAKEN: AtomicBool = AtomicBool::new(false);
/// The microphone is open, and nothing may change what it needs.
static RECORDS: AtomicBool = AtomicBool::new(false);

fn session() -> Option<Retained<AnyObject>> {
    // SAFETY: the class has this, and it is an object.
    unsafe { msg_send_id![class!(AVAudioSession), sharedInstance] }
}

/// Before a device is opened: without music, sounds are heard together with what others play, and only if the phone isn't
/// silent.
pub(crate) fn prepare() {
    if !IS_TAKEN.load(Ordering::Relaxed)
        && !RECORDS.load(Ordering::Relaxed)
        && let Some(session) = session()
    {
        let no_error: *mut *mut AnyObject = std::ptr::null_mut();
        // SAFETY: these are the documented types, and nobody has to hear of an error.
        unsafe {
            let _: Bool =
                msg_send![&session, setCategory: AVAudioSessionCategoryAmbient, error: no_error];
        }
    }
}

/// How many seconds it takes from the device to the ear.
pub(crate) fn latency() -> f64 {
    // SAFETY: this is the documented type.
    session().map_or(0.0, |session| unsafe { msg_send![&session, outputLatency] })
}

/// The sound belongs to this program from now on.
pub(super) fn take() {
    if !IS_TAKEN.swap(true, Ordering::Relaxed) {
        change();
    }
}

/// Others may go on.
pub(super) fn give_back() {
    if IS_TAKEN.swap(false, Ordering::Relaxed) {
        change();
    }
}

/// Tells the system. That can take a while, so another thread does it.
fn change() {
    static SENDER: Mutex<Option<Sender<()>>> = Mutex::new(None);
    let mut sender = SENDER.lock().unwrap_or_else(PoisonError::into_inner);
    if sender.is_none() {
        let (new, changes) = channel();
        let run = move || {
            while changes.receive(None).is_ok() {
                // Only the last one counts.
                while changes.receive(Some(Duration::ZERO)).is_ok() {}
                apply(IS_TAKEN.load(Ordering::Relaxed));
            }
        };
        if threads::begin("audio session", Box::new(run)).is_some() {
            *sender = Some(new);
        }
    }
    if let Some(sender) = &*sender {
        sender.send(());
    }
}

fn apply(is_taken: bool) {
    /// Those who had to stop hear that they can go on.
    const TELL_OTHERS: usize = 1;
    if RECORDS.load(Ordering::Relaxed) {
        return;
    }
    let Some(session) = session() else {
        return;
    };
    let no_error: *mut *mut AnyObject = std::ptr::null_mut();
    // SAFETY: these are the documented types, and nobody has to hear of an error.
    unsafe {
        if is_taken {
            let _: Bool =
                msg_send![&session, setCategory: AVAudioSessionCategoryPlayback, error: no_error];
            let _: Bool = msg_send![&session, setActive: Bool::YES, error: no_error];
        } else {
            let _: Bool =
                msg_send![&session, setActive: Bool::NO, withOptions: TELL_OTHERS, error: no_error];
            let _: Bool =
                msg_send![&session, setCategory: AVAudioSessionCategoryAmbient, error: no_error];
        }
    }
}

/// Lets the microphone be heard, or gives it back afterwards. Without one, this is `false`.
#[cfg(all(feature = "record", not(target_os = "macos")))]
pub(crate) fn record(begins: bool) -> bool {
    /// What is played meanwhile doesn't come out of the small loudspeaker for the ear.
    const LOUD: usize = 8;
    RECORDS.store(begins, Ordering::Relaxed);
    if !begins {
        change();
        return true;
    }
    let Some(session) = session() else {
        return false;
    };
    let no_error: *mut *mut AnyObject = std::ptr::null_mut();
    // SAFETY: these are the documented types, and `false` stands for any error.
    unsafe {
        let is_set: Bool = msg_send![
            &session,
            setCategory: AVAudioSessionCategoryPlayAndRecord,
            withOptions: LOUD,
            error: no_error
        ];
        let is_active: Bool = msg_send![&session, setActive: Bool::YES, error: no_error];
        let is_there: Bool = msg_send![&session, isInputAvailable];
        is_set.as_bool() && is_active.as_bool() && is_there.as_bool()
    }
}

/// Listens to what the system does with the sound.
pub(super) struct Interruptions([Option<Retained<AnyObject>>; 2]);

impl Interruptions {
    pub fn new(ask: &Ask) -> Self {
        // SAFETY: the framework is linked, and these are texts that live as long as the program.
        unsafe {
            let calls = Arc::clone(ask);
            let call = move |facts: &AnyObject| {
                const BEGAN: usize = 1;
                const SHOULD_RESUME: usize = 1;
                if number(facts, AVAudioSessionInterruptionTypeKey) == Some(BEGAN) {
                    calls(Wish::Pause);
                } else if number(facts, AVAudioSessionInterruptionOptionKey)
                    .is_some_and(|options| options & SHOULD_RESUME != 0)
                {
                    calls(Wish::Resume);
                }
            };
            let headphones = Arc::clone(ask);
            let route = move |facts: &AnyObject| {
                /// Headphones were pulled out. What was for one person must not be heard by all.
                const DEVICE_IS_GONE: usize = 2;
                if number(facts, AVAudioSessionRouteChangeReasonKey) == Some(DEVICE_IS_GONE) {
                    headphones(Wish::Pause);
                }
            };
            Self([
                listen(AVAudioSessionInterruptionNotification, call),
                listen(AVAudioSessionRouteChangeNotification, route),
            ])
        }
    }
}

impl Drop for Interruptions {
    fn drop(&mut self) {
        for observer in self.0.iter().flatten() {
            // SAFETY: these are the documented types, and this is what was given for the block.
            unsafe {
                let center: Option<Retained<AnyObject>> =
                    msg_send_id![class!(NSNotificationCenter), defaultCenter];
                if let Some(center) = center {
                    let _: () = msg_send![&center, removeObserver: &**observer];
                }
            }
        }
    }
}

/// Calls something with the facts of each notification.
fn listen(name: &NSString, heard: impl Fn(&AnyObject) + 'static) -> Option<Retained<AnyObject>> {
    let block = RcBlock::new(move |notification: NonNull<AnyObject>| {
        // SAFETY: the system gives a notification that lives as long as the call.
        let facts: Option<Retained<AnyObject>> =
            unsafe { msg_send_id![notification.as_ref(), userInfo] };
        if let Some(facts) = facts {
            heard(&facts);
        }
    });
    let nothing: Option<&AnyObject> = None;
    // SAFETY: these are the documented types. The center keeps a copy of the block, and calls it on any thread.
    unsafe {
        let center: Option<Retained<AnyObject>> =
            msg_send_id![class!(NSNotificationCenter), defaultCenter];
        msg_send_id![
            &center?,
            addObserverForName: name,
            object: nothing,
            queue: nothing,
            usingBlock: &*block
        ]
    }
}

/// A number among the facts of a notification.
///
/// # Safety
/// If there is something with this name, it must be a number.
unsafe fn number(facts: &AnyObject, name: &NSString) -> Option<usize> {
    // SAFETY: the facts are a dictionary, and the caller promises the rest.
    let number: Option<Retained<NSNumber>> = unsafe { msg_send_id![facts, objectForKey: name] };
    number.map(|number| number.as_usize())
}
