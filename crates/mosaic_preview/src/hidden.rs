//! A program that nobody sees but the tools that look at it: `mosaic run --hidden`. It needs no display, and has a real clock, network and files.

use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use mosaic_interp::platform::{Answer, Request};
use mosaic_interp::{Look, Str};
use mosaic_scene::{Ask, Input, Size};
use mosaic_text::FontDb;
use mosaic_tools::live::Trace;
use mosaic_tools::run::system::Wish;
use mosaic_tools::run::watchdog::Watchdog;
use mosaic_tools::{Exit, Failure};

use crate::live::Live;
use crate::preview::{Around, PATIENCE};
use crate::shown::Shown;
use crate::source::{self, News, Source};
use crate::world::{self, Place};
use crate::{Show, fonts, interrupt, tell};

/// What a program may use of the stack, and what its thread has: enough for the deepest of programs.
const STACK_LIMIT: usize = 32 << 20;
const STACK: usize = 64 << 20;

/// The time between two frames while something moves, as on most displays.
const PICTURE: f64 = 1000.0 / 60.0;

/// Runs a program until somebody ends it with Ctrl+C, or it closes its window.
pub fn run(show: Show, source: Source) -> Result<Exit, Failure> {
    let thread = thread::Builder::new()
        .name("program".into())
        .stack_size(STACK);
    let running = thread.spawn(move || run_here(show, source));
    let running =
        running.map_err(|why| Failure::tool(format!("the program can't start: {why}")))?;
    // Panics were told already.
    running
        .join()
        .unwrap_or_else(|why| std::panic::resume_unwind(why))
}

fn run_here(show: Show, source: Source) -> Result<Exit, Failure> {
    let start = Instant::now();
    let now = || start.elapsed().as_secs_f64() * 1000.0;
    let (news, orders, bell) = source::load(source, true);
    let (sender, wakes) = channel();
    let wake = move || {
        let _ = sender.send(());
    };
    let _ = bell.set(Box::new(wake.clone()));
    let is_over = interrupt::listen(wake);
    let live = Live::open(show.hello.clone(), &bell, false);
    let Some(live) = live else {
        let failure = Failure::tool("nobody can see this program, because tools can't look at it");
        return Err(failure.hint("Without `--hidden`, it runs in a window or in the terminal."));
    };
    let size = show.run.around.size;
    let size = size.map(|size| Size::new(size.width, size.height.unwrap_or(size.width)));
    // Nobody prefers anything here, so it is the same on every computer.
    let language = show.language("en-US");
    let locale = language.clone();
    let around = Around {
        look: show.look(Look::default()),
        fonts: Rc::new(move || {
            let mut fonts = FontDb::system();
            fonts.set_loader(fonts::load);
            fonts.set_locale(&locale);
            fonts
        }),
        props: show.run.around.props.clone(),
        size,
        place: Place {
            name: std::env::consts::OS,
            language,
            files_in: None,
            is_silent: true,
            shows_messages: false,
            bell,
        },
        dog: Watchdog::new(PATIENCE).ok().map(Rc::new),
        stack: STACK_LIMIT,
        trace: Trace::default(),
    };
    let mut hidden = Hidden {
        show,
        shown: Shown::new(around, orders, false, Some(live)),
        sizes: Vec::new(),
        clipboard: None,
        has_begun: false,
        is_closed: false,
    };
    let mut last = f64::MIN;
    while !hidden.is_closed && !is_over.load(Ordering::Acquire) {
        hidden.read_news(&news, now())?;
        hidden.shown.pass(now());
        let next = hidden.after(now());
        let at = next.map(|next| next.max(last + PICTURE));
        if at.is_some_and(|at| at <= now()) {
            last = now();
            hidden.frames(last);
            continue;
        }
        let waited = match at {
            Some(at) => {
                let ms = (at - now()).clamp(0.0, 3_600_000.0);
                wakes.recv_timeout(Duration::from_secs_f64(ms / 1000.0))
            }
            None => wakes.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        if waited == Err(RecvTimeoutError::Disconnected) {
            break;
        }
    }
    hidden.shown.end();
    Ok(match hidden.shown.has_stopped() {
        true => Exit::Problem,
        false => Exit::Fine,
    })
}

/// A program with what the system would do for it.
struct Hidden {
    show: Show,
    shown: Shown,
    /// The windows by their names, with the sizes that the program wants for them.
    sizes: Vec<(String, Size)>,
    /// Nothing gets to that of the system, which a person uses for other things.
    clipboard: Option<Str>,
    /// There was a program already.
    has_begun: bool,
    is_closed: bool,
}

impl Hidden {
    /// Takes what has come of the files. The first program has to start, and later the one before goes on.
    fn read_news(&mut self, news: &Receiver<News>, now: f64) -> Result<(), Failure> {
        for news in news.try_iter() {
            let is_trouble = matches!(news, News::Trouble(_));
            if let Err(wrong) = self.shown.news(news, now) {
                let failure = Failure::usage(wrong.to_string());
                if !self.has_begun {
                    return Err(failure);
                }
                tell::failed(&failure);
            } else if !self.has_begun && self.shown.is_program() {
                self.has_begun = true;
                self.arrange(now);
                self.show.tell_shown(self.shown.number());
            } else if !self.has_begun && is_trouble {
                self.show.tell_waiting();
            }
        }
        Ok(())
    }

    /// Gives the windows that the program has now the sizes that it wants for them, if it wants others than before.
    fn arrange(&mut self, now: f64) {
        if !self.shown.has_other_windows() {
            return;
        }
        let before = std::mem::take(&mut self.sizes);
        for (number, name) in self.shown.windows() {
            self.shown.use_window(number);
            let size = self.shown.window(&self.show.what).size;
            let wanted = (name, Size::new(size.width, size.height));
            if !before.contains(&wanted) {
                self.resize(wanted.1, now);
            }
            self.sizes.push(wanted);
        }
    }

    /// Makes a frame of each window that is due.
    fn frames(&mut self, now: f64) {
        for (number, _) in self.shown.windows() {
            if self.shown.use_window(number) && self.shown.next().is_some_and(|next| next <= now) {
                self.shown.frame(now);
            }
        }
    }

    /// Changes the size of the window that everything is about.
    fn resize(&mut self, size: Size, now: f64) {
        let resize = Input::Resize {
            size,
            scale: 1.0,
            insets: [0.0; 4],
        };
        self.shown.input(resize, now);
    }

    /// Does what the program and its scene want from the system, and says when something is due.
    fn after(&mut self, now: f64) -> Option<f64> {
        loop {
            self.arrange(now);
            let size = self.shown.wanted_size();
            let wishes = self.shown.wishes();
            let (mut asks, mut next) = (Vec::new(), None);
            for (number, _) in self.shown.windows() {
                self.shown.use_window(number);
                asks.extend(self.shown.asks().into_iter().map(|ask| (number, ask)));
                next = [next, self.shown.next()]
                    .into_iter()
                    .flatten()
                    .reduce(f64::min);
            }
            if size.is_none() && wishes.is_empty() && asks.is_empty() {
                return next;
            }
            if let Some((number, size)) = size
                && self.shown.use_window(number)
            {
                self.resize(size, now);
                self.shown.pass(now);
            }
            for (number, ask) in asks {
                match ask {
                    Ask::Copy(text) => self.clipboard = Some(text),
                    Ask::Paste { .. } => {
                        if let Some(text) = self.clipboard.clone()
                            && self.shown.use_window(number)
                        {
                            self.shown.input(Input::Paste(text), now);
                        }
                    }
                    Ask::Cursor(_) | Ask::TextInput(_) | Ask::Open(_) => {}
                }
            }
            for wish in wishes {
                match wish {
                    Wish::Close(0) => self.is_closed = true,
                    Wish::Close(number) => {
                        if self.shown.use_window(number) {
                            self.shown.close();
                        }
                    }
                    // Tools hear of them.
                    Wish::Title(..)
                    | Wish::Window(_)
                    | Wish::Open(_)
                    | Wish::Sleep(_)
                    | Wish::Message(_)
                    | Wish::TakeBack(_)
                    | Wish::Tap(_) => {}
                    Wish::Copy(text) => self.clipboard = Some(Str::new(&text)),
                    Wish::Paste(id) => {
                        self.shown
                            .answer(id, Answer::Text(self.clipboard.clone()), now);
                    }
                    Wish::Ask(id, request) => {
                        if let Request::Share { text, url, .. } = &request {
                            self.clipboard = Some(Str::new(&world::shared_text(text, url)));
                        }
                        self.shown.answer(id, world::refused(&request), now);
                    }
                }
            }
        }
    }
}
