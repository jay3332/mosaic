//! A program in a window.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;

use mosaic_interp::platform::{Answer, OperationId, Request};
use mosaic_interp::{Look, Str};
use mosaic_paint::{IRect, Order, Renderer};
use mosaic_scene::{Ask, Frame, Input, Size};
use mosaic_shell::accesskit::TreeUpdate;
use mosaic_shell::{
    App, Damage, Dialog, DialogKind, Event, Notice, Options, PixelFormat, PxRect, RequestId, Shell,
    Shift, Target, WindowId,
};

use mosaic_text::FontDb;
use mosaic_tools::live::Trace;
use mosaic_tools::run::system::Wish;
use mosaic_tools::run::watchdog::Watchdog;
use mosaic_tools::{Exit, Failure};

use crate::access::Told;
use crate::live::Live;
use crate::preview::{Around, PATIENCE};
use crate::shown::Shown;
use crate::source::{self, Bell, News, Orders, Source};
use crate::world::{self, Place};
use crate::{Show, fonts, interrupt, keys, tell};

/// What the answer of the system is for.
enum Waiting {
    /// The program reads the clipboard.
    Text(OperationId),
    /// Somebody pastes into a text field.
    Paste,
    Files(OperationId),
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

/// Shows a program in a window until somebody closes it. The outer failure is that of a display which can't be reached.
pub fn run(show: Show, source: Source) -> Result<Result<Exit, Failure>, Failure> {
    let options = Options {
        id: "dev.mosaic.Run".to_owned(),
        name: show.what.clone(),
        // The first window comes when there is something to show.
        keep_running: true,
    };
    let (news, orders, bell) = source::load(source, true);
    let failure = Rc::new(RefCell::new(None));
    let has_begun = Rc::new(Cell::new(false));
    let window = Window {
        show,
        news,
        orders,
        bell,
        window: None,
        shown: None,
        waiting: Vec::new(),
        renderer: Renderer::new(),
        told: Told::default(),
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

/// Shows a program, and each one that comes afterwards in its place.
struct Window {
    show: Show,
    /// The program, and others when files have changed.
    news: Receiver<News>,
    orders: Orders,
    bell: Bell,
    window: Option<WindowId>,
    shown: Option<Shown>,
    waiting: Vec<(RequestId, Waiting)>,
    renderer: Renderer,
    told: Told,
    /// Nobody has seen anything yet.
    is_first: bool,
    /// There is a display.
    has_begun: Rc<Cell<bool>>,
    /// Somebody has pressed Ctrl+C in the terminal.
    is_over: Arc<AtomicBool>,
    /// Why there never was a window.
    failure: Rc<RefCell<Option<Failure>>>,
}

impl Window {
    /// Makes what a window shows, before there is something in it.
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
        let mut result = result.map_err(|wrong| Failure::usage(wrong.to_string()));
        match self.window {
            Some(window) => {
                if is_program {
                    // What the system was asked for was for the scene before.
                    self.waiting.clear();
                }
                cx.set_title(window, &shown.window(&self.show.what).title);
                cx.request_frame(window);
                if let Err(failure) = &result {
                    // The one before goes on.
                    tell::failed(failure);
                }
            }
            None if shown.is_something() => match cx.open_window(shown.window(&self.show.what)) {
                Ok(window) => {
                    shown.event(Event::Resized(cx.metrics(window)), now);
                    self.window = Some(window);
                    cx.request_frame(window);
                }
                Err(why) => {
                    result = Err(Failure::tool(format!("the window can't be shown: {why}")));
                }
            },
            None => {}
        }
        self.shown = Some(shown);
        if let (Err(failure), None) = (result, self.window) {
            *self.failure.borrow_mut() = Some(failure);
            cx.quit();
        }
    }

    /// What the person prefers, or what was asked for.
    fn look(&self, cx: &Shell) -> Look {
        let now = cx.appearance();
        self.show.look(now.dark, now.reduced_motion, now.can_hover)
    }

    /// Does what the program and its scene want from the system, and plans what comes next.
    fn after(&mut self, cx: &mut Shell) {
        while let (Some(window), Some(shown)) = (self.window, &mut self.shown) {
            if let Some(size) = shown.wanted_size() {
                cx.set_size(window, mosaic_shell::Size::new(size.width, size.height));
            }
            let (wishes, asks) = (shown.wishes(), shown.asks());
            if wishes.is_empty() && asks.is_empty() {
                let next = shown.next();
                let is_due = next.is_some_and(|next| next <= cx.now());
                if is_due {
                    cx.request_frame(window);
                }
                return cx.wake_at(next.filter(|_| !is_due));
            }
            for ask in asks {
                self.do_ask(cx, window, ask);
            }
            for wish in wishes {
                self.fulfill(cx, window, wish);
            }
        }
    }

    fn do_ask(&mut self, cx: &mut Shell, window: WindowId, ask: Ask) {
        match ask {
            Ask::Copy(text) => cx.write_clipboard(&text),
            Ask::Paste => self.waiting.push((cx.read_clipboard(), Waiting::Paste)),
            Ask::Cursor(cursor) => cx.set_cursor(window, keys::cursor(cursor)),
            Ask::TextInput(state) => {
                cx.set_text_input(window, state.as_ref().map(keys::text_input));
            }
            Ask::Open(url) => drop(cx.open_url(&url)),
        }
    }

    fn fulfill(&mut self, cx: &mut Shell, window: WindowId, wish: Wish) {
        match wish {
            Wish::Title(0, title) => cx.set_title(window, &title),
            Wish::Close(0) => self.close(cx),
            // Only the first window is shown.
            Wish::Title(..) | Wish::Close(_) => {}
            Wish::Open(url) => drop(cx.open_url(&url)),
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
                let request = cx.open_dialog(Some(window), dialog);
                self.waiting.push((request, Waiting::Files(id)));
            }
            Wish::Ask(id, Request::SaveAs(name, data)) => {
                let dialog = Dialog {
                    kind: DialogKind::Save,
                    name: name.to_string(),
                    ..Dialog::default()
                };
                let request = cx.open_dialog(Some(window), dialog);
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
            Waiting::Paste => {
                if let Some(text) = text {
                    shown.input(Input::Paste(text), now);
                }
            }
            Waiting::Files(id) => {
                shown.answer(id, Answer::Files(world::read_all(paths)), now);
            }
            Waiting::Save(id, data) => {
                let is_saved = paths.first().is_some_and(|path| {
                    let done = world::write(path, &data);
                    done.inspect_err(|why| tell::note(&format!("{}: {why}", path.display())))
                        .is_ok()
                });
                shown.answer(id, Answer::Agreed(is_saved), now);
            }
        }
    }

    fn close(&mut self, cx: &mut Shell) {
        if let Some(mut shown) = self.shown.take() {
            shown.end();
            // What the end of the program still wants.
            for wish in shown.wishes() {
                if let Wish::Copy(text) = wish {
                    cx.write_clipboard(&text);
                }
            }
        }
        if let Some(window) = self.window.take() {
            cx.close_window(window);
        }
        cx.quit();
    }

    /// Tells assistive programs what a frame has changed, if there are any.
    fn tell_changes(&mut self, cx: &mut Shell, window: WindowId) {
        if cx.accessibility_active(window)
            && let Some(shown) = &mut self.shown
            && let Some(update) = self.told.changes(shown, &self.show.what)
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

impl App for Window {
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
        let Some(shown) = self.shown.as_mut().filter(|_| self.window == Some(window)) else {
            return;
        };
        if event == Event::CloseRequested {
            return self.close(cx);
        }
        let now = cx.now();
        shown.pass(now);
        if shown.event(event, now) {
            cx.request_frame(window);
        }
        self.after(cx);
    }

    fn frame(&mut self, cx: &mut Shell, window: WindowId, mut target: Target<'_>) -> Damage {
        let Some(shown) = self.shown.as_mut().filter(|_| self.window == Some(window)) else {
            return Damage::NONE;
        };
        let frame = shown.frame(target.time);
        let changed = self.paint(&mut target, &frame);
        self.tell_changes(cx, window);
        if std::mem::take(&mut self.is_first) {
            let number = self.shown.as_ref().and_then(Shown::number);
            self.show.tell_shown(number);
        }
        self.after(cx);
        changed
    }

    fn accessibility(&mut self, _: &mut Shell, window: WindowId) -> Option<TreeUpdate> {
        let shown = self
            .shown
            .as_mut()
            .filter(|_| self.window == Some(window))?;
        self.told.all(shown, &self.show.what)
    }

    /// A time has come, a thread is ready, or there is another program.
    fn wake(&mut self, cx: &mut Shell) {
        if self.is_over.load(Ordering::Acquire) {
            return self.close(cx);
        }
        self.read_news(cx);
        if let (Some(window), Some(shown)) = (self.window, &mut self.shown) {
            shown.pass(cx.now());
            cx.request_frame(window);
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
            Notice::Dialog(request, paths) => self.answered(request, None, &paths, now),
            _ => {}
        }
        if let Some(window) = self.window {
            cx.request_frame(window);
        }
        self.after(cx);
    }
}

fn px_rect(r: IRect) -> PxRect {
    PxRect::new(r.left, r.top, r.width() as i32, r.height() as i32)
}
