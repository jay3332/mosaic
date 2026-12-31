//! The field that is typed into: its caret, and what the window has to know about it.

use mosaic_abi::{InputKind, PropId};
use mosaic_paint::{Point as PxPoint, Rect as PxRect};

use crate::geometry::When;
use crate::look::case;
use crate::node::Flags;
use crate::place::round;
use crate::{Ask, Point, Scene, Size, Str, TextInputState};

use super::change;
use super::field::{CARET, InputNode, content_box, editor, field, field_mut, prepare, rights};

/// How long the caret is visible, and then how long it isn't, in ms. Long enough that a program that does nothing else
/// wakes up less than twice in a second.
pub(super) const BLINK: f64 = 530.0;

/// It stops blinking when nothing was typed for this long, and stays visible.
pub(super) const TIRED: f64 = 30_000.0;

/// How the caret blinks.
#[derive(Default)]
pub(super) struct Blink {
    /// When it last did something.
    since: f64,
    /// It is in the dark half.
    off: bool,
    /// When that changes.
    next: Option<f64>,
}

/// What is typed goes to a field from now on, or no longer.
pub(super) fn focused(scene: &mut Scene, ix: u32, on: bool) {
    if on {
        if scene.edit.active == Some(ix) {
            return;
        }
        if let Some(old) = scene.edit.active {
            focused(scene, old, false);
        }
        prepare(scene, ix);
        let Some(editor) = editor(scene, ix) else {
            return;
        };
        editor.active = true;
        scene.edit.active = Some(ix);
        scene.edit.restart = true;
        scene.edit.reveal = true;
    } else {
        if scene.edit.active != Some(ix) {
            // In a window without the keyboard, what is selected can be seen as long as the field has the focus.
            return scene.mark_paint(ix, Flags::REPAINT);
        }
        change::settle(scene, ix);
        scene.edit.active = None;
        scene.edit.reveal = false;
        let Some(input) = field_mut(scene, ix) else {
            return;
        };
        let one_line = !input.multiline;
        if let Some(editor) = &mut input.editor {
            editor.active = false;
            editor.caret_on = false;
            if one_line {
                // Its start says more about it than its end.
                editor.offset = Point::default();
            }
        }
    }
    scene.mark_paint(ix, Flags::REPAINT);
}

/// Whether the caret is there, apart from blinking.
fn has_caret(scene: &Scene, ix: u32) -> bool {
    field(scene, ix).is_some_and(|input| input.selection().is_empty() || input.composed().is_some())
        && rights(scene, ix).is_some()
}

/// A terminal lets its own cursor blink.
fn blinks(scene: &Scene) -> bool {
    !scene.reduced_motion && !scene.in_cells()
}

/// Lets the caret blink.
pub(super) fn advance(scene: &mut Scene, now: f64) {
    let state = &mut scene.edit;
    if std::mem::take(&mut state.restart) {
        state.blink = Blink {
            since: now,
            off: false,
            next: Some(now + BLINK),
        };
    }
    let blink = &mut state.blink;
    if blink.next.is_none_or(|next| now < next) {
        return;
    }
    let idle = now - blink.since;
    let half = (idle / BLINK).floor();
    let tired = idle >= TIRED;
    blink.off = half % 2.0 == 1.0 && !tired;
    blink.next = (!tired).then_some(blink.since + (half + 1.0) * BLINK);
}

/// When it changes next.
pub(super) fn next(scene: &Scene) -> Option<f64> {
    let ix = scene.edit.active?;
    if scene.edit.restart {
        return Some(scene.now);
    }
    if !blinks(scene) || !has_caret(scene, ix) {
        return None;
    }
    scene.edit.blink.next
}

/// Where the caret of a field is painted, in px of its paragraph, which starts at the corner of the content box unless
/// it is scrolled.
pub(super) fn caret_rect(input: &InputNode, size: f32, width: f32, height: f32) -> PxRect {
    let offset = input.offset(width, height);
    let caret = input.caret();
    // In high lines it would be much higher than letters.
    let own = caret.height.min(size * 1.25);
    let top = caret.y + (caret.height - own) / 2.0 - offset.y;
    let left = (caret.x - offset.x).min(width - CARET).max(0.0);
    PxRect::new(left, top, CARET, own)
}

/// Shows or hides the caret, and tells the window where it is.
pub(super) fn finish(scene: &mut Scene) {
    let state = scene.edit.active.map(|ix| {
        let has_caret = has_caret(scene, ix);
        let on = has_caret && (!blinks(scene) || !scene.edit.blink.off);
        let shown = field(scene, ix).is_some_and(|i| i.editor.as_ref().is_some_and(|e| e.caret_on));
        if on != shown {
            if let Some(editor) = editor(scene, ix) {
                editor.caret_on = on;
            }
            repaint_caret(scene, ix);
        }
        state(scene, ix)
    });
    let state = state.flatten();
    if state != scene.edit.told {
        scene.edit.told.clone_from(&state);
        scene.asks.push(Ask::TextInput(state));
    }
}

/// Paints only the caret again.
fn repaint_caret(scene: &mut Scene, ix: u32) {
    let node = &scene.nodes[ix];
    if node.any(Flags::REPAINT.and(Flags::FRESH)) {
        // All of it is painted anyway.
        return;
    }
    scene.damage_picture_of(ix);
    let node = &scene.nodes[ix];
    let geometry = scene.geometry();
    let window = scene.window.pixels();
    let Some(found) = geometry.locate(ix, When::Now, window) else {
        return;
    };
    if found.turn.is_some() || found.spread.is_some() || node.look.blur > 0.0 {
        return scene.mark_paint(ix, Flags::REPAINT);
    }
    let Some(input) = field(scene, ix) else {
        return;
    };
    let inner = content_box(scene, ix);
    let rect = caret_rect(input, node.inherited.text.size, inner.width, inner.height);
    let s = scene.window.scale;
    let place = found.place.step(inner.x * s, inner.y * s);
    // However it is rounded, it is inside of this.
    let area = place
        .edges(rect.left * s, rect.top * s, rect.right * s, rect.bottom * s)
        .grow(2);
    let area = found.in_window(area);
    scene.damage.add(area);
}

/// What the window has to know about a field to help with typing.
fn state(scene: &Scene, ix: u32) -> Option<TextInputState> {
    rights(scene, ix)?;
    let input = field(scene, ix)?;
    let inner = content_box(scene, ix);
    let geometry = scene.geometry();
    if !geometry.is_there(ix, When::Now) {
        return None;
    }
    let node = &scene.nodes[ix];
    let rect = caret_rect(input, node.inherited.text.size, inner.width, inner.height);
    let rect = rect.translate(PxPoint::new(inner.x, inner.y));
    let on_screen = geometry.window_of(ix, When::Now).bounds(&rect);
    // Tiny differences are no news.
    let whole = |v: f32| round(v * 4.0) as f32 / 4.0;
    let (text, selection) = if input.secure {
        (Str::default(), Default::default())
    } else {
        let composing = input.editor.as_ref().and_then(|e| e.composing.as_ref());
        match composing {
            Some(composing) => (composing.base.clone(), composing.before),
            None => (input.value.clone(), input.selection()),
        }
    };
    Some(TextInputState {
        caret: (
            Point::new(whole(on_screen.left), whole(on_screen.top)),
            Size::new(whole(on_screen.width()), whole(on_screen.height())),
        ),
        kind: case(
            &scene.value(ix, PropId::Input),
            InputKind::from_u8,
            InputKind::Text,
        ),
        multiline: input.multiline,
        enter_submits: input.enter_submits,
        text,
        selection: (selection.anchor as u32, selection.caret.index as u32),
    })
}
