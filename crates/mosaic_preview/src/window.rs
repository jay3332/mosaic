//! A program in windows: one for each `window` of its `app`, or one for a component.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use mosaic_interp::platform::{
    Answer, FileFailure, Located, LocationCall, NotAwake, OperationId, Request,
};
use mosaic_interp::{Look, Str};
use mosaic_paint::{IRect, Order, Renderer};
use mosaic_scene::{Ask, DropItem, Frame, Input, Locator, NodeId, Size};
use mosaic_shell::accesskit::TreeUpdate;
use mosaic_shell::{
    App, Content, Damage, Dialog, DialogKind, Event, Form, Notice, Options, PixelFormat, PxRect,
    RequestId, Shell, Shift, Target, WindowId,
};

use mosaic_text::FontDb;
use mosaic_tools::live::Trace;
use mosaic_tools::run::system::{Wish, chosen, chosen_place, save};
use mosaic_tools::run::watchdog::Watchdog;
use mosaic_tools::{Exit, Failure};

use crate::access::Told;
use crate::live::Live;
use crate::messages::Messages;
use crate::preview::{Around, PATIENCE};
use crate::shown::Shown;
use crate::source::{self, Bell, News, Orders, Source};
use crate::world::{self, Place};
use crate::{Show, fonts, interrupt, keys, tell};

/// What the answer of the system is for.
enum Waiting {
    /// The program reads the clipboard.
    Text(OperationId),
    /// The program reads the picture on the clipboard.
    Picture(OperationId),
    /// Somebody pastes into a text field in the window with this number.
    Paste(u32),
    /// Somebody pastes in this window, where views want files and pictures too. First comes in which forms something is there, and then the best of them.
    PasteItems(u32),
    Files(OperationId),
    /// Where a file is to be.
    Place(OperationId),
    Save(OperationId, Vec<u8>),
}

/// How much of the stack of the main thread a program may use. The system says how large that is: 1 MB on Windows, and 8 MB elsewhere.
const STACK: usize = if cfg!(windows) { 600 << 10 } else { 5 << 20 };

/// Whether there is a display for windows here.
pub fn is_possible() -> bool {
    let is_set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    !cfg!(all(unix, not(target_vendor = "apple")))
        || ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY"]
            .into_iter()
            .any(is_set)
}

/// Shows a program in windows until somebody closes the first one. The outer failure is that of a display which can't be reached.
pub fn run(show: Show, source: Source) -> Result<Result<Exit, Failure>, Failure> {
    let options = Options {
        id: "dev.mosaic.Run".to_owned(),
        name: show.what.clone(),
        // The first window comes when there is something to show.
        keep_running: true,
        ..Options::default()
    };
    let (news, orders, bell) = source::load(source, true);
    let failure = Rc::new(RefCell::new(None));
    let has_begun = Rc::new(Cell::new(false));
    let window = Windows {
        show,
        news,
        orders,
        bell,
        views: Vec::new(),
        shown: None,
        waiting: Vec::new(),
        filling: Vec::new(),
        awake: Vec::new(),
        messages: Messages::default(),
        menus: Vec::new(),
        shown_menus: Default::default(),
        is_awake: false,
        locator: Locator::default(),
        renderer: Renderer::new(),
        is_first: true,
        has_begun: has_begun.clone(),
        is_over: Arc::default(),
        failure: failure.clone(),
    };
    if let Err(why) = mosaic_shell::run(options, window) {
        return match has_begun.get() {
            true => Ok(Err(Failure::tool(format!("the display is gone: {why}")))),
            false => Err(Failure::tool(format!("the window can't be shown: {why}"))
                .hint("With `--target terminal`, the program runs in this terminal.")),
        };
    }
    Ok(failure.take().map_or(Ok(Exit::Fine), Err))
}

/// A window of the program.
struct View {
    window: WindowId,
    /// Which one it is: see [`Preview::windows`](crate::preview::Preview::windows).
    number: u32,
    name: String,
    /// What the program says about its title and sizes. It can give it another title while it runs.
    title: String,
    /// The title that it has now, and what stands above the window.
    says: String,
    written: String,
    size: Size,
    told: Told,
}

/// Longest wait for a window that is to fill the screen, or to end that, in ms.
const FILLING: f64 = 3000.0;

/// A window that is to fill the screen, or not any more, and hasn't said yet that it does.
struct Filling {
    asked: OperationId,
    window: WindowId,
    on: bool,
    /// When it is too late.
    until: f64,
}

/// Menus for the bar of the system.
struct Menus {
    /// As `mosaic_shell` reads them.
    text: String,
    /// The view that they belong to.
    view: Option<NodeId>,
}

/// Shows a program, and each one that comes afterwards in its place.
struct Windows {
    show: Show,
    /// The program, and others when files have changed.
    news: Receiver<News>,
    orders: Orders,
    bell: Bell,
    /// The first is that of the program.
    views: Vec<View>,
    shown: Option<Shown>,
    waiting: Vec<(RequestId, Waiting)>,
    filling: Vec<Filling>,
    /// What keeps the screen on, each with the number of its window.
    awake: Vec<(OperationId, u32)>,
    /// What waits for a choice in menus, with its window.
    menus: Vec<(OperationId, u32, Menus)>,
    /// Those in the bar of the system, whether something is in front of what they belong to, and the number of their window.
    shown_menus: (String, bool, u32),
    is_awake: bool,
    /// What wants to know where the device is.
    locator: Locator<OperationId>,
    messages: Messages,
    renderer: Renderer,
    /// Nobody has seen anything yet.
    is_first: bool,
    /// There is a display.
    has_begun: Rc<Cell<bool>>,
    /// Somebody has pressed Ctrl+C in the terminal.
    is_over: Arc<AtomicBool>,
    /// Why there never was a window.
    failure: Rc<RefCell<Option<Failure>>>,
}

impl Windows {
    /// Makes what the windows show, before there is something in it.
    fn prepare(&self, cx: &Shell) -> Shown {
        let language = self.show.language(&cx.appearance().language);
        let locale = language.clone();
        let size = self.show.run.around.size;
        let dog = Watchdog::new(PATIENCE).ok().map(Rc::new);
        if let Some(dog) = &dog {
            let is_over = self.is_over.clone();
            dog.listen(move || is_over.load(Ordering::Acquire));
        }
        let around = Around {
            look: self.look(cx),
            fonts: Rc::new(move || {
                let mut fonts = FontDb::system();
                fonts.set_loader(fonts::load);
                fonts.set_locale(&locale);
                fonts
            }),
            props: self.show.run.around.props.clone(),
            size: size.map(|size| Size::new(size.width, size.height.unwrap_or(size.width))),
            place: Place {
                name: std::env::consts::OS,
                language,
                files_in: None,
                is_silent: false,
                shows_messages: true,
                bell: self.bell.clone(),
            },
            dog,
            stack: STACK,
            trace: Trace::default(),
        };
        let live = Live::open(self.show.hello.clone(), &self.bell, false);
        Shown::new(around, self.orders.clone(), false, live)
    }

    /// Shows what has come of the files since the last time.
    fn read_news(&mut self, cx: &mut Shell) {
        let all: Vec<News> = self.news.try_iter().collect();
        if all.is_empty() {
            return;
        }
        let mut shown = match self.shown.take() {
            Some(shown) => shown,
            None => self.prepare(cx),
        };
        let now = cx.now();
        let is_program = all.iter().any(|news| matches!(news, News::Program(_)));
        let result = all.into_iter().try_for_each(|news| shown.news(news, now));
        let result = result.map_err(|wrong| Failure::usage(wrong.to_string()));
        self.shown = Some(shown);
        if is_program {
            // What the system was asked for was for the scenes before.
            self.waiting.clear();
            self.filling.clear();
            self.awake.clear();
            self.locator.forget(|_| true);
            self.messages.clear(cx);
            self.menus.clear();
        }
        match result {
            Ok(()) => self.arrange(cx),
            // The one before goes on.
            Err(failure) if !self.views.is_empty() => tell::failed(&failure),
            Err(failure) => self.fail(cx, failure),
        }
    }

    /// There is nothing to show.
    fn fail(&mut self, cx: &mut Shell, failure: Failure) {
        *self.failure.borrow_mut() = Some(failure);
        cx.quit();
    }

    /// Opens and closes windows until there are those that the program has now, and tells them what it says about them.
    fn arrange(&mut self, cx: &mut Shell) {
        let Some(shown) = &mut self.shown else {
            return;
        };
        if !shown.has_other_windows() {
            return;
        }
        let windows = shown.windows();
        self.views.retain(|view| {
            let stays = windows.iter().any(|(_, name)| *name == view.name);
            if !stays {
                cx.close_window(view.window);
            }
            stays
        });
        for (number, name) in windows {
            shown.use_window(number);
            let options = shown.window(&self.show.what);
            let size = Size::new(options.size.width, options.size.height);
            if let Some(view) = self.views.iter_mut().find(|view| view.name == name) {
                view.number = number;
                if view.title != options.title {
                    view.says.clone_from(&options.title);
                    view.title = options.title;
                }
                cx.set_limits(view.window, options.min_size, options.max_size);
                if view.size != size {
                    cx.set_size(view.window, options.size);
                    view.size = size;
                }
                continue;
            }
            let title = options.title.clone();
            match cx.open_window(options) {
                Ok(window) => {
                    shown.event(Event::Resized(cx.metrics(window)), cx.now());
                    self.views.push(View {
                        window,
                        number,
                        name,
                        says: title.clone(),
                        written: title.clone(),
                        title,
                        size,
                        told: Told::default(),
                    });
                }
                Err(why) if number == 0 => {
                    let failure = format!("the window can't be shown: {why}");
                    return self.fail(cx, Failure::tool(failure));
                }
                Err(why) => tell::note(&format!("the window {name} can't be shown: {why}")),
            }
        }
        self.request_frames(cx);
    }

    fn request_frames(&self, cx: &mut Shell) {
        let views = self.views.iter();
        views.for_each(|view| cx.request_frame(view.window));
    }

    /// The program, for which everything is about this window from now on.
    fn shown_in(&mut self, window: WindowId) -> Option<&mut Shown> {
        let view = self.views.iter().find(|view| view.window == window)?;
        let shown = self.shown.as_mut()?;
        shown.use_window(view.number).then_some(shown)
    }

    /// What the person prefers, or what was asked for.
    fn look(&self, cx: &Shell) -> Look {
        let now = cx.appearance();
        self.show.look(Look {
            dark: now.dark,
            reduced_motion: now.reduced_motion,
            high_contrast: now.high_contrast,
            can_hover: now.can_hover,
            text_size: mosaic_abi::text_step(now.text_scale),
            rtl: None,
        })
    }

    /// Does what the program and its scenes want from the system, and plans what comes next.
    fn after(&mut self, cx: &mut Shell) {
        let now = cx.now();
        self.filled(now, |wish| (wish.until <= now).then_some(false));
        loop {
            self.arrange(cx);
            let Some(shown) = &mut self.shown else {
                return;
            };
            if let Some((number, size)) = shown.wanted_size() {
                let mut views = self.views.iter();
                if let Some(view) = views.find(|view| view.number == number) {
                    let size = mosaic_shell::Size::new(size.width, size.height);
                    cx.set_size(view.window, size);
                }
            }
            let wishes = shown.wishes();
            let mut asks = Vec::new();
            for view in &self.views {
                shown.use_window(view.number);
                let of_view = shown.asks().into_iter();
                asks.extend(of_view.map(|ask| (view.window, view.number, ask)));
            }
            if wishes.is_empty() && asks.is_empty() {
                break;
            }
            for (window, number, ask) in asks {
                self.do_ask(cx, window, number, ask);
            }
            for wish in wishes {
                self.fulfill(cx, wish);
            }
        }
        let Some(shown) = &mut self.shown else {
            return;
        };
        let wanted = self
            .awake
            .iter()
            .any(|(_, number)| shown.use_window(*number) && shown.can_be_seen());
        if std::mem::replace(&mut self.is_awake, wanted) != wanted {
            cx.keep_awake(wanted);
        }
        let mut windows = self.views.iter();
        let is_seen = windows.any(|view| shown.use_window(view.number) && shown.can_be_seen());
        if let Some((exact, reason)) = self.locator.question() {
            cx.ask_location(exact, reason);
        }
        if let Some(exact) = self.locator.change(is_seen) {
            cx.locate(exact);
        }
        if Shell::HAS_MENU_BAR && shown.is_in_front() {
            let mut all = self.menus.iter();
            let own = all.find(|(_, number, _)| shown.use_window(*number) && shown.has_keyboard());
            // A window without menus, such as one for settings, keeps those of the first one.
            let menus = own.or_else(|| self.menus.iter().find(|(_, number, _)| *number == 0));
            let menus = menus.map(|(_, number, menus)| {
                let is_there = shown.use_window(*number);
                let mut view = menus.view.into_iter();
                let behind = is_there && view.any(|view| !shown.hears_keys_at(view));
                (menus.text.clone(), behind, *number)
            });
            let menus = menus.unwrap_or_default();
            if self.shown_menus != menus {
                let mut views = self.views.iter();
                let view = views.find(|view| view.number == menus.2);
                let entries = mosaic_shell::MenuEntry::read(&menus.0, menus.1);
                cx.set_menus(&entries, view.map(|view| view.window));
                self.shown_menus = menus;
            }
        }
        let has_tool = shown.has_tool();
        for view in &mut self.views {
            let title = title_of(&view.says, has_tool);
            if title != view.written {
                cx.set_title(view.window, &title);
                view.written = title.into_owned();
            }
        }
        let now = cx.now();
        let mut later: Option<f64> = None;
        let mut is_due = false;
        for view in &self.views {
            shown.use_window(view.number);
            match shown.next() {
                Some(next) if next <= now => {
                    cx.request_frame(view.window);
                    is_due = true;
                }
                Some(next) => later = Some(later.map_or(next, |at| at.min(next))),
                None => {}
            }
        }
        for wish in &self.filling {
            later = Some(later.map_or(wish.until, |at| at.min(wish.until)));
        }
        if is_due {
            // A window that nobody sees gets no frame, but a tool can wait for what it would show.
            later = later
                .into_iter()
                .chain(shown.next_for_tools())
                .reduce(f64::min);
        }
        cx.wake_at(later);
    }

    /// Answers the wishes for a full screen for which `answer` knows something.
    fn filled(&mut self, now: f64, answer: impl Fn(&Filling) -> Option<bool>) {
        let Some(shown) = &mut self.shown else {
            return;
        };
        self.filling.retain(|wish| {
            let known = answer(wish);
            if let Some(yes) = known {
                shown.answer(wish.asked, Answer::Agreed(yes), now);
            }
            known.is_none()
        });
    }

    fn fill_screen(&mut self, cx: &mut Shell, asked: OperationId, number: u32, on: bool) {
        let now = cx.now();
        let Some(shown) = &mut self.shown else {
            return;
        };
        let mut views = self.views.iter();
        let window = views.find(|view| view.number == number);
        let Some(window) = window.map(|view| view.window) else {
            return shown.answer(asked, Answer::Agreed(false), now);
        };
        let is_so = shown.use_window(number) && shown.is_full() == on;
        if is_so && self.filling.iter().all(|wish| wish.window != window) {
            return shown.answer(asked, Answer::Agreed(true), now);
        }
        self.filling.push(Filling {
            asked,
            window,
            on,
            until: now + FILLING,
        });
        cx.set_fullscreen(window, on);
    }

    fn do_ask(&mut self, cx: &mut Shell, window: WindowId, number: u32, ask: Ask) {
        match ask {
            Ask::Copy(text) => cx.write_clipboard(&text),
            Ask::Paste { items: false } => {
                let request = cx.read_clipboard();
                self.waiting.push((request, Waiting::Paste(number)));
            }
            Ask::Paste { items: true } => {
                let request = cx.clipboard_forms();
                self.waiting.push((request, Waiting::PasteItems(number)));
            }
            Ask::Cursor(cursor) => cx.set_cursor(window, keys::cursor(cursor)),
            Ask::TextInput(state) => {
                cx.set_text_input(window, state.as_ref().map(keys::text_input));
            }
            Ask::Open(url) => drop(cx.open_url(&url)),
        }
    }

    fn fulfill(&mut self, cx: &mut Shell, wish: Wish) {
        // Files belong to the whole program.
        let first = self.views.first().map(|view| view.window);
        match wish {
            Wish::Title(number, title) => {
                let mut views = self.views.iter_mut();
                if let Some(view) = views.find(|view| view.number == number) {
                    view.says = title.to_string();
                }
            }
            // One that is new has opened in front.
            Wish::Window(number) => {
                if let Some(view) = self.views.iter().find(|view| view.number == number) {
                    cx.focus_window(view.window);
                }
            }
            Wish::Close(number) => self.ask_to_close(cx, number, true),
            Wish::Open(url) => drop(cx.open_url(&url)),
            Wish::Tap(tap) => mosaic_shell::tap(tap),
            Wish::Copy(text) => cx.write_clipboard(&text),
            Wish::Paste(id) => self.waiting.push((cx.read_clipboard(), Waiting::Text(id))),
            Wish::Ask(id, Request::ChooseFiles { types, many }) => {
                let types = types
                    .iter()
                    .map(|name| name.trim_start_matches('.').to_owned());
                let types: Vec<String> = types.filter(|name| !name.is_empty()).collect();
                let names: Vec<String> = types.iter().map(|name| format!("*.{name}")).collect();
                let kind = if many {
                    DialogKind::OpenMany
                } else {
                    DialogKind::Open
                };
                let dialog = Dialog {
                    kind,
                    filters: match types.is_empty() {
                        true => Vec::new(),
                        false => vec![(names.join(", "), types)],
                    },
                    ..Dialog::default()
                };
                let request = cx.open_dialog(first, dialog);
                self.waiting.push((request, Waiting::Files(id)));
            }
            Wish::Ask(id, Request::ReadPicture) => {
                let request = cx.read_clipboard_as(Form::Png);
                self.waiting.push((request, Waiting::Picture(id)));
            }
            Wish::Ask(id, Request::CopyPicture(data)) => {
                cx.offer_clipboard(vec![Content::Png(data).into()]);
                let now = cx.now();
                if let Some(shown) = &mut self.shown {
                    shown.answer(id, Answer::Agreed(true), now);
                }
            }
            Wish::Ask(id, Request::ChooseFolder) => {
                let dialog = Dialog {
                    kind: DialogKind::Folder,
                    ..Dialog::default()
                };
                let request = cx.open_dialog(first, dialog);
                self.waiting.push((request, Waiting::Files(id)));
            }
            Wish::Ask(id, Request::ChoosePlace(name)) => {
                let dialog = Dialog {
                    kind: DialogKind::Save,
                    name: name.to_string(),
                    ..Dialog::default()
                };
                let request = cx.open_dialog(first, dialog);
                self.waiting.push((request, Waiting::Place(id)));
            }
            Wish::Ask(id, Request::FullScreen { window, on }) => {
                self.fill_screen(cx, id, window, on);
            }
            Wish::Ask(id, Request::KeepAwake { window }) => self.awake.push((id, window)),
            Wish::Ask(
                id,
                Request::MenuChoice {
                    window,
                    view,
                    menus,
                },
            ) if Shell::HAS_MENU_BAR => {
                let text = menus.to_string();
                self.menus.push((id, window, Menus { text, view }));
            }
            Wish::Sleep(id) => {
                self.awake.retain(|(other, _)| *other != id);
                self.menus.retain(|(other, ..)| *other != id);
                self.locator.forget(|other| *other == id);
            }
            Wish::Ask(id, Request::Location(LocationCall::Allowed { exact, reason })) => {
                self.locator.ask(id, exact, reason.to_string());
            }
            Wish::Ask(id, Request::Location(LocationCall::Measured { exact, since })) => {
                let known = self.locator.wait(id, exact, since);
                let now = cx.now();
                if let (Some(place), Some(shown)) = (known, &mut self.shown) {
                    shown.answer(id, Answer::Location(Located::At(place)), now);
                }
            }
            Wish::Message(message) => self.messages.show(cx, message),
            Wish::TakeBack(which) => self.messages.take_back(cx, &which),
            Wish::Ask(id, Request::SaveAs(name, data)) => {
                let dialog = Dialog {
                    kind: DialogKind::Save,
                    name: name.to_string(),
                    ..Dialog::default()
                };
                let request = cx.open_dialog(first, dialog);
                self.waiting.push((request, Waiting::Save(id, data)));
            }
            Wish::Ask(id, request) => {
                if let Request::Share { text, url, .. } = &request {
                    cx.write_clipboard(&world::shared_text(text, url));
                }
                let now = cx.now();
                if let Some(shown) = &mut self.shown {
                    shown.answer(id, world::refused(&request), now);
                }
            }
        }
    }

    /// The system has answered.
    fn answered(&mut self, request: RequestId, text: Option<String>, paths: &[PathBuf], now: f64) {
        let at = self.waiting.iter().position(|(other, _)| *other == request);
        let (Some(at), Some(shown)) = (at, &mut self.shown) else {
            return;
        };
        let text = text.map(|text| Str::new(&text));
        match self.waiting.swap_remove(at).1 {
            Waiting::Text(id) => shown.answer(id, Answer::Text(text), now),
            Waiting::Paste(number) => {
                if let Some(text) = text
                    && shown.use_window(number)
                {
                    shown.input(Input::Paste(text), now);
                }
            }
            // These get something else than a text: see `pasted`.
            Waiting::PasteItems(_) | Waiting::Picture(_) => {}
            Waiting::Files(id) => {
                shown.answer(id, Answer::Files(chosen(paths)), now);
            }
            Waiting::Place(id) => {
                let place = paths.first().map(|path| chosen_place(path));
                shown.answer(id, Answer::Files(place.into_iter().collect()), now);
            }
            Waiting::Save(id, data) => {
                let is_saved = paths.first().is_some_and(|path| {
                    let done = save(path, &data);
                    done.inspect_err(|why| tell::note(&format!("{}: {why}", path.display())))
                        .is_ok()
                });
                shown.answer(id, Answer::Agreed(is_saved), now);
            }
        }
    }

    /// In which forms something is on the clipboard, for somebody who pastes.
    fn found_forms(&mut self, cx: &mut Shell, request: RequestId, forms: &[Form]) {
        let mut waiting = self.waiting.iter();
        if let Some(at) = waiting.position(|(other, _)| *other == request) {
            let (_, what) = self.waiting.swap_remove(at);
            if let Some(form) = Form::to_paste(forms) {
                self.waiting.push((cx.read_clipboard_as(form), what));
            }
        }
    }

    /// What was asked for in one form.
    fn pasted(&mut self, request: RequestId, content: Option<Content>, now: f64) {
        let at = self.waiting.iter().position(|(other, _)| *other == request);
        let (Some(at), Some(shown)) = (at, &mut self.shown) else {
            return;
        };
        match (self.waiting.swap_remove(at).1, content) {
            (Waiting::Picture(id), content) => {
                let data = match content {
                    Some(Content::Png(data)) => Ok(data),
                    _ => Err(FileFailure::NotFound),
                };
                shown.answer(id, Answer::Bytes(data), now);
            }
            (Waiting::PasteItems(number), Some(content)) if shown.use_window(number) => {
                let items = match content {
                    Content::Files(files) => {
                        chosen(&files).into_iter().map(DropItem::File).collect()
                    }
                    Content::Text(text) => vec![DropItem::Text(Str::new(&text))],
                    Content::Png(data) => vec![DropItem::Picture(data.into())],
                    Content::Html(_) | Content::Other(..) => return,
                };
                shown.input(Input::PasteItems(items), now);
            }
            _ => {}
        }
    }

    /// Closes a window. The first one ends the program.
    /// Closes a window, unless something in the program wants to ask before that.
    fn ask_to_close(&mut self, cx: &mut Shell, number: u32, by_program: bool) {
        if let Some(shown) = &mut self.shown
            && shown.use_window(number)
            && !shown.may_close(by_program)
        {
            // The question may be in any window.
            for view in &self.views {
                cx.request_frame(view.window);
            }
            return;
        }
        self.close(cx, number);
    }

    fn close(&mut self, cx: &mut Shell, number: u32) {
        if number == 0 {
            return self.end(cx);
        }
        if let Some(shown) = &mut self.shown
            && shown.use_window(number)
        {
            shown.close();
        }
    }

    fn end(&mut self, cx: &mut Shell) {
        if let Some(mut shown) = self.shown.take() {
            shown.end();
            // What the end of the program still wants.
            for wish in shown.wishes() {
                if let Wish::Copy(text) = wish {
                    cx.write_clipboard(&text);
                }
            }
        }
        for view in self.views.drain(..).rev() {
            cx.close_window(view.window);
        }
        cx.quit();
    }

    /// Tells assistive programs what a frame has changed, if there are any.
    fn tell_changes(&mut self, cx: &mut Shell, window: WindowId) {
        if cx.accessibility_active(window)
            && let Some(view) = self.views.iter_mut().find(|view| view.window == window)
            && let Some(shown) = &mut self.shown
            && shown.use_window(view.number)
            && let Some(update) = view.told.changes(shown, &self.show.what)
        {
            cx.update_accessibility(window, || update);
        }
    }

    /// Paints what a frame has changed.
    fn paint(&mut self, target: &mut Target<'_>, frame: &Frame) -> Damage {
        let Some(shown) = &mut self.shown else {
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
        let mut areas = &frame.damage[..];
        let all = [IRect::new(0, 0, target.width as i32, target.height as i32)];
        if !target.follow(&shifts, &painted) {
            target.pixels.fill(0);
            areas = &all;
            changed = Damage::ALL;
        }
        let order = match target.format {
            PixelFormat::Bgra => Order::Bgra,
            PixelFormat::Rgba => Order::Rgba,
        };
        let (width, height, stride) = (target.width, target.height, target.stride as usize);
        let pixels = mosaic_paint::Target::new(target.pixels, width, height, stride, order);
        if let Some(mut pixels) = pixels {
            for &area in areas {
                let mut painter = self.renderer.paint(pixels.reborrow(), area);
                shown.paint(&mut painter, area);
            }
        }
        changed
    }
}

impl App for Windows {
    fn start(&mut self, cx: &mut Shell) {
        self.has_begun.set(true);
        let waker = cx.waker();
        let _ = self.bell.set(Box::new(move || waker.wake()));
        let waker = cx.waker();
        self.is_over = interrupt::listen(move || waker.wake());
        // Something may have come before there was a bell.
        self.read_news(cx);
    }

    fn event(&mut self, cx: &mut Shell, window: WindowId, event: Event) {
        let now = cx.now();
        let Some(shown) = self.shown_in(window) else {
            return;
        };
        if event == Event::CloseRequested {
            shown.pass(now);
            let mut views = self.views.iter();
            let view = views.find(|view| view.window == window);
            let number = view.map_or(0, |view| view.number);
            self.ask_to_close(cx, number, false);
            return self.after(cx);
        }
        shown.pass(now);
        let full = match &event {
            Event::State(state) => Some(state.fullscreen),
            _ => None,
        };
        // A tool can have closed it just now.
        let Some(shown) = self.shown_in(window) else {
            return self.after(cx);
        };
        if shown.event(event, now) {
            cx.request_frame(window);
        }
        if let Some(full) = full {
            self.filled(now, |wish| {
                (wish.window == window && wish.on == full).then_some(true)
            });
        }
        self.after(cx);
    }

    fn frame(&mut self, cx: &mut Shell, window: WindowId, mut target: Target<'_>) -> Damage {
        let Some(shown) = self.shown_in(window) else {
            return Damage::NONE;
        };
        let start = Instant::now();
        let frame = shown.frame(target.time);
        let code = start.elapsed();
        if self.shown_in(window).is_none() {
            self.after(cx);
            return Damage::NONE;
        }
        let changed = self.paint(&mut target, &frame);
        if let Some(shown) = &mut self.shown {
            let ms = |time: Duration| time.as_secs_f64() * 1000.0;
            shown.took(ms(code), ms(start.elapsed() - code), cx.now());
        }
        self.tell_changes(cx, window);
        if std::mem::take(&mut self.is_first) {
            let number = self.shown.as_ref().and_then(Shown::number);
            self.show.tell_shown(number);
        }
        self.after(cx);
        changed
    }

    fn accessibility(&mut self, _: &mut Shell, window: WindowId) -> Option<TreeUpdate> {
        let view = self.views.iter_mut().find(|view| view.window == window)?;
        let shown = self.shown.as_mut()?;
        if !shown.use_window(view.number) {
            return None;
        }
        view.told.all(shown, &self.show.what)
    }

    /// A time has come, a thread is ready, or there is another program.
    fn wake(&mut self, cx: &mut Shell) {
        if self.is_over.load(Ordering::Acquire) {
            return self.end(cx);
        }
        self.read_news(cx);
        if let Some(shown) = &mut self.shown {
            shown.pass(cx.now());
        }
        self.after(cx);
    }

    fn notice(&mut self, cx: &mut Shell, notice: Notice) {
        let now = cx.now();
        match notice {
            Notice::Appearance => {
                let look = self.look(cx);
                if let Some(shown) = &mut self.shown {
                    shown.set_look(look);
                }
            }
            Notice::Clipboard(request, text) => self.answered(request, text, &[], now),
            Notice::ClipboardForms(request, forms) => self.found_forms(cx, request, &forms),
            Notice::ClipboardContent(request, content) => self.pasted(request, content, now),
            Notice::Dialog(request, paths) => self.answered(request, None, &paths, now),
            Notice::LocationAllowed(answer) => {
                let answer = answer.map_or_else(Located::Not, |()| Located::Allowed);
                for asked in self.locator.answered() {
                    if let Some(shown) = &mut self.shown {
                        shown.answer(asked, Answer::Location(answer), now);
                    }
                }
            }
            Notice::Location(found) => {
                for asked in self.locator.found(found) {
                    if let Some(shown) = &mut self.shown {
                        let located = found.map_or_else(Located::Not, Located::At);
                        shown.answer(asked, Answer::Location(located), now);
                    }
                }
            }
            Notice::Notification(request, event) => {
                let first = self.views.first().map(|view| view.window);
                if let (Some(told), Some(shown)) =
                    (self.messages.heard(request, event), &mut self.shown)
                {
                    if let Some(place) = told.opens {
                        first.into_iter().for_each(|window| cx.focus_window(window));
                        if place.starts_with('/') {
                            shown.open_place(&place, now);
                        }
                    }
                    if let Some((id, answer)) = told.answer {
                        shown.answer(id, answer, now);
                    }
                }
            }
            Notice::Menu(number) => {
                let mut all = self.menus.iter();
                let at = all.position(|(.., menus)| menus.text == self.shown_menus.0);
                if let (Some(at), Some(shown)) = (at, &mut self.shown) {
                    let (asked, ..) = self.menus.remove(at);
                    let number = number.to_string();
                    shown.answer(asked, Answer::Text(Some(number.as_str().into())), now);
                }
            }
            Notice::NotAwake(why) => {
                self.is_awake = false;
                let why = match why {
                    mosaic_shell::NotAwake::Unsupported => NotAwake::Unsupported,
                    mosaic_shell::NotAwake::Refused => NotAwake::Refused,
                };
                for (asked, _) in std::mem::take(&mut self.awake) {
                    if let Some(shown) = &mut self.shown {
                        shown.answer(asked, Answer::NotAwake(why), now);
                    }
                }
            }
            _ => {}
        }
        self.request_frames(cx);
        self.after(cx);
    }
}

/// What stands above a window. While a tool uses the program, the person sees that there.
fn title_of(title: &str, has_tool: bool) -> Cow<'_, str> {
    match has_tool {
        true => format!("{title} (used by a tool, Shift+Escape ends that)").into(),
        false => title.into(),
    }
}

fn px_rect(r: IRect) -> PxRect {
    PxRect::new(r.left, r.top, r.width() as i32, r.height() as i32)
}
