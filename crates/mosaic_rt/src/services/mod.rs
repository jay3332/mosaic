//! The platform for programs: what the services of the standard library ask for.
//!
//! What needs a window or a terminal is a [`Wish`], which the front carries out after the turn. What takes time runs on another thread. The
//! rest is done at once.

pub(crate) mod camera;
pub(crate) mod clock;
pub(crate) mod disk;
#[cfg(test)]
mod disk_tests;
mod door;
pub(crate) mod files;
pub(crate) mod folder;
pub(crate) mod gamepad;
pub(crate) mod http;
pub(crate) mod later;
pub(crate) mod location;
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub(crate) mod messages;
pub(crate) mod microphone;
pub(crate) mod pictures;
pub(crate) mod secrets;
pub(crate) mod socket;
mod speech;
pub(crate) mod storage;
pub(crate) mod tape;
pub(crate) mod tell;
#[cfg_attr(target_family = "wasm", allow(dead_code))] // Pages tell of changes themselves.
pub(crate) mod watch;

#[cfg(target_os = "android")]
pub(crate) mod android;
#[cfg(target_vendor = "apple")]
pub(crate) mod apple;
#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
pub(crate) mod dl;
#[cfg(target_os = "android")]
mod keystore;

use mosaic_abi::{Address, Tap};

use self::later::Planned;
use self::messages::{Message, Tells};
use crate::abi::{List, Op, TextRef};
use crate::convert::strings;
use crate::core::{borrow, give_list, give_new, keep};
use crate::nodes::{Cx, Number};
#[cfg(any(
    feature = "desktop",
    feature = "terminal",
    feature = "command-line",
    feature = "test-host",
    target_family = "wasm"
))]
use crate::ops::finish;
use crate::ops::{Answer, NotAwake, Ticket};
#[cfg(any(feature = "terminal", feature = "command-line", feature = "test-host"))]
use crate::ops::{Scheduled, Sharing};
use crate::runtime::{Focus, Window, with};

/// Something that only the front can do.
#[derive(Debug)]
// A terminal has no use for all of it.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub(crate) enum Wish {
    /// The title of the window at this place.
    Title(usize, String),
    /// The window with this number in the app opens, or comes to the front. Without a number, the one that was used last comes to the front, unless
    /// the program is there.
    Window(Option<u16>),
    /// The window at this place closes.
    Close(usize),
    OpenUrl(String),
    /// Only where another program or a test hears of it. Windows and pages do it at once: `front::tap`.
    Tap(Tap),
    /// The window at this place fills the screen, or doesn't any more.
    FullScreen {
        ticket: Ticket,
        window: usize,
        on: bool,
    },
    Copy {
        ticket: Ticket,
        text: String,
    },
    Paste(Ticket),
    /// A PNG file.
    CopyPicture {
        ticket: Ticket,
        data: Vec<u8>,
    },
    PastePicture(Ticket),
    /// The user chooses files with one of these endings.
    Choose {
        ticket: Ticket,
        types: Vec<String>,
        many: bool,
    },
    /// The user chooses a folder, or says where a file with this name is to be.
    Pick {
        ticket: Ticket,
        name: String,
        is_folder: bool,
    },
    SaveAs {
        ticket: Ticket,
        name: String,
        data: Vec<u8>,
    },
    /// The user says whether messages may be shown.
    AskToNotify(Ticket),
    Notify {
        ticket: Ticket,
        title: String,
        text: String,
    },
    /// Shows a message that somebody can click or answer. Never for a terminal.
    Message(Box<Message>),
    /// Shows a message at a time. Never for a terminal, where `later` does it.
    Plan(Ticket, Planned),
    /// Takes back what was planned with this name, or shown.
    Withdraw(String),
    Share {
        ticket: Ticket,
        text: String,
        title: String,
        url: String,
    },
}

pub(crate) fn wish(wish: Wish) {
    with(|rt| rt.wishes.push(wish));
}

fn wish_for(op: *mut Op, make: impl FnOnce(Ticket) -> Wish) {
    with(|rt| {
        let ticket = rt.ops.add(op);
        rt.wishes.push(make(ticket));
    });
}

/// What the front has to do, once.
pub(crate) fn wishes() -> Vec<Wish> {
    with(|rt| std::mem::take(&mut rt.wishes))
}

/// What sharing means where the system has nothing for it: the text goes into the clipboard.
#[cfg(any(feature = "desktop", feature = "terminal", test))]
pub(crate) fn shared_text(text: &str, url: &str) -> String {
    match (text.is_empty(), url.is_empty()) {
        (false, false) => format!("{text}\n{url}"),
        (true, _) => url.to_owned(),
        (_, true) => text.to_owned(),
    }
}

/// Answers wishes of operations that this front can't fulfill.
#[cfg(any(feature = "terminal", feature = "command-line", feature = "test-host"))]
pub(crate) fn refuse(wish: &Wish) {
    match wish {
        Wish::Paste(ticket) => finish(*ticket, Answer::Text(None)),
        Wish::PastePicture(ticket) => finish(*ticket, Answer::Picture(None)),
        Wish::Choose { ticket, .. } | Wish::Pick { ticket, .. } => {
            finish(*ticket, Answer::Files(Vec::new()));
        }
        Wish::Copy { ticket, .. }
        | Wish::CopyPicture { ticket, .. }
        | Wish::SaveAs { ticket, .. }
        | Wish::AskToNotify(ticket)
        | Wish::FullScreen { ticket, .. }
        | Wish::Notify { ticket, .. } => {
            finish(*ticket, Answer::Done(false));
        }
        Wish::Plan(ticket, _) => finish(*ticket, Answer::Scheduled(Scheduled::Refused)),
        Wish::Message(message) => {
            if let Some((ticket, answer)) = message.answer(false, messages::REFUSED) {
                finish(ticket, answer);
            }
        }
        Wish::Share { ticket, .. } => finish(*ticket, Answer::Shared(Sharing::Cancelled)),
        Wish::Title(..)
        | Wish::Window(_)
        | Wish::Close(_)
        | Wish::OpenUrl(_)
        | Wish::Tap(_)
        | Wish::Withdraw(_) => {}
    }
}

// The functions of mosaic.h. Those that borrow strings are only called with strings of the program.

/// A line for developers.
///
/// # Safety
/// `line` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_print(line: TextRef) {
    // SAFETY: the caller promises it.
    crate::front::print(&crate::stop::told(unsafe { borrow(line) }));
}

/// `cli.given`
#[unsafe(no_mangle)]
pub extern "C" fn mos_cli_given() -> *mut List<TextRef> {
    #[cfg(feature = "command-line")]
    if crate::front::is_line() {
        let words = crate::front::words();
        return give_list(words.iter().map(|word| give_new(word)));
    }
    give_list(std::iter::empty())
}

/// `cli.fact`
#[unsafe(no_mangle)]
pub extern "C" fn mos_cli_fact(about: u8) -> bool {
    #[cfg(feature = "command-line")]
    if crate::front::is_line() {
        // The last one is about the terminal, and not about the streams.
        return match about {
            4 => crate::front::can_show(),
            _ => crate::streams::fact(about.into()),
        };
    }
    let _ = about;
    false
}

/// `cli.put`
///
/// # Safety
/// `text` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_cli_put(text: TextRef, is_complaint: bool) {
    // SAFETY: the caller promises it.
    let text = unsafe { borrow(text) };
    #[cfg(feature = "command-line")]
    if crate::front::is_line() {
        return crate::front::put(text, is_complaint);
    }
    let _ = is_complaint;
    crate::front::print(text.strip_suffix('\n').unwrap_or(text));
}

/// `cli.chunk`
#[unsafe(no_mangle)]
pub extern "C" fn mos_cli_chunk(op: *mut Op) {
    #[cfg(feature = "command-line")]
    if crate::front::is_line() {
        return crate::front::chunk(op);
    }
    crate::ops::answer_later(op, crate::ops::Answer::Text(None));
}

/// `cli.screen`
#[unsafe(no_mangle)]
pub extern "C" fn mos_cli_screen(op: *mut Op) {
    #[cfg(feature = "command-line")]
    if crate::front::is_line() {
        return crate::front::screen(op);
    }
    crate::ops::answer_later(op, crate::ops::Answer::Done(false));
}

/// `cli.leave`
#[unsafe(no_mangle)]
pub extern "C" fn mos_cli_leave() {
    #[cfg(feature = "command-line")]
    crate::front::leave_prompt();
}

/// `cli.finish`
#[unsafe(no_mangle)]
pub extern "C" fn mos_cli_finish(code: i32) {
    #[cfg(feature = "command-line")]
    crate::front::finish(code as u8);
    #[cfg(not(feature = "command-line"))]
    let _ = code;
}

/// `clipboard.read_text`
#[unsafe(no_mangle)]
pub extern "C" fn mos_clipboard_read_text(op: *mut Op) {
    wish_for(op, Wish::Paste);
}

/// `clipboard.write_text`
///
/// # Safety
/// `text` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_clipboard_write_text(op: *mut Op, text: TextRef) {
    // SAFETY: the caller promises it.
    let text = unsafe { borrow(text) }.to_owned();
    wish_for(op, |ticket| Wish::Copy { ticket, text });
}

/// `clipboard.read_picture`
#[unsafe(no_mangle)]
pub extern "C" fn mos_clipboard_read_picture(op: *mut Op) {
    #[cfg(feature = "desktop")]
    crate::front::desktop::may_paste();
    wish_for(op, Wish::PastePicture);
}

/// `clipboard.write_picture`
///
/// # Safety
/// `data` is a list of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_clipboard_write_picture(op: *mut Op, data: *const List<u8>) {
    // SAFETY: the caller promises it.
    let data = unsafe { List::items(data) };
    // Other programs would only find out that it is no PNG when they paste it.
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return crate::ops::answer_later(op, Answer::Done(false));
    }
    #[cfg(feature = "desktop")]
    crate::front::desktop::may_paste();
    let data = data.to_vec();
    wish_for(op, |ticket| Wish::CopyPicture { ticket, data });
}

/// A view with a handler for `paste` is there: files and pictures are pasted from now on, too.
#[unsafe(no_mangle)]
pub extern "C" fn mos_takes_paste() {
    #[cfg(feature = "desktop")]
    crate::front::desktop::may_paste();
}

/// The place of the window that a node is in, or of the first one that is open.
fn window_of(inside: Number) -> usize {
    with(|rt| match rt.nodes.get(inside) {
        Some(entry) => usize::from(entry.window),
        None => rt.windows.iter().position(Window::is_open).unwrap_or(0),
    })
}

/// The title of a window, as components say it with `page(title: …)`.
///
/// # Safety
/// `title` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_window_set_title(inside: Number, title: TextRef) {
    // SAFETY: the caller promises it.
    wish(Wish::Title(
        window_of(inside),
        unsafe { borrow(title) }.to_owned(),
    ));
}

/// `window.announce`
///
/// # Safety
/// `text` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_window_announce(inside: Number, text: TextRef, urgent: bool) -> bool {
    let window = window_of(inside);
    // SAFETY: the caller promises it.
    let text = unsafe { borrow(text) };
    with(|rt| {
        let scene = rt.windows.get_mut(window).and_then(Window::scene);
        if let Some(scene) = scene {
            scene.say(text.into(), urgent);
        }
    });
    // A page has only a picture of this program, and a terminal only its letters.
    !crate::front::has_cells() && !cfg!(target_family = "wasm")
}

/// `window.open`, which shows the window inside of the first one where this is false.
#[unsafe(no_mangle)]
pub extern "C" fn mos_window_of_app(number: i32) -> bool {
    let has_windows = with(|rt| rt.has_windows);
    if has_windows {
        wish(Wish::Window(u16::try_from(number).ok()));
    }
    has_windows
}

/// `window.close`
#[unsafe(no_mangle)]
pub extern "C" fn mos_window_close(inside: Number) {
    wish(Wish::Close(window_of(inside)));
}

/// Goes on in a turn after this one.
#[unsafe(no_mangle)]
pub extern "C" fn mos_next_turn(op: *mut Op) {
    let ticket = with(|rt| rt.ops.add(op));
    crate::ops::arrive(crate::ops::Arrival::Answer(
        ticket,
        crate::ops::Answer::Changed,
    ));
}

/// `window.closing`
#[unsafe(no_mangle)]
pub extern "C" fn mos_window_closing(op: *mut Op, inside: Number) {
    let window = window_of(inside);
    with(|rt| rt.ops.add_closing(op, window));
}

/// `window.set_full_screen`
#[unsafe(no_mangle)]
pub extern "C" fn mos_window_set_full_screen(op: *mut Op, on: bool, inside: Number) {
    let window = window_of(inside);
    wish_for(op, |ticket| Wish::FullScreen { ticket, window, on });
}

/// `window.keep_awake`
#[unsafe(no_mangle)]
pub extern "C" fn mos_window_keep_awake(op: *mut Op, inside: Number) {
    if !crate::front::has_own_window() {
        return crate::ops::answer_later(op, Answer::NotAwake(NotAwake::Unsupported));
    }
    #[cfg(feature = "desktop")]
    crate::front::desktop::may_keep_awake();
    let window = window_of(inside);
    with(|rt| rt.ops.add_awake(op, window));
}

/// `window.menu_choice`
///
/// # Safety
/// `menus` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_window_menu_choice(op: *mut Op, menus: TextRef, inside: Number) {
    #[cfg(all(feature = "desktop", any(target_os = "macos", target_os = "ios")))]
    if crate::front::has_own_window() {
        crate::front::desktop::may_have_menus();
        // SAFETY: the caller promises it.
        let text = unsafe { borrow(menus) }.to_owned();
        let menus = crate::ops::Menus { text, view: inside };
        let window = window_of(inside);
        return with(|rt| rt.ops.add_menus(op, window, menus));
    }
    let _ = (menus, inside);
    crate::ops::answer_later(op, Answer::Text(None));
}

/// Whether the screen has to stay on now: something waits with `window.keep_awake()` in a window that can be seen.
#[cfg(any(feature = "desktop", target_family = "wasm"))]
pub(crate) fn wants_awake() -> bool {
    with(|rt| {
        let can_be_seen = |window: usize| {
            let window = rt.windows.get(window);
            window.is_some_and(|window| window.is_open() && window.around.visible)
        };
        rt.ops.awake().any(can_be_seen)
    })
}

/// The screen doesn't stay on, or not any longer.
#[cfg(any(feature = "desktop", target_family = "wasm"))]
pub(crate) fn not_awake(why: NotAwake) {
    for ticket in with(|rt| rt.ops.take_awake()) {
        finish(ticket, Answer::NotAwake(why));
    }
}

/// `window.open_url`
///
/// # Safety
/// `url` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_window_open_url(url: TextRef) {
    // SAFETY: the caller promises it.
    let url = unsafe { borrow(url) };
    if Address::is_outside(url) {
        wish(Wish::OpenUrl(url.to_owned()));
    }
}

/// `haptics.tap`
#[unsafe(no_mangle)]
pub extern "C" fn mos_haptics_tap(tap: u8) {
    if let Some(tap) = Tap::from_u8(tap) {
        crate::front::tap(tap);
    }
}

/// `focus.to`: when the turn is over. The last one counts.
///
/// # Safety
/// `id` is a string of the program. `instance` is only compared.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_focus_to(inside: Number, instance: Cx, id: TextRef) {
    // SAFETY: the caller promises it.
    let id = unsafe { keep(id) };
    with(|rt| rt.focus = Some(Focus::To(vec![(inside, instance)], id)));
}

/// What is asked if the call of [`mos_focus_to`] before this one finds nothing: the component around it.
#[unsafe(no_mangle)]
pub extern "C" fn mos_focus_or(inside: Number, instance: Cx) {
    with(|rt| {
        if let Some(Focus::To(places, _)) = &mut rt.focus {
            places.push((inside, instance));
        }
    });
}

/// `focus.back`
#[unsafe(no_mangle)]
pub extern "C" fn mos_focus_back(inside: Number) {
    with(|rt| rt.focus = Some(Focus::Back(inside)));
}

/// `focus.clear`
#[unsafe(no_mangle)]
pub extern "C" fn mos_focus_clear() {
    with(|rt| rt.focus = Some(Focus::Clear));
}

/// `system.platform`
#[unsafe(no_mangle)]
pub extern "C" fn mos_system_platform() -> TextRef {
    give_new(if crate::front::is_terminal() {
        "terminal"
    } else if cfg!(target_family = "wasm") {
        "web"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "ios") {
        "ios"
    } else if cfg!(target_os = "android") {
        "android"
    } else if cfg!(windows) {
        "windows"
    } else {
        "linux"
    })
}

/// `page_is_on_apple`. A page that is painted by this doesn't ask its browser yet.
#[unsafe(no_mangle)]
pub extern "C" fn mos_page_is_on_apple() -> bool {
    false
}

/// `system.language`
#[unsafe(no_mangle)]
pub extern "C" fn mos_system_language() -> TextRef {
    with(|rt| give_new(&rt.language))
}

/// `files.choose`
///
/// # Safety
/// `types` is a list of strings of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_choose(op: *mut Op, types: *const List<TextRef>, many: bool) {
    // SAFETY: the caller promises it.
    let types = unsafe { strings(types) };
    wish_for(op, |ticket| Wish::Choose {
        ticket,
        types,
        many,
    });
}

/// `files.choose_folder` and `files.choose_place`
///
/// # Safety
/// `name` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_pick(op: *mut Op, name: TextRef, is_folder: bool) {
    // SAFETY: the caller promises it.
    let name = unsafe { borrow(name) }.to_owned();
    wish_for(op, |ticket| Wish::Pick {
        ticket,
        name,
        is_folder,
    });
}

/// `files.save_as`
///
/// # Safety
/// `name` is a string of the program, and `data` a list of its bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_files_save_as(op: *mut Op, name: TextRef, data: *const List<u8>) {
    // SAFETY: the caller promises it.
    let (name, data) = unsafe { (borrow(name).to_owned(), List::items(data).to_vec()) };
    wish_for(op, |ticket| Wish::SaveAs { ticket, name, data });
}

/// `notifications.request`
#[unsafe(no_mangle)]
pub extern "C" fn mos_notifications_request(op: *mut Op) {
    #[cfg(feature = "desktop")]
    crate::front::desktop::may_notify();
    wish_for(op, Wish::AskToNotify);
}

/// `notifications.show`
///
/// # Safety
/// Both are strings of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_notifications_show(op: *mut Op, title: TextRef, text: TextRef) {
    // SAFETY: the caller promises it.
    let (title, text) = unsafe { (borrow(title).to_owned(), borrow(text).to_owned()) };
    #[cfg(feature = "desktop")]
    crate::front::desktop::may_notify();
    wish_for(op, |ticket| Wish::Notify {
        ticket,
        title,
        text,
    });
}

/// `notifications.schedule`
///
/// # Safety
/// All are strings of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_notifications_schedule(
    op: *mut Op,
    title: TextRef,
    text: TextRef,
    at: f64,
    id: TextRef,
) {
    // SAFETY: the caller promises it.
    let [title, text, id] = unsafe { [title, text, id].map(|s| borrow(s).to_owned()) };
    let planned = Planned {
        id,
        at,
        title,
        text,
        to: String::new(),
    };
    plan(op, planned);
}

fn plan(op: *mut Op, planned: Planned) {
    #[cfg(feature = "terminal")]
    if crate::front::has_cells() {
        return later::plan(with(|rt| rt.ops.add(op)), planned);
    }
    #[cfg(feature = "desktop")]
    crate::front::desktop::may_plan();
    wish_for(op, |ticket| Wish::Plan(ticket, planned));
}

/// The program has messages that lead to a place in it: before anything else of it, because the system may have started it for one.
#[unsafe(no_mangle)]
pub extern "C" fn mos_notifications_listen() {
    #[cfg(feature = "desktop")]
    crate::front::desktop::may_tell();
    #[cfg(target_family = "wasm")]
    crate::front::web::may_tell();
}

/// `notifications.show` with a place
///
/// # Safety
/// All are strings of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_notifications_show_place(
    op: *mut Op,
    title: TextRef,
    text: TextRef,
    to: TextRef,
) {
    #[cfg(feature = "terminal")]
    if crate::front::has_cells() {
        // SAFETY: the caller promises it.
        return unsafe { mos_notifications_show(op, title, text) };
    }
    mos_notifications_listen();
    // SAFETY: the caller promises it.
    let [title, text, to] = unsafe { [title, text, to].map(|s| borrow(s).to_owned()) };
    wish_for(op, |ticket| {
        Wish::Message(Box::new(Message {
            tells: Tells::Shown(ticket),
            id: String::new(),
            title,
            text,
            buttons: Vec::new(),
            to,
        }))
    });
}

/// `notifications.schedule` with a place
///
/// # Safety
/// All are strings of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_notifications_schedule_place(
    op: *mut Op,
    title: TextRef,
    text: TextRef,
    at: f64,
    id: TextRef,
    to: TextRef,
) {
    mos_notifications_listen();
    // SAFETY: the caller promises it.
    let [title, text, id, to] = unsafe { [title, text, id, to].map(|s| borrow(s).to_owned()) };
    let planned = Planned {
        id,
        at,
        title,
        text,
        to,
    };
    plan(op, planned);
}

/// `notifications.ask`
///
/// # Safety
/// All are strings of the program, and `buttons` is a list of them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_notifications_question(
    op: *mut Op,
    title: TextRef,
    text: TextRef,
    buttons: *const List<TextRef>,
    to: TextRef,
    id: TextRef,
) {
    // SAFETY: the caller promises it.
    let buttons = unsafe { strings(buttons) };
    // SAFETY: the same.
    let [title, text, to, id] = unsafe { [title, text, to, id].map(|s| borrow(s).to_owned()) };
    // Perhaps nobody ever answers.
    let ticket = with(|rt| rt.ops.add_listening(op));
    #[cfg(feature = "terminal")]
    if crate::front::has_cells() {
        return later::ask(ticket, id, title, text);
    }
    mos_notifications_listen();
    wish(Wish::Message(Box::new(Message {
        tells: Tells::Chosen(ticket),
        id,
        title,
        text,
        buttons,
        to,
    })));
}

/// `notifications.withdraw`
///
/// # Safety
/// It is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_notifications_withdraw(id: TextRef) {
    // SAFETY: the caller promises it.
    let id = unsafe { borrow(id) };
    #[cfg(feature = "terminal")]
    if crate::front::has_cells() {
        return later::withdraw(id);
    }
    #[cfg(feature = "desktop")]
    crate::front::desktop::may_plan();
    wish(Wish::Withdraw(id.to_owned()));
}

/// `share.send`
///
/// # Safety
/// All are strings of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_share_send(op: *mut Op, text: TextRef, title: TextRef, url: TextRef) {
    // SAFETY: the caller promises it.
    let [text, title, url] = unsafe { [text, title, url].map(|s| borrow(s).to_owned()) };
    #[cfg(feature = "desktop")]
    crate::front::desktop::may_share();
    wish_for(op, |ticket| Wish::Share {
        ticket,
        text,
        title,
        url,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_that_is_shared() {
        assert_eq!(shared_text("a", ""), "a");
        assert_eq!(shared_text("", "b"), "b");
        assert_eq!(shared_text("a", "b"), "a\nb");
    }
}
