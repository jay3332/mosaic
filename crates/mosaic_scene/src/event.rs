//! What goes in and out: raw input from a window, and events for the program.

use std::sync::Arc;

use mosaic_abi::Around;

use crate::{NodeId, Str};

/// A point or a movement in px.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Point {
    /// Toward the right.
    pub x: f32,
    /// Down.
    pub y: f32,
}

/// Width and height in px.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Size {
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

impl Point {
    /// Makes a point.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

impl Size {
    /// Makes a size.
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

impl From<mosaic_layout::Point> for Point {
    fn from(p: mosaic_layout::Point) -> Self {
        Self::new(p.x, p.y)
    }
}

impl From<mosaic_layout::Size> for Size {
    fn from(s: mosaic_layout::Size) -> Self {
        Self::new(s.width, s.height)
    }
}

impl From<Size> for mosaic_layout::Size {
    fn from(s: Size) -> Self {
        Self::new(s.width, s.height)
    }
}

/// Modifier keys held down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Modifiers {
    /// Shift.
    pub shift: bool,
    /// Control.
    pub control: bool,
    /// Alt or Option.
    pub alt: bool,
    /// Command on Apple systems, the Windows key elsewhere.
    pub meta: bool,
}

/// What is pointing. Numbered as in the standard library.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum PointerKind {
    /// Mouse or trackpad.
    #[default]
    Mouse,
    /// A finger.
    Touch,
    /// A pen.
    Pen,
    /// Enter, Space or the menu key, on what has the focus.
    Keyboard,
    /// Assistive technology, such as a screen reader.
    Assistive,
}

/// The kind of system a program runs on, for what people expect to be different: shortcuts, how far a word goes, and the
/// handles of selected text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum System {
    /// macOS, iOS and their relatives.
    Apple,
    /// Windows.
    Windows,
    /// Linux, Android and everything else.
    #[default]
    Other,
}

/// A button. Numbered as in the standard library.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Button {
    /// Usually the left one, a finger, or the tip of a pen.
    #[default]
    Primary,
    /// Usually the right one.
    Secondary,
    /// The wheel.
    Middle,
}

/// Input from a window. Positions are relative to its top left corner, in px, times in ms.
#[derive(Clone, Debug)]
pub enum Input {
    /// A pointer did something.
    Pointer {
        /// When.
        time: f64,
        /// What it did.
        action: PointerAction,
        /// Where.
        position: Point,
        /// What it is.
        kind: PointerKind,
        /// Tells fingers apart.
        id: i32,
        /// The button that went down or up.
        button: Button,
        /// 0 to 1.
        pressure: f32,
        /// Keys held.
        modifiers: Modifiers,
    },
    /// A wheel or trackpad moved.
    Wheel {
        /// When.
        time: f64,
        /// Where the pointer is.
        position: Point,
        /// How far the content should move, in px.
        delta: Point,
        /// A device that reports small steps with its own momentum, so nothing is smoothed.
        precise: bool,
        /// Keys held.
        modifiers: Modifiers,
    },
    /// A key went down.
    Key {
        /// When.
        time: f64,
        /// Which.
        key: Key,
    },
    /// A key was let go. Where nobody tells that, send it right after each [`Input::Key`].
    KeyUp {
        /// When.
        time: f64,
        /// Which. Only `named` and `base` count.
        key: Key,
    },
    /// A key that is only held with others, such as Shift, went down or was let go. Alt alone leads to a bar of menus and back. Nothing is missing
    /// where nobody tells this. Don't send it again while a key is held.
    HeldKey {
        /// It is Alt, and not the one that types other characters.
        is_alt: bool,
        /// It went down.
        pressed: bool,
        /// Keys held, whether this one is among them or not.
        modifiers: Modifiers,
    },
    /// Text from the keyboard or an input method, after `Key` was not used.
    Text(Str),
    /// Text that an input method is still composing, with the selected part in characters. Empty ends composing, and what it
    /// stood for is there again.
    Compose {
        /// The text.
        text: Str,
        /// It is shown instead of this part of the text that was given with [`TextInputState`], in characters, and not of the
        /// selection: a word that is already there and is composed again. It is said each time.
        over: Option<(u32, u32)>,
        /// Start and end of the selection or caret.
        selection: Option<(u32, u32)>,
    },
    /// An input method puts text in the place of a part of the text it was given with [`TextInputState`], in characters: a
    /// correction, or an accent for the letter before. The caret goes behind it. It ends composing.
    Replace {
        /// Where the part begins.
        from: u32,
        /// And where it ends.
        to: u32,
        /// The text.
        text: Str,
    },
    /// An input method selects a part of the text it was given with [`TextInputState`], in characters: where the selection
    /// starts, and where the caret is.
    Select(u32, u32),
    /// The window gained or lost the keyboard.
    WindowFocus(bool),
    /// Somebody goes on in another part of the window, outside of this scene: nothing here has the focus any more, and Tab comes in again at an end.
    LeaveFocus,
    /// The window can be seen again, or it can't: it is minimized, or in a tab or a program in the background. One behind another window can be seen.
    WindowShown(bool),
    /// The window fills the screen now, or it doesn't any more.
    WindowFull(bool),
    /// The size of the window or how many device pixels a px has changed.
    Resize {
        /// The new size in px.
        size: Size,
        /// Device pixels per px.
        scale: f32,
        /// Parts covered by the system: top, right, bottom, left.
        insets: [f32; 4],
    },
    /// Something that can be dropped is dragged over the window, here, or no longer. [`Input::Drop`] ends this too.
    DragOver(Option<Point>),
    /// Things were dropped.
    Drop {
        /// Where.
        position: Point,
        /// What.
        items: Vec<DropItem>,
    },
    /// Text from the clipboard, after [`Ask::Paste`]. Without a text field it goes where [`Input::PasteItems`] goes.
    Paste(Str),
    /// What is on the clipboard, after an [`Ask::Paste`] with `items`. If there are files, only they count, and otherwise text, which goes into the
    /// field with the focus. The first view with a handler for `paste` gets the rest, from the focus outward.
    PasteItems(Vec<DropItem>),
    /// Assistive technology wants something done to a node.
    Assist {
        /// The node, as numbered in the accessibility tree.
        node: u64,
        /// What.
        action: AssistAction,
    },
}

/// What a pointer did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerAction {
    /// A button or finger went down.
    Down,
    /// Moved.
    Move,
    /// A button or finger went up.
    Up,
    /// Taken away by the system.
    Cancel,
    /// Left the window.
    Leave,
}

/// A key press.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Key {
    /// Which, for keys that don't type.
    pub named: NamedKey,
    /// What it types with the Shift and Alt that are held, also with a shortcut key.
    pub text: Str,
    /// What it types without any other key, in lower case. Always in Latin letters: if the keyboard has none, what this
    /// key types on an American one. Empty if it doesn't type.
    pub base: Str,
    /// Keys held.
    pub modifiers: Modifiers,
    /// Sent again because it is held.
    pub repeated: bool,
    /// The system's shortcut key is held.
    pub command: bool,
}

/// Keys that don't type a character. Numbered as in the standard library.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum NamedKey {
    #[default]
    Character,
    Enter,
    Tab,
    Space,
    Escape,
    Backspace,
    Delete,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Menu,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Other,
}

/// Something dropped onto a view, or pasted.
#[derive(Clone, Debug, PartialEq)]
pub enum DropItem {
    /// Text.
    Text(Str),
    /// A file or a folder. Nobody has looked into it.
    File(FileEntry),
    /// The bytes of a PNG file that is only on the clipboard. Another program has made them, so they can be anything.
    Picture(Arc<[u8]>),
}

/// A `File` of the library.
#[derive(Clone, Debug, PartialEq)]
pub struct FileEntry {
    /// Where it is, for whoever reads it.
    pub path: Str,
    /// The last part of the path.
    pub name: Str,
    /// How many bytes are in it.
    pub size: u64,
    /// When it was changed last, in ms since 1970.
    pub changed: Option<f64>,
    /// Whether it is a folder.
    pub is_folder: bool,
}

/// What assistive technology can do to a node.
#[derive(Clone, Debug, PartialEq)]
pub enum AssistAction {
    /// Press it.
    Press,
    /// Give it the focus.
    Focus,
    /// Next value.
    Increment,
    /// Previous value.
    Decrement,
    /// Replace the text.
    SetText(Str),
    /// Bring it into view.
    ScrollIntoView,
    /// Pick it up, if it can be carried or is a grip. Keys move it then. If something is picked up already, this puts it down.
    Move,
}

/// What comes with an event for the program.
#[derive(Clone, Debug, PartialEq)]
pub enum EventData {
    /// Nothing.
    None,
    /// `click`, `double_click`, `long_press`, `context_menu`, `pointer_*`
    Pointer(Pointer),
    /// The same for things in space.
    Hit(Box<SpaceHit>),
    /// `hover`
    Hover(bool),
    /// `drag`
    Drag(Drag),
    /// `drag` of a thing in space.
    SpaceDrag(Box<SpaceDrag>),
    /// `wheel`
    Wheel {
        /// How far.
        delta: Point,
        /// Keys held.
        modifiers: Modifiers,
        /// Where the pointer is, relative to the view's top start corner.
        position: Point,
    },
    /// `key`, `key_up`
    Key(Key),
    /// `resize`
    Size(Size),
    /// `scroll`
    Scroll {
        /// How far it is scrolled.
        offset: Point,
        /// Size of the visible part.
        viewport: Size,
        /// Size of everything inside.
        content: Size,
    },
    /// `pull`
    Pull {
        /// How far it is pulled down beyond its start, in px.
        distance: f32,
        /// The finger has just let go.
        let_go: bool,
    },
    /// `drop` of something from outside, and `paste`
    Drop(Vec<DropItem>),
    /// `drop` of something that a view of the window carries
    Carried(Carried),
    /// `change`
    Text(Str),
    /// `measure`
    Seen(Seen),
    /// `change` of a field whose program knows the selection: `selection_change` comes first, in the same turn.
    Edited {
        /// The new text.
        text: Str,
        /// What is selected in it.
        selection: TextRange,
    },
    /// `selection_change`
    Range(TextRange),
}

/// Where a thing in space was hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpaceHit {
    /// The place in the thing that hears of it. For what is under a thing that is dragged, it is the place in what that thing is in.
    pub at: [f32; 3],
    /// Where the surface looks to, counted in the same way, with the length 1.
    pub normal: [f32; 3],
    /// The place in the scene.
    pub scene_at: [f32; 3],
    /// What the scene would hear.
    pub pointer: Pointer,
}

/// A thing in space is dragged. All places count in what it is in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpaceDrag {
    /// What the scene would hear.
    pub pointer: Drag,
    /// What is where its `at` would be seen now, behind it.
    pub over: Option<SpaceHit>,
    /// Its `at` when it was taken.
    pub began: [f32; 3],
    /// Where the pointer took it.
    pub taken: [f32; 3],
    /// From where the pointer is seen.
    pub eye: [f32; 3],
    /// In which direction, with the length 1.
    pub way: [f32; 3],
}

/// A `TextRange` of the library: a part of a text, in characters. Of a secret, each dot is one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextRange {
    /// Where it begins.
    pub start: u32,
    /// Where it ends, never before that.
    pub end: u32,
    /// The caret is at its start.
    pub caret_first: bool,
}

/// How much room a scene in space has, and how much of its own space the things in it take.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    /// Its box without border and padding.
    pub size: Size,
    /// An upright cylinder with everything in it.
    pub around: Around,
    /// Something around it can scroll up or down.
    pub in_scroll: bool,
}

/// A view was let go where its value can go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Carried {
    /// The view that brings its value.
    pub from: NodeId,
    /// The view that carries the item behind the new place. Nothing at the end, and for what takes the value as a whole.
    pub before: Option<NodeId>,
    /// Which of the target's [`Takes`] it is.
    pub handler: usize,
}

/// What a handler for `drop` takes: see [`Scene::set_drops`](crate::Scene::set_drops).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Takes {
    /// The number of the type, or [`FILES`](Self::FILES).
    pub what: i32,
    /// The number of the type of `before`. 0 if the value goes onto the view as a whole.
    pub before: i32,
    /// There is a condition, which [`Host::may_drop`](crate::Host::may_drop) answers.
    pub is_asked: bool,
}

impl Takes {
    /// Files and text from other programs.
    pub const FILES: i32 = -1;
}

/// The items between which a value can go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Items {
    /// The view that has them as children.
    pub list: NodeId,
    /// Each item, and the view in it that carries its value, in order.
    pub items: Vec<(NodeId, NodeId)>,
    /// What comes after the last item in the same view.
    pub next: Option<NodeId>,
}

/// A pointer at a moment.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Pointer {
    /// Relative to the view's top start corner.
    pub position: Point,
    /// Relative to the window.
    pub window_position: Point,
    /// The view's size.
    pub view_size: Size,
    /// What it is.
    pub kind: PointerKind,
    /// The button.
    pub button: Button,
    /// 0 to 1.
    pub pressure: f32,
    /// Keys held.
    pub modifiers: Modifiers,
    /// Tells fingers apart.
    pub id: i32,
    /// 1 for a click, 2 for the second of a double click, …
    pub clicks: i32,
}

/// How far a drag is. Numbered as in the standard library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DragPhase {
    /// The first movement.
    Started,
    /// Another movement.
    Moved,
    /// Released.
    Ended,
    /// Taken away.
    Cancelled,
}

/// A press that moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    /// How far it is.
    pub phase: DragPhase,
    /// Where it began, relative to the view.
    pub start: Point,
    /// Where it is, relative to the view.
    pub position: Point,
    /// Movement since it began.
    pub offset: Point,
    /// Movement since the last report.
    pub delta: Point,
    /// px per second.
    pub velocity: Point,
    /// The view's size.
    pub size: Size,
    /// The drag has taken the press, so no click will follow.
    pub claimed: bool,
}

/// What the scene wants from the window it is in.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Put this text on the clipboard.
    Copy(Str),
    /// Send [`Input::Paste`] with the text on the clipboard, or nothing if there is none.
    Paste {
        /// A view wants files and pictures too: if there are some, send [`Input::PasteItems`] with them.
        items: bool,
    },
    /// Show this pointer.
    Cursor(mosaic_abi::Cursor),
    /// Turn text input on, with the place of the caret, or off. Phones show their keyboard.
    TextInput(Option<TextInputState>),
    /// Follow a link. An address that begins with `/` is for the router of the program: [`Scene::take_places`](crate::Scene::take_places).
    /// The system opens the others.
    Open(Str),
}

/// Where and what is being typed.
#[derive(Clone, Debug, PartialEq)]
pub struct TextInputState {
    /// Place of the caret in the window.
    pub caret: (Point, Size),
    /// What kind of text.
    pub kind: mosaic_abi::InputKind,
    /// Lines are allowed.
    pub multiline: bool,
    /// Enter submits all the same. Phones write "Send" on it.
    pub enter_submits: bool,
    /// The text in the field, without what is being composed. Phones correct and complete words with it. Empty if the
    /// field hides its characters.
    pub text: Str,
    /// Where in it the selection starts, and where the caret is, in characters.
    pub selection: (u32, u32),
}
