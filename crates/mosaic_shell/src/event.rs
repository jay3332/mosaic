//! What happens to windows and to the program.

use std::ops::Range;
use std::path::PathBuf;

use mosaic_abi::{NoLocation, Place};

use crate::clipboard::{Content, Form};
use crate::geometry::{Metrics, Point};
use crate::key::{Modifiers, NamedKey, Physical};

/// Something that happened to one window. Times are those of [`Shell::now`](crate::Shell::now).
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The size, the scale, the safe area or the on-screen keyboard changed. A frame follows without being asked for.
    Resized(Metrics),
    /// The window was moved: the position of its content on the desktop, in logical pixels. Wayland and phones don't tell.
    Moved(Point),
    /// How the window is shown changed.
    State(WindowState),
    /// It got or lost the keyboard focus. Keys held when the focus is lost send no release.
    Focus(bool),
    /// Someone wants the window closed. It stays open until [`Shell::close_window`](crate::Shell::close_window).
    CloseRequested,
    /// A mouse, finger or pen.
    Pointer(Pointer),
    /// A mouse wheel or a trackpad.
    Wheel(Wheel),
    /// A key went down or up.
    Key(Key),
    /// Modifier keys changed. Sent before the event they belong to.
    Modifiers(Modifiers),
    /// Text from an input method, a dead key, an on-screen keyboard or dictation. Only while there is a
    /// [`TextInput`](crate::TextInput).
    Ime(Ime),
    /// Files or text dragged from another program.
    Drop(Drop),
    /// A screen reader or another assistive program wants something done.
    #[cfg(feature = "accessibility")]
    Accessibility(Box<accesskit::ActionRequest>),
}

/// How a window is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowState {
    /// As large as the desktop allows. A window that fills only a part of the screen, such as a half, isn't.
    pub maximized: bool,
    /// Without anything else on the screen.
    pub fullscreen: bool,
    /// Minimized, or known not to be visible. It gets no frames until this ends.
    pub hidden: bool,
    /// It is only `hidden` because other windows are in front of all of it, or because it is on another desktop. Only macOS tells this apart.
    pub covered: bool,
}

/// What is pointing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PointerKind {
    /// A mouse, trackpad or trackball.
    #[default]
    Mouse,
    /// A finger.
    Touch,
    /// A stylus.
    Pen,
}

/// What a pointer did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PointerPhase {
    /// Moved, with or without buttons.
    #[default]
    Move,
    /// A button was pressed, or the finger or pen touched the screen.
    Down,
    /// A button was released, or the finger or pen was lifted.
    Up,
    /// It left the window. While a button is held the window keeps getting its movement instead.
    Leave,
    /// The system took over, for example for a gesture. Whatever began with `Down` never happened.
    Cancel,
}

/// A button of a mouse or pen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Button {
    /// Usually the left one, and the contact of a finger or pen.
    Primary = 1,
    /// Usually the right one, or the button on a pen.
    Secondary = 2,
    /// The wheel.
    Middle = 4,
    /// Back, at the side.
    Back = 8,
    /// Forward, at the side.
    Forward = 16,
}

/// The buttons held down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Buttons(pub u8);

impl Buttons {
    /// Whether this one is held.
    pub const fn has(self, button: Button) -> bool {
        self.0 & button as u8 != 0
    }

    /// Whether any is held.
    pub const fn any(self) -> bool {
        self.0 != 0
    }

    /// Adds or removes one.
    pub fn set(&mut self, button: Button, held: bool) {
        if held {
            self.0 |= button as u8;
        } else {
            self.0 &= !(button as u8);
        }
    }
}

/// A mouse, finger or pen at a moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pointer {
    /// What it is.
    pub kind: PointerKind,
    /// Tells fingers apart. Only the mouse has 0.
    pub id: u32,
    /// What it did.
    pub phase: PointerPhase,
    /// Where. Outside the window while a button is held and it is dragged out.
    pub position: Point,
    /// The button that went down or up.
    pub button: Option<Button>,
    /// The buttons held after this event.
    pub buttons: Buttons,
    /// 0 to 1. Without a sensor 0.5 while pressed, otherwise 0, as on the web.
    pub pressure: f32,
    /// How a pen leans to the right and towards the user, in degrees from -90 to 90.
    pub tilt: (f32, f32),
    /// The other end of the pen.
    pub eraser: bool,
    /// Modifier keys held.
    pub modifiers: Modifiers,
    /// When, in milliseconds.
    pub time: f64,
}

/// What [`Wheel::delta`] counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WheelUnit {
    /// Notches of a mouse wheel times the lines each scrolls, usually three, which are 100px. Wheels with a finer resolution send fractions.
    Lines,
    /// Logical pixels, from trackpads.
    Pixels,
}

/// Where in a movement a wheel event is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WheelPhase {
    /// A wheel, or a device that doesn't tell.
    #[default]
    Single,
    /// Fingers touched the trackpad.
    Started,
    /// They moved.
    Moved,
    /// They were lifted. Where the system doesn't add momentum itself, this is the moment to start it.
    Ended,
    /// The system lets the movement run out (macOS).
    Momentum,
    /// And that ended.
    MomentumEnded,
}

/// Movement of a wheel or trackpad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    /// Positive when the content's right or lower end should come into view, as on the web.
    pub delta: Point,
    /// What `delta` counts.
    pub unit: WheelUnit,
    /// Where in a movement it is.
    pub phase: WheelPhase,
    /// Where the pointer is.
    pub position: Point,
    /// Modifier keys held.
    pub modifiers: Modifiers,
    /// When, in milliseconds.
    pub time: f64,
}

/// A key press or release.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Key {
    /// Down or up.
    pub pressed: bool,
    /// What the key means.
    pub named: NamedKey,
    /// For [`NamedKey::Character`] and [`NamedKey::Dead`]: the character on the key in the current layout, with the Shift and Alt that
    /// are held.
    pub character: String,
    /// For the same keys: the character without any other key held, in lower case. When the layout has no Latin letters it is the one on
    /// a US keyboard, so that shortcuts work everywhere.
    pub base: String,
    /// What it types into a text field. Empty for releases, for shortcuts, and when an input method uses the key.
    pub text: String,
    /// Where the key is.
    pub physical: Physical,
    /// Sent again because it is held.
    pub repeat: bool,
    /// Whether the platform's shortcut key is held: Command on Apple systems, Control elsewhere (but not as part of AltGr).
    pub shortcut: bool,
    /// Modifier keys held, including this one for a press.
    pub modifiers: Modifiers,
    /// When, in milliseconds.
    pub time: f64,
}

/// Text input that isn't a plain key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ime {
    /// Text being composed, to be shown underlined at the caret but not part of the content yet. It replaces the previous one; an empty one ends
    /// the composition, and what it stood for is there again.
    Preedit {
        /// The text.
        text: String,
        /// The caret or the part being converted, in bytes of `text`. None hides the caret.
        cursor: Option<Range<usize>>,
        /// It is shown instead of this part of [`TextInput::text`](crate::TextInput::text) and not of the selection, in bytes: a word that is
        /// already there and is composed again, as the keyboards of Android do it with the word at the caret. It stays the same until the end.
        replace: Option<Range<usize>>,
    },
    /// Text to insert at the selection, or instead of what was replaced by the text being composed. It also ends the composition.
    Commit {
        /// The text.
        text: String,
        /// Replace this part of [`TextInput::text`](crate::TextInput::text) instead, in bytes: autocorrection, or an accent chosen for the letter
        /// before. The caret goes behind the new text, as always.
        replace: Option<Range<usize>>,
    },
    /// The keyboard moved the selection in [`TextInput::text`](crate::TextInput::text), in bytes.
    Select(Range<usize>),
}

/// Files or text being dragged over a window from another program.
#[derive(Clone, Debug, PartialEq)]
pub enum Drop {
    /// It entered or moved. A window accepts anything; what it can't use it ignores.
    Over(Point),
    /// It left, or the user gave up.
    Left,
    /// It was let go.
    Dropped {
        /// Where.
        position: Point,
        /// Files and folders.
        files: Vec<PathBuf>,
        /// Text, when it wasn't files.
        text: Option<String>,
    },
}

/// Something that happened to the program rather than to one window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// [`Shell::appearance`](crate::Shell::appearance) changed.
    Appearance,
    /// The answer to [`Shell::read_clipboard`](crate::Shell::read_clipboard) or
    /// [`Shell::read_primary_selection`](crate::Shell::read_primary_selection): text, or none when there is none.
    Clipboard(RequestId, Option<String>),
    /// The answer to [`Shell::clipboard_forms`](crate::Shell::clipboard_forms): the forms that are there, none when the clipboard is empty.
    /// Most systems keep the order of the program that has copied, which is the best first, but GNOME turns it around.
    ClipboardForms(RequestId, Vec<Form>),
    /// The answer to [`Shell::read_clipboard_as`](crate::Shell::read_clipboard_as). None when it isn't there in this form any more, or when the other
    /// program hasn't given it. It comes from another program, so it may be anything: a picture that is broken, or HTML that wants to do harm.
    ClipboardContent(RequestId, Option<Content>),
    /// The answer to [`Shell::open_dialog`](crate::Shell::open_dialog): empty when it was cancelled.
    Dialog(RequestId, Vec<PathBuf>),
    /// Something happened to the notification with this number, from [`Shell::show_notification`](crate::Shell::show_notification).
    Notification(RequestId, NotificationEvent),
    /// The user clicked a notification of an earlier run, or one that was planned, with this [`Notification::place`](crate::Notification::place). Only
    /// after [`Shell::hear_places`](crate::Shell::hear_places), and never on Linux.
    Place(String),
    /// Files or addresses the system wants opened with this program (macOS, iOS, Android).
    Open(Vec<String>),
    /// The program went to the background and may be ended without another word: save what matters. Windows have no surface
    /// until `Resumed` (iOS, Android).
    Suspended,
    /// It is back.
    Resumed,
    /// Memory is short: free what can be made again.
    LowMemory,
    /// The answer to [`Shell::ask_location`](crate::Shell::ask_location).
    LocationAllowed(Result<(), NoLocation>),
    /// Where the device is, from [`Shell::locate`](crate::Shell::locate) on: the first place, and each new one. After an error nothing more comes, and nothing
    /// tries again by itself.
    Location(Result<Place, NoLocation>),
    /// The screen doesn't stay on, or not any longer, after [`Shell::keep_awake`](crate::Shell::keep_awake). Nothing tries again by itself.
    NotAwake(NotAwake),
    /// Something was chosen in the menus of [`Shell::set_menus`](crate::Shell::set_menus): its number.
    Menu(u32),
    /// The computer goes to sleep: save what matters, now and in this call. It sleeps when the call returns, or when the patience of the system ends:
    /// after 5 seconds on Linux, 2 on Windows and 30 on macOS, if nobody has set it otherwise. Only for programs with
    /// [`Shell::watch_session`](crate::Shell::watch_session), and never on phones, which say `Suspended`.
    Sleep,
    /// It is awake again. On Linux and macOS the clock of [`Shell::now`](crate::Shell::now) stood still meanwhile.
    Wake,
    /// The user logs out or the computer is switched off, and the program will be ended: save what matters, now and in this call. The system waits a
    /// few seconds for it. This comes once. Only for programs with [`Shell::watch_session`](crate::Shell::watch_session), and never on phones.
    Ending,
}

/// Why the screen can't be kept on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotAwake {
    /// There is nothing on this system that does it.
    Unsupported,
    /// The system has said no.
    Refused,
}

/// What happened to a notification. After any of these but `Shown` it is gone, and nothing more comes for its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationEvent {
    /// The system has it. Whether people see it at once, later or only in a list is up to them.
    Shown,
    /// Nobody will see it: there is no service for it, or the user doesn't allow it.
    Refused,
    /// The user clicked it, and expects to see what it is about: [`Shell::focus_window`](crate::Shell::focus_window) may bring a window to the front
    /// now. macOS and phones do that themselves.
    Clicked,
    /// The user clicked the button at this place in [`Notification::actions`](crate::Notification::actions).
    Action(usize),
    /// The user put it away, or its time was over. Not every system tells: a Flatpak doesn't hear of it.
    Closed,
    /// The system will show it at its time, also when the program has ended: [`Shell::plan_notification`](crate::Shell::plan_notification). Nothing more
    /// comes for its number.
    Planned,
    /// The system shows none at a time, but the program can do it itself with [`Shell::show_notification`](crate::Shell::show_notification) when the
    /// time has come. Nothing was planned.
    Unplanned,
}

/// Connects a request to its answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RequestId(pub u32);

/// Says what the user prefers.
#[derive(Clone, Debug, PartialEq)]
pub struct Appearance {
    /// Dark colors.
    pub dark: bool,
    /// Less movement.
    pub reduced_motion: bool,
    /// Stronger contrast.
    pub high_contrast: bool,
    /// The color that the user has chosen for buttons, selections and the like: red, green and blue, in sRGB. Where a system has another shade of it
    /// for dark colors, it is that one while they are dark. None when the system has no such color (iOS, Android before 12, GNOME before 47).
    pub accent: Option<[u8; 3]>,
    /// How much larger than usual the user wants text to be, from 0.5 to 4. This is about text of the usual size, and large text can do with less.
    /// It is 1 on macOS, which has no such setting for all programs, and for GNOME in X11, where the setting is a part of [`Metrics::scale`] already.
    pub text_scale: f32,
    /// The first of the user's languages, as a BCP 47 tag such as `pt-BR`. `en` when unknown.
    pub language: String,
    /// The main pointer can be over something without pressing it: a mouse, a trackpad or a pen, and not a finger.
    pub can_hover: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            dark: false,
            reduced_motion: false,
            high_contrast: false,
            accent: None,
            text_scale: 1.0,
            language: "en".into(),
            // TODO: a mouse at a tablet, and computers that are used with fingers.
            can_hover: !cfg!(any(target_os = "ios", target_os = "android")),
        }
    }
}

/// What the system says about the size of text, within limits that a program can deal with.
#[cfg(not(target_os = "macos"))]
pub(crate) fn text_scale(said: f32) -> f32 {
    if said.is_finite() {
        said.clamp(0.5, 4.0)
    } else {
        1.0
    }
}
