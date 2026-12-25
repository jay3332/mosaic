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

use crate::preview::{Around, Preview};
use crate::source::{self, Bell, Loaded, News, Source};
use crate::world::{Wish, World};
use crate::{Show, tell};

/// Shows a program in the terminal until somebody ends it.
pub fn run(show: Show, source: Source) -> Result<Exit, Failure> {
    let (news, bell) = source::load(source, true);
    // Until there is something to show, the terminal has what is wrong.
    let first = loop {
        match news.recv() {
            Ok(News::Program(program)) => break program,
            Ok(News::Problems) => show.tell_waiting(),
            Err(_) => return Err(Failure::tool("nothing looks at the files any more")),
        }
    };
    let options = Options {
        title: show.what.clone(),
        ..Options::default()
    };
    let mut terminal = Terminal {
        show,
        news,
        bell,
        first: Some(*first),
        preview: None,
        pastes: Vec::new(),
        joins: Rc::default(),
    };
    tell::hold();
    let result = mosaic_tui::run(options, &mut terminal);
    if let Some(preview) = &mut terminal.preview {
        // Only the first picture was written, because there is no terminal.
        preview.end();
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
    bell: Bell,
    first: Option<Loaded>,
    preview: Option<Preview>,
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
        let Some(first) = self.first.take() else {
            return;
        };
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
        let world = move || {
            World::new(
                "terminal",
                language.clone(),
                data.clone(),
                bell.clone(),
            )
        };
        match Preview::start(first, around, Rc::new(world), cx.now()) {
            Ok(mut preview) => {
                preview.input(size);
                cx.set_title(&preview.window().title);
                self.preview = Some(preview);
                cx.request_frame();
            }
            Err(wrong) => {
                tell::failed(&Failure::usage(wrong.to_string()));
                cx.quit();
            }
        }
    }

    /// Shows what has come of the files since the last time.
    fn read_news(&mut self, cx: &mut Shell) {
        // Only the last one counts.
        let last = self.news.try_iter().last();
        let Some(News::Program(program)) = last else {
            return;
        };
        let Some(preview) = &mut self.preview else {
            self.first = Some(*program);
            return;
        };
        if let Err(wrong) = preview.load(*program, cx.now()) {
            tell::failed(&Failure::usage(wrong.to_string()));
        }
        self.pastes.clear();
        cx.set_text_input(None);
        cx.set_title(&preview.window().title);
    }

    /// Does what the program and its scene want from the terminal, and plans what comes next.
    fn after(&mut self, cx: &mut Shell) {
        while let Some(preview) = &mut self.preview {
            let (wishes, asks) = (preview.wishes(), preview.asks());
            if wishes.is_empty() && asks.is_empty() {
                let next = preview.next();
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
        let Some(preview) = &mut self.preview else {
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
                preview.answer(id, Answer::Files(Vec::new()));
            }
            Wish::SaveAs { id, .. } => {
                tell::note("A program in a terminal can't ask where to save.");
                preview.answer(id, Answer::Agreed(false));
            }
        }
    }

    fn close(&mut self, cx: &mut Shell) {
        if let Some(mut preview) = self.preview.take() {
            preview.end();
            // What the end of the program still wants.
            for wish in preview.wishes() {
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
            Event::Input(size @ Input::Resize { .. }) if self.preview.is_none() => {
                self.open(cx, size);
                true
            }
            Event::Input(input) => {
                let Some(preview) = &mut self.preview else {
                    return false;
                };
                preview.pass(cx.now());
                let is_q = matches!(&input, Input::Text(text) if text.as_str() == "q");
                let is_used = preview.input(input);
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
        let Some(preview) = &mut self.preview else {
            return;
        };
        let frame = preview.frame(target.time);
        target.screen().set_surface(preview.surface());
        target.show(preview.scene(), &frame);
        self.after(cx);
    }

    /// A time has come, a thread is ready, or there is another program.
    fn wake(&mut self, cx: &mut Shell) {
        self.read_news(cx);
        if let Some(preview) = &mut self.preview {
            preview.pass(cx.now());
            cx.request_frame();
        }
        self.after(cx);
    }

    fn notice(&mut self, cx: &mut Shell, notice: Notice) {
        let look = self.look(cx);
        let Some(preview) = &mut self.preview else {
            return;
        };
        preview.pass(cx.now());
        match notice {
            Notice::Appearance => preview.set_look(look),
            Notice::Clipboard(request, text) => {
                let at = self.pastes.iter().position(|(other, _)| *other == request);
                let text = text.map(|text| Str::new(&text));
                match at.map(|at| self.pastes.swap_remove(at).1) {
                    Some(Some(id)) => preview.answer(id, Answer::Text(text)),
                    Some(None) => {
                        if let Some(text) = text {
                            preview.input(Input::Paste(text));
                        }
                    }
                    None => {}
                }
            }
            Notice::Fonts => {
                self.joins.set(cx.capabilities().joins);
                preview.set_fonts(cx.fonts());
            }
            Notice::Suspended | Notice::Resumed => {}
        }
        cx.request_frame();
        self.after(cx);
    }
}
