//! What a person does, as text: `type "New item" "Buy milk"; press enter; click checkbox "Buy milk"; wait 1s`.

use std::fmt;

use mosaic_abi::{NodeKind, PropId, Role};
use mosaic_base::diagnostic::closest;
use mosaic_base::json::Json;
use mosaic_scene::{
    DropItem, FileEntry, Modifiers, NamedKey, NodeId, Point, Scene, Size, Str, Value,
};

use super::lookout::Awaited;
use super::session::{Given, Session, Wrong};
use crate::testing::{self, Hands, Item};
use crate::{Code, Trap};

/// Something that a person does with a window, or that happens to it.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// `click <view>`
    Click(Target),
    /// `double_click <view>`
    DoubleClick(Target),
    /// `context_menu <view>`: with the secondary button of the mouse.
    ContextMenu(Target),
    /// `hover <view>`
    Hover(Target),
    /// `focus <view>`
    Focus(Target),
    /// `type "text"` types into what has the focus. `type <view> "text"` replaces what is in a text field.
    Type(Option<Target>, String),
    /// `press enter`, `press shift+tab`
    Press(Keys),
    /// `shortcut "s"`: the key together with the one for shortcuts, and with Shift in `shortcut "shift+z"`.
    Shortcut(String, bool),
    /// `pad south`: a button of a gamepad, as `PadButton` names it.
    Pad(String),
    /// `hold right` or `hold pad south`: it stays down for the actions after it.
    Hold(Held),
    /// `release right` or `release pad south`
    Release(Held),
    /// `drag <view> 100,0`
    Drag(Target, Point),
    /// `scroll <view> 300` or `scroll <view> 0,300`: how far the content goes on, down or to the right.
    Scroll(Target, Point),
    /// `pinch <view> 2`: two fingers that end twice as far apart. With less than 1, they come together.
    Pinch(Target, f32),
    /// `paste "text"` as with the shortcut, while this is on the clipboard. In `paste <view> "text"`, the view gets the focus first.
    Paste(Option<Target>, Handed),
    /// `drop <view> file notes.txt`: from another program.
    Drop(Target, Handed),
    /// `select 0,5` in the text field with the focus, or `select <view> 0,5`: in characters, with the caret at the second place. In
    /// `select all`, that is [`u32::MAX`].
    Select(Option<Target>, u32, u32),
    /// `wait 1s`, in ms.
    Wait(f64),
    /// `wait text "Saved"`, `wait gone "Loading"` or `wait idle`. With a time, like `wait idle 30s`, it takes so many ms at most.
    WaitFor(Awaited, Option<f64>),
    /// `resize 390x844`
    Resize(Size),
    /// `back`: to the place before, as the button of a phone or a browser does it.
    Back,
    /// `set property value`: a property of the component that is shown, with a value in JSON.
    Set(String, Given),
}

/// What another program gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Handed {
    /// `"text"`
    Text(String),
    /// `file notes.txt photo.jpg`: files or folders, by their paths.
    Files(Vec<String>),
    /// `picture shot.png`: the picture alone, as after a screenshot. The path is that of a PNG file which has it.
    Picture(String),
}

/// What can stay down.
#[derive(Clone, Debug, PartialEq)]
pub enum Held {
    /// `right`
    Key(Keys),
    /// `pad south`: a button of a gamepad.
    Pad(String),
}

/// A key with those that are held.
#[derive(Clone, Debug, PartialEq)]
pub struct Keys {
    /// The key.
    pub named: NamedKey,
    /// What it types, for [`NamedKey::Character`].
    pub text: String,
    /// Held meanwhile.
    pub modifiers: Modifiers,
}

/// How to say which view is meant.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// `button "Save"`, or `button` if there is only one.
    Role(Role, String),
    /// `#save`
    Id(String),
    /// `"Save"`: what a view is called or what is written on it. A control is meant rather than anything else with the same text.
    Text(String),
    /// `button "Save" 2`: the second one of several that are alike.
    Nth(Box<Target>, usize),
    /// A view that was found before. Nobody can write this: the number means nothing to people, and is another one when the program runs
    /// again.
    View(NodeId),
}

/// Named keys with what they are called.
const KEYS: [(&str, NamedKey); 28] = {
    use NamedKey::*;
    [
        ("enter", Enter),
        ("tab", Tab),
        ("space", Space),
        ("escape", Escape),
        ("backspace", Backspace),
        ("delete", Delete),
        ("up", Up),
        ("down", Down),
        ("left", Left),
        ("right", Right),
        ("home", Home),
        ("end", End),
        ("page_up", PageUp),
        ("page_down", PageDown),
        ("insert", Insert),
        ("menu", Menu),
        ("f1", F1),
        ("f2", F2),
        ("f3", F3),
        ("f4", F4),
        ("f5", F5),
        ("f6", F6),
        ("f7", F7),
        ("f8", F8),
        ("f9", F9),
        ("f10", F10),
        ("f11", F11),
        ("f12", F12),
    ]
};

/// The buttons of a gamepad, in the order of `PadButton`.
const PAD_BUTTONS: [&str; 17] = [
    "south",
    "east",
    "west",
    "north",
    "left_shoulder",
    "right_shoulder",
    "left_trigger",
    "right_trigger",
    "view",
    "menu",
    "left_stick",
    "right_stick",
    "up",
    "down",
    "left",
    "right",
    "home",
];

/// The number of a button of a gamepad.
fn pad_button(name: &str) -> Result<usize, Wrong> {
    let at = PAD_BUTTONS.iter().position(|button| *button == name);
    at.ok_or_else(|| {
        let near = closest(name, PAD_BUTTONS).map(|near| format!(" Is it `{near}`?"));
        Wrong(format!(
            "`{name}` is no button of a gamepad.{} There are: {}",
            near.unwrap_or_default(),
            PAD_BUTTONS.join(", ")
        ))
    })
}

fn pad_number(name: &str) -> Result<i32, Trap> {
    let at = pad_button(name).map_err(|wrong| Trap::new(Code::TestNotFound, wrong.0))?;
    Ok(at as i32)
}

impl Action {
    /// A time as `wait` takes it, `30s` or `500ms`, in ms.
    pub fn duration(text: &str) -> Option<f64> {
        duration(text)
    }

    /// The one for `z` or `shift+z`.
    pub(super) fn shortcut(key: &str) -> Self {
        match key.strip_prefix("shift+") {
            Some(key) if !key.is_empty() => Self::Shortcut(key.to_owned(), true),
            _ => Self::Shortcut(key.to_owned(), false),
        }
    }

    /// The key that goes down or up.
    pub fn key(&self) -> Option<&Keys> {
        match self {
            Self::Press(keys) | Self::Hold(Held::Key(keys)) | Self::Release(Held::Key(keys)) => {
                Some(keys)
            }
            _ => None,
        }
    }

    /// The words that actions begin with.
    pub const VERBS: [&str; 21] = [
        "click",
        "double_click",
        "context_menu",
        "hover",
        "focus",
        "type",
        "press",
        "shortcut",
        "pad",
        "hold",
        "release",
        "drag",
        "scroll",
        "pinch",
        "paste",
        "drop",
        "select",
        "wait",
        "resize",
        "back",
        "set",
    ];

    /// Reads actions with `;` or line ends between them.
    ///
    /// # Errors
    /// Says what is wrong, and what could be there instead.
    pub fn parse_all(text: &str) -> Result<Vec<Self>, Wrong> {
        let mut words = Words { rest: text };
        let mut actions = Vec::new();
        loop {
            let mut line = Vec::new();
            let is_last = loop {
                match words.next()? {
                    None => break true,
                    Some(Word::End) => break false,
                    Some(word) => line.push(word),
                }
            };
            if !line.is_empty() {
                actions.push(Self::of(&line)?);
            }
            if is_last {
                return Ok(actions);
            }
        }
    }

    fn of(words: &[Word]) -> Result<Self, Wrong> {
        let Word::Plain(verb) = &words[0] else {
            return Err(unknown(&words[0].to_string()));
        };
        let rest = &words[1..];
        let needs = |what: &str| Wrong(format!("`{verb}` needs {what}"));
        Ok(match verb.as_str() {
            "click" => Self::Click(Target::of(rest, verb)?),
            "double_click" => Self::DoubleClick(Target::of(rest, verb)?),
            "context_menu" => Self::ContextMenu(Target::of(rest, verb)?),
            "hover" => Self::Hover(Target::of(rest, verb)?),
            "focus" => Self::Focus(Target::of(rest, verb)?),
            "type" => {
                let Some((Word::Quoted(text), target)) = rest.split_last() else {
                    return Err(needs("a text in quotes: `type \"New item\" \"Buy milk\"`"));
                };
                let target = match target {
                    [] => None,
                    target => Some(Target::of(target, verb)?),
                };
                Self::Type(target, text.clone())
            }
            "press" => match rest {
                [Word::Plain(keys) | Word::Quoted(keys)] => Self::Press(Keys::parse(keys)?),
                _ => return Err(needs("a key, like `press enter` or `press shift+tab`")),
            },
            "shortcut" => match rest {
                [Word::Plain(key) | Word::Quoted(key)] => Self::shortcut(key),
                _ => return Err(needs("a key, like `shortcut s` or `shortcut shift+z`")),
            },
            "pad" => match rest {
                [Word::Plain(name)] => {
                    pad_button(name)?;
                    Self::Pad(name.clone())
                }
                _ => return Err(needs("a button of a gamepad, like `pad south` or `pad right`")),
            },
            "hold" | "release" => {
                let held = match rest {
                    [Word::Plain(kind), Word::Plain(name)] if kind == "pad" => {
                        pad_button(name)?;
                        Held::Pad(name.clone())
                    }
                    [Word::Plain(keys) | Word::Quoted(keys)] if keys != "pad" => {
                        Held::Key(Keys::parse(keys)?)
                    }
                    _ => {
                        return Err(needs(&format!(
                            "a key or a button of a gamepad, like `{verb} right` or `{verb} pad south`"
                        )));
                    }
                };
                match verb.as_str() {
                    "hold" => Self::Hold(held),
                    _ => Self::Release(held),
                }
            }
            "drag" | "scroll" => {
                let example = format!("a view and how far: `{verb} \"Volume\" 100,0`");
                let Some((by, target)) = rest.split_last() else {
                    return Err(needs(&example));
                };
                let by = by.plain().and_then(|text| distance(text, verb == "scroll"));
                let by = by.ok_or_else(|| needs(&example))?;
                if verb == "scroll" && target.is_empty() {
                    return Err(needs(
                        "a view in what scrolls: `scroll heading \"News\" 300`. `mosaic tree` names one",
                    ));
                }
                let target = Target::of(target, verb)?;
                match verb.as_str() {
                    "drag" => Self::Drag(target, by),
                    _ => Self::Scroll(target, by),
                }
            }
            "pinch" => {
                let example = "a view and how many times as far apart two fingers end: `pinch \"Plan\" 2`, or `pinch \"Plan\" 0.5`";
                let Some((times, target)) = rest.split_last() else {
                    return Err(needs(example));
                };
                let times = times.plain().and_then(|text| text.parse::<f32>().ok());
                let times = times.filter(|times| times.is_finite() && *times > 0.0);
                let times = times.ok_or_else(|| needs(example))?;
                Self::Pinch(Target::of(target, verb)?, times)
            }
            "paste" => {
                let (target, handed) = Handed::of(rest).ok_or_else(|| {
                    needs(
                        "what is on the clipboard: `paste \"Hello\"`, `paste file notes.txt` or `paste picture shot.png`. With a view, \
                         that gets the focus first: `paste text_field \"Note\" \"Hello\"`",
                    )
                })?;
                let target = match target {
                    [] => None,
                    target => Some(Target::of(target, verb)?),
                };
                Self::Paste(target, handed)
            }
            "drop" => {
                let example = "a view and what is dropped on it: `drop #files file notes.txt`, or a text: `drop #files \"Hello\"`";
                match Handed::of(rest) {
                    None | Some(([], _)) => return Err(needs(example)),
                    Some((_, Handed::Picture(path))) => {
                        let path = shown_path(&path);
                        return Err(Wrong(format!(
                            "a picture is dropped as the file that it is in: `drop #files file {path}`"
                        )));
                    }
                    Some((target, handed)) => Self::Drop(Target::of(target, verb)?, handed),
                }
            }
            "select" => {
                let part = rest.split_last().and_then(|(part, target)| {
                    Some((target, characters(part.plain()?)?))
                });
                let (target, (from, to)) = part.ok_or_else(|| {
                    needs(
                        "a part of a text field, in characters: `select \"Note\" 0,5`, or `select \"Note\" all`. In a list, `click` chooses \
                         something",
                    )
                })?;
                let target = match target {
                    [] => None,
                    target => Some(Target::of(target, verb)?),
                };
                Self::Select(target, from, to)
            }
            "wait" => Self::wait(rest).ok_or_else(|| {
                needs(
                    "something to wait for: `wait text \"Saved\"`, `wait gone \"Loading\"`, `wait idle`, or a time, like `wait 1s`",
                )
            })?,
            "resize" => {
                let size = match rest {
                    [Word::Plain(size)] => size.split_once('x').and_then(|(width, height)| {
                        Some(Size::new(length(width)?, length(height)?))
                    }),
                    _ => None,
                };
                Self::Resize(size.ok_or_else(|| needs("a size, like `resize 390x844`"))?)
            }
            "back" => match rest {
                [] => Self::Back,
                _ => return Err(Wrong("`back` stands alone".to_owned())),
            },
            "set" => {
                let (Some(Word::Plain(name)), true) = (rest.first(), rest.len() > 1) else {
                    return Err(needs("a property and its value: `set count 3`"));
                };
                let value = match &rest[1..] {
                    [Word::Quoted(text)] => Json::Str(text.clone()),
                    [Word::Plain(text)] => plain(text),
                    words => {
                        let text: Vec<_> = words.iter().map(Word::to_string).collect();
                        Json::parse(&text.join(" ")).map_err(|why| {
                            Wrong(format!("the value of `{name}` isn't JSON: {why}"))
                        })?
                    }
                };
                Self::Set(name.clone(), Given::Json(value))
            }
            other => return Err(unknown(other)),
        })
    }

    /// `text "Saved"`, `gone "Loading"` and `idle`, each also with the most time that it may take, or only a time.
    fn wait(words: &[Word]) -> Option<Self> {
        let (what, rest) = match words {
            [Word::Plain(what), Word::Quoted(text), rest @ ..] => {
                let what = match what.as_str() {
                    "text" => Awaited::Text(text.clone()),
                    "gone" => Awaited::Gone(text.clone()),
                    _ => return None,
                };
                (what, rest)
            }
            // What else could it mean?
            [Word::Quoted(text), rest @ ..] => (Awaited::Text(text.clone()), rest),
            [Word::Plain(idle), rest @ ..] if idle == "idle" => (Awaited::Idle, rest),
            [Word::Plain(time)] => return duration(time).map(Self::Wait),
            _ => return None,
        };
        // An empty text is in everything.
        if matches!(&what, Awaited::Text(text) | Awaited::Gone(text) if text.is_empty()) {
            return None;
        }
        match rest {
            [] => Some(Self::WaitFor(what, None)),
            [Word::Plain(time)] => duration(time).map(|time| Self::WaitFor(what, Some(time))),
            _ => None,
        }
    }

    pub(super) fn run(&self, session: &mut Session) -> Result<(), Trap> {
        let find = |session: &mut Session, target: &Target| target.find(session.scene());
        match self {
            Self::Click(target) => {
                let node = find(session, target)?;
                Hands::new(session).click(node, 1)
            }
            Self::DoubleClick(target) => {
                let node = find(session, target)?;
                Hands::new(session).click(node, 2)
            }
            Self::ContextMenu(target) => {
                let node = find(session, target)?;
                Hands::new(session).context_menu(node, None)
            }
            Self::Hover(target) => {
                let node = find(session, target)?;
                Hands::new(session).hover(node).map(drop)
            }
            Self::Focus(target) => {
                let node = find(session, target)?;
                Hands::new(session).focus(node)
            }
            Self::Type(None, text) => Hands::new(session).type_text(text),
            Self::Type(Some(target), text) => {
                let field = target.find_field(session.scene())?;
                Hands::new(session).fill(field, text)
            }
            Self::Press(keys) => {
                Hands::new(session).press(keys.named, keys.types(), keys.modifiers)
            }
            Self::Shortcut(key, shift) => Hands::new(session).shortcut(key, *shift),
            Self::Pad(name) => session.press_pad(pad_number(name)?),
            Self::Hold(Held::Key(keys)) => {
                Hands::new(session).hold(keys.named, keys.types(), keys.modifiers)
            }
            Self::Hold(Held::Pad(name)) => session.hold_pad(pad_number(name)?),
            Self::Release(Held::Key(keys)) => Hands::new(session).release(keys.named, keys.types()),
            Self::Release(Held::Pad(name)) => session.release_pad(pad_number(name)?),
            Self::Drag(target, by) => {
                let node = find(session, target)?;
                Hands::new(session).drag(node, *by, None, 0.0)
            }
            Self::Scroll(target, by) => {
                let node = find(session, target)?;
                Hands::new(session).scroll(node, *by, Modifiers::default())
            }
            Self::Pinch(target, times) => {
                let node = find(session, target)?;
                Hands::new(session).pinch(node, *times)
            }
            Self::Paste(target, handed) => {
                let items = handed.items()?;
                if let Some(target) = target {
                    let scene = session.scene();
                    let field = target.find_field(scene);
                    let node = field.or_else(|_| target.find(scene))?;
                    Hands::new(session).focus(node)?;
                }
                Hands::new(session).paste(&items)
            }
            Self::Drop(target, handed) => {
                let items = handed.items()?;
                let node = find(session, target)?;
                Hands::new(session).drop(node, &items)
            }
            Self::Select(target, from, to) => {
                if let Some(target) = target {
                    let field = target.find_field(session.scene())?;
                    Hands::new(session).focus(field)?;
                }
                Hands::new(session).select(*from, *to)
            }
            Self::Wait(ms) => session.pass(*ms),
            Self::WaitFor(what, within) => session.wait_until(what, *within),
            Self::Resize(size) => {
                session.resize_now(*size);
                Ok(())
            }
            Self::Back => session.go_back(),
            Self::Set(name, value) => session.give(name, value),
        }
    }
}

/// A value without quotes: `none` and `.mine` as they are written in a program, or JSON, or else a text.
fn plain(text: &str) -> Json {
    let case = text.strip_prefix('.');
    match case.filter(|case| case.starts_with(|c: char| c.is_alphabetic())) {
        Some(case) => Json::Str(case.to_owned()),
        None if text == "none" => Json::Null,
        None => Json::parse(text).unwrap_or_else(|_| Json::Str(text.to_owned())),
    }
}

fn unknown(verb: &str) -> Wrong {
    let near = closest(verb, Action::VERBS).map(|near| format!(" Is it `{near}`?"));
    Wrong(format!(
        "`{verb}` isn't an action.{} There are: {}",
        near.unwrap_or_default(),
        Action::VERBS.join(", ")
    ))
}

impl std::str::FromStr for Action {
    type Err = Wrong;

    fn from_str(text: &str) -> Result<Self, Wrong> {
        let mut all = Self::parse_all(text)?;
        match all.len() {
            1 => Ok(all.remove(0)),
            count => Err(Wrong(format!("this is {count} actions instead of one"))),
        }
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Click(target) => write!(f, "click {target}"),
            Self::DoubleClick(target) => write!(f, "double_click {target}"),
            Self::ContextMenu(target) => write!(f, "context_menu {target}"),
            Self::Hover(target) => write!(f, "hover {target}"),
            Self::Focus(target) => write!(f, "focus {target}"),
            Self::Type(None, text) => write!(f, "type {}", quoted(text)),
            Self::Type(Some(target), text) => write!(f, "type {target} {}", quoted(text)),
            Self::Press(keys) => write!(f, "press {keys}"),
            Self::Shortcut(key, true) => write!(f, "shortcut {}", quoted(&format!("shift+{key}"))),
            Self::Shortcut(key, false) => write!(f, "shortcut {}", quoted(key)),
            Self::Pad(name) => write!(f, "pad {name}"),
            Self::Hold(held) => write!(f, "hold {held}"),
            Self::Release(held) => write!(f, "release {held}"),
            Self::Drag(target, by) => write!(f, "drag {target} {},{}", by.x, by.y),
            Self::Scroll(target, by) => write!(f, "scroll {target} {},{}", by.x, by.y),
            Self::Pinch(target, times) => write!(f, "pinch {target} {times}"),
            Self::Paste(None, handed) => write!(f, "paste {handed}"),
            Self::Paste(Some(target), handed) => write!(f, "paste {target} {handed}"),
            Self::Drop(target, handed) => write!(f, "drop {target} {handed}"),
            Self::Select(target, from, to) => {
                f.write_str("select ")?;
                if let Some(target) = target {
                    write!(f, "{target} ")?;
                }
                match (from, to) {
                    (0, &u32::MAX) => f.write_str("all"),
                    _ => write!(f, "{from},{to}"),
                }
            }
            Self::Wait(ms) => write!(f, "wait {}", time(*ms)),
            Self::WaitFor(what, None) => write!(f, "wait {what}"),
            Self::WaitFor(what, Some(within)) => write!(f, "wait {what} {}", time(*within)),
            Self::Resize(size) => write!(f, "resize {}x{}", size.width, size.height),
            Self::Back => f.write_str("back"),
            Self::Set(name, Given::Json(value)) => write!(f, "set {name} {value}"),
            Self::Set(name, Given::Data(value)) => write!(f, "set {name} {value}"),
        }
    }
}

/// A time as [`duration`] reads it.
pub(super) fn time(ms: f64) -> String {
    match ms >= 1000.0 && ms % 1000.0 == 0.0 {
        true => format!("{}s", ms / 1000.0),
        false => format!("{ms}ms"),
    }
}

/// A text in quotes, as JSON has it.
pub(super) fn quoted(text: &str) -> String {
    Json::from(text).to_string()
}

impl Handed {
    /// What stands at the end, and the words before it.
    fn of(words: &[Word]) -> Option<(&[Word], Self)> {
        let is_kind = |word: &Word| matches!(word.plain(), Some("file" | "files" | "picture"));
        let Some(at) = words.iter().position(is_kind) else {
            return match words {
                [target @ .., Word::Quoted(text)] => Some((target, Self::Text(text.clone()))),
                _ => None,
            };
        };
        let paths = words[at + 1..].iter().filter_map(|word| match word {
            Word::Plain(path) | Word::Quoted(path) => Some(path.clone()),
            Word::End => None,
        });
        let mut paths: Vec<String> = paths.filter(|path| !path.is_empty()).collect();
        let is_picture = words[at].plain() == Some("picture");
        let handed = match paths.len() {
            0 => return None,
            1 if is_picture => Self::Picture(paths.remove(0)),
            _ if is_picture => return None,
            _ => Self::Files(paths),
        };
        Some((&words[..at], handed))
    }

    fn items(&self) -> Result<Vec<DropItem>, Trap> {
        let missing = |path: &str, why: std::io::Error| {
            Trap::new(Code::TestNotFound, format!("`{path}` can't be read: {why}"))
        };
        Ok(match self {
            Self::Text(text) => vec![DropItem::Text(Str::new(text))],
            Self::Files(paths) => {
                let files = paths.iter().map(|path| match file_entry(path) {
                    Ok(file) => Ok(DropItem::File(file)),
                    Err(why) => Err(missing(path, why)),
                });
                files.collect::<Result<_, _>>()?
            }
            Self::Picture(path) => {
                let data = std::fs::read(path).map_err(|why| missing(path, why))?;
                if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
                    let message = format!(
                        "`{path}` is no PNG file, and pictures on the clipboard are. `paste file` gives any file"
                    );
                    return Err(Trap::new(Code::TestNotFound, message));
                }
                vec![DropItem::Picture(data.into())]
            }
        })
    }
}

/// A file as a program hears of it, before it has read it.
fn file_entry(path: &str) -> std::io::Result<FileEntry> {
    let about = std::fs::metadata(path)?;
    let name = std::path::Path::new(path).file_name();
    let name = name.map(std::ffi::OsStr::to_string_lossy);
    let since = |time: std::time::SystemTime| time.duration_since(std::time::UNIX_EPOCH).ok();
    let changed = about.modified().ok().and_then(since);
    Ok(FileEntry {
        path: Str::new(path),
        name: Str::new(name.as_deref().unwrap_or(path)),
        size: if about.is_dir() { 0 } else { about.len() },
        changed: changed.map(|time| time.as_millis() as f64),
        is_folder: about.is_dir(),
    })
}

/// A path as an action has it: in quotes if it would be several words.
fn shown_path(path: &str) -> String {
    let ends = |c: char| c.is_whitespace() || matches!(c, ';' | '"' | '[' | ']' | '{' | '}');
    match path.contains(ends) {
        true => quoted(path),
        false => path.to_owned(),
    }
}

impl fmt::Display for Handed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(text) => f.write_str(&quoted(text)),
            Self::Files(paths) => {
                f.write_str("file")?;
                paths
                    .iter()
                    .try_for_each(|path| write!(f, " {}", shown_path(path)))
            }
            Self::Picture(path) => write!(f, "picture {}", shown_path(path)),
        }
    }
}

/// `0,5` or `all`.
fn characters(text: &str) -> Option<(u32, u32)> {
    if text == "all" {
        return Some((0, u32::MAX));
    }
    let (from, to) = text.split_once(',')?;
    Some((from.trim().parse().ok()?, to.trim().parse().ok()?))
}

impl fmt::Display for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Key(keys) => write!(f, "{keys}"),
            Self::Pad(name) => write!(f, "pad {name}"),
        }
    }
}

impl Keys {
    fn types(&self) -> &str {
        match self.named {
            NamedKey::Space => " ",
            _ => &self.text,
        }
    }

    /// Reads `enter`, `a` or `control+shift+a`.
    ///
    /// # Errors
    /// Says which keys there are.
    pub fn parse(text: &str) -> Result<Self, Wrong> {
        let mut modifiers = Modifiers::default();
        let mut rest = text;
        while let Some((held, more)) = rest.split_once('+').filter(|(_, more)| !more.is_empty()) {
            let which = match held {
                "shift" => &mut modifiers.shift,
                "ctrl" | "control" => &mut modifiers.control,
                "alt" | "option" => &mut modifiers.alt,
                "meta" | "cmd" | "command" => &mut modifiers.meta,
                _ => {
                    return Err(Wrong(format!(
                        "`{held}` can't be held. These can: shift, control, alt, meta"
                    )));
                }
            };
            *which = true;
            rest = more;
        }
        let plain = |name: &str| name.replace(['_', '-'], "").to_lowercase();
        let named = KEYS.iter().find(|(name, _)| plain(name) == plain(rest));
        if let Some((_, named)) = named {
            return Ok(Self {
                named: *named,
                text: String::new(),
                modifiers,
            });
        }
        if crate::intrinsics::clusters(rest).count() == 1 {
            return Ok(Self {
                named: NamedKey::Character,
                text: rest.to_owned(),
                modifiers,
            });
        }
        let names: Vec<_> = KEYS.iter().map(|(name, _)| *name).collect();
        Err(Wrong(format!(
            "there is no key `{rest}`. There are single letters, and: {}",
            names.join(", ")
        )))
    }
}

impl fmt::Display for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut text = String::new();
        let held = [
            (self.modifiers.shift, "shift+"),
            (self.modifiers.control, "control+"),
            (self.modifiers.alt, "alt+"),
            (self.modifiers.meta, "meta+"),
        ];
        text.extend(held.iter().filter(|(is, _)| *is).map(|(_, name)| *name));
        match KEYS.iter().find(|(_, named)| *named == self.named) {
            Some((name, _)) => text.push_str(name),
            None => text.push_str(&self.text),
        }
        let is_plain = text
            .chars()
            .all(|c| c.is_alphanumeric() || c == '+' || c == '_');
        match is_plain {
            true => f.write_str(&text),
            false => f.write_str(&quoted(&text)),
        }
    }
}

impl Target {
    fn of(words: &[Word], verb: &str) -> Result<Self, Wrong> {
        let count = match words {
            [_, .., Word::Plain(last)] => last.parse::<usize>().ok().filter(|count| *count > 0),
            _ => None,
        };
        let one = if count.is_some() {
            &words[..words.len() - 1]
        } else {
            words
        };
        let target = match one {
            [Word::Quoted(text)] => Self::Text(text.clone()),
            [Word::Plain(id)] if id.starts_with('#') && id.len() > 1 => {
                Self::Id(id[1..].to_owned())
            }
            [Word::Plain(name)] => Self::Role(role(name)?, String::new()),
            [Word::Plain(name), Word::Quoted(label)] => Self::Role(role(name)?, label.clone()),
            _ => {
                return Err(Wrong(format!(
                    "`{verb}` needs a view: `button \"Save\"`, `\"Save\"` or `#save`"
                )));
            }
        };
        Ok(match count {
            Some(count) => Self::Nth(Box::new(target), count),
            None => target,
        })
    }

    /// The one view that is meant.
    ///
    /// # Errors
    /// Says what there is if there is no such view, or more than one.
    pub(crate) fn find(&self, scene: &Scene) -> Result<NodeId, Trap> {
        match self {
            Self::Id(id) => testing::by_id(scene, id),
            Self::Nth(target, nth) => {
                let found = target.all(scene);
                found.get(nth - 1).copied().ok_or_else(|| {
                    let message = format!(
                        "there are only {} views {target}, so there is no number {nth}",
                        found.len()
                    );
                    Trap::new(Code::TestNotFound, message)
                })
            }
            Self::Role(role, label) => {
                testing::find(scene, None, *role, label).only(&self.to_string())
            }
            Self::Text(_) => testing::only(scene, self.all(scene), &format!("view {self}")),
            Self::View(node) if testing::is_there(scene, *node) => Ok(*node),
            Self::View(_) => {
                let message = "this view isn't there any more";
                Err(Trap::new(Code::TestGone, message))
            }
        }
    }

    /// Every view that could be meant.
    pub(super) fn all(&self, scene: &Scene) -> Vec<NodeId> {
        match self {
            Self::Id(id) => testing::by_id(scene, id).into_iter().collect(),
            Self::Nth(target, nth) => target
                .all(scene)
                .get(nth - 1)
                .copied()
                .into_iter()
                .collect(),
            Self::Role(role, label) => testing::find(scene, None, *role, label).found,
            Self::View(node) => {
                let is_there = testing::is_there(scene, *node);
                is_there.then_some(*node).into_iter().collect()
            }
            Self::Text(text) => {
                let items = testing::items(scene);
                let is_control = |item: &&Item| testing::can_focus(scene, item.node);
                let called = |item: &&Item| item.label == *text;
                let nodes = |found: Vec<&Item>| found.iter().map(|item| item.node).collect();
                let exact: Vec<&Item> = items.iter().filter(called).collect();
                let controls: Vec<&Item> = exact.iter().copied().filter(is_control).collect();
                if !controls.is_empty() {
                    return nodes(controls);
                }
                if !exact.is_empty() {
                    return nodes(exact);
                }
                // What isn't called anything can still have something written in it.
                let hint = |item: &&Item| placeholder(scene, item.node) == *text;
                nodes(items.iter().filter(hint).collect())
            }
        }
    }

    /// The text field that is meant, which can also be called by what it says while it is empty.
    fn find_field(&self, scene: &Scene) -> Result<NodeId, Trap> {
        if let Self::Text(text) = self {
            let fields = fields(scene, text);
            if let [field] = fields[..] {
                return Ok(field);
            }
            if !fields.is_empty() {
                return testing::only(scene, fields, &format!("text field {self}"));
            }
        }
        let node = self.find(scene)?;
        testing::text_field(scene, node)
    }
}

/// Text fields that are called this, or say this while they are empty.
pub(super) fn fields(scene: &Scene, text: &str) -> Vec<NodeId> {
    let items = testing::items(scene).into_iter();
    let fields = items.filter(|item| {
        let is_field = scene.kind(item.node) == Some(NodeKind::TextInput);
        is_field && (item.label == text || placeholder(scene, item.node) == text)
    });
    fields.map(|item| item.node).collect()
}

fn placeholder(scene: &Scene, node: NodeId) -> String {
    match scene.prop(node, PropId::Placeholder) {
        Value::Str(text) => text.as_str().to_owned(),
        _ => String::new(),
    }
}

/// What people call a role after an element of HTML, a component or what they see.
const ROLES_ELSEWHERE: &[(&str, &str)] = &[
    ("a", "link"),
    ("check", "checkbox"),
    ("column", "column_header"),
    ("dropdown", "combo_box"),
    ("field", "text_field"),
    ("header", "column_header"),
    ("icon", "image"),
    ("img", "image"),
    ("input", "text_field"),
    ("item", "list_item"),
    ("label", "text"),
    ("modal", "dialog"),
    ("nav", "navigation"),
    ("numberfield", "stepper"),
    ("picture", "image"),
    ("row", "table_row"),
    ("select", "combo_box"),
    ("sheet", "dialog"),
    ("tablecell", "cell"),
    ("textarea", "text_field"),
    ("textbox", "text_field"),
    ("title", "heading"),
    ("toggle", "switch"),
];

/// A role by the name it has in trees, or in the program.
fn role(name: &str) -> Result<Role, Wrong> {
    let plain = |name: &str| name.replace(['_', '-'], "").to_lowercase();
    let is_it = |role: &&Role| {
        plain(role.name()) == plain(name) || plain(&format!("{role:?}")) == plain(name)
    };
    let mut roles = Role::ALL.iter().filter(|role| **role != Role::None);
    roles.find(is_it).copied().ok_or_else(|| {
        let names: Vec<_> = Role::ALL[1..].iter().map(|role| role.name()).collect();
        let meant = ROLES_ELSEWHERE
            .iter()
            .find(|(other, _)| *other == plain(name))
            .map(|(_, role)| *role)
            .or_else(|| closest(name, names.iter().copied()));
        if let Some(meant) = meant {
            return Wrong(format!("`{name}` isn't a role. Is it `{meant}`?"));
        }
        Wrong(format!(
            "`{name}` isn't a role. A text needs quotes. The roles are: {}",
            names.join(", ")
        ))
    })
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Role(role, label) if label.is_empty() => f.write_str(role.name()),
            Self::Role(role, label) => write!(f, "{} {}", role.name(), quoted(label)),
            Self::Id(id) => write!(f, "#{id}"),
            Self::Text(text) => f.write_str(&quoted(text)),
            Self::Nth(target, nth) => write!(f, "{target} {nth}"),
            Self::View(node) => write!(f, "the view {}", node.to_u64()),
        }
    }
}

/// `100,0`, or one number for the usual direction.
fn distance(text: &str, is_down: bool) -> Option<Point> {
    match text.split_once(',') {
        Some((x, y)) => Some(Point::new(length(x)?, length(y)?)),
        None if is_down => Some(Point::new(0.0, length(text)?)),
        None => Some(Point::new(length(text)?, 0.0)),
    }
}

fn length(text: &str) -> Option<f32> {
    let number: f32 = text.strip_suffix("px").unwrap_or(text).parse().ok()?;
    number.is_finite().then_some(number)
}

/// A time in ms.
pub(super) fn duration(text: &str) -> Option<f64> {
    let units = [
        ("ms", 1.0),
        ("min", 60_000.0),
        ("s", 1000.0),
        ("h", 3_600_000.0),
    ];
    let (number, unit) = units
        .iter()
        .find_map(|(name, unit)| Some((text.strip_suffix(name)?, unit)))?;
    let time = number.parse::<f64>().ok()? * unit;
    (time.is_finite() && time >= 0.0).then_some(time)
}

/// A part of an action.
#[derive(Clone, Debug, PartialEq)]
enum Word {
    Plain(String),
    Quoted(String),
    End,
}

impl Word {
    fn plain(&self) -> Option<&str> {
        match self {
            Self::Plain(text) => Some(text),
            _ => None,
        }
    }
}

impl fmt::Display for Word {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Plain(text) => f.write_str(text),
            Self::Quoted(text) => f.write_str(&quoted(text)),
            Self::End => f.write_str(";"),
        }
    }
}

struct Words<'a> {
    rest: &'a str,
}

impl Words<'_> {
    fn next(&mut self) -> Result<Option<Word>, Wrong> {
        self.rest = self.rest.trim_start_matches([' ', '\t', '\r']);
        let Some(first) = self.rest.chars().next() else {
            return Ok(None);
        };
        if first == ';' || first == '\n' {
            self.rest = &self.rest[1..];
            return Ok(Some(Word::End));
        }
        if first == '"' {
            let end = closing(self.rest)
                .ok_or_else(|| Wrong(format!("a quote is missing at the end of {}", self.rest)))?;
            let (text, rest) = self.rest.split_at(end);
            self.rest = rest;
            return match Json::parse(text) {
                Ok(Json::Str(text)) => Ok(Some(Word::Quoted(text))),
                _ => Err(Wrong(format!("{text} isn't a text"))),
            };
        }
        // Lists and objects of JSON may have anything in them.
        let (mut end, mut depth) = (self.rest.len(), 0usize);
        let mut at = 0;
        while let Some(c) = self.rest[at..].chars().next() {
            match c {
                '[' | '{' => depth += 1,
                ']' | '}' => depth = depth.saturating_sub(1),
                '"' if depth > 0 => {
                    let Some(length) = closing(&self.rest[at..]) else {
                        break;
                    };
                    at += length;
                    continue;
                }
                ' ' | '\t' | '\r' | '\n' | ';' if depth == 0 => {
                    end = at;
                    break;
                }
                _ => {}
            }
            at += c.len_utf8();
        }
        let (text, rest) = self.rest.split_at(end);
        self.rest = rest;
        Ok(Some(Word::Plain(text.to_owned())))
    }
}

/// Where a text in quotes at the start ends.
fn closing(text: &str) -> Option<usize> {
    let mut is_escaped = false;
    for (at, c) in text.char_indices().skip(1) {
        match c {
            _ if is_escaped => is_escaped = false,
            '\\' => is_escaped = true,
            '"' => return Some(at + 1),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn same(text: &str) {
        let actions = Action::parse_all(text).expect("these are actions");
        let again: Vec<_> = actions.iter().map(Action::to_string).collect();
        assert_eq!(again.join("; "), text);
        assert_eq!(Action::parse_all(&again.join("\n")).unwrap(), actions);
    }

    #[test]
    fn actions_are_text() {
        same(r#"type "New item" "Buy milk"; press enter; click checkbox "Buy milk"; wait 1s"#);
        same(
            r##"click #save; double_click "Ana \"A\" de; Vries"; hover button; focus button "x" 2"##,
        );
        same(r#"context_menu list_item "Milk"; press menu"#);
        same(
            r#"drag slider "Volume" 100,-2.5; scroll list 0,300; pinch image "Plan" 0.5; resize 390x844"#,
        );
        same(
            r#"press shift+tab; press control+page_up; press a; press +; shortcut "s"; shortcut "shift+z""#,
        );
        same(
            r#"hold right; hold shift+a; pad south; hold pad left_trigger; release pad left_trigger; release right"#,
        );
        same(r#"set items [{"name":"a; b","n":[1,2]},3]; set title "x y"; set on true"#);
        same(
            r#"paste "a; b"; paste text_field "Note" "Hello"; paste file notes.txt; paste #note picture "a b.png""#,
        );
        same(
            r##"drop #files file notes.txt "my photo.jpg" /tmp/x; drop button "Files" 2 "Hello""##,
        );
        same(r#"select 0,5; select all; select text_field "Note" 3,1; select "Note" 2 all"#);
        same(r#"wait text "Saved; \"all\""; wait gone "Loading" 45s; wait idle; wait idle 200ms"#);
    }

    #[test]
    fn short_forms() {
        let action = |text: &str| text.parse::<Action>().unwrap();
        assert_eq!(action("wait 1.5s"), Action::Wait(1500.0));
        assert_eq!(action("wait 2min"), Action::Wait(120_000.0));
        let saved = Awaited::Text("Saved".to_owned());
        let within = Some(60_000.0);
        assert_eq!(
            action("wait \"Saved\" 1min"),
            Action::WaitFor(saved, within)
        );
        let (list, down) = (
            Target::Role(Role::List, String::new()),
            Point::new(0.0, 300.0),
        );
        assert_eq!(action("scroll list 300px"), Action::Scroll(list, down));
        let small = Given::Json(Json::Str("small".to_owned()));
        assert_eq!(
            action("set size small"),
            Action::Set("size".to_owned(), small)
        );
    }

    #[test]
    fn mistakes_say_what_would_be_right() {
        let wrong = |text: &str| Action::parse_all(text).unwrap_err().0;
        assert!(wrong("tap button").contains("There are: click, double_click"));
        assert!(wrong("click Save").contains("A text needs quotes"));
        assert!(wrong("click").contains("needs a view"));
        assert!(wrong("scroll 300").contains("a view in what scrolls"));
        assert!(wrong("pinch list").contains("how many times"));
        assert!(wrong("pinch list 0").contains("how many times"));
        assert!(wrong("press entr").contains("enter, tab"));
        assert!(wrong("hold").contains("like `hold right` or `hold pad south`"));
        assert!(wrong("release pad").contains("like `release right` or `release pad south`"));
        assert!(wrong("hold pad soth").contains("Is it `south`?"));
        assert!(wrong("press hyper+a").contains("shift, control, alt, meta"));
        for text in [
            "wait",
            "wait 3",
            "wait text",
            "wait text Saved",
            "wait gone \"\"",
            "wait idle soon",
            "wait idle 1s 2s",
            "wait for \"Saved\"",
        ] {
            let why = wrong(text);
            assert!(
                why.contains("`wait idle`, or a time, like `wait 1s`"),
                "{text}: {why}"
            );
        }
        assert!(wrong("type \"a").contains("quote is missing"));
        assert!(wrong("resize 390").contains("390x844"));
        for text in [
            "paste",
            "paste notes.txt",
            "paste file",
            "paste picture a.png b.png",
        ] {
            assert!(wrong(text).contains("`paste file notes.txt`"), "{text}");
        }
        for text in [
            "drop #files",
            "drop file notes.txt",
            "drop #files notes.txt",
        ] {
            assert!(
                wrong(text).contains("`drop #files file notes.txt`"),
                "{text}"
            );
        }
        assert!(wrong("drop #a picture b.png").contains("`drop #files file b.png`"));
        for text in [
            "select",
            "select \"Color\" \"Red\"",
            "select \"Note\"",
            "select 3",
            "select -1,2",
        ] {
            let why = wrong(text);
            assert!(
                why.contains("0,5`") && why.contains("`click` chooses"),
                "{text}"
            );
        }
    }
}
