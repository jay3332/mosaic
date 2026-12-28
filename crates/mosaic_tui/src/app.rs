//! What a program implements, and what it is given. The same as in `mosaic_shell`, as far as terminals have it.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use mosaic_abi::Address;
use mosaic_scene::{Ask, Frame, Input, Point, Scene, Size as PxSize};
use mosaic_text::{Cells, FontDb};

use crate::caps::Capabilities;
use crate::screen::{CELL_HEIGHT, CELL_WIDTH, Screen};
use crate::sys;

/// A program in a terminal, which is its only window. It is called on the thread that called [`run`](crate::run), and
/// never while a call is still going on.
pub trait App {
    /// Called once, when the terminal is ready.
    fn start(&mut self, cx: &mut Shell);

    /// Something happened. Returns whether the program made use of it, as [`Scene::input`] does.
    ///
    /// That matters for keys: one that types and isn't used comes again as [`Input::Text`]. Ctrl+C asks the program to
    /// close if it has no other use for it, or if it is pressed twice; Ctrl+Z stops it until the shell continues it, and
    /// Ctrl+L paints everything again.
    fn event(&mut self, cx: &mut Shell, event: Event) -> bool;

    /// Paints. Called after [`Shell::request_frame`] was, and when the terminal needs it.
    fn frame(&mut self, cx: &mut Shell, target: Target<'_>);

    /// The time given to [`Shell::wake_at`] came, or a [`Waker`] was used, or both.
    fn wake(&mut self, cx: &mut Shell) {
        let _ = cx;
    }

    /// Something happened to the program as a whole.
    fn notice(&mut self, cx: &mut Shell, notice: Notice) {
        let _ = (cx, notice);
    }
}

/// For a program that has something to say when it has ended.
impl<A: App + ?Sized> App for &mut A {
    fn start(&mut self, cx: &mut Shell) {
        (**self).start(cx);
    }

    fn event(&mut self, cx: &mut Shell, event: Event) -> bool {
        (**self).event(cx, event)
    }

    fn frame(&mut self, cx: &mut Shell, target: Target<'_>) {
        (**self).frame(cx, target);
    }

    fn wake(&mut self, cx: &mut Shell) {
        (**self).wake(cx);
    }

    fn notice(&mut self, cx: &mut Shell, notice: Notice) {
        (**self).notice(cx, notice);
    }
}

/// How a program runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// The title of the window that the terminal is in. It gets its own back at the end.
    pub title: String,
    /// Take the whole terminal, as an editor does. Otherwise the program gets as many lines as it needs below the
    /// prompt, and they stay there when it ends: for questions in scripts. The mouse stays the terminal's own then.
    pub full_screen: bool,
    /// The least number of columns and rows that the program can be used with. In a smaller terminal, a message asks for
    /// more room.
    pub least: (i32, i32),
    /// Take the mouse, if it takes the whole terminal. Selecting text with it needs Shift then.
    pub mouse: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            title: String::new(),
            full_screen: true,
            least: (1, 1),
            mouse: true,
        }
    }
}

/// Something that happened in the terminal. Times are those of [`Shell::now`].
#[derive(Clone, Debug)]
pub enum Event {
    /// For [`Scene::input`]. The first one is [`Input::Resize`].
    Input(Input),
    /// Someone wants the program to end. It goes on until [`Shell::quit`].
    CloseRequested,
}

/// Something that happened to the program as a whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// [`Shell::appearance`] changed.
    Appearance,
    /// The answer to [`Shell::read_clipboard`]: text, or none when there is none or the terminal keeps it to itself.
    Clipboard(RequestId, Option<String>),
    /// The program is going to be stopped, and may never be continued.
    Suspended,
    /// It goes on.
    Resumed,
    /// Letters have other widths than before: give the scene [`Shell::fonts`], and call [`Scene::fonts_changed`].
    Fonts,
}

/// Connects a request to its answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RequestId(pub u32);

/// Says what the person prefers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Appearance {
    /// The terminal has dark colors.
    pub dark: bool,
    /// Less movement: colors that change step by step can't be shown.
    pub reduced_motion: bool,
    /// The language, as a BCP 47 tag such as `pt-BR`. `en` when unknown.
    pub language: String,
}

/// Where a frame is painted.
pub struct Target<'a> {
    pub(crate) screen: &'a mut Screen,
    pub(crate) least: (i32, i32),
    /// When the frame will be seen, on the clock of [`Shell::now`]. For [`Scene::frame`].
    pub time: f64,
}

impl Target<'_> {
    /// Paints what [`Scene::frame`] says has changed.
    pub fn show(&mut self, scene: &Scene, frame: &Frame) {
        self.show_all(&[scene], frame);
    }

    /// The same for scenes that lie over each other, the lowest first. The frame says what has changed in any of them.
    pub fn show_all(&mut self, scenes: &[&Scene], frame: &Frame) {
        let (columns, rows) = self.screen.size();
        if columns < self.least.0 || rows < self.least.1 {
            let size = |(columns, rows)| format!("{columns} \u{d7} {rows}");
            let (has, needs) = (size((columns, rows)), size(self.least));
            return self
                .screen
                .say(&["More room, please", &format!("{has} \u{2192} {needs}")]);
        }
        self.screen.show_all(scenes, frame);
    }

    /// The cells.
    pub fn screen(&mut self) -> &mut Screen {
        self.screen
    }
}

/// Wakes the program from any thread: [`App::wake`] is called soon after. Several uses before that count as one.
#[derive(Clone)]
pub struct Waker {
    wake: Option<Arc<sys::Wake>>,
    /// How many times Ctrl+C was read, but not given to the program yet: it may be busy with what came before it.
    interrupts: Arc<AtomicUsize>,
}

impl Waker {
    pub(crate) fn new(wake: Option<Arc<sys::Wake>>) -> Self {
        Self {
            wake,
            interrupts: Arc::default(),
        }
    }

    /// Wakes the program. Does nothing when it has ended.
    pub fn wake(&self) {
        if let Some(wake) = &self.wake {
            wake.wake();
        }
    }

    /// Whether somebody has pressed Ctrl+C and the program hasn't heard of it yet, because it is busy. Another thread can ask this to stop
    /// work that may have no end. The program gets the key afterwards. On Windows it is only known when the program has begun with
    /// what was pressed at the same time.
    pub fn is_interrupted(&self) -> bool {
        self.interrupts.load(Ordering::Acquire) > 0
            || self.wake.as_ref().is_some_and(|wake| wake.is_interrupted())
    }

    /// This was read, and will be given to the program.
    pub(crate) fn has_read(&self, input: &[u8]) {
        let count = interrupts(input);
        if count > 0 {
            self.interrupts.fetch_add(count, Ordering::Release);
        }
    }

    /// The program gets Ctrl+C now.
    pub(crate) fn has_heard(&self) {
        let left = self.interrupts.load(Ordering::Acquire).saturating_sub(1);
        self.interrupts.store(left, Ordering::Release);
    }

    /// The program has got everything.
    pub(crate) fn has_heard_all(&self) {
        self.interrupts.store(0, Ordering::Release);
    }
}

/// How many times Ctrl+C is in what a terminal has sent. The longer form comes from those that tell all keys apart.
pub(crate) fn interrupts(input: &[u8]) -> usize {
    const LONG: &[u8] = b"\x1b[99;5u";
    input.iter().filter(|byte| **byte == 3).count()
        + input
            .windows(LONG.len())
            .filter(|keys| *keys == LONG)
            .count()
}

/// Something to do for the terminal after a call.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Wish {
    Title(String),
    Copy(String),
    ReadClipboard(RequestId),
    AskColors,
    Bell,
    Suspend,
}

/// The terminal, as a program sees it.
pub struct Shell {
    pub(crate) capabilities: Capabilities,
    /// Columns and rows.
    pub(crate) size: (i32, i32),
    pub(crate) wants_frame: bool,
    pub(crate) wake_at: Option<f64>,
    pub(crate) quits: bool,
    pub(crate) wishes: Vec<Wish>,
    /// The cell with the caret.
    pub(crate) caret: Option<(i32, i32)>,
    pub(crate) waker: Waker,
    pub(crate) requests: u32,
    pub(crate) appearance: Appearance,
}

impl Shell {
    pub(crate) fn new(capabilities: Capabilities, waker: Waker) -> Self {
        let mut shell = Self {
            capabilities: Capabilities::default(),
            size: (0, 0),
            wants_frame: true,
            wake_at: None,
            quits: false,
            wishes: Vec::new(),
            caret: None,
            waker,
            requests: 0,
            appearance: Appearance {
                dark: true,
                reduced_motion: false,
                language: language(sys::var),
            },
        };
        shell.set_capabilities(capabilities);
        shell
    }

    /// Whether the appearance is different now.
    pub(crate) fn set_capabilities(&mut self, capabilities: Capabilities) -> bool {
        let before = self.appearance.clone();
        self.appearance.dark = capabilities.is_dark();
        self.appearance.reduced_motion = capabilities.colors < crate::Depth::True;
        self.capabilities = capabilities;
        self.appearance != before
    }

    /// Fonts for a scene in this terminal: with them it uses cells.
    pub fn fonts(&self) -> FontDb {
        FontDb::cells(Cells {
            width: CELL_WIDTH,
            height: CELL_HEIGHT,
            joins: self.capabilities.joins,
        })
    }

    /// What the terminal can do.
    pub fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    /// Columns and rows.
    pub fn cells(&self) -> (i32, i32) {
        self.size
    }

    /// Changes the title of the window that the terminal is in.
    pub fn set_title(&mut self, title: &str) {
        self.wishes.push(Wish::Title(title.into()));
    }

    /// Asks for a call to [`App::frame`]. Asking inside `frame` continues an animation.
    pub fn request_frame(&mut self) {
        self.wants_frame = true;
    }

    /// Milliseconds on a clock that never goes back. Its zero is when the program started.
    pub fn now(&self) -> f64 {
        now()
    }

    /// Calls [`App::wake`] at this time, once. A new time replaces the old one, and none cancels it.
    pub fn wake_at(&mut self, time: Option<f64>) {
        self.wake_at = time;
    }

    /// Does what [`Frame::next`] asks for.
    pub fn follow(&mut self, frame: &Frame, time: f64) {
        match frame.next {
            Some(next) if next <= time => self.request_frame(),
            next => self.wake_at(next),
        }
    }

    /// A handle for other threads.
    pub fn waker(&self) -> Waker {
        self.waker.clone()
    }

    /// Ends the program after this call, and one last frame if it asked for one.
    pub fn quit(&mut self) {
        self.quits = true;
    }

    /// Stops the program after this call until the shell continues it, as Ctrl+Z does.
    pub fn suspend(&mut self) {
        self.wishes.push(Wish::Suspend);
    }

    /// Rings.
    pub fn ring(&mut self) {
        self.wishes.push(Wish::Bell);
    }

    /// Says where the caret of the text field with the focus is, in px. The cursor of the terminal goes there, and with
    /// it the windows of input methods and the attention of screen readers. None hides it.
    pub fn set_text_input(&mut self, caret: Option<(Point, PxSize)>) {
        self.caret = caret.map(|(at, size)| {
            // Carets are thin, and end up at the end of a cell if there is no other place.
            let column = ((at.x + 0.75) / CELL_WIDTH).floor() as i32;
            // As views are: half a cell more is still the same line.
            let middle = (at.y + size.height / 2.0) / CELL_HEIGHT;
            (column, (middle - 1.0 / 64.0).floor() as i32)
        });
    }

    /// Asks for the text on the clipboard. It arrives as [`Notice::Clipboard`].
    pub fn read_clipboard(&mut self) -> RequestId {
        self.requests = self.requests.wrapping_add(1);
        let id = RequestId(self.requests);
        self.wishes.push(Wish::ReadClipboard(id));
        id
    }

    /// Puts text on the clipboard.
    pub fn write_clipboard(&mut self, text: &str) {
        self.wishes.push(Wish::Copy(text.into()));
    }

    /// Opens an address in the program that the person prefers for it. Only `http`, `https`, `mailto`, `tel` and `sms`
    /// are allowed, because content may choose the address: see [`Address`]. False when it isn't or nothing can open it, as through SSH.
    pub fn open_url(&mut self, url: &str) -> bool {
        let Some(Address::Outside(url)) = Address::read(url) else {
            return false;
        };
        sys::open_url(&url.replace(' ', "%20"))
    }

    /// What the person prefers. [`Notice::Appearance`] tells when it changes.
    pub fn appearance(&self) -> &Appearance {
        &self.appearance
    }

    /// Does what a scene asks its window for. Returns a request if it wants something pasted: when
    /// [`Notice::Clipboard`] answers it, the text goes to the scene as [`Input::Paste`].
    pub fn answer(&mut self, asks: Vec<Ask>) -> Option<RequestId> {
        let mut paste = None;
        for ask in asks {
            match ask {
                Ask::Copy(text) => self.write_clipboard(&text),
                Ask::Paste => paste = Some(self.read_clipboard()),
                // Terminals show the pointer as they like.
                Ask::Cursor(_) => {}
                Ask::TextInput(field) => self.set_text_input(field.map(|field| field.caret)),
                Ask::Open(link) => {
                    self.open_url(&link);
                }
            }
        }
        paste
    }
}

pub(crate) fn now() -> f64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// `de_DE.UTF-8` as `de-DE`.
fn language(var: impl Fn(&str) -> Option<String>) -> String {
    let names = ["LC_ALL", "LC_MESSAGES", "LANG"];
    let set = names
        .iter()
        .filter_map(|name| var(name))
        .find(|v| !v.is_empty());
    let set = set.unwrap_or_default();
    let name = set.split(['.', '@']).next().unwrap_or_default();
    match name {
        "" | "C" | "POSIX" => "en".into(),
        name => name.replace('_', "-"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages() {
        let of = |name: &'static str, value: &'static str| {
            language(move |n| (n == name).then(|| value.to_string()))
        };
        assert_eq!(of("LANG", "pt_BR.UTF-8"), "pt-BR");
        assert_eq!(of("LC_ALL", "C.UTF-8"), "en");
        assert_eq!(of("LC_ALL", ""), "en");
        assert_eq!(of("LC_MESSAGES", "de_DE@euro"), "de-DE");
    }

    #[test]
    fn interrupts_that_wait() {
        assert_eq!(interrupts(b"a\x1b[99;5ub\x03\x03"), 3);
        assert_eq!(interrupts(b"c\x1b[99;1u\x1b[1;5C"), 0);
        let waker = Waker::new(None);
        let there = waker.clone();
        waker.has_read(b"ab");
        assert!(!there.is_interrupted());
        waker.has_read(b"a\x03\x03");
        assert!(there.is_interrupted());
        waker.has_heard();
        assert!(there.is_interrupted());
        waker.has_heard();
        assert!(!there.is_interrupted());
        // One that nobody has counted.
        waker.has_heard();
        waker.has_read(b"\x03");
        assert!(there.is_interrupted());
        waker.has_heard_all();
        assert!(!there.is_interrupted());
    }

    #[test]
    fn caret_cells() {
        let mut shell = Shell::new(Capabilities::default(), Waker::new(None));
        let mut at = |x, y| {
            shell.set_text_input(Some((Point::new(x, y), PxSize::new(1.5, 16.0))));
            shell.caret
        };
        assert_eq!(at(0.0, 0.0), Some((0, 0)));
        assert_eq!(at(24.0, 32.0), Some((3, 2)));
        // Between two lines, where the field is in the upper one.
        assert_eq!(at(8.0, 40.0), Some((1, 2)));
        assert_eq!(at(8.0, 41.0), Some((1, 3)));
        // At the end of a field, where it was moved to the left by its own width.
        assert_eq!(at(30.5, 32.0), Some((3, 2)));
    }
}
