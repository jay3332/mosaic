//! Input: what pointers and keys do, and who hears of it.
//!
//! | Module | What it does |
//! | --- | --- |
//! | `hit` | Which view is at a point, and where a point is in a view |
//! | `hover` | `hovered`, `hover`, the cursor, and things dragged over the window |
//! | `hint` | When layers with `hover_only` are shown |
//! | `carry` | Views that are carried to another place |
//! | `press` | Buttons, fingers and pens that are down: who gets their events, and who claims them |
//! | `click` | What the end of a press does: clicks, links, closing layers |
//! | `track` | How fast a pointer moves |
//! | `focus` | Which view has the keyboard, and how layers take it and give it back |
//! | `order` | Where Tab and the arrow keys go |
//! | `by_place` | Where the arrows of a gamepad go |
//! | `keys` | Keys that no handler has used |
//! | `command` | Keys of commands, which nothing else has used |
//! | `menu_bar` | Keys that lead to a bar of menus and back |
//! | `wheel` | Everything that scrolls |
//! | `bars` | Scroll bars |
//!
//! Views are remembered by [`NodeId`]. After every call of the program each of them may be gone, disabled or somewhere
//! else, so [`Scene::there`] comes before everything that is done with one.
//!
//! The scene calls the functions here that aren't methods: see `README.md`.

mod bars;
mod by_place;
mod carry;
mod click;
mod command;
mod focus;
mod hint;
mod hit;
mod hover;
mod keys;
mod menu_bar;
mod order;
mod press;
mod track;
mod wheel;

use mosaic_abi::{EventId, Interaction, PropId, Role};

use crate::look::{whole, yes};
use crate::node::{Flags, bit, dirty};
use crate::sheet::Group;
use crate::{
    AssistAction, DropItem, EventData, Host, Input, Modifiers, NodeId, Point, PointerAction,
    PointerKind, Scene, Value, edit,
};

pub(crate) use bars::{Bars, bars_in_cells, over_scroll, paint_over, update_bars};
pub(crate) use carry::{
    changed_lists, goes_by_keys, is_being_dropped, land, lifted, out_of_layout, picture_covers,
    pictured, places_moved, room_in, styles_without,
};
pub(crate) use command::keys_on;
pub use focus::FocusPast;
pub(crate) use hint::layer_is_open;
pub(crate) use wheel::least_move;

/// What is known about pointers and the keyboard.
#[derive(Default)]
pub(crate) struct InputState {
    /// Where a pointer was last, in px.
    pub pointer: Point,
    carrying: carry::Carrying,
    hover: hover::Hover,
    hint: hint::Hint,
    /// Those that are down now, in the order in which they came.
    presses: Vec<press::Press>,
    /// The views that are `pressed`.
    pressed: Vec<NodeId>,
    /// The last one that began.
    last: Option<press::Last>,
    focus: focus::Focus,
    /// Keys that a view has used, which hears when they are let go. In the order in which they went down.
    held: Vec<keys::Held>,
    /// The views that have commands, and some that were removed.
    commands: Vec<NodeId>,
    /// Which command a view has, for [`Scene::problems`].
    known_commands: Vec<(NodeId, usize)>,
    bars: bars::Shown,
    menu_bar: menu_bar::MenuBar,
    /// A press was the last thing that somebody did, and no key came after it: what gets the focus doesn't show it then.
    by_press: bool,
    /// The key comes from a gamepad.
    for_pad: bool,
}

/// A pointer at a time.
#[derive(Clone, Copy, Debug, Default)]
struct Moment {
    time: f64,
    /// In the window, in px.
    position: Point,
    pressure: f32,
    modifiers: Modifiers,
}

/// What the styles of a view say about how it takes part in input.
#[derive(Clone, Copy, Default)]
struct Part {
    focusable: bool,
    link: bool,
    tab_index: i32,
    /// A `FocusGroup`.
    group: Option<u8>,
    /// It is a cell of a table or a grid.
    cell: bool,
    grip: bool,
}

impl Scene {
    /// Handles input from the window, and calls the program for what it listens to.
    ///
    /// True if something was done with it. The platform can do what it likes with a key for which this is false: send
    /// what it types as [`Input::Text`], for example.
    pub fn input(&mut self, mut input: Input, host: &mut dyn Host) -> bool {
        if let Input::Pointer { time, .. } | Input::Wheel { time, .. } = &mut input
            && !time.is_finite()
        {
            *time = self.now;
        }
        let for_focus = matches!(
            input,
            Input::Key { .. }
                | Input::Text(_)
                | Input::Paste(_)
                | Input::PasteItems(_)
                | Input::Compose { .. }
                | Input::Replace { .. }
                | Input::Select(..)
        );
        if for_focus && self.moves_focus() {
            // The last turn may have opened a field, and what comes now is for that. In a terminal, all keys of a word can
            // come before the next frame.
            let time = match input {
                Input::Key { time, .. } => Some(time),
                _ => None,
            };
            self.settle_early(time, host);
        }
        let is_beside_alt = matches!(
            input,
            Input::HeldKey { .. }
                | Input::KeyUp { .. }
                | Input::Resize { .. }
                | Input::Pointer {
                    action: PointerAction::Move,
                    ..
                }
        );
        if !is_beside_alt {
            self.note_use_of_alt();
        }
        let used = self.handle(input, host);
        self.follow_input(host);
        used
    }

    /// What follows after each input.
    fn follow_input(&mut self, host: &mut dyn Host) {
        self.deliver(host);
        self.end_lost_presses();
        self.deliver(host);
        // Handlers may have removed or disabled what has the focus.
        self.check_focus();
        self.check_keys();
        self.deliver(host);
        self.update_carry(host);
        self.update_drop_target(host);
        self.deliver(host);
    }

    fn handle(&mut self, input: Input, host: &mut dyn Host) -> bool {
        match input {
            Input::Resize {
                size,
                scale,
                insets,
            } => self.resize(size, scale, insets),
            Input::Pointer {
                time,
                action,
                position,
                kind,
                id,
                button,
                pressure,
                modifiers,
            } => {
                self.hold_presses(time);
                self.deliver(host);
                let now = Moment {
                    time,
                    position: finite(position),
                    pressure,
                    modifiers,
                };
                if !matches!(action, PointerAction::Leave | PointerAction::Cancel) {
                    self.input.pointer = now.position;
                }
                match action {
                    PointerAction::Down => self.pointer_down(kind, id, button, now, host),
                    PointerAction::Move => self.pointer_moved(kind, id, now, host),
                    PointerAction::Up => self.pointer_up(kind, id, button, now, host),
                    PointerAction::Cancel => self.pointer_taken(kind, id, host),
                    PointerAction::Leave if kind == PointerKind::Touch => {
                        self.pointer_taken(kind, id, host);
                    }
                    PointerAction::Leave => self.pointer_left(time),
                }
            }
            Input::Wheel {
                time,
                position,
                delta,
                precise,
                modifiers,
            } => {
                let (position, delta) = (finite(position), finite(delta));
                return self.wheel(time, position, delta, precise, modifiers, host);
            }
            Input::Key { key, .. } => return self.key(&key, host),
            Input::KeyUp { key, .. } => return self.key_up(&key),
            Input::HeldKey {
                is_alt,
                pressed,
                modifiers,
            } => return self.held_key(is_alt, pressed, modifiers, host),
            Input::Text(text) => match self.text_input() {
                Some(ix) => edit::insert(self, ix, &text, host),
                None => return false,
            },
            Input::Paste(text) => return self.paste(vec![DropItem::Text(text)], host),
            Input::PasteItems(items) => return self.paste(items, host),
            // Nothing would end it in a window that isn't the active one.
            Input::Compose { .. } if self.input.focus.away => return false,
            Input::Compose {
                text,
                over,
                selection,
            } => match self.text_input() {
                Some(ix) => edit::compose(self, ix, &text, over, selection, host),
                None => return false,
            },
            Input::Replace { from, to, text } => match self.text_input() {
                Some(ix) => edit::insert_over(self, ix, (from, to), &text, host),
                None => return false,
            },
            Input::Select(from, to) => match self.text_input() {
                Some(ix) => edit::select(self, ix, from, to),
                None => return false,
            },
            Input::WindowFocus(on) => self.window_focus(on),
            Input::LeaveFocus => self.leave_focus(),
            Input::WindowShown(on) => {
                if !on {
                    // Nobody presses them for what can't be seen.
                    self.let_go_all();
                    self.let_carried_go(false);
                }
            }
            // Only the program knows this.
            Input::WindowFull(_) => {}
            Input::DragOver(position) => self.drag_over(position.map(finite), host),
            Input::Drop { position, items } => {
                return self.drop_at(finite(position), items, host);
            }
            Input::Assist { node, action } => return self.assist(node, action, host),
        }
        true
    }

    /// Does what assistive technology asks for.
    fn assist(&mut self, node: u64, action: AssistAction, host: &mut dyn Host) -> bool {
        let Some(id) = NodeId::from_u64(node) else {
            return false;
        };
        let Some(ix) = self.there(id) else {
            return false;
        };
        // It may answer late, when a modal layer has opened in front.
        let off = !self.is_reachable(ix, self.front_modal());
        let is_grip = self.picked_by(ix, true).is_some();
        match action {
            AssistAction::Press | AssistAction::Move if self.is_kept() => {
                self.let_carried_go(true);
            }
            AssistAction::Press if (self.can_click(ix) || is_grip) && !off => {
                self.press_without_pointer(ix, PointerKind::Assistive, Modifiers::default(), host);
            }
            AssistAction::Move if !off => match self.picked_by(ix, false) {
                Some(from) => self.want_kept(self.nodes.id(from), None, None),
                None => return false,
            },
            AssistAction::Press | AssistAction::Focus => {
                let Some(ix) = self.first_that_can_focus(ix) else {
                    return false;
                };
                self.bring_focus(ix);
            }
            AssistAction::Increment if !off => self.tell(id, EventId::Increment, host),
            AssistAction::Decrement if !off => self.tell(id, EventId::Decrement, host),
            AssistAction::SetText(text) if !off && self.is_text_input(ix) => {
                edit::replace(self, ix, &text, host);
            }
            AssistAction::ScrollIntoView => self.reveal_later(ix),
            _ => return false,
        }
        true
    }

    // The tree, as input sees it.

    /// Where a view is that can take part in input: in the window, and not on its way out.
    pub(crate) fn there(&self, id: NodeId) -> Option<u32> {
        let ix = self.nodes.find(id)?;
        self.nodes[ix].has(Flags::ATTACHED).then_some(ix)
    }

    /// The chain of a view: itself and those around it, up to the root of the window or its layer.
    fn chain(&self, ix: u32) -> impl Iterator<Item = u32> + '_ {
        std::iter::successors(Some(ix), |&at| match self.nodes[at].is_layer() {
            true => None,
            false => self.nodes.parent(at),
        })
    }

    /// A view and everything around it, up to the root of the window, also around layers.
    fn around(&self, ix: u32) -> impl Iterator<Item = u32> + '_ {
        std::iter::successors(Some(ix), |&at| self.nodes.parent(at))
    }

    /// Whether a view or one around it is disabled or `inert`. Then nothing in its chain gets events from the user.
    fn is_off(&self, ix: u32) -> bool {
        self.around(ix)
            .any(|at| self.is_disabled(at) || self.is_inert(at))
    }

    /// Whether `disabled` is set on a view itself.
    fn is_disabled(&self, ix: u32) -> bool {
        let node = &self.nodes[ix];
        if node.dirty & (dirty::MEANING | dirty::RULES) == 0 {
            node.has(Flags::OWN_DISABLED)
        } else {
            // It may have changed since styles were computed.
            yes(&self.value_now(ix, PropId::Disabled))
        }
    }

    /// Whether `inert` is set on a view itself.
    fn is_inert(&self, ix: u32) -> bool {
        let node = &self.nodes[ix];
        if node.dirty & (dirty::MEANING | dirty::RULES) == 0 {
            node.is_inert()
        } else {
            yes(&self.value_now(ix, PropId::Inert))
        }
    }

    fn part(&self, ix: u32) -> Part {
        let mut part = Part::default();
        let mut is_left_out = false;
        self.each_value(ix, Group::Meaning, |prop, value| match prop {
            PropId::Focusable => {
                part.focusable = yes(value);
                is_left_out = *value == Value::Bool(false);
            }
            PropId::Href => part.link = matches!(value, Value::Str(to) if !to.is_empty()),
            PropId::Grip => part.grip = yes(value),
            PropId::Role => part.cell = *value == Value::Enum(Role::Cell as u8),
            PropId::TabIndex => part.tab_index = whole(value),
            PropId::FocusGroup => {
                part.group = match value {
                    Value::Enum(group) => Some(*group),
                    _ => None,
                }
            }
            _ => {}
        });
        if is_left_out {
            // A control can still have the focus by a press or from code.
            part.tab_index = -1;
        }
        part
    }

    fn is_text_input(&self, ix: u32) -> bool {
        self.nodes[ix].kind == mosaic_abi::NodeKind::TextInput
    }

    /// Whether it is a control that a click does something to. Text fields aren't.
    fn can_click(&self, ix: u32) -> bool {
        !self.is_text_input(ix) && (self.nodes[ix].listens(EventId::Click) || self.part(ix).link)
    }

    /// One turn for an event without data, if the view is there and listens.
    fn tell(&mut self, id: NodeId, event: EventId, host: &mut dyn Host) {
        self.tell_with(id, event, &EventData::None, host);
    }

    /// One turn, if the view is there and listens. True if it was a key that the program used.
    fn tell_with(
        &mut self,
        id: NodeId,
        event: EventId,
        data: &EventData,
        host: &mut dyn Host,
    ) -> bool {
        match self.there(id) {
            Some(ix) if self.nodes[ix].listens(event) => host.event(self, id, event, data),
            _ => false,
        }
    }
}

/// Without infinities and what isn't a number, which the arithmetic here isn't made for.
fn finite(p: Point) -> Point {
    let side = |v: f32| {
        if v.is_nan() { 0.0 } else { v.clamp(-1e7, 1e7) }
    };
    Point::new(side(p.x), side(p.y))
}

fn minus(a: Point, b: Point) -> Point {
    Point::new(a.x - b.x, a.y - b.y)
}

fn plus(a: Point, b: Point) -> Point {
    Point::new(a.x + b.x, a.y + b.y)
}

fn distance(a: Point, b: Point) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Called for a node that leaves the tree and has some state, before its id stops working. It may come back somewhere
/// else, so what it takes part in stays: a press, for example. Everyone who looks for it finds out whether it did.
pub(crate) fn detached(scene: &mut Scene, ix: u32) {
    scene.focus_detached(ix);
    for what in [
        Interaction::Hovered,
        Interaction::Pressed,
        Interaction::Focused,
        Interaction::FocusVisible,
        Interaction::Carried,
        Interaction::Targeted,
    ] {
        scene.nodes[ix].state &= !bit(what);
    }
    if scene.nodes[ix].has(Flags::ASKED) {
        let id = scene.nodes.id(ix);
        scene.unsure.push(id);
    }
}

/// Called in every frame once everything is laid out: other things may be under the pointer now, new layers take the
/// focus, and something may be due. If that changes something, it is called again after the next layout, up to 3 times.
pub(crate) fn after_layout(scene: &mut Scene, host: &mut dyn Host) {
    let now = scene.now;
    scene.hold_presses(now);
    scene.end_lost_presses();
    scene.settle_focus();
    scene.check_keys();
    if !scene.repaint.is_empty() {
        scene.update_hover(now);
    }
    scene.update_pressed();
    for id in std::mem::take(&mut scene.unsure) {
        if let Some(ix) = scene.there(id) {
            scene.tell_state(ix);
        }
    }
    scene.update_hints(now);
    scene.update_cursor();
    scene.scroll_at_edges();
    scene.update_carry(host);
    scene.update_drop_target(host);
}

/// Called when views have moved after the layout of a frame.
pub(crate) fn places_changed(scene: &mut Scene) {
    let now = scene.now;
    scene.update_hover(now);
}

/// Called when a frame doesn't look again, although the program changed something after the last time. What it took out
/// of the tree and put back into it still has the pointer, a press or the focus, unless it can't have the focus any longer.
pub(crate) fn keep_states(scene: &mut Scene) {
    scene.update_pressed();
    scene.check_focus();
    if scene.is_carrying() {
        scene.mark_again();
    }
    let (hover, focus) = (&scene.input.hover, &scene.input.focus);
    let (hovered, focused) = (hover.chain.clone(), focus.chain.clone());
    let visible = focus.first().filter(|_| focus.visible);
    let states = [
        (Interaction::Hovered, &hovered[..]),
        (Interaction::Focused, &focused[..]),
        (Interaction::FocusVisible, visible.as_slice()),
    ];
    for (state, views) in states {
        for &id in views {
            if let Some(ix) = scene.there(id) {
                scene.set_state(ix, state, true);
            }
        }
    }
}

/// When something will happen without input: a long press, a hint, or scroll bars that go away.
pub(crate) fn next(scene: &Scene) -> Option<f64> {
    [scene.next_hold(), scene.next_hint(), scene.next_bars()]
        .into_iter()
        .flatten()
        .reduce(f64::min)
}

/// Called for a view that is new and has `autofocus`.
pub(crate) fn wants_focus(scene: &mut Scene, ix: u32) {
    let id = scene.nodes.id(ix);
    scene.input.focus.wanted.push(id);
}

/// The children of a lazy container that must stay because something in them is pressed, has the focus or is carried.
pub(crate) fn held_children(scene: &Scene, container: u32) -> impl Iterator<Item = u32> + '_ {
    let focused = scene.input.focus.first();
    let pressed = scene
        .input
        .presses
        .iter()
        .filter(|press| press.needs_view());
    pressed
        .filter_map(|press| press.hit())
        .chain(focused)
        .chain(carry::held(scene))
        .filter_map(move |id| scene.child_around(container, id))
}
