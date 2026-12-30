//! A program in the terminal that the command was started from.

use std::cell::Cell;
use std::io::IsTerminal;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::{io, panic, thread};

use mosaic_interp::platform::{Answer, OperationId, Request};
use mosaic_interp::{Look, Str};
use mosaic_scene::Input;
use mosaic_text::{Cells, FontDb};
use mosaic_tools::live::Trace;
use mosaic_tools::run::system::Wish;
use mosaic_tools::run::watchdog::Watchdog;
use mosaic_tools::{Exit, Failure};
use mosaic_tui::{
    App, CELL_HEIGHT, CELL_WIDTH, Capabilities, Event, Notice, Options, RequestId, Shell, Target,
};

use crate::live::Live;
use crate::preview::{Around, PATIENCE};
use crate::shown::Shown;
use crate::source::{self, Bell, News, Orders, Source};
use crate::world::{self, Place};
use crate::{Show, tell};

/// What a program may use of the stack, and what its thread has: enough for the deepest of programs.
const STACK_LIMIT: usize = 32 << 20;
const STACK: usize = 64 << 20;

/// Shows a program in the terminal until somebody ends it. Where there is none, it writes the first picture as text.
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
        .unwrap_or_else(|why| panic::resume_unwind(why))
}

fn run_here(show: Show, source: Source) -> Result<Exit, Failure> {
    let is_capable = Capabilities::guess(|name| std::env::var(name).ok()).is_some();
    let is_shown = is_capable && io::stdout().is_terminal();
    let (news, orders, bell) = source::load(source, is_shown);
    // Until there is something to show, the terminal has what is wrong.
    let mut first = Vec::new();
    while !matches!(first.last(), Some(News::Program(_))) {
        match news.recv() {
            Ok(News::Trouble(_)) if !is_shown => return Ok(Exit::Problem),
            Ok(News::Trouble(_)) => show.tell_waiting(),
            Ok(news) => first.push(news),
            Err(_) => return Err(Failure::tool("nothing looks at the files any more")),
        }
    }
    let options = Options {
        title: show.what.clone(),
        ..Options::default()
    };
    let mut terminal = Terminal {
        show,
        news,
        orders,
        bell,
        first,
        is_shown,
        shown: None,
        pastes: Vec::new(),
        joins: Rc::default(),
    };
    tell::leave_screen(is_shown);
    let result = mosaic_tui::run(options, &mut terminal);
    let mut has_stopped = false;
    if let Some(shown) = &mut terminal.shown {
        // Only the first picture was written, because there is no terminal.
        shown.end();
        has_stopped = shown.has_stopped();
    }
    tell::release();
    result.map_err(|why| {
        let why = mosaic_tools::files::describe(&why);
        Failure::tool(format!("the terminal can't be used: {why}"))
    })?;
    if let Some(why) = terminal.show.why {
        tell::note(why);
    }
    Ok(match has_stopped {
        true => Exit::Problem,
        false => Exit::Fine,
    })
}

/// The program in the terminal: its first window.
struct Terminal {
    show: Show,
    news: Receiver<News>,
    orders: Orders,
    bell: Bell,
    /// What has come before there was a terminal.
    first: Vec<News>,
    /// There is a terminal that shows it.
    is_shown: bool,
    shown: Option<Shown>,
    /// Operations that wait for the clipboard, and those requests that are for a text field.
    pastes: Vec<(RequestId, Option<OperationId>)>,
    /// Whether the terminal joins emoji.
    joins: Rc<Cell<bool>>,
}

impl Terminal {
    fn look(&self, cx: &Shell) -> Look {
        let now = cx.appearance();
        self.show.look(Look {
            dark: now.dark,
            reduced_motion: now.reduced_motion,
            can_hover: false,
            ..Look::default()
        })
    }

    /// Starts the program in a terminal of this size.
    fn open(&mut self, cx: &mut Shell, size: Input) {
        let language = self.show.language(&cx.appearance().language);
        let joins = self.joins.clone();
        joins.set(cx.capabilities().joins);
        let dog = Watchdog::new(PATIENCE).ok().map(Rc::new);
        if let Some(dog) = &dog {
            let waker = cx.waker();
            dog.listen(move || waker.is_interrupted());
        }
        let around = Around {
            look: self.look(cx),
            fonts: Rc::new(move || {
                FontDb::cells(Cells {
                    width: CELL_WIDTH,
                    height: CELL_HEIGHT,
                    joins: joins.get(),
                })
            }),
            props: self.show.run.around.props.clone(),
            size: match &size {
                Input::Resize { size, .. } => Some(*size),
                _ => None,
            },
            place: Place {
                name: "terminal",
                language,
                files_in: None,
                is_silent: false,
                shows_messages: false,
                bell: self.bell.clone(),
            },
            dog,
            stack: STACK_LIMIT,
            trace: Trace::default(),
        };
        // Whoever wants only the first picture has it before a tool could come.
        let hello = self.is_shown.then(|| self.show.hello.clone());
        let live = hello.and_then(|hello| Live::open(hello, &self.bell, true));
        let mut shown = Shown::new(around, self.orders.clone(), true, live);
        shown.input(size, cx.now());
        self.shown = Some(shown);
        let first = std::mem::take(&mut self.first);
        self.show_news(cx, first);
    }

    /// Shows what has come of the files.
    fn show_news(&mut self, cx: &mut Shell, news: Vec<News>) {
        let Some(shown) = &mut self.shown else {
            self.first.extend(news);
            return;
        };
        if news.is_empty() {
            return;
        }
        let now = cx.now();
        let result = news.into_iter().try_for_each(|news| shown.news(news, now));
        if let Err(wrong) = result {
            tell::failed(&Failure::usage(wrong.to_string()));
            if !shown.is_something() {
                return cx.quit();
            }
        }
        self.pastes.clear();
        cx.set_title(&shown.window(&self.show.what).title);
        cx.request_frame();
    }

    /// Does what the program and its scene want from the terminal, and plans what comes next.
    fn after(&mut self, cx: &mut Shell) {
        while let Some(shown) = &mut self.shown {
            let (wishes, asks) = (shown.wishes(), shown.asks());
            if wishes.is_empty() && asks.is_empty() {
                let next = shown.next();
                let is_due = next.is_some_and(|next| next <= cx.now());
                if is_due {
                    cx.request_frame();
                }
                return cx.wake_at(next.filter(|_| !is_due));
            }
            if let Some(request) = cx.answer(asks) {
                self.pastes.push((request, None));
            }
            for wish in wishes {
                self.fulfill(cx, wish);
            }
        }
    }

    fn fulfill(&mut self, cx: &mut Shell, wish: Wish) {
        let Some(shown) = &mut self.shown else {
            return;
        };
        match wish {
            Wish::Title(0, title) => cx.set_title(&title),
            Wish::Close(0) => self.close(cx),
            // There is one window.
            Wish::Title(..)
            | Wish::Window(_)
            | Wish::Close(_)
            | Wish::Sleep(_)
            | Wish::Message(_)
            | Wish::TakeBack(_)
            | Wish::Tap(_) => {}
            Wish::Open(url) => {
                cx.open_url(&url);
            }
            Wish::Copy(text) => cx.write_clipboard(&text),
            Wish::Paste(id) => self.pastes.push((cx.read_clipboard(), Some(id))),
            // Nobody can be asked for a file here.
            Wish::Ask(id, request) => {
                if let Request::Share { text, url, .. } = &request {
                    cx.write_clipboard(&world::shared_text(text, url));
                }
                shown.answer(id, world::refused(&request), cx.now());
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
        cx.quit();
    }
}

impl App for Terminal {
    fn start(&mut self, cx: &mut Shell) {
        let waker = cx.waker();
        let _ = self.bell.set(Box::new(move || waker.wake()));
        // Something may have come before there was a bell. There is no size yet, so it is only kept.
        let news = self.news.try_iter().collect();
        self.show_news(cx, news);
    }

    fn event(&mut self, cx: &mut Shell, event: Event) -> bool {
        let is_used = match event {
            Event::CloseRequested => {
                let now = cx.now();
                if let Some(shown) = &mut self.shown
                    && {
                        shown.pass(now);
                        !shown.may_close(false)
                    }
                {
                    cx.request_frame();
                    self.after(cx);
                    return true;
                }
                self.close(cx);
                return true;
            }
            Event::Input(size @ Input::Resize { .. }) if self.shown.is_none() => {
                self.open(cx, size);
                true
            }
            Event::Input(input) => {
                let Some(shown) = &mut self.shown else {
                    return false;
                };
                let now = cx.now();
                shown.pass(now);
                let is_q = matches!(&input, Input::Text(text) if text.as_str() == "q");
                let is_used = shown.input(input, now);
                if is_q && !is_used {
                    // As in most programs for terminals that nobody types into.
                    self.close(cx);
                    return true;
                }
                cx.request_frame();
                is_used
            }
        };
        self.after(cx);
        is_used
    }

    fn frame(&mut self, cx: &mut Shell, mut target: Target<'_>) {
        let Some(shown) = &mut self.shown else {
            return;
        };
        let frame = shown.frame(target.time);
        target.screen().set_surface(shown.surface());
        target.show_all(&shown.scenes(), &frame);
        self.after(cx);
    }

    /// A time has come, a thread is ready, or there is another program.
    fn wake(&mut self, cx: &mut Shell) {
        let news = self.news.try_iter().collect();
        self.show_news(cx, news);
        if let Some(shown) = &mut self.shown {
            shown.pass(cx.now());
            cx.request_frame();
        }
        self.after(cx);
    }

    fn notice(&mut self, cx: &mut Shell, notice: Notice) {
        let look = self.look(cx);
        let Some(shown) = &mut self.shown else {
            return;
        };
        let now = cx.now();
        shown.pass(now);
        match notice {
            Notice::Appearance => shown.set_look(look),
            Notice::Clipboard(request, text) => {
                let at = self.pastes.iter().position(|(other, _)| *other == request);
                let text = text.map(|text| Str::new(&text));
                match at.map(|at| self.pastes.swap_remove(at).1) {
                    Some(Some(id)) => shown.answer(id, Answer::Text(text), now),
                    Some(None) => {
                        if let Some(text) = text {
                            shown.input(Input::Paste(text), now);
                        }
                    }
                    None => {}
                }
            }
            Notice::Fonts => {
                self.joins.set(cx.capabilities().joins);
                shown.fonts_changed();
            }
            Notice::Suspended => _ = shown.input(Input::WindowShown(false), now),
            Notice::Resumed => _ = shown.input(Input::WindowShown(true), now),
        }
        cx.request_frame();
        self.after(cx);
    }
}
