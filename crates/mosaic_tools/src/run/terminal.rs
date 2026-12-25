//! Running in this terminal.

use std::collections::HashMap;
use std::io::{self, IsTerminal};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mosaic_base::json::Json;
use mosaic_base::{SourceMap, obj};
use mosaic_interp::platform::{self, OperationId, Request};
use mosaic_interp::{Code, Look, Options, Runtime, Value};
use mosaic_ir::Program;
use mosaic_locale::Locale;
use mosaic_paint::IRect;
use mosaic_scene::{Ask, Input, NamedKey, Point, Size, Str};
use mosaic_text::{Cells, FontDb};
use mosaic_tui::{App, CELL_HEIGHT, CELL_WIDTH, Event, Notice, RequestId, Shell, Target};

use super::sheet::{Hint, Sheet};
use super::source::{Changes, Made, Trouble, make};
use super::system::{Around, Desk, System, Wish, folder_for};
use super::watchdog::Watchdog;
use crate::answer::{Answer, Exit, Failure};
use crate::style::{Style, printable};
use crate::workspace::Workspace;

/// How long the program may be busy with one thing. In a terminal, nothing else can stop it.
const PATIENCE: Duration = Duration::from_secs(10);
/// What the interpreter may use of the stack, and what the thread has: enough for the deepest of programs.
const STACK_LIMIT: usize = 32 << 20;
const STACK: usize = 64 << 20;
/// So many lines are kept for the end.
const MOST_PRINTED: usize = 10_000;

/// What is left of a program that has ended.
#[derive(Debug, Default)]
pub struct Ended {
    /// What it has printed and nobody has seen, line by line.
    pub printed: Vec<String>,
    /// Why there was nothing to run, or why it has stopped.
    pub troubles: Vec<Trouble>,
    /// The files, for saying where that is.
    pub sources: SourceMap,
}

impl Answer for Ended {
    fn text(&self, style: Style) -> String {
        let mut out = String::new();
        for line in &self.printed {
            out.push_str(&printable(line));
            out.push('\n');
        }
        for (at, trouble) in self.troubles.iter().enumerate() {
            if at > 0 || !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&trouble.text(&self.sources, style));
        }
        out
    }

    fn json(&self) -> Json {
        let printed = self.printed.iter().map(|line| line.as_str().into());
        let troubles = self.troubles.iter().map(|t| t.json(&self.sources));
        obj! {
            "ok" => self.troubles.is_empty(),
            "printed" => Json::Arr(printed.collect()),
            "diagnostics" => Json::Arr(troubles.collect()),
        }
    }

    fn exit(&self) -> Exit {
        if self.troubles.is_empty() {
            Exit::Fine
        } else {
            Exit::Problem
        }
    }
}

/// Runs the program of a package in this terminal until somebody ends it, and follows the changes of its files. When this isn't a terminal,
/// it only writes the first picture as text.
pub fn in_terminal(workspace: Workspace) -> Result<Ended, Failure> {
    let run = move || {
        let made = make(&workspace);
        let is_shown = io::stdin().is_terminal() && io::stdout().is_terminal();
        if !is_shown && let Err(troubles) = made.program {
            return Ok(Ended {
                troubles,
                sources: made.sources,
                ..Ended::default()
            });
        }
        let mut host = Host::new(workspace, made, is_shown)?;
        let options = mosaic_tui::Options::default();
        mosaic_tui::run(options, &mut host).map(|()| host.end())
    };
    // The interpreter calls itself for each view in a view, and the first thread has little room on some systems.
    let thread = std::thread::Builder::new().name("program".into());
    let ended = thread
        .stack_size(STACK)
        .spawn(run)
        .map(std::thread::JoinHandle::join);
    match ended {
        Ok(Ok(Ok(ended))) => Ok(ended),
        Ok(Ok(Err(why))) | Err(why) => Err(Failure::tool(format!(
            "the program can't be shown in this terminal: {why}"
        ))),
        // It has told already.
        Ok(Err(panic)) => std::panic::resume_unwind(panic),
    }
}

/// Something that lies over the program.
struct Over {
    sheet: Sheet,
    troubles: Vec<Trouble>,
    /// Has to be painted.
    is_new: bool,
}

/// The clocks that this place had when they were looked at last.
struct Clocks {
    /// Now and in half a year, so that a place without summer time is another one.
    moments: [f64; 2],
    offsets: [f64; 2],
    /// When to look again.
    next: f64,
}

struct Host {
    /// Until it starts.
    first: Option<(Workspace, Made)>,
    is_shown: bool,
    watchdog: Watchdog,
    changes: Option<(Changes, Receiver<Made>)>,
    /// The last program that could be made, for starting it again.
    program: Option<Rc<Program>>,
    assets: HashMap<String, PathBuf>,
    sources: SourceMap,
    runtime: Option<Runtime>,
    desk: Desk,
    /// Changes with the terminal.
    fonts: Rc<dyn Fn() -> FontDb>,
    /// The last [`Input::Resize`].
    size: Input,
    /// All has to be painted, whatever a frame says.
    is_stale: bool,
    /// When the scene wants its next frame.
    next_frame: Option<f64>,
    over: Option<Over>,
    /// Requests for the clipboard, with the operation that waits for it. The others are for a text field.
    pastes: Vec<(RequestId, Option<OperationId>)>,
    printed: Vec<String>,
    title: Option<String>,
    /// Where the text field with the focus has its caret.
    caret: Option<(Point, Size)>,
    clocks: Option<Clocks>,
}

/// Makes fonts for scenes in this terminal.
fn fonts_of(cx: &Shell) -> Rc<dyn Fn() -> FontDb> {
    let cells = Cells {
        width: CELL_WIDTH,
        height: CELL_HEIGHT,
        joins: cx.capabilities().joins,
    };
    Rc::new(move || FontDb::cells(cells))
}

fn look_of(cx: &Shell) -> Look {
    let now = cx.appearance();
    Look {
        dark: now.dark,
        reduced_motion: now.reduced_motion,
        rtl: Locale::new("", &now.language).is_right_to_left(),
        can_hover: false,
    }
}

impl Host {
    fn new(workspace: Workspace, made: Made, is_shown: bool) -> io::Result<Self> {
        Ok(Self {
            first: Some((workspace, made)),
            is_shown,
            watchdog: Watchdog::new(PATIENCE)?,
            changes: None,
            program: None,
            assets: HashMap::new(),
            sources: SourceMap::default(),
            runtime: None,
            desk: Desk::default(),
            fonts: Rc::new(FontDb::new),
            size: Input::Resize {
                size: Size::default(),
                scale: 1.0,
                insets: [0.0; 4],
            },
            is_stale: true,
            next_frame: None,
            over: None,
            pastes: Vec::new(),
            printed: Vec::new(),
            title: None,
            caret: None,
            clocks: None,
        })
    }

    /// What is left when all is over.
    fn end(mut self) -> Ended {
        self.close();
        self.listen();
        Ended {
            printed: self.printed,
            troubles: self.over.map(|over| over.troubles).unwrap_or_default(),
            sources: self.sources,
        }
    }

    /// Starts the last program from its beginning.
    fn begin(&mut self, cx: &mut Shell) {
        self.close();
        let Some(program) = self.program.clone() else {
            return;
        };
        let waker = cx.waker();
        self.desk = Desk::new(self.assets.clone());
        let around = Around {
            name: "terminal",
            language: cx.appearance().language.clone(),
            utc_offset: mosaic_tui::utc_offset,
            folder: folder_for(&program),
            ago: cx.now(),
            wake: Arc::new(move || waker.wake()),
        };
        let system = System::new(around, &program, self.desk.clone());
        let sources = self.sources.clone();
        let options = Options {
            places: Some(Rc::new(move |span| sources.locate(span))),
            fonts: self.fonts.clone(),
            cancel: self.watchdog.leash(),
            stack_limit: STACK_LIMIT,
            look: look_of(cx),
            ..Options::default()
        };
        let mut runtime = Runtime::new(program, Box::new(system), options);
        let size = self.size.clone();
        self.watchdog.during(|| {
            if self.changes.is_some() {
                runtime.expect_changes();
            }
            runtime.start(None, cx.now());
            if runtime.windows().any(|window| window == 0) {
                runtime.input(0, size);
            }
        });
        self.runtime = Some(runtime);
        self.over = None;
        self.is_stale = true;
        self.show_title(cx);
    }

    fn show_title(&mut self, cx: &mut Shell) {
        let Some(runtime) = &mut self.runtime else {
            return;
        };
        let of_window = runtime.windows().any(|window| window == 0);
        let info = of_window.then(|| runtime.window_info(0));
        let title = info.and_then(Result::ok).and_then(|info| {
            info.args.into_iter().find_map(|(name, value)| match value {
                Value::Str(title) if name.as_str() == "title" => Some(title.to_string()),
                _ => None,
            })
        });
        let app = self
            .program
            .as_ref()
            .and_then(|program| program.app.as_ref());
        let title = title.or_else(|| app.map(|app| app.name.to_string()));
        if title != self.title {
            cx.set_title(title.as_deref().unwrap_or("Mosaic"));
            self.title = title;
        }
    }

    /// Ends the program, with all that it still wants to do.
    fn close(&mut self) {
        if let Some(mut runtime) = self.runtime.take() {
            self.watchdog.during(|| runtime.end());
            self.keep_warnings(&mut runtime);
        }
    }

    fn keep_warnings(&mut self, runtime: &mut Runtime) {
        for warning in runtime.warnings() {
            let at = self.sources.locate(warning.span);
            let line = format!("mosaic: {at}: {}", warning.message);
            if !self.printed.contains(&line) {
                self.printed.push(line);
            }
        }
    }

    /// Takes what the program has printed. If nobody would see the program through it, it goes out at once.
    fn listen(&mut self) {
        let lines = self.desk.printed();
        if lines.is_empty() {
            return;
        }
        if self.is_shown && io::stderr().is_terminal() {
            self.printed.extend(lines);
            let more = self.printed.len().saturating_sub(MOST_PRINTED);
            self.printed.drain(..more);
        } else {
            lines.iter().for_each(|line| eprintln!("{line}"));
        }
    }

    /// Goes on with what came out of a change.
    fn change(&mut self, cx: &mut Shell, made: Made) {
        self.sources = made.sources;
        self.assets = made.assets;
        let program = match made.program {
            Ok(program) => Rc::new(program),
            Err(troubles) => return self.tell(cx, troubles),
        };
        self.program = Some(program.clone());
        let Some(runtime) = &mut self.runtime else {
            return self.begin(cx);
        };
        self.desk.go_on(self.assets.clone());
        let size = self.size.clone();
        self.watchdog
            .during(|| runtime.change_program(program, &mut |_| size.clone()));
        self.over = None;
        self.is_stale = true;
        self.show_title(cx);
        if !runtime_has_window(self.runtime.as_ref()) {
            // Its window has another place in the app now.
            self.begin(cx);
        }
    }

    /// Shows what is wrong.
    fn tell(&mut self, cx: &mut Shell, troubles: Vec<Trouble>) {
        let hint = match &self.runtime {
            None => Hint::Nothing,
            Some(runtime) if runtime.stopped().is_some() => Hint::Stopped,
            Some(_) => Hint::Runs,
        };
        let width = self.window().width;
        let mut sheet = Sheet::new((self.fonts)(), look_of(cx), &troubles, hint, width);
        sheet.input(self.size.clone());
        self.over = Some(Over {
            sheet,
            troubles,
            is_new: true,
        });
        self.is_stale = true;
        cx.request_frame();
    }

    /// The size of the window in px.
    fn window(&self) -> Size {
        match self.size {
            Input::Resize { size, .. } => size,
            _ => Size::default(),
        }
    }

    fn is_stopped(&self) -> bool {
        self.runtime
            .as_ref()
            .is_none_or(|runtime| runtime.stopped().is_some())
    }

    /// Does something with the program that is running.
    fn with<R>(&mut self, work: impl FnOnce(&mut Runtime) -> R) -> Option<R> {
        let runtime = self.runtime.as_mut()?;
        Some(self.watchdog.during(|| work(runtime)))
    }

    /// Gives the program what has arrived for it.
    fn arrivals(&mut self) {
        self.with(|runtime| {
            while let Some((id, answer)) = runtime.platform().finished() {
                runtime.finished(id, answer);
            }
        });
        let pictures = self.desk.pictures();
        self.with(|runtime| {
            for (image, picture) in pictures {
                runtime.set_picture(image, picture);
            }
        });
    }

    /// Tells the program when this place has other clocks, as after a journey. While anything happens, it looks once in a second.
    fn follow_clocks(&mut self, now: f64) {
        const HALF_A_YEAR: f64 = 182.0 * 86_400_000.0;
        if self.clocks.as_ref().is_some_and(|clocks| now < clocks.next) {
            return;
        }
        let moments = self.clocks.as_ref().map_or_else(
            || {
                let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH);
                let now = since_1970.unwrap_or_default().as_secs_f64() * 1000.0;
                [now, now + HALF_A_YEAR]
            },
            |clocks| clocks.moments,
        );
        let offsets = moments.map(mosaic_tui::utc_offset);
        let before = self.clocks.replace(Clocks {
            moments,
            offsets,
            next: now + 1000.0,
        });
        if before.is_some_and(|clocks| clocks.offsets != offsets) {
            self.with(Runtime::travelled);
        }
    }

    /// Does what the program and its scene want, and plans what comes next.
    fn after(&mut self, cx: &mut Shell) {
        self.follow_clocks(cx.now());
        loop {
            let wishes = self.desk.wishes();
            let is_quiet = wishes.is_empty();
            wishes.into_iter().for_each(|wish| self.fulfill(cx, wish));
            if is_quiet {
                break;
            }
        }
        self.listen();
        if !runtime_has_window(self.runtime.as_ref()) {
            return;
        }
        let Some(runtime) = &mut self.runtime else {
            return;
        };
        let asks = runtime.window_scene(0).take_asks();
        for ask in &asks {
            if let Ask::TextInput(field) = ask {
                self.caret = field.as_ref().map(|field| field.caret);
            }
        }
        if let Some(request) = cx.answer(asks) {
            self.pastes.push((request, None));
        }
        let is_hidden = |at: Point| {
            let over = self.over.as_ref();
            over.is_some_and(|over| over.sheet.hint == Hint::Stopped || over.sheet.covers(at))
        };
        cx.set_text_input(self.caret.filter(|(at, _)| !is_hidden(*at)));
        if let Some(trap) = runtime.stopped() {
            let is_told = self
                .over
                .as_ref()
                .is_some_and(|over| over.sheet.hint == Hint::Stopped);
            if !is_told {
                let mut trouble = Trouble::stop(&self.sources, trap);
                if trap.code() == Code::Interrupted {
                    let time = PATIENCE.as_secs();
                    trouble.found.message = format!("this was still running after {time} seconds");
                }
                self.tell(cx, vec![trouble]);
            }
            cx.wake_at(self.next_frame);
            return;
        }
        let next = match (runtime.wake_at(), self.next_frame) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        match next {
            Some(time) if time <= cx.now() => cx.request_frame(),
            next => cx.wake_at(next),
        }
    }

    fn fulfill(&mut self, cx: &mut Shell, wish: Wish) {
        match wish {
            Wish::Title(0, title) => {
                cx.set_title(&title);
                self.title = Some(title);
            }
            Wish::Close(0) => self.quit(cx),
            // There is one window.
            Wish::Title(..) | Wish::Close(_) => {}
            Wish::Open(url) => {
                cx.open_url(&url);
            }
            Wish::Copy(text) => cx.write_clipboard(&text),
            Wish::Paste(id) => {
                let request = cx.read_clipboard();
                self.pastes.push((request, Some(id)));
            }
            Wish::Ask(id, request) => {
                let answer = match request {
                    Request::Share { text, url, .. } => {
                        cx.write_clipboard(&shared_text(&text, &url));
                        platform::Answer::Shared(platform::Sharing::Copied)
                    }
                    // Nobody can be asked for a file here.
                    Request::ChooseFiles { .. } => platform::Answer::Files(Vec::new()),
                    Request::ReadClipboard => platform::Answer::Text(None),
                    _ => platform::Answer::Agreed(false),
                };
                self.with(|runtime| runtime.finished(id, answer));
                cx.request_frame();
            }
        }
    }

    fn quit(&mut self, cx: &mut Shell) {
        self.close();
        // What the end of the program still wants, such as text for the clipboard.
        for wish in self.desk.wishes() {
            if !matches!(wish, Wish::Close(_)) {
                self.fulfill(cx, wish);
            }
        }
        cx.quit();
    }

    /// What somebody does with the sheet. False if it is for the program.
    fn use_sheet(&mut self, cx: &mut Shell, input: &Input) -> bool {
        let is_stopped = self.is_stopped();
        let can_begin = is_stopped && self.program.is_some();
        let window = self.window();
        let Some(over) = &mut self.over else {
            return false;
        };
        let scroll = |sheet: &mut Sheet, lines: f32, time: f64| {
            sheet.input(Input::Wheel {
                time,
                position: Point {
                    x: window.width / 2.0,
                    y: window.height - 3.0 * CELL_HEIGHT,
                },
                delta: Point {
                    x: 0.0,
                    y: lines * CELL_HEIGHT,
                },
                precise: true,
                modifiers: Default::default(),
            });
        };
        let page = (window.height / CELL_HEIGHT / 2.0).floor().max(1.0);
        match input {
            Input::Key { key, time } => match (key.named, &*key.base) {
                (NamedKey::Escape, _) if !is_stopped => {
                    self.over = None;
                    self.is_stale = true;
                }
                _ if !is_stopped => return false,
                // Ctrl+C ends all, as in any other program.
                _ if key.command => return false,
                (NamedKey::Character, "r") if can_begin => {
                    self.begin(cx);
                    return true;
                }
                (NamedKey::Character, "q") => self.quit(cx),
                (NamedKey::Up, _) => scroll(&mut over.sheet, -1.0, *time),
                (NamedKey::Down, _) => scroll(&mut over.sheet, 1.0, *time),
                (NamedKey::PageUp, _) => scroll(&mut over.sheet, -page, *time),
                (NamedKey::PageDown, _) => scroll(&mut over.sheet, page, *time),
                _ => return false,
            },
            Input::Wheel { position, .. } | Input::Pointer { position, .. } => {
                let is_here = over.sheet.covers(*position);
                if is_here {
                    over.sheet.input(input.clone());
                }
                if !is_here || matches!(input, Input::Pointer { .. }) {
                    return is_here || is_stopped;
                }
            }
            _ => return is_stopped && !matches!(input, Input::Resize { .. }),
        }
        if let Some(over) = &mut self.over {
            over.is_new = true;
        }
        cx.request_frame();
        true
    }
}

fn runtime_has_window(runtime: Option<&Runtime>) -> bool {
    runtime.is_some_and(|runtime| runtime.windows().any(|window| window == 0))
}

/// What is shared, for a system that has no other way than the clipboard.
fn shared_text(text: &str, url: &str) -> String {
    match (text.is_empty(), url.is_empty()) {
        (false, false) => format!("{text}\n{url}"),
        (true, _) => url.to_owned(),
        (_, true) => text.to_owned(),
    }
}

impl App for Host {
    fn start(&mut self, cx: &mut Shell) {
        let Some((workspace, made)) = self.first.take() else {
            return;
        };
        self.fonts = fonts_of(cx);
        if self.is_shown {
            let (to_here, from_thread) = channel();
            let waker = cx.waker();
            // Without it, the program runs as it is.
            let changes = Changes::follow(workspace, &made, to_here, move || waker.wake());
            self.changes = changes.ok().map(|changes| (changes, from_thread));
        }
        // It begins when the size is known.
        self.sources = made.sources;
        self.assets = made.assets;
        match made.program {
            Ok(program) => self.program = Some(Rc::new(program)),
            Err(troubles) => self.tell(cx, troubles),
        }
    }

    fn event(&mut self, cx: &mut Shell, event: Event) -> bool {
        let input = match event {
            Event::Input(input) => input,
            Event::CloseRequested => {
                self.quit(cx);
                return true;
            }
        };
        if let Input::Resize { .. } = input {
            self.size = input.clone();
            if let Some(over) = self.over.take() {
                self.tell(cx, over.troubles);
            }
            if self.runtime.is_none() && self.program.is_some() {
                self.begin(cx);
                self.after(cx);
                cx.request_frame();
                return true;
            }
        }
        let used = self.use_sheet(cx, &input)
            || runtime_has_window(self.runtime.as_ref())
                && self.with(|runtime| runtime.input(0, input)) == Some(true);
        cx.request_frame();
        self.after(cx);
        used
    }

    fn frame(&mut self, cx: &mut Shell, mut target: Target<'_>) {
        self.arrivals();
        let time = target.time;
        let (columns, rows) = target.screen().size();
        let all = IRect {
            left: 0,
            top: 0,
            right: columns * CELL_WIDTH as i32,
            bottom: rows * CELL_HEIGHT as i32,
        };
        let mut is_changed = false;
        if runtime_has_window(self.runtime.as_ref())
            && let Some(mut frame) = self.with(|runtime| runtime.frame(0, time))
            && let Some(runtime) = &mut self.runtime
        {
            let scene = runtime.window_scene(0);
            let surface = scene.backdrop().filter(|color| color & 0xff != 0);
            target.screen().set_surface(surface);
            if std::mem::take(&mut self.is_stale) {
                frame.moves.clear();
                frame.damage = vec![all];
            }
            is_changed = !frame.is_unchanged();
            target.show(scene, &frame);
            self.next_frame = frame.next;
        } else {
            self.next_frame = None;
        }
        if let Some(over) = &mut self.over {
            let mut frame = over.sheet.frame(time);
            if std::mem::take(&mut self.is_stale) {
                frame.damage = vec![all];
            }
            if is_changed || std::mem::take(&mut over.is_new) || !frame.is_unchanged() {
                target.show(over.sheet.scene(), &frame);
            }
            let next = frame.next.into_iter().chain(self.next_frame);
            self.next_frame = next.reduce(f64::min);
        }
        if self.next_frame.is_some_and(|next| next <= time) {
            self.next_frame = None;
            cx.request_frame();
        }
        self.after(cx);
    }

    fn wake(&mut self, cx: &mut Shell) {
        let newest = self
            .changes
            .as_ref()
            .and_then(|(_, made)| made.try_iter().last());
        if let Some(made) = newest {
            self.change(cx, made);
        }
        let now = cx.now();
        self.with(|runtime| runtime.wake(now));
        self.arrivals();
        cx.request_frame();
        self.after(cx);
    }

    fn notice(&mut self, cx: &mut Shell, notice: Notice) {
        match notice {
            Notice::Appearance => {
                let look = look_of(cx);
                self.with(|runtime| runtime.set_look(look));
                if let Some(over) = self.over.take() {
                    self.tell(cx, over.troubles);
                }
            }
            Notice::Clipboard(request, text) => {
                let at = self.pastes.iter().position(|paste| paste.0 == request);
                let waits = at.map(|at| self.pastes.swap_remove(at).1);
                self.with(|runtime| match waits {
                    Some(Some(id)) => {
                        let text = text.map(|text| Str::new(&text));
                        runtime.finished(id, platform::Answer::Text(text));
                    }
                    Some(None) => {
                        let text = Str::new(&text.unwrap_or_default());
                        runtime.input(0, Input::Paste(text));
                    }
                    None => {}
                });
            }
            Notice::Fonts => {
                self.fonts = fonts_of(cx);
                let fonts = self.fonts.clone();
                self.with(|runtime| {
                    for window in runtime.windows().collect::<Vec<_>>() {
                        let scene = runtime.window_scene(window);
                        *scene.fonts() = fonts();
                        scene.fonts_changed();
                    }
                });
                if let Some(over) = self.over.take() {
                    self.tell(cx, over.troubles);
                }
            }
            Notice::Suspended | Notice::Resumed => {}
        }
        cx.request_frame();
        self.after(cx);
    }
}
