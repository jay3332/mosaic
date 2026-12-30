//! A program as a small device shows it, in a window: `mosaic run --target device`.
//!
//! Nothing here runs the program. That is the C of `mosaic build --target device`, compiled for this computer as `mosaic render --target device`
//! does it, in a process of its own. This gives it the time, the finger and the keys, and copies its display into the window. So there is nothing of
//! what other windows have: no tools that look in, and what is wrong is told in the terminal and not over the program. When a file has changed, the
//! program is made anew and begins from its start, as a board does that gets another program.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;
use std::{cell::RefCell, rc::Rc, thread};

use mosaic_base::obj;
use mosaic_shell::{
    App, Button, Damage, Event, Key, Metrics, NamedKey, Options, PixelFormat, PointerPhase, Shell,
    Size, Target, WindowId, WindowOptions,
};
use mosaic_tools::build::Ended;
use mosaic_tools::build::device::{self, Played, Playing, Step, key};
use mosaic_tools::stage::{Subject, Surroundings};
use mosaic_tools::watch::Watcher;
use mosaic_tools::{Answer, Exit, Failure, Style, Workspace};

use crate::source::{self, Bell, has_changed, ring};
use crate::{Run, interrupt, tell, window};

/// What has come of the files.
enum News {
    Program(Played),
    /// Something is wrong, which was told.
    Trouble,
}

/// What is around the display in a window that is larger: a dark gray, which is the same in both orders of the channels.
const AROUND: u32 = 0xff20_2020;

pub fn run(
    run: &Run,
    workspace: Workspace,
    subject: &Subject,
    start: Instant,
) -> Result<Exit, Failure> {
    let is_part = |what: &String| !Path::new(what).exists();
    if matches!(subject, Subject::App(Some(_))) || run.what.as_ref().is_some_and(is_part) {
        let only = "a device shows the whole program from where it starts";
        return Err(Failure::usage(only)
            .hint("Without `--target device`, a component or an address opens in a window."));
    }
    let others = Surroundings {
        size: None,
        ..run.around.clone()
    };
    if others != Surroundings::default() || run.dark.is_some() || run.language.is_some() {
        let none =
            "a device has one look, one language and nothing around it but the size of its display";
        return Err(Failure::usage(none).hint("Only `--size` works with `--target device`."));
    }
    let size = device::display(run.around.size)?;
    if !window::is_possible() {
        let failure = Failure::usage("there is no display here for a window");
        return Err(failure.hint("`mosaic render --target device` makes a picture of the program."));
    }
    let what = source::title(&workspace, subject);
    let options = Options {
        id: "dev.mosaic.Run".to_owned(),
        name: what.clone(),
        // The window comes when there is something to show.
        keep_running: true,
        ..Options::default()
    };
    let style = match run.json {
        true => Style::default(),
        false => Style::for_stderr(run.color),
    };
    let (news, bell) = load(workspace, style);
    let failure = Rc::new(RefCell::new(None));
    let window = Window {
        what,
        news,
        board: Board::new(size, bell.clone()),
        bell,
        window: None,
        metrics: Metrics::default(),
        is_over: Arc::default(),
        begun: start,
        failure: failure.clone(),
    };
    if let Err(why) = mosaic_shell::run(options, window) {
        return Err(Failure::tool(format!("the window can't be shown: {why}")));
    }
    failure.take().map_or(Ok(Exit::Fine), Err)
}

/// Makes the program on a thread of its own, now and whenever a file changes. What is wrong with it is told there.
fn load(mut workspace: Workspace, style: Style) -> (Receiver<News>, Bell) {
    let (sender, receiver) = channel();
    let bell = Bell::default();
    let window = bell.clone();
    let work = move || {
        let mut watcher = Watcher::for_workspace(&workspace);
        // Nobody orders anything here.
        let (_orders, orders) = channel();
        let mut last: Option<Played> = None;
        loop {
            let begun = Instant::now();
            let news = match device::play_workspace(&workspace) {
                Ok(Ok(played)) => {
                    if let Some(last) = &last {
                        let ms = (begun.elapsed().as_secs_f64() * 1000.0).round();
                        let end = match *last == played {
                            true => ", and nothing is different on the device",
                            false => "",
                        };
                        tell::event("loaded", obj! { "ms" => ms }, |style| {
                            let time = ms / 1000.0;
                            format!("{} in {time:.2} s{end}\n", style.good("Changed"))
                        });
                    }
                    played.notes.iter().for_each(|note| tell::note(note));
                    last = Some(played.clone());
                    News::Program(played)
                }
                Ok(Err(ended)) => {
                    tell_wrong(&ended, style, last.is_some());
                    News::Trouble
                }
                Err(failure) => {
                    tell::failed(&failure);
                    News::Trouble
                }
            };
            watcher.follow(&workspace);
            if sender.send(news).is_err() {
                return;
            }
            ring(&window);
            while !has_changed(&mut workspace, &mut watcher, &orders, &mut false) {}
        }
    };
    let thread = thread::Builder::new().stack_size(source::STACK).spawn(work);
    thread.expect("the system gives a thread");
    (receiver, bell)
}

fn tell_wrong(ended: &Ended, style: Style, goes_on: bool) {
    tell::event("problems", ended.json(), |_| {
        let hint = match goes_on {
            true => "The device goes on with the program before this change.",
            false => "It starts as soon as this is corrected. Ctrl+C ends it.",
        };
        format!("{}\n{}\n", ended.text(style), style.dim(hint))
    });
}

/// The device: a program that runs, and how its display lies in a window. All of this works without a window too.
struct Board {
    width: u32,
    height: u32,
    /// Rings when the program has painted or waits.
    bell: Bell,
    program: Option<Played>,
    playing: Option<Playing>,
    /// When it was started, on the clock of whoever has this.
    start: f64,
    /// A finger is on the display.
    is_down: bool,
    /// The program has ended, and only its last picture is there.
    has_ended: bool,
}

/// Where the display is in a picture, in pixels of that.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Fit {
    left: u32,
    top: u32,
    /// How many of them a pixel of the display has on each side.
    factor: u32,
}

impl Board {
    fn new((width, height): (u32, u32), bell: Bell) -> Self {
        Self {
            width,
            height,
            bell,
            program: None,
            playing: None,
            start: 0.0,
            is_down: false,
            has_ended: false,
        }
    }

    /// Puts a program on the board. The one that runs already goes on.
    fn load(&mut self, program: Played, now: f64) -> Result<(), Failure> {
        if self.playing.is_some() && !self.has_ended && self.program.as_ref() == Some(&program) {
            return Ok(());
        }
        self.program = Some(program);
        self.begin(now)
    }

    /// Switches the device off and on.
    fn begin(&mut self, now: f64) -> Result<(), Failure> {
        let Some(program) = &self.program else {
            return Ok(());
        };
        self.playing = None;
        (self.start, self.is_down, self.has_ended) = (now, false, false);
        let bell = self.bell.clone();
        let playing = program.start(self.width, self.height, move || ring(&bell));
        self.playing = Some(playing?);
        Ok(())
    }

    /// Lets the program go on, and gives when this has to be called again if nothing rings before.
    fn pass(&mut self, now: f64) -> Option<f64> {
        let ms = (now - self.start).max(0.0) as u32;
        let next = self.playing.as_mut()?.pass(ms)?;
        Some(self.start + f64::from(next))
    }

    /// Why the program has ended, once. What it has shown stays.
    fn end(&mut self) -> Option<Failure> {
        let end = self.playing.as_mut().and_then(Playing::end);
        self.has_ended |= end.is_some();
        end
    }

    /// The display as large as it fits into a picture with whole pixels, in its middle.
    fn fit(&self, width: u32, height: u32) -> Fit {
        let factor = (width / self.width).min(height / self.height).max(1);
        Fit {
            left: width.saturating_sub(self.width * factor) / 2,
            top: height.saturating_sub(self.height * factor) / 2,
            factor,
        }
    }

    /// Which pixel of the display is at a place in the window, and whether it is really there. Otherwise it is the nearest one.
    fn pixel_at(&self, x: f32, y: f32, metrics: &Metrics) -> (i32, i32, bool) {
        let fit = self.fit(metrics.width, metrics.height);
        let find = |at: f32, before: u32, count: u32| {
            let at = (at * metrics.scale - before as f32) / fit.factor as f32;
            let nearest = at.floor().clamp(0.0, count as f32 - 1.0);
            (nearest as i32, nearest == at.floor())
        };
        let (x, is_across) = find(x, fit.left, self.width);
        let (y, is_down) = find(y, fit.top, self.height);
        (x, y, is_across && is_down)
    }

    /// Something happened to the window that is meant for the device. After the program has ended, a press starts it again.
    fn event(&mut self, event: &Event, metrics: &Metrics, now: f64) -> Result<(), Failure> {
        if self.has_ended {
            return match event {
                Event::Pointer(pointer) if pointer.phase == PointerPhase::Down => self.begin(now),
                _ => Ok(()),
            };
        }
        let step = match event {
            Event::Pointer(pointer) => {
                let (x, y, is_there) =
                    self.pixel_at(pointer.position.x, pointer.position.y, metrics);
                let is_first = pointer
                    .button
                    .is_none_or(|button| button == Button::Primary);
                match pointer.phase {
                    PointerPhase::Down if is_first && is_there && !self.is_down => {
                        self.is_down = true;
                        Step::Down(x, y)
                    }
                    PointerPhase::Move if self.is_down => Step::Move(x, y),
                    PointerPhase::Up | PointerPhase::Cancel if is_first && self.is_down => {
                        self.is_down = false;
                        Step::Up(x, y)
                    }
                    _ => return Ok(()),
                }
            }
            Event::Key(key) if key.pressed => match key_of(key) {
                Some(key) => Step::Key(key),
                None => return Ok(()),
            },
            _ => return Ok(()),
        };
        if let Some(playing) = &mut self.playing {
            playing.touch(step);
        }
        Ok(())
    }

    /// Paints the display into a picture with so many pixels on each side, and `stride` from one row to the next.
    fn paint(
        &self,
        pixels: &mut [u32],
        (width, height): (u32, u32),
        stride: u32,
        order: PixelFormat,
    ) {
        pixels.fill(AROUND);
        let Some(playing) = &self.playing else {
            return;
        };
        let fit = self.fit(width, height);
        let is_bgra = order == PixelFormat::Bgra;
        let seen = playing.seen().pixels();
        let rows = pixels
            .chunks_mut(stride.max(1) as usize)
            .take(height as usize);
        for (y, line) in (0..).zip(rows.skip(fit.top as usize)) {
            let row = (y / fit.factor) as usize * self.width as usize * 4;
            let Some(colors) = seen.data.get(row..row + self.width as usize * 4) else {
                break;
            };
            let line = line.get_mut(fit.left as usize..width as usize);
            let line = line.unwrap_or_default();
            let pairs = line.chunks_mut(fit.factor as usize).zip(colors.chunks(4));
            for (pixels, color) in pairs {
                let bytes = match is_bgra {
                    true => [color[2], color[1], color[0], 255],
                    false => [color[0], color[1], color[2], 255],
                };
                pixels.fill(u32::from_le_bytes(bytes));
            }
        }
    }
}

/// What a board says of a key. Nothing for those that only work with others, and for shortcuts: a device has none.
fn key_of(k: &Key) -> Option<u32> {
    if k.shortcut {
        return None;
    }
    Some(match k.named {
        NamedKey::Enter => key::ENTER,
        NamedKey::Tab if k.modifiers.shift => key::BEFORE,
        NamedKey::Tab => key::NEXT,
        NamedKey::Escape => key::ESCAPE,
        NamedKey::Backspace => key::BACKSPACE,
        NamedKey::Delete => key::DELETE,
        NamedKey::Up => key::UP,
        NamedKey::Down => key::DOWN,
        NamedKey::Left => key::LEFT,
        NamedKey::Right => key::RIGHT,
        NamedKey::Space => u32::from(' '),
        NamedKey::Character => {
            let typed = k.text.chars().next().filter(|c| !c.is_control());
            u32::from(typed?)
        }
        _ => return None,
    })
}

/// The window with the device in it.
struct Window {
    what: String,
    news: Receiver<News>,
    board: Board,
    bell: Bell,
    window: Option<WindowId>,
    metrics: Metrics,
    /// Somebody has pressed Ctrl+C in the terminal.
    is_over: Arc<AtomicBool>,
    /// When the command began.
    begun: Instant,
    /// Why there never was a window.
    failure: Rc<RefCell<Option<Failure>>>,
}

impl Window {
    fn read_news(&mut self, cx: &mut Shell) {
        for news in self.news.try_iter().collect::<Vec<_>>() {
            let state = match news {
                News::Trouble => ": its files have mistakes",
                News::Program(program) => {
                    if let Err(failure) = self.board.load(program, cx.now()) {
                        tell::failed(&failure);
                    }
                    ""
                }
            };
            self.set_title(cx, state);
        }
    }

    fn titled(&self, state: &str) -> String {
        format!("{} on a device{state}", self.what)
    }

    fn set_title(&self, cx: &mut Shell, state: &str) {
        if let Some(window) = self.window {
            cx.set_title(window, &self.titled(state));
        }
    }

    /// Opens the window as soon as there is a program.
    fn open(&mut self, cx: &mut Shell) {
        if self.window.is_some() || self.board.playing.is_none() {
            return;
        }
        let size = Size::new(self.board.width as f32, self.board.height as f32);
        let options = WindowOptions {
            title: self.titled(""),
            size,
            min_size: Some(size),
            ..WindowOptions::default()
        };
        match cx.open_window(options) {
            Ok(window) => {
                (self.window, self.metrics) = (Some(window), cx.metrics(window));
                self.tell_shown();
            }
            Err(why) => {
                let failure = Failure::tool(format!("the window can't be shown: {why}"));
                *self.failure.borrow_mut() = Some(failure);
                cx.quit();
            }
        }
    }

    fn tell_shown(&self) {
        let (width, height) = (self.board.width, self.board.height);
        let fields = obj! {
            "what" => self.what.as_str(),
            "target" => "device",
            "ms" => (self.begun.elapsed().as_secs_f64() * 1000.0).round(),
            "width" => width,
            "height" => height,
        };
        tell::event("shown", fields, |style| {
            let what = style.bold(&self.what);
            let hint = "The mouse is a finger, and Tab, Enter and Escape are the keys of a board. Save a change, and the program begins anew with \
                        it. Ctrl+C or closing the window ends it.";
            format!(
                "{what} runs as on a device with {width}x{height} pixels.\n{}\n",
                style.dim(hint)
            )
        });
    }

    /// Lets the program go on, and shows what has come of it.
    fn after(&mut self, cx: &mut Shell) {
        self.open(cx);
        let next = self.board.pass(cx.now());
        if let Some(failure) = self.board.end() {
            tell::failed(&failure.hint("A click on the display starts the program again."));
            self.set_title(cx, ": the program has ended");
        }
        let playing = self.board.playing.as_mut();
        if playing.is_some_and(Playing::is_changed)
            && let Some(window) = self.window
        {
            cx.request_frame(window);
        }
        cx.wake_at(next);
    }
}

impl App for Window {
    fn start(&mut self, cx: &mut Shell) {
        let waker = cx.waker();
        let _ = self.bell.set(Box::new(move || waker.wake()));
        let waker = cx.waker();
        self.is_over = interrupt::listen(move || waker.wake());
        // Something may have come before there was a bell.
        self.read_news(cx);
        self.after(cx);
    }

    fn event(&mut self, cx: &mut Shell, _: WindowId, event: Event) {
        match &event {
            Event::CloseRequested => return cx.quit(),
            Event::Resized(metrics) => self.metrics = *metrics,
            _ => {}
        }
        if let Err(failure) = self.board.event(&event, &self.metrics, cx.now()) {
            tell::failed(&failure);
        }
        self.after(cx);
    }

    fn frame(&mut self, _: &mut Shell, _: WindowId, target: Target<'_>) -> Damage {
        let size = (target.width, target.height);
        self.board
            .paint(target.pixels, size, target.stride, target.format);
        Damage::ALL
    }

    fn wake(&mut self, cx: &mut Shell) {
        if self.is_over.load(Ordering::Acquire) {
            return cx.quit();
        }
        self.read_news(cx);
        self.after(cx);
    }
}

#[cfg(test)]
mod tests;
