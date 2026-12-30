//! The words as JSON. What isn't there or has its usual value is left out, so an answer about many views stays small.

use std::collections::HashMap;
use std::fmt::Write;
use std::ops::Range;
use std::sync::Arc;

use mosaic_abi::{EventId, NodeKind, Role};
use mosaic_base::json::{Json, Reader, write_text};

use super::{
    Act, Cell, CellKind, Changed, Difference, Differs, Handed, Happened, Held, Hello, Instance,
    Item, Keys, Logged, Look, Lost, Moment, Named, Open, Paint, Pixels, Place, Problem, Question,
    Refused, STATES, Scrolled, Sent, Spot, Stop, Until, View, WORDS, Wait, Waited, Window,
};

/// The largest number that JSON is sure to keep.
const EXACT: u64 = 1 << 53;

/// Something with a form as JSON.
trait Word: Sized {
    /// Writes it right away, because an answer about a thousand views has ten thousand small parts.
    fn write(&self, out: &mut String);

    /// `None` for what isn't one.
    fn read(json: &Json) -> Option<Self>;
}

/// The fields of an object that is being written.
struct Fields<'a> {
    out: &'a mut String,
    is_first: bool,
}

impl Fields<'_> {
    fn add(&mut self, name: &str, value: &impl Word) {
        self.out.push_str(if self.is_first { "\"" } else { ",\"" });
        self.is_first = false;
        self.out.push_str(name);
        self.out.push_str("\":");
        value.write(self.out);
    }

    /// Leaves out what is as usual.
    fn add_if(&mut self, is_there: bool, name: &str, value: &impl Word) {
        if is_there {
            self.add(name, value);
        }
    }

    fn add_some<T: Word>(&mut self, name: &str, value: &Option<T>) {
        if let Some(value) = value {
            self.add(name, value);
        }
    }

    fn add_list<T: Word>(&mut self, name: &str, all: &Vec<T>) {
        self.add_if(!all.is_empty(), name, all);
    }
}

fn object(out: &mut String, write: impl FnOnce(&mut Fields<'_>)) {
    out.push('{');
    write(&mut Fields {
        out,
        is_first: true,
    });
    out.push('}');
}

fn list<'a, T: Word + 'a>(out: &mut String, all: impl IntoIterator<Item = &'a T>) {
    out.push('[');
    for (at, one) in all.into_iter().enumerate() {
        if at > 0 {
            out.push(',');
        }
        one.write(out);
    }
    out.push(']');
}

/// As it is sent.
fn text(word: &impl Word) -> String {
    let mut out = String::new();
    word.write(&mut out);
    out
}

/// Anything, such as the value for a state.
impl Word for Json {
    fn write(&self, out: &mut String) {
        out.push_str(&self.to_string());
    }

    fn read(json: &Json) -> Option<Self> {
        Some(json.clone())
    }
}

impl Word for bool {
    fn write(&self, out: &mut String) {
        out.push_str(if *self { "true" } else { "false" });
    }

    fn read(json: &Json) -> Option<Self> {
        match json {
            Json::Bool(is) => Some(*is),
            _ => None,
        }
    }
}

impl Word for String {
    fn write(&self, out: &mut String) {
        write_text(out, self);
    }

    fn read(json: &Json) -> Option<Self> {
        json.as_str().map(str::to_owned)
    }
}

/// Writes a number with as many digits as it needs. JSON has none that are infinite.
macro_rules! number {
    ($number:expr, $out:expr) => {
        match $number.is_finite() {
            true => write!($out, "{}", $number).unwrap_or_default(),
            false => $out.push_str("null"),
        }
    };
}

impl Word for f64 {
    fn write(&self, out: &mut String) {
        number!(self, out);
    }

    fn read(json: &Json) -> Option<Self> {
        match json {
            Json::Num(number) if number.is_finite() => Some(*number),
            _ => None,
        }
    }
}

impl Word for f32 {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "what isn't the same afterwards isn't written as a whole number"
    )]
    fn write(&self, out: &mut String) {
        // Most places are whole, and finding the digits of those takes a third of the time.
        let whole = *self as u32;
        match (whole as Self).to_bits() == self.to_bits() {
            true => whole.write(out),
            false => number!(self, out),
        }
    }

    #[allow(clippy::cast_possible_truncation, reason = "it comes from an `f32`")]
    fn read(json: &Json) -> Option<Self> {
        f64::read(json).map(|number| number as Self)
    }
}

/// The numbers of views use all bits after some time, so large ones are texts.
impl Word for u64 {
    fn write(&self, out: &mut String) {
        let _ = match *self {
            large if large > EXACT => write!(out, "\"{large}\""),
            number => write!(out, "{number}"),
        };
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "it is a whole number that fits"
    )]
    fn read(json: &Json) -> Option<Self> {
        match json {
            Json::Str(text) => text.parse().ok(),
            Json::Num(number) => {
                let is_whole = number.fract() == 0.0 && (0.0..=EXACT as f64).contains(number);
                is_whole.then_some(*number as Self)
            }
            _ => None,
        }
    }
}

impl Word for u32 {
    fn write(&self, out: &mut String) {
        u64::from(*self).write(out);
    }

    fn read(json: &Json) -> Option<Self> {
        u64::read(json).and_then(|number| number.try_into().ok())
    }
}

impl Word for u8 {
    fn write(&self, out: &mut String) {
        u64::from(*self).write(out);
    }

    fn read(json: &Json) -> Option<Self> {
        u64::read(json).and_then(|number| number.try_into().ok())
    }
}

impl Word for usize {
    fn write(&self, out: &mut String) {
        (*self as u64).write(out);
    }

    fn read(json: &Json) -> Option<Self> {
        u64::read(json).and_then(|number| number.try_into().ok())
    }
}

impl<T: Word> Word for Option<T> {
    fn write(&self, out: &mut String) {
        match self {
            Some(value) => value.write(out),
            None => out.push_str("null"),
        }
    }

    fn read(json: &Json) -> Option<Self> {
        match json {
            Json::Null => Some(None),
            json => T::read(json).map(Some),
        }
    }
}

impl<T: Word> Word for Vec<T> {
    fn write(&self, out: &mut String) {
        list(out, self);
    }

    fn read(json: &Json) -> Option<Self> {
        json.as_arr()?.iter().map(T::read).collect()
    }
}

impl<T: Word + Copy + Default, const N: usize> Word for [T; N] {
    fn write(&self, out: &mut String) {
        list(out, self);
    }

    fn read(json: &Json) -> Option<Self> {
        let all = Vec::<T>::read(json)?;
        all.try_into().ok()
    }
}

impl<A: Word, B: Word> Word for (A, B) {
    fn write(&self, out: &mut String) {
        out.push('[');
        self.0.write(out);
        out.push(',');
        self.1.write(out);
        out.push(']');
    }

    fn read(json: &Json) -> Option<Self> {
        match json.as_arr()? {
            [a, b] => Some((A::read(a)?, B::read(b)?)),
            _ => None,
        }
    }
}

impl Word for Range<u32> {
    fn write(&self, out: &mut String) {
        [self.start, self.end].write(out);
    }

    fn read(json: &Json) -> Option<Self> {
        <[u32; 2]>::read(json).map(|[start, end]| start..end)
    }
}

/// Names that both sides know.
macro_rules! named {
    ($($name:ident),*) => {$(
        impl Word for $name {
            fn write(&self, out: &mut String) {
                self.name().write(out);
            }

            fn read(json: &Json) -> Option<Self> {
                Self::from_name(json.as_str()?)
            }
        }
    )*};
}
named!(EventId, NodeKind, Role);

impl Word for CellKind {
    fn write(&self, out: &mut String) {
        self.name().write(out);
    }

    fn read(json: &Json) -> Option<Self> {
        let name = json.as_str()?;
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

impl Word for &'static str {
    fn write(&self, out: &mut String) {
        write_text(out, self);
    }

    /// Only for the states of a view.
    fn read(json: &Json) -> Option<Self> {
        let name = json.as_str()?;
        STATES.iter().copied().find(|state| *state == name)
    }
}

/// Types whose fields are the fields of an object. One with its usual value is left out.
macro_rules! objects {
    ($($name:ident { $($field:ident),* })*) => {$(
        impl Word for $name {
            fn write(&self, out: &mut String) {
                let usual = Self::default();
                object(out, |fields| {
                    $(fields.add_if(self.$field != usual.$field, stringify!($field), &self.$field);)*
                });
            }

            fn read(json: &Json) -> Option<Self> {
                let mut out = Self::default();
                let Json::Obj(fields) = json else {
                    return None;
                };
                for (name, value) in fields {
                    match name.as_str() {
                        $(stringify!($field) => out.$field = Word::read(value)?,)*
                        // Somebody asks for something that isn't known here.
                        _ => return None,
                    }
                }
                Some(out)
            }
        }
    )*};
}
objects! {
    Keys { key, shift, control, alt, meta, command }
    Hello { words, number, name, folder, what, target, since }
    Look { inside, most, named }
    Wait { until, within, gives_up }
    Paint { scale, down_to }
    Window { number, name, title, size, scale, bottom }
    Refused { why, hit, is_gone }
    Waited { time, came, view, open, open_left_out }
    Open { kind, what, place, view, due, every, times, is_endless, more }
    Instance { name, path, cells }
    Cell { name, kind, ty, value, count }
    Problem { kind, message, view, place }
    Changed { name, path, parts }
    Sent { name, path, event, before }
    Happened { kind, what }
    Logged { ago, what, data, by_tool, again, lasted, took, updated, changed, sent, why }
    Stop { code, message, hint, place, line }
}

impl Word for Until {
    fn write(&self, out: &mut String) {
        match self {
            Self::Over => out.push_str("\"over\""),
            Self::Idle => out.push_str("\"idle\""),
            Self::Text(text) => object(out, |fields| fields.add("text", text)),
            Self::Gone(text) => object(out, |fields| fields.add("gone", text)),
        }
    }

    fn read(json: &Json) -> Option<Self> {
        let Json::Obj(fields) = json else {
            return Some(match json.as_str()? {
                "over" => Self::Over,
                "idle" => Self::Idle,
                _ => return None,
            });
        };
        match &fields[..] {
            [(name, text)] if name == "text" => Word::read(text).map(Self::Text),
            [(name, text)] if name == "gone" => Word::read(text).map(Self::Gone),
            _ => None,
        }
    }
}

/// `src/main.mos:12:3-13:10`
impl Word for Place {
    fn write(&self, out: &mut String) {
        let (line, column) = self.to;
        write_text(out, &format!("{self}-{line}:{column}"));
    }

    fn read(json: &Json) -> Option<Self> {
        let (start, end) = json.as_str()?.rsplit_once('-')?;
        let place = |text: &str| {
            let (line, column) = text.rsplit_once(':')?;
            Some((line.parse().ok()?, column.parse().ok()?))
        };
        let (start, column) = start.rsplit_once(':')?;
        let (file, line) = start.rsplit_once(':')?;
        Some(Self {
            file: file.into(),
            from: (line.parse().ok()?, column.parse().ok()?),
            to: place(end)?,
        })
    }
}

impl Word for Spot {
    fn write(&self, out: &mut String) {
        match self {
            Self::At(at) => at.write(out),
            Self::Inline => out.push_str("\"inline\""),
            Self::Away => out.push_str("\"away\""),
            Self::Closed => out.push_str("\"closed\""),
            Self::None => out.push_str("\"none\""),
            Self::Space => out.push_str("\"space\""),
        }
    }

    fn read(json: &Json) -> Option<Self> {
        Some(match json.as_str() {
            None => Self::At(Word::read(json)?),
            Some("inline") => Self::Inline,
            Some("away") => Self::Away,
            Some("closed") => Self::Closed,
            Some("none") => Self::None,
            Some("space") => Self::Space,
            Some(_) => return None,
        })
    }
}

impl Word for Scrolled {
    fn write(&self, out: &mut String) {
        [self.at, self.most].write(out);
    }

    fn read(json: &Json) -> Option<Self> {
        <[[f32; 2]; 2]>::read(json).map(|[at, most]| Self { at, most })
    }
}

impl Word for Item {
    fn write(&self, out: &mut String) {
        out.push('[');
        self.role.write(out);
        out.push(',');
        self.label.write(out);
        out.push_str(if self.is_disabled { ",true]" } else { "]" });
    }

    fn read(json: &Json) -> Option<Self> {
        let (role, label, is_disabled) = match json.as_arr()? {
            [role, label] => (role, label, false),
            [role, label, Json::Bool(is)] => (role, label, *is),
            _ => return None,
        };
        Some(Self {
            role: Word::read(role)?,
            label: Word::read(label)?,
            is_disabled,
        })
    }
}

impl Word for Differs {
    fn write(&self, out: &mut String) {
        object(out, |fields| {
            fields.add_if(!self.at.is_empty(), "at", &self.at);
            match &self.kind {
                Difference::Other { from, to } => {
                    fields.add("from", from);
                    fields.add("to", to);
                }
                Difference::New { items, count } => {
                    fields.add("new", items);
                    fields.add("count", count);
                }
                Difference::Gone { items, count } => {
                    fields.add("gone", items);
                    fields.add("count", count);
                }
            }
        });
    }

    fn read(json: &Json) -> Option<Self> {
        let count = || usize::read(json.get("count")?);
        let kind = if let Some(items) = json.get("new") {
            Difference::New {
                items: Word::read(items)?,
                count: count()?,
            }
        } else if let Some(items) = json.get("gone") {
            Difference::Gone {
                items: Word::read(items)?,
                count: count()?,
            }
        } else {
            Difference::Other {
                from: Word::read(json.get("from")?)?,
                to: Word::read(json.get("to")?)?,
            }
        };
        let at = json.get("at").map_or(Some(String::new()), Word::read)?;
        Some(Self { at, kind })
    }
}

impl Word for Named {
    fn write(&self, out: &mut String) {
        object(out, |fields| match self {
            Self::Role(role, label) => {
                fields.add("role", role);
                fields.add("label", label);
            }
            Self::Id(id) => fields.add("id", id),
            Self::Text(text) => fields.add("text", text),
            Self::Field(label) => fields.add("field", label),
        });
    }

    fn read(json: &Json) -> Option<Self> {
        let Json::Obj(fields) = json else {
            return None;
        };
        let text = |json: &Json| String::read(json);
        Some(match &fields[..] {
            [(role, name), (label, text)] if role == "role" && label == "label" => {
                Self::Role(Word::read(name)?, Word::read(text)?)
            }
            [(name, value)] if name == "id" => Self::Id(text(value)?),
            [(name, value)] if name == "text" => Self::Text(text(value)?),
            [(name, value)] if name == "field" => Self::Field(text(value)?),
            _ => return None,
        })
    }
}

/// A text by itself, `{"files": ["/tmp/a.txt"]}` or `{"picture": "/tmp/a.png"}`.
impl Word for Handed {
    fn write(&self, out: &mut String) {
        match self {
            Self::Text(text) => text.write(out),
            Self::Files(paths) => object(out, |fields| fields.add("files", paths)),
            Self::Picture(path) => object(out, |fields| fields.add("picture", path)),
        }
    }

    fn read(json: &Json) -> Option<Self> {
        let Json::Obj(fields) = json else {
            return Word::read(json).map(Self::Text);
        };
        Some(match &fields[..] {
            [(name, paths)] if name == "files" => Self::Files(Word::read(paths)?),
            [(name, path)] if name == "picture" => Self::Picture(Word::read(path)?),
            _ => return None,
        })
    }
}

/// A key as it is pressed, `{"key": "right"}`, or `{"pad": "south"}`.
impl Word for Held {
    fn write(&self, out: &mut String) {
        match self {
            Self::Key(keys) => keys.write(out),
            Self::Pad(name) => object(out, |fields| fields.add("pad", name)),
        }
    }

    fn read(json: &Json) -> Option<Self> {
        if let Json::Obj(fields) = json
            && let [(name, button)] = &fields[..]
            && name == "pad"
        {
            return Word::read(button).map(Self::Pad);
        }
        Word::read(json).map(Self::Key)
    }
}

/// The first field says what to do: `{"click": 17, "times": 2}`.
impl Word for Act {
    fn write(&self, out: &mut String) {
        object(out, |fields| match self {
            Self::Click { view, times } => {
                fields.add("click", view);
                fields.add_if(*times != 1, "times", times);
            }
            Self::ContextMenu(view) => fields.add("context_menu", view),
            Self::Hover(view) => fields.add("hover", view),
            Self::Focus(view) => fields.add("focus", view),
            Self::Type { view, text } => {
                fields.add("type", text);
                fields.add_some("in", view);
            }
            Self::Press(keys) => fields.add("press", keys),
            Self::Pad(name) => fields.add("pad", name),
            Self::Hold(held) => fields.add("hold", held),
            Self::Release(held) => fields.add("release", held),
            Self::Drag { view, by } => {
                fields.add("drag", view);
                fields.add("by", by);
            }
            Self::Scroll { view, by } => {
                fields.add("scroll", view);
                fields.add("by", by);
            }
            Self::Pinch { view, times } => {
                fields.add("pinch", view);
                fields.add("times", times);
            }
            Self::Paste { view, what } => {
                fields.add("paste", what);
                fields.add_some("in", view);
            }
            Self::Drop { view, what } => {
                fields.add("drop", view);
                fields.add("what", what);
            }
            Self::Select { view, part } => {
                fields.add("select", part);
                fields.add_some("in", view);
            }
            Self::Resize(size) => fields.add("resize", size),
            Self::Back => fields.add("back", &true),
            Self::Set { cell, value } => {
                fields.add("set", cell);
                fields.add("to", value);
            }
        });
    }

    fn read(json: &Json) -> Option<Self> {
        let Json::Obj(fields) = json else {
            return None;
        };
        let (name, what) = fields.first()?;
        // Nothing that isn't understood may be left out here: something else than asked for would happen.
        let other = match &fields[1..] {
            [] => None,
            [(name, value)] => Some((name.as_str(), value)),
            _ => return None,
        };
        let by = || match other? {
            ("by", by) => <[f32; 2]>::read(by),
            _ => None,
        };
        let place = || match other {
            None => Some(None),
            Some(("in", view)) => Some(Some(Word::read(view)?)),
            Some(_) => None,
        };
        let is_alone = other.is_none();
        Some(match name.as_str() {
            "click" => Self::Click {
                view: Word::read(what)?,
                times: match other {
                    None => 1,
                    Some(("times", times)) => Word::read(times)?,
                    Some(_) => return None,
                },
            },
            "context_menu" if is_alone => Self::ContextMenu(Word::read(what)?),
            "hover" if is_alone => Self::Hover(Word::read(what)?),
            "focus" if is_alone => Self::Focus(Word::read(what)?),
            "type" => Self::Type {
                view: place()?,
                text: Word::read(what)?,
            },
            "paste" => Self::Paste {
                view: place()?,
                what: Word::read(what)?,
            },
            "drop" => match other? {
                ("what", handed) => Self::Drop {
                    view: Word::read(what)?,
                    what: Word::read(handed)?,
                },
                _ => return None,
            },
            "select" => Self::Select {
                view: place()?,
                part: Word::read(what)?,
            },
            "press" if is_alone => Self::Press(Word::read(what)?),
            "pad" if is_alone => Self::Pad(Word::read(what)?),
            "hold" if is_alone => Self::Hold(Word::read(what)?),
            "release" if is_alone => Self::Release(Word::read(what)?),
            "drag" => Self::Drag {
                view: Word::read(what)?,
                by: by()?,
            },
            "scroll" => Self::Scroll {
                view: Word::read(what)?,
                by: by()?,
            },
            "pinch" => match other? {
                ("times", times) => Self::Pinch {
                    view: Word::read(what)?,
                    times: Word::read(times)?,
                },
                _ => return None,
            },
            "resize" if is_alone => Self::Resize(Word::read(what)?),
            "back" if is_alone => Self::Back,
            "set" => match other? {
                ("to", value) => Self::Set {
                    cell: Word::read(what)?,
                    value: value.clone(),
                },
                _ => return None,
            },
            _ => return None,
        })
    }
}

impl Question {
    /// As it is sent.
    pub fn text(&self) -> String {
        let mut out = String::new();
        object(&mut out, |fields| {
            fields.add_some("window", &self.window);
            fields.add_some("act", &self.act);
            fields.add_some("wait", &self.wait);
            fields.add_list("find", &self.find);
            fields.add_some("look", &self.look);
            fields.add_some("state", &self.state);
            fields.add_if(self.notes, "notes", &true);
            fields.add_some("paint", &self.paint);
            fields.add_some("since", &self.since);
            fields.add_some("log", &self.log);
        });
        out
    }

    /// Reads what [`text`](Self::text) made. A question with something in it that isn't known here is an error, and nothing of it may be done.
    pub fn read(text: &str) -> Result<Self, String> {
        let Json::Obj(fields) = Json::parse(text)? else {
            return Err("a question is an object".into());
        };
        let mut out = Self::default();
        for (name, value) in &fields {
            let is_read = match name.as_str() {
                "window" => set(&mut out.window, value),
                "act" => set(&mut out.act, value),
                "wait" => set(&mut out.wait, value),
                "find" => set(&mut out.find, value),
                "look" => set(&mut out.look, value),
                "state" => set(&mut out.state, value),
                "notes" => set(&mut out.notes, value),
                "paint" => set(&mut out.paint, value),
                "since" => set(&mut out.since, value),
                "log" => set(&mut out.log, value),
                _ => None,
            };
            is_read.ok_or_else(|| wrong(name))?;
        }
        match out.wait {
            Some(Wait { within, .. }) if within < 0.0 => Err("no time can pass backwards".into()),
            _ => Ok(out),
        }
    }
}

fn set<T: Word>(field: &mut T, value: &Json) -> Option<()> {
    *field = T::read(value)?;
    Some(())
}

/// Why nothing of the whole is understood.
fn wrong(name: &str) -> String {
    format!("`{name}` isn't understood")
}

impl View {
    /// `place` is the number of its place: many views are made in the same one, so an answer has each place once.
    fn write(&self, place: Option<usize>, out: &mut String) {
        object(out, |fields| {
            fields.add("view", &self.number);
            fields.add("kind", &self.kind);
            fields.add("spot", &self.spot);
            fields.add_if(self.depth > 0, "depth", &self.depth);
            fields.add_if(self.name != self.kind.name(), "name", &self.name);
            fields.add_if(self.is_own, "own", &true);
            fields.add_some("place", &place);
            fields.add_if(self.role != Role::None, "role", &self.role);
            for (name, text) in [
                ("id", &self.id),
                ("label", &self.label),
                ("text", &self.text),
                ("value", &self.value),
                ("placeholder", &self.placeholder),
                ("hint", &self.hint),
            ] {
                fields.add_if(!text.is_empty(), name, text);
            }
            fields.add_if(self.label_is_inside, "inside", &true);
            fields.add_if(self.pad != [0.0; 4], "pad", &self.pad);
            fields.add_if(self.gap != 0.0, "gap", &self.gap);
            fields.add_list("states", &self.states);
            fields.add_if(self.opacity != 1.0, "opacity", &self.opacity);
            fields.add_some("scroll", &self.scroll);
            fields.add_some("items", &self.items);
            fields.add_list("events", &self.events);
            fields.add_some("item", &self.item);
        });
    }

    fn read(reader: &mut Reader<'_>, places: &[Place]) -> Result<Self, String> {
        let mut out = Self {
            number: 0,
            depth: 0,
            kind: NodeKind::Box,
            name: String::new(),
            is_own: false,
            place: None,
            role: Role::None,
            id: String::new(),
            label: String::new(),
            label_is_inside: false,
            text: String::new(),
            value: String::new(),
            placeholder: String::new(),
            hint: String::new(),
            spot: Spot::None,
            pad: [0.0; 4],
            gap: 0.0,
            states: Vec::new(),
            opacity: 1.0,
            scroll: None,
            items: None,
            events: Vec::new(),
            item: None,
        };
        reader.object(|reader, name| {
            let value = &reader.value()?;
            let is_read = match name {
                "view" => set(&mut out.number, value),
                "kind" => set(&mut out.kind, value),
                "spot" => set(&mut out.spot, value),
                "depth" => set(&mut out.depth, value),
                "name" => set(&mut out.name, value),
                "own" => set(&mut out.is_own, value),
                "place" => {
                    let place = usize::read(value).and_then(|at| places.get(at));
                    out.place = place.cloned();
                    place.map(drop)
                }
                "role" => set(&mut out.role, value),
                "id" => set(&mut out.id, value),
                "label" => set(&mut out.label, value),
                "text" => set(&mut out.text, value),
                "value" => set(&mut out.value, value),
                "placeholder" => set(&mut out.placeholder, value),
                "hint" => set(&mut out.hint, value),
                "inside" => set(&mut out.label_is_inside, value),
                "pad" => set(&mut out.pad, value),
                "gap" => set(&mut out.gap, value),
                "states" => set(&mut out.states, value),
                "opacity" => set(&mut out.opacity, value),
                "scroll" => set(&mut out.scroll, value),
                "items" => set(&mut out.items, value),
                "events" => set(&mut out.events, value),
                "item" => set(&mut out.item, value),
                _ => None,
            };
            is_read.ok_or_else(|| wrong(name))
        })?;
        if out.name.is_empty() {
            out.name = out.kind.name().into();
        }
        Ok(out)
    }
}

/// The places of the source that views are made in, each once, and which one each view has.
fn places(views: &[View]) -> (Vec<&Place>, Vec<Option<usize>>) {
    let mut all = Vec::new();
    let mut numbers = HashMap::new();
    let of_view = views.iter().map(|view| {
        let place = view.place.as_ref()?;
        Some(*numbers.entry(place).or_insert_with(|| {
            all.push(place);
            all.len() - 1
        }))
    });
    let of_view = of_view.collect();
    (all, of_view)
}

/// Reads all places. Their files are shared again, as there are few of them.
fn read_places(json: &Json) -> Option<Vec<Place>> {
    let mut files: Vec<Arc<str>> = Vec::new();
    let mut all = Vec::<Place>::read(json)?;
    for place in &mut all {
        match files.iter().find(|file| **file == place.file) {
            Some(file) => place.file = file.clone(),
            None => files.push(place.file.clone()),
        }
    }
    Some(all)
}

impl Moment {
    /// As it is sent, and next to it the pixels of the picture, which would be long as text.
    pub fn text(&self) -> (String, &[u8]) {
        let (places, of_view) = places(&self.views);
        let mut out = String::with_capacity(self.views.len() * 192);
        object(&mut out, |fields| {
            fields.add("name", &self.name);
            fields.add("window", &self.window);
            fields.add("now", &self.now);
            fields.add("entry", &self.entry);
            fields.add_list("windows", &self.windows);
            fields.add_list("around", &self.around);
            fields.add_some("next", &self.next);
            fields.add_if(self.is_still, "still", &true);
            fields.add_if(self.is_old, "old", &true);
            fields.add_some("refused", &self.refused);
            fields.add_if(self.is_secret, "secret", &true);
            fields.add_some("waited", &self.waited);
            fields.add_list("found", &self.found);
            if !self.views.is_empty() {
                fields.out.push_str(",\"places\":");
                list(fields.out, places);
                fields.out.push_str(",\"views\":[");
                for (at, (view, place)) in self.views.iter().zip(of_view).enumerate() {
                    fields.out.push_str(if at == 0 { "" } else { "," });
                    view.write(place, fields.out);
                }
                fields.out.push(']');
            }
            fields.add_if(self.left_out > 0, "left_out", &self.left_out);
            fields.add_list("focus", &self.focus);
            fields.add_list("state", &self.state);
            let more = self.state_left_out;
            fields.add_if(more > 0, "state_left_out", &more);
            fields.add_list("problems", &self.problems);
            fields.add_list("made_up", &self.made_up);
            fields.add_list("waits_for", &self.waits_for);
            fields.add_list("printed", &self.printed);
            fields.add_list("left_out_files", &self.left_out_files);
            fields.add_list("changed", &self.changed);
            fields.add_list("sent", &self.sent);
            fields.add_list("happened", &self.happened);
            fields.add_list("log", &self.log);
            fields.add_if(self.log_left_out > 0, "log_left_out", &self.log_left_out);
            fields.add_if(self.log_noted > 0.0, "log_noted", &self.log_noted);
            fields.add_some("stop", &self.stop);
            if let Some(picture) = &self.picture {
                fields.out.push_str(",\"picture\":");
                object(fields.out, |fields| {
                    fields.add("width", &picture.width);
                    fields.add("height", &picture.height);
                    fields.add("scale", &picture.scale);
                });
            }
        });
        let pixels = self.picture.as_ref();
        (out, pixels.map_or(&[][..], |picture| &picture.data))
    }

    /// Reads what [`text`](Self::text) made, where the places come before the views in them.
    pub fn read(text: &str, pixels: Vec<u8>) -> Result<Self, String> {
        let mut out = Self::default();
        let mut pixels = Some(pixels);
        let mut places = Vec::new();
        let mut reader = Reader::new(text);
        reader.object(|reader, name| {
            // They are nearly all of a long answer, so each is read by itself, without a `Json` of all.
            if name == "views" {
                return reader.array(|reader| {
                    out.views.push(View::read(reader, &places)?);
                    Ok(())
                });
            }
            let value = &reader.value()?;
            let is_read = match name {
                "name" => set(&mut out.name, value),
                "window" => set(&mut out.window, value),
                "now" => set(&mut out.now, value),
                "entry" => set(&mut out.entry, value),
                "windows" => set(&mut out.windows, value),
                "around" => set(&mut out.around, value),
                "next" => set(&mut out.next, value),
                "still" => set(&mut out.is_still, value),
                "old" => set(&mut out.is_old, value),
                "refused" => set(&mut out.refused, value),
                "secret" => set(&mut out.is_secret, value),
                "waited" => set(&mut out.waited, value),
                "found" => set(&mut out.found, value),
                "places" => read_places(value).map(|all| places = all),
                "left_out" => set(&mut out.left_out, value),
                "focus" => set(&mut out.focus, value),
                "state" => set(&mut out.state, value),
                "state_left_out" => set(&mut out.state_left_out, value),
                "problems" => set(&mut out.problems, value),
                "made_up" => set(&mut out.made_up, value),
                "waits_for" => set(&mut out.waits_for, value),
                "printed" => set(&mut out.printed, value),
                "left_out_files" => set(&mut out.left_out_files, value),
                "changed" => set(&mut out.changed, value),
                "sent" => set(&mut out.sent, value),
                "happened" => set(&mut out.happened, value),
                "log" => set(&mut out.log, value),
                "log_left_out" => set(&mut out.log_left_out, value),
                "log_noted" => set(&mut out.log_noted, value),
                "stop" => set(&mut out.stop, value),
                "picture" => {
                    out.picture = picture(value, pixels.take().unwrap_or_default());
                    out.picture.as_ref().map(drop)
                }
                _ => None,
            };
            is_read.ok_or_else(|| wrong(name))
        })?;
        reader.end()?;
        Ok(out)
    }
}

fn picture(json: &Json, data: Vec<u8>) -> Option<Pixels> {
    let out = Pixels {
        width: Word::read(json.get("width")?)?,
        height: Word::read(json.get("height")?)?,
        scale: Word::read(json.get("scale")?)?,
        data,
    };
    let pixels = u64::from(out.width) * u64::from(out.height);
    (pixels.checked_mul(4) == Some(out.data.len() as u64)).then_some(out)
}

impl Lost {
    /// As it is sent.
    pub fn text(&self) -> String {
        let (name, why) = match self {
            Self::Nobody => ("nobody", None),
            Self::Closed(why) => ("closed", Some(why)),
            Self::Busy { .. } => ("busy", None),
            Self::Mistakes(why) => ("mistakes", Some(why)),
            Self::Ended => ("ended", None),
            Self::ByPerson => ("by_person", None),
            Self::NotYours => ("not_yours", None),
            Self::Full => ("full", None),
            Self::Newer => ("newer", None),
            Self::Broken(why) => ("broken", Some(why)),
        };
        let mut out = String::new();
        object(&mut out, |fields| {
            fields.add("lost", &name);
            if let Some(why) = why {
                fields.add("why", why);
            }
            if let Self::Busy { ms, has_begun } = self {
                fields.add("ms", ms);
                fields.add("has_begun", has_begun);
            }
        });
        out
    }

    /// Reads what [`text`](Self::text) made. `None` for something else, such as a [`Moment`].
    pub fn read(text: &str) -> Option<Self> {
        let json = Json::parse(text).ok()?;
        Some(match json.get("lost")?.as_str()? {
            "nobody" => Self::Nobody,
            "closed" => Self::Closed(Word::read(json.get("why")?)?),
            "busy" => Self::Busy {
                ms: Word::read(json.get("ms")?)?,
                has_begun: Word::read(json.get("has_begun")?)?,
            },
            "mistakes" => Self::Mistakes(Word::read(json.get("why")?)?),
            "ended" => Self::Ended,
            "by_person" => Self::ByPerson,
            "not_yours" => Self::NotYours,
            "full" => Self::Full,
            "newer" => Self::Newer,
            "broken" => Self::Broken(Word::read(json.get("why")?)?),
            _ => return None,
        })
    }
}

impl Hello {
    /// As it is sent.
    pub fn text(&self) -> String {
        text(self)
    }

    /// Reads what [`text`](Self::text) made.
    pub fn read(text: &str) -> Result<Self, Lost> {
        let json = Json::parse(text).unwrap_or_default();
        match json.get("words").and_then(u32::read) {
            Some(words) if words > WORDS => Err(Lost::Newer),
            _ => {
                let hello = Word::read(&json);
                hello.ok_or_else(|| Lost::Broken("it doesn't say who it is".to_owned()))
            }
        }
    }
}
