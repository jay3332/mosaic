//! Running in a web page, painted into a canvas: what `.exact` means there. `web/mosaic.js` is the other side, and the only thing that knows
//! the names of both.
//!
//! Texts and bytes go to the page as an address and a length. What comes from it is written to memory that [`mos_page_alloc`] has made, and
//! belongs to the function that gets it.

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int};

use mosaic_abi::{NoLocation, Place, Spoken, Tap};
use mosaic_scene::{
    Ask, Button, Input, Key, Modifiers, NamedKey, Point, PointerAction, PointerKind, Scene, Size,
    Str,
};
use mosaic_text::{PaintedSign, SignPainter};

use super::surface::Surface;
use crate::abi::{self, Op};
use crate::ops::{
    self, Answer, Answered, Arrival, HttpProblem, NotAwake, Scheduled, Sharing, Ticket, arrive,
    finish,
};
use crate::runtime::{Hook, Main, at_work, with};
use crate::services::disk::Entry;
use crate::services::http::{Call, Reply};
use crate::services::messages::{Heard, Message, Open, Tells};
use crate::services::storage::Problem;
use crate::services::{self, Wish};
use crate::turns::{self, Appearance};

#[link(wasm_import_module = "mosaic")]
unsafe extern "C" {
    fn say(text: *const u8, length: usize);
    /// Keeps the language for `read`, and gives its length.
    fn language() -> usize;
    /// Keeps what is stored under a key for `read`, and gives its length, or -1.
    fn stored(key: *const u8, key_length: usize) -> isize;
    fn read(to: *mut u8);
    /// 0 when it worked, 1 when there is no room, 2 when the browser doesn't allow it.
    fn store(key: *const u8, key_length: usize, text: *const u8, length: usize) -> u32;
    fn wait_stored(request: u32, key: *const u8, length: usize);
    fn forget(key: *const u8, key_length: usize) -> u32;
    fn random_bits() -> u32;
    fn now() -> f64;
    fn epoch() -> f64;
    fn offset(at: f64) -> f64;
    /// The same for the clocks of a place, or NaN.
    fn offset_in(zone: *const u8, length: usize, at: f64) -> f64;
    /// Width, height, pixels per px, dark, less motion, whether the pointer can hover, and more contrast.
    fn surroundings(to: *mut f64);
    fn ask_frame();
    /// Infinity is never.
    fn wake_at(time: f64);
    fn show(
        pixels: *const u32,
        width: u32,
        height: u32,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    );
    /// How wide a sign is that no font of the program has, as a part of the size of the text.
    fn sign_width(sign: *const u8, length: usize) -> f32;
    /// Keeps its pixels for `read`, and gives how many bytes they are, or 0. `to` gets left, top, width and height.
    fn paint_sign(sign: *const u8, length: usize, size: f32, color: u32, to: *mut i32) -> usize;
    fn set_title(text: *const u8, length: usize);
    fn set_cursor(name: *const u8, length: usize);
    fn open_url(url: *const u8, length: usize);
    /// With 0 nobody waits for whether it works.
    fn copy(request: u32, text: *const u8, length: usize);
    fn paste(request: u32);
    /// Gives a text, or else a picture.
    fn paste_items(request: u32);
    fn copy_picture(request: u32, data: *const u8, length: usize);
    fn paste_picture(request: u32);
    fn ask_to_notify(request: u32);
    fn fill_screen(request: u32, on: bool);
    fn keep_awake(on: bool);
    fn ask_location();
    /// 0 doesn't any more, 1 is rough and 2 exact.
    fn locate(how: u32);
    fn tap(number: u32);
    fn speak(
        request: u32,
        text: *const u8,
        length: usize,
        language: *const u8,
        language_length: usize,
    );
    /// The text that is read aloud ends here.
    fn hush(request: u32);
    fn notify_user(
        request: u32,
        title: *const u8,
        title_length: usize,
        text: *const u8,
        length: usize,
    );
    /// Name, title and text, with a 0 behind each.
    fn plan_message(request: u32, at: f64, parts: *const u8, length: usize);
    fn withdraw_message(id: *const u8, length: usize);
    /// Title and text, with a 0 behind each. The page tells what somebody does with it.
    fn show_message(request: u32, parts: *const u8, length: usize);
    fn take_message(request: u32);
    /// All parts with a 0 behind each.
    fn share(request: u32, parts: *const u8, length: usize);
    fn choose(request: u32, types: *const u8, length: usize, many: bool);
    fn save(name: *const u8, name_length: usize, data: *const u8, length: usize);
    /// Method, address, and names and values of headers, with a 0 behind each. With a `line`, the body comes with `next_part`. Otherwise it is 0.
    fn send(
        request: u32,
        line: i32,
        words: *const u8,
        words_length: usize,
        body: *const u8,
        length: usize,
        timeout: f64,
        redirects: bool,
        most: usize,
    );
    fn next_part(request: u32, line: i32, timeout: f64);
    /// How many bytes of the body have left that is sent with this `line`. Asked before `send`, so that it counts them.
    fn left_of(line: i32) -> i32;
    fn close_answer(line: i32);
    fn fetch_picture(number: u32, url: *const u8, length: usize);
    /// Shows or hides the keyboard, and tells it about the field.
    fn set_field(
        is_there: bool,
        area: *const f32,
        kind: *const u8,
        kind_length: usize,
        multiline: bool,
        enter_submits: bool,
        text: *const u8,
        length: usize,
        from: u32,
        to: u32,
    );
    fn closed();
}

/// Calls something of the page.
macro_rules! page {
    ($name:ident($($argument:expr),*)) => {
        // SAFETY: the page has these functions, and only reads what it is given.
        unsafe { $name($($argument),*) }
    };
}

/// What the page will answer.
enum Waiting {
    Text(Ticket),
    Paste,
    Picture(Ticket),
    Files(Ticket),
    Done(Ticket),
    Shared(Ticket),
    Planned(Ticket),
    Spoken(Ticket),
    Changed(Ticket),
    Http(Ticket),
    HttpPart(Ticket),
}

#[derive(Default)]
struct Page {
    is_open: Cell<bool>,
    /// The screen stays on.
    is_awake: Cell<bool>,
    surface: RefCell<Option<Surface>>,
    turns: RefCell<Option<turns::Turns>>,
    waiting: RefCell<Vec<(u32, Waiting)>>,
    requests: Cell<u32>,
    /// When the scene wants its next frame.
    next: Cell<Option<f64>>,
    /// The numbers of answers that come in parts.
    lines: RefCell<Vec<i32>>,
    /// Files that are on their way, for the call that comes after them.
    files: RefCell<Vec<Entry>>,
}

/// What the page says about the place of the device.
enum Located {
    Allowed(Result<(), NoLocation>),
    At(Result<Place, NoLocation>),
}

/// Follows what the program wants to know about that place, after something that the page has said.
type Finder = fn(Option<Located>);

/// Only programs that can ask for it have the code.
static FINDER: Hook<Finder> = Hook::new();

/// The program has `location`.
pub(crate) fn may_locate() {
    FINDER.set(|said| {
        match said {
            Some(Located::Allowed(answer)) => services::location::answered(answer),
            Some(Located::At(found)) => services::location::found(found),
            None => {}
        }
        services::location::follow(
            |_, _| page!(ask_location()),
            |exact| page!(locate(exact.map_or(0, |exact| 1 + u32::from(exact)))),
        );
    });
}

static PAGE: Main<std::cell::LazyCell<Page>> = Main::new(std::cell::LazyCell::new(Page::default));

/// Messages that somebody can click or answer.
struct Messenger {
    open: RefCell<Open<u32>>,
    show: fn(Message),
    /// The page shows this one at its time.
    plan: fn(u32, Message),
    withdraw: fn(&str),
    /// Takes those away for which nobody waits any more.
    look: fn(),
    heard: fn(u32, Heard),
}

static MESSAGES: Main<Messenger> = Main::new(Messenger {
    open: RefCell::new(Open::new()),
    show: |message| {
        let request = next_request();
        let parts = words([message.title.as_str(), &message.text]);
        page!(show_message(request, parts.as_ptr(), parts.len()));
        MESSAGES.open.borrow_mut().add(request, message);
    },
    plan: |request, message| MESSAGES.open.borrow_mut().add(request, message),
    withdraw: |id| {
        let gone = MESSAGES.open.borrow_mut().take(id);
        for (request, message) in gone {
            page!(take_message(request));
            message.gone();
        }
    },
    look: || {
        let all = MESSAGES.open.borrow_mut().forgotten();
        all.into_iter()
            .for_each(|request| page!(take_message(request)));
    },
    heard: |request, what| {
        MESSAGES.open.borrow_mut().heard(request, what);
    },
});

/// Only programs that have such messages have the code.
static MESSENGER: Hook<&'static Messenger> = Hook::new();

/// The program has `notifications.ask`, or messages that lead to a place in it.
pub(crate) fn may_tell() {
    MESSENGER.set(&MESSAGES);
}

fn next_request() -> u32 {
    let request = PAGE.requests.get() + 1;
    PAGE.requests.set(request);
    request
}

fn wait_for(what: Waiting) -> u32 {
    let request = next_request();
    PAGE.waiting.borrow_mut().push((request, what));
    request
}

fn answered(request: u32) -> Option<Waiting> {
    let mut waiting = PAGE.waiting.borrow_mut();
    let at = waiting.iter().position(|(other, _)| *other == request)?;
    Some(waiting.swap_remove(at).1)
}

fn read_bytes(length: usize) -> Vec<u8> {
    let mut bytes = vec![0; length];
    page!(read(bytes.as_mut_ptr()));
    bytes
}

fn read_text(length: usize) -> String {
    String::from_utf8(read_bytes(length)).unwrap_or_default()
}

/// The browser has a font with emoji, which the program can't read.
pub(crate) const PAINTER: SignPainter = SignPainter {
    width: |sign| page!(sign_width(sign.as_ptr(), sign.len())),
    paint: |sign, size, color| {
        let mut area = [0i32; 4];
        let length = page!(paint_sign(
            sign.as_ptr(),
            sign.len(),
            size,
            color,
            area.as_mut_ptr()
        ));
        let [left, top, width, height] = area;
        (length > 0).then(|| PaintedSign {
            left,
            top,
            width: width as u32,
            height: height as u32,
            pixels: read_bytes(length),
        })
    },
};

pub(crate) fn print(line: &str) {
    page!(say(line.as_ptr(), line.len()));
}

pub(crate) fn random() -> u64 {
    u64::from(page!(random_bits())) << 32 | u64::from(page!(random_bits()))
}

pub(crate) fn since_1970() -> f64 {
    page!(epoch())
}

pub(crate) fn utc_offset(at: f64) -> f64 {
    page!(offset(at))
}

pub(crate) fn zone_offset(zone: &str, at: f64) -> f64 {
    page!(offset_in(zone.as_ptr(), zone.len(), at))
}

/// What the browser calls a text of this program. All pages of a site have one storage, and `ownName` in service.js of mosaic_js says the same.
fn own_name(key: &str) -> String {
    // SAFETY: the program has a C string there, or null.
    format!("{}:{key}", with(|rt| unsafe { abi::c_text(rt.app.id) }))
}

pub(crate) fn storage_get(key: &str) -> Option<String> {
    let key = own_name(key);
    let length = page!(stored(key.as_ptr(), key.len()));
    usize::try_from(length).ok().map(read_text)
}

pub(crate) fn storage_set(key: &str, text: &str) -> Problem {
    let key = own_name(key);
    problem(page!(store(
        key.as_ptr(),
        key.len(),
        text.as_ptr(),
        text.len()
    )))
}

pub(crate) fn storage_remove(key: &str) -> Problem {
    let key = own_name(key);
    problem(page!(forget(key.as_ptr(), key.len())))
}

fn problem(number: u32) -> Problem {
    match number {
        0 => Problem::None,
        1 => Problem::Full,
        _ => Problem::Refused,
    }
}

pub(crate) fn storage_changed(op: *mut crate::abi::Op, key: &str) {
    let key = own_name(key);
    let ticket = crate::runtime::with(|rt| rt.ops.add(op));
    page!(wait_stored(
        wait_for(Waiting::Changed(ticket)),
        key.as_ptr(),
        key.len()
    ));
}

/// A text that the page reads aloud. When this is dropped, it is silent.
struct Voice(u32);

impl Drop for Voice {
    fn drop(&mut self) {
        // Otherwise it is over already.
        if answered(self.0).is_some() {
            page!(hush(self.0));
        }
    }
}

/// `speech.utter`
pub(crate) fn read_aloud(op: *mut Op, text: &str, tag: &str) {
    let ticket = with(|rt| rt.ops.add(op));
    let request = wait_for(Waiting::Spoken(ticket));
    with(|rt| rt.ops.hold(ticket, Box::new(Voice(request))));
    page!(speak(
        request,
        text.as_ptr(),
        text.len(),
        tag.as_ptr(),
        tag.len()
    ));
}

/// Words with a 0 behind each.
fn words<'a>(words: impl IntoIterator<Item = &'a str>) -> Vec<u8> {
    let mut all = Vec::new();
    for word in words {
        all.extend(word.bytes().filter(|byte| *byte != 0));
        all.push(0);
    }
    all
}

/// With a `line`, the answer comes in parts. Otherwise it is 0.
pub(crate) fn http_send(op: *mut Op, line: i32, call: &Call) {
    let ticket = with(|rt| rt.ops.add(op));
    let request = wait_for(Waiting::Http(ticket));
    let headers = call.headers.iter().flat_map(|(name, value)| [name, value]);
    let start = [call.method, call.url.as_str()];
    let words = words(start.into_iter().chain(headers.map(String::as_str)));
    let body = &call.body;
    page!(send(
        request,
        line,
        words.as_ptr(),
        words.len(),
        body.as_ptr(),
        body.len(),
        call.timeout,
        call.redirects,
        call.most
    ));
}

/// Answers that come in parts.
pub(crate) mod flow {
    use super::{
        Call, Op, PAGE, Waiting, close_answer, http_send, left_of, next_part, wait_for, with,
    };

    pub(crate) fn open(op: *mut Op, line: i32, call: Call) {
        // After a redirect. But the page keeps what it counts for a new one.
        if is_there(line) {
            close(line);
        }
        PAGE.lines.borrow_mut().push(line);
        http_send(op, line, &call);
    }

    pub(crate) fn is_there(line: i32) -> bool {
        PAGE.lines.borrow().contains(&line)
    }

    pub(crate) fn hear(op: *mut Op, line: i32, timeout: f64) {
        let request = wait_for(Waiting::HttpPart(with(|rt| rt.ops.add(op))));
        // Without the connection, nobody waits for the answer.
        if is_there(line) {
            page!(next_part(request, line, timeout));
        }
    }

    pub(crate) fn left(line: i32) -> i32 {
        page!(left_of(line))
    }

    pub(crate) fn close(line: i32) {
        PAGE.lines.borrow_mut().retain(|other| *other != line);
        // It can also know one that was never opened, from `left`.
        page!(close_answer(line));
    }
}

/// Loads a picture. It comes back through [`mos_page_picture`].
pub(crate) fn load_picture(number: u32, url: &str) {
    page!(fetch_picture(number, url.as_ptr(), url.len()));
}

/// The page and the size of its canvas.
fn around() -> (Input, Appearance) {
    let mut all = [0.0; 7];
    page!(surroundings(all.as_mut_ptr()));
    let [
        width,
        height,
        scale,
        dark,
        less_motion,
        can_hover,
        high_contrast,
    ] = all;
    let size = Input::Resize {
        size: Size::new(width as f32, height as f32),
        scale: scale as f32,
        insets: [0.0; 4],
    };
    let appearance = Appearance {
        dark: dark != 0.0,
        reduced_motion: less_motion != 0.0,
        right_to_left: turns::is_rtl(),
        can_hover: can_hover != 0.0,
        // Browsers make a page larger as a whole.
        text_size: 0,
        high_contrast: high_contrast != 0.0,
    };
    (size, appearance)
}

/// Starts the program. The page goes on with it afterwards.
pub(super) fn run(app: &'static abi::App) -> Result<(), String> {
    let title = super::title_of(app);
    page!(set_title(title.as_ptr(), title.len()));
    super::begin(app, read_text(page!(language())));
    turns::pass_time(page!(now()));
    let (size, appearance) = around();
    PAGE.turns.replace(Some(turns::Turns::new()));
    PAGE.surface.replace(Some(Surface::new()));
    turns::open(super::new_scene(), size, appearance);
    PAGE.is_open.set(true);
    after();
    page!(ask_frame());
    Ok(())
}

/// Does what the program and its scene want from the page, and plans what comes next.
fn after() {
    loop {
        for wish in services::wishes() {
            fulfill(wish);
        }
        if !PAGE.is_open.get() {
            return;
        }
        at_work(0, Scene::take_asks).into_iter().for_each(answer);
        if with(|rt| rt.wishes.is_empty()) {
            break;
        }
    }
    if let Some(messenger) = MESSENGER.get() {
        (messenger.look)();
    }
    let wanted = services::wants_awake();
    if PAGE.is_awake.replace(wanted) != wanted {
        page!(keep_awake(wanted));
    }
    if let Some(find) = FINDER.get() {
        find(None);
    }
    let now = page!(now());
    let is_due = PAGE.next.get().is_some_and(|next| next <= now);
    let mut turns = PAGE.turns.borrow_mut();
    let have_passed = turns.as_mut().is_some_and(turns::Turns::have_passed);
    if have_passed || is_due || turns::waits_for_frame() || ops::has_arrivals() {
        page!(ask_frame());
    }
    let later = [PAGE.next.get().filter(|_| !is_due), turns::timer_at()];
    let next = later.into_iter().flatten().fold(f64::INFINITY, f64::min);
    page!(wake_at(next));
}

fn answer(ask: Ask) {
    match ask {
        Ask::Copy(text) => page!(copy(0, text.as_ptr(), text.len())),
        Ask::Paste { items: false } => page!(paste(wait_for(Waiting::Paste))),
        Ask::Paste { items: true } => page!(paste_items(wait_for(Waiting::Paste))),
        Ask::Cursor(cursor) => {
            let name = cursor.name();
            page!(set_cursor(name.as_ptr(), name.len()));
        }
        Ask::TextInput(state) => {
            let nothing = std::ptr::null();
            let Some(state) = state else {
                return page!(set_field(
                    false,
                    std::ptr::null(),
                    nothing,
                    0,
                    false,
                    false,
                    nothing,
                    0,
                    0,
                    0
                ));
            };
            let (at, size) = state.caret;
            let area = [at.x, at.y, size.width, size.height];
            let (kind, text) = (state.kind.name(), state.text.as_str());
            let (from, to) = state.selection;
            page!(set_field(
                true,
                area.as_ptr(),
                kind.as_ptr(),
                kind.len(),
                state.multiline,
                state.enter_submits,
                text.as_ptr(),
                text.len(),
                from,
                to
            ));
        }
        Ask::Open(url) => page!(open_url(url.as_ptr(), url.len())),
    }
}

pub(super) fn feel(what: Tap) {
    page!(tap(what as u32));
}

fn fulfill(wish: Wish) {
    match wish {
        Wish::Title(_, title) => page!(set_title(title.as_ptr(), title.len())),
        // A page is one window.
        Wish::Window(_) => {}
        Wish::Close(_) => close(),
        Wish::OpenUrl(url) => page!(open_url(url.as_ptr(), url.len())),
        Wish::Tap(_) => {}
        Wish::Copy { ticket, text } => {
            let request = wait_for(Waiting::Done(ticket));
            page!(copy(request, text.as_ptr(), text.len()));
        }
        Wish::FullScreen { ticket, on, .. } => {
            page!(fill_screen(wait_for(Waiting::Done(ticket)), on));
        }
        Wish::Paste(ticket) => page!(paste(wait_for(Waiting::Text(ticket)))),
        Wish::CopyPicture { ticket, data } => {
            let request = wait_for(Waiting::Done(ticket));
            page!(copy_picture(request, data.as_ptr(), data.len()));
        }
        Wish::PastePicture(ticket) => page!(paste_picture(wait_for(Waiting::Picture(ticket)))),
        Wish::Choose {
            ticket,
            types,
            many,
        } => {
            let types = words(types.iter().map(String::as_str));
            let request = wait_for(Waiting::Files(ticket));
            page!(choose(request, types.as_ptr(), types.len(), many));
        }
        // A page can't show folders of the computer, or write to it.
        Wish::Pick { ticket, .. } => finish(ticket, Answer::Files(Vec::new())),
        Wish::SaveAs { ticket, name, data } => {
            page!(save(name.as_ptr(), name.len(), data.as_ptr(), data.len()));
            finish(ticket, Answer::Done(true));
        }
        Wish::AskToNotify(ticket) => page!(ask_to_notify(wait_for(Waiting::Done(ticket)))),
        Wish::Notify {
            ticket,
            title,
            text,
        } => {
            let request = wait_for(Waiting::Done(ticket));
            page!(notify_user(
                request,
                title.as_ptr(),
                title.len(),
                text.as_ptr(),
                text.len()
            ));
        }
        Wish::Plan(ticket, planned) => {
            let parts = [&planned.id, &planned.title, &planned.text];
            let parts = words(parts.map(String::as_str));
            let request = wait_for(Waiting::Planned(ticket));
            page!(plan_message(
                request,
                planned.at,
                parts.as_ptr(),
                parts.len()
            ));
            if let Some(messenger) = MESSENGER.get()
                && !planned.to.is_empty()
            {
                let message = Message {
                    tells: Tells::Nothing,
                    id: planned.id,
                    title: String::new(),
                    text: String::new(),
                    buttons: Vec::new(),
                    to: planned.to,
                };
                (messenger.plan)(request, message);
            }
        }
        Wish::Message(message) => {
            if !message.id.is_empty() {
                take_back(&message.id);
            }
            if let Some(messenger) = MESSENGER.get() {
                (messenger.show)(*message);
            }
        }
        Wish::Withdraw(id) => take_back(&id),
        Wish::Share {
            ticket,
            text,
            title,
            url,
        } => {
            let parts = words([title.as_str(), &text, &url]);
            let request = wait_for(Waiting::Shared(ticket));
            page!(share(request, parts.as_ptr(), parts.len()));
        }
    }
}

/// Whatever has this name goes away.
fn take_back(name: &str) {
    let id = words([name]);
    page!(withdraw_message(id.as_ptr(), id.len()));
    if let Some(messenger) = MESSENGER.get() {
        (messenger.withdraw)(name);
    }
}

fn close() {
    if PAGE.is_open.replace(false) {
        turns::end();
        // What the end of the program still wants.
        for wish in services::wishes() {
            if !matches!(wish, Wish::Close(_)) {
                fulfill(wish);
            }
        }
        page!(closed());
    }
}

/// Something that happened in the page. False if the program had no use for it, or has ended.
fn event(happens: impl FnOnce() -> bool) -> bool {
    if !PAGE.is_open.get() {
        return false;
    }
    turns::pass_time(page!(now()));
    let used = happens();
    after();
    used
}

fn input(input: Input) -> bool {
    event(|| {
        let used = turns::input(0, input);
        page!(ask_frame());
        used
    })
}

unsafe extern "C" {
    /// `int main(int, char **)`, with the name that it has in WebAssembly.
    #[link_name = "__main_argc_argv"]
    fn main(count: c_int, arguments: *mut *mut c_char) -> c_int;
}

/// Runs `main`, which opens the window. False if the program can't run.
#[unsafe(no_mangle)]
extern "C" fn mos_page_start() -> bool {
    // SAFETY: the program has it, and nothing of the program has run yet.
    unsafe { main(0, std::ptr::null_mut()) == 0 }
}

/// Memory for the page to write to.
#[unsafe(no_mangle)]
extern "C" fn mos_page_alloc(length: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; length].into_boxed_slice()).cast()
}

/// What the page has written.
fn taken(at: *mut u8, length: usize) -> Vec<u8> {
    if at.is_null() {
        return Vec::new();
    }
    // SAFETY: the page only gives what `mos_page_alloc` has made with this length, and once.
    unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(at, length)) }.into_vec()
}

fn taken_text(at: *mut u8, length: usize) -> String {
    String::from_utf8(taken(at, length)).unwrap_or_default()
}

/// The next picture.
#[unsafe(no_mangle)]
extern "C" fn mos_page_frame(time: f64) {
    event(|| {
        turns::arrivals();
        let frame = turns::frame(0, time);
        PAGE.next.set(frame.next);
        let mut surface = PAGE.surface.borrow_mut();
        let Some(surface) = surface.as_mut() else {
            return false;
        };
        let mut changed: Vec<mosaic_paint::IRect> = Vec::new();
        at_work(0, |scene| {
            let (size, scale) = (scene.window_size(), scene.scale());
            let pixels = |x: f32| (x * scale).round().max(1.0) as u32;
            let size = (pixels(size.width), pixels(size.height));
            surface.paint(scene, &frame, size, |area| changed.push(area));
        });
        let picture = &surface.pixmap;
        for area in changed {
            let area = area.intersect(&picture.bounds());
            page!(show(
                picture.pixels().as_ptr(),
                picture.width(),
                picture.height(),
                area.left,
                area.top,
                area.right,
                area.bottom
            ));
        }
        true
    });
}

/// The time given to `wake_at` has come.
#[unsafe(no_mangle)]
extern "C" fn mos_page_wake() {
    event(|| {
        turns::timers();
        turns::arrivals();
        true
    });
}

/// The canvas has another size, or the user prefers something else.
#[unsafe(no_mangle)]
extern "C" fn mos_page_changed() {
    event(|| {
        let (size, appearance) = around();
        turns::appearance(appearance);
        page!(ask_frame());
        turns::input(0, size)
    });
}

/// Bits for the keys that are held: shift, control, alt, meta.
fn modifiers(bits: u32) -> Modifiers {
    Modifiers {
        shift: bits & 1 != 0,
        control: bits & 2 != 0,
        alt: bits & 4 != 0,
        meta: bits & 8 != 0,
    }
}

#[unsafe(no_mangle)]
extern "C" fn mos_page_pointer(
    action: u32,
    x: f32,
    y: f32,
    kind: u32,
    id: i32,
    button: u32,
    pressure: f32,
    held: u32,
) -> bool {
    input(Input::Pointer {
        time: page!(now()),
        action: match action {
            0 => PointerAction::Down,
            1 => PointerAction::Move,
            2 => PointerAction::Up,
            3 => PointerAction::Cancel,
            _ => PointerAction::Leave,
        },
        position: Point::new(x, y),
        kind: match kind {
            0 => PointerKind::Mouse,
            1 => PointerKind::Touch,
            _ => PointerKind::Pen,
        },
        id,
        button: match button {
            1 => Button::Middle,
            2 => Button::Secondary,
            _ => Button::Primary,
        },
        pressure,
        modifiers: modifiers(held),
    })
}

#[unsafe(no_mangle)]
extern "C" fn mos_page_wheel(x: f32, y: f32, dx: f32, dy: f32, precise: bool, held: u32) -> bool {
    input(Input::Wheel {
        time: page!(now()),
        position: Point::new(x, y),
        delta: Point::new(dx, dy),
        precise,
        modifiers: modifiers(held),
    })
}

/// What `KeyboardEvent.key` is called for keys that type nothing.
const KEYS: [(&str, NamedKey); 29] = [
    ("Enter", NamedKey::Enter),
    ("Tab", NamedKey::Tab),
    (" ", NamedKey::Space),
    ("Escape", NamedKey::Escape),
    ("Backspace", NamedKey::Backspace),
    ("Delete", NamedKey::Delete),
    ("ArrowUp", NamedKey::Up),
    ("ArrowDown", NamedKey::Down),
    ("ArrowLeft", NamedKey::Left),
    ("ArrowRight", NamedKey::Right),
    ("Home", NamedKey::Home),
    ("End", NamedKey::End),
    ("PageUp", NamedKey::PageUp),
    ("PageDown", NamedKey::PageDown),
    ("Insert", NamedKey::Insert),
    ("ContextMenu", NamedKey::Menu),
    ("F1", NamedKey::F1),
    ("F2", NamedKey::F2),
    ("F3", NamedKey::F3),
    ("F4", NamedKey::F4),
    ("F5", NamedKey::F5),
    ("F6", NamedKey::F6),
    ("F7", NamedKey::F7),
    ("F8", NamedKey::F8),
    ("F9", NamedKey::F9),
    ("F10", NamedKey::F10),
    ("F11", NamedKey::F11),
    ("F12", NamedKey::F12),
    ("Unidentified", NamedKey::Other),
];

/// The key that the browser calls so, and what it types with the others that are held and without them.
fn key_of(name: String, base: String) -> (NamedKey, Str, Str) {
    let named = KEYS.iter().find(|(other, _)| *other == name);
    let named = match named {
        Some((_, key)) => *key,
        None if name.chars().count() == 1 => NamedKey::Character,
        None => NamedKey::Other,
    };
    match named {
        NamedKey::Character | NamedKey::Space => (named, Str::new(&name), Str::new(&base)),
        _ => (named, Str::new(""), Str::new("")),
    }
}

/// A key went down. Those that only change others aren't given here.
#[unsafe(no_mangle)]
extern "C" fn mos_page_key(
    name: *mut u8,
    length: usize,
    base: *mut u8,
    base_length: usize,
    held: u32,
    repeated: bool,
    command: bool,
) -> bool {
    let (named, text, base) = key_of(taken_text(name, length), taken_text(base, base_length));
    input(Input::Key {
        time: page!(now()),
        key: Key {
            named,
            text,
            base,
            modifiers: modifiers(held),
            repeated,
            command,
        },
    })
}

/// A key was let go, with the names that it had when it went down.
#[unsafe(no_mangle)]
extern "C" fn mos_page_key_up(name: *mut u8, length: usize, base: *mut u8, base_length: usize) {
    let (named, text, base) = key_of(taken_text(name, length), taken_text(base, base_length));
    input(Input::KeyUp {
        time: page!(now()),
        key: Key {
            named,
            text,
            base,
            ..Key::default()
        },
    });
}

/// Text that was typed, by a key that nothing used or an input method.
#[unsafe(no_mangle)]
extern "C" fn mos_page_text(text: *mut u8, length: usize) -> bool {
    input(Input::Text(Str::new(&taken_text(text, length))))
}

/// Text that an input method is composing. The caret is in characters.
#[unsafe(no_mangle)]
extern "C" fn mos_page_compose(text: *mut u8, length: usize, from: u32, to: u32) -> bool {
    input(Input::Compose {
        text: Str::new(&taken_text(text, length)),
        over: None,
        selection: Some((from, to)),
    })
}

/// The keyboard selects a part of the field, in characters.
#[unsafe(no_mangle)]
extern "C" fn mos_page_select(from: u32, to: u32) -> bool {
    input(Input::Select(from, to))
}

#[unsafe(no_mangle)]
extern "C" fn mos_page_focus(on: bool) {
    input(Input::WindowFocus(on));
}

/// The page can be seen, or it is in the background. A phone may stop it right after this.
#[unsafe(no_mangle)]
extern "C" fn mos_page_shown(on: bool) {
    input(Input::WindowShown(on));
}

/// The browser doesn't keep the screen on, or not any longer: because it can't, or because it has said no.
#[unsafe(no_mangle)]
extern "C" fn mos_page_not_awake(is_refused: bool) {
    PAGE.is_awake.set(false);
    event(|| {
        services::not_awake(if is_refused {
            NotAwake::Refused
        } else {
            NotAwake::Unsupported
        });
        true
    });
}

/// Why there is no place: a number of `problem_of` in `std/core/location.mos`.
fn no_location(why: u32) -> Option<NoLocation> {
    Some(match why {
        0 => return None,
        1 => NoLocation::Refused,
        2 => NoLocation::Unsupported,
        _ => NoLocation::Unavailable,
    })
}

/// The person has said whether the page may know where the device is. 0 is a yes.
#[unsafe(no_mangle)]
extern "C" fn mos_page_may_locate(why: u32) {
    event(|| {
        if let Some(find) = FINDER.get() {
            find(Some(Located::Allowed(no_location(why).map_or(Ok(()), Err))));
        }
        true
    });
}

/// The device is here, or `why` says that nobody knows.
#[unsafe(no_mangle)]
extern "C" fn mos_page_located(why: u32, latitude: f64, longitude: f64, accuracy: f64, at: f64) {
    event(|| {
        let found = match no_location(why) {
            Some(why) => Some(Err(why)),
            None => Place::checked(latitude, longitude, accuracy, at).map(Ok),
        };
        if let (Some(find), Some(found)) = (FINDER.get(), found) {
            find(Some(Located::At(found)));
        }
        true
    });
}

/// The page fills the screen, or it doesn't any more.
#[unsafe(no_mangle)]
extern "C" fn mos_page_full(on: bool) {
    input(Input::WindowFull(on));
}

/// Whether something in the program waits with `window.closing()`. It isn't told: the browser asks the person.
#[unsafe(no_mangle)]
extern "C" fn mos_page_stays() -> bool {
    crate::runtime::with(|rt| rt.ops.is_kept_open())
}

/// Text of the clipboard: null if the page may not read it.
#[unsafe(no_mangle)]
extern "C" fn mos_page_clipboard(request: u32, text: *mut u8, length: usize) {
    let text = (!text.is_null()).then(|| taken_text(text, length));
    event(|| {
        match answered(request) {
            Some(Waiting::Text(ticket)) => finish(ticket, Answer::Text(text)),
            Some(Waiting::Paste) => {
                if let Some(text) = text {
                    turns::input(0, Input::Paste(Str::new(&text)));
                }
            }
            _ => {}
        }
        page!(ask_frame());
        true
    });
}

/// What became of a text that was to be read aloud.
#[unsafe(no_mangle)]
extern "C" fn mos_page_spoken(request: u32, how: u32) {
    event(|| {
        if let Some(Waiting::Spoken(ticket)) = answered(request) {
            let how = Spoken::from_u8(how as u8).unwrap_or(Spoken::Failed);
            finish(ticket, Answer::Spoken(how));
        }
        true
    });
}

/// The picture on the clipboard: null if there is none, or if the page may not read it.
#[unsafe(no_mangle)]
extern "C" fn mos_page_clipboard_picture(request: u32, data: *mut u8, length: usize) {
    let data = (!data.is_null()).then(|| taken(data, length));
    event(|| {
        match (answered(request), data) {
            (Some(Waiting::Picture(ticket)), data) => finish(ticket, Answer::Picture(data)),
            (Some(Waiting::Paste), Some(data)) => {
                let picture = mosaic_scene::DropItem::Picture(data.into());
                turns::input(0, Input::PasteItems(vec![picture]));
            }
            _ => {}
        }
        page!(ask_frame());
        true
    });
}

/// Something was shared (0), copied (1), or not (2).
#[unsafe(no_mangle)]
extern "C" fn mos_page_shared(request: u32, how: u32) {
    event(|| {
        if let Some(Waiting::Shared(ticket)) = answered(request) {
            let how = match how {
                0 => Sharing::Shared,
                1 => Sharing::Copied,
                _ => Sharing::Cancelled,
            };
            finish(ticket, Answer::Shared(how));
        }
        true
    });
}

/// A message was shown, or not; or a text of the storage has changed.
#[unsafe(no_mangle)]
extern "C" fn mos_page_done(request: u32, yes: bool) {
    event(|| {
        match answered(request) {
            Some(Waiting::Done(ticket)) => finish(ticket, Answer::Done(yes)),
            Some(Waiting::Changed(ticket)) => finish(ticket, Answer::Changed),
            Some(Waiting::Planned(ticket)) => {
                let who = if yes {
                    Scheduled::WhileRunning
                } else {
                    Scheduled::Refused
                };
                finish(ticket, Answer::Scheduled(who));
            }
            _ => {}
        }
        true
    });
}

/// What has become of a message: it is shown, refused, clicked or gone.
#[unsafe(no_mangle)]
extern "C" fn mos_page_told(request: u32, what: u32) {
    event(|| {
        if let Some(messenger) = MESSENGER.get() {
            let what = match what {
                0 => Heard::Shown,
                1 => Heard::Refused,
                2 => Heard::Clicked,
                _ => Heard::Closed,
            };
            (messenger.heard)(request, what);
        }
        true
    });
}

/// One of the files for the call that comes next.
#[unsafe(no_mangle)]
extern "C" fn mos_page_file(name: *mut u8, name_length: usize, data: *mut u8, length: usize) {
    let (name, data) = (taken_text(name, name_length), taken(data, length));
    let file = crate::services::files::page::give(name, data);
    PAGE.files.borrow_mut().push(file);
}

#[unsafe(no_mangle)]
extern "C" fn mos_page_chosen(request: u32) {
    let files = PAGE.files.take();
    event(|| {
        if let Some(Waiting::Files(ticket)) = answered(request) {
            finish(ticket, Answer::Files(files));
        }
        true
    });
}

/// Something is dragged over the canvas, or no longer.
#[unsafe(no_mangle)]
extern "C" fn mos_page_drag(is_over: bool, x: f32, y: f32) {
    input(Input::DragOver(is_over.then_some(Point::new(x, y))));
}

/// The files before this, or a text, were dropped.
#[unsafe(no_mangle)]
extern "C" fn mos_page_drop(x: f32, y: f32, text: *mut u8, length: usize) {
    let text = (!text.is_null()).then(|| taken_text(text, length));
    let files = PAGE.files.take();
    event(|| {
        arrive(Arrival::Drop(0, Point::new(x, y), files, text));
        turns::arrivals();
        page!(ask_frame());
        true
    });
}

/// A server has answered. The words are its address, and names and values of headers, with a 0 behind each.
///
/// The status is 0 for an answer that leads elsewhere and wasn't followed, as the program asked for it.
#[unsafe(no_mangle)]
extern "C" fn mos_page_reply(
    request: u32,
    status: i32,
    words: *mut u8,
    words_length: usize,
    body: *mut u8,
    length: usize,
) {
    let words = taken_text(words, words_length);
    let (url, headers) = words.split_once('\0').unwrap_or_default();
    let words: Vec<&str> = headers.split('\0').collect();
    let pairs = words.as_chunks::<2>().0.iter();
    let reply = Reply {
        status,
        headers: pairs.map(|pair| (pair[0].into(), pair[1].into())).collect(),
        body: taken(body, length),
        url: url.into(),
    };
    event(|| {
        if let Some(Waiting::Http(ticket)) = answered(request) {
            finish(ticket, Answer::Http(Ok(Answered::from(reply))));
        }
        true
    });
}

/// There was no answer: 0 no connection, 1 too slow, 2 something else.
#[unsafe(no_mangle)]
extern "C" fn mos_page_no_reply(request: u32, kind: u32, text: *mut u8, length: usize) {
    let text = taken_text(text, length);
    event(|| {
        let problem = match kind {
            0 => HttpProblem::Offline,
            1 => HttpProblem::Timeout,
            _ => HttpProblem::Failed(text),
        };
        match answered(request) {
            Some(Waiting::Http(ticket)) => finish(ticket, Answer::Http(Err(problem))),
            Some(Waiting::HttpPart(ticket)) => finish(ticket, Answer::HttpPart(Err(problem))),
            _ => {}
        }
        true
    });
}

/// Some of an answer that comes in parts, or nothing at its end.
#[unsafe(no_mangle)]
extern "C" fn mos_page_part(request: u32, bytes: *mut u8, length: usize) {
    let bytes = taken(bytes, length);
    event(|| {
        if let Some(Waiting::HttpPart(ticket)) = answered(request) {
            finish(ticket, Answer::HttpPart(Ok(bytes)));
        }
        true
    });
}

/// The bytes of a picture: null if there is none.
#[unsafe(no_mangle)]
extern "C" fn mos_page_picture(number: u32, bytes: *mut u8, length: usize) {
    let bytes = (!bytes.is_null()).then(|| taken(bytes, length));
    event(|| {
        crate::images::loaded(number, bytes);
        turns::arrivals();
        page!(ask_frame());
        true
    });
}

pub(crate) fn notify(_: &str, _: &str, _: &str) -> bool {
    false
}

// What C needs of its library, which isn't there: `memcpy` and the functions for numbers come with Rust.

/// Bytes before a block that say how large it is.
const HEAD: usize = 16;

fn layout(size: usize) -> std::alloc::Layout {
    std::alloc::Layout::from_size_align(size + HEAD, HEAD).unwrap_or_else(|_| out_of_memory())
}

fn out_of_memory() -> ! {
    crate::stop::stop("memory.none", "there is no memory left")
}

/// `malloc` of C.
#[unsafe(no_mangle)]
extern "C" fn malloc(size: usize) -> *mut u8 {
    // SAFETY: the size isn't 0, and the block has room for its head.
    unsafe { with_head(std::alloc::alloc(layout(size)), size) }
}

/// `calloc` of C.
#[unsafe(no_mangle)]
extern "C" fn calloc(count: usize, size: usize) -> *mut u8 {
    let Some(size) = count.checked_mul(size) else {
        return std::ptr::null_mut();
    };
    // SAFETY: as above.
    unsafe { with_head(std::alloc::alloc_zeroed(layout(size)), size) }
}

/// Writes the size in front of a new block, and gives the place behind it.
///
/// # Safety
/// The block is null, or has room for its head.
unsafe fn with_head(block: *mut u8, size: usize) -> *mut u8 {
    if block.is_null() {
        return block;
    }
    // SAFETY: the caller promises it.
    unsafe {
        block.cast::<usize>().write(size);
        block.add(HEAD)
    }
}

/// `free` of C.
///
/// # Safety
/// `at` is null or comes from `malloc` or `realloc`.
#[unsafe(no_mangle)]
unsafe extern "C" fn free(at: *mut u8) {
    if !at.is_null() {
        // SAFETY: the head is before it.
        unsafe {
            let block = at.sub(HEAD);
            std::alloc::dealloc(block, layout(block.cast::<usize>().read()));
        }
    }
}

/// `realloc` of C.
///
/// # Safety
/// As for `free`.
#[unsafe(no_mangle)]
unsafe extern "C" fn realloc(at: *mut u8, size: usize) -> *mut u8 {
    if at.is_null() {
        return malloc(size);
    }
    // SAFETY: the head is before it.
    unsafe {
        let block = at.sub(HEAD);
        let before = layout(block.cast::<usize>().read());
        let block = std::alloc::realloc(block, before, layout(size).size());
        if block.is_null() {
            return block;
        }
        block.cast::<usize>().write(size);
        block.add(HEAD)
    }
}

/// `memchr` of C.
///
/// # Safety
/// There are as many bytes.
#[unsafe(no_mangle)]
unsafe extern "C" fn memchr(at: *const u8, byte: i32, length: usize) -> *const u8 {
    // SAFETY: the caller promises it.
    let bytes = unsafe { std::slice::from_raw_parts(at, length) };
    let place = bytes.iter().position(|other| *other == byte as u8);
    place.map_or(std::ptr::null(), |place| &raw const bytes[place])
}

/// `abort` of C.
#[unsafe(no_mangle)]
extern "C" fn abort() -> ! {
    std::process::abort()
}
