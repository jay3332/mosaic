//! What a program asks for.

use std::ops::Range;
use std::path::PathBuf;

use crate::geometry::{Point, Rect, Size};

/// How the program runs.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Identifies the program to the system, such as `org.example.Notes`: the class of X11 windows, the app id of Wayland and the
    /// AppUserModelID of Windows. It should be the name of the `.desktop` file.
    pub id: String,
    /// Its name for people. Assistive technology says it.
    pub name: String,
    /// Keep running without windows. Otherwise closing the last one ends the program.
    pub keep_running: bool,
    /// Take part in what Linux does with the middle button of the mouse: it pastes what was selected last, in any program. Without this,
    /// [`Shell::read_primary_selection`](crate::Shell::read_primary_selection) finds nothing and
    /// [`Shell::write_primary_selection`](crate::Shell::write_primary_selection) does nothing, and the program doesn't talk with the desktop about it.
    /// Windows, macOS, iOS and Android don't have it.
    pub primary_selection: bool,
    /// The program is there only once for each user. When one with the same `id` runs already, that one gets these addresses with
    /// [`Notice::Open`](crate::Notice::Open), and [`run`](crate::run) comes back at once without calling the program. It is for an address as much as for
    /// the full path of a file. If the one that runs doesn't answer within two seconds, this one starts as well.
    ///
    /// For Linux, the BSDs and Windows. The other systems start a program only once anyway.
    pub once: Option<Vec<String>>,
}

/// Whether these addresses can go to a program that runs already. It asks this again, because anybody could have sent them.
#[cfg_attr(any(target_vendor = "apple", target_os = "android"), allow(dead_code))]
pub(crate) fn fits_once(addresses: &[String]) -> bool {
    const MOST: usize = 1000;
    const LONGEST: usize = 1 << 20;
    let all: usize = addresses.iter().map(String::len).sum();
    addresses.len() <= MOST && all <= LONGEST && !addresses.iter().any(|a| a.contains('\0'))
}

/// How a window's pixels get onto the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presentation {
    /// [`App::frame`](crate::App::frame) gets a buffer, and the shell shows it.
    #[default]
    Pixels,
    /// The program draws with a GPU into the handle from [`Shell::raw_window`](crate::Shell::raw_window). It still gets paced calls to
    /// [`App::frame`](crate::App::frame), with an empty buffer.
    External,
}

/// A picture for the title bar and the task switcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    /// Pixels per row.
    pub width: u32,
    /// Rows.
    pub height: u32,
    /// R, G, B, A bytes, not premultiplied.
    pub rgba: Vec<u8>,
}

impl Icon {
    /// Whether the number of bytes fits the size.
    pub fn is_valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.width <= 1024
            && self.height <= 1024
            && self.rgba.len() == self.width as usize * self.height as usize * 4
    }
}

/// A window to open. Phones have one window as large as the screen and use only `title` and `presentation`.
#[derive(Clone, Debug)]
pub struct WindowOptions {
    /// The title.
    pub title: String,
    /// Size of the content. It gets less where the desktop has less room for a window with its frame, unless `resizable` is false or `position`
    /// says where the window is.
    pub size: Size,
    /// The content never gets smaller.
    pub min_size: Option<Size>,
    /// Nor larger.
    pub max_size: Option<Size>,
    /// Where to put the content on the desktop. Usually left to the system, and Wayland doesn't allow it.
    pub position: Option<Point>,
    /// Whether the user can change the size.
    pub resizable: bool,
    /// Title bar and borders. Without them the program draws its own, with [`Shell::start_move`](crate::Shell::start_move) and
    /// [`Shell::start_resize`](crate::Shell::start_resize).
    pub decorations: bool,
    /// What is behind shows through pixels that aren't opaque.
    pub transparent: bool,
    /// The picture for the task switcher. macOS and Wayland take it from the installed program instead.
    pub icon: Option<Icon>,
    /// Start as large as the desktop allows.
    pub maximized: bool,
    /// Start in full screen.
    pub fullscreen: bool,
    /// Stay above this window, as a dialog.
    pub parent: Option<WindowId>,
    /// Who draws.
    pub presentation: Presentation,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            title: String::new(),
            size: Size::new(1280.0, 800.0),
            min_size: None,
            max_size: None,
            position: None,
            resizable: true,
            decorations: true,
            transparent: false,
            icon: None,
            maximized: false,
            fullscreen: false,
            parent: None,
            presentation: Presentation::Pixels,
        }
    }
}

impl WindowOptions {
    /// The size to open the window with, where there is so much room for its content. Nothing is known about a side of 0.
    #[cfg_attr(any(target_os = "ios", target_os = "android"), allow(dead_code))]
    pub(crate) fn first_size(&self, room: Size) -> Size {
        if !self.resizable || self.position.is_some() {
            return self.size;
        }
        let least = self.min_size.unwrap_or_default();
        let within = |wanted: f32, room: f32, least: f32| match room > 0.0 {
            true => wanted.min(room.max(least).max(1.0)),
            false => wanted,
        };
        Size::new(
            within(self.size.width, room.width, least.width),
            within(self.size.height, room.height, least.height),
        )
    }
}

/// Names a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(pub u32);

/// An edge or corner of a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Pointer shapes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cursor {
    /// Arrow.
    #[default]
    Arrow,
    /// Hand.
    Pointer,
    /// Text caret.
    Text,
    /// Open hand.
    Grab,
    /// Closed hand.
    Grabbing,
    /// Crosshair.
    Crosshair,
    /// Move in any direction.
    Move,
    /// Resize sideways.
    ResizeHorizontal,
    /// Resize up and down.
    ResizeVertical,
    /// Resize from the top left or bottom right corner.
    ResizeFalling,
    /// Resize from the top right or bottom left corner.
    ResizeRising,
    /// Not possible.
    NotAllowed,
    /// Busy.
    Wait,
    /// None.
    Hidden,
}

impl Edge {
    /// The pointer shape over it.
    pub fn cursor(self) -> Cursor {
        match self {
            Self::Top | Self::Bottom => Cursor::ResizeVertical,
            Self::Left | Self::Right => Cursor::ResizeHorizontal,
            Self::TopLeft | Self::BottomRight => Cursor::ResizeFalling,
            Self::TopRight | Self::BottomLeft => Cursor::ResizeRising,
        }
    }
}

/// What a text field is for. It chooses the on-screen keyboard and what may be remembered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Purpose {
    /// Anything.
    #[default]
    Text,
    /// Mail address.
    Email,
    /// Web address.
    Url,
    /// Phone number.
    Phone,
    /// Whole number.
    Number,
    /// Number with a fraction.
    Decimal,
    /// Something to look for.
    Search,
    /// Password. Never suggested or learned.
    Password,
    /// Code that was sent to the user.
    OneTimeCode,
    /// Name of a person.
    Name,
    /// Name for signing in.
    Username,
    /// First name.
    GivenName,
    /// Last name.
    FamilyName,
    /// Company.
    Organization,
    /// Street and number.
    Street,
    /// Town.
    City,
    /// State or province.
    Region,
    /// Postal code.
    PostalCode,
    /// Country.
    Country,
    /// Name on a card.
    CardName,
    /// Number of a card.
    CardNumber,
    /// When a card ends.
    CardExpiry,
    /// Digits on the back of a card.
    CardCode,
}

/// The text field that has the focus, for input methods and on-screen keyboards.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextInput {
    /// Where the caret is. Candidate windows open next to it.
    pub caret: Rect,
    /// What the field is for.
    pub purpose: Purpose,
    /// Whether Enter starts a new line.
    pub multiline: bool,
    /// Whether Enter sends what was written all the same, and only Shift with it starts a line. Phones write that on the key.
    pub enter_submits: bool,
    /// The content around the caret, without the composition: the field's text or, when that is long, the paragraph. Phones need it for
    /// suggestions and autocorrection.
    pub text: String,
    /// The selected part of `text` in bytes, from where it was started to where the caret is.
    pub selection: (usize, usize),
}

impl TextInput {
    /// The selection as a range that lies inside the text, on character boundaries.
    #[cfg_attr(
        not(any(
            target_vendor = "apple",
            target_os = "android",
            test,
            all(unix, feature = "wayland")
        )),
        allow(dead_code)
    )]
    pub(crate) fn selected(&self) -> Range<usize> {
        let floor = |mut i: usize| {
            i = i.min(self.text.len());
            while !self.text.is_char_boundary(i) {
                i -= 1;
            }
            i
        };
        let (a, b) = (floor(self.selection.0), floor(self.selection.1));
        a.min(b)..a.max(b)
    }
}

/// A message that the system shows for the program, also while its windows are out of sight.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notification {
    /// The first line.
    pub title: String,
    /// What is under it. Signs such as `<b>` have no meaning here: people see them as they are.
    pub text: String,
    /// The words on its buttons. More than two or three have no room on most systems. Some servers on Linux show none.
    pub actions: Vec<String>,
    /// What it is about, in the words of the program, such as `/chats/7`. A click on it that no [`NotificationEvent`](crate::NotificationEvent) can tell
    /// of comes as [`Notice::Place`](crate::Notice::Place) with this: the program has ended meanwhile, or the system has shown it at its time.
    pub place: String,
}

/// What a file dialog is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DialogKind {
    /// Choose one file.
    #[default]
    Open,
    /// Choose several.
    OpenMany,
    /// Choose a folder.
    Folder,
    /// Choose where to save.
    Save,
}

/// A dialog in which the user chooses files.
#[derive(Clone, Debug, Default)]
pub struct Dialog {
    /// What for.
    pub kind: DialogKind,
    /// The title. The system's own when empty.
    pub title: String,
    /// Names of kinds of files with their extensions without dots: `("Pictures", ["png", "jpg"])`. All files when empty.
    pub filters: Vec<(String, Vec<String>)>,
    /// The folder to start in.
    pub folder: Option<PathBuf>,
    /// The suggested name when saving.
    pub name: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selections_stay_inside_the_text() {
        let mut input = TextInput {
            text: "aäb".into(),
            selection: (99, 2),
            ..TextInput::default()
        };
        assert_eq!(input.selected(), 1..4);
        input.selection = (3, 3);
        assert_eq!(input.selected(), 3..3);
    }

    #[test]
    fn icons_need_the_right_number_of_bytes() {
        let icon = |width, height, n| Icon {
            width,
            height,
            rgba: vec![0; n],
        };
        assert!(icon(2, 3, 24).is_valid());
        assert!(!icon(2, 3, 23).is_valid());
        assert!(!icon(0, 3, 0).is_valid());
        assert!(!icon(65536, 65536, 0).is_valid());
    }

    #[test]
    fn a_window_fits_on_a_smaller_screen() {
        let usual = WindowOptions::default();
        let first = |options: &WindowOptions, width: f32, height: f32| {
            let size = options.first_size(Size::new(width, height));
            (size.width, size.height)
        };
        assert_eq!(first(&usual, 1920.0, 1040.0), (1280.0, 800.0));
        assert_eq!(first(&usual, 1366.0, 700.0), (1280.0, 700.0));
        assert_eq!(first(&usual, 1024.0, 738.0), (1024.0, 738.0));
        assert_eq!(first(&usual, 0.0, 0.0), (1280.0, 800.0), "nobody knows");
        let least = WindowOptions {
            min_size: Some(Size::new(1100.0, 300.0)),
            ..usual.clone()
        };
        assert_eq!(first(&least, 1024.0, 738.0), (1100.0, 738.0));
        let fixed = WindowOptions {
            resizable: false,
            ..usual.clone()
        };
        assert_eq!(first(&fixed, 1024.0, 738.0), (1280.0, 800.0));
        let placed = WindowOptions {
            position: Some(Point::new(0.0, 0.0)),
            ..usual
        };
        assert_eq!(first(&placed, 1024.0, 738.0), (1280.0, 800.0));
    }
}
