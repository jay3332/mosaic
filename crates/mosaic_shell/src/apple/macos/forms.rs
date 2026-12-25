//! The clipboard in several forms at once.
//!
//! From the first use on, a thread has the clipboard, for text as well: a program that has copied something may take long until it gives it, and the
//! windows go on meanwhile. Only what this program promised is made on the main thread, because the system asks for it there.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{ClassType, DeclaredClass, class, declare_class, msg_send, msg_send_id, mutability};
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardItemDataProvider};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSObject, NSString, NSURL};

use super::super::run_loop::{on_main, wait};
use super::super::types::{TIFF, form_of, forms, from_data, to_data, type_of};
use super::{State, view};
use crate::clipboard::{Content, Form, MAX_BYTES, Offer, Order, Source};
use crate::event::Notice;
use crate::reactor::{self, Item};

/// How long the end of the program waits for the thread, and how long when something still has to be made for those who paste it later.
const LAST: Duration = Duration::from_secs(1);
const LAST_MAKING: Duration = Duration::from_secs(10);

/// Whether something on the clipboard may still have to be made.
static OWES: AtomicBool = AtomicBool::new(false);

/// Tells the thread, which starts now if this is the first time.
pub(super) fn order(state: &State, order: Order) {
    let board = state
        .board
        .borrow_mut()
        .get_or_insert_with(|| {
            let thread = Thread::start();
            Rc::new(move |order| thread.order(order))
        })
        .clone();
    board(order);
}

/// The thread, as the program sees it.
struct Thread {
    orders: Option<Sender<Order>>,
    /// Closed when the thread ends.
    ended: Receiver<()>,
}

impl Thread {
    fn start() -> Self {
        let (orders, receiver) = channel();
        let (at_end, ended) = channel();
        std::thread::spawn(move || {
            work(&receiver);
            drop(at_end);
        });
        Self {
            orders: Some(orders),
            ended,
        }
    }

    fn order(&self, order: Order) {
        if matches!(order, Order::Offer(_)) {
            OWES.store(true, Ordering::Release);
        }
        if let Some(orders) = &self.orders {
            let _ = orders.send(order);
        }
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        self.orders = None;
        let is_making = OWES.load(Ordering::Acquire);
        let end = Instant::now() + if is_making { LAST_MAKING } else { LAST };
        while Instant::now() < end
            && self.ended.recv_timeout(Duration::ZERO) == Err(RecvTimeoutError::Timeout)
        {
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
fn work(orders: &Receiver<Order>) {
    let mut own: Option<Offered> = None;
    let tell = |notice| on_main(move || reactor::post(Item::Notice(notice)));
    for order in orders {
        autoreleasepool(|_| {
            own.take_if(|own| !own.is_there());
            match order {
                Order::Offer(offers) => {
                    let new = offer(offers, false);
                    OWES.store(new.is_promised, Ordering::Release);
                    own = Some(new);
                }
                Order::Text(request) => {
                    let text = match read(own.as_ref(), &Form::Text) {
                        Some(Content::Text(text)) => Some(text),
                        _ => None,
                    };
                    tell(Notice::Clipboard(request, text));
                }
                Order::Forms(request) => {
                    let forms = own.as_ref().map_or_else(there, all);
                    tell(Notice::ClipboardForms(request, forms));
                }
                Order::Read(request, form) => {
                    tell(Notice::ClipboardContent(request, read(own.as_ref(), &form)));
                }
            }
        });
    }
    // Soon nobody can ask this program any more, so all that was promised is made now.
    if let Some(own) = own.filter(|own| own.is_promised && own.is_there()) {
        autoreleasepool(|_| offer(own.offers, true));
    }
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

/// The forms of what we have there.
fn all(own: &Offered) -> Vec<Form> {
    let mut forms = Vec::new();
    for offer in &own.offers {
        if !forms.contains(&offer.form) {
            forms.push(offer.form.clone());
        }
    }
    forms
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
