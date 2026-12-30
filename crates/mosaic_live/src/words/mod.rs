//! What a tool asks a program, and what a program answers.
//!
//! All sizes are in px and all times in ms. Views are numbers, which never name another view of the same window later, but mean something else
//! in another window. As text, everything is JSON.

mod json;
#[cfg(test)]
mod tests;

use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use mosaic_abi::{EventId, NodeKind, Role};
use mosaic_base::json::Json;

/// A program that can be looked at and used: a stage, or one that is running.
pub trait Program {
    /// Does what the question says, and then says what there is. The answer is of one moment: nothing happens in the program while it is made.
    fn ask(&mut self, question: &Question) -> Result<Moment, Lost>;
}

impl<P: Program + ?Sized> Program for &mut P {
    fn ask(&mut self, question: &Question) -> Result<Moment, Lost> {
        (**self).ask(question)
    }
}

impl<P: Program + ?Sized> Program for Box<P> {
    fn ask(&mut self, question: &Question) -> Result<Moment, Lost> {
        (**self).ask(question)
    }
}

/// Everything is optional. What there is, is done in the order of the fields.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Question {
    /// The window that all of it is about. Without it, the first one that is open.
    pub window: Option<u32>,
    /// What to do.
    pub act: Option<Act>,
    /// How long to wait then.
    pub wait: Option<Wait>,
    /// Views to find by name, also far outside of what can be seen.
    pub find: Vec<Named>,
    /// The views on the window.
    pub look: Option<Look>,
    /// What components have: all that are called this, `Row` or `Row[2]`, or the one with this [path](Instance::path). Those of the program
    /// itself that have a state for an empty text.
    pub state: Option<String>,
    /// What people will have trouble with, and what isn't as it would be elsewhere. This paints the window, so it takes longer than all
    /// the rest.
    pub notes: bool,
    /// A picture of the window.
    pub paint: Option<Paint>,
    /// What has happened after this [entry](Moment::entry). 0 is everything that the program still knows.
    pub since: Option<u64>,
    /// Everything that has happened in the last so many ms, one after the other.
    pub log: Option<f64>,
}

/// Something that a person would do. A whole gesture each but for [`Hold`](Self::Hold), so that nothing stays pressed when a tool goes away.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Clicks a view. What is around it is scrolled to show it, as for everything that is done with the mouse.
    Click {
        /// The view.
        view: u64,
        /// 2 for a double click.
        times: u8,
    },
    /// Presses a view with the secondary button of the mouse.
    ContextMenu(u64),
    /// Puts the mouse on a view.
    Hover(u64),
    /// Gives a view the focus.
    Focus(u64),
    /// Types a text.
    Type {
        /// The text field in which it replaces what is there, or a view with only one in it. Without it, the text goes to what has the focus.
        view: Option<u64>,
        /// The text.
        text: String,
    },
    /// Presses a key.
    Press(Keys),
    /// Presses a button of a gamepad, by its name in `PadButton`.
    Pad(String),
    /// Presses a key or a button that stays down. Whoever asks for it also lets it go.
    Hold(Held),
    /// Lets it go.
    Release(Held),
    /// Drags a view.
    Drag {
        /// The view.
        view: u64,
        /// To the right and down.
        by: [f32; 2],
    },
    /// Turns the wheel over a view.
    Scroll {
        /// The view.
        view: u64,
        /// How far its content goes on, to the right and down.
        by: [f32; 2],
    },
    /// Moves two fingers on a view.
    Pinch {
        /// The view.
        view: u64,
        /// How many times as far apart they end.
        times: f32,
    },
    /// Pastes this, as with the shortcut.
    Paste {
        /// Gets the focus first. Without it, what has the focus hears of it.
        view: Option<u64>,
        /// What is on the clipboard.
        what: Handed,
    },
    /// Drops this on a view.
    Drop {
        /// The view.
        view: u64,
        /// What another program lets go there.
        what: Handed,
    },
    /// Selects a part of a text field.
    Select {
        /// The text field, or a view with only one in it. Without it, the one with the focus is meant.
        view: Option<u64>,
        /// In characters. The caret is at the second place, and one behind the end is at the end.
        part: [u32; 2],
    },
    /// Makes the window as wide and as high as this.
    Resize([f32; 2]),
    /// Goes to the place before, as the button of a phone or a browser does it.
    Back,
    /// Gives a state another value.
    Set {
        /// Which one: `Board.filter` or `Row[2].draft`, also with the whole [path](Instance::path) of its component, or only `count` for a
        /// property of the component that is shown.
        cell: String,
        /// As `json.decode` reads it.
        value: Json,
    },
}

/// What another program gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Handed {
    /// A text.
    Text(String),
    /// Files or folders, by whole paths.
    Files(Vec<String>),
    /// The picture in this PNG file, without the file.
    Picture(String),
}

/// What can stay down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Held {
    /// A key.
    Key(Keys),
    /// A button of a gamepad, by its name in `PadButton`.
    Pad(String),
}

/// A key with those that are held.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    /// `enter`, `page_down`, or a letter.
    pub key: String,
    /// Shift is held.
    pub shift: bool,
    /// Control is held.
    pub control: bool,
    /// Alt, or Option on a Mac, is held.
    pub alt: bool,
    /// The key with the logo is held, which is Command on a Mac.
    pub meta: bool,
    /// The one for shortcuts is held: Command on a Mac, else Control.
    pub command: bool,
}

/// How long to wait.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wait {
    /// For what.
    pub until: Until,
    /// At most so many ms.
    pub within: f64,
    /// Not so long if nothing is left in the program that could bring it.
    pub gives_up: bool,
}

/// What to wait for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Until {
    /// Only that the time is over.
    #[default]
    Over,
    /// That nothing goes on by itself any more: no request, no motion, no timer that is due within the time. What goes on for ever, like a
    /// clock, doesn't count.
    Idle,
    /// That a view has this text in it.
    Text(String),
    /// That none has it any more.
    Gone(String),
}

/// How to say which views are meant, by the rules of tests: chapter 19 of the specification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Named {
    /// All with this role and this label. An empty label is any.
    Role(Role, String),
    /// The one with this `id`.
    Id(String),
    /// All that are called this, or say this while they are empty. Controls, if one of them is one.
    Text(String),
    /// Text fields with this label, or that say this while they are empty.
    Field(String),
}

/// Which views to tell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    /// Only this view and what is inside of it.
    pub inside: Option<u64>,
    /// At most so many: those that can be seen, and then those nearest to them.
    pub most: u32,
    /// Also how names find each of them ([`View::item`]). It takes time to find that out, and only what says why an action can't be done has a
    /// use for it.
    pub named: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            inside: None,
            most: 2_000,
            named: false,
        }
    }
}

/// How to paint a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Paint {
    /// Pixels for each px. Without it, as many as the window has. A program that is running always gives that many: only a stage can be
    /// laid out again without anybody seeing it.
    pub scale: Option<f32>,
    /// Only down to this height.
    pub down_to: Option<f32>,
}

/// A program at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moment {
    /// What is shown: `InviteRow`, or `Mail /message/1` for an app and the place in it.
    pub name: String,
    /// The window that this is about. It isn't among the [`windows`](Self::windows) any more if it was closed.
    pub window: u32,
    /// All windows that are open.
    pub windows: Vec<Window>,
    /// What is around the program, as options of the tools: `dark`, `locale` and `de`.
    pub around: Vec<(String, String)>,
    /// The time of the program since its start.
    pub now: f64,
    /// When its code goes on by itself, by the same clock. Nothing if it waits for a person or an answer.
    pub next: Option<f64>,
    /// Time stands still until the next question.
    pub is_still: bool,
    /// The files of the program have been changed since, but have mistakes now, so this is the program before that.
    pub is_old: bool,
    /// Why [`act`](Question::act) wasn't done.
    pub refused: Option<Refused>,
    /// What was typed or set by [`act`](Question::act) is a password, so nobody else may hear of it. Views and states have `•••` for it already.
    pub is_secret: bool,
    /// What came of [waiting](Question::wait) for more than some time.
    pub waited: Option<Waited>,
    /// The views for each name of [`find`](Question::find), in the order of the screen.
    pub found: Vec<Vec<u64>>,
    /// The views, each before what is inside of it. The window itself is the first. They are where they come to rest if something moves, and
    /// those on their way out aren't there.
    pub views: Vec<View>,
    /// How many views aren't told.
    pub left_out: u32,
    /// What has the focus, and all that is around it, from the inside out.
    pub focus: Vec<u64>,
    /// What [`Question::state`] asked for: services first, then components in the order of the screen.
    pub state: Vec<Instance>,
    /// How many more of them there are.
    pub state_left_out: u32,
    /// What people will have trouble with, if there were [notes](Question::notes) to be taken.
    pub problems: Vec<Problem>,
    /// Properties that nobody gave, with the values that were made up for them. With the notes.
    pub made_up: Vec<(String, String)>,
    /// What the program has asked for and has no answer to: `GET https://example.com/people`. With the notes.
    pub waits_for: Vec<String>,
    /// What it has printed since its start. With the notes.
    pub printed: Vec<String>,
    /// Files with errors that don't matter for what is shown. With the notes.
    pub left_out_files: Vec<String>,
    /// See [`Question::paint`].
    pub picture: Option<Pixels>,
    /// The number of the last thing that has happened.
    pub entry: u64,
    /// States that are different from how they were at [`Question::since`].
    pub changed: Vec<Changed>,
    /// Events that components of the program have sent since then.
    pub sent: Vec<Sent>,
    /// What went out of the program since then: requests, stored values, printed lines.
    pub happened: Vec<Happened>,
    /// What [`Question::log`] asked for, the oldest first.
    pub log: Vec<Logged>,
    /// How many lines there were before that.
    pub log_left_out: u64,
    /// For how many ms the program notes what happens. A program does that from the first time on that a tool looks at it.
    pub log_noted: f64,
    /// Why the program has stopped.
    pub stop: Option<Stop>,
}

/// Something that has happened in a program, with what came of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Logged {
    /// How many ms ago it began.
    pub ago: f64,
    /// `click button "Save"`, `a timer`, `asked for GET https://example.com`, `a late frame`.
    pub what: String,
    /// What came with it, such as the text of a field.
    pub data: String,
    /// A tool did it, and not a person.
    pub by_tool: bool,
    /// How often the same happened again directly after it. The rest is about all of them: the first and the last value of a state, and the
    /// most time.
    pub again: u32,
    /// How many ms there are from the first to the last of them.
    pub lasted: f64,
    /// How many ms the code needed.
    pub took: f64,
    /// How many views got something new.
    pub updated: u32,
    /// States that are different.
    pub changed: Vec<Changed>,
    /// Events that components of the program have sent.
    pub sent: Vec<Sent>,
    /// Why the program stopped, or a frame came late.
    pub why: Option<String>,
}

/// A window that is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Window {
    /// Its number.
    pub number: u32,
    /// The name that it has in the program, or that of its component.
    pub name: String,
    /// What stands above it.
    pub title: String,
    /// Width and height of what is inside.
    pub size: [f32; 2],
    /// Pixels for each px on its screen.
    pub scale: f32,
    /// How far down its views reach. Nothing if something is in front of them.
    pub bottom: Option<f32>,
}

/// A view as it is on the window.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// Never names another view later.
    pub number: u64,
    /// How many views are around it.
    pub depth: u32,
    /// What the scene knows it as.
    pub kind: NodeKind,
    /// The names of the components whose outermost view it is, or that of its kind.
    pub name: String,
    /// The program makes it itself, and not the library.
    pub is_own: bool,
    /// Where the program makes it.
    pub place: Option<Place>,
    /// What it is for people who can't see it. [`Role::None`] if there is nothing to say, or its kind says the same.
    pub role: Role,
    /// Its `id`.
    pub id: String,
    /// What it is called for people who can't see it.
    pub label: String,
    /// The label is only what the texts inside say.
    pub label_is_inside: bool,
    /// The text that it shows itself.
    pub text: String,
    /// What is typed or chosen.
    pub value: String,
    /// What is shown while nothing is typed.
    pub placeholder: String,
    /// More about what it does.
    pub hint: String,
    /// Where it is.
    pub spot: Spot,
    /// Space inside: at the top, at the end, at the bottom, at the start.
    pub pad: [f32; 4],
    /// Space between what is inside.
    pub gap: f32,
    /// Words of [`STATES`].
    pub states: Vec<&'static str>,
    /// 1 for all that isn't see-through.
    pub opacity: f32,
    /// How far it is scrolled, if there is more than what is on the screen.
    pub scroll: Option<Scrolled>,
    /// For a list that only makes the items on the screen: which ones, and how many there are.
    pub items: Option<(Vec<Range<u32>>, u32)>,
    /// Events that the program listens to.
    pub events: Vec<EventId>,
    /// As names find it. Nothing if they don't: it is hidden, behind a dialog, or says nothing by itself. Only for a [`Look`] that is
    /// `named`.
    pub item: Option<Item>,
}

/// Everything that [`View::states`] can say.
pub const STATES: [&str; 17] = [
    "checked",
    "unchecked",
    "mixed",
    "expanded",
    "collapsed",
    "selected",
    "disabled",
    "focused",
    "hovered",
    "pressed",
    "modal",
    "clip",
    "hidden",
    "inert",
    "leaving",
    "behind",
    "secret",
];

/// What names find a view by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// What it is.
    pub role: Role,
    /// What it is called.
    pub label: String,
    /// It, or something around it, can't be used.
    pub is_disabled: bool,
}

/// Where a view is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    /// Its top left corner in the window, and its width and height.
    At([f32; 4]),
    /// Somewhere in the text around it.
    Inline,
    /// Not in the window.
    Away,
    /// A layer that isn't open.
    Closed,
    /// Its container leaves it out.
    None,
    /// In the space of a scene, whose picture shows it.
    Space,
}

/// How far something is scrolled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scrolled {
    /// From the start: to the right and down.
    pub at: [f32; 2],
    /// How far it can go.
    pub most: [f32; 2],
}

/// A place in the source. As text: `src/main.mos:12:3`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    /// The file, from the folder of the program on.
    pub file: Arc<str>,
    /// The line and the column where it begins, from 1. Columns count characters.
    pub from: (u32, u32),
    /// The line and the column after its end.
    pub to: (u32, u32),
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.file, self.from.0, self.from.1)
    }
}

/// A component on the screen or a service, with what it has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Instance {
    /// What tools call it: `Row[2]`, or `todos` for a service.
    pub name: String,
    /// With all that is around it, which no other one has: `App/Page/[2]/Row`.
    pub path: String,
    /// In the order of the source.
    pub cells: Vec<Cell>,
}

/// A state or a property.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// What it is called.
    pub name: String,
    /// What it is.
    pub kind: CellKind,
    /// Its type, as in the source.
    pub ty: String,
    /// Its value, as it would be written in the program. A long one ends with `…`.
    pub value: String,
    /// How many items the value has, if it is a list, a set or a map.
    pub count: Option<usize>,
}

/// What a [`Cell`] is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CellKind {
    /// `state`. Only these can be set, and properties of a component that is shown by itself.
    #[default]
    State,
    /// `property`
    Property,
    /// `computed`
    Computed,
    /// `async computed`
    Async,
}

impl CellKind {
    /// Every one.
    pub const ALL: [Self; 4] = [Self::State, Self::Property, Self::Computed, Self::Async];

    /// As it is written in the source.
    pub const fn name(self) -> &'static str {
        match self {
            Self::State => "state",
            Self::Property => "property",
            Self::Computed => "computed",
            Self::Async => "async computed",
        }
    }
}

/// Something that people will have trouble with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Problem {
    /// What is wrong, in a word or two: `too small`.
    pub kind: String,
    /// What is wrong, with a way to solve it.
    pub message: String,
    /// The view.
    pub view: u64,
    /// Where the program makes it.
    pub place: Option<Place>,
}

/// Why something wasn't done.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Refused {
    /// In a sentence without its end, starting lower-case.
    pub why: String,
    /// The view that the mouse would hit instead, and all that is around it, from the inside out.
    pub hit: Vec<u64>,
    /// The view doesn't exist any more, so somebody who looks again may find another one.
    pub is_gone: bool,
}

/// What came of waiting.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Waited {
    /// How many ms it took.
    pub time: f64,
    /// It is as somebody wanted it. Otherwise the time is over, or nothing is left that could bring it.
    pub came: bool,
    /// The view that says the text, unless only several say it together.
    pub view: Option<u64>,
    /// What still goes on in the program, or will: what somebody could wait for before what never ends.
    pub open: Vec<Open>,
    /// How many more there are.
    pub open_left_out: usize,
}

/// Something that goes on by itself in a program, or will.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Open {
    /// `request`, `picture`, `timer`, `frames`, `work` for code in the background, `motion`, `pointer` for a hint or a long press that comes soon, or `change` for something that
    /// isn't on the window yet.
    pub kind: String,
    /// What it is, if there is more to say than where it is: `GET https://example.com/people`.
    pub what: String,
    /// Where the program waits for it, or makes what moves.
    pub place: Option<Place>,
    /// The view that moves.
    pub view: Option<u64>,
    /// In how many ms it comes, if that is known.
    pub due: Option<f64>,
    /// How many ms there are between two of them.
    pub every: Option<f64>,
    /// How often it has come back meanwhile.
    pub times: u32,
    /// It has no end.
    pub is_endless: bool,
    /// How many are just like it, besides itself.
    pub more: usize,
}

/// A state with another value than before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changed {
    /// Which one: `Row[2].draft`, or `todos.items` for a service.
    pub name: String,
    /// The instance with all that is around it: `App/Page/[2]/Row`.
    pub path: String,
    /// What is different about the value.
    pub parts: Vec<Differs>,
}

/// One difference between two values, as small as possible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Differs {
    /// Where it is, as a program would write it: `.name`, `[2].done`. Empty for all of the value.
    pub at: String,
    /// What it is.
    pub kind: Difference,
}

/// See [`Differs`]. Values are as they would be written in the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Difference {
    /// It has another value.
    Other {
        /// The one before.
        from: String,
        /// The one now.
        to: String,
    },
    /// Items that weren't there before, next to each other. `at` is the first one.
    New {
        /// The first few of them.
        items: Vec<String>,
        /// How many there are.
        count: usize,
    },
    /// Items that are gone, next to each other. `at` is where the first one was.
    Gone {
        /// The first few of them.
        items: Vec<String>,
        /// How many there are.
        count: usize,
    },
}

/// An event that a component of the program sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sent {
    /// The component, with the item that it is for if there are several: `Row[2]`.
    pub name: String,
    /// The instance with all that is around it: `App/Page/[2]/Row`.
    pub path: String,
    /// `rename("Milk")`
    pub event: String,
    /// How many of the same event came directly before it. Only the last one is here.
    pub before: usize,
}

/// Something that a program did to the world outside.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Happened {
    /// `asked for`, `printed`, `stored`, …
    pub kind: String,
    /// What: `GET https://example.com/people`.
    pub what: String,
}

/// Why a program has stopped.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stop {
    /// `int.overflow`
    pub code: String,
    /// What happened, for people.
    pub message: String,
    /// What to do about it, if that isn't plain.
    pub hint: Option<String>,
    /// Where, if known.
    pub place: Option<Place>,
    /// The line of the source that the place begins in, if the program knows it.
    pub line: String,
}

/// A picture of a window.
#[derive(Clone, PartialEq, Default)]
pub struct Pixels {
    /// Pixels from side to side.
    pub width: u32,
    /// Pixels from top to bottom.
    pub height: u32,
    /// Pixels for each px.
    pub scale: f32,
    /// In rows without gaps: red, green, blue and how solid it is, a byte each. The colors are multiplied by the last one.
    pub data: Vec<u8>,
}

impl fmt::Debug for Pixels {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}x{} pixels, {} for each px",
            self.width, self.height, self.scale
        )
    }
}

/// Which words there are. A larger number has more of them: every version still knows those before.
pub const WORDS: u32 = 5;

/// Who a program is. It says so itself, also while it is busy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hello {
    /// The [words](WORDS) that it knows.
    pub words: u32,
    /// What tools call it by. The same program from the same folder gets it again the next time.
    pub number: u32,
    /// `Shop`, or the component that is shown.
    pub name: String,
    /// The folder that it was started from, or that it is in.
    pub folder: String,
    /// What was started: `src/main.mos`, or nothing for the program of the folder.
    pub what: String,
    /// Where it shows itself: `window`, `terminal`, `page`.
    pub target: String,
    /// When it began, in s since 1970.
    pub since: u64,
}

/// Why there is no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lost {
    /// There is no such program.
    Nobody,
    /// The system doesn't let the tool reach the program.
    Closed(String),
    /// The program is busy with something else for so many ms already.
    Busy {
        /// For how long.
        ms: u32,
        /// It has begun with the question, so what was to be done may happen yet.
        has_begun: bool,
    },
    /// Its files have mistakes, so it doesn't run yet. This is the first one.
    Mistakes(String),
    /// The program has ended.
    Ended,
    /// The person doesn't want tools in this program any more.
    ByPerson,
    /// The program is another user's.
    NotYours,
    /// As many tools use it as can at once.
    Full,
    /// The program is made with a newer Mosaic, which has other words.
    Newer,
    /// What came isn't an answer.
    Broken(String),
}

impl fmt::Display for Lost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Nobody => f.write_str("there is no such program"),
            Self::Closed(why) => {
                write!(
                    f,
                    "the system doesn't let this tool reach the program: {why}"
                )
            }
            Self::Busy { ms, has_begun } => {
                let time = f64::from(*ms) / 1000.0;
                write!(f, "the program is busy: it didn't answer for {time:.1}s, ")?;
                f.write_str(match has_begun {
                    true => "so this may happen yet",
                    false => "so nothing was done",
                })
            }
            Self::Mistakes(why) => {
                write!(f, "the program has mistakes, so it doesn't run yet: {why}")
            }
            Self::Ended => f.write_str("the program has ended"),
            Self::ByPerson => f.write_str("the person who uses the program has closed it to tools"),
            Self::NotYours => f.write_str("the program belongs to another user"),
            Self::Full => f.write_str("as many tools use the program as can at once"),
            Self::Newer => f.write_str(
                "the program was made with a newer Mosaic. Use the `mosaic` that it was made with",
            ),
            Self::Broken(why) => write!(f, "the program can't be understood: {why}"),
        }
    }
}

impl std::error::Error for Lost {}
