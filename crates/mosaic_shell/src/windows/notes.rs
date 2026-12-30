//! Notifications: the toasts of the Windows Runtime, for programs that aren't packages.
//!
//! A thread does everything with them, from the first one on: the system takes long for some of it. What the user does with them arrives on threads of the
//! system.

use std::cell::RefCell;
use std::ffi::c_void;
use std::fmt::Write as _;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

use windows_sys::Win32::Foundation::{E_NOINTERFACE, E_POINTER, S_OK};
use windows_sys::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
use windows_sys::core::{GUID, HRESULT, IUnknown_Vtbl};

use super::com::{
    Com, IScheduledToastNotification, IScheduledToastNotification2,
    IScheduledToastNotificationFactory, IToastActivatedEventArgs, IToastDismissedEventArgs,
    IToastNotification, IToastNotification2, IToastNotificationFactory, IToastNotificationHistory,
    IToastNotificationManagerStatics, IToastNotificationManagerStatics2, IToastNotifier,
    IVectorView, IXmlDocument, IXmlDocumentIO, Runtime, is_same,
};
use super::{Delivery, Wake, places, state, wide};
use crate::event::{Notice, NotificationEvent, RequestId};
use crate::options::{Notification, Options};

const MANAGER: &str = "Windows.UI.Notifications.ToastNotificationManager";
const TOAST: &str = "Windows.UI.Notifications.ToastNotification";
const LATER: &str = "Windows.UI.Notifications.ScheduledToastNotification";
const DOCUMENT: &str = "Windows.Data.Xml.Dom.XmlDocument";

/// The group of those that were planned, which is the same in every run.
const PLANNED: &str = "planned";

/// A click on the notification itself.
const CLICK: &str = "default";
/// The user has put it away. Otherwise its time is over, and it waits in the list of all notifications.
const USER_CANCELED: i32 = 0;

/// How long the end of the program waits until the last ones are shown.
const LAST: Duration = Duration::from_millis(1000);

/// What the thread is told.
enum Order {
    /// With a number for this content, because what an older one still has to say doesn't count.
    Show(RequestId, u32, Notification),
    Withdraw(RequestId),
    /// One at a time, with its name.
    Plan(RequestId, String, SystemTime, Notification),
    WithdrawPlanned(String),
    /// Has the system tell of clicks on those that aren't of this run.
    Hear(GUID),
}

/// What the threads share.
pub(super) struct Shared {
    wake: Arc<Wake>,
    /// The notifications that are open, or on their way, with the numbers of their contents.
    open: Mutex<Vec<(RequestId, u32)>>,
}

impl Shared {
    fn open(&self) -> MutexGuard<'_, Vec<(RequestId, u32)>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_open(&self, it: (RequestId, u32)) -> bool {
        self.open().contains(&it)
    }

    fn tell(&self, request: RequestId, event: NotificationEvent) {
        let notice = Notice::Notification(request, event);
        self.wake.deliver(Delivery::Notice(notice));
    }

    /// Tells the last word about it, unless that was said or another content has taken its place.
    fn end(&self, it: (RequestId, u32), event: NotificationEvent) {
        let mut open = self.open();
        if let Some(i) = open.iter().position(|&o| o == it) {
            open.swap_remove(i);
            drop(open);
            self.tell(it.0, event);
        }
    }
}

thread_local! {
    static NOTES: RefCell<Option<Notes>> = const { RefCell::new(None) };
}

pub(super) fn show(request: RequestId, notification: Notification) {
    let Some(state) = state() else { return };
    state.finish.set(Some(finish));
    NOTES.with_borrow_mut(|notes| {
        notes
            .get_or_insert_with(|| Notes::new(&state.options, state.wake.clone()))
            .show(request, notification);
    });
}

pub(super) fn plan(request: RequestId, name: &str, at: SystemTime, notification: Notification) {
    order(Order::Plan(request, planned(name), at, notification));
}

pub(super) fn withdraw_planned(name: &str) {
    order(Order::WithdrawPlanned(planned(name)));
}

pub(super) fn hear_places() {
    let Some(state) = state() else { return };
    // Nobody hears of a class that isn't in the registry, and a program that isn't installed needs no thread for it.
    let class = own_id(&state.options.id).and_then(|id| places::class(&id));
    if let Some(class) = class {
        order(Order::Hear(class));
    }
}

/// Tells this run from others, whose notifications may still be there.
fn run() -> &'static str {
    static RUN: OnceLock<String> = OnceLock::new();
    RUN.get_or_init(|| {
        let start = SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default();
        format!("{:x}", start.as_millis())
    })
}

/// The user has clicked something with these words: what it was, and for a notification with a place what [`about`] gives. The object of the
/// notification may tell of it, too, so what is known already is left out.
pub(super) fn clicked(shared: &Shared, words: &str) {
    let mut parts = words.splitn(5, '|');
    let mut next = || parts.next().unwrap_or_default();
    let (what, of, request, content, place) = (next(), next(), next(), next(), next());
    if of == run() {
        if let (Ok(request), Ok(content)) = (request.parse(), content.parse()) {
            shared.end((RequestId(request), content), event_of(what));
        }
    } else if !place.is_empty() {
        let notice = Notice::Place(place.to_owned());
        shared.wake.deliver(Delivery::Notice(notice));
    }
}

/// What a click on this means.
fn event_of(what: &str) -> NotificationEvent {
    what.parse()
        .map_or(NotificationEvent::Clicked, NotificationEvent::Action)
}

/// Also when nothing was shown before: it may be about something that another run has planned.
fn order(order: Order) {
    let Some(state) = state() else { return };
    state.finish.set(Some(finish));
    NOTES.with_borrow_mut(|notes| {
        notes
            .get_or_insert_with(|| Notes::new(&state.options, state.wake.clone()))
            .order(order);
    });
}

/// What the system knows one by that was planned with this name: it takes only 16 characters.
fn planned(name: &str) -> String {
    const START: u64 = 0xcbf2_9ce4_8422_2325;
    let hash = name.bytes().fold(START, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

pub(super) fn withdraw(request: RequestId) {
    NOTES.with_borrow_mut(|notes| {
        if let Some(notes) = notes {
            notes.withdraw(request);
        }
    });
}

/// The program has ended.
fn finish() {
    drop(NOTES.take());
}

/// The thread, as the program sees it.
struct Notes {
    orders: Option<Sender<Order>>,
    /// Closed when the thread ends.
    ended: Receiver<()>,
    shared: Arc<Shared>,
    contents: u32,
}

impl Notes {
    fn new(options: &Options, wake: Arc<Wake>) -> Self {
        let shared = Arc::new(Shared {
            wake,
            open: Mutex::default(),
        });
        let (orders, receiver) = channel();
        let (at_end, ended) = channel();
        let (id, name, common) = (options.id.clone(), options.name.clone(), shared.clone());
        std::thread::spawn(move || {
            work(&id, &name, &common, &receiver);
            drop(at_end);
        });
        Self {
            orders: Some(orders),
            ended,
            shared,
            contents: 0,
        }
    }

    fn order(&self, order: Order) {
        if let Some(orders) = &self.orders {
            let _ = orders.send(order);
        }
    }

    fn show(&mut self, request: RequestId, notification: Notification) {
        self.contents += 1;
        let mut open = self.shared.open();
        open.retain(|o| o.0 != request);
        open.push((request, self.contents));
        drop(open);
        self.order(Order::Show(request, self.contents, notification));
    }

    fn withdraw(&self, request: RequestId) {
        let mut open = self.shared.open();
        let count = open.len();
        open.retain(|o| o.0 != request);
        let was_open = open.len() < count;
        drop(open);
        if was_open {
            self.order(Order::Withdraw(request));
        }
    }
}

impl Drop for Notes {
    fn drop(&mut self) {
        self.orders = None;
        // The answer is always that there is nobody any more, or that it takes too long.
        let _ = self.ended.recv_timeout(LAST);
    }
}

/// What the thread does.
fn work(id: &str, name: &str, shared: &Arc<Shared>, orders: &Receiver<Order>) {
    // SAFETY: no pointers but an empty one. The objects of this thread are gone before it ends, and with it this.
    unsafe { CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32) };
    let service = Service::new(id, name);
    // Kept, because the system says nothing about a notification whose object is gone.
    let mut toasts: Vec<(RequestId, Com<IToastNotification>)> = Vec::new();
    for order in orders {
        toasts.retain(|t| shared.open().iter().any(|o| o.0 == t.0));
        match order {
            Order::Show(request, content, notification) => {
                let it = (request, content);
                // The next content or the end may have overtaken it.
                if !shared.is_open(it) {
                    continue;
                }
                match service
                    .as_ref()
                    .and_then(|s| s.show(shared, it, &notification))
                {
                    Some(toast) => {
                        toasts.retain(|t| t.0 != request);
                        toasts.push((request, toast));
                        shared.tell(request, NotificationEvent::Shown);
                    }
                    None => shared.end(it, NotificationEvent::Refused),
                }
            }
            Order::Withdraw(request) => {
                if let Some(service) = &service {
                    service.withdraw(&request.0.to_string(), run());
                }
            }
            Order::Plan(request, name, at, notification) => {
                let is_planned = service.as_ref().is_some_and(|service| {
                    service.withdraw_planned(&name);
                    service.plan(&name, at, &notification).is_some()
                });
                shared.tell(
                    request,
                    if is_planned {
                        NotificationEvent::Planned
                    } else {
                        NotificationEvent::Refused
                    },
                );
            }
            // This thread waits here as long as the program runs.
            Order::Hear(class) => places::hear(&class, shared.clone()),
            Order::WithdrawPlanned(name) => {
                if let Some(service) = &service {
                    service.withdraw_planned(&name);
                }
            }
        }
    }
}

struct Service {
    runtime: Runtime,
    manager: Com<IToastNotificationManagerStatics>,
    notifier: Com<IToastNotifier>,
    /// How the system knows the program. None for one that is a package.
    id: Option<String>,
}

impl Service {
    fn new(id: &str, name: &str) -> Option<Self> {
        let runtime = Runtime::load()?;
        let manager = runtime.factory::<IToastNotificationManagerStatics>(MANAGER)?;
        let mut object = null_mut();
        // SAFETY: a success gives an object with these methods.
        let packaged = unsafe {
            let result = (manager.CreateToastNotifier)(manager.this(), &raw mut object);
            Com::<IToastNotifier>::from(result, object)
        };
        if let Some(notifier) = packaged {
            return Some(Self {
                runtime,
                manager,
                notifier,
                id: None,
            });
        }
        let id = own_id(id)?;
        introduce(&id, if name.is_empty() { &id } else { name });
        let mut object = null_mut();
        // SAFETY: as before.
        let notifier = unsafe {
            let id = runtime.text(&id)?;
            let result = (manager.CreateToastNotifierWithId)(manager.this(), id.0, &raw mut object);
            Com::<IToastNotifier>::from(result, object)?
        };
        Some(Self {
            runtime,
            manager,
            notifier,
            id: Some(id),
        })
    }

    fn show(
        &self,
        shared: &Arc<Shared>,
        it: (RequestId, u32),
        new: &Notification,
    ) -> Option<Com<IToastNotification>> {
        let runtime = &self.runtime;
        // SAFETY: each method gets what it wants, and what it gives back is checked. Handlers are given back here, and live as long as the system
        // has them.
        unsafe {
            let toast = self.toast(new, &it.0.0.to_string(), run(), it.1)?;
            let handlers = [
                (toast.Activated, What::Activated),
                (toast.Dismissed, What::Dismissed),
                (toast.Failed, What::Failed),
            ];
            for (add, what) in handlers {
                let handler = Handler::create(what, it, runtime.clone(), shared.clone());
                add(toast.this(), handler, &mut 0);
                release(handler);
            }
            ((self.notifier.Show)(self.notifier.this(), toast.this()) >= 0).then_some(toast)
        }
    }

    /// What it says. None if the user wants nothing of this program.
    fn document(&self, new: &Notification, about: &str) -> Option<Com<IXmlDocument>> {
        let runtime = &self.runtime;
        // SAFETY: as in `show`.
        unsafe {
            // Fails for a program that the system sees for the first time.
            let mut setting = 0;
            if (self.notifier.Setting)(self.notifier.this(), &raw mut setting) >= 0 && setting != 0
            {
                return None;
            }
            let document = runtime.create(DOCUMENT)?;
            let content = document.query::<IXmlDocumentIO>()?;
            if (content.LoadXml)(content.this(), runtime.text(&xml(new, about))?.0) < 0 {
                return None;
            }
            // As this interface, because methods want exactly the one that they name.
            document.query::<IXmlDocument>()
        }
    }

    fn toast(
        &self,
        new: &Notification,
        tag: &str,
        group: &str,
        content: u32,
    ) -> Option<Com<IToastNotification>> {
        let runtime = &self.runtime;
        let document = self.document(new, &about(new, group, tag, content))?;
        let factory = runtime.factory::<IToastNotificationFactory>(TOAST)?;
        let mut object = null_mut();
        // SAFETY: as in `show`.
        unsafe {
            let result =
                (factory.CreateToastNotification)(factory.this(), document.this(), &raw mut object);
            let toast = Com::<IToastNotification>::from(result, object)?;
            let more = toast.query::<IToastNotification2>()?;
            (more.SetTag)(more.this(), runtime.text(tag)?.0);
            (more.SetGroup)(more.this(), runtime.text(group)?.0);
            Some(toast)
        }
    }

    /// Gives one to the system for later, or shows it if that is now.
    fn plan(&self, name: &str, at: SystemTime, new: &Notification) -> Option<()> {
        let runtime = &self.runtime;
        // It takes none for a time that has passed when it gets it.
        let soon = SystemTime::now() + Duration::from_secs(1);
        if at <= soon {
            let toast = self.toast(new, name, PLANNED, 0)?;
            // SAFETY: as in `show`.
            let result = unsafe { (self.notifier.Show)(self.notifier.this(), toast.this()) };
            return (result >= 0).then_some(());
        }
        let document = self.document(new, &about(new, PLANNED, name, 0))?;
        // From the year 1601 on, in steps of 100 ns.
        const UNIX_EPOCH: i64 = 116_444_736_000_000_000;
        let since = at.duration_since(SystemTime::UNIX_EPOCH).ok()?;
        let time = i64::try_from(since.as_nanos() / 100).ok()? + UNIX_EPOCH;
        let factory = runtime.factory::<IScheduledToastNotificationFactory>(LATER)?;
        let mut object = null_mut();
        // SAFETY: as in `show`.
        unsafe {
            let result = (factory.CreateScheduledToastNotification)(
                factory.this(),
                document.this(),
                time,
                &raw mut object,
            );
            let toast = Com::<IScheduledToastNotification>::from(result, object)?;
            (toast.SetId)(toast.this(), runtime.text(name)?.0);
            let more = toast.query::<IScheduledToastNotification2>()?;
            (more.SetTag)(more.this(), runtime.text(name)?.0);
            (more.SetGroup)(more.this(), runtime.text(PLANNED)?.0);
            let result = (self.notifier.AddToSchedule)(self.notifier.this(), toast.this());
            (result >= 0).then_some(())
        }
    }

    /// Takes back what is planned with this name, and what was shown of it.
    fn withdraw_planned(&self, name: &str) {
        let _ = self.unplan(name);
        self.withdraw(name, PLANNED);
    }

    fn unplan(&self, name: &str) -> Option<()> {
        // SAFETY: as in `show`. The list is a copy.
        unsafe {
            let (mut object, mut count) = (null_mut(), 0);
            let notifier = &self.notifier;
            let result =
                (notifier.GetScheduledToastNotifications)(notifier.this(), &raw mut object);
            let all = Com::<IVectorView>::from(result, object)?;
            (all.Size)(all.this(), &raw mut count);
            for i in 0..count {
                let (mut object, mut id) = (null_mut(), null_mut());
                let result = (all.GetAt)(all.this(), i, &raw mut object);
                let toast = Com::<IScheduledToastNotification>::from(result, object)?;
                let result = (toast.Id)(toast.this(), &raw mut id);
                if result >= 0 && self.runtime.take(id) == name {
                    (notifier.RemoveFromSchedule)(notifier.this(), toast.this());
                }
            }
        }
        Some(())
    }

    /// Takes one away, from the screen and from the list.
    fn withdraw(&self, tag: &str, group: &str) -> Option<()> {
        let runtime = &self.runtime;
        // SAFETY: as in `show`.
        unsafe {
            let more = self.manager.query::<IToastNotificationManagerStatics2>()?;
            let mut object = null_mut();
            let result = (more.History)(more.this(), &raw mut object);
            let history = Com::<IToastNotificationHistory>::from(result, object)?;
            let (tag, group) = (runtime.text(tag)?, runtime.text(group)?);
            match &self.id {
                Some(id) => {
                    let id = runtime.text(id)?;
                    (history.RemoveGroupedTagWithId)(history.this(), tag.0, group.0, id.0)
                }
                None => (history.RemoveGroupedTag)(history.this(), tag.0, group.0),
            };
        }
        Some(())
    }
}

/// How the system knows the program: its id, or the name of its file.
fn own_id(id: &str) -> Option<String> {
    if !id.is_empty() {
        return Some(id.to_owned());
    }
    let file = std::env::current_exe().ok()?;
    Some(file.file_stem()?.to_string_lossy().replace(' ', "."))
}

/// Tells the system the name of the program, without which it shows nothing from it. Other programs of this kind write it there, too.
fn introduce(id: &str, name: &str) {
    let key = wide(&format!(r"Software\Classes\AppUserModelId\{id}"));
    let (value, name) = (wide("DisplayName"), wide(name));
    // SAFETY: strings that end with zero, and the number of their bytes.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            REG_SZ,
            name.as_ptr().cast(),
            size_of_val(&*name) as u32,
        )
    };
}

/// What `clicked` has to know of a notification with a place.
fn about(new: &Notification, run: &str, tag: &str, content: u32) -> String {
    if new.place.is_empty() {
        return String::new();
    }
    format!("|{run}|{tag}|{content}|{}", new.place)
}

/// What the system shows, in its language for it.
fn xml(new: &Notification, about: &str) -> String {
    let about = escaped(about);
    let mut out =
        format!(r#"<toast launch="{CLICK}{about}"><visual><binding template="ToastGeneric">"#);
    for text in [&new.title, &new.text] {
        let _ = write!(out, "<text>{}</text>", escaped(text));
    }
    out += "</binding></visual>";
    if !new.actions.is_empty() {
        out += "<actions>";
        // It refuses all when there are more.
        for (i, label) in new.actions.iter().enumerate().take(5) {
            let label = escaped(label);
            let _ = write!(out, r#"<action content="{label}" arguments="{i}{about}"/>"#);
        }
        out += "</actions>";
    }
    out + "</toast>"
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\n' | '\t' => out.push(c),
            // These have no place in XML, not even in this way.
            '\0'..=' ' | '\u{fffe}' | '\u{ffff}' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

/// What a handler is for.
#[derive(Clone, Copy)]
enum What {
    Activated,
    Dismissed,
    Failed,
}

pub(super) const UNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
/// Says that an object may be called on any thread.
pub(super) const AGILE: GUID = GUID::from_u128(0x94ea2b94_e9cc_49e0_c0ff_ee64ca8f5b90);

impl What {
    /// `TypedEventHandler<ToastNotification, …>`, whose ids are made from those of its parts.
    fn id(self) -> GUID {
        GUID::from_u128(match self {
            Self::Activated => 0xab54de2d_97d9_5528_b6ad_105afe156530,
            Self::Dismissed => 0x61c2402f_0ed0_5a18_ab69_59f4aa99a368,
            Self::Failed => 0x95e3e803_c969_5e3a_9753_ea2ad22a9a33,
        })
    }
}

/// Our object that the system calls when something happens to a notification, on any thread.
#[repr(C)]
struct Handler {
    methods: &'static Methods,
    references: AtomicU32,
    what: What,
    it: (RequestId, u32),
    runtime: Runtime,
    shared: Arc<Shared>,
}

#[repr(C)]
struct Methods {
    base: IUnknown_Vtbl,
    invoke: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT,
}

static METHODS: Methods = Methods {
    base: IUnknown_Vtbl {
        QueryInterface: query,
        AddRef: add_reference,
        Release: release,
    },
    invoke,
};

impl Handler {
    /// With one reference, which the caller has to give back.
    fn create(
        what: What,
        it: (RequestId, u32),
        runtime: Runtime,
        shared: Arc<Shared>,
    ) -> *mut c_void {
        Box::into_raw(Box::new(Self {
            methods: &METHODS,
            references: AtomicU32::new(1),
            what,
            it,
            runtime,
            shared,
        }))
        .cast()
    }
}

/// # Safety
/// `this` must come from `Handler::create`, and not be freed yet. All methods below are only called with such objects.
unsafe fn this<'a>(this: *mut c_void) -> &'a Handler {
    // SAFETY: promised by the caller.
    unsafe { &*this.cast::<Handler>() }
}

unsafe extern "system" fn query(
    object: *mut c_void,
    id: *const GUID,
    result: *mut *mut c_void,
) -> HRESULT {
    if result.is_null() {
        return E_POINTER;
    }
    // SAFETY: the caller gives valid pointers.
    unsafe {
        let own = this(object).what.id();
        if ![&UNKNOWN, &AGILE, &own]
            .iter()
            .any(|own| is_same(&*id, own))
        {
            *result = null_mut();
            return E_NOINTERFACE;
        }
        add_reference(object);
        *result = object;
    }
    S_OK
}

unsafe extern "system" fn add_reference(object: *mut c_void) -> u32 {
    // SAFETY: a valid object.
    unsafe { this(object) }
        .references
        .fetch_add(1, Ordering::Relaxed)
        + 1
}

unsafe extern "system" fn release(object: *mut c_void) -> u32 {
    // SAFETY: a valid object. It was made by `Box`, and this is the last reference when there are none left.
    unsafe {
        let left = this(object).references.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            drop(Box::from_raw(object.cast::<Handler>()));
        }
        left
    }
}

unsafe extern "system" fn invoke(
    object: *mut c_void,
    _toast: *mut c_void,
    more: *mut c_void,
) -> HRESULT {
    // SAFETY: a valid object, and what the event brings along lives until the end of this call.
    unsafe {
        let handler = this(object);
        let event = match handler.what {
            What::Activated => {
                let words = Com::<IToastActivatedEventArgs>::ask(more).and_then(|more| {
                    let mut text = null_mut();
                    let result = (more.Arguments)(more.this(), &raw mut text);
                    (result >= 0).then(|| handler.runtime.take(text))
                });
                let words = words.unwrap_or_default();
                event_of(words.split('|').next().unwrap_or_default())
            }
            What::Dismissed => {
                let mut reason = USER_CANCELED;
                if let Some(more) = Com::<IToastDismissedEventArgs>::ask(more) {
                    (more.Reason)(more.this(), &raw mut reason);
                }
                if reason != USER_CANCELED {
                    return S_OK;
                }
                NotificationEvent::Closed
            }
            What::Failed => NotificationEvent::Refused,
        };
        handler.shared.end(handler.it, event);
    }
    S_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_has_no_meaning() {
        let new = Notification {
            title: "<b>\"1\" & 2</b>".into(),
            text: "a\u{1}b\nc".into(),
            actions: vec!["Yes \"&\"".into()],
            ..Notification::default()
        };
        assert_eq!(
            xml(&new, ""),
            "<toast launch=\"default\"><visual><binding template=\"ToastGeneric\">\
             <text>&lt;b&gt;&quot;1&quot; &amp; 2&lt;/b&gt;</text><text>a b\nc</text></binding></visual>\
             <actions><action content=\"Yes &quot;&amp;&quot;\" arguments=\"0\"/></actions></toast>"
        );
        let new = Notification {
            place: "/a?b=1&c=|".into(),
            actions: vec!["Yes".into()],
            ..Notification::default()
        };
        let about = about(&new, "f0", "7", 9);
        assert_eq!(about, "|f0|7|9|/a?b=1&c=|");
        let text = xml(&new, &about);
        assert!(
            text.contains(r#"launch="default|f0|7|9|/a?b=1&amp;c=|""#),
            "{text}"
        );
        assert!(
            text.contains(r#"arguments="0|f0|7|9|/a?b=1&amp;c=|""#),
            "{text}"
        );
    }
}
