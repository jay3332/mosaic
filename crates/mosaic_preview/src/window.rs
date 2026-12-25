//! The window of a preview.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Receiver;

use mosaic_interp::platform::{Answer, OperationId};
use mosaic_interp::{Look, Str};
use mosaic_paint::{IRect, Order, Renderer};
use mosaic_scene::{Ask, Frame, Input};
use mosaic_shell::{
    App, Damage, Dialog, DialogKind, Event, Notice, Options, PixelFormat, PxRect, RequestId, Shell,
    Shift, Target, WindowId,
};

use crate::preview::{Around, Preview};
use crate::source::{Bell, Loaded};
use crate::world::{self, Wish, World};
use crate::{keys, say};

/// What the answer of the system is for.
enum Waiting {
    /// The program reads the clipboard.
    Text(OperationId),
    /// Somebody pastes into a text field.
    Paste,
    Files(OperationId),
    Save(OperationId, Vec<u8>),
}

/// Languages that are written from right to left.
const RIGHT_TO_LEFT: [&str; 10] = ["ar", "ckb", "dv", "fa", "he", "iw", "ps", "ug", "ur", "yi"];

/// Shows a program, and each one that comes afterwards in its place.
pub struct Window {
    /// The program to begin with, until there is a window.
    first: Option<Loaded>,
    /// Others, when files have changed.
    programs: Receiver<Loaded>,
    bell: Bell,
    around: Around,
    /// Where the program keeps its things.
    data: Option<PathBuf>,
    shown: Option<(WindowId, Preview)>,
    waiting: Vec<(RequestId, Waiting)>,
    renderer: Renderer,
}

impl Window {
    pub fn new(
        first: Loaded,
        programs: Receiver<Loaded>,
        bell: Bell,
        around: Around,
        data: Option<PathBuf>,
    ) -> Self {
        Self {
            first: Some(first),
            programs,
            bell,
            around,
            data,
            shown: None,
            waiting: Vec::new(),
            renderer: Renderer::new(),
        }
    }

    /// Shows the window until it is closed.
    pub fn run(self) -> Result<(), mosaic_shell::Error> {
        let options = Options {
            id: "dev.mosaic.Preview".to_owned(),
            name: "Mosaic Preview".to_owned(),
            ..Options::default()
        };
        mosaic_shell::run(options, self)
    }

    fn open(&mut self, cx: &mut Shell, first: Loaded) -> Result<(), String> {
        let appearance = cx.appearance();
        self.around.look = look_of(cx);
        self.around.language.clone_from(&appearance.language);
        let (language, data) = (appearance.language, self.data.clone());
        let bell = self.bell.clone();
        let world = move || World::new(language.clone(), data.clone(), bell.clone());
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
                    done.inspect_err(|why| say(&format!("{}: {why}\n", path.display())))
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
        let _ = self.bell.set(cx.waker());
        let first = self.first.take().expect("this is called once");
        if let Err(why) = self.open(cx, first) {
            say(&format!("error: {why}\n"));
            cx.quit();
        }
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
        self.after(cx);
        changed
    }

    /// A time has come, a thread is ready, or there is another program.
    fn wake(&mut self, cx: &mut Shell) {
        let Some((window, preview)) = &mut self.shown else {
            return;
        };
        // Only the last one counts.
        if let Some(program) = self.programs.try_iter().last() {
            if let Err(wrong) = preview.load(program, cx.now()) {
                say(&format!("error: {wrong}\n"));
            }
            // What the system was asked for was for the scene before.
            self.waiting.clear();
            cx.set_text_input(*window, None);
            cx.set_cursor(*window, mosaic_shell::Cursor::Arrow);
            cx.set_title(*window, &preview.window().title);
        }
        preview.pass(cx.now());
        cx.request_frame(*window);
        self.after(cx);
    }

    fn notice(&mut self, cx: &mut Shell, notice: Notice) {
        match notice {
            Notice::Appearance => {
                if let Some((_, preview)) = &mut self.shown {
                    preview.set_look(look_of(cx));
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

fn look_of(cx: &Shell) -> Look {
    let now = cx.appearance();
    let first = now.language.split(['-', '_', '.']).next().unwrap_or("");
    Look {
        dark: now.dark,
        reduced_motion: now.reduced_motion,
        rtl: RIGHT_TO_LEFT.contains(&first),
        can_hover: now.can_hover,
    }
}
