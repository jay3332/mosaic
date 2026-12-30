//! Messages and sharing on Apple systems.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, Bool};
#[cfg(all(feature = "desktop", target_os = "macos"))]
use objc2::{ClassType, DeclaredClass, declare_class, mutability};
use objc2::{class, msg_send, msg_send_id};
#[cfg(all(feature = "desktop", target_os = "macos"))]
use objc2_foundation::{MainThreadMarker, NSObject};
#[cfg(feature = "desktop")]
use objc2_foundation::{NSArray, NSURL};
use objc2_foundation::{NSBundle, NSError, NSString};

#[cfg(feature = "desktop")]
use crate::ops::{Answer, Arrival, Sharing, Ticket, arrive};

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
}

/// It is loaded with the first message, so that no other program has its name, for which stores look.
const MESSAGES: &CStr = c"/System/Library/Frameworks/UserNotifications.framework/UserNotifications";

/// The user is asked before the first message, and may take a while to answer.
const PATIENCE: Duration = Duration::from_secs(300);

/// Only an installed program can have its own messages: the system ends others that try.
fn is_installed() -> bool {
    // SAFETY: only looks.
    unsafe { NSBundle::mainBundle().bundleIdentifier() }.is_some()
}

/// The system's list of messages. Only for a program that is installed.
fn center() -> Retained<AnyObject> {
    const LAZY: c_int = 1;
    // SAFETY: it exists since macOS 10.14 and iOS 10, and can be used on every thread. Loading it again changes nothing.
    unsafe {
        dlopen(MESSAGES.as_ptr(), LAZY);
        msg_send_id![class!(UNUserNotificationCenter), currentNotificationCenter]
    }
}

/// Whether messages may be shown. The system asks the user the first time, and remembers the answer.
pub(crate) fn ask() -> bool {
    if !is_installed() {
        return cfg!(target_os = "macos");
    }
    // SAFETY: the messages exist with these types since macOS 10.14 and iOS 10.
    autoreleasepool(|_| unsafe {
        let (answer, answers) = mpsc::channel();
        let asked = RcBlock::new(move |yes: Bool, _: *mut NSError| {
            let _ = answer.send(yes.as_bool());
        });
        const ALERT: usize = 1 << 2;
        let _: () = msg_send![&center(), requestAuthorizationWithOptions: ALERT, completionHandler: &*asked];
        answers.recv_timeout(PATIENCE) == Ok(true)
    })
}

pub(crate) fn notify(app: &str, title: &str, text: &str) -> bool {
    if !is_installed() {
        return notify_as_script(app, title, text);
    }
    if !ask() {
        return false;
    }
    // SAFETY: the messages exist with these types since macOS 10.14 and iOS 10, and the center can be used on every thread.
    autoreleasepool(|_| unsafe {
        let (answer, answers) = mpsc::channel();
        let content: Retained<AnyObject> = msg_send_id![class!(UNMutableNotificationContent), new];
        let _: () = msg_send![&content, setTitle: &*NSString::from_str(title)];
        let _: () = msg_send![&content, setBody: &*NSString::from_str(text)];
        let id = NSString::from_str(&format!("{:?}", std::time::Instant::now()));
        let nothing: *const AnyObject = std::ptr::null();
        let request: Retained<AnyObject> = msg_send_id![
            class!(UNNotificationRequest),
            requestWithIdentifier: &*id,
            content: &*content,
            trigger: nothing
        ];
        let added = RcBlock::new(move |error: *mut NSError| {
            let _ = answer.send(error.is_null());
        });
        let _: () =
            msg_send![&center(), addNotificationRequest: &*request, withCompletionHandler: &*added];
        answers.recv_timeout(PATIENCE) == Ok(true)
    })
}

#[cfg(target_os = "macos")]
const SCRIPT: &str = "on run argv
display notification (item 1 of argv) with title (item 2 of argv) subtitle (item 3 of argv)
end run";

/// For a program that isn't installed, as while it is written: the system's own tool shows the message.
#[cfg(target_os = "macos")]
fn notify_as_script(app: &str, title: &str, text: &str) -> bool {
    let mut command = std::process::Command::new("/usr/bin/osascript");
    command.args(["-e", SCRIPT, text, app, title]);
    command.output().is_ok_and(|output| output.status.success())
}

#[cfg(not(target_os = "macos"))]
fn notify_as_script(_: &str, _: &str, _: &str) -> bool {
    false
}

/// What is shared: a text and an address.
#[cfg(feature = "desktop")]
fn items(text: &str, url: &str) -> Retained<NSArray<AnyObject>> {
    let mut items: Vec<Retained<AnyObject>> = Vec::new();
    // SAFETY: every object is one of `AnyObject`.
    unsafe {
        if !text.is_empty() {
            items.push(Retained::cast(NSString::from_str(text)));
        }
        if !url.is_empty()
            && let Some(url) = NSURL::URLWithString(&NSString::from_str(url))
        {
            items.push(Retained::cast(url));
        }
    }
    NSArray::from_vec(items)
}

/// Whoever waits for what becomes of something that is shared. When this ends without an answer, nothing was.
#[cfg(feature = "desktop")]
struct Asked(std::cell::Cell<Option<Ticket>>);

#[cfg(feature = "desktop")]
impl Asked {
    fn answer(&self, how: Sharing) {
        if let Some(ticket) = self.0.take() {
            arrive(Arrival::Answer(ticket, Answer::Shared(how)));
        }
    }
}

#[cfg(feature = "desktop")]
impl Drop for Asked {
    fn drop(&mut self) {
        self.answer(Sharing::Cancelled);
    }
}

#[cfg(all(feature = "desktop", target_os = "macos"))]
declare_class!(
    /// Hears from the sheet what was chosen.
    struct Chosen;

    // SAFETY: an object is only used on the thread that made it, which its type says.
    unsafe impl ClassType for Chosen {
        type Super = NSObject;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "MosaicSharingDelegate";
    }

    impl DeclaredClass for Chosen {
        type Ivars = Asked;
    }

    unsafe impl Chosen {
        #[method(sharingServicePicker:didChooseSharingService:)]
        fn chosen(&self, _: &AnyObject, service: Option<&AnyObject>) {
            self.ivars().answer(match service {
                Some(_) => Sharing::Shared,
                None => Sharing::Cancelled,
            });
        }
    }
);

#[cfg(all(feature = "desktop", target_os = "macos"))]
impl Chosen {
    fn new(ticket: Ticket) -> Retained<Self> {
        let thread = MainThreadMarker::new().expect("windows are on the main thread");
        let this = thread.alloc().set_ivars(Asked(Some(ticket).into()));
        // SAFETY: the way to make an `NSObject`.
        unsafe { msg_send_id![super(this), init] }
    }
}

/// Shows the system's sheet. Only on the main thread.
#[cfg(all(feature = "desktop", target_os = "macos"))]
pub(crate) fn share(ticket: Ticket, _: &str, text: &str, url: &str) -> bool {
    thread_local! {
        /// The sheet doesn't keep whom it tells. A new sheet closes the one before.
        static LAST: std::cell::RefCell<Option<Retained<Chosen>>> = const { std::cell::RefCell::new(None) };
    }
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    // SAFETY: the classes are those of AppKit, which the shell uses, and this is the main thread.
    unsafe {
        let app: Retained<AnyObject> = msg_send_id![class!(NSApplication), sharedApplication];
        let window: Option<Retained<AnyObject>> = msg_send_id![&app, keyWindow];
        let view: Option<Retained<AnyObject>> = window.and_then(|w| msg_send_id![&w, contentView]);
        let Some(view) = view else {
            return false;
        };
        let picker = msg_send_id![class!(NSSharingServicePicker), alloc];
        let picker: Retained<AnyObject> = msg_send_id![picker, initWithItems: &*items(text, url)];
        let chosen = Chosen::new(ticket);
        let _: () = msg_send![&picker, setDelegate: &*chosen];
        LAST.set(Some(chosen));
        let bounds: NSRect = msg_send![&view, bounds];
        let middle = NSPoint::new(bounds.size.width / 2.0, bounds.size.height / 2.0);
        let spot = NSRect::new(middle, NSSize::new(1.0, 1.0));
        const BELOW: usize = 1;
        let _: () =
            msg_send![&picker, showRelativeToRect: spot, ofView: &*view, preferredEdge: BELOW];
        true
    }
}

/// Shows the system's sheet. Only on the main thread.
#[cfg(all(feature = "desktop", target_os = "ios"))]
pub(crate) fn share(ticket: Ticket, _: &str, text: &str, url: &str) -> bool {
    use objc2_foundation::{CGPoint, CGRect, CGSize};
    // SAFETY: the classes are those of UIKit, which the shell uses, and this is the main thread.
    unsafe {
        let app: Retained<AnyObject> = msg_send_id![class!(UIApplication), sharedApplication];
        let window: Option<Retained<AnyObject>> = msg_send_id![&app, keyWindow];
        let root: Option<Retained<AnyObject>> =
            window.and_then(|window| msg_send_id![&window, rootViewController]);
        let Some(root) = root else {
            return false;
        };
        let nothing: *const NSArray<AnyObject> = std::ptr::null();
        let sheet = msg_send_id![class!(UIActivityViewController), alloc];
        let sheet: Retained<AnyObject> = msg_send_id![sheet, initWithActivityItems: &*items(text, url), applicationActivities: nothing];
        let asked = Asked(Some(ticket).into());
        let ended = RcBlock::new(
            move |_: *mut AnyObject, done: Bool, _: *mut AnyObject, _: *mut NSError| {
                asked.answer(if done.as_bool() {
                    Sharing::Shared
                } else {
                    Sharing::Cancelled
                });
            },
        );
        let _: () = msg_send![&sheet, setCompletionWithItemsHandler: &*ended];
        // An iPad shows it as a bubble, which needs a place.
        let bubble: Option<Retained<AnyObject>> =
            msg_send_id![&sheet, popoverPresentationController];
        if let Some(bubble) = bubble {
            let view: Retained<AnyObject> = msg_send_id![&root, view];
            let bounds: CGRect = msg_send![&view, bounds];
            let middle = CGPoint::new(bounds.size.width / 2.0, bounds.size.height / 2.0);
            let _: () = msg_send![&bubble, setSourceView: &*view];
            let _: () =
                msg_send![&bubble, setSourceRect: CGRect::new(middle, CGSize::new(1.0, 1.0))];
        }
        let done: *const AnyObject = std::ptr::null();
        let _: () =
            msg_send![&root, presentViewController: &*sheet, animated: true, completion: done];
        true
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    #[cfg(feature = "desktop")]
    fn what_was_shared_is_told_once() {
        use super::{Answer, Arrival, Asked, Sharing};
        let _alone = crate::ops::ALONE.lock();
        let answers = || {
            let all = crate::ops::arrivals().into_iter().map(|a| match a {
                Arrival::Answer(ticket, Answer::Shared(how)) => (ticket, how),
                _ => panic!("nothing else happens here"),
            });
            all.collect::<Vec<_>>()
        };
        let asked = Asked(Some(1).into());
        asked.answer(Sharing::Shared);
        drop(asked);
        drop(Asked(Some(2).into()));
        assert_eq!(answers(), [(1, Sharing::Shared), (2, Sharing::Cancelled)]);
    }

    #[test]
    fn the_script_for_messages_has_no_mistakes() {
        // Only looks at it: a message would be seen by whoever runs the tests.
        let to = std::env::temp_dir().join(format!("mosaic-message-{}.scpt", std::process::id()));
        let mut command = std::process::Command::new("/usr/bin/osacompile");
        let done = command.args(["-e", super::SCRIPT, "-o"]).arg(&to).output();
        let done = done.expect("it is a part of macOS");
        let _ = std::fs::remove_file(&to);
        assert!(
            done.status.success(),
            "{}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
}
