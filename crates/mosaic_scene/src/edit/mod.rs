//! Editing text in a `TextInput`, and selecting it in a `Text` with `selectable`.
//!
//! The text of a field belongs to the program. What the user does makes a new text, `change` tells the program, and what
//! the field shows afterwards is the program's `value`. `change.rs` has these rules.
//!
//! `input` calls the functions in this module that take a node: it finds out who a press or a key is for. Everything
//! else, such as blinking, selecting beyond the edges and the handles for fingers, happens in frames.

mod caret;
mod cells;
mod change;
mod commands;
mod field;
mod handles;
mod history;
mod keys;
mod moves;
mod paint;
mod pointer;
#[cfg(test)]
mod tests;
mod texts;
mod told;

use mosaic_abi::{NodeKind, Overflow, PropId, TextWrap};
use mosaic_paint::IRect;
use mosaic_text::Span;

use crate::look::{color, yes};
use crate::node::{Content, Flags};
use crate::sheet::Group;
use crate::text::{Shape, direction, paragraph_style, string};
use crate::{Host, Key, NodeId, Point, Pointer, Scene, Str, TextInputState};

pub(crate) use cells::{paint as paint_cells, selected_color};
pub(crate) use field::InputNode;
pub(crate) use handles::{Handles, paint as paint_handles};
pub(crate) use paint::{paint, paint_selected};

use caret::Blink;
use field::prepare;
use moves::Selection;
use pointer::Dragging;
use texts::Marked;

/// What is known about editing and selecting in this window.
#[derive(Default)]
pub(crate) struct EditState {
    /// The field that gets what is typed.
    active: Option<u32>,
    blink: Blink,
    /// The caret did something, so it is visible for a while.
    restart: bool,
    /// The caret has to be scrolled into view.
    reveal: bool,
    /// Something is being selected with a pointer.
    dragging: Option<Dragging>,
    /// What is selected in texts that aren't fields.
    marked: Option<Marked>,
    handles: Handles,
    /// What the window last heard of the field with the focus.
    told: Option<TextInputState>,
    /// Height of the window when the caret was last brought into view. A keyboard on the screen changes it.
    height: f32,
}

impl EditState {
    /// Takes the handles of what is selected away.
    pub fn take_handles(&mut self) -> Handles {
        std::mem::take(&mut self.handles)
    }

    /// Gives them back.
    pub fn put_handles(&mut self, handles: Handles) {
        self.handles = handles;
    }

    /// Whether something has to be done when a node leaves the tree.
    pub fn watches(&self, ix: u32) -> bool {
        self.active == Some(ix) || self.marked.as_ref().is_some_and(|m| m.is_in(ix))
    }
}

/// Called when the values of a `TextInput` may have changed.
pub(crate) fn update(scene: &mut Scene, ix: u32) {
    take_values(scene, ix);
    if let Some(input) = field::field(scene, ix) {
        scene.note_secret(ix, &input.value);
    }
}

fn take_values(scene: &mut Scene, ix: u32) {
    let mut new = InputNode::default();
    scene.each_value(ix, Group::Content, |prop, value| match prop {
        PropId::Value => new.value = string(value),
        PropId::Placeholder => new.placeholder = string(value),
        PropId::Multiline => new.multiline = yes(value),
        PropId::Secure => new.secure = yes(value),
        PropId::TextDirection => new.direction = direction(value),
        PropId::PlaceholderColor => new.placeholder_color = color(value),
        PropId::CaretColor => new.caret_color = color(value),
        PropId::SelectionColor => new.selection_color = color(value),
        _ => {}
    });
    let node = &mut scene.nodes[ix];
    let Content::Input(old) = &mut node.content else {
        node.content = Content::Input(Box::new(new));
        return scene.stale_text(ix);
    };
    let same = old.value == new.value
        && old.placeholder == new.placeholder
        && (old.multiline, old.secure) == (new.multiline, new.secure)
        && old.direction == new.direction;
    new.block = std::mem::take(&mut old.block);
    new.editor = old.editor.take();
    let value = std::mem::replace(&mut new.value, std::mem::take(&mut old.value));
    if new.value != value {
        new.set_value(value);
    }
    **old = new;
    if same {
        // At most a color changed.
        scene.mark_paint(ix, Flags::REPAINT);
    } else {
        scene.stale_text(ix);
        scene.edit.reveal |= scene.edit.active == Some(ix);
    }
}

/// Called when the text, the font or the direction changed, before layout.
pub(crate) fn update_paragraph(scene: &mut Scene, ix: u32) {
    let rtl = scene.rtl;
    let node = &mut scene.nodes[ix];
    let Content::Input(input) = &mut node.content else {
        return;
    };
    let (overflow, lines) = if input.multiline {
        (Overflow::Wrap, 0)
    } else {
        (Overflow::Clip, 1)
    };
    let own = Shape {
        overflow,
        max_lines: lines,
        wrap: TextWrap::Auto,
        direction: input.direction,
    };
    let mut style = paragraph_style(&node.inherited, own, rtl);
    style.editable = true;
    let mut block = std::mem::take(&mut input.block);
    let shown = input.shown();
    let span = |text| Span {
        text,
        style: style.text,
    };
    // What an input method is working on is a span of its own, so that it can be underlined.
    let composed = input.composed();
    let byte = |index: usize| {
        let mut chars = shown.char_indices();
        chars.nth(index).map_or(shown.len(), |(at, _)| at)
    };
    match composed.map(|range| (byte(range.start), byte(range.end))) {
        Some((from, to)) => {
            let parts = [&shown[..from], &shown[from..to], &shown[to..]].map(span);
            block.update(&parts, style);
        }
        None => block.update(&[span(&shown)], style),
    }
    drop(shown);
    input.block = block;
}

// What `input` calls. Positions are relative to the top left corner of the node, in px, with everything that turns or
// moves it undone. They can be outside of its box.

/// Something is pressed on a `TextInput`, or on a `Text` with `selectable`: the caret goes there, or a word or line is
/// selected, by `pointer.clicks`, or the selection is extended with Shift. For a finger this comes when it is lifted
/// without having moved, or after a long press, which counts as two clicks.
///
/// True if moving the pointer now selects. Then the press belongs to the node once it has moved by 3px, and nothing is
/// scrolled, dragged or clicked with it.
pub(crate) fn press(scene: &mut Scene, ix: u32, at: Point, pointer: &Pointer) -> bool {
    pointer::press(scene, ix, at, pointer)
}

/// The pointer has moved during a press for which [`press`] was true.
pub(crate) fn drag(scene: &mut Scene, ix: u32, at: Point) {
    let to = scene
        .geometry()
        .window_of(ix, crate::geometry::When::Now)
        .apply(mosaic_paint::Point::new(at.x, at.y));
    pointer::drag(scene, Point::new(to.x, to.y));
}

/// That press is over, or was taken away.
pub(crate) fn release(scene: &mut Scene, _: u32) {
    scene.edit.dragging = None;
}

/// Something was pressed that isn't text, so nothing is selected in texts with `selectable` anymore.
pub(crate) fn deselect(scene: &mut Scene) {
    texts::clear(scene);
}

/// A finger or pen went down at a point of the window: if one of the handles of selected text is there, moving it
/// selects. Then this is the node for [`drag`] and [`release`], and the press is for nobody else. Ask this before
/// looking for the view at the point.
pub(crate) fn grab(scene: &mut Scene, at: Point) -> Option<u32> {
    handles::grab(scene, at)
}

/// Whether text can be selected with a pointer in a node: a field, or a `Text` with `selectable`.
pub(crate) fn is_text(scene: &Scene, ix: u32) -> bool {
    match scene.nodes[ix].kind {
        NodeKind::TextInput => true,
        NodeKind::Text => yes(&scene.value(ix, PropId::Selectable)),
        _ => false,
    }
}

/// Whether the text inside a `TextInput` can be scrolled in a direction.
pub(crate) fn can_scroll(scene: &Scene, ix: u32, by: Point) -> bool {
    field::scrolled_by(scene, ix, by).is_some()
}

/// Scrolls the text inside a `TextInput`, for a wheel or a finger. True if it moved.
pub(crate) fn scroll_by(scene: &mut Scene, ix: u32, by: Point) -> bool {
    field::scroll_by(scene, ix, by)
}

/// Where a `TextInput` is scrolled to, and the least and the most that is possible. Nothing for other nodes.
pub(crate) fn places(scene: &Scene, ix: u32) -> Option<(Point, Point, Point)> {
    field::places(scene, ix)
}

/// A key that no handler has used. `ix` is the `TextInput` with the focus, or nothing if something else has it: then
/// only the selection of a `Text` can want the key, as for copying. True if it did something. Enter runs `submit`.
///
/// In a focus group, Up and Down in a field with one line have to be tried for the group first.
pub(crate) fn key(scene: &mut Scene, ix: Option<u32>, key: &Key, host: &mut dyn Host) -> bool {
    match ix {
        Some(ix) => commands::key(scene, ix, key, host),
        None => texts::key(scene, key),
    }
}

/// Text for the `TextInput` with the focus: typed, from the clipboard, or from an input method.
pub(crate) fn insert(scene: &mut Scene, ix: u32, text: &Str, host: &mut dyn Host) {
    scene.edit.dragging = None;
    change::insert(scene, ix, text, host);
}

/// Text for the `TextInput` with the focus that an input method still works on. See [`crate::Input::Compose`].
pub(crate) fn compose(
    scene: &mut Scene,
    ix: u32,
    text: &Str,
    over: Option<(u32, u32)>,
    selection: Option<(u32, u32)>,
    host: &mut dyn Host,
) {
    scene.edit.dragging = None;
    change::compose(scene, ix, text, over, selection, host);
}

/// An input method puts text in the place of a part of the `TextInput` with the focus. See [`crate::Input::Replace`].
pub(crate) fn insert_over(
    scene: &mut Scene,
    ix: u32,
    over: (u32, u32),
    text: &Str,
    host: &mut dyn Host,
) {
    scene.edit.dragging = None;
    change::insert_over(scene, ix, over, text, host);
}

/// An input method selects something in the `TextInput` with the focus. See [`crate::Input::Select`].
pub(crate) fn select(scene: &mut Scene, ix: u32, from: u32, to: u32) {
    prepare(scene, ix);
    change::settle(scene, ix);
    field::select_between(scene, ix, from as usize, to as usize);
}

/// Selects everything in a `TextInput`, as when Tab goes to it.
pub(crate) fn select_all(scene: &mut Scene, ix: u32) {
    select(scene, ix, 0, u32::MAX);
}

/// Assistive technology wants a `TextInput` to have this text.
pub(crate) fn replace(scene: &mut Scene, ix: u32, text: &Str, host: &mut dyn Host) {
    change::replace(scene, ix, text, host);
}

/// A `TextInput` got or lost the focus, or the window with the focus in it got or lost the keyboard. `on` is whether
/// what is typed goes to it now. Shows or hides the caret, ends composing, and asks for the keyboard of phones.
pub(crate) fn focused(scene: &mut Scene, ix: u32, on: bool) {
    caret::focused(scene, ix, on);
}

// What frames call.

/// The start of a frame.
pub(crate) fn advance(scene: &mut Scene, now: f64) {
    caret::advance(scene, now);
    pointer::advance(scene, now);
}

/// Everything is laid out. May scroll, which leads to more layout.
pub(crate) fn after_layout(scene: &mut Scene) {
    texts::after_layout(scene);
    if let Some(ix) = scene.edit.active {
        let height = scene.window.size.height;
        let resized = std::mem::replace(&mut scene.edit.height, height) != height;
        if std::mem::take(&mut scene.edit.reveal) || resized {
            field::reveal(scene, ix);
        }
    }
}

/// The last step before it is decided what to paint: the caret, handles, and what the window has to know.
pub(crate) fn finish(scene: &mut Scene) {
    caret::finish(scene);
    handles::finish(scene);
}

/// When something changes without anything happening.
pub(crate) fn next(scene: &Scene) -> Option<f64> {
    let blink = caret::next(scene);
    pointer::next(scene)
        .into_iter()
        .chain(blink)
        .reduce(f64::min)
}

/// Adds what [`paint_handles`] paints, in device pixels: it doesn't move when a scroll does.
pub(crate) fn over_scrolls(scene: &Scene, out: &mut Vec<IRect>) {
    scene.edit.handles.areas(out);
}

/// Called for a node that leaves the tree.
pub(crate) fn detached(scene: &mut Scene, ix: u32) {
    if scene.edit.active == Some(ix) {
        caret::focused(scene, ix, false);
    }
    if scene.edit.dragging.as_ref().is_some_and(|d| d.node == ix) {
        scene.edit.dragging = None;
    }
    texts::detached(scene, ix);
}

impl Scene {
    /// What is selected in a `TextInput` or a `Text`, in characters: where the selection starts, and where the caret is.
    /// Both are the same if only the caret is there.
    pub fn selection(&self, node: NodeId) -> Option<(usize, usize)> {
        let ix = self.nodes.find(node)?;
        match &self.nodes[ix].content {
            Content::Input(input) => {
                let Selection { anchor, caret, .. } = input.selection();
                Some((anchor, caret.index))
            }
            Content::Text(text) => {
                let (from, to) = text.selected;
                Some((from as usize, to as usize))
            }
            _ => None,
        }
    }

    /// Selects a part of a `TextInput` or of a `Text` with `selectable`, in characters. The caret is at `to`.
    pub fn select(&mut self, node: NodeId, from: usize, to: usize) {
        let Some(ix) = self.nodes.find(node).filter(|&ix| is_text(self, ix)) else {
            return;
        };
        prepare(self, ix);
        if self.nodes[ix].kind == NodeKind::TextInput {
            change::settle(self, ix);
            field::select_between(self, ix, from, to);
        } else if self.nodes[ix].has(Flags::ATTACHED) {
            texts::set(self, ix, Selection::new(from, to));
        }
    }
}
