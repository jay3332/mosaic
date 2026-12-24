//! Editing text: `TextInput`, and later the selection in texts with `selectable`.
//!
//! So far a `TextInput` only shows its value, or its placeholder while it is empty. There is no caret, no selection,
//! no typing and no scrolling inside yet.

use mosaic_abi::{Overflow, PropId};
use mosaic_text::Span;

use crate::look::{color, yes};
use crate::node::{Content, Flags, Node};
use crate::paint::Walk;
use crate::place::Place;
use crate::sheet::Group;
use crate::text::{Block, Ink, paragraph_style, string};
use crate::{Host, Key, Point, Pointer, Scene, Str};

/// What a `TextInput` node has.
#[derive(Default)]
pub(crate) struct InputNode {
    /// The text as the program set it.
    pub value: Str,
    pub placeholder: Str,
    pub multiline: bool,
    /// Shows a dot for every character.
    pub secure: bool,
    /// `0xRRGGBBAA`, or transparent for the color of the text.
    pub placeholder_color: u32,
    /// What it shows: the value, or the placeholder.
    pub block: Block,
}

/// Called when the values of a `TextInput` may have changed.
pub(crate) fn update(scene: &mut Scene, ix: u32) {
    let mut new = InputNode::default();
    scene.each_value(ix, Group::Content, |prop, value| match prop {
        PropId::Value => new.value = string(value),
        PropId::Placeholder => new.placeholder = string(value),
        PropId::Multiline => new.multiline = yes(value),
        PropId::Secure => new.secure = yes(value),
        PropId::PlaceholderColor => new.placeholder_color = color(value),
        _ => {}
    });
    let node = &mut scene.nodes[ix];
    if let Content::Input(old) = &mut node.content {
        let same = old.value == new.value
            && old.placeholder == new.placeholder
            && (old.multiline, old.secure) == (new.multiline, new.secure);
        new.block = std::mem::take(&mut old.block);
        **old = new;
        if same {
            // At most a color changed.
            return scene.mark_paint(ix, Flags::REPAINT);
        }
    } else {
        node.content = Content::Input(Box::new(new));
    }
    scene.stale_text(ix);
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
    let mut style = paragraph_style(&node.inherited, overflow, lines, rtl);
    style.editable = true;
    let dots;
    let text: &str = if input.value.is_empty() {
        &input.placeholder
    } else if input.secure {
        dots = "•".repeat(input.value.chars().count());
        &dots
    } else {
        &input.value
    };
    let span = Span {
        text,
        style: style.text,
    };
    input.block.update(&[span], style);
}

// What `input` calls. Positions are relative to the top left corner of the node, in px, with everything that turns or
// moves it undone. They can be outside of its box.

/// Something is pressed on a `TextInput`, or on a `Text` with `selectable`: the caret goes there, or a word or line is
/// selected, by `pointer.clicks`, or the selection is extended with Shift. For a finger this comes when it is lifted
/// without having moved, or after a long press, which counts as two clicks.
///
/// True if moving the pointer now selects. Then the press belongs to the node once it has moved by 3px, and nothing is
/// scrolled, dragged or clicked with it.
pub(crate) fn press(_: &mut Scene, _: u32, _: Point, _: &Pointer) -> bool {
    false
}

/// The pointer has moved during a press for which [`press`] was true.
pub(crate) fn drag(_: &mut Scene, _: u32, _: Point) {}

/// That press is over, or was taken away.
pub(crate) fn release(_: &mut Scene, _: u32) {}

/// Something was pressed that isn't text, so nothing is selected in texts with `selectable` anymore.
pub(crate) fn deselect(_: &mut Scene) {}

/// A key that no handler has used. `ix` is the `TextInput` with the focus, or nothing if something else has it: then
/// only the selection of a `Text` can want the key, as for copying. True if it did something. Enter runs `submit`.
pub(crate) fn key(_: &mut Scene, _: Option<u32>, _: &Key, _: &mut dyn Host) -> bool {
    false
}

/// Text for the `TextInput` with the focus: typed, from the clipboard, or from an input method.
pub(crate) fn insert(_: &mut Scene, _: u32, _: &Str, _: &mut dyn Host) {}

/// Text for the `TextInput` with the focus that an input method still works on. See [`crate::Input::Compose`].
pub(crate) fn compose(_: &mut Scene, _: u32, _: &Str, _: Option<(u32, u32)>, _: &mut dyn Host) {}

/// Assistive technology wants a `TextInput` to have this text.
pub(crate) fn replace(_: &mut Scene, _: u32, _: &Str, _: &mut dyn Host) {}

/// A `TextInput` got or lost the focus, or the window with the focus in it got or lost the keyboard. `on` is whether
/// what is typed goes to it now. Shows or hides the caret, ends composing, and asks for the keyboard of phones.
pub(crate) fn focused(_: &mut Scene, _: u32, _: bool) {}

/// Paints what is inside a `TextInput`.
pub(crate) fn paint(walk: &mut Walk<'_>, node: &Node, input: &InputNode, place: Place) {
    let (at, inside) = walk.content_box(node, place);
    let own = node.inherited.color;
    let color = if !input.value.is_empty() {
        own
    } else if input.placeholder_color & 0xff != 0 {
        input.placeholder_color
    } else {
        // Half as strong as the text.
        (own & 0xffff_ff00) | ((own & 0xff) / 2)
    };
    walk.block(&input.block, node, at, Some(inside), |_| Ink {
        color,
        underline: false,
        strikethrough: false,
    });
}
