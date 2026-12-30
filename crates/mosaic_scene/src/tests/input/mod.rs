//! Input: who hears of what, in which order, and what it does.

mod bars;
mod carrying;
mod claims;
mod command;
mod focus;
mod hits;
mod hovering;
mod kept;
mod keys;
mod layers;
mod menu_bar;
mod presses;
mod random;
mod rules;
mod scrolls;

use std::ops::{Deref, DerefMut};

use mosaic_abi::{EventId, Interaction};

use super::{Call, Spec, World};
use crate::{
    Ask, Button, EventData, Input, Key, Modifiers, NamedKey, NodeId, Point, PointerAction,
    PointerKind, Scene, Value,
};

/// A window whose views have names.
pub(super) struct Stage {
    pub world: World,
    pub names: Vec<(NodeId, String)>,
}

impl Deref for Stage {
    type Target = World;
    fn deref(&self) -> &World {
        &self.world
    }
}

impl DerefMut for Stage {
    fn deref_mut(&mut self) -> &mut World {
        &mut self.world
    }
}

/// A view that hears of these events.
pub(super) fn hears(spec: Spec, events: &[EventId]) -> Spec {
    events.iter().fold(spec, |spec, &event| spec.on(event))
}

/// Everything about a pointer.
pub(super) const POINTER: [EventId; 4] = [
    EventId::PointerDown,
    EventId::PointerMove,
    EventId::PointerUp,
    EventId::PointerCancel,
];

pub(super) fn yes() -> Value {
    Value::Bool(true)
}

impl Stage {
    /// A window of 400 by 300 px with this in it. The first is called `a`, what is in it in the order of the tree `b`,
    /// `c` and so on.
    pub fn new(spec: Spec) -> Self {
        let mut stage = Self {
            world: World::new(400.0, 300.0),
            names: Vec::new(),
        };
        stage.put(spec);
        stage.check();
        stage.host.take();
        stage
    }

    /// Adds views at the end of the window, and names them like [`new`](Self::new).
    pub fn put(&mut self, spec: Spec) -> NodeId {
        let node = self.world.add(spec);
        self.name_all(node);
        node
    }

    /// The same in another view.
    pub fn put_in(&mut self, parent: &str, spec: Spec) -> NodeId {
        let parent = self.node(parent);
        let node = self.world.add_to(parent, spec);
        self.name_all(node);
        node
    }

    fn name_all(&mut self, node: NodeId) {
        let mut work = vec![node];
        while let Some(node) = work.pop() {
            let at = self.names.len();
            let letter = char::from(b'a' + (at % 26) as u8);
            let name = match at / 26 {
                0 => letter.to_string(),
                more => format!("{letter}{more}"),
            };
            self.names.push((node, name));
            let mut inside: Vec<NodeId> = self.scene.children(node).collect();
            inside.reverse();
            work.extend(inside);
        }
    }

    pub fn node(&self, name: &str) -> NodeId {
        let mut names = self.names.iter();
        names.find(|(_, n)| n == name).expect("no such view").0
    }

    pub fn name(&self, node: NodeId) -> &str {
        let mut names = self.names.iter();
        names.find(|(n, _)| *n == node).map_or("?", |(_, n)| n)
    }

    pub fn wait(&mut self, ms: f64) {
        self.now += ms;
    }

    pub fn pointer(
        &mut self,
        action: PointerAction,
        (kind, id): (PointerKind, i32),
        button: Button,
        x: f32,
        y: f32,
    ) {
        let time = self.now;
        self.input(Input::Pointer {
            time,
            action,
            position: Point::new(x, y),
            kind,
            id,
            button,
            pressure: 0.5,
            modifiers: Modifiers::default(),
        });
    }

    pub fn mouse(&mut self, action: PointerAction, x: f32, y: f32) {
        self.pointer(action, (PointerKind::Mouse, 0), Button::Primary, x, y);
    }

    pub fn finger(&mut self, id: i32, action: PointerAction, x: f32, y: f32) {
        self.pointer(action, (PointerKind::Touch, id), Button::Primary, x, y);
    }

    pub fn down(&mut self, x: f32, y: f32) {
        self.mouse(PointerAction::Down, x, y);
    }

    pub fn moved(&mut self, x: f32, y: f32) {
        self.mouse(PointerAction::Move, x, y);
    }

    pub fn up(&mut self, x: f32, y: f32) {
        self.mouse(PointerAction::Up, x, y);
    }

    /// Too late to be the second one of a double click.
    pub fn click(&mut self, x: f32, y: f32) {
        self.wait(1000.0);
        self.down(x, y);
        self.wait(50.0);
        self.up(x, y);
    }

    pub fn tap(&mut self, x: f32, y: f32) {
        self.wait(1000.0);
        self.finger(1, PointerAction::Down, x, y);
        self.wait(50.0);
        self.finger(1, PointerAction::Up, x, y);
    }

    pub fn press_key(&mut self, key: Key) -> bool {
        let time = self.now;
        let input = Input::Key { time, key };
        let world = &mut self.world;
        world.scene.input(input, &mut world.host)
    }

    pub fn key(&mut self, named: NamedKey) -> bool {
        self.press_key(Key {
            named,
            ..Key::default()
        })
    }

    pub fn let_go(&mut self, named: NamedKey) -> bool {
        let time = self.now;
        let key = Key {
            named,
            ..Key::default()
        };
        let world = &mut self.world;
        world
            .scene
            .input(Input::KeyUp { time, key }, &mut world.host)
    }

    pub fn shift(&mut self, named: NamedKey) -> bool {
        self.press_key(Key {
            named,
            modifiers: Modifiers {
                shift: true,
                ..Modifiers::default()
            },
            ..Key::default()
        })
    }

    pub fn wheel(&mut self, x: f32, y: f32, dx: f32, dy: f32) {
        let time = self.now;
        self.input(Input::Wheel {
            time,
            position: Point::new(x, y),
            delta: Point::new(dx, dy),
            precise: true,
            modifiers: Modifiers::default(),
        });
    }

    /// What happens in turns from now on.
    pub fn on_event(&mut self, f: impl FnMut(&mut Scene, NodeId, EventId, &EventData) + 'static) {
        self.host.event = Some(Box::new(f));
    }

    /// The events since the last time, one after the other.
    pub fn log(&mut self) -> Vec<String> {
        let calls = self.host.take();
        let mut log = Vec::new();
        for call in calls {
            let Call::Event(node, event, data) = call else {
                continue;
            };
            let more = match data {
                EventData::Hover(on) => format!(" {on}"),
                EventData::Drag(drag) => format!(" {:?}", drag.phase),
                EventData::Carried(carried) => {
                    let before = carried.before.map_or("the end", |node| self.name(node));
                    format!(" {} before {before}", self.name(carried.from))
                }
                EventData::Pointer(p) if p.clicks > 1 => format!(" {}", p.clicks),
                EventData::Pointer(p) if p.id > 0 => format!(" #{}", p.id),
                _ => String::new(),
            };
            log.push(format!("{} {}{more}", self.name(node), event.name()));
        }
        log
    }

    /// The names of all views in this state, in the order of their names.
    pub fn those(&self, what: Interaction) -> String {
        let is = |node: NodeId| self.scene.is(node, what);
        let names = self.names.iter().filter(|(node, _)| is(*node));
        names.map(|(_, name)| name.as_str()).collect()
    }

    pub fn focused(&self) -> &str {
        self.scene.focused().map_or("", |node| self.name(node))
    }

    pub fn asks(&mut self) -> Vec<Ask> {
        self.scene.take_asks()
    }

    pub fn offset(&self, name: &str) -> Point {
        let state = self.scene.scroll_state(self.node(name));
        state.expect("not a scroll").0
    }

    pub fn remove(&mut self, name: &str) {
        let node = self.node(name);
        self.scene.remove(node);
    }
}
