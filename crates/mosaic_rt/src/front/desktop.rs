//! Running in a window of the desktop, or as the program of a phone, with `mosaic_shell`.

use mosaic_paint::{IRect, Order, Renderer};
use mosaic_scene::{Ask, Frame, Input, Point, Scene};
use mosaic_shell::{
    App, Damage, Dialog, DialogKind, Event, Metrics, Notice, Options, PixelFormat, PxRect,
    RequestId, Shell, Shift, Target, WindowId, WindowOptions,
};

use super::keys;
use super::title::Title;
use crate::abi::{self, c_text};
use crate::ops::{self, Answer, Arrival, Ticket, arrive, finish};
use crate::runtime::{at_work, with};
use crate::services::{self, Wish, files};
use crate::turns::{self, Appearance, Turns};

/// What the answer to a question to the system is for.
enum Waiting {
    /// `clipboard.read_text`
    Text(Ticket),
    /// A text field.
    Paste,
    Files(Ticket),
    Save(Ticket, Vec<u8>),
}

/// The program with its window.
struct Program {
    app: &'static abi::App,
    window: Option<WindowId>,
    is_open: bool,
    turns: Turns,
    renderer: Renderer,
    /// The last frame is in the memory of the window, and not on a surface of the graphics processor.
    was_painted: bool,
    #[cfg(feature = "gpu")]
    graphics: mosaic_shell::gpu::Graphics,
    waiting: Vec<(RequestId, Waiting)>,
    /// When the scene wants its next frame.
    next: Option<f64>,
    /// The text of the field that has the focus, as input methods were told.
    field: String,
    title: Title,
    #[cfg(feature = "accessibility")]
    name: Named,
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
        right_to_left: turns::is_rtl(&now.language),
    }
}

/// The options of the first window of the app.
fn window_options(app: &'static abi::App) -> WindowOptions {
    let mut options = WindowOptions {
        title: super::title_of(app).to_owned(),
        ..WindowOptions::default()
    };
    let Some(window) = turns::app_windows(app).first() else {
        return options;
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
    /// Opens the scene, once the size of the window is known.
    fn open(&mut self, cx: &mut Shell, metrics: &Metrics) {
        self.is_open = true;
        turns::open(
            0,
            super::new_scene(),
            keys::resize(metrics),
            appearance_of(cx),
        );
    }

    /// Does what the program and its scene want from the system, and plans what comes next.
    fn after(&mut self, cx: &mut Shell) {
        loop {
            for wish in services::wishes() {
                self.fulfill(cx, wish);
            }
            let Some(window) = self.window.filter(|_| self.is_open) else {
                return;
            };
            for ask in at_work(0, Scene::take_asks) {
                self.answer(cx, window, ask);
            }
            if with(|rt| rt.wishes.is_empty()) {
                break;
            }
        }
        let Some(window) = self.window else {
            return;
        };
        let now = cx.now();
        let is_due = self.next.is_some_and(|next| next <= now);
        if self.turns.have_passed() || turns::waits_for_frame() || is_due {
            cx.request_frame(window);
        }
        let later = [self.next.filter(|_| !is_due), turns::timer_at()];
        let next = later.into_iter().flatten().reduce(f64::min);
        cx.wake_at(next);
    }

    fn answer(&mut self, cx: &mut Shell, window: WindowId, ask: Ask) {
        match ask {
            Ask::Copy(text) => cx.write_clipboard(&text),
            Ask::Paste => {
                let request = cx.read_clipboard();
                self.waiting.push((request, Waiting::Paste));
            }
            Ask::Cursor(cursor) => cx.set_cursor(window, keys::cursor(cursor)),
            Ask::TextInput(None) => {
                self.field.clear();
                cx.set_text_input(window, None);
            }
            Ask::TextInput(Some(state)) => {
                let field = keys::text_input(&state);
                self.field.clone_from(&field.text);
                cx.set_text_input(window, Some(field));
            }
            Ask::Open(url) => {
                cx.open_url(&url);
            }
        }
    }

    fn fulfill(&mut self, cx: &mut Shell, wish: Wish) {
        match wish {
            Wish::Title(title) => {
                if let Some(window) = self.window {
                    cx.set_title(window, &title);
                    #[cfg(feature = "accessibility")]
                    self.rename(cx, window, title);
                }
            }
            Wish::Close => self.close(cx),
            Wish::OpenUrl(url) => {
                cx.open_url(&url);
            }
            Wish::Copy { ticket, text } => {
                cx.write_clipboard(&text);
                finish(ticket, &Answer::Done(true));
            }
            Wish::Paste(ticket) => {
                let request = cx.read_clipboard();
                self.waiting.push((request, Waiting::Text(ticket)));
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
                    self.window,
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
                self.waiting.push((request, Waiting::Files(ticket)));
            }
            Wish::SaveAs { ticket, name, data } => {
                let request = cx.open_dialog(
                    self.window,
                    Dialog {
                        kind: DialogKind::Save,
                        name,
                        ..Dialog::default()
                    },
                );
                self.waiting.push((request, Waiting::Save(ticket, data)));
            }
            Wish::AskToNotify(ticket) => super::ask_to_notify(ticket),
            Wish::Notify {
                ticket,
                title,
                text,
            } => super::notify(ticket, title, text),
            Wish::Share {
                ticket,
                text,
                title,
                url,
            } => {
                let is_shared = services::tell::share(&title, &text, &url);
                if !is_shared {
                    cx.write_clipboard(&services::shared_text(&text, &url));
                }
                finish(ticket, &Answer::Done(true));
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
        let Some(at) = self.waiting.iter().position(|(other, _)| *other == request) else {
            return;
        };
        match self.waiting.swap_remove(at).1 {
            Waiting::Text(ticket) => finish(ticket, &Answer::Text(text)),
            Waiting::Paste => {
                if let Some(text) = text {
                    turns::input(0, Input::Paste(mosaic_scene::Str::new(&text)));
                }
            }
            Waiting::Files(ticket) => ops::work("files", move || {
                arrive(Arrival::Answer(
                    ticket,
                    Answer::Files(files::read_all(&paths)),
                ));
            }),
            Waiting::Save(ticket, data) => match paths.into_iter().next() {
                None => finish(ticket, &Answer::Done(false)),
                Some(path) => ops::work("files", move || {
                    let done = files::replace(&path, &data)
                        .inspect_err(|why| {
                            let line = format!("{}: {why}", path.display());
                            crate::stop::warn("files.not_saved", &line);
                        })
                        .is_ok();
                    arrive(Arrival::Answer(ticket, Answer::Done(done)));
                }),
            },
        }
    }

    fn close(&mut self, cx: &mut Shell) {
        if std::mem::replace(&mut self.is_open, false) {
            turns::end();
            // What the end of the program still wants, such as text for the clipboard.
            for wish in services::wishes() {
                if !matches!(wish, Wish::Close) {
                    self.fulfill(cx, wish);
                }
            }
        }
        if let Some(window) = self.window.take() {
            #[cfg(feature = "gpu")]
            self.graphics.close(window);
            cx.close_window(window);
        }
        cx.quit();
    }

    fn input(&mut self, cx: &mut Shell, input: Input) -> bool {
        let used = turns::input(0, input);
        if let Some(window) = self.window {
            cx.request_frame(window);
        }
        used
    }

    fn paint(
        &mut self,
        cx: &mut Shell,
        window: WindowId,
        target: &mut Target<'_>,
        frame: &Frame,
    ) -> Damage {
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
        let _ = (&cx, window);
        #[cfg(feature = "gpu")]
        if target.pixels.is_empty() {
            self.was_painted = false;
            return at_work(0, |scene| {
                self.graphics
                    .paint(cx, window, target, &changed, &mut |canvas| {
                        use mosaic_paint::Painter;
                        let area = canvas.clip_bounds();
                        scene.paint(canvas, area);
                    })
            });
        }
        let follows = std::mem::replace(&mut self.was_painted, true);
        let mut areas = &frame.damage[..];
        let all = [IRect::new(0, 0, target.width as i32, target.height as i32)];
        if !(follows && target.follow(&shifts, &painted)) {
            target.pixels.fill(0);
            areas = &all;
            changed = Damage::ALL;
        }
        if let Some(mut pixels) = pixels_of(target) {
            at_work(0, |scene| {
                for &area in areas {
                    let pixels = pixels.reborrow();
                    scene.paint(&mut self.renderer.paint(pixels, area), area);
                }
            });
        }
        changed
    }
}

impl App for Program {
    fn start(&mut self, cx: &mut Shell) {
        let waker = cx.waker();
        ops::set_waker(move || waker.wake());
        let options = window_options(self.app);
        #[cfg(feature = "accessibility")]
        self.name.title.clone_from(&options.title);
        #[cfg(feature = "gpu")]
        let opened = self.graphics.open_window(cx, options);
        #[cfg(not(feature = "gpu"))]
        let opened = cx.open_window(options);
        match opened {
            Ok(window) => {
                self.window = Some(window);
                super::begin(self.app, cx.appearance().language);
                turns::pass_time(cx.now());
            }
            Err(error) => {
                *self.failed.borrow_mut() = Some(error.to_string());
                cx.quit();
            }
        }
    }

    fn event(&mut self, cx: &mut Shell, window: WindowId, event: Event) {
        if self.window != Some(window) {
            return;
        }
        turns::pass_time(cx.now());
        if let Event::Resized(metrics) = &event
            && !self.is_open
        {
            self.open(cx, metrics);
            cx.request_frame(window);
            return self.after(cx);
        }
        if !self.is_open {
            if event == Event::CloseRequested {
                self.close(cx);
            }
            return;
        }
        match event {
            Event::Resized(metrics) => {
                self.input(cx, keys::resize(&metrics));
            }
            Event::Focus(on) => {
                self.input(cx, Input::WindowFocus(on));
            }
            Event::CloseRequested => return self.close(cx),
            Event::Pointer(pointer) => {
                if let Some(input) = keys::pointer(&pointer) {
                    self.input(cx, input);
                }
            }
            Event::Wheel(wheel) => {
                self.input(cx, keys::wheel(&wheel));
            }
            Event::Key(key) => {
                if let Some((input, typed)) = keys::key(&key) {
                    let used = self.input(cx, input);
                    if let Some(typed) = typed.filter(|_| !used) {
                        self.input(cx, typed);
                    }
                    if !used
                        && key.named == mosaic_shell::NamedKey::Back
                        && cfg!(target_os = "android")
                    {
                        return self.close(cx);
                    }
                }
            }
            Event::Ime(event) => {
                for input in keys::ime(&event, &self.field) {
                    self.input(cx, input);
                }
            }
            Event::Drop(drop) => {
                let point = |p: mosaic_shell::Point| Point::new(p.x, p.y);
                match drop {
                    mosaic_shell::Drop::Over(position) => {
                        self.input(cx, Input::DragOver(Some(point(position))));
                    }
                    mosaic_shell::Drop::Left => {
                        self.input(cx, Input::DragOver(None));
                    }
                    mosaic_shell::Drop::Dropped {
                        position,
                        files,
                        text,
                    } => ops::work("files", move || {
                        let files = files::read_all(&files);
                        arrive(Arrival::Drop(point(position), files, text));
                    }),
                }
            }
            #[cfg(feature = "accessibility")]
            Event::Accessibility(request) => {
                let inputs = at_work(0, |scene| scene.accesskit_input(&request));
                for input in inputs {
                    self.input(cx, input);
                }
            }
            Event::Moved(_) | Event::State(_) | Event::Modifiers(_) => {}
        }
        self.after(cx);
    }

    fn frame(&mut self, cx: &mut Shell, window: WindowId, mut target: Target<'_>) -> Damage {
        if !self.is_open {
            if self.window != Some(window) {
                return Damage::NONE;
            }
            turns::pass_time(cx.now());
            self.open(cx, &cx.metrics(window));
        }
        turns::arrivals();
        let time = target.time;
        let frame = turns::frame(0, time);
        let damage = self.paint(cx, window, &mut target, &frame);
        #[cfg(feature = "accessibility")]
        self.tell_changes(cx, window);
        // One that isn't later is wanted with the next picture.
        let now = cx.now();
        self.next = frame.next.map(|next| if next <= time { now } else { next });
        self.after(cx);
        if self.once {
            self.close(cx);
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
        if !self.is_open {
            return;
        }
        turns::pass_time(cx.now());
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
            Notice::Open(_) | Notice::Resumed => {}
        }
        if let Some(window) = self.window {
            cx.request_frame(window);
        }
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
            && self.window == Some(window)
            && cfg!(all(unix, not(target_vendor = "apple")))
        {
            turns::pass_time(cx.now());
            self.open(cx, &cx.metrics(window));
            cx.request_frame(window);
        }
        self.is_open
            .then(|| self.name.put_into(at_work(0, Scene::accesskit_tree)))
    }
}

#[cfg(feature = "accessibility")]
impl Program {
    /// Tells assistive programs what this frame has changed.
    fn tell_changes(&mut self, cx: &mut Shell, window: WindowId) {
        if cx.accessibility_active(window)
            && let Some(update) = at_work(0, Scene::accesskit_update)
        {
            cx.update_accessibility(window, || self.name.put_into(update));
        }
    }

    fn rename(&mut self, cx: &mut Shell, window: WindowId, title: String) {
        self.name.title = title;
        cx.update_accessibility(window, || {
            self.name.put_into(at_work(0, Scene::accesskit_tree))
        });
    }
}

/// The title of the window, which the scene doesn't know: assistive programs read it as the name of the outermost element.
#[cfg(feature = "accessibility")]
#[derive(Default)]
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
        // The drivers alone need more memory than such a program.
        _ if app.optimize == super::MEMORY => Choice::Cpu,
        _ => Choice::Best,
    }
}

/// Runs the program in a window. If that isn't possible, it hasn't started.
pub(super) fn run(app: &'static abi::App) -> Result<(), String> {
    // SAFETY: the program has C strings there.
    let (id, name) = unsafe { (c_text(app.id), c_text(app.name)) };
    let options = Options {
        id: id.to_owned(),
        name: name.to_owned(),
        ..Options::default()
    };
    let failed = std::rc::Rc::default();
    let program = Program {
        app,
        window: None,
        is_open: false,
        turns: Turns::new(),
        renderer: Renderer::new(),
        was_painted: false,
        #[cfg(feature = "gpu")]
        graphics: mosaic_shell::gpu::Graphics::new(choice(app)),
        waiting: Vec::new(),
        next: None,
        field: String::new(),
        title: Title::default(),
        #[cfg(feature = "accessibility")]
        name: Named::default(),
        once: super::var("MOSAIC_ONCE").is_some(),
        failed: std::rc::Rc::clone(&failed),
    };
    let result = mosaic_shell::run(options, program);
    match failed.take() {
        Some(why) => Err(why),
        None => result.map_err(|error| error.to_string()),
    }
}
