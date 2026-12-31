//! Running in a terminal, with `mosaic_tui`.

use mosaic_scene::{Input, Scene};
use mosaic_tui::{App, Event, Notice, Options, RequestId, Shell, Target};

use super::with;
use crate::abi;
use crate::ops::{self, Answer, Sharing};
use crate::runtime::at_work;
use crate::services::{self, Wish};
use crate::turns::{self, Appearance, Turns};

/// Gives the terminal back before the process ends.
pub(super) fn leave() {
    mosaic_tui::restore();
}

/// Operations that wait for the clipboard, and those requests that are for a text field.
pub(super) type Pastes = Vec<(RequestId, Option<ops::Ticket>)>;

/// The program in the terminal: its first window.
struct Program {
    app: &'static abi::App,
    is_open: bool,
    turns: Turns,
    /// When the scene wants its next frame.
    next_frame: Option<f64>,
    pastes: Pastes,
    appearance: Appearance,
}

pub(super) fn appearance_of(cx: &Shell) -> Appearance {
    let now = cx.appearance();
    Appearance {
        dark: now.dark,
        reduced_motion: now.reduced_motion,
        right_to_left: turns::is_rtl(),
        can_hover: false,
        text_size: 0,
        high_contrast: false,
    }
}

impl Program {
    /// Does what the program and its scene want from the terminal, and plans what comes next.
    fn after(&mut self, cx: &mut Shell) {
        loop {
            for wish in services::wishes() {
                self.fulfill(cx, wish);
            }
            if !self.is_open {
                return;
            }
            let asks = at_work(0, Scene::take_asks);
            if let Some(request) = cx.answer(asks) {
                self.pastes.push((request, None));
            }
            if !with(|rt| rt.wishes.is_empty()) {
                continue;
            }
            break;
        }
        if self.turns.have_passed() {
            cx.request_frame();
        }
        // There is only one time to wake up at, so it is the first of both.
        let next = turns::wake_at().into_iter().chain(self.next_frame);
        match next.reduce(f64::min) {
            // The frame does it.
            Some(time) if time <= cx.now() => cx.request_frame(),
            next => cx.wake_at(next),
        }
    }

    fn fulfill(&mut self, cx: &mut Shell, wish: Wish) {
        match wish {
            Wish::Title(_, title) => cx.set_title(&title),
            Wish::Close(_) => self.close(cx),
            wish => fulfill(cx, &mut self.pastes, wish),
        }
    }

    fn close(&mut self, cx: &mut Shell) {
        if std::mem::replace(&mut self.is_open, false) {
            turns::end();
            // What the end of the program still wants, such as text for the clipboard.
            for wish in services::wishes() {
                if !matches!(wish, Wish::Close(_)) {
                    self.fulfill(cx, wish);
                }
            }
        }
        cx.quit();
    }
}

/// Does what a program in a terminal wants from the system, except for what belongs to its window.
pub(super) fn fulfill(cx: &mut Shell, pastes: &mut Pastes, wish: Wish) {
    match wish {
        // `services::later` has its own thread.
        Wish::Title(..)
        | Wish::Window(_)
        | Wish::Close(_)
        | Wish::Tap(_)
        | Wish::Plan(..)
        | Wish::Withdraw(_) => {}
        Wish::OpenUrl(url) => {
            cx.open_url(&url);
        }
        Wish::Copy { ticket, text } => {
            cx.write_clipboard(&text);
            ops::finish(ticket, Answer::Done(true));
        }
        Wish::Paste(ticket) => {
            let request = cx.read_clipboard();
            pastes.push((request, Some(ticket)));
        }
        Wish::AskToNotify(ticket) => super::ask_to_notify(ticket),
        Wish::Notify {
            ticket,
            title,
            text,
        } => super::notify(ticket, title, text),
        Wish::Share {
            ticket, text, url, ..
        } => {
            cx.write_clipboard(&services::shared_text(&text, &url));
            ops::finish(ticket, Answer::Shared(Sharing::Copied));
        }
        // Nobody can be asked for a file here, the clipboard has only text, and the window belongs to another program.
        wish @ (Wish::Choose { .. }
        | Wish::PastePicture(_)
        | Wish::CopyPicture { .. }
        | Wish::Pick { .. }
        | Wish::SaveAs { .. }
        | Wish::Message(_)
        | Wish::FullScreen { .. }) => {
            services::refuse(&wish);
        }
    }
}

/// Gives what was on the clipboard to whoever has asked for it.
pub(super) fn clipboard_said(
    window: usize,
    pastes: &mut Pastes,
    request: RequestId,
    text: Option<String>,
) {
    let at = pastes.iter().position(|paste| paste.0 == request);
    match at.map(|at| pastes.swap_remove(at).1) {
        Some(Some(ticket)) => ops::finish(ticket, Answer::Text(text)),
        Some(None) => {
            let text = mosaic_scene::Str::new(&text.unwrap_or_default());
            turns::input(window, Input::Paste(text));
        }
        None => {}
    }
}

impl App for Program {
    fn start(&mut self, cx: &mut Shell) {
        let waker = cx.waker();
        ops::set_waker(move || waker.wake());
        super::begin(self.app, cx.appearance().language.clone());
    }

    fn event(&mut self, cx: &mut Shell, event: Event) -> bool {
        turns::pass_time(cx.now());
        let used = match event {
            Event::Input(size @ Input::Resize { .. }) if !self.is_open => {
                self.appearance = appearance_of(cx);
                self.is_open = true;
                turns::open(Scene::new(cx.fonts()), size, self.appearance);
                super::places::show();
                cx.request_frame();
                true
            }
            Event::Input(_) if !self.is_open => false,
            Event::Input(input) => {
                let used = turns::input(0, input);
                cx.request_frame();
                used
            }
            Event::CloseRequested => {
                if !self.is_open || turns::may_close(0, false) {
                    self.close(cx);
                } else {
                    cx.request_frame();
                }
                true
            }
        };
        self.after(cx);
        used
    }

    fn frame(&mut self, cx: &mut Shell, mut target: Target<'_>) {
        if !self.is_open {
            return;
        }
        turns::arrivals();
        let time = target.time;
        let frame = turns::frame(0, time);
        at_work(0, |scene| {
            // A light program in a dark terminal gets a background of its own.
            let surface = scene.backdrop();
            let screen = target.screen();
            screen.set_surface(surface);
            target.show(scene, &frame);
        });
        self.next_frame = frame.next.filter(|next| *next > time);
        if self.next_frame != frame.next {
            cx.request_frame();
        }
        self.after(cx);
    }

    fn wake(&mut self, cx: &mut Shell) {
        if !self.is_open {
            return;
        }
        turns::pass_time(cx.now());
        turns::arrivals();
        cx.request_frame();
        self.after(cx);
    }

    fn notice(&mut self, cx: &mut Shell, notice: Notice) {
        if !self.is_open {
            return;
        }
        turns::pass_time(cx.now());
        match notice {
            Notice::Appearance => {
                self.appearance = appearance_of(cx);
                turns::appearance(self.appearance);
            }
            Notice::Clipboard(request, text) => {
                clipboard_said(0, &mut self.pastes, request, text);
            }
            Notice::Fonts => at_work(0, |scene| {
                *scene.fonts() = cx.fonts();
                scene.fonts_changed();
            }),
            Notice::Suspended => _ = turns::input(0, Input::WindowShown(false)),
            Notice::Resumed => _ = turns::input(0, Input::WindowShown(true)),
        }
        cx.request_frame();
        self.after(cx);
    }
}

pub(super) fn run(app: &'static abi::App) -> Result<(), String> {
    let options = Options {
        title: super::title_of(app).to_owned(),
        ..Options::default()
    };
    let mut program = Program {
        app,
        is_open: false,
        turns: Turns::new(),
        next_frame: None,
        pastes: Vec::new(),
        appearance: Appearance::default(),
    };
    #[cfg(any(feature = "picture", feature = "camera"))]
    crate::images::IS_SLOW.store(true, std::sync::atomic::Ordering::Relaxed);
    let result = mosaic_tui::run(options, &mut program);
    if program.is_open {
        // Only the first picture was written, because there is no terminal.
        turns::end();
    }
    result.map_err(|error| error.to_string())
}
