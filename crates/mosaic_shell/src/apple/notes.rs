//! Notifications: the notification center of macOS and iOS.
//!
//! Its framework is loaded with the first notification, so that other programs don't have it. It answers on threads of its own, and everything here comes
//! back to the main thread.

use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::time::SystemTime;

use block2::{Block, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{ClassType, DeclaredClass, class, declare_class, msg_send, msg_send_id, mutability};
use objc2_foundation::{NSArray, NSBundle, NSError, NSObject, NSObjectProtocol, NSString};

use super::run_loop::on_main;
use crate::event::{Notice, NotificationEvent, RequestId};
use crate::options::Notification;
use crate::reactor::{self, Item};
use crate::shell::Backend;

const FRAMEWORK: &CStr =
    c"/System/Library/Frameworks/UserNotifications.framework/UserNotifications";

/// What the system calls a click on the notification itself, and on its cross.
const CLICK: &str = "com.apple.UNNotificationDefaultActionIdentifier";
const DISMISS: &str = "com.apple.UNNotificationDismissActionIdentifier";

/// The key of the place of a notification, in what the system keeps for the program.
const PLACE: &str = "mosaic.place";

/// How long the end of the program waits until the last ones are shown.
#[cfg(target_os = "macos")]
const LAST: std::time::Duration = std::time::Duration::from_millis(1000);

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
}

/// A notification that isn't gone yet.
struct Open {
    request: RequestId,
    /// The number of what it shows. What the system says about an older one doesn't count.
    content: u32,
    /// The system has this content.
    shown: bool,
}

struct Notes {
    center: Option<Center>,
    /// Tells the numbers of this run from those of others, whose notifications may still be there.
    run: String,
    contents: u32,
    open: Vec<Open>,
    /// What waits until the user has allowed it, by its name, each with the number of its content.
    planning: Vec<(String, u32)>,
    /// The one that the program was started for, if a scene has told of it.
    last: String,
}

impl Notes {
    /// What the system knows it by.
    fn name(&self, request: RequestId, content: u32) -> String {
        format!("{}-{}-{content}", self.run, request.0)
    }

    fn take_away(&mut self, request: RequestId) {
        let Some(i) = self.open.iter().position(|o| o.request == request) else {
            return;
        };
        let old = self.open.swap_remove(i);
        if let Some(center) = &self.center {
            center.withdraw(&self.name(request, old.content));
        }
    }
}

thread_local! {
    static NOTES: RefCell<Option<Notes>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Notes) -> R) -> Option<R> {
    NOTES.with_borrow_mut(|notes| notes.as_mut().map(f))
}

fn start() {
    let notes = NOTES.take().unwrap_or_else(|| Notes {
        center: Center::new(),
        run: format!(
            "{:x}",
            SystemTime::UNIX_EPOCH
                .elapsed()
                .unwrap_or_default()
                .as_millis()
        ),
        contents: 0,
        open: Vec::new(),
        planning: Vec::new(),
        last: String::new(),
    });
    NOTES.set(Some(notes));
}

/// Shows it, or shows it instead of the one that has the number already.
pub(crate) fn show_notification(_: &mut dyn Backend, request: RequestId, new: Notification) {
    start();
    with(|notes| {
        notes.contents += 1;
        let content = notes.contents;
        // Each content has a name of its own, so what the system still says about an older one is never taken for the new one.
        notes.take_away(request);
        notes.open.push(Open {
            request,
            content,
            shown: false,
        });
        let name = notes.name(request, content);
        match &mut notes.center {
            Some(center) => center.show(&name, content, &new),
            None => show_as_script(&new, content),
        }
    });
}

pub(crate) fn withdraw_notification(_: &mut dyn Backend, request: RequestId) {
    with(|notes| notes.take_away(request));
}

/// What the system knows one by that was planned with this name: the same in every run.
fn planned(name: &str) -> String {
    format!("planned-{name}")
}

pub(crate) fn plan_notification(
    _: &mut dyn Backend,
    request: RequestId,
    name: &str,
    at: SystemTime,
    new: Notification,
) {
    start();
    let has_center = with(|notes| {
        let center = notes.center.as_mut()?;
        notes.contents += 1;
        let (name, content) = (planned(name), notes.contents);
        center.withdraw(&name);
        notes.planning.retain(|(other, _)| *other != name);
        notes.planning.push((name.clone(), content));
        center.plan(name, content, request, at, new);
        Some(())
    });
    if has_center.flatten().is_none() {
        // A tool of the system shows those of programs on a Mac that aren't in a bundle.
        let event = if cfg!(target_os = "macos") {
            NotificationEvent::Unplanned
        } else {
            NotificationEvent::Refused
        };
        tell(request, event);
    }
}

pub(crate) fn withdraw_planned(_: &mut dyn Backend, name: &str) {
    start();
    with(|notes| {
        let name = planned(name);
        notes.planning.retain(|(other, _)| *other != name);
        if let Some(center) = &notes.center {
            center.withdraw(&name);
        }
    });
}

/// Waits a moment for the last ones: the system may not have them yet.
#[cfg(target_os = "macos")]
pub(super) fn finish() {
    let start = std::time::Instant::now();
    let is_behind = |n: &mut Notes| !n.planning.is_empty() || n.open.iter().any(|o| !o.shown);
    while start.elapsed() < LAST && with(is_behind) == Some(true) {
        super::run_loop::wait(0.01);
    }
}

pub(crate) fn hear_places(_: &mut dyn Backend) {
    // The system tells the listener that is there when the start of the program is over.
    start();
    #[cfg(target_os = "ios")]
    {
        let hear: fn(&AnyObject) = |response| {
            // SAFETY: a scene has a response of this kind.
            let (name, action, place) = unsafe { read(response) };
            with(|notes| notes.last.clone_from(&name));
            used(&name, &action, place);
        };
        // The optimizer would put it into the place of the call otherwise.
        STARTED_FOR.set(Some(std::hint::black_box(hear)));
    }
}

#[cfg(target_os = "ios")]
thread_local! {
    /// What a scene does with the response that the system has opened it for. Only programs that hear of places have the code.
    pub(super) static STARTED_FOR: std::cell::Cell<Option<fn(&AnyObject)>> = const { std::cell::Cell::new(None) };
}

/// The name of a notification, what the user did with it, and its place.
///
/// # Safety
/// It must be a `UNNotificationResponse`.
unsafe fn read(response: &AnyObject) -> (String, String, Option<String>) {
    // SAFETY: the methods have these types.
    unsafe {
        let action: Retained<NSString> = msg_send_id![response, actionIdentifier];
        let notification: Retained<AnyObject> = msg_send_id![response, notification];
        let request: Retained<AnyObject> = msg_send_id![&notification, request];
        let name: Retained<NSString> = msg_send_id![&request, identifier];
        let content: Retained<AnyObject> = msg_send_id![&request, content];
        let info: Retained<AnyObject> = msg_send_id![&content, userInfo];
        let place: Option<Retained<NSObject>> =
            msg_send_id![&info, objectForKey: &*NSString::from_str(PLACE)];
        // One that comes from a server can have anything there.
        let place = place.filter(|place| place.is_kind_of::<NSString>());
        let place = place.map(|place| Retained::cast::<NSString>(place).to_string());
        (name.to_string(), action.to_string(), place)
    }
}

fn is_open(content: u32) -> bool {
    with(|n| n.open.iter().any(|o| o.content == content)) == Some(true)
}

/// The system has this content, or won't show it.
fn answered(content: u32, shown: bool) {
    let request = with(|notes| {
        let i = notes.open.iter().position(|o| o.content == content)?;
        let request = notes.open[i].request;
        if shown {
            notes.open[i].shown = true;
        } else {
            notes.open.swap_remove(i);
        }
        Some(request)
    });
    if let Some(Some(request)) = request {
        let event = if shown {
            NotificationEvent::Shown
        } else {
            NotificationEvent::Refused
        };
        tell(request, event);
    }
}

/// The user did something with the notification of this name.
fn used(name: &str, action: &str, place: Option<String>) {
    let request = with(|notes| {
        // Others are from another run, whose program had another idea of their numbers.
        let is_it = |o: &Open| notes.name(o.request, o.content) == name;
        let i = notes.open.iter().position(is_it)?;
        Some(notes.open.swap_remove(i).request)
    });
    if let Some(Some(request)) = request {
        let event = match action {
            CLICK => NotificationEvent::Clicked,
            DISMISS => NotificationEvent::Closed,
            _ => action
                .parse()
                .map_or(NotificationEvent::Clicked, NotificationEvent::Action),
        };
        tell(request, event);
    } else if let Some(place) = place.filter(|_| action != DISMISS) {
        reactor::post(Item::Notice(Notice::Place(place)));
    }
}

fn tell(request: RequestId, event: NotificationEvent) {
    reactor::post(Item::Notice(Notice::Notification(request, event)));
}

declare_class!(
    struct Listener;

    // SAFETY: it has no contents, so it may be used on all threads, and nothing is done when it is freed.
    unsafe impl ClassType for Listener {
        type Super = NSObject;
        type Mutability = mutability::InteriorMutable;
        const NAME: &'static str = "MosaicNotificationListener";
    }

    impl DeclaredClass for Listener {}

    // SAFETY: the types are those of the protocol `UNUserNotificationCenterDelegate`.
    unsafe impl Listener {
        #[method(userNotificationCenter:willPresentNotification:withCompletionHandler:)]
        fn will_present(&self, _: &AnyObject, _: &AnyObject, done: &Block<dyn Fn(usize)>) {
            // Also while the program is in front: on the screen, and in the list.
            const LIST: usize = 1 << 3;
            const BANNER: usize = 1 << 4;
            done.call((LIST | BANNER,));
        }

        #[method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:)]
        fn did_receive(&self, _: &AnyObject, response: &AnyObject, done: &Block<dyn Fn()>) {
            // SAFETY: the system gives a response.
            let (name, action, place) = unsafe { read(response) };
            on_main(move || {
                // A scene may have been opened for the same one. The next with its name is another one: planned ones have the same in every run.
                let is_known = with(|notes| {
                    let is_it = !name.is_empty() && notes.last == name;
                    notes.last.clear();
                    is_it
                });
                if is_known != Some(true) {
                    used(&name, &action, place);
                }
            });
            done.call(());
        }
    }
);

/// The notification center of the system.
struct Center {
    center: Retained<AnyObject>,
    /// The center doesn't keep it.
    _listener: Retained<Listener>,
    /// The buttons of the kinds of notifications that there have been.
    kinds: Vec<Vec<String>>,
}

impl Center {
    /// None for a program that isn't in a bundle: the system ends such programs when they ask for the center.
    fn new() -> Option<Self> {
        // SAFETY: plain queries, and the center exists from macOS 10.14 and iOS 10 on.
        unsafe {
            NSBundle::mainBundle().bundleIdentifier()?;
            const LAZY: c_int = 1;
            dlopen(FRAMEWORK.as_ptr(), LAZY);
            let class = AnyClass::get("UNUserNotificationCenter")?;
            let center: Retained<AnyObject> = msg_send_id![class, currentNotificationCenter];
            let listener: Retained<Listener> = msg_send_id![Listener::class(), new];
            let _: () = msg_send![&center, setDelegate: &*listener];
            Some(Self {
                center,
                _listener: listener,
                kinds: Vec::new(),
            })
        }
    }

    fn show(&mut self, name: &str, content: u32, new: &Notification) {
        let kind = self.kind(&new.actions);
        let (name, new) = (name.to_owned(), new.clone());
        let asked = RcBlock::new(move |yes: Bool, _: *mut NSError| {
            let (name, new) = (name.clone(), new.clone());
            on_main(move || {
                if !yes.as_bool() {
                    answered(content, false);
                } else if is_open(content) {
                    // Otherwise it was taken away or replaced meanwhile.
                    with(|n| {
                        let center = n.center.as_ref()?;
                        center.add(&name, kind, None, &new, move |shown| {
                            answered(content, shown);
                        });
                        Some(())
                    });
                }
            });
        });
        self.ask(&asked);
    }

    /// The same for one at a time.
    fn plan(
        &mut self,
        name: String,
        content: u32,
        request: RequestId,
        at: SystemTime,
        new: Notification,
    ) {
        let kind = self.kind(&new.actions);
        let asked = RcBlock::new(move |yes: Bool, _: *mut NSError| {
            let (name, new) = (name.clone(), new.clone());
            on_main(move || {
                let is_added = with(|notes| {
                    let it = (name, content);
                    let place = notes.planning.iter().position(|other| *other == it)?;
                    notes.planning.swap_remove(place);
                    let center = notes.center.as_ref().filter(|_| yes.as_bool())?;
                    center.add(&it.0, kind, Some(at), &new, move |done| {
                        tell(
                            request,
                            if done {
                                NotificationEvent::Planned
                            } else {
                                NotificationEvent::Refused
                            },
                        );
                    });
                    Some(())
                });
                if is_added.flatten().is_none() {
                    // The user doesn't want it, or it was taken away or replaced meanwhile.
                    tell(request, NotificationEvent::Refused);
                }
            });
        });
        self.ask(&asked);
    }

    /// Asks the user, but only once; later it answers at once.
    fn ask(&self, asked: &Block<dyn Fn(Bool, *mut NSError)>) {
        const ALERT: usize = 1 << 2;
        // SAFETY: the method has these types, and copies the block.
        unsafe {
            msg_send![&self.center, requestAuthorizationWithOptions: ALERT, completionHandler: asked]
        }
    }

    /// Without a time, or with one that has passed, it is shown now. `done` hears whether the system has it.
    fn add(
        &self,
        name: &str,
        kind: usize,
        at: Option<SystemTime>,
        new: &Notification,
        done: impl Fn(bool) + Copy + Send + 'static,
    ) {
        let added = RcBlock::new(move |error: *mut NSError| {
            let is_there = error.is_null();
            on_main(move || done(is_there));
        });
        let left = at.and_then(|at| at.duration_since(SystemTime::now()).ok());
        // SAFETY: the methods have these types, and copy what they get.
        unsafe {
            let (Some(contents), Some(request)) = (
                AnyClass::get("UNMutableNotificationContent"),
                AnyClass::get("UNNotificationRequest"),
            ) else {
                return;
            };
            let all: Retained<AnyObject> = msg_send_id![contents, new];
            let _: () = msg_send![&all, setTitle: &*NSString::from_str(&new.title)];
            let _: () = msg_send![&all, setBody: &*NSString::from_str(&new.text)];
            let _: () =
                msg_send![&all, setCategoryIdentifier: &*NSString::from_str(&kind.to_string())];
            if !new.place.is_empty() {
                let info: Retained<NSObject> = msg_send_id![
                    class!(NSDictionary),
                    dictionaryWithObject: &*NSString::from_str(&new.place),
                    forKey: &*NSString::from_str(PLACE)
                ];
                let _: () = msg_send![&all, setUserInfo: &*info];
            }
            // It refuses less than nothing.
            let trigger: Option<Retained<AnyObject>> = left
                .map(|left| left.as_secs_f64())
                .filter(|seconds| *seconds > 0.0)
                .zip(AnyClass::get("UNTimeIntervalNotificationTrigger"))
                .map(|(seconds, class)| {
                    msg_send_id![class, triggerWithTimeInterval: seconds, repeats: Bool::NO]
                });
            let trigger = trigger
                .as_deref()
                .map_or(std::ptr::null(), std::ptr::from_ref);
            let request: Retained<AnyObject> = msg_send_id![
                request,
                requestWithIdentifier: &*NSString::from_str(name),
                content: &*all,
                trigger: trigger
            ];
            msg_send![&self.center, addNotificationRequest: &*request, withCompletionHandler: &*added]
        }
    }

    /// The place of the kind with these buttons, which the system has to know before a notification has it.
    fn kind(&mut self, actions: &[String]) -> usize {
        if let Some(i) = self.kinds.iter().position(|k| k == actions) {
            return i;
        }
        self.kinds.push(actions.to_vec());
        let all = self.kinds.iter().enumerate();
        // SAFETY: the methods have these types.
        unsafe {
            let all = all.filter_map(|(i, actions)| category(i, actions));
            let all = NSArray::from_vec(all.collect());
            let all: Retained<NSObject> = msg_send_id![class!(NSSet), setWithArray: &*all];
            let _: () = msg_send![&self.center, setNotificationCategories: &*all];
        }
        self.kinds.len() - 1
    }

    fn withdraw(&self, name: &str) {
        let names = NSArray::from_vec(vec![NSString::from_str(name)]);
        // SAFETY: the methods have these types.
        unsafe {
            let _: () =
                msg_send![&self.center, removePendingNotificationRequestsWithIdentifiers: &*names];
            let _: () =
                msg_send![&self.center, removeDeliveredNotificationsWithIdentifiers: &*names];
        }
    }
}

/// What the system has to know about notifications with these buttons.
fn category(place: usize, actions: &[String]) -> Option<Retained<NSObject>> {
    // On phones nothing else lets the program come to the front.
    const IN_FRONT: usize = if cfg!(target_os = "ios") { 1 << 2 } else { 0 };
    // Only then it says that the user has closed one.
    const TELL_WHEN_CLOSED: usize = 1 << 0;
    let action = AnyClass::get("UNNotificationAction")?;
    let category = AnyClass::get("UNNotificationCategory")?;
    // SAFETY: the methods have these types.
    unsafe {
        let actions = actions.iter().enumerate().map(|(i, label)| {
            let made: Retained<NSObject> = msg_send_id![
                action,
                actionWithIdentifier: &*NSString::from_str(&i.to_string()),
                title: &*NSString::from_str(label),
                options: IN_FRONT
            ];
            made
        });
        Some(msg_send_id![
            category,
            categoryWithIdentifier: &*NSString::from_str(&place.to_string()),
            actions: &*NSArray::from_vec(actions.collect()),
            intentIdentifiers: &*NSArray::<NSString>::new(),
            options: TELL_WHEN_CLOSED
        ])
    }
}

/// For a program that isn't in a bundle, as while it is written: a tool of the system shows the message, in its own name and without buttons, and says
/// nothing more about it.
#[cfg(target_os = "macos")]
fn show_as_script(new: &Notification, content: u32) {
    const SCRIPT: &str = "on run argv
display notification (item 1 of argv) with title (item 2 of argv) subtitle (item 3 of argv)
end run";
    let name = super::system::name();
    let mut command = std::process::Command::new("/usr/bin/osascript");
    // The words can't be taken for options, or for a part of the script.
    command
        .args(["-e", SCRIPT, "--", &new.text, &new.title, &name])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    std::thread::spawn(move || {
        let shown = command.status().is_ok_and(|s| s.success());
        on_main(move || answered(content, shown));
    });
}

/// Programs on phones are always in a bundle.
#[cfg(target_os = "ios")]
fn show_as_script(_: &Notification, content: u32) {
    on_main(move || answered(content, false));
}
