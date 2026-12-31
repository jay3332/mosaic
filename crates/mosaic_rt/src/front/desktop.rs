//! Running in a window of the desktop, or as the program of a phone, with `mosaic_shell`.

#[cfg(feature = "embed")]
mod library;

use std::cell::RefCell;

use mosaic_paint::{IRect, Order, Renderer};
use mosaic_scene::{Ask, Frame, Input, Key, NamedKey, Point, Scene};
use mosaic_shell::{
    App, Content, Damage, Dialog, DialogKind, Event, Form, Metrics, Notice, NotificationEvent,
    Offer, Options, PixelFormat, Pointer, PointerPhase, PxRect, RequestId, Shell, Shift, Target,
    WindowId, WindowOptions,
};

use super::keys;
use super::swipe::{Swipe, Way};
use super::title::Title;
use crate::abi::{self, c_text};
use crate::ops::{self, Answer, Arrival, NotAwake, Scheduled, Sharing, Ticket, arrive, finish};
use crate::runtime::{Hook, at_work, with};
use crate::services::later::{Planned, Plans};
use crate::services::messages::{Heard, Message, Open, Tells};
use crate::services::{self, Wish, files};
use crate::turns::{self, Appearance, Turns};

/// What reads and writes more than text on the clipboard.
struct Paster {
    forms: fn(&mut Shell) -> RequestId,
    read: fn(&mut Shell, Form) -> RequestId,
    offer: fn(&mut Shell, Vec<Offer>),
}

/// Only programs with pictures on the clipboard, or views with `paste`, have the code.
static PASTER: Hook<&'static Paster> = Hook::new();

/// The program has one of those.
pub(crate) fn may_paste() {
    PASTER.set(&Paster {
        forms: Shell::clipboard_forms,
        read: Shell::read_clipboard_as,
        offer: Shell::offer_clipboard,
    });
}

/// What the answer to a question to the system is for.
enum Waiting {
    /// `clipboard.read_text`
    Text(Ticket),
    /// `clipboard.read_picture`
    Picture(Ticket),
    /// A text field.
    Paste,
    /// Views that want files and pictures, too. First comes in which forms something is there, and then the best of them.
    PasteItems,
    Files(Ticket),
    /// Where a file is to be.
    Place(Ticket),
    Save(Ticket, Vec<u8>),
    /// Whether somebody will see it.
    Notification(Ticket),
    /// Who shows it at its time.
    Plan(Ticket, Planned),
}

/// A window of the program.
struct View {
    window: WindowId,
    /// Which one of the app it is.
    number: u16,
    /// The instance that it shows, when the program is a library.
    #[cfg(feature = "embed")]
    item: Option<*mut crate::embed::Item>,
    /// Its place in the list of the runtime, once its content is there.
    place: Option<usize>,
    /// The last frame is in the memory of the window, and not on a surface of the graphics processor.
    was_painted: bool,
    /// When the scene wants its next frame.
    next: Option<f64>,
    /// The text of the field that has the focus, as input methods were told.
    field: String,
    /// The finger that may go back.
    swipe: Swipe,
    #[cfg(feature = "accessibility")]
    name: Named,
}

type Keeper = fn(&mut Shell, bool);

/// Keeps the screen on. Only programs that can ask for it have the code.
static KEEPER: Hook<Keeper> = Hook::new();

/// The program has `window.keep_awake`.
pub(crate) fn may_keep_awake() {
    KEEPER.set(Shell::keep_awake);
}

/// Follows what the program wants to know about the place of the device, after something that the system says about it.
type Finder = fn(&mut Shell, Option<Notice>);

/// Only programs that can ask for it have the code.
static FINDER: Hook<Finder> = Hook::new();

/// The program has `location`.
pub(crate) fn may_locate() {
    FINDER.set(|cx, notice| {
        match notice {
            Some(Notice::LocationAllowed(answer)) => services::location::answered(answer),
            Some(Notice::Location(found)) => services::location::found(found),
            _ => {}
        }
        let cx = RefCell::new(cx);
        services::location::follow(
            |exact, reason| cx.borrow_mut().ask_location(exact, reason),
            |exact| cx.borrow_mut().locate(exact),
        );
    });
}

/// Shows the menus of the window with the keyboard in the bar of the system. Only programs that have some have the code.
#[cfg(any(target_os = "macos", target_os = "ios"))]
static MENUS: Hook<fn(&mut Program, &mut Shell)> = Hook::new();

/// The program has `window.menu_choice`.
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) fn may_have_menus() {
    MENUS.set(Program::show_menus);
}

/// Lets the user send something to someone, and answers the operation then. False if the system has nothing for it.
type Sharer = fn(Ticket, &str, &str, &str) -> bool;

/// Only programs that share something have the code.
static SHARER: Hook<Sharer> = Hook::new();

/// The program has `share.send`.
pub(crate) fn may_share() {
    SHARER.set(services::tell::share);
}

/// What shows messages that are only read.
struct Notifier {
    ask: fn(Ticket),
    show: fn(&mut Program, &mut Shell, Ticket, String, String),
}

/// Only programs that have messages have the code.
static NOTIFIER: Hook<&'static Notifier> = Hook::new();

/// The program has `notifications.request` or `notifications.show`.
pub(crate) fn may_notify() {
    NOTIFIER.set(&Notifier {
        ask: super::ask_to_notify,
        show: Program::notify,
    });
}

/// What shows messages at a time.
struct Planner {
    plan: fn(&mut Program, &mut Shell, Ticket, Planned),
    withdraw: fn(&mut Program, &mut Shell, &str),
    /// Shows those whose time has come, and says when to look again.
    look: fn(&mut Program, &mut Shell) -> Option<f64>,
}

/// Only programs that can plan messages have the code.
static PLANNER: Hook<&'static Planner> = Hook::new();

/// The program has `notifications.schedule`.
pub(crate) fn may_plan() {
    PLANNER.set(&Planner {
        plan: Program::plan,
        withdraw: Program::withdraw,
        look: Program::show_due,
    });
}

/// What shows messages that somebody can click or answer.
struct Messenger {
    /// Hears of clicks on those of earlier runs, too.
    start: fn(&mut Shell),
    show: fn(&mut Program, &mut Shell, Message),
    withdraw: fn(&mut Program, &mut Shell, &str),
    /// Takes those away for which nobody waits any more.
    look: fn(&mut Program, &mut Shell),
    /// False for a message that isn't one of these.
    heard: fn(&mut Program, RequestId, NotificationEvent) -> bool,
}

/// Only programs that have such messages have the code.
static MESSENGER: Hook<&'static Messenger> = Hook::new();

/// The program has `notifications.ask`, or messages that lead to a place in it.
pub(crate) fn may_tell() {
    MESSENGER.set(&Messenger {
        start: Shell::hear_places,
        show: Program::show_message,
        withdraw: Program::withdraw_message,
        look: Program::forget_messages,
        heard: Program::heard,
    });
}

/// The latest time of a message, in ms since 1970, that every system can count to: more than a thousand years from now.
const LATEST: f64 = 4e13;

/// Longest wait for a window that is to fill the screen, or to end that, in ms. macOS takes a second for it, and a window manager may just not
/// do it.
const FILLING: f64 = 3000.0;

/// A window that is to fill the screen, or not any more, and hasn't said yet that it does.
struct Filling {
    ticket: Ticket,
    window: WindowId,
    on: bool,
    /// When it is too late.
    until: f64,
}

/// The program with its windows.
struct Program {
    app: &'static abi::App,
    /// In the order in which they were opened.
    views: Vec<View>,
    /// The window that had the keyboard last.
    last_used: Option<WindowId>,
    /// The content is there.
    is_open: bool,
    /// Each window has an instance that others have made, and the program goes on when all are closed.
    #[cfg(feature = "embed")]
    is_library: bool,
    turns: Turns,
    renderer: Renderer,
    title: Title,
    #[cfg(feature = "gpu")]
    graphics: mosaic_shell::gpu::Graphics,
    /// What was asked for, each with the place of the window that wants it.
    waiting: Vec<(RequestId, usize, Waiting)>,
    filling: Vec<Filling>,
    /// The screen stays on.
    is_awake: bool,
    /// The menus in the bar of the system, and whether something is in front of what they belong to.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    menus: (String, bool),
    /// Messages for later that the system doesn't show by itself.
    plans: Plans<RequestId>,
    /// Those that somebody can click or answer.
    messages: Open<RequestId>,
    /// End after the first picture, to measure how long it takes.
    once: bool,
    /// Why there is no window.
    failed: std::rc::Rc<std::cell::RefCell<Option<String>>>,
}

fn appearance_of(cx: &Shell) -> Appearance {
    let now = cx.appearance();
    Appearance {
        dark: now.dark,
        reduced_motion: now.reduced_motion,
        right_to_left: turns::is_rtl(),
        can_hover: now.can_hover,
        text_size: mosaic_abi::text_step(now.text_scale),
        high_contrast: now.high_contrast,
    }
}

/// The options of a window of the app.
fn window_options(app: &'static abi::App, window: &'static abi::Window) -> WindowOptions {
    let title = if window.title.is_null() {
        // SAFETY: the program has a C string there.
        unsafe { c_text(app.title) }
    } else {
        // SAFETY: it is a constant of the program.
        unsafe { crate::core::borrow(window.title) }
    };
    let mut options = WindowOptions {
        title: title.to_owned(),
        ..WindowOptions::default()
    };
    let size = |width: f64, height: f64, usual: mosaic_shell::Size| {
        let or = |x: f64, usual: f32| if x > 0.0 { x as f32 } else { usual };
        mosaic_shell::Size::new(or(width, usual.width), or(height, usual.height))
    };
    let wanted = |width: f64, height: f64, usual: f32| {
        let is_wanted = width > 0.0 || height > 0.0;
        is_wanted.then(|| size(width, height, mosaic_shell::Size::new(usual, usual)))
    };
    options.size = size(window.width, window.height, options.size);
    options.min_size = wanted(window.min_width, window.min_height, 1.0);
    options.max_size = wanted(window.max_width, window.max_height, 16_384.0);
    options
}

fn px_rect(r: IRect) -> PxRect {
    PxRect::new(r.left, r.top, r.width() as i32, r.height() as i32)
}

/// The memory of a window, for the painter. Nothing without pixels.
pub(super) fn pixels_of<'a>(target: &'a mut Target<'_>) -> Option<mosaic_paint::Target<'a>> {
    let order = match target.format {
        PixelFormat::Bgra => Order::Bgra,
        PixelFormat::Rgba => Order::Rgba,
    };
    let (width, height, stride) = (target.width, target.height, target.stride as usize);
    mosaic_paint::Target::new(target.pixels, width, height, stride, order)
}

impl Program {
    fn view(&mut self, window: WindowId) -> Option<&mut View> {
        self.views.iter_mut().find(|view| view.window == window)
    }

    /// The window that shows a scene.
    fn window_at(&self, place: usize) -> Option<WindowId> {
        let view = self.views.iter().find(|view| view.place == Some(place));
        view.map(|view| view.window)
    }

    /// Makes the content of all windows, once the size of one is known.
    fn open(&mut self, cx: &mut Shell, window: WindowId, metrics: &Metrics) {
        self.is_open = true;
        let size = |view: &View| {
            let this = if view.window == window {
                *metrics
            } else {
                cx.metrics(view.window)
            };
            (view.number, super::new_scene(), keys::resize(&this))
        };
        let sizes: Vec<_> = self.views.iter().map(size).collect();
        let places = turns::open_all(sizes, appearance_of(cx));
        for (view, place) in self.views.iter_mut().zip(places) {
            view.place = Some(place);
            cx.request_frame(view.window);
        }
        super::places::show();
    }

    /// Opens a window of the app with its content, or brings it to the front if it is open.
    fn show_window(&mut self, cx: &mut Shell, number: u16) {
        if let Some(view) = self.views.iter().find(|view| view.number == number) {
            return cx.focus_window(view.window);
        }
        let Some(window) = turns::app_windows(self.app).get(usize::from(number)) else {
            return;
        };
        let options = window_options(self.app, window);
        let window = match self.open_window(cx, options, number) {
            Ok(view) => view.window,
            Err(error) => return crate::stop::warn("platform.window", &error),
        };
        let size = keys::resize(&cx.metrics(window));
        let places = turns::open_all([(number, super::new_scene(), size)], appearance_of(cx));
        if let Some(view) = self.view(window) {
            view.place = places.first().copied();
        }
        cx.request_frame(window);
    }

    /// Brings the window that was used last to the front, unless the person is in one of them.
    fn come_back(&self, cx: &mut Shell) {
        let is_here = with(|rt| rt.windows.iter().any(|w| w.is_open() && w.around.active));
        let last = self.views.iter().find(|v| Some(v.window) == self.last_used);
        if let Some(view) = last.or(self.views.first())
            && !is_here
        {
            cx.focus_window(view.window);
        }
    }

    /// Opens a window, which has no content yet.
    fn open_window(
        &mut self,
        cx: &mut Shell,
        options: WindowOptions,
        number: u16,
    ) -> Result<&mut View, String> {
        #[cfg(feature = "accessibility")]
        let name = Named {
            title: options.title.clone(),
            root: None,
        };
        #[cfg(feature = "gpu")]
        let opened = self.graphics.open_window(cx, options);
        #[cfg(not(feature = "gpu"))]
        let opened = cx.open_window(options);
        let view = View {
            window: opened.map_err(|error| error.to_string())?,
            number,
            #[cfg(feature = "embed")]
            item: None,
            place: None,
            was_painted: false,
            next: None,
            field: String::new(),
            swipe: Swipe::default(),
            #[cfg(feature = "accessibility")]
            name,
        };
        self.views.push(view);
        Ok(self.views.last_mut().expect("it was pushed"))
    }

    /// Does what the program and its scene want from the system, and plans what comes next.
    fn after(&mut self, cx: &mut Shell) {
        let now = cx.now();
        self.filled(|wish| (wish.until <= now).then_some(false));
        loop {
            #[cfg(feature = "embed")]
            self.follow(cx);
            for wish in services::wishes() {
                self.fulfill(cx, wish);
            }
            if !self.is_open {
                return;
            }
            for at in 0..self.views.len() {
                let view = &self.views[at];
                let (window, Some(place)) = (view.window, view.place) else {
                    continue;
                };
                for ask in at_work(place, Scene::take_asks) {
                    self.answer(cx, window, place, ask);
                }
            }
            if with(|rt| rt.wishes.is_empty()) {
                break;
            }
        }
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if let Some(show_menus) = MENUS.get() {
            show_menus(self, cx);
        }
        if let Some(keep_awake) = KEEPER.get() {
            let wanted = services::wants_awake();
            if std::mem::replace(&mut self.is_awake, wanted) != wanted {
                keep_awake(cx, wanted);
            }
        }
        if let Some(find) = FINDER.get() {
            find(cx, None);
        }
        let now = cx.now();
        let all = self.turns.have_passed() || turns::waits_for_frame();
        let mut later = turns::timer_at();
        for view in &self.views {
            match view.next {
                Some(next) if next > now => later = Some(later.map_or(next, |at| at.min(next))),
                None => {}
                Some(_) => {
                    cx.request_frame(view.window);
                    continue;
                }
            }
            if all {
                cx.request_frame(view.window);
            }
        }
        if let Some(planner) = PLANNER.get()
            && let Some(at) = (planner.look)(self, cx)
        {
            later = Some(later.map_or(at, |other| other.min(at)));
        }
        if let Some(messenger) = MESSENGER.get() {
            (messenger.look)(self, cx);
        }
        for wish in &self.filling {
            later = Some(later.map_or(wish.until, |at| at.min(wish.until)));
        }
        cx.wake_at(later);
    }

    fn plan(&mut self, cx: &mut Shell, ticket: Ticket, planned: Planned) {
        self.withdraw(cx, &planned.id);
        let ms = match planned.at.is_nan() {
            true => 0.0,
            false => planned.at.clamp(0.0, LATEST),
        };
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(ms / 1000.0);
        let notification = mosaic_shell::Notification {
            title: planned.title.clone(),
            text: planned.text.clone(),
            place: planned.to.clone(),
            ..mosaic_shell::Notification::default()
        };
        let request = cx.plan_notification(&planned.id, at, notification);
        self.waiting
            .push((request, 0, Waiting::Plan(ticket, planned)));
    }

    fn withdraw(&mut self, cx: &mut Shell, id: &str) {
        // The system hasn't answered yet for this one.
        let is_it = |what: &Waiting| matches!(what, Waiting::Plan(_, planned) if planned.id == id);
        while let Some(at) = self.waiting.iter().position(|(.., what)| is_it(what)) {
            if let (.., Waiting::Plan(ticket, _)) = self.waiting.swap_remove(at) {
                finish(ticket, Answer::Scheduled(Scheduled::Refused));
            }
        }
        if let Some(request) = self.plans.take_back(id) {
            cx.withdraw_notification(request);
        }
        cx.withdraw_planned(id);
    }

    fn show_due(&mut self, cx: &mut Shell) -> Option<f64> {
        let now = services::clock::since_1970();
        while let Some(planned) = self.plans.take_due(now) {
            if let Some(messenger) = MESSENGER.get()
                && !planned.to.is_empty()
            {
                let message = Message {
                    tells: Tells::Nothing,
                    id: planned.id,
                    title: planned.title,
                    text: planned.text,
                    buttons: Vec::new(),
                    to: planned.to,
                };
                (messenger.show)(self, cx, message);
                continue;
            }
            let request = cx.show_notification(mosaic_shell::Notification {
                title: planned.title,
                text: planned.text,
                ..mosaic_shell::Notification::default()
            });
            self.plans.was_shown(planned.id, request);
        }
        self.plans.wait(now).map(|ms| cx.now() + ms)
    }

    fn notify(&mut self, cx: &mut Shell, ticket: Ticket, title: String, text: String) {
        let request = cx.show_notification(mosaic_shell::Notification {
            title,
            text,
            ..mosaic_shell::Notification::default()
        });
        self.waiting
            .push((request, 0, Waiting::Notification(ticket)));
    }

    fn show_message(&mut self, cx: &mut Shell, message: Message) {
        if !message.id.is_empty() {
            self.take_back(cx, &message.id);
        }
        let request = cx.show_notification(mosaic_shell::Notification {
            title: message.title.clone(),
            text: message.text.clone(),
            actions: message.buttons.clone(),
            place: message.to.clone(),
        });
        self.messages.add(request, message);
    }

    /// Whatever has this name goes away.
    fn take_back(&mut self, cx: &mut Shell, id: &str) {
        if let Some(planner) = PLANNER.get() {
            (planner.withdraw)(self, cx, id);
        }
        if let Some(messenger) = MESSENGER.get() {
            (messenger.withdraw)(self, cx, id);
        }
    }

    fn withdraw_message(&mut self, cx: &mut Shell, id: &str) {
        for (request, message) in self.messages.take(id) {
            cx.withdraw_notification(request);
            message.gone();
        }
    }

    fn forget_messages(&mut self, cx: &mut Shell) {
        for request in self.messages.forgotten() {
            cx.withdraw_notification(request);
        }
    }

    fn heard(&mut self, request: RequestId, event: NotificationEvent) -> bool {
        let what = match event {
            NotificationEvent::Shown => Heard::Shown,
            NotificationEvent::Clicked => Heard::Clicked,
            NotificationEvent::Action(at) => Heard::Button(at as i32),
            NotificationEvent::Closed => Heard::Closed,
            _ => Heard::Refused,
        };
        self.messages.heard(request, what)
    }

    /// If no window has the keyboard, the bar isn't seen, and stays as it is. A window without menus, such as one for settings, keeps those of the
    /// first one.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn show_menus(&mut self, cx: &mut Shell) {
        let menus = with(|rt| {
            let place = rt.windows.iter().position(|window| window.around.active)?;
            let of = |place: usize| rt.ops.menus.iter().find(|(_, window, _)| *window == place);
            Some(of(place).or_else(|| of(0)).cloned())
        });
        let Some(menus) = menus else {
            return;
        };
        let menus = menus.map(|(.., menus)| {
            let behind = with(|rt| {
                let found = rt.at(menus.view);
                found.is_some_and(|(scene, view)| !scene.hears_keys_at(view))
            });
            (menus.text, behind)
        });
        let menus = menus.unwrap_or_default();
        if self.menus != menus {
            cx.set_menus(&mosaic_shell::MenuEntry::read(&menus.0, menus.1));
            self.menus = menus;
        }
    }

    /// Answers the wishes for a full screen for which `answer` knows something.
    fn filled(&mut self, answer: impl Fn(&Filling) -> Option<bool>) {
        let mut answers = Vec::new();
        self.filling.retain(|wish| {
            let known = answer(wish);
            answers.extend(known.map(|yes| (wish.ticket, yes)));
            known.is_none()
        });
        for (ticket, yes) in answers {
            finish(ticket, Answer::Done(yes));
        }
    }

    fn fill_screen(&mut self, cx: &mut Shell, ticket: Ticket, place: usize, on: bool) {
        #[cfg(feature = "embed")]
        let is_library = self.is_library;
        #[cfg(not(feature = "embed"))]
        let is_library = false;
        let Some(window) = self.window_at(place).filter(|_| !is_library) else {
            return finish(ticket, Answer::Done(false));
        };
        let is_so = with(|rt| rt.windows[place].around.full_screen) == on;
        if is_so && self.filling.iter().all(|wish| wish.window != window) {
            return finish(ticket, Answer::Done(true));
        }
        self.filling.push(Filling {
            ticket,
            window,
            on,
            until: cx.now() + FILLING,
        });
        cx.set_fullscreen(window, on);
    }

    fn answer(&mut self, cx: &mut Shell, window: WindowId, place: usize, ask: Ask) {
        match ask {
            Ask::Copy(text) => cx.write_clipboard(&text),
            Ask::Paste { items } => {
                let paster = PASTER.get().filter(|_| items);
                self.waiting.push(match paster {
                    Some(paster) => ((paster.forms)(cx), place, Waiting::PasteItems),
                    None => (cx.read_clipboard(), place, Waiting::Paste),
                });
            }
            Ask::Cursor(cursor) => cx.set_cursor(window, keys::cursor(cursor)),
            Ask::TextInput(state) => {
                let field = state.map(|state| keys::text_input(&state));
                if let Some(view) = self.view(window) {
                    view.field = field
                        .as_ref()
                        .map(|field| field.text.clone())
                        .unwrap_or_default();
                }
                cx.set_text_input(window, field);
            }
            Ask::Open(url) => {
                cx.open_url(&url);
            }
        }
    }

    fn fulfill(&mut self, cx: &mut Shell, wish: Wish) {
        match wish {
            Wish::Title(place, title) => {
                if let Some(window) = self.window_at(place) {
                    cx.set_title(window, &title);
                    #[cfg(feature = "accessibility")]
                    self.rename(cx, window, title);
                }
            }
            Wish::Window(Some(number)) => self.show_window(cx, number),
            Wish::Window(None) => self.come_back(cx),
            Wish::Close(place) => {
                if let Some(window) = self.window_at(place) {
                    self.ask_to_close(cx, window, true);
                }
            }
            Wish::OpenUrl(url) => {
                cx.open_url(&url);
            }
            Wish::Tap(_) => {}
            Wish::FullScreen { ticket, window, on } => self.fill_screen(cx, ticket, window, on),
            Wish::Copy { ticket, text } => {
                cx.write_clipboard(&text);
                finish(ticket, Answer::Done(true));
            }
            Wish::Paste(ticket) => {
                let request = cx.read_clipboard();
                self.waiting.push((request, 0, Waiting::Text(ticket)));
            }
            Wish::CopyPicture { ticket, data } => {
                if let Some(paster) = PASTER.get() {
                    (paster.offer)(cx, vec![Content::Png(data).into()]);
                }
                finish(ticket, Answer::Done(true));
            }
            Wish::PastePicture(ticket) => {
                if let Some(paster) = PASTER.get() {
                    let request = (paster.read)(cx, Form::Png);
                    self.waiting.push((request, 0, Waiting::Picture(ticket)));
                }
            }
            Wish::Choose {
                ticket,
                types,
                many,
            } => {
                let types: Vec<String> = types
                    .iter()
                    .map(|name| name.trim_start_matches('.').to_owned())
                    .filter(|name| !name.is_empty())
                    .collect();
                let names = types.iter().map(|name| format!("*.{name}"));
                let names: Vec<String> = names.collect();
                let filter = (names.join(", "), types);
                let request = cx.open_dialog(
                    self.views.first().map(|view| view.window),
                    Dialog {
                        kind: if many {
                            DialogKind::OpenMany
                        } else {
                            DialogKind::Open
                        },
                        filters: Some(filter)
                            .filter(|f| !f.1.is_empty())
                            .into_iter()
                            .collect(),
                        ..Dialog::default()
                    },
                );
                self.waiting.push((request, 0, Waiting::Files(ticket)));
            }
            Wish::Pick {
                ticket,
                name,
                is_folder,
            } => {
                let request = cx.open_dialog(
                    self.views.first().map(|view| view.window),
                    Dialog {
                        kind: if is_folder {
                            DialogKind::Folder
                        } else {
                            DialogKind::Save
                        },
                        name,
                        ..Dialog::default()
                    },
                );
                let what = if is_folder {
                    Waiting::Files(ticket)
                } else {
                    Waiting::Place(ticket)
                };
                self.waiting.push((request, 0, what));
            }
            Wish::SaveAs { ticket, name, data } => {
                let request = cx.open_dialog(
                    self.views.first().map(|view| view.window),
                    Dialog {
                        kind: DialogKind::Save,
                        name,
                        ..Dialog::default()
                    },
                );
                self.waiting.push((request, 0, Waiting::Save(ticket, data)));
            }
            Wish::AskToNotify(ticket) => {
                if let Some(notifier) = NOTIFIER.get() {
                    (notifier.ask)(ticket);
                }
            }
            Wish::Notify {
                ticket,
                title,
                text,
            } => {
                if let Some(notifier) = NOTIFIER.get() {
                    (notifier.show)(self, cx, ticket, title, text);
                }
            }
            Wish::Plan(ticket, planned) => {
                if let Some(planner) = PLANNER.get() {
                    (planner.plan)(self, cx, ticket, planned);
                }
            }
            Wish::Message(message) => {
                if let Some(messenger) = MESSENGER.get() {
                    (messenger.show)(self, cx, *message);
                }
            }
            Wish::Withdraw(id) => self.take_back(cx, &id),
            Wish::Share {
                ticket,
                text,
                title,
                url,
            } => {
                let share = SHARER.get();
                if !share.is_some_and(|share| share(ticket, &title, &text, &url)) {
                    cx.write_clipboard(&services::shared_text(&text, &url));
                    finish(ticket, Answer::Shared(Sharing::Copied));
                }
            }
        }
    }

    /// The system has answered.
    fn answered(
        &mut self,
        request: RequestId,
        text: Option<String>,
        paths: Vec<std::path::PathBuf>,
    ) {
        let Some(at) = self
            .waiting
            .iter()
            .position(|(other, ..)| *other == request)
        else {
            return;
        };
        let (_, place, what) = self.waiting.swap_remove(at);
        match what {
            // These get something else than a text: see `pasted`.
            Waiting::PasteItems | Waiting::Picture(_) => {}
            Waiting::Text(ticket) => finish(ticket, Answer::Text(text)),
            Waiting::Paste => {
                if let Some(text) = text {
                    turns::input(place, Input::Paste(mosaic_scene::Str::new(&text)));
                }
            }
            Waiting::Files(ticket) => ops::work("files", move || {
                arrive(Arrival::Answer(
                    ticket,
                    Answer::Files(files::chosen(&paths)),
                ));
            }),
            Waiting::Place(ticket) => {
                let place = paths.first().map(|path| files::chosen_place(path));
                finish(ticket, Answer::Files(place.into_iter().collect()));
            }
            Waiting::Save(ticket, data) => match paths.into_iter().next() {
                None => finish(ticket, Answer::Done(false)),
                Some(path) => ops::work("files", move || {
                    let done = services::disk::replace(&path, &data, true)
                        .inspect_err(|why| {
                            let line = format!("{}: {why}", path.display());
                            crate::stop::warn("files.not_saved", &line);
                        })
                        .is_ok();
                    arrive(Arrival::Answer(ticket, Answer::Done(done)));
                }),
            },
            Waiting::Notification(ticket) => finish(ticket, Answer::Done(false)),
            Waiting::Plan(ticket, _) => finish(ticket, Answer::Scheduled(Scheduled::Refused)),
        }
    }

    /// In which forms something is on the clipboard, for somebody who pastes.
    fn found_forms(&mut self, cx: &mut Shell, request: RequestId, forms: &[Form]) {
        let mut waiting = self.waiting.iter();
        if let Some(at) = waiting.position(|(other, ..)| *other == request) {
            let (_, place, what) = self.waiting.swap_remove(at);
            if let (Some(paster), Some(form)) = (PASTER.get(), Form::to_paste(forms)) {
                self.waiting.push(((paster.read)(cx, form), place, what));
            }
        }
    }

    /// What was asked for in one form.
    fn pasted(&mut self, request: RequestId, content: Option<Content>) {
        let mut waiting = self.waiting.iter();
        let Some(at) = waiting.position(|(other, ..)| *other == request) else {
            return;
        };
        let (_, place, what) = self.waiting.swap_remove(at);
        if let Waiting::Picture(ticket) = what {
            let picture = match content {
                Some(Content::Png(data)) => Some(data),
                _ => None,
            };
            return finish(ticket, Answer::Picture(picture));
        }
        match content {
            Some(Content::Files(paths)) => ops::work("files", move || {
                arrive(Arrival::Paste(place, files::chosen(&paths)));
            }),
            Some(Content::Text(text)) => {
                turns::input(place, Input::Paste(mosaic_scene::Str::new(&text)));
            }
            Some(Content::Png(data)) => {
                let picture = mosaic_scene::DropItem::Picture(data.into());
                turns::input(place, Input::PasteItems(vec![picture]));
            }
            _ => {}
        }
    }

    /// The first word about a notification answers the operation that has shown it.
    fn notified(&mut self, request: RequestId, event: NotificationEvent) {
        let is_it = |what: &Waiting| matches!(what, Waiting::Notification(_) | Waiting::Plan(..));
        let mut waiting = self.waiting.iter();
        let Some(at) = waiting.position(|(other, _, what)| *other == request && is_it(what)) else {
            return;
        };
        match self.waiting.swap_remove(at).2 {
            Waiting::Notification(ticket) => {
                finish(ticket, Answer::Done(event != NotificationEvent::Refused));
            }
            Waiting::Plan(ticket, planned) => {
                let who = match event {
                    NotificationEvent::Planned => Scheduled::BySystem,
                    NotificationEvent::Unplanned => {
                        self.plans.add(planned);
                        Scheduled::WhileRunning
                    }
                    _ => Scheduled::Refused,
                };
                finish(ticket, Answer::Scheduled(who));
            }
            _ => {}
        }
    }

    /// Closes a window, unless something in the program wants to ask before that: `window.closing()`.
    fn ask_to_close(&mut self, cx: &mut Shell, window: WindowId, by_program: bool) {
        let place = self.view(window).and_then(|view| view.place);
        #[cfg(feature = "embed")]
        let is_library = self.is_library;
        #[cfg(not(feature = "embed"))]
        let is_library = false;
        let may = place.is_none_or(|place| match is_library {
            // Each window is there for itself.
            true => by_program || turns::tell_closing(|of| of == place),
            false => turns::may_close(place, by_program),
        });
        if may {
            return self.close(cx, window);
        }
        // The question may be in any window.
        for view in &self.views {
            cx.request_frame(view.window);
        }
    }

    /// Closes a window. The first one ends the program, and so does the last one that is open.
    fn close(&mut self, cx: &mut Shell, window: WindowId) {
        let Some(at) = self.views.iter().position(|view| view.window == window) else {
            return;
        };
        #[cfg(feature = "embed")]
        if self.is_library {
            self.views.remove(at);
            self.gone(cx, window);
            if self.views.is_empty() {
                cx.quit();
            }
            return;
        }
        if at > 0 {
            let view = self.views.remove(at);
            if let Some(place) = view.place {
                turns::close(place);
            }
            return self.gone(cx, window);
        }
        if std::mem::replace(&mut self.is_open, false) {
            turns::end();
            // What the end of the program still wants, such as text for the clipboard.
            for wish in services::wishes() {
                if !matches!(wish, Wish::Close(_)) {
                    self.fulfill(cx, wish);
                }
            }
        }
        for view in std::mem::take(&mut self.views).into_iter().rev() {
            self.gone(cx, view.window);
        }
        cx.quit();
    }

    fn gone(&mut self, cx: &mut Shell, window: WindowId) {
        #[cfg(feature = "gpu")]
        self.graphics.close(window);
        cx.close_window(window);
    }

    /// Shows the page before. False if there is none.
    fn step_back(&mut self, cx: &mut Shell, window: WindowId, place: usize) -> bool {
        let is_somewhere = turns::step_back(place, false);
        cx.request_frame(window);
        is_somewhere
    }

    /// What becomes of a finger that may have come in from the edge. A view in another program leaves that to the program.
    fn swiped(&mut self, cx: &Shell, window: WindowId, place: usize, pointer: &Pointer) -> Way {
        #[cfg(feature = "embed")]
        if self.is_library {
            return Way::Through;
        }
        let width = cx.metrics(window).size.width;
        let Some(view) = self.views.iter_mut().find(|view| view.window == window) else {
            return Way::Through;
        };
        let may = || turns::step_back(place, true);
        view.swipe.follow(pointer, width, turns::is_rtl(), may)
    }

    fn input(&mut self, cx: &mut Shell, window: WindowId, place: usize, input: Input) -> bool {
        let used = turns::input(place, input);
        cx.request_frame(window);
        used
    }

    fn paint(
        &mut self,
        cx: &mut Shell,
        window: WindowId,
        place: usize,
        target: &mut Target<'_>,
        frame: &Frame,
    ) -> Damage {
        let Some(at) = self.views.iter().position(|view| view.window == window) else {
            return Damage::NONE;
        };
        let painted: Vec<PxRect> = frame.damage.iter().copied().map(px_rect).collect();
        let shift = |m: &mosaic_scene::Move| Shift {
            area: px_rect(m.area),
            x: m.x,
            y: m.y,
        };
        let shifts: Vec<Shift> = frame.moves.iter().map(shift).collect();
        let mut changed = Damage::NONE;
        let areas = shifts.iter().map(|shift| shift.area);
        areas
            .chain(painted.iter().copied())
            .for_each(|area| changed.add(area));
        let _ = &cx;
        #[cfg(feature = "gpu")]
        if target.pixels.is_empty() {
            self.views[at].was_painted = false;
            self.graphics.watch(crate::pixels::can_stop());
            let changed = at_work(place, |scene| {
                self.graphics
                    .paint(cx, window, target, &changed, &mut |canvas| {
                        use mosaic_paint::Painter;
                        let area = canvas.clip_bounds();
                        scene.paint(canvas, area);
                    })
            });
            crate::pixels::stopped(&self.graphics.stops(window));
            return changed;
        }
        let follows = std::mem::replace(&mut self.views[at].was_painted, true);
        let mut areas = &frame.damage[..];
        let all = [IRect::new(0, 0, target.width as i32, target.height as i32)];
        if !(follows && target.follow(&shifts, &painted)) {
            target.pixels.fill(0);
            areas = &all;
            changed = Damage::ALL;
        }
        if let Some(mut pixels) = pixels_of(target) {
            at_work(place, |scene| {
                for &area in areas {
                    let pixels = pixels.reborrow();
                    scene.paint(&mut self.renderer.paint(pixels, area), area);
                }
            });
        }
        changed
    }
}

/// On phones, and when somebody logs out of macOS, this is all that is heard of the end: `run` doesn't come back.
impl Drop for Program {
    fn drop(&mut self) {
        crate::stop::hush();
    }
}

impl App for Program {
    fn start(&mut self, cx: &mut Shell) {
        let waker = cx.waker();
        ops::set_waker(move || waker.wake());
        #[cfg(feature = "embed")]
        if self.is_library {
            return self.start_library(cx);
        }
        // The others open when the program asks for them.
        if let Some(window) = turns::app_windows(self.app).first() {
            let options = window_options(self.app, window);
            if let Err(error) = self.open_window(cx, options, 0) {
                *self.failed.borrow_mut() = Some(error);
                return cx.quit();
            }
        }
        if let Some(messenger) = MESSENGER.get() {
            (messenger.start)(cx);
        }
        super::begin(self.app, cx.appearance().language);
        // Phones show one window at a time.
        let has_windows = !cfg!(any(target_os = "android", target_os = "ios"));
        with(|rt| rt.has_windows = has_windows);
        turns::pass_time(cx.now());
    }

    fn event(&mut self, cx: &mut Shell, window: WindowId, event: Event) {
        if self.view(window).is_none() {
            return;
        }
        turns::pass_time(cx.now());
        #[cfg(feature = "embed")]
        self.before(cx, window, &event);
        if let Event::Resized(metrics) = &event
            && !self.is_open
        {
            self.open(cx, window, metrics);
            return self.after(cx);
        }
        let Some(place) = self.view(window).and_then(|view| view.place) else {
            if event == Event::CloseRequested {
                self.close(cx, window);
            }
            return;
        };
        match event {
            Event::Resized(metrics) => {
                self.input(cx, window, place, keys::resize(&metrics));
            }
            Event::Focus(on) => {
                self.input(cx, window, place, Input::WindowFocus(on));
                if on {
                    self.last_used = Some(window);
                    turns::others_lose_keyboard(place);
                }
            }
            Event::CloseRequested => {
                self.ask_to_close(cx, window, false);
                if !self.is_open {
                    return;
                }
            }
            Event::Pointer(mut pointer) => {
                let way = match cfg!(target_os = "ios") {
                    true => self.swiped(cx, window, place, &pointer),
                    false => Way::Through,
                };
                if way == Way::Taken {
                    pointer.phase = PointerPhase::Cancel;
                }
                match way {
                    Way::Through | Way::Taken => {
                        if let Some(input) = keys::pointer(&pointer) {
                            self.input(cx, window, place, input);
                        }
                    }
                    Way::Back => {
                        // As with the button of a phone: first that closes what is open.
                        let time = pointer.time;
                        let key = Key {
                            named: NamedKey::Escape,
                            ..Key::default()
                        };
                        let is_done = self.input(cx, window, place, Input::Key { time, key });
                        if !is_done {
                            self.step_back(cx, window, place);
                        }
                    }
                    Way::Kept => {}
                }
            }
            Event::Wheel(wheel) => {
                self.input(cx, window, place, keys::wheel(&wheel));
            }
            Event::Key(key) => {
                if let Some((input, typed)) = keys::key(&key) {
                    let pressed = match &input {
                        Input::Key { key, .. } => Some(key.clone()),
                        _ => None,
                    };
                    let mut used = self.input(cx, window, place, input);
                    if let Some(typed) = typed.filter(|_| !used) {
                        self.input(cx, window, place, typed);
                    }
                    // The windows of a library have nothing to do with each other.
                    #[cfg(feature = "embed")]
                    let pressed = pressed.filter(|_| !self.is_library);
                    if let Some(pressed) = pressed.filter(|_| !used)
                        && turns::key_for_menus(place, &pressed)
                    {
                        used = true;
                        if let Some(first) = self.window_at(0) {
                            cx.request_frame(first);
                        }
                    }
                    if !used
                        && key.pressed
                        && key.named == mosaic_shell::NamedKey::Back
                        && cfg!(target_os = "android")
                        && !self.step_back(cx, window, place)
                    {
                        self.ask_to_close(cx, window, false);
                        if !self.is_open {
                            return;
                        }
                    }
                }
            }
            Event::Ime(event) => {
                let field = self
                    .view(window)
                    .map_or(String::new(), |view| view.field.clone());
                let input = keys::ime(&event, &field);
                self.input(cx, window, place, input);
            }
            Event::Drop(drop) => {
                let point = |p: mosaic_shell::Point| Point::new(p.x, p.y);
                match drop {
                    mosaic_shell::Drop::Over(position) => {
                        self.input(cx, window, place, Input::DragOver(Some(point(position))));
                    }
                    mosaic_shell::Drop::Left => {
                        self.input(cx, window, place, Input::DragOver(None));
                    }
                    mosaic_shell::Drop::Dropped {
                        position,
                        files,
                        text,
                    } => ops::work("files", move || {
                        let files = files::chosen(&files);
                        arrive(Arrival::Drop(place, point(position), files, text));
                    }),
                }
            }
            #[cfg(feature = "accessibility")]
            Event::Accessibility(request) => {
                let inputs = at_work(place, |scene| scene.accesskit_input(&request));
                for input in inputs {
                    self.input(cx, window, place, input);
                }
            }
            Event::State(state) => {
                let is_shown = !state.hidden || state.covered;
                self.input(cx, window, place, Input::WindowShown(is_shown));
                self.input(cx, window, place, Input::WindowFull(state.fullscreen));
                self.filled(|wish| {
                    (wish.window == window && wish.on == state.fullscreen).then_some(true)
                });
            }
            Event::Moved(_) | Event::Modifiers(_) => {}
        }
        self.after(cx);
    }

    fn frame(&mut self, cx: &mut Shell, window: WindowId, mut target: Target<'_>) -> Damage {
        if self.view(window).is_none() {
            return Damage::NONE;
        }
        if !self.is_open {
            turns::pass_time(cx.now());
            self.open(cx, window, &cx.metrics(window));
        }
        #[cfg(feature = "embed")]
        self.follow(cx);
        turns::arrivals();
        let Some(place) = self.view(window).and_then(|view| view.place) else {
            return Damage::NONE;
        };
        let time = target.time;
        let frame = turns::frame(place, time);
        let damage = self.paint(cx, window, place, &mut target, &frame);
        #[cfg(feature = "accessibility")]
        self.tell_changes(cx, window, place);
        // One that isn't later is wanted with the next picture.
        let now = cx.now();
        if let Some(view) = self.view(window) {
            view.next = frame.next.map(|next| if next <= time { now } else { next });
        }
        self.after(cx);
        if self.once {
            self.close(cx, window);
        }
        damage
    }

    fn wake(&mut self, cx: &mut Shell) {
        #[cfg(feature = "gpu")]
        self.graphics.wake(cx);
        if !self.is_open {
            return;
        }
        turns::pass_time(cx.now());
        turns::timers();
        turns::arrivals();
        self.after(cx);
    }

    fn notice(&mut self, cx: &mut Shell, notice: Notice) {
        if let Notice::Open(addresses) = &notice {
            super::places::arrived(self.app, addresses);
        }
        if let Notice::Place(place) = &notice {
            super::places::lead(place);
        }
        if !self.is_open {
            return;
        }
        turns::pass_time(cx.now());
        match notice {
            // Before anything else, since the program may never go on after this.
            Notice::Suspended => turns::all_shown(false),
            Notice::Resumed => turns::all_shown(true),
            _ => {}
        }
        match notice {
            Notice::Appearance => turns::appearance(appearance_of(cx)),
            Notice::Clipboard(request, text) => self.answered(request, text, Vec::new()),
            Notice::Dialog(request, paths) => self.answered(request, None, paths),
            // Phones forbid painting in the background, so everything has to be on its way before.
            Notice::LowMemory | Notice::Suspended => {
                self.renderer = Renderer::new();
                #[cfg(feature = "gpu")]
                self.graphics.trim();
            }
            Notice::Notification(request, event) => {
                if event == NotificationEvent::Clicked
                    && let Some(view) = self.views.first()
                {
                    cx.focus_window(view.window);
                }
                let messenger = MESSENGER.get();
                if !messenger.is_some_and(|messenger| (messenger.heard)(self, request, event)) {
                    self.notified(request, event);
                }
            }
            Notice::LocationAllowed(_) | Notice::Location(_) => {
                if let Some(find) = FINDER.get() {
                    find(cx, Some(notice));
                }
            }
            Notice::NotAwake(why) => {
                self.is_awake = false;
                services::not_awake(match why {
                    mosaic_shell::NotAwake::Unsupported => NotAwake::Unsupported,
                    mosaic_shell::NotAwake::Refused => NotAwake::Refused,
                });
            }
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            Notice::Menu(number) => {
                let ticket = with(|rt| {
                    let mut all = rt.ops.menus.iter();
                    let at = all.position(|(.., menus)| menus.text == self.menus.0)?;
                    Some(rt.ops.menus.remove(at).0)
                });
                if let Some(ticket) = ticket {
                    finish(ticket, Answer::Text(Some(number.to_string())));
                }
            }
            #[cfg(not(any(target_os = "macos", target_os = "ios")))]
            Notice::Menu(_) => {}
            Notice::Open(_) | Notice::Place(_) => {
                if let Some(view) = self.views.first() {
                    cx.focus_window(view.window);
                }
                super::places::show();
            }
            Notice::ClipboardForms(request, forms) => self.found_forms(cx, request, &forms),
            Notice::ClipboardContent(request, content) => self.pasted(request, content),
            // Programs have no way to ask for the last three yet.
            Notice::Resumed | Notice::Sleep | Notice::Wake | Notice::Ending => {}
        }
        self.views
            .iter()
            .for_each(|view| cx.request_frame(view.window));
        self.after(cx);
    }

    fn title(&mut self, title: &str, dark: bool, target: Target<'_>) {
        self.title.paint(title, dark, target);
    }

    #[cfg(feature = "accessibility")]
    fn accessibility(
        &mut self,
        cx: &mut Shell,
        window: WindowId,
    ) -> Option<mosaic_shell::accesskit::TreeUpdate> {
        // Linux asks once, which may be before anything else happens to the window. The others ask again until there is a tree.
        if !self.is_open
            && self.view(window).is_some()
            && cfg!(all(unix, not(target_vendor = "apple")))
        {
            turns::pass_time(cx.now());
            self.open(cx, window, &cx.metrics(window));
        }
        let view = self.view(window)?;
        let place = view.place?;
        Some(view.name.put_into(at_work(place, Scene::accesskit_tree)))
    }
}

#[cfg(feature = "accessibility")]
impl Program {
    /// Tells assistive programs what this frame has changed.
    fn tell_changes(&mut self, cx: &mut Shell, window: WindowId, place: usize) {
        if cx.accessibility_active(window)
            && let Some(update) = at_work(place, Scene::accesskit_update)
            && let Some(view) = self.view(window)
        {
            cx.update_accessibility(window, || view.name.put_into(update));
        }
    }

    fn rename(&mut self, cx: &mut Shell, window: WindowId, title: String) {
        let Some(view) = self.view(window) else {
            return;
        };
        view.name.title = title;
        let Some(place) = view.place else { return };
        cx.update_accessibility(window, || {
            view.name.put_into(at_work(place, Scene::accesskit_tree))
        });
    }
}

/// The title of the window, which the scene doesn't know: assistive programs read it as the name of the outermost element.
#[cfg(feature = "accessibility")]
struct Named {
    title: String,
    root: Option<mosaic_shell::accesskit::NodeId>,
}

#[cfg(feature = "accessibility")]
impl Named {
    fn put_into(
        &mut self,
        mut update: mosaic_shell::accesskit::TreeUpdate,
    ) -> mosaic_shell::accesskit::TreeUpdate {
        if let Some(tree) = &update.tree {
            self.root = Some(tree.root);
        }
        let nodes = update.nodes.iter_mut();
        for (_, node) in nodes.filter(|(id, _)| Some(*id) == self.root) {
            if node.label().is_none() {
                node.set_label(self.title.as_str());
            }
        }
        update
    }
}

/// How the program wants to be painted.
#[cfg(feature = "gpu")]
fn choice(app: &abi::App) -> mosaic_shell::gpu::Choice {
    use mosaic_shell::gpu::Choice;
    match app.renderer {
        1 => Choice::Cpu,
        2 => Choice::Gpu,
        // Whether it is worth its memory was decided when the program was built.
        _ => Choice::Best,
    }
}

/// Runs the program in a window. If that isn't possible, it hasn't started.
pub(super) fn run(app: &'static abi::App) -> Result<(), String> {
    run_with(app, app.once, |_| {})
}

/// Shows the instances of a library that have a window.
#[cfg(feature = "embed")]
pub(super) fn run_library(app: &'static abi::App) -> Result<(), String> {
    run_with(app, false, |program| {
        program.is_library = true;
        program.is_open = true;
    })
}

fn run_with(
    app: &'static abi::App,
    is_once: bool,
    change: impl FnOnce(&mut Program),
) -> Result<(), String> {
    // SAFETY: the program has C strings there.
    let (id, name) = unsafe { (c_text(app.id), c_text(app.name)) };
    let options = Options {
        id: id.to_owned(),
        name: name.to_owned(),
        once: is_once.then(|| super::places::to_hand_over(app)),
        ..Options::default()
    };
    let failed = std::rc::Rc::default();
    let mut program = Program {
        app,
        views: Vec::new(),
        last_used: None,
        is_open: false,
        #[cfg(feature = "embed")]
        is_library: false,
        turns: Turns::new(),
        renderer: Renderer::new(),
        title: Title::default(),
        #[cfg(feature = "gpu")]
        graphics: mosaic_shell::gpu::Graphics::new(choice(app)),
        waiting: Vec::new(),
        filling: Vec::new(),
        is_awake: false,
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        menus: Default::default(),
        plans: Plans::new(),
        messages: Open::new(),
        once: super::var("MOSAIC_ONCE").is_some(),
        failed: std::rc::Rc::clone(&failed),
    };
    change(&mut program);
    let result = mosaic_shell::run(options, program);
    match failed.take() {
        Some(why) => Err(why),
        None => result.map_err(|error| error.to_string()),
    }
}
