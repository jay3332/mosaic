//! What a program for the command line shows below the prompt, with `cli.show`: the second window of its app, for as long as somebody takes to
//! answer. `front/line.rs` and `front/terminal.rs` of mosaic_rt do the same for finished programs.

use std::io::{self, IsTerminal};

use mosaic_interp::Look;
use mosaic_interp::platform::{Answer, OperationId, Request};
use mosaic_ir::CompId;
use mosaic_scene::{Input, Str};
use mosaic_tools::run::system::Wish;
use mosaic_tui::{App, Event, Notice, Options, RequestId, Shell, Target};

use crate::line::Program;
use crate::{Show, streams, world};

/// Shows the window until the program has its answer, or nobody wants to give one. `false` if the terminal can't be used.
pub(crate) fn show(program: &mut Program, how: &Show, asked: OperationId) -> bool {
    let app = program.session.program().app.as_ref();
    let Some(comp) = app
        .and_then(|app| app.windows.get(1))
        .map(|window| window.comp)
    else {
        return false;
    };
    let mut prompt = Prompt {
        program,
        how,
        comp,
        asked,
        window: None,
        next: None,
        is_last: false,
        pastes: Vec::new(),
    };
    let options = Options {
        full_screen: false,
        ..Options::default()
    };
    let done = mosaic_tui::run(options, &mut prompt);
    let window = prompt.window;
    program.wakes(None);
    if let Some(window) = window {
        program.session.runtime().close(window);
    }
    done.is_ok() && window.is_some()
}

/// Whether the keys belong to what is shown, and not to a program that reads its input.
pub(crate) fn has_keys() -> bool {
    io::stdin().is_terminal()
}

struct Prompt<'a> {
    program: &'a mut Program,
    how: &'a Show,
    comp: CompId,
    /// Who waits for the end of this.
    asked: OperationId,
    window: Option<u32>,
    /// When its scene wants the next frame.
    next: Option<f64>,
    /// The next picture is the one that stays.
    is_last: bool,
    /// Operations that wait for the clipboard, and those requests that are for a text field.
    pastes: Vec<(RequestId, Option<OperationId>)>,
}

impl Prompt<'_> {
    fn open(&mut self, cx: &Shell, size: Input) {
        self.program.joins.set(cx.capabilities().joins);
        self.look(cx);
        let runtime = self.program.session.runtime();
        self.window = runtime.open(self.comp, Vec::new());
        if let Some(window) = self.window {
            runtime.input(window, size);
        }
    }

    fn look(&mut self, cx: &Shell) {
        let now = cx.appearance();
        let look = self.how.look(Look {
            dark: now.dark,
            reduced_motion: now.reduced_motion,
            can_hover: false,
            ..Look::default()
        });
        self.program.session.set_look(look);
    }

    /// Does what the program and its scene want from the terminal, and plans what comes next.
    fn after(&mut self, cx: &mut Shell) {
        let Some(window) = self.window else {
            // It has stopped, or there is nothing to show.
            return cx.quit();
        };
        loop {
            let wishes = self.program.desk.wishes();
            let asks = self.program.session.runtime().window_scene(window);
            let asks = asks.take_asks();
            if wishes.is_empty() && asks.is_empty() {
                break;
            }
            if let Some(request) = cx.answer(asks) {
                self.pastes.push((request, None));
            }
            for wish in wishes {
                self.fulfill(cx, wish);
            }
        }
        if self.program.has_ended() {
            return cx.quit();
        }
        if !self.is_last && self.program.streams.borrow().asked != Some(self.asked) {
            // The focus is for whoever types. What the program did with the answer is in the picture, too.
            self.is_last = true;
            let scene = self.program.session.runtime().window_scene(window);
            scene.focus(None, false);
            cx.request_frame();
        }
        let due = self.program.session.runtime().wake_at();
        match due.into_iter().chain(self.next).reduce(f64::min) {
            Some(due) if due <= cx.now() => cx.request_frame(),
            next => cx.wake_at(next),
        }
    }

    fn fulfill(&mut self, cx: &mut Shell, wish: Wish) {
        match wish {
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
            Wish::Ask(id, request) => {
                if let Request::Share { text, url, .. } = &request {
                    cx.write_clipboard(&world::shared_text(text, url));
                }
                let answer = world::refused(&request);
                self.program.session.runtime().finished(id, answer);
            }
        }
    }
}

impl App for Prompt<'_> {
    fn start(&mut self, cx: &mut Shell) {
        self.program.wakes(Some(cx.waker()));
    }

    fn event(&mut self, cx: &mut Shell, event: Event) -> bool {
        self.program.go_on(cx.now());
        let is_used = match (event, self.window) {
            (Event::CloseRequested, _) => {
                // The terminal gives Ctrl+C as a key now. It means what it does for any other program.
                streams::interrupt();
                true
            }
            (Event::Input(size @ Input::Resize { .. }), None) => {
                self.open(cx, size);
                true
            }
            (Event::Input(input), Some(window)) => {
                self.program.session.runtime().input(window, input)
            }
            (Event::Input(_), None) => false,
        };
        cx.request_frame();
        self.after(cx);
        is_used
    }

    fn frame(&mut self, cx: &mut Shell, mut target: Target<'_>) {
        let Some(window) = self.window else {
            return;
        };
        let runtime = self.program.session.runtime();
        let frame = runtime.frame(window, target.time);
        self.next = frame.next;
        let scene = runtime.window_scene(window);
        let surface = scene.backdrop();
        target.screen().set_surface(surface);
        target.show(scene, &frame);
        if self.is_last {
            return cx.quit();
        }
        self.after(cx);
    }

    fn wake(&mut self, cx: &mut Shell) {
        self.program.go_on(cx.now());
        cx.request_frame();
        self.after(cx);
    }

    fn notice(&mut self, cx: &mut Shell, notice: Notice) {
        let Some(window) = self.window else {
            return;
        };
        self.program.go_on(cx.now());
        match notice {
            Notice::Appearance => self.look(cx),
            Notice::Clipboard(request, text) => {
                let at = self.pastes.iter().position(|(other, _)| *other == request);
                let text = text.map(|text| Str::new(&text));
                let runtime = self.program.session.runtime();
                match at.map(|at| self.pastes.swap_remove(at).1) {
                    Some(Some(id)) => runtime.finished(id, Answer::Text(text)),
                    Some(None) => {
                        if let Some(text) = text {
                            runtime.input(window, Input::Paste(text));
                        }
                    }
                    None => {}
                }
            }
            Notice::Fonts => {
                self.program.joins.set(cx.capabilities().joins);
                let scene = self.program.session.runtime().window_scene(window);
                *scene.fonts() = cx.fonts();
                scene.fonts_changed();
            }
            Notice::Suspended | Notice::Resumed => {}
        }
        cx.request_frame();
        self.after(cx);
    }
}
