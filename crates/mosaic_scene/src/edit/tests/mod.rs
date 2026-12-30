//! Fields with a program behind them.
//!
//! Texts are written with `|` for the caret and `^` for the other end of the selection. Keys are written like
//! `Shift-Control-Left`; `'abc'` types letters.

mod compose;
mod keys;
mod pointer;
mod random;
mod selection;
mod texts;
mod time;
mod window;

use std::cell::RefCell;
use std::rc::Rc;

use mosaic_abi::{EventId, NodeKind, PropId};

use crate::tests::{Spec, World, string, view};
use crate::{
    Ask, Button, EventData, Key, Modifiers, NamedKey, NodeId, Point, Pointer, PointerKind, System,
    Value,
};

/// What the program makes of a text.
type Program = Box<dyn FnMut(&str) -> Option<String>>;

/// A window with one field, whose value is slot 0.
pub(super) struct Desk {
    pub world: World,
    pub field: NodeId,
    /// Every text that `change` was called with.
    pub changes: Rc<RefCell<Vec<String>>>,
    pub submits: Rc<RefCell<usize>>,
}

pub(super) fn field() -> Spec {
    view(NodeKind::TextInput)
        .slot(PropId::Value, 0)
        .on(EventId::Change)
}

pub(super) fn area() -> Spec {
    field().p(PropId::Multiline, Value::Bool(true))
}

/// Finds the marks in a text: the text without them, the other end of the selection, and the caret.
pub(super) fn marks(marked: &str) -> (String, usize, usize) {
    let at = |mark: char, other: char| {
        let before = marked.chars().take_while(|&c| c != mark);
        before.filter(|&c| c != other).count()
    };
    let caret = at('|', '^');
    let anchor = if marked.contains('^') {
        at('^', '|')
    } else {
        caret
    };
    (marked.replace(['|', '^'], ""), anchor, caret)
}

/// The opposite.
pub(super) fn with_marks(text: &str, anchor: usize, caret: usize) -> String {
    let mut out = String::new();
    for (at, c) in text.chars().map(Some).chain([None]).enumerate() {
        if at == anchor && anchor != caret {
            out.push('^');
        }
        if at == caret {
            out.push('|');
        }
        out.extend(c);
    }
    out
}

pub(super) fn parse_key(name: &str, system: System) -> Key {
    let mut key = Key::default();
    let mut rest = name;
    while let Some((modifier, after)) = rest.split_once('-') {
        match modifier {
            "Shift" => key.modifiers.shift = true,
            "Control" => key.modifiers.control = true,
            "Alt" => key.modifiers.alt = true,
            "Command" => key.modifiers.meta = true,
            _ => panic!("what is {name}?"),
        }
        rest = after;
    }
    key.command = if system == System::Apple {
        key.modifiers.meta
    } else {
        key.modifiers.control
    };
    use NamedKey as K;
    key.named = match rest {
        "Enter" => K::Enter,
        "Backspace" => K::Backspace,
        "Delete" => K::Delete,
        "Up" => K::Up,
        "Down" => K::Down,
        "Left" => K::Left,
        "Right" => K::Right,
        "Home" => K::Home,
        "End" => K::End,
        "PageUp" => K::PageUp,
        "PageDown" => K::PageDown,
        "Insert" => K::Insert,
        letter => {
            assert_eq!(letter.chars().count(), 1, "what is {name}?");
            key.base = letter.to_lowercase().as_str().into();
            key.text = if key.modifiers.shift {
                letter.to_uppercase().as_str().into()
            } else {
                letter.into()
            };
            K::Character
        }
    };
    key
}

impl Desk {
    /// The program takes every text.
    pub fn new(marked: &str, spec: Spec) -> Self {
        Self::with(marked, spec, |text| Some(text.into()))
    }

    /// `program` says what it makes of a text, or that it does nothing.
    pub fn with(
        marked: &str,
        spec: Spec,
        program: impl FnMut(&str) -> Option<String> + 'static,
    ) -> Self {
        let mut world = World::new(400.0, 300.0);
        let field = world.add(spec);
        let (text, anchor, caret) = marks(marked);
        world.set(field, 0, string(&text));
        let changes = Rc::new(RefCell::new(Vec::new()));
        let submits = Rc::new(RefCell::new(0));
        let mut program: Program = Box::new(program);
        let (heard, submitted) = (changes.clone(), submits.clone());
        world.host.event = Some(Box::new(move |scene, node, event, data| {
            if node == field
                && let (EventId::Change, EventData::Text(text)) = (event, data)
            {
                heard.borrow_mut().push(text.to_string());
                if let Some(new) = program(text) {
                    scene.set(node, 0, 0, string(&new));
                }
            }
            if event == EventId::Submit {
                *submitted.borrow_mut() += 1;
            }
        }));
        world.check();
        let mut desk = Self {
            world,
            field,
            changes,
            submits,
        };
        desk.focus(true);
        desk.world.scene.select(field, anchor, caret);
        desk.world.check();
        desk
    }

    pub fn system(mut self, system: System) -> Self {
        self.world.scene.set_system(system);
        self
    }

    pub fn ix(&self) -> u32 {
        self.world.scene.nodes.find(self.field).expect("gone")
    }

    pub fn focus(&mut self, on: bool) {
        let ix = self.ix();
        crate::edit::focused(&mut self.world.scene, ix, on);
        self.world.scene.deliver(&mut self.world.host);
    }

    pub fn key(&mut self, name: &str) -> bool {
        let ix = self.ix();
        let key = parse_key(name, self.world.scene.system);
        let World { scene, host, .. } = &mut self.world;
        let used = crate::edit::key(scene, Some(ix), &key, host);
        scene.deliver(host);
        used
    }

    pub fn insert(&mut self, text: &str) {
        let ix = self.ix();
        let World { scene, host, .. } = &mut self.world;
        crate::edit::insert(scene, ix, &text.into(), host);
        scene.deliver(host);
    }

    pub fn compose(&mut self, text: &str, selection: Option<(u32, u32)>) {
        self.compose_for(text, None, selection);
    }

    /// Composes a part of the text again.
    pub fn compose_for(
        &mut self,
        text: &str,
        over: Option<(u32, u32)>,
        selection: Option<(u32, u32)>,
    ) {
        let ix = self.ix();
        let World { scene, host, .. } = &mut self.world;
        crate::edit::compose(scene, ix, &text.into(), over, selection, host);
        scene.deliver(host);
    }

    /// An input method puts text in the place of a part.
    pub fn replace(&mut self, over: (u32, u32), text: &str) {
        let ix = self.ix();
        let World { scene, host, .. } = &mut self.world;
        crate::edit::insert_over(scene, ix, over, &text.into(), host);
        scene.deliver(host);
    }

    /// Runs keys, divided by spaces. Those in quotes are typed one by one.
    pub fn run(&mut self, keys: &str) {
        let mut rest = keys.trim_start();
        while !rest.is_empty() {
            if let Some(typed) = rest.strip_prefix('\'') {
                let (typed, after) = typed.split_once('\'').expect("no second quote");
                for c in typed.chars() {
                    self.insert(&c.to_string());
                }
                rest = after.trim_start();
            } else {
                let (key, after) = rest.split_once(' ').unwrap_or((rest, ""));
                self.key(key);
                rest = after.trim_start();
            }
        }
    }

    /// What is on the screen, with marks.
    pub fn state(&self) -> String {
        let input = crate::edit::field::field(&self.world.scene, self.ix()).expect("no field");
        let selection = input.selection();
        with_marks(input.text(), selection.anchor, selection.caret.index)
    }

    /// What the program has.
    pub fn value(&self) -> String {
        match self.world.scene.prop(self.field, PropId::Value) {
            Value::Str(text) => text.to_string(),
            _ => String::new(),
        }
    }

    pub fn asks(&mut self) -> Vec<Ask> {
        self.world.scene.take_asks()
    }

    /// What was copied, if that is what was asked for last.
    pub fn copied(&mut self) -> Option<String> {
        self.asks().into_iter().rev().find_map(|ask| match ask {
            Ask::Copy(text) => Some(text.to_string()),
            _ => None,
        })
    }

    pub fn press(&mut self, x: f32, y: f32, clicks: i32) -> bool {
        self.press_with(
            x,
            y,
            Pointer {
                clicks,
                ..Pointer::default()
            },
        )
    }

    pub fn press_with(&mut self, x: f32, y: f32, pointer: Pointer) -> bool {
        let ix = self.ix();
        let selects = crate::edit::press(&mut self.world.scene, ix, Point::new(x, y), &pointer);
        self.world.scene.deliver(&mut self.world.host);
        selects
    }

    pub fn drag(&mut self, x: f32, y: f32) {
        let ix = self.ix();
        crate::edit::drag(&mut self.world.scene, ix, Point::new(x, y));
    }

    pub fn release(&mut self) {
        let ix = self.ix();
        crate::edit::release(&mut self.world.scene, ix);
    }

    /// Where a position of the text is, relative to the field: its middle, and how wide it is to the next one.
    pub fn place(&self, index: usize) -> (f32, f32) {
        let scene = &self.world.scene;
        let ix = self.ix();
        let input = crate::edit::field::field(scene, ix).expect("no field");
        let inner = crate::edit::field::content_box(scene, ix);
        let offset = input.offset(inner.width, inner.height);
        let caret = input
            .block
            .paragraph
            .borrow()
            .caret(input.to_shown(index).into());
        (
            inner.x + caret.x - offset.x,
            inner.y + caret.y + caret.height / 2.0 - offset.y,
        )
    }
}

pub(super) fn finger(clicks: i32) -> Pointer {
    Pointer {
        kind: PointerKind::Touch,
        clicks,
        ..Pointer::default()
    }
}

pub(super) fn with_shift() -> Pointer {
    Pointer {
        clicks: 1,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        ..Pointer::default()
    }
}

pub(super) fn right_button() -> Pointer {
    Pointer {
        clicks: 1,
        button: Button::Secondary,
        ..Pointer::default()
    }
}
