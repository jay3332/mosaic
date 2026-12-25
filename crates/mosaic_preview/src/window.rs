//! The window of a preview.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Receiver;

use mosaic_interp::platform::{Answer, OperationId};
use mosaic_interp::{Look, Str};
use mosaic_paint::{IRect, Order, Renderer};
use mosaic_scene::{Ask, Frame, Input, Size};
use mosaic_shell::{
    App, Damage, Dialog, DialogKind, Event, Notice, Options, PixelFormat, PxRect, RequestId, Shell,
    Shift, Target, WindowId,
};

use mosaic_text::FontDb;
use mosaic_tools::{Exit, Failure};

use crate::preview::{Around, Preview};
use crate::source::{self, Bell, Loaded, News, Source};
use crate::world::{self, Wish, World};
use crate::{Show, fonts, keys, tell};

/// What the answer of the system is for.
enum Waiting {
    /// The program reads the clipboard.
    Text(OperationId),
    /// Somebody pastes into a text field.
    Paste,
    Files(OperationId),
    Save(OperationId, Vec<u8>),
}

/// Whether there is a display for windows here.
pub fn is_possible() -> bool {
    let is_set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    !cfg!(all(unix, not(target_vendor = "apple")))
        || ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY"]
            .into_iter()
            .any(is_set)
}

/// Shows a program in a window until somebody closes it.
pub fn run(show: Show, source: Source) -> Result<Exit, Failure> {
    let options = Options {
        id: "dev.mosaic.Run".to_owned(),
        name: show.what.clone(),
        // The first window comes when there is something to show.
        keep_running: true,
    };
    let (news, bell) = source::load(source, true);
    let window = Window::new(show, news, bell);
    mosaic_shell::run(options, window).map_err(|why| {
        Failure::tool(format!("the window can't be shown: {why}"))
            .hint("With `--target terminal`, the program runs in this terminal.")
    })?;
    Ok(Exit::Fine)
}

/// Shows a program, and each one that comes afterwards in its place.
struct Window {
    show: Show,
    /// The program, and others when files have changed.
    news: Receiver<News>,
    bell: Bell,
    around: Around,
    shown: Option<(WindowId, Preview)>,
    waiting: Vec<(RequestId, Waiting)>,
    renderer: Renderer,
    /// Nobody has seen anything yet.
    is_first: bool,
}

impl Window {
    fn new(show: Show, news: Receiver<News>, bell: Bell) -> Self {
        let size = show.run.around.size;
        let around = Around {
            look: Look::default(),
            fonts: Rc::new(FontDb::system),
            props: show.run.around.props.clone(),
            size: size.map(|size| Size::new(size.width, size.height.unwrap_or(size.width))),
            still: false,
        };
        Self {
            show,
            news,
            bell,
            around,
            shown: None,
            waiting: Vec::new(),
            renderer: Renderer::new(),
            is_first: true,
        }
    }

    fn open(&mut self, cx: &mut Shell, first: Loaded) -> Result<(), String> {
        let language = self.show.language(&cx.appearance().language);
        self.around.look = self.look(cx);
        let locale = language.clone();
        self.around.fonts = Rc::new(move || {
            let mut fonts = FontDb::system();
            fonts.set_loader(fonts::load);
            fonts.set_locale(&locale);
            fonts
        });
        let (data, bell) = (self.show.data.clone(), self.bell.clone());
        let world = move || {
            let name = std::env::consts::OS;
            World::new(name, language.clone(), data.clone(), bell.clone())
        };
        let around = self.around.clone();
        let mut preview = Preview::start(first, around, Rc::new(world), cx.now())
            .map_err(|wrong| wrong.to_string())?;
        let window = cx
            .open_window(preview.window())
            .map_err(|error| error.to_string())?;
        preview.event(Event::Resized(cx.metrics(window)));
        self.shown = Some((window, preview));
        cx.request_frame(window);
        Ok(())
    }

    /// Shows what has come of the files since the last time.
    fn read_news(&mut self, cx: &mut Shell) {
        // Only the last one counts.
        let last = self.news.try_iter().last();
        let Some(News::Program(program)) = last else {
            return;
        };
        let Some((window, preview)) = &mut self.shown else {
            if let Err(why) = self.open(cx, *program) {
                tell::failed(&Failure::tool(why));
                cx.quit();
            }
            return;
        };
        if let Err(wrong) = preview.load(*program, cx.now()) {
            tell::failed(&Failure::usage(wrong.to_string()));
        }
        // What the system was asked for was for the scene before.
        self.waiting.clear();
        cx.set_text_input(*window, None);
        cx.set_cursor(*window, mosaic_shell::Cursor::Arrow);
        cx.set_title(*window, &preview.window().title);
    }

    fn look(&self, cx: &Shell) -> Look {
        let now = cx.appearance();
        self.show.look(now.dark, now.reduced_motion, &now.language)
    }

    /// Does what the program and its scene want from the system, and plans what comes next.
    fn after(&mut self, cx: &mut Shell) {
        while let Some((window, preview)) = &mut self.shown {
            let window = *window;
            let (wishes, asks) = (preview.wishes(), preview.asks());
            if wishes.is_empty() && asks.is_empty() {
                let next = preview.next();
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
            Wish::Title(title) => cx.set_title(window, &title),
            Wish::Close => self.close(cx),
            Wish::Open(url) => drop(cx.open_url(&url)),
            Wish::Copy(text) => cx.write_clipboard(&text),
            Wish::Paste(id) => self.waiting.push((cx.read_clipboard(), Waiting::Text(id))),
            Wish::Choose { id, types, many } => {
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
            Wish::SaveAs { id, name, data } => {
                let dialog = Dialog {
                    kind: DialogKind::Save,
                    name,
                    ..Dialog::default()
                };
                let request = cx.open_dialog(Some(window), dialog);
                self.waiting.push((request, Waiting::Save(id, data)));
            }
        }
    }

    /// The system has answered.
    fn answered(&mut self, request: RequestId, text: Option<String>, paths: &[PathBuf]) {
        let at = self.waiting.iter().position(|(other, _)| *other == request);
        let (Some(at), Some((_, preview))) = (at, &mut self.shown) else {
            return;
        };
        let text = text.map(|text| Str::new(&text));
        match self.waiting.swap_remove(at).1 {
            Waiting::Text(id) => preview.answer(id, Answer::Text(text)),
            Waiting::Paste => {
                if let Some(text) = text {
                    preview.input(Input::Paste(text));
                }
            }
            Waiting::Files(id) => preview.answer(id, Answer::Files(World::read_all(paths))),
            Waiting::Save(id, data) => {
                let is_saved = paths.first().is_some_and(|path| {
                    let done = world::write(path, &data);
                    done.inspect_err(|why| tell::note(&format!("{}: {why}", path.display())))
                        .is_ok()
                });
                preview.answer(id, Answer::Agreed(is_saved));
            }
        }
    }

    fn close(&mut self, cx: &mut Shell) {
        if let Some((window, mut preview)) = self.shown.take() {
            preview.end();
            // What the end of the program still wants.
            for wish in preview.wishes() {
                if let Wish::Copy(text) = wish {
                    cx.write_clipboard(&text);
                }
            }
            cx.close_window(window);
        }
        cx.quit();
    }

    /// Paints what a frame has changed.
    fn paint(&mut self, target: &mut Target<'_>, frame: &Frame) -> Damage {
        let Some((_, preview)) = &mut self.shown else {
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
                preview.paint(&mut painter, area);
            }
        }
        changed
    }
}

impl App for Window {
    fn start(&mut self, cx: &mut Shell) {
        let waker = cx.waker();
        let _ = self.bell.set(Box::new(move || waker.wake()));
        // Something may have come before there was a bell.
        self.read_news(cx);
    }

    fn event(&mut self, cx: &mut Shell, window: WindowId, event: Event) {
        let Some((_, preview)) = self.shown.as_mut().filter(|(shown, _)| *shown == window) else {
            return;
        };
        if event == Event::CloseRequested {
            return self.close(cx);
        }
        preview.pass(cx.now());
        if preview.event(event) {
            cx.request_frame(window);
        }
        self.after(cx);
    }

    fn frame(&mut self, cx: &mut Shell, window: WindowId, mut target: Target<'_>) -> Damage {
        let Some((_, preview)) = self.shown.as_mut().filter(|(shown, _)| *shown == window) else {
            return Damage::NONE;
        };
        let frame = preview.frame(target.time);
        let changed = self.paint(&mut target, &frame);
        if std::mem::take(&mut self.is_first) {
            self.show.tell_shown();
        }
        self.after(cx);
        changed
    }

    /// A time has come, a thread is ready, or there is another program.
    fn wake(&mut self, cx: &mut Shell) {
        self.read_news(cx);
        let Some((window, preview)) = &mut self.shown else {
            return;
        };
        preview.pass(cx.now());
        cx.request_frame(*window);
        self.after(cx);
    }

    fn notice(&mut self, cx: &mut Shell, notice: Notice) {
        match notice {
            Notice::Appearance => {
                let look = self.look(cx);
                if let Some((_, preview)) = &mut self.shown {
                    preview.set_look(look);
                }
            }
            Notice::Clipboard(request, text) => self.answered(request, text, &[]),
            Notice::Dialog(request, paths) => self.answered(request, None, &paths),
            _ => {}
        }
        if let Some((window, _)) = &self.shown {
            cx.request_frame(*window);
        }
        self.after(cx);
    }
}

fn px_rect(r: IRect) -> PxRect {
    PxRect::new(r.left, r.top, r.width() as i32, r.height() as i32)
}
