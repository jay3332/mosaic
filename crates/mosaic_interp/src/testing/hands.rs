//! What a person does with a window, as input for its scene.

use mosaic_abi::{NodeKind, PropId};
use mosaic_scene::{
    Button, DropItem, Host, Input, Key, Modifiers, NamedKey, NodeId, Point, PointerAction,
    PointerKind, Scene, Size, Str, Value,
};

use super::tree::{has_place, place, visible_part};
use super::{can_focus, describe, is_there};
use crate::intrinsics::clusters;
use crate::{Code, Trap};

/// A window that a test uses.
pub(crate) trait Window {
    /// What is on it.
    fn scene(&mut self) -> Result<&mut Scene, Trap>;

    /// Does something to it at the time that is given with it, and then lets the program run until it is idle.
    fn act(&mut self, act: &mut Act<'_>) -> Result<(), Trap>;

    /// Lets time pass, in ms.
    fn pass(&mut self, by: f64) -> Result<(), Trap>;
}

/// See [`Window::act`].
pub(crate) type Act<'a> = dyn FnMut(&mut Scene, &mut dyn Host, f64) + 'a;

/// How often a drag moves that takes no time.
const DRAG_STEPS: u16 = 10;

/// The time between two moves of one that takes some, in ms.
const DRAG_EVERY: f64 = 16.0;

/// How often the mouse goes after a view that moves away when the mouse comes.
const FOLLOWS: u8 = 3;

/// How many points of each side are tried to find a part of a text.
const GRID: u8 = 16;

/// Moves the scrolls around a view as little as needed to show it.
pub(crate) fn reveal(window: &mut dyn Window, node: NodeId) -> Result<(), Trap> {
    let scene = window.scene()?;
    let mut moved = Vec::new();
    let mut at = node;
    while let Some(scroll) = scene
        .parent(at)
        .filter(|_| scene.kind(at) != Some(NodeKind::Layer))
    {
        at = scroll;
        let Some((offset, viewport, _)) = scene.scroll_state(scroll) else {
            continue;
        };
        let (Some((view, size)), Some((corner, _))) =
            (scene.rect_of_letters(node), scene.rect(scroll))
        else {
            break;
        };
        let thickness = |prop| {
            if let Value::F32(width) = scene.prop(scroll, prop) {
                width.max(0.0)
            } else {
                0.0
            }
        };
        let left = thickness(if scene.is_rtl_in(scroll) {
            PropId::BorderEnd
        } else {
            PropId::BorderStart
        });
        let from = Point::new(corner.x + left, corner.y + thickness(PropId::BorderTop));
        let to = Point::new(
            offset.x + distance(view.x - from.x, size.width, viewport.width),
            offset.y + distance(view.y - from.y, size.height, viewport.height),
        );
        if to != offset {
            // What is around it has to show where the view is then.
            scene.scroll_to(scroll, to);
            moved.push((scroll, to));
        }
    }
    if moved.is_empty() {
        return Ok(());
    }
    window.act(&mut |_, _, _| {})
}

/// How far to scroll along one axis, for something that starts at `at` in a part of the size `room`.
fn distance(at: f32, size: f32, room: f32) -> f32 {
    let (start, end) = (at, at + size - room);
    if start < 0.0 && end < 0.0 {
        start.max(end)
    } else if start > 0.0 && end > 0.0 {
        start.min(end)
    } else {
        0.0
    }
}

/// Where the mouse goes to be on a view: the middle of the part that can be seen, or a place that counts from the start and the
/// top of its box.
pub(crate) fn reach(
    window: &mut dyn Window,
    node: NodeId,
    spot: Option<Point>,
) -> Result<Point, Trap> {
    reveal(window, node)?;
    let scene = window.scene()?;
    if !has_place(scene, node) {
        return Err(gone(scene, node, "isn't shown"));
    }
    let Some((at, size)) = visible_part(scene, node) else {
        let is_empty = |(_, size): (Point, Size)| size.width <= 0.0 || size.height <= 0.0;
        let why = if scene.rect(node).is_some_and(is_empty) {
            "has no size, so nothing of it can be reached"
        } else {
            "is outside of what can be seen"
        };
        return Err(gone(scene, node, why));
    };
    if let Some(spot) = spot {
        return reach_spot(scene, node, spot);
    }
    if scene
        .kind(node)
        .is_some_and(|kind| kind.is_thing() && !kind.is_laid_out_alone())
    {
        // The middle of its picture can be a hole in it, or behind something else.
        let why = "can't be reached: something is in front of it, or it is outside of the picture";
        return (scene.point_on_thing(node)).ok_or_else(|| gone(scene, node, why));
    }
    let point = |x: f32, y: f32| Point::new(at.x + size.width * x, at.y + size.height * y);
    let middle = point(0.5, 0.5);
    let hit = scene.view_at(middle);
    if is_in(scene, hit, node) {
        return Ok(middle);
    }
    if scene.kind(node) == Some(NodeKind::Span) {
        // On several lines, other parts of the text can be in the middle.
        let grid = (0..GRID).flat_map(|y| (0..GRID).map(move |x| (x, y)));
        let part = |i: u8| (f32::from(i) + 0.5) / f32::from(GRID);
        let mut points = grid.map(|(x, y)| point(part(x), part(y)));
        if let Some(found) = points.find(|at| scene.view_at(*at) == Some(node)) {
            return Ok(found);
        }
    }
    let what = hit.map_or_else(|| "nothing".to_owned(), |hit| name(scene, hit));
    Err(gone(
        scene,
        node,
        &format!("can't be reached: at its middle is {what}"),
    ))
}

/// Where a place in a view is, of which a part can be seen.
fn reach_spot(scene: &Scene, node: NodeId, spot: Point) -> Result<Point, Trap> {
    let name_of_spot = format!("{}px, {}px", spot.x, spot.y);
    let at = place_of(scene, node, spot).filter(|at| !has_moved_away(scene, node, *at));
    let Some(at) = at else {
        return Err(gone(
            scene,
            node,
            &format!("can't be seen at {name_of_spot}"),
        ));
    };
    let hit = scene.view_at(at);
    if is_in(scene, hit, node) {
        return Ok(at);
    }
    let what = hit.map_or_else(|| "nothing".to_owned(), |hit| name(scene, hit));
    Err(gone(
        scene,
        node,
        &format!("can't be reached: at {name_of_spot} is {what}"),
    ))
}

/// The point of the window for a place that counts from the start and the top of a view.
fn place_of(scene: &Scene, node: NodeId, spot: Point) -> Option<Point> {
    let (corner, size) = place(scene, node)?;
    let x = if scene.is_rtl_in(node) {
        size.width - spot.x
    } else {
        spot.x
    };
    Some(Point::new(corner.x + x, corner.y + spot.y))
}

/// Whether what was hit is a view or something in it. What is in a layer isn't in the view that the layer belongs to.
fn is_in(scene: &Scene, hit: Option<NodeId>, node: NodeId) -> bool {
    let mut at = hit;
    while let Some(view) = at {
        if view == node {
            return true;
        }
        at = scene
            .parent(view)
            .filter(|_| scene.kind(view) != Some(NodeKind::Layer));
    }
    false
}

/// Whether a view that can still be seen is somewhere else than at a point.
fn has_moved_away(scene: &Scene, node: NodeId, point: Point) -> bool {
    has_place(scene, node)
        && visible_part(scene, node).is_some_and(|(at, size)| {
            let is_across = point.x >= at.x && point.x < at.x + size.width;
            let is_down = point.y >= at.y && point.y < at.y + size.height;
            !(is_across && is_down)
        })
}

fn gone(scene: &Scene, node: NodeId, why: &str) -> Trap {
    let what = if is_there(scene, node) {
        name(scene, node)
    } else {
        "a view".to_owned()
    };
    Trap::new(Code::TestGone, format!("{what} {why}"))
}

/// What to call a view in a message.
pub(crate) fn name(scene: &Scene, node: NodeId) -> String {
    let item = describe(scene, node);
    let role = item.role.name();
    let label = if item.label.is_empty() {
        String::new()
    } else {
        format!(" {:?}", item.label)
    };
    format!("the {role}{label}")
}

/// The key for a text, and what it types by itself.
fn key_that_types(text: &str) -> (NamedKey, &str) {
    match text {
        "\n" | "\r\n" | "\r" => (NamedKey::Enter, ""),
        "\t" => (NamedKey::Tab, ""),
        " " => (NamedKey::Space, " "),
        _ => (NamedKey::Character, text),
    }
}

/// A mouse and a keyboard.
pub(crate) struct Hands<'w> {
    window: &'w mut dyn Window,
}

impl<'w> Hands<'w> {
    pub fn new(window: &'w mut dyn Window) -> Self {
        Self { window }
    }

    fn mouse(&mut self, action: PointerAction, position: Point) -> Result<(), Trap> {
        self.mouse_button(action, position, Button::Primary)
    }

    fn mouse_button(
        &mut self,
        action: PointerAction,
        position: Point,
        button: Button,
    ) -> Result<(), Trap> {
        let is_down = action == PointerAction::Down;
        self.window.act(&mut |scene, host, time| {
            let input = Input::Pointer {
                time,
                action,
                position,
                kind: PointerKind::Mouse,
                id: 0,
                button,
                pressure: if is_down { 1.0 } else { 0.0 },
                modifiers: Modifiers::default(),
            };
            scene.input(input, host);
        })
    }

    /// Puts the mouse on a view.
    pub fn hover(&mut self, node: NodeId) -> Result<Point, Trap> {
        self.go_to(node, None)
    }

    /// Puts the mouse on a view, or on a place in it.
    ///
    /// Something that the mouse was on before can be smaller without it, and then the view moves. The mouse goes after it, as that
    /// of a person does.
    fn go_to(&mut self, node: NodeId, spot: Option<Point>) -> Result<Point, Trap> {
        let mut at = reach(self.window, node, spot)?;
        self.mouse(PointerAction::Move, at)?;
        for _ in 0..FOLLOWS {
            let scene = self.window.scene()?;
            let has_moved = match spot {
                Some(spot) => {
                    has_place(scene, node)
                        && visible_part(scene, node).is_some()
                        && place_of(scene, node, spot) != Some(at)
                }
                None => has_moved_away(scene, node, at),
            };
            if !has_moved {
                break;
            }
            at = reach(self.window, node, spot)?;
            self.mouse(PointerAction::Move, at)?;
        }
        Ok(at)
    }

    /// Clicks a view this many times.
    pub fn click(&mut self, node: NodeId, times: u8) -> Result<(), Trap> {
        self.press_button(node, None, Button::Primary, times)
    }

    /// Clicks a view in the middle, or at a place that counts from its start and its top.
    pub fn click_at(&mut self, node: NodeId, spot: Option<Point>) -> Result<(), Trap> {
        self.press_button(node, spot, Button::Primary, 1)
    }

    /// Presses the secondary button at the same places.
    pub fn context_menu(&mut self, node: NodeId, spot: Option<Point>) -> Result<(), Trap> {
        self.press_button(node, spot, Button::Secondary, 1)
    }

    fn press_button(
        &mut self,
        node: NodeId,
        spot: Option<Point>,
        button: Button,
        times: u8,
    ) -> Result<(), Trap> {
        let at = self.go_to(node, spot)?;
        for _ in 0..times {
            self.mouse_button(PointerAction::Down, at, button)?;
            self.mouse_button(PointerAction::Up, at, button)?;
        }
        Ok(())
    }

    /// A movement of the mouse over a view. Programs say it as they hear it: `x` goes toward the end.
    fn movement(&mut self, node: NodeId, by: Point) -> Result<Point, Trap> {
        let is_mirrored = self.window.scene()?.is_rtl_in(node);
        Ok(Point::new(if is_mirrored { -by.x } else { by.x }, by.y))
    }

    /// Drags a view by a distance, or to another view and then on by the distance. This takes `over` ms in even steps, the last of
    /// them when the time is over.
    pub fn drag(
        &mut self,
        node: NodeId,
        by: Point,
        to: Option<NodeId>,
        over: f64,
    ) -> Result<(), Trap> {
        if let Some(to) = to {
            reveal(self.window, to)?;
        }
        let from = self.hover(node)?;
        let mut by = self.movement(node, by)?;
        if let Some(to) = to {
            let scene = self.window.scene()?;
            let Some((at, size)) = visible_part(scene, to) else {
                return Err(gone(
                    scene,
                    to,
                    "can't be seen, so nothing can be dragged there",
                ));
            };
            by.x += at.x + size.width * 0.5 - from.x;
            by.y += at.y + size.height * 0.5 - from.y;
        }
        self.mouse(PointerAction::Down, from)?;
        let takes_time = over > 0.0;
        let steps = match takes_time {
            true => (over / DRAG_EVERY).ceil().min(f64::from(u16::MAX)) as u16,
            false => DRAG_STEPS,
        };
        let mut at = from;
        for step in 1..=steps {
            if takes_time {
                self.window.pass(over / f64::from(steps))?;
            }
            let part = f32::from(step) / f32::from(steps);
            at = Point::new(from.x + by.x * part, from.y + by.y * part);
            self.mouse(PointerAction::Move, at)?;
        }
        self.mouse(PointerAction::Up, at)
    }

    /// Drops something from another program onto a view.
    pub fn drop(&mut self, node: NodeId, items: &[DropItem]) -> Result<(), Trap> {
        let position = self.hover(node)?;
        self.window.act(&mut |scene, host, _| {
            scene.input(Input::DragOver(Some(position)), host);
        })?;
        self.window.act(&mut |scene, host, _| {
            let items = items.to_vec();
            scene.input(Input::Drop { position, items }, host);
        })
    }

    /// Pastes this for whatever has the focus.
    pub fn paste(&mut self, items: &[DropItem]) -> Result<(), Trap> {
        self.window.act(&mut |scene, host, _| {
            scene.input(Input::PasteItems(items.to_vec()), host);
        })
    }

    /// Turns the wheel over a view, while these keys are held.
    pub fn scroll(&mut self, node: NodeId, delta: Point, modifiers: Modifiers) -> Result<(), Trap> {
        let position = self.hover(node)?;
        let delta = self.movement(node, delta)?;
        self.window.act(&mut |scene, host, time| {
            let input = Input::Wheel {
                time,
                position,
                delta,
                precise: true,
                modifiers,
            };
            scene.input(input, host);
        })
    }

    /// Puts a finger on a view, moves it down by a distance and lets go.
    pub fn pull(&mut self, node: NodeId, by: f32) -> Result<(), Trap> {
        let from = reach(self.window, node, None)?;
        self.finger(PointerAction::Down, 1, from)?;
        let mut at = from;
        for step in 1..=DRAG_STEPS {
            at.y = from.y + by * f32::from(step) / f32::from(DRAG_STEPS);
            self.finger(PointerAction::Move, 1, at)?;
        }
        self.finger(PointerAction::Up, 1, at)
    }

    /// Puts two fingers on a view, moves them until they are so many times as far apart, and lifts them.
    pub fn pinch(&mut self, node: NodeId, times: f32) -> Result<(), Trap> {
        let middle = reach(self.window, node, None)?;
        let part = visible_part(self.window.scene()?, node);
        // Both have to be on the view when they come down.
        let share = if times < 1.0 { 0.4 } else { 0.1 };
        let from = part.map_or(0.0, |(_, size)| size.width) * share;
        let mut both = |action, far: f32| {
            self.finger(action, 1, Point::new(middle.x - far, middle.y))?;
            self.finger(action, 2, Point::new(middle.x + far, middle.y))
        };
        both(PointerAction::Down, from)?;
        let more = times.max(0.01) - 1.0;
        for step in 1..=DRAG_STEPS {
            let part = f32::from(step) / f32::from(DRAG_STEPS);
            both(PointerAction::Move, from * (1.0 + more * part))?;
        }
        both(PointerAction::Up, from * (1.0 + more))
    }

    fn finger(&mut self, action: PointerAction, id: i32, position: Point) -> Result<(), Trap> {
        self.window.act(&mut |scene, host, time| {
            let input = Input::Pointer {
                time,
                action,
                position,
                kind: PointerKind::Touch,
                // The mouse is 0.
                id,
                button: Button::Primary,
                pressure: if action == PointerAction::Up {
                    0.0
                } else {
                    1.0
                },
                modifiers: Modifiers::default(),
            };
            scene.input(input, host);
        })
    }

    /// Gives a view the focus, as code would.
    pub fn focus(&mut self, node: NodeId) -> Result<(), Trap> {
        let scene = self.window.scene()?;
        if !can_focus(scene, node) {
            return Err(gone(scene, node, "can't have the focus"));
        }
        self.window
            .act(&mut |scene, _, _| scene.focus(Some(node), false))
    }

    /// Presses a key and lets it go. What it types goes into the text field that has the focus, unless the program or the scene uses the key.
    pub fn press(&mut self, named: NamedKey, text: &str, modifiers: Modifiers) -> Result<(), Trap> {
        self.hold(named, text, modifiers)?;
        // Nearly no view wants to know.
        if self.window.scene()?.holds_keys() {
            self.release(named, text)?;
        }
        Ok(())
    }

    /// Presses a key that stays down.
    pub fn hold(&mut self, named: NamedKey, text: &str, modifiers: Modifiers) -> Result<(), Trap> {
        // The platform of tests isn't one of Apple's.
        let command = modifiers.control;
        let types = !(text.is_empty() || command || modifiers.meta || modifiers.alt);
        self.window.act(&mut |scene, host, time| {
            let key = Key {
                named,
                text: Str::new(text),
                // As if the keyboard had Latin letters: a test has none.
                base: Str::new(&text.to_lowercase()),
                modifiers,
                repeated: false,
                command,
            };
            let is_used = scene.input(Input::Key { time, key }, host);
            if types && !is_used {
                scene.input(Input::Text(Str::new(text)), host);
            }
        })
    }

    /// Lets a key go.
    pub fn release(&mut self, named: NamedKey, text: &str) -> Result<(), Trap> {
        self.window.act(&mut |scene, host, time| {
            let key = Key {
                named,
                text: Str::new(text),
                base: Str::new(&text.to_lowercase()),
                ..Key::default()
            };
            scene.input(Input::KeyUp { time, key }, host);
        })
    }

    /// Presses the key that types a text together with the shortcut key.
    pub fn shortcut(&mut self, text: &str, shift: bool) -> Result<(), Trap> {
        let modifiers = Modifiers {
            control: true,
            shift,
            ..Modifiers::default()
        };
        self.press_text(text, modifiers)
    }

    /// Presses the key that types a text. With Shift, a letter is a capital one.
    pub fn press_text(&mut self, text: &str, modifiers: Modifiers) -> Result<(), Trap> {
        let capital = modifiers.shift.then(|| text.to_uppercase());
        let (named, types) = key_that_types(capital.as_deref().unwrap_or(text));
        self.press(named, types, modifiers)
    }

    /// Types a text into whatever has the focus.
    pub fn type_text(&mut self, text: &str) -> Result<(), Trap> {
        for cluster in clusters(text) {
            let (named, types) = key_that_types(cluster);
            self.press(named, types, Modifiers::default())?;
        }
        Ok(())
    }

    /// Selects in the field with the focus, counted as in `TextRange`. The caret is at `to`.
    pub fn select(&mut self, from: u32, to: u32) -> Result<(), Trap> {
        self.window.act(&mut |scene, host, _| {
            let [from, to] = [from, to].map(|at| scene.place_in_field(at));
            scene.input(Input::Select(from, to), host);
        })
    }

    /// Shows a text that an input method still works on.
    pub fn compose(&mut self, text: &str) -> Result<(), Trap> {
        self.window.act(&mut |scene, host, _| {
            let input = Input::Compose {
                text: Str::new(text),
                over: None,
                selection: None,
            };
            scene.input(input, host);
        })
    }

    /// What is composed becomes this, or what it stood for if this is empty.
    pub fn finish(&mut self, text: &str) -> Result<(), Trap> {
        if text.is_empty() {
            return self.compose(text);
        }
        self.window.act(&mut |scene, host, _| {
            scene.input(Input::Text(Str::new(text)), host);
        })
    }

    /// Replaces what is in a text field.
    pub fn fill(&mut self, field: NodeId, text: &str) -> Result<(), Trap> {
        self.focus(field)?;
        self.shortcut("a", false)?;
        if text.is_empty() {
            return self.press(NamedKey::Backspace, "", Modifiers::default());
        }
        self.type_text(text)
    }
}

/// The text field that a view is, or the only one in it.
pub(crate) fn text_field(scene: &Scene, node: NodeId) -> Result<NodeId, Trap> {
    let mut found = Vec::new();
    let mut work = vec![node];
    while let Some(at) = work.pop() {
        if scene.kind(at) == Some(NodeKind::TextInput) {
            found.push(at);
        }
        work.extend(scene.children(at));
    }
    match found[..] {
        [field] => Ok(field),
        _ => Err(Trap::new(
            Code::TestNotFound,
            format!(
                "this needs one text field, but {} has {}",
                name(scene, node),
                found.len()
            ),
        )),
    }
}
