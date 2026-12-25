//! A program in the terminal that the command was started from.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::mpsc::Receiver;

use mosaic_interp::platform::{Answer, OperationId};
use mosaic_interp::{Look, Str};
use mosaic_scene::Input;
use mosaic_text::{Cells, FontDb};
use mosaic_tools::{Exit, Failure};
use mosaic_tui::{App, CELL_HEIGHT, CELL_WIDTH, Event, Notice, Options, RequestId, Shell, Target};

use crate::preview::Around;
use crate::shown::Shown;
use crate::source::{self, Bell, News, Orders, Source};
use crate::world::{Wish, World};
use crate::{Show, tell};

/// Shows a program in the terminal until somebody ends it.
pub fn run(show: Show, source: Source) -> Result<Exit, Failure> {
    let (news, orders, bell) = source::load(source, true);
    // Until there is something to show, the terminal has what is wrong.
    let mut first = Vec::new();
    while !matches!(first.last(), Some(News::Program(_))) {
        match news.recv() {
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
        shown: None,
        pastes: Vec::new(),
        joins: Rc::default(),
    };
    tell::hold();
    let result = mosaic_tui::run(options, &mut terminal);
    if let Some(shown) = &mut terminal.shown {
        // Only the first picture was written, because there is no terminal.
        shown.end();
    }
    tell::release();
    result.map_err(|why| Failure::tool(format!("the terminal can't be used: {why}")))?;
    if let Some(why) = terminal.show.why {
        tell::note(why);
    }
    Ok(Exit::Fine)
}

/// The program in the terminal: its first window.
struct Terminal {
    show: Show,
    news: Receiver<News>,
    orders: Orders,
    bell: Bell,
    /// What has come before there was a terminal.
    first: Vec<News>,
    shown: Option<Shown>,
    /// Operations that wait for the clipboard, and those requests that are for a text field.
    pastes: Vec<(RequestId, Option<OperationId>)>,
    /// Whether the terminal joins emoji.
    joins: Rc<Cell<bool>>,
}

impl Terminal {
    fn look(&self, cx: &Shell) -> Look {
        let now = cx.appearance();
        self.show.look(now.dark, now.reduced_motion, &now.language)
    }

    /// Starts the program in a terminal of this size.
    fn open(&mut self, cx: &mut Shell, size: Input) {
        let language = self.show.language(&cx.appearance().language);
        let joins = self.joins.clone();
        joins.set(cx.capabilities().joins);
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
            still: false,
        };
        let (data, bell) = (self.show.data.clone(), self.bell.clone());
        let world = move || World::new("terminal", language.clone(), data.clone(), bell.clone());
        let mut shown = Shown::new(around, Rc::new(world), self.orders.clone(), true);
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
        cx.set_text_input(None);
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
            Wish::Title(title) => cx.set_title(&title),
            Wish::Close => self.close(cx),
            Wish::Open(url) => {
                cx.open_url(&url);
            }
            Wish::Copy(text) => cx.write_clipboard(&text),
            Wish::Paste(id) => self.pastes.push((cx.read_clipboard(), Some(id))),
            // Nobody can be asked for a file here.
            Wish::Choose { id, .. } => {
                tell::note("A program in a terminal can't let anybody choose files.");
                shown.answer(id, Answer::Files(Vec::new()), cx.now());
            }
            Wish::SaveAs { id, .. } => {
                tell::note("A program in a terminal can't ask where to save.");
                shown.answer(id, Answer::Agreed(false), cx.now());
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
    }

    fn event(&mut self, cx: &mut Shell, event: Event) -> bool {
        let is_used = match event {
            Event::CloseRequested => {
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
            Notice::Suspended | Notice::Resumed => {}
        }
        cx.request_frame();
        self.after(cx);
    }
}
