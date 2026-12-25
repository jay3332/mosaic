//! The clipboard in several forms at once.
//!
//! From the first use on, a thread has the clipboard, for text as well: a program that has copied something may take long until it gives it, and the
//! windows go on meanwhile. Only what this program promised is made on the main thread, because the system asks for it there.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{ClassType, DeclaredClass, class, declare_class, msg_send, msg_send_id, mutability};
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardItemDataProvider};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSObject, NSString, NSURL};

use super::super::run_loop::{on_main, on_main_after, wait};
use super::super::types::{TIFF, form_of, forms, from_data, to_data, type_of};
use super::{State, view};
use crate::clipboard::{Content, Form, MAX_BYTES, Offer, Order, Source, forms_of};
use crate::event::{Notice, RequestId};
use crate::reactor::{self, Item};

/// How long another program may take until it gives something, in seconds. The system waits longer than anybody wants to.
const PATIENCE: u32 = 20;
/// How long the end of the program waits for the thread, and how long when something still has to be made for those who paste it later.
const LAST: Duration = Duration::from_secs(1);
const LAST_MAKING: Duration = Duration::from_secs(10);

/// Tells the thread, which starts now if this is the first time.
pub(super) fn order(state: &State, order: Order) {
    let board = state
        .board
        .borrow_mut()
        .get_or_insert_with(|| {
            let work = Work::start();
            Rc::new(move |order| work.order(order))
        })
        .clone();
    board(order);
}

/// The thread, as the program sees it.
struct Work(Arc<Shared>);

/// What is to be done, for the thread that does it.
struct Shared {
    state: Mutex<Todo>,
    changed: Condvar,
}

#[derive(Default)]
struct Todo {
    orders: VecDeque<Order>,
    /// Questions that have no answer yet.
    open: Vec<RequestId>,
    /// What we have there.
    own: Option<Arc<Offered>>,
    /// The number of the thread that is at work. One that another program holds up is replaced, and goes away when it can.
    thread: u32,
    /// Whether something may still have to be made when the program ends.
    owes: bool,
    is_over: bool,
    has_ended: bool,
}

impl Shared {
    fn todo(&self) -> MutexGuard<'_, Todo> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets a new thread do what is to be done from now on.
    fn replace_thread(self: &Arc<Self>) {
        let mut todo = self.todo();
        todo.thread += 1;
        let (shared, number) = (self.clone(), todo.thread);
        std::thread::spawn(move || work(&shared, number));
    }

    /// Answers a question, unless it has been answered already.
    fn answer(&self, request: RequestId, notice: Notice) -> bool {
        let mut todo = self.todo();
        let Some(i) = todo.open.iter().position(|open| *open == request) else {
            return false;
        };
        todo.open.swap_remove(i);
        on_main(move || reactor::post(Item::Notice(notice)));
        true
    }

    /// Waits for the next thing to do. None for a thread that isn't needed any more.
    fn next(&self, number: u32) -> Option<Order> {
        let mut todo = self.todo();
        while todo.thread == number && !todo.is_over && todo.orders.is_empty() {
            todo = self
                .changed
                .wait(todo)
                .unwrap_or_else(PoisonError::into_inner);
        }
        (todo.thread == number)
            .then(|| todo.orders.pop_front())
            .flatten()
    }

    /// What we have there, unless somebody else has copied something since.
    fn own(&self) -> Option<Arc<Offered>> {
        let mut todo = self.todo();
        todo.own.take_if(|own| !own.is_there());
        todo.own.clone()
    }
}

impl Work {
    fn start() -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            changed: Condvar::new(),
        });
        shared.replace_thread();
        Self(shared)
    }

    fn order(&self, order: Order) {
        // What the program hears when it takes too long.
        let question = match &order {
            Order::Offer(_) => None,
            Order::Text(request) => Some((*request, Notice::Clipboard(*request, None))),
            Order::Forms(request) => Some((*request, Notice::ClipboardForms(*request, Vec::new()))),
            Order::Read(request, _) => Some((*request, Notice::ClipboardContent(*request, None))),
        };
        let mut todo = self.0.todo();
        todo.owes |= question.is_none();
        todo.orders.push_back(order);
        if let Some((request, notice)) = question {
            todo.open.push(request);
            let shared = Arc::downgrade(&self.0);
            on_main_after(PATIENCE, move || {
                if let Some(shared) = shared.upgrade()
                    && shared.answer(request, notice)
                {
                    shared.replace_thread();
                }
            });
        }
        drop(todo);
        self.0.changed.notify_all();
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let mut todo = self.0.todo();
        todo.is_over = true;
        let last = if todo.owes { LAST_MAKING } else { LAST };
        drop(todo);
        self.0.changed.notify_all();
        let end = Instant::now() + last;
        while Instant::now() < end && !self.0.todo().has_ended {
            // Another program may be asking for something right now.
            wait(0.005);
        }
    }
}

/// Something of ours that is on the clipboard.
struct Offered {
    offers: Vec<Offer>,
    /// Whether some of it isn't with the system yet.
    is_promised: bool,
    /// The number that the clipboard had then. With every change it gets another one.
    change: isize,
}

impl Offered {
    fn is_there(&self) -> bool {
        // SAFETY: a plain query.
        unsafe { NSPasteboard::generalPasteboard().changeCount() == self.change }
    }
}

/// What the thread does.
fn work(shared: &Arc<Shared>, number: u32) {
    while let Some(order) = shared.next(number) {
        autoreleasepool(|_| match order {
            Order::Offer(offers) => {
                let new = offer(offers, false);
                let mut todo = shared.todo();
                todo.owes = new.is_promised || !todo.orders.is_empty();
                todo.own = Some(Arc::new(new));
            }
            Order::Text(request) => {
                let text = match read(shared.own().as_deref(), &Form::Text) {
                    Some(Content::Text(text)) => Some(text),
                    _ => None,
                };
                shared.answer(request, Notice::Clipboard(request, text));
            }
            Order::Forms(request) => {
                let own = shared.own();
                let forms = own.map_or_else(there, |own| forms_of(&own.offers));
                shared.answer(request, Notice::ClipboardForms(request, forms));
            }
            Order::Read(request, form) => {
                let content = read(shared.own().as_deref(), &form);
                shared.answer(request, Notice::ClipboardContent(request, content));
            }
        });
    }
    if shared.todo().thread != number {
        return;
    }
    // Soon nobody can ask this program any more, so all that was promised is made now.
    if let Some(own) = shared.own().filter(|own| own.is_promised) {
        autoreleasepool(|_| offer(own.offers.clone(), true));
    }
    shared.todo().has_ended = true;
}

/// Puts these on the clipboard. Whatever may be large is promised, unless all of it has to be there now.
fn offer(offers: Vec<Offer>, is_last: bool) -> Offered {
    // SAFETY: plain requests, with types that the system has named. The provider is kept as long as somebody may ask it.
    unsafe {
        let first = NSPasteboardItem::new();
        let mut items = vec![first.clone()];
        let mut names: Vec<Retained<NSString>> = Vec::new();
        let mut promised = Vec::new();
        for offer in &offers {
            let Some(name) = type_of(&offer.form).filter(|name| !names.contains(name)) else {
                continue;
            };
            names.push(name.clone());
            let ready = match &offer.source {
                // The system wants to know how many there are.
                _ if is_last || offer.form == Form::Files => offer.content(),
                Source::Ready(content) if matches!(offer.form, Form::Text | Form::Html) => {
                    Some(content.clone())
                }
                _ => {
                    promised.push(name);
                    continue;
                }
            };
            match ready.as_deref() {
                Some(Content::Files(files)) => {
                    for (i, file) in files.iter().enumerate() {
                        if i > 0 {
                            items.push(NSPasteboardItem::new());
                        }
                        if let (Some(item), Some(address)) = (items.last(), address(file)) {
                            item.setString_forType(&address, &name);
                        }
                    }
                }
                Some(content) => {
                    if let Some(data) = to_data(content) {
                        first.setData_forType(&data, &name);
                    }
                }
                None => {}
            }
        }
        let is_promised = !promised.is_empty();
        if is_promised {
            let provider = Provider::new(offers.clone());
            let provider = ProtocolObject::from_ref(&*provider);
            first.setDataProvider_forTypes(provider, &NSArray::from_vec(promised));
        }
        let board = NSPasteboard::generalPasteboard();
        board.clearContents();
        let items = items.into_iter().map(ProtocolObject::from_retained);
        board.writeObjects(&NSArray::from_vec(items.collect()));
        Offered {
            offers,
            is_promised,
            change: board.changeCount(),
        }
    }
}

fn address(file: &std::path::Path) -> Option<Retained<NSString>> {
    // SAFETY: a path.
    unsafe {
        let url = NSURL::fileURLWithPath(&NSString::from_str(file.to_str()?));
        url.absoluteString()
    }
}

declare_class!(
    /// Makes what other programs want. The system keeps it until something else is on the clipboard.
    struct Provider;

    // SAFETY: there is nothing in it that changes.
    unsafe impl ClassType for Provider {
        type Super = NSObject;
        type Mutability = mutability::Immutable;
        const NAME: &'static str = "MosaicClipboard";
    }

    impl DeclaredClass for Provider {
        type Ivars = Vec<Offer>;
    }

    unsafe impl NSObjectProtocol for Provider {}

    // SAFETY: the method has this type.
    unsafe impl NSPasteboardItemDataProvider for Provider {
        #[method(pasteboard:item:provideDataForType:)]
        fn provide(&self, _: Option<&NSPasteboard>, item: &NSPasteboardItem, name: &NSString) {
            let is_wanted = |offer: &&Offer| type_of(&offer.form).is_some_and(|n| *n == *name);
            let content = self.ivars().iter().find(is_wanted).and_then(Offer::content);
            if let Some(data) = content.as_deref().and_then(to_data) {
                // SAFETY: a type that was promised.
                unsafe { item.setData_forType(&data, name) };
            }
        }
    }
);

impl Provider {
    fn new(offers: Vec<Offer>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(offers);
        // SAFETY: the initializer of `NSObject`.
        unsafe { msg_send_id![super(this), init] }
    }
}

fn items() -> Vec<Retained<NSPasteboardItem>> {
    // SAFETY: plain queries.
    let items = unsafe { NSPasteboard::generalPasteboard().pasteboardItems() };
    items
        .map(|items| items.to_vec_retained())
        .unwrap_or_default()
}

/// The forms of what another program has there.
fn there() -> Vec<Form> {
    // SAFETY: a plain query.
    let types = |item: &Retained<NSPasteboardItem>| unsafe { item.types() }.to_vec_retained();
    let types: Vec<_> = items().iter().flat_map(types).collect();
    forms(types.iter().map(|name| &**name))
}

fn read(own: Option<&Offered>, form: &Form) -> Option<Content> {
    if let Some(own) = own {
        let offer = own.offers.iter().find(|offer| offer.form == *form)?;
        return offer.content().map(Arc::unwrap_or_clone);
    }
    // SAFETY: plain queries.
    let board = unsafe { NSPasteboard::generalPasteboard() };
    match form {
        Form::Text => return view::text(&board).map(Content::Text),
        Form::Files => {
            let files: Vec<PathBuf> = view::files(&board);
            return (!files.is_empty()).then_some(Content::Files(files));
        }
        _ => {}
    }
    items().iter().find_map(|item| {
        // SAFETY: plain queries, with types that are there.
        unsafe {
            let types = item.types();
            let own = type_of(form)?;
            let same = || {
                types
                    .iter()
                    .find(|name| form_of(name).as_ref() == Some(form))
            };
            let name = types.iter().find(|name| **name == *own).or_else(same)?;
            let data = item.dataForType(name)?;
            if name.to_string() == TIFF {
                from_data(form, &*png(&data)?)
            } else {
                from_data(form, &data)
            }
        }
    })
}

/// A PNG of a TIFF, which is what the programs of the system give when a picture is copied.
fn png(tiff: &NSData) -> Option<Retained<NSData>> {
    const PNG: usize = 4;
    if tiff.len() > MAX_BYTES {
        return None;
    }
    // SAFETY: the methods have these types. A few bytes could claim to be a picture that needs all the memory, so its size comes first.
    unsafe {
        let picture: Option<Retained<AnyObject>> =
            msg_send_id![class!(NSBitmapImageRep), imageRepWithData: tiff];
        let picture = picture?;
        let (width, height): (isize, isize) = (
            msg_send![&picture, pixelsWide],
            msg_send![&picture, pixelsHigh],
        );
        let pixels = usize::try_from(width)
            .ok()?
            .checked_mul(usize::try_from(height).ok()?)?;
        if pixels > MAX_BYTES / 4 {
            return None;
        }
        let nothing = NSDictionary::<NSString, AnyObject>::new();
        msg_send_id![&picture, representationUsingType: PNG, properties: &*nothing]
    }
}
