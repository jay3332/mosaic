//! The clipboard in several forms at once.
//!
//! From the first use on, a thread with a hidden window has the clipboard, for text as well: a program that has copied something may take long until it
//! gives it, and what this program gives is made when somebody asks for it. The windows go on meanwhile.

use std::borrow::Cow;
use std::cell::RefCell;
use std::os::windows::ffi::OsStrExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::null_mut;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::DataExchange::{
    EnumClipboardFormats, GetClipboardFormatNameW, GetClipboardOwner, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows_sys::Win32::System::Ole::{
    CF_BITMAP, CF_DIB, CF_DIBV5, CF_HDROP, CF_OEMTEXT, CF_TEXT, CF_UNICODETEXT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_MESSAGE, PM_NOREMOVE,
    PeekMessageW, PostMessageW, WM_DESTROYCLIPBOARD, WM_RENDERALLFORMATS, WM_RENDERFORMAT,
};

use super::clipboard::{Open, bytes_of, files, from_text, put, text};
use super::{Delivery, State, WAKE, Wake, create_hidden, picture, wide};
use crate::clipboard::{Content, Form, MAX_BYTES, Offer, Source, is_png};
use crate::event::{Notice, RequestId};

/// How often the clipboard is tried: for about a second. Programs of the system look into it after every change.
const TRIES: u32 = 200;
/// More forms than this are of no use to anybody.
const MOST_FORMS: usize = 256;
/// How long the end of the program waits for the thread, and how long when something still has to be made for those who paste it later.
const LAST: Duration = Duration::from_secs(1);
const LAST_MAKING: Duration = Duration::from_secs(10);

/// What the thread is told.
pub(super) enum Order {
    Offer(Vec<Offer>),
    /// Text, for the notice that is for text alone.
    Text(RequestId),
    Forms(RequestId),
    Read(RequestId, Form),
}

/// Tells the thread. Programs that only use text don't have the code behind it.
pub(super) type Board = Rc<dyn Fn(Order)>;

/// Whether something on the clipboard still has to be made.
static OWES: AtomicBool = AtomicBool::new(false);

/// Tells the thread, which starts now if this is the first time.
pub(super) fn order(state: &State, order: Order) {
    let board = state
        .board
        .borrow_mut()
        .get_or_insert_with(|| {
            let thread = Thread::start(state.wake.clone());
            Rc::new(move |order| thread.order(order))
        })
        .clone();
    board(order);
}

/// The thread, as the program sees it.
struct Thread {
    orders: Option<Sender<Order>>,
    /// Its window, once it is there.
    window: Arc<AtomicUsize>,
    /// Closed when the thread ends.
    ended: Receiver<()>,
}

impl Thread {
    fn start(wake: Arc<Wake>) -> Self {
        let (orders, receiver) = channel();
        let (at_end, ended) = channel();
        let window = Arc::new(AtomicUsize::new(0));
        let common = window.clone();
        std::thread::spawn(move || {
            work(&common, &wake, &receiver);
            drop(at_end);
        });
        Self {
            orders: Some(orders),
            window,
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
        self.call();
    }

    /// Without a window it looks for orders as soon as it has one.
    fn call(&self) {
        let window = self.window.load(Ordering::SeqCst);
        if window != 0 {
            // SAFETY: no pointers. If the window is gone it fails.
            unsafe { PostMessageW(window as HWND, WAKE, 0, 0) };
        }
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        self.orders = None;
        self.call();
        let is_making = OWES.load(Ordering::Acquire);
        let end = Instant::now() + if is_making { LAST_MAKING } else { LAST };
        while Instant::now() < end
            && self.ended.recv_timeout(Duration::from_millis(5)) == Err(RecvTimeoutError::Timeout)
        {
            // When text was written before there was the thread, a window of this one hears about it, and the other waits for that.
            // SAFETY: a valid structure. Nothing is taken away.
            unsafe {
                let mut message = std::mem::zeroed();
                PeekMessageW(&raw mut message, null_mut(), 0, 0, PM_NOREMOVE);
            }
        }
    }
}

/// Something of ours that is on the clipboard.
struct Offered {
    offer: Offer,
    /// The formats in which the system doesn't have it yet.
    owed: Vec<u32>,
}

thread_local! {
    static OFFERED: RefCell<Vec<Offered>> = const { RefCell::new(Vec::new()) };
}

/// What the thread does.
fn work(common: &AtomicUsize, wake: &Wake, orders: &Receiver<Order>) {
    let window = create_hidden("MosaicClipboard", procedure, HWND_MESSAGE).unwrap_or(null_mut());
    common.store(window as usize, Ordering::SeqCst);
    let tell = |notice| wake.deliver(Delivery::Notice(notice));
    loop {
        // Without a window nothing can wake it but the next order.
        let next = if window.is_null() {
            orders.recv().map_err(|_| TryRecvError::Disconnected)
        } else {
            orders.try_recv()
        };
        match next {
            Ok(Order::Offer(offers)) => offer(window, offers),
            Ok(Order::Text(request)) => {
                let text = match read(window, &Form::Text) {
                    Some(Content::Text(text)) => Some(text),
                    _ => None,
                };
                tell(Notice::Clipboard(request, text));
            }
            Ok(Order::Forms(request)) => tell(Notice::ClipboardForms(request, forms(window))),
            Ok(Order::Read(request, form)) => {
                tell(Notice::ClipboardContent(request, read(window, &form)));
            }
            Err(TryRecvError::Empty) => {
                // SAFETY: a valid structure. Whoever asks for something of ours is answered inside of the first function.
                unsafe {
                    let mut message = std::mem::zeroed();
                    if GetMessageW(&raw mut message, null_mut(), 0, 0) <= 0 {
                        return;
                    }
                    DispatchMessageW(&raw const message);
                }
            }
            Err(TryRecvError::Disconnected) => {
                // SAFETY: our window, on its thread. The system asks it for all that is still to be made.
                unsafe { DestroyWindow(window) };
                return;
            }
        }
    }
}

/// # Safety
/// Only for the system to call.
unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        // Another program has opened the clipboard, and waits.
        WM_RENDERFORMAT => render(|format| format == w as u32),
        WM_RENDERALLFORMATS => {
            if let Some(_open) = Open::new(window, TRIES)
                && is_ours(window)
            {
                render(|_| true);
            }
        }
        WM_DESTROYCLIPBOARD => {
            OWES.store(false, Ordering::Release);
            drop(OFFERED.take());
        }
        // SAFETY: the same arguments.
        _ => return unsafe { DefWindowProcW(window, message, w, l) },
    }
    0
}

/// Makes what is owed in these formats, and gives it to the system.
fn render(is_wanted: impl Fn(u32) -> bool) {
    // Nothing is borrowed while the program makes it.
    let wanted: Vec<_> = OFFERED.with_borrow_mut(|offered| {
        let owed = offered.iter_mut().map(|o| {
            let formats: Vec<u32> = o.owed.extract_if(.., |f| is_wanted(*f)).collect();
            (o.offer.clone(), formats)
        });
        owed.filter(|(_, formats)| !formats.is_empty()).collect()
    });
    for (offer, formats) in wanted {
        if let Some(content) = make(&offer) {
            for format in formats {
                give(&content, format);
            }
        }
    }
}

/// A mistake in the program mustn't reach the system, which has called us.
fn make(offer: &Offer) -> Option<Arc<Content>> {
    catch_unwind(AssertUnwindSafe(|| offer.content()))
        .ok()
        .flatten()
}

fn is_ours(window: HWND) -> bool {
    // SAFETY: no arguments.
    !window.is_null() && unsafe { GetClipboardOwner() } == window
}

/// The number that a name has in this session. Zero for one that can't be.
fn number(name: &str) -> u32 {
    // SAFETY: a string that ends with zero.
    unsafe { RegisterClipboardFormatW(wide(name).as_ptr()) }
}

/// Browsers and office programs have agreed on these names.
fn html() -> u32 {
    number("HTML Format")
}

fn png() -> u32 {
    number("PNG")
}

/// The formats in which something of this form is given, the best first.
fn formats(form: &Form) -> Vec<u32> {
    match form {
        Form::Text => vec![CF_UNICODETEXT.into()],
        Form::Html => vec![html()],
        Form::Png => vec![png(), CF_DIBV5.into()],
        Form::Files => vec![CF_HDROP.into()],
        Form::Other(name) => vec![number(name)],
    }
}

fn give(content: &Content, format: u32) {
    let bytes = match content {
        Content::Text(text) => Cow::Owned(bytes_of(&from_text(text)).to_vec()),
        Content::Html(html) => Cow::Owned(write_html(html)),
        Content::Png(png) if format == u32::from(CF_DIBV5) => match picture::to_dib(png) {
            Some(dib) => Cow::Owned(dib),
            None => return,
        },
        Content::Png(bytes) | Content::Other(_, bytes) => Cow::Borrowed(&**bytes),
        Content::Files(files) => {
            // A `DROPFILES` with its size, and names in UTF-16. Two zeros are the end.
            let mut list = [&[20, 0, 0, 0], &[0; 12][..], &[1, 0, 0, 0]].concat();
            for file in files {
                let name: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
                list.extend_from_slice(bytes_of(&name));
            }
            list.extend_from_slice(&[0; 2]);
            Cow::Owned(list)
        }
    };
    put(format, &bytes);
}

/// Puts these on the clipboard. What is short is given at once, so it stays when the program crashes.
fn offer(window: HWND, offers: Vec<Offer>) {
    let Some(open) = Open::new(window, TRIES) else {
        return OWES.store(false, Ordering::Release);
    };
    open.empty();
    let mut given = Vec::new();
    let mut offered = Vec::new();
    for offer in offers {
        let mut owed = formats(&offer.form);
        // Of two in the same form the first one counts.
        owed.retain(|f| *f != 0 && !given.contains(f));
        given.extend_from_slice(&owed);
        match &offer.source {
            Source::Ready(content)
                if matches!(
                    **content,
                    Content::Text(_) | Content::Html(_) | Content::Files(_)
                ) =>
            {
                owed.drain(..).for_each(|format| give(content, format));
            }
            _ => owed.iter().for_each(|&format| {
                // SAFETY: the clipboard is open. Without memory it asks our window for it.
                unsafe { SetClipboardData(format, null_mut()) };
            }),
        }
        offered.push(Offered { offer, owed });
    }
    // While it was emptied, the window heard that what it had before is gone.
    let owes = offered.iter().any(|o| !o.owed.is_empty());
    OWES.store(owes, Ordering::Release);
    OFFERED.set(offered);
}

/// The forms of what is on the clipboard, each once.
fn forms(window: HWND) -> Vec<Form> {
    let mut forms = Vec::new();
    let mut add = |form| {
        if !forms.contains(&form) && forms.len() < MOST_FORMS {
            forms.push(form);
        }
    };
    if is_ours(window) {
        OFFERED.with_borrow(|offered| offered.iter().for_each(|o| add(o.offer.form.clone())));
        return forms;
    }
    let Some(_open) = Open::new(window, TRIES) else {
        return forms;
    };
    let (html, png, other_png) = (html(), png(), number("image/png"));
    let mut format = 0;
    loop {
        // SAFETY: the clipboard is open. The last one is zero, or an error.
        format = unsafe { EnumClipboardFormats(format) };
        // Those with fixed numbers that are left have no name.
        match format {
            0 => return forms,
            f if [CF_UNICODETEXT, CF_TEXT, CF_OEMTEXT].contains(&(f as u16)) => add(Form::Text),
            f if [CF_DIB, CF_DIBV5, CF_BITMAP].contains(&(f as u16)) => add(Form::Png),
            f if f == u32::from(CF_HDROP) => add(Form::Files),
            f if f == html => add(Form::Html),
            f if f == png || f == other_png => add(Form::Png),
            _ => {
                let mut name = [0; 256];
                // SAFETY: the room is as large as is said.
                let len = unsafe { GetClipboardFormatNameW(format, name.as_mut_ptr(), 256) };
                let form = Form::Other(String::from_utf16_lossy(&name[..len as usize]));
                if form.is_usable() {
                    add(form);
                }
            }
        }
    }
}

fn read(window: HWND, form: &Form) -> Option<Content> {
    if is_ours(window) {
        let find = |offered: &Vec<Offered>| {
            let mut offers = offered.iter().map(|o| &o.offer);
            offers.find(|o| o.form == *form).cloned()
        };
        let offer = OFFERED.with_borrow(find)?;
        return make(&offer).map(Arc::unwrap_or_clone);
    }
    let get = |format: u32| {
        let bytes = |bytes: &[u8]| (bytes.len() <= MAX_BYTES).then(|| bytes.to_vec());
        Open::new(window, TRIES)?.get(format, bytes).flatten()
    };
    // The clipboard is free again when these begin to work.
    match form {
        Form::Text => get(CF_UNICODETEXT.into()).map(|bytes| Content::Text(text(&bytes))),
        Form::Html => get(html()).map(|bytes| Content::Html(read_html(&bytes))),
        Form::Files => get(CF_HDROP.into()).map(|bytes| Content::Files(files(&bytes))),
        Form::Other(name) => get(number(name)).map(|bytes| Content::Other(name.clone(), bytes)),
        Form::Png => {
            let names = [png(), number("image/png")].into_iter();
            let file = names.filter_map(get).find(|bytes| is_png(bytes));
            // The system makes one from the other, and what it makes has no alpha.
            let from_dib = || picture::to_png(&get(first_dib(window)?)?);
            file.or_else(from_dib).map(Content::Png)
        }
    }
}

/// The kind of DIB that the program has given itself, which comes first.
fn first_dib(window: HWND) -> Option<u32> {
    let _open = Open::new(window, TRIES)?;
    let mut format = 0;
    loop {
        // SAFETY: the clipboard is open.
        format = unsafe { EnumClipboardFormats(format) };
        match format {
            0 => return None,
            f if f == u32::from(CF_DIB) || f == u32::from(CF_DIBV5) => return Some(f),
            _ => {}
        }
    }
}

/// `HTML Format`: a header that says where the page and the part begin and end, then the page.
fn write_html(html: &str) -> Vec<u8> {
    const BEFORE: &str = "<html><body>\r\n<!--StartFragment-->";
    const AFTER: &str = "<!--EndFragment-->\r\n</body></html>";
    let header = |page: usize, start: usize, end: usize, page_end: usize| {
        format!(
            "Version:0.9\r\nStartHTML:{page:010}\r\nEndHTML:{page_end:010}\r\n\
             StartFragment:{start:010}\r\nEndFragment:{end:010}\r\n"
        )
    };
    let page = header(0, 0, 0, 0).len();
    let start = page + BEFORE.len();
    let end = start + html.len();
    let header = header(page, start, end, end + AFTER.len());
    [&*header, BEFORE, html, AFTER].concat().into_bytes()
}

/// The part that was copied. When the numbers of the header are wrong the marks count, and without these the whole page.
fn read_html(bytes: &[u8]) -> String {
    let find = |what: &str| bytes.windows(what.len()).position(|w| w == what.as_bytes());
    let page = bytes.iter().position(|&b| b == b'<').unwrap_or(bytes.len());
    let number = |name: &str| {
        let digits = &bytes[find(name).filter(|at| *at < page)? + name.len()..];
        let len = digits.iter().take_while(|b| b.is_ascii_digit()).count();
        std::str::from_utf8(&digits[..len]).ok()?.parse().ok()
    };
    let by_number = || {
        let (start, end): (usize, usize) = (number("StartFragment:")?, number("EndFragment:")?);
        bytes.get(start..end).filter(|_| start >= page)
    };
    let by_mark = || {
        const START: &str = "<!--StartFragment-->";
        bytes.get(find(START)? + START.len()..find("<!--EndFragment-->")?)
    };
    let part = by_number().or_else(by_mark).unwrap_or(&bytes[page..]);
    String::from_utf8_lossy(part)
        .trim_end_matches('\0')
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_has_a_header() {
        let own = "<b>Grüße</b> 语";
        let bytes = write_html(own);
        assert_eq!(read_html(&bytes), own);
        let text = String::from_utf8(bytes.clone()).unwrap();
        let number = |name: &str| {
            let digits = &text[text.find(name).unwrap() + name.len()..];
            digits[..10].parse::<usize>().unwrap()
        };
        assert!(bytes[number("StartHTML:")..].starts_with(b"<html>"));
        assert_eq!(number("EndHTML:"), bytes.len());
        // Wrong numbers, then none, then no marks either.
        for (from, to) in [
            ("EndFragment:0", "EndFragment:9"),
            ("EndFragment:0", "EndFragment:-"),
            ("StartFragment:0", "StartFragment:99999999999999999999"),
        ] {
            assert_eq!(read_html(text.replace(from, to).as_bytes()), own);
        }
        let zeros = "StartFragment:0000000000";
        let start = text.find("StartFragment:").unwrap();
        let wrong = [&text[..start], zeros, &text[start + zeros.len()..]].concat();
        assert_eq!(read_html(wrong.as_bytes()), own);
        assert_eq!(read_html(b"Version:0.9\r\n<i>a</i>\0"), "<i>a</i>");
        assert_eq!(
            read_html(b"<!--EndFragment--><!--StartFragment-->"),
            "<!--EndFragment--><!--StartFragment-->"
        );
        assert_eq!(read_html(b"nothing"), "");
    }
}
