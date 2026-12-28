//! What a program for the command line shows below the prompt, with `cli.show`: the second window of its app, for as long as somebody takes to
//! answer. `mosaic run` has the same in `prompt.rs` of mosaic_preview.

use std::io::{self, IsTerminal};

use mosaic_scene::{Input, Scene};
use mosaic_tui::{App, Event, Notice, Options, Shell, Target};

use super::line;
use super::terminal::{Pastes, appearance_of, clipboard_said, fulfill};
use crate::ops::{self, Ticket};
use crate::runtime::at_work;
use crate::services::{self, Wish};
use crate::streams;
use crate::turns::{self, Appearance, Turns};

/// Shows the window until the program has its answer, or nobody wants to give one. `false` if the terminal can't be used.
pub(super) fn show(asked: Ticket) -> bool {
    let mut prompt = Prompt {
        asked,
        window: None,
        turns: Turns::new(),
        next_frame: None,
        is_last: false,
        pastes: Vec::new(),
        appearance: Appearance::default(),
    };
    let options = Options {
        full_screen: false,
        ..Options::default()
    };
    let done = mosaic_tui::run(options, &mut prompt);
    if let Some(window) = prompt.window {
        turns::close(window);
    }
    done.is_ok() && prompt.window.is_some()
}

/// Whether the keys belong to what is shown, and not to a program that reads its input.
pub(super) fn has_keys() -> bool {
    io::stdin().is_terminal()
}

struct Prompt {
    /// Who waits for the end of this.
    asked: Ticket,
    window: Option<usize>,
    turns: Turns,
    /// When its scene wants the next frame.
    next_frame: Option<f64>,
    /// The next picture is the one that stays.
    is_last: bool,
    pastes: Pastes,
    appearance: Appearance,
}

impl Prompt {
    /// Does what the program and its scene want from the terminal, and plans what comes next.
    fn after(&mut self, cx: &mut Shell) {
        let Some(window) = self.window else {
            return;
        };
        loop {
            let wishes = services::wishes();
            let asks = at_work(window, Scene::take_asks);
            if wishes.is_empty() && asks.is_empty() {
                break;
            }
            if let Some(request) = cx.answer(asks) {
                self.pastes.push((request, None));
            }
            for wish in wishes {
                if !matches!(wish, Wish::Title(..) | Wish::Close(_)) {
                    fulfill(cx, &mut self.pastes, wish);
                }
            }
        }
        if line::has_ended() {
            return cx.quit();
        }
        if !self.is_last && !line::is_asked(self.asked) {
            // The focus is for whoever types. What the program did with the answer is in the picture, too.
            self.is_last = true;
            at_work(window, |scene| scene.focus(None, false));
            cx.request_frame();
        }
        if self.turns.have_passed() {
            cx.request_frame();
        }
        match turns::wake_at()
            .into_iter()
            .chain(self.next_frame)
            .reduce(f64::min)
        {
            Some(time) if time <= cx.now() => cx.request_frame(),
            next => cx.wake_at(next),
        }
    }

    /// Goes on with what has come.
    fn go_on(&self, cx: &Shell) {
        turns::pass_time(cx.now());
        turns::arrivals();
        if !has_keys() {
            line::read();
        }
        turns::timers();
    }
}

impl App for Prompt {
    fn start(&mut self, cx: &mut Shell) {
        let waker = cx.waker();
        ops::set_waker(move || waker.wake());
    }

    fn event(&mut self, cx: &mut Shell, event: Event) -> bool {
        self.go_on(cx);
        let is_used = match (event, self.window) {
            (Event::CloseRequested, _) => {
                // The terminal gives Ctrl+C as a key now. It means what it does for any other program.
                streams::interrupt();
                if self.window.is_none() {
                    cx.quit();
                }
                true
            }
            (Event::Input(size @ Input::Resize { .. }), None) => {
                self.appearance = appearance_of(cx);
                let scene = Scene::new(cx.fonts());
                let places = turns::open_all([(1, scene, size)], self.appearance);
                self.window = places.first().copied();
                true
            }
            (Event::Input(input), Some(window)) => turns::input(window, input),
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
        let time = target.time;
        let frame = turns::frame(window, time);
        at_work(window, |scene| {
            let surface = scene.backdrop();
            target.screen().set_surface(surface);
            target.show(scene, &frame);
        });
        self.next_frame = frame.next;
        if self.is_last {
            return cx.quit();
        }
        self.after(cx);
    }

    fn wake(&mut self, cx: &mut Shell) {
        self.go_on(cx);
        cx.request_frame();
        self.after(cx);
    }

    fn notice(&mut self, cx: &mut Shell, notice: Notice) {
        let Some(window) = self.window else {
            return;
        };
        self.go_on(cx);
        match notice {
            Notice::Appearance => {
                self.appearance = appearance_of(cx);
                turns::appearance(self.appearance);
            }
            Notice::Clipboard(request, text) => {
                clipboard_said(window, &mut self.pastes, request, text);
            }
            Notice::Fonts => at_work(window, |scene| {
                *scene.fonts() = cx.fonts();
                scene.fonts_changed();
            }),
            Notice::Suspended | Notice::Resumed => {}
        }
        cx.request_frame();
        self.after(cx);
    }
}
