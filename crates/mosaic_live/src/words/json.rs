//! The words as JSON. What isn't there or has its usual value is left out, so an answer about many views stays small.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use mosaic_abi::{EventId, NodeKind, Role};
use mosaic_base::json::Json;
use mosaic_base::obj;

use super::{
    Act, Cell, CellKind, Changed, Difference, Differs, Happened, Hello, Instance, Item, Keys, Look,
    Lost, Moment, Named, Paint, Pixels, Place, Problem, Question, Refused, STATES, Scrolled, Sent,
    Spot, Stop, Until, View, WORDS, Wait, Window,
};

/// The largest number that JSON is sure to keep.
const EXACT: u64 = 1 << 53;

/// Something with a form as JSON. `None` for what isn't one.
trait Word: Sized {
    fn json(&self) -> Json;
    fn read(json: &Json) -> Option<Self>;
}

impl Word for bool {
    fn json(&self) -> Json {
        (*self).into()
    }

    fn read(json: &Json) -> Option<Self> {
        match json {
            Json::Bool(is) => Some(*is),
            _ => None,
        }
    }
}

impl Word for String {
    fn json(&self) -> Json {
        self.as_str().into()
    }

    fn read(json: &Json) -> Option<Self> {
        json.as_str().map(str::to_owned)
    }
}

impl Word for f64 {
    fn json(&self) -> Json {
        (*self).into()
    }

    fn read(json: &Json) -> Option<Self> {
        match json {
            Json::Num(number) if number.is_finite() => Some(*number),
            _ => None,
        }
    }
}

impl Word for f32 {
    /// With the few digits that make this number, and not the many of its exact value: `1.1`.
    fn json(&self) -> Json {
        self.to_string().parse::<f64>().unwrap_or_default().into()
    }

    #[allow(clippy::cast_possible_truncation, reason = "it comes from an `f32`")]
    fn read(json: &Json) -> Option<Self> {
        f64::read(json).map(|number| number as Self)
    }
}

/// The numbers of views use all bits after some time, so large ones are texts.
impl Word for u64 {
    fn json(&self) -> Json {
        match *self {
            large if large > EXACT => large.to_string().into(),
            number => number.into(),
        }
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
    fn json(&self) -> Json {
        (*self).into()
    }

    fn read(json: &Json) -> Option<Self> {
        u64::read(json).and_then(|number| number.try_into().ok())
    }
}

impl Word for u8 {
    fn json(&self) -> Json {
        u32::from(*self).into()
    }

    fn read(json: &Json) -> Option<Self> {
        u64::read(json).and_then(|number| number.try_into().ok())
    }
}

impl Word for usize {
    fn json(&self) -> Json {
        (*self as u64).json()
    }

    fn read(json: &Json) -> Option<Self> {
        u64::read(json).and_then(|number| number.try_into().ok())
    }
}

impl<T: Word> Word for Option<T> {
    fn json(&self) -> Json {
        self.as_ref().map_or(Json::Null, Word::json)
    }

    fn read(json: &Json) -> Option<Self> {
        match json {
            Json::Null => Some(None),
            json => T::read(json).map(Some),
        }
    }
}

impl<T: Word> Word for Vec<T> {
    fn json(&self) -> Json {
        Json::Arr(self.iter().map(Word::json).collect())
    }

    fn read(json: &Json) -> Option<Self> {
        json.as_arr()?.iter().map(T::read).collect()
    }
}

impl<T: Word + Copy + Default, const N: usize> Word for [T; N] {
    fn json(&self) -> Json {
        Json::Arr(self.iter().map(Word::json).collect())
    }

    fn read(json: &Json) -> Option<Self> {
        let all = Vec::<T>::read(json)?;
        all.try_into().ok()
    }
}

impl<A: Word, B: Word> Word for (A, B) {
    fn json(&self) -> Json {
        Json::Arr(vec![self.0.json(), self.1.json()])
    }

    fn read(json: &Json) -> Option<Self> {
        match json.as_arr()? {
            [a, b] => Some((A::read(a)?, B::read(b)?)),
            _ => None,
        }
    }
}

impl Word for Range<u32> {
    fn json(&self) -> Json {
        [self.start, self.end].json()
    }

    fn read(json: &Json) -> Option<Self> {
        <[u32; 2]>::read(json).map(|[start, end]| start..end)
    }
}

/// Names that both sides know.
macro_rules! named {
    ($($name:ident),*) => {$(
        impl Word for $name {
            fn json(&self) -> Json {
                self.name().into()
            }

            fn read(json: &Json) -> Option<Self> {
                Self::from_name(json.as_str()?)
            }
        }
    )*};
}
named!(EventId, NodeKind, Role);

impl Word for CellKind {
    fn json(&self) -> Json {
        self.name().into()
    }

    fn read(json: &Json) -> Option<Self> {
        let name = json.as_str()?;
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

impl Word for &'static str {
    fn json(&self) -> Json {
        (*self).into()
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
            fn json(&self) -> Json {
                let mut fields = Vec::new();
                let usual = Self::default();
                $(if self.$field != usual.$field {
                    fields.push((stringify!($field).to_owned(), self.$field.json()));
                })*
                Json::Obj(fields)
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
    Paint { scale, down_to }
    Window { number, name, title, size, scale, bottom }
    Refused { why, hit, is_gone }
    Instance { name, path, cells }
    Cell { name, kind, ty, value, count }
    Problem { kind, message, view, place }
    Changed { name, path, parts }
    Sent { name, path, event, before }
    Happened { kind, what }
    Stop { code, message, hint, place, line }
}

impl Word for Look {
    fn json(&self) -> Json {
        let mut fields = vec![("most".to_owned(), self.most.json())];
        fields.extend(self.inside.map(|view| ("inside".to_owned(), view.json())));
        Json::Obj(fields)
    }

    fn read(json: &Json) -> Option<Self> {
        Some(Self {
            inside: Word::read(json.get("inside").unwrap_or(&Json::Null))?,
            most: Word::read(json.get("most")?)?,
        })
    }
}

/// `src/main.mos:12:3-13:10`
impl Word for Place {
    fn json(&self) -> Json {
        let (line, column) = self.to;
        format!("{self}-{line}:{column}").into()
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
    fn json(&self) -> Json {
        match self {
            Self::At(at) => at.json(),
            Self::Inline => "inline".into(),
            Self::Away => "away".into(),
            Self::Closed => "closed".into(),
            Self::None => "none".into(),
        }
    }

    fn read(json: &Json) -> Option<Self> {
        Some(match json.as_str() {
            None => Self::At(Word::read(json)?),
            Some("inline") => Self::Inline,
            Some("away") => Self::Away,
            Some("closed") => Self::Closed,
            Some("none") => Self::None,
            Some(_) => return None,
        })
    }
}

impl Word for Scrolled {
    fn json(&self) -> Json {
        [self.at, self.most].json()
    }

    fn read(json: &Json) -> Option<Self> {
        <[[f32; 2]; 2]>::read(json).map(|[at, most]| Self { at, most })
    }
}

impl Word for Item {
    fn json(&self) -> Json {
        let mut all = vec![self.role.json(), self.label.json()];
        all.extend(self.is_disabled.then_some(Json::from(true)));
        Json::Arr(all)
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
    fn json(&self) -> Json {
        let mut fields = Vec::new();
        if !self.at.is_empty() {
            fields.push(("at".to_owned(), self.at.json()));
        }
        let mut add = |name: &str, value: Json| fields.push((name.to_owned(), value));
        match &self.kind {
            Difference::Other { from, to } => {
                add("from", from.json());
                add("to", to.json());
            }
            Difference::New { items, count } => {
                add("new", items.json());
                add("count", count.json());
            }
            Difference::Gone { items, count } => {
                add("gone", items.json());
                add("count", count.json());
            }
        }
        Json::Obj(fields)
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
    fn json(&self) -> Json {
        match self {
            Self::Role(role, label) => obj! { "role" => role.name(), "label" => label.as_str() },
            Self::Id(id) => obj! { "id" => id.as_str() },
            Self::Text(text) => obj! { "text" => text.as_str() },
            Self::Field(label) => obj! { "field" => label.as_str() },
        }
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

/// The first field says what to do: `{"click": 17, "times": 2}`.
impl Word for Act {
    fn json(&self) -> Json {
        match self {
            Self::Click { view, times } => match times {
                1 => obj! { "click" => view.json() },
                times => obj! { "click" => view.json(), "times" => times.json() },
            },
            Self::Hover(view) => obj! { "hover" => view.json() },
            Self::Focus(view) => obj! { "focus" => view.json() },
            Self::Type { view, text } => match view {
                None => obj! { "type" => text.as_str() },
                Some(view) => obj! { "type" => text.as_str(), "in" => view.json() },
            },
            Self::Press(keys) => obj! { "press" => keys.json() },
            Self::Drag { view, by } => obj! { "drag" => view.json(), "by" => by.json() },
            Self::Scroll { view, by } => obj! { "scroll" => view.json(), "by" => by.json() },
            Self::Resize(size) => obj! { "resize" => size.json() },
            Self::Back => obj! { "back" => true },
            Self::Set { cell, value } => obj! { "set" => cell.as_str(), "to" => value.clone() },
        }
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
            "hover" if is_alone => Self::Hover(Word::read(what)?),
            "focus" if is_alone => Self::Focus(Word::read(what)?),
            "type" => Self::Type {
                view: match other {
                    None => None,
                    Some(("in", view)) => Some(Word::read(view)?),
                    Some(_) => return None,
                },
                text: Word::read(what)?,
            },
            "press" if is_alone => Self::Press(Word::read(what)?),
            "drag" => Self::Drag {
                view: Word::read(what)?,
                by: by()?,
            },
            "scroll" => Self::Scroll {
                view: Word::read(what)?,
                by: by()?,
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

/// `{"ms": 500, "rest": true}`
impl Word for Wait {
    fn json(&self) -> Json {
        let mut fields = vec![("ms".to_owned(), self.within.json())];
        fields.extend((self.until == Until::Rest).then(|| ("rest".to_owned(), true.into())));
        Json::Obj(fields)
    }

    fn read(json: &Json) -> Option<Self> {
        let until = match json.get("rest") {
            Some(Json::Bool(true)) => Until::Rest,
            None => Until::Over,
            Some(_) => return None,
        };
        let within = f64::read(json.get("ms")?).filter(|ms| *ms >= 0.0)?;
        Some(Self { until, within })
    }
}

impl Question {
    /// As it is sent.
    pub fn json(&self) -> Json {
        let mut fields = Vec::new();
        let mut add = |name: &str, value: Option<Json>| {
            fields.extend(value.map(|value| (name.to_owned(), value)));
        };
        add("window", self.window.map(|window| window.json()));
        add("act", self.act.as_ref().map(Word::json));
        add("wait", self.wait.as_ref().map(Word::json));
        add("find", (!self.find.is_empty()).then(|| self.find.json()));
        add("look", self.look.as_ref().map(Word::json));
        add("state", self.state.as_ref().map(Word::json));
        add("notes", self.notes.then(|| true.into()));
        add("paint", self.paint.as_ref().map(Word::json));
        add("since", self.since.map(|entry| entry.json()));
        Json::Obj(fields)
    }

    /// Reads what [`json`](Self::json) made. A question with something in it that isn't known here is an error, and nothing of it may be done.
    pub fn read(json: &Json) -> Result<Self, String> {
        let Json::Obj(fields) = json else {
            return Err("a question is an object".into());
        };
        let mut out = Self::default();
        for (name, value) in fields {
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
                _ => None,
            };
            is_read.ok_or_else(|| format!("`{name}` isn't understood"))?;
        }
        Ok(out)
    }
}

fn set<T: Word>(field: &mut T, value: &Json) -> Option<()> {
    *field = T::read(value)?;
    Some(())
}

impl View {
    /// `places` has each place once, and its number: many views are made in the same one.
    fn json(&self, places: &mut Places) -> Json {
        let mut fields = vec![
            ("view".to_owned(), self.number.json()),
            ("kind".to_owned(), self.kind.json()),
            ("spot".to_owned(), self.spot.json()),
        ];
        let mut add = |name: &str, is_there: bool, value: &dyn Fn() -> Json| {
            if is_there {
                fields.push((name.to_owned(), value()));
            }
        };
        add("depth", self.depth > 0, &|| self.depth.json());
        add("name", self.name != self.kind.name(), &|| self.name.json());
        add("own", self.is_own, &|| true.into());
        if let Some(place) = &self.place {
            let number = places.number(place);
            add("place", true, &|| number.json());
        }
        add("role", self.role != Role::None, &|| self.role.json());
        for (name, text) in [
            ("id", &self.id),
            ("label", &self.label),
            ("text", &self.text),
            ("value", &self.value),
            ("placeholder", &self.placeholder),
            ("hint", &self.hint),
        ] {
            add(name, !text.is_empty(), &|| text.json());
        }
        add("inside", self.label_is_inside, &|| true.into());
        add("pad", self.pad != [0.0; 4], &|| self.pad.json());
        add("gap", self.gap != 0.0, &|| self.gap.json());
        add("states", !self.states.is_empty(), &|| self.states.json());
        add("opacity", self.opacity != 1.0, &|| self.opacity.json());
        add("scroll", self.scroll.is_some(), &|| self.scroll.json());
        add("items", self.items.is_some(), &|| self.items.json());
        add("events", !self.events.is_empty(), &|| self.events.json());
        add("item", self.item.is_some(), &|| self.item.json());
        Json::Obj(fields)
    }

    fn read(json: &Json, places: &[Place]) -> Option<Self> {
        let Json::Obj(fields) = json else {
            return None;
        };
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
        for (name, value) in fields {
            match name.as_str() {
                "view" => set(&mut out.number, value)?,
                "kind" => {
                    set(&mut out.kind, value)?;
                    if out.name.is_empty() {
                        out.name = out.kind.name().into();
                    }
                }
                "spot" => set(&mut out.spot, value)?,
                "depth" => set(&mut out.depth, value)?,
                "name" => set(&mut out.name, value)?,
                "own" => set(&mut out.is_own, value)?,
                "place" => out.place = Some(places.get(usize::read(value)?)?.clone()),
                "role" => set(&mut out.role, value)?,
                "id" => set(&mut out.id, value)?,
                "label" => set(&mut out.label, value)?,
                "text" => set(&mut out.text, value)?,
                "value" => set(&mut out.value, value)?,
                "placeholder" => set(&mut out.placeholder, value)?,
                "hint" => set(&mut out.hint, value)?,
                "inside" => set(&mut out.label_is_inside, value)?,
                "pad" => set(&mut out.pad, value)?,
                "gap" => set(&mut out.gap, value)?,
                "states" => set(&mut out.states, value)?,
                "opacity" => set(&mut out.opacity, value)?,
                "scroll" => set(&mut out.scroll, value)?,
                "items" => set(&mut out.items, value)?,
                "events" => set(&mut out.events, value)?,
                "item" => set(&mut out.item, value)?,
                _ => return None,
            }
        }
        Some(out)
    }
}

/// The places of the source that views are made in, each once.
#[derive(Default)]
struct Places {
    all: Vec<Json>,
    numbers: HashMap<Place, usize>,
}

impl Places {
    fn number(&mut self, place: &Place) -> usize {
        if let Some(number) = self.numbers.get(place) {
            return *number;
        }
        self.all.push(place.json());
        self.numbers.insert(place.clone(), self.all.len() - 1);
        self.all.len() - 1
    }

    /// Files are shared again, as there are few of them.
    fn read(json: &Json) -> Option<Vec<Place>> {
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
}

impl Moment {
    /// As it is sent, and next to it the pixels of the picture, which would be long as text.
    pub fn json(&self) -> (Json, &[u8]) {
        let mut places = Places::default();
        let views = self.views.iter().map(|view| view.json(&mut places));
        let views: Vec<Json> = views.collect();
        let mut fields = vec![
            ("name".to_owned(), self.name.json()),
            ("window".to_owned(), self.window.json()),
            ("now".to_owned(), self.now.json()),
            ("entry".to_owned(), self.entry.json()),
        ];
        let mut add = |name: &str, value: Option<Json>| {
            fields.extend(value.map(|value| (name.to_owned(), value)));
        };
        add("windows", some(&self.windows));
        add("around", some(&self.around));
        add("next", self.next.map(|next| next.json()));
        add("still", self.is_still.then(|| true.into()));
        add("old", self.is_old.then(|| true.into()));
        add("refused", self.refused.as_ref().map(Word::json));
        add("found", some(&self.found));
        add(
            "places",
            (!views.is_empty()).then_some(Json::Arr(places.all)),
        );
        add("views", (!views.is_empty()).then_some(Json::Arr(views)));
        add(
            "left_out",
            (self.left_out > 0).then(|| self.left_out.json()),
        );
        add("focus", some(&self.focus));
        add("state", some(&self.state));
        add(
            "state_left_out",
            (self.state_left_out > 0).then(|| self.state_left_out.json()),
        );
        add("problems", some(&self.problems));
        add("made_up", some(&self.made_up));
        add("waits_for", some(&self.waits_for));
        add("printed", some(&self.printed));
        add("left_out_files", some(&self.left_out_files));
        add("changed", some(&self.changed));
        add("sent", some(&self.sent));
        add("happened", some(&self.happened));
        add("stop", self.stop.as_ref().map(Word::json));
        let picture = self.picture.as_ref().map(|picture| {
            obj! {
                "width" => picture.width,
                "height" => picture.height,
                "scale" => picture.scale.json(),
            }
        });
        add("picture", picture);
        let pixels = self
            .picture
            .as_ref()
            .map_or(&[][..], |picture| &picture.data);
        (Json::Obj(fields), pixels)
    }

    /// Reads what [`json`](Self::json) made.
    pub fn read(json: &Json, pixels: Vec<u8>) -> Result<Self, String> {
        let Json::Obj(fields) = json else {
            return Err("an answer is an object".into());
        };
        let wrong = |name: &str| format!("`{name}` isn't understood");
        let places = match json.get("places") {
            None => Vec::new(),
            Some(places) => Places::read(places).ok_or_else(|| wrong("places"))?,
        };
        let mut out = Self::default();
        let mut pixels = Some(pixels);
        for (name, value) in fields {
            let is_read = match name.as_str() {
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
                "found" => set(&mut out.found, value),
                "places" => Some(()),
                "views" => value.as_arr().and_then(|views| {
                    let views = views.iter().map(|view| View::read(view, &places));
                    out.views = views.collect::<Option<_>>()?;
                    Some(())
                }),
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
                "stop" => set(&mut out.stop, value),
                "picture" => {
                    out.picture = picture(value, pixels.take().unwrap_or_default());
                    out.picture.is_some().then_some(())
                }
                _ => None,
            };
            is_read.ok_or_else(|| wrong(name))?;
        }
        Ok(out)
    }
}

/// Nothing for an empty list.
fn some<T: Word>(all: &Vec<T>) -> Option<Json> {
    (!all.is_empty()).then(|| all.json())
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
    pub fn json(&self) -> Json {
        match self {
            Self::Nobody => obj! { "lost" => "nobody" },
            Self::Closed(why) => obj! { "lost" => "closed", "why" => why.as_str() },
            Self::Busy { ms, has_begun } => {
                obj! { "lost" => "busy", "ms" => *ms, "has_begun" => *has_begun }
            }
            Self::Mistakes(why) => obj! { "lost" => "mistakes", "why" => why.as_str() },
            Self::Ended => obj! { "lost" => "ended" },
            Self::ByPerson => obj! { "lost" => "by_person" },
            Self::NotYours => obj! { "lost" => "not_yours" },
            Self::Full => obj! { "lost" => "full" },
            Self::Newer => obj! { "lost" => "newer" },
            Self::Broken(why) => obj! { "lost" => "broken", "why" => why.as_str() },
        }
    }

    /// Reads what [`json`](Self::json) made. `None` for something else, such as a [`Moment`].
    pub fn read(json: &Json) -> Option<Self> {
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
    pub fn json(&self) -> Json {
        Word::json(self)
    }

    /// Reads what [`json`](Self::json) made.
    pub fn read(json: &Json) -> Result<Self, Lost> {
        match json.get("words").and_then(u32::read) {
            Some(words) if words > WORDS => Err(Lost::Newer),
            _ => {
                Word::read(json).ok_or_else(|| Lost::Broken("it doesn't say who it is".to_owned()))
            }
        }
    }
}
