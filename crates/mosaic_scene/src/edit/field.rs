//! One `TextInput`: its text, its caret, and what is inside its box.

use std::borrow::Cow;
use std::ops::Range;

use mosaic_abi::{Axis, Interaction, NodeKind, PropId, Sticky, TextDirection};
use mosaic_text::unicode::{Graphemes, Props};
use mosaic_text::{Cursor, Rect};

use crate::look::whole;
use crate::node::{Content, Flags, Node, dirty};
use crate::text::Block;
use crate::{Point, Scene, Str, Value, access, motion};

use super::history::{History, in_common};
use super::moves::Selection;

/// Width of the caret in px.
pub(super) const CARET: f32 = 1.5;

/// What a `TextInput` node has.
#[derive(Default)]
pub(crate) struct InputNode {
    /// The text as the program set it.
    pub value: Str,
    pub placeholder: Str,
    pub multiline: bool,
    /// Shows a dot for every character.
    pub secure: bool,
    /// Nothing if its letters decide.
    pub direction: Option<TextDirection>,
    /// `0xRRGGBBAA`, or transparent for the color of the text.
    pub placeholder_color: u32,
    /// The same.
    pub caret_color: u32,
    /// Transparent for a color of the scene's own.
    pub selection_color: u32,
    /// What it shows: the value, or the placeholder.
    pub block: Block,
    /// Once it had a caret, or was scrolled.
    pub editor: Option<Box<Editor>>,
}

/// What a field with a caret has.
#[derive(Default)]
pub(crate) struct Editor {
    /// In characters of the text on the screen.
    pub selection: Selection,
    /// How far what is inside is scrolled, in px. It may be too far, see [`InputNode::offset`].
    pub offset: Point,
    pub composing: Option<Box<Composing>>,
    pub history: History,
    /// What is typed goes here.
    pub active: bool,
    /// The caret is visible, as far as blinking goes.
    pub caret_on: bool,
    /// The last text that the program didn't take, and how far the caret was from its end. It may take it later.
    pub refused: Option<(Str, usize)>,
}

/// Text that an input method is working on.
pub(crate) struct Composing {
    /// The text without it.
    pub base: Str,
    /// What was selected in that.
    pub before: Selection,
    /// The part of that text that the new text takes the place of, in characters: what was selected, or a word that was
    /// there already.
    pub over: Range<usize>,
    /// The text on the screen.
    pub shown: Str,
    /// The part of it that is being composed, in characters.
    pub range: Range<usize>,
}

/// The first place at or after a position that isn't inside of what a person sees as one character.
pub(super) fn after_cluster(text: &Str, index: usize) -> usize {
    let len = text.char_count();
    if index >= len {
        return len;
    }
    if text.is_ascii() {
        // Only between CR and LF.
        let inside = index > 0 && text.as_bytes()[index - 1..=index] == *b"\r\n";
        return index + usize::from(inside);
    }
    let mut graphemes = Graphemes::new();
    text.chars()
        .map(|c| graphemes.starts_cluster(Props::of(c)))
        .enumerate()
        .find(|&(at, starts)| starts && at >= index)
        .map_or(len, |(at, _)| at)
}

impl InputNode {
    /// The text on the screen, in clear.
    pub fn text(&self) -> &Str {
        match self.editor.as_ref().and_then(|e| e.composing.as_ref()) {
            Some(composing) => &composing.shown,
            None => &self.value,
        }
    }

    /// The text as it is shown.
    pub(super) fn shown(&self) -> Cow<'_, str> {
        let text = self.text();
        if text.is_empty() {
            return Cow::Borrowed(&self.placeholder);
        }
        if self.secure {
            let mut graphemes = Graphemes::new();
            let clusters = text
                .chars()
                .filter(|&c| graphemes.starts_cluster(Props::of(c)));
            return Cow::Owned("•".repeat(clusters.count()));
        }
        let is_break = |c: char| line_break(c);
        if !self.multiline && text.contains(is_break) {
            // The program can put them into a field with one line.
            return Cow::Owned(text.replace(is_break, " "));
        }
        Cow::Borrowed(text)
    }

    /// A position in the text as one in what is shown.
    pub(super) fn to_shown(&self, index: usize) -> usize {
        if !self.secure {
            return index;
        }
        let mut graphemes = Graphemes::new();
        let before = self.text().chars().take(index);
        before
            .filter(|&c| graphemes.starts_cluster(Props::of(c)))
            .count()
    }

    /// A position in what is shown as one in the text.
    pub(super) fn to_text(&self, index: usize) -> usize {
        let text = self.text();
        if !self.secure {
            // The placeholder is longer than the text, which is empty then.
            return index.min(text.char_count());
        }
        let mut graphemes = Graphemes::new();
        let starts = text
            .chars()
            .map(|c| graphemes.starts_cluster(Props::of(c)))
            .enumerate();
        let mut starts = starts.filter(|(_, start)| *start);
        starts
            .nth(index)
            .map_or(text.char_count(), |(place, _)| place)
    }

    pub(super) fn selection(&self) -> Selection {
        self.editor.as_ref().map_or_else(
            || {
                let end = self.value.char_count();
                Selection::new(end, end)
            },
            |editor| editor.selection,
        )
    }

    /// The selection in what is shown.
    pub(super) fn shown_selection(&self) -> Selection {
        let own = self.selection();
        Selection {
            anchor: self.to_shown(own.anchor),
            caret: Cursor {
                index: self.to_shown(own.caret.index),
                ..own.caret
            },
            ..own
        }
    }

    /// The part that an input method is working on, in characters of what is shown.
    pub(super) fn composed(&self) -> Option<Range<usize>> {
        let composing = self.editor.as_ref()?.composing.as_ref()?;
        let Range { start, end } = composing.range;
        (start < end).then(|| self.to_shown(start)..self.to_shown(end))
    }

    /// Whether an input method is working on a part of the text.
    pub(super) fn is_composing(&self) -> bool {
        self.editor
            .as_ref()
            .is_some_and(|editor| editor.composing.is_some())
    }

    /// Whether what is typed goes here.
    pub fn is_active(&self) -> bool {
        self.editor.as_ref().is_some_and(|editor| editor.active)
    }

    /// Where the caret is in the paragraph, as high as the line. Without a width.
    pub(super) fn caret(&self) -> Rect {
        self.block
            .paragraph
            .borrow()
            .caret(self.shown_selection().caret)
    }

    /// How far a field with one line is scrolled up and down: the line stays in the middle of a content box with this
    /// height.
    fn to_middle(&self, height: f32) -> f32 {
        if self.multiline {
            return 0.0;
        }
        (self.block.paragraph.borrow().size().height - height) / 2.0
    }

    /// The most and the least that a field can be scrolled when its content box has a size.
    pub(super) fn limits(&self, width: f32, height: f32) -> (Point, Point) {
        let paragraph = self.block.paragraph.borrow();
        if self.multiline {
            let most = (paragraph.size().height - height).max(0.0);
            return (Point::default(), Point::new(0.0, most));
        }
        let (mut left, mut right) = (0.0f32, 0.0f32);
        for line in paragraph.lines() {
            left = left.min(line.x());
            right = right.max(line.x() + line.width());
        }
        if self.is_active() {
            // Spaces at the end don't count for the line.
            let x = paragraph.caret(self.shown_selection().caret).x;
            left = left.min(x);
            right = right.max(x);
        }
        let y = self.to_middle(height);
        if left >= 0.0 && right <= width {
            return (Point::new(0.0, y), Point::new(0.0, y));
        }
        let most = (right + CARET - width).max(0.0);
        (Point::new(left, y), Point::new(most, y))
    }

    /// How far it is scrolled when its content box has a size.
    pub fn offset(&self, width: f32, height: f32) -> Point {
        let offset = match &self.editor {
            Some(editor) => editor.offset,
            None => Point::default(),
        };
        if offset.x == 0.0 && (offset.y == 0.0 || !self.multiline) {
            return Point::new(0.0, self.to_middle(height));
        }
        let (least, most) = self.limits(width, height);
        Point {
            x: offset.x.clamp(least.x, most.x),
            y: offset.y.clamp(least.y, most.y),
        }
    }

    /// The offset that shows the caret, as close as possible to the one now.
    pub(super) fn offset_for_caret(&self, width: f32, height: f32) -> Point {
        let (least, most) = self.limits(width, height);
        let now = self.offset(width, height);
        let caret = self.caret();
        let near = |now: f32, from: f32, to: f32, size: f32| now.max(to - size).min(from);
        Point {
            x: near(now.x, caret.x, caret.x + CARET, width).clamp(least.x, most.x),
            y: near(now.y, caret.y, caret.bottom(), height).clamp(least.y, most.y),
        }
    }

    /// The program has set another text: finds places for the caret and what is scrolled.
    pub(super) fn set_value(&mut self, new: Str) {
        let old = std::mem::replace(&mut self.value, new);
        let Some(editor) = &mut self.editor else {
            return;
        };
        let (new, len) = (&self.value, self.value.char_count());
        // It may take a text late, for example after asking a server.
        let taken = editor.refused.take().filter(|(text, _)| text == new);
        let (start, end) = in_common(&old, new);
        // Where something was put in, either side is right. What is selected doesn't grow.
        let moved = |at: usize, starts: bool| {
            let from_end = old.char_count().saturating_sub(at);
            let at = if at < start || (at == start && !(starts && from_end <= end)) {
                at
            } else if from_end <= end {
                len - from_end
            } else {
                len - end
            };
            after_cluster(new, at)
        };
        let place = |selection: Selection| match &taken {
            Some((_, from_end)) => {
                let at = len - from_end;
                Selection::new(at, at)
            }
            None => {
                let (anchor, caret) = (selection.anchor, selection.caret.index);
                Selection::new(moved(anchor, anchor < caret), moved(caret, caret < anchor))
            }
        };
        if editor.composing.is_none() {
            editor.selection = place(editor.selection);
        }
        // Its steps are about another text. Undoing them could mix two texts.
        editor.history.clear();
    }
}

/// Whether a character ends a line. (A carriage return and a line feed end one together.)
pub(super) fn line_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\u{B}' | '\u{C}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// What a node with text shows, and in which box.
pub(super) fn block_of(node: &Node) -> Option<&Block> {
    match &node.content {
        Content::Input(input) => Some(&input.block),
        Content::Text(text) => Some(&text.block),
        _ => None,
    }
}

/// The content box of a node relative to its corner, in px.
pub(super) fn content_box(scene: &Scene, ix: u32) -> Rect {
    let node = &scene.nodes[ix];
    let [top, right, bottom, left] = scene.geometry().insets(node);
    // It can be smaller than what is inside while it comes or goes.
    let rect = node.full_rect();
    Rect {
        x: rect.x - node.rect().x + left,
        y: top,
        width: (rect.width - left - right).max(0.0),
        height: (rect.height - top - bottom).max(0.0),
    }
}

pub(super) fn field(scene: &Scene, ix: u32) -> Option<&InputNode> {
    match &scene.nodes[ix].content {
        Content::Input(input) => Some(input),
        _ => None,
    }
}

pub(super) fn field_mut(scene: &mut Scene, ix: u32) -> Option<&mut InputNode> {
    match &mut scene.nodes[ix].content {
        Content::Input(input) => Some(input),
        _ => None,
    }
}

/// The editor of a field, which gets one if it has none.
pub(super) fn editor(scene: &mut Scene, ix: u32) -> Option<&mut Editor> {
    let input = field_mut(scene, ix)?;
    let selection = input.selection();
    Some(input.editor.get_or_insert_with(|| {
        Box::new(Editor {
            selection,
            ..Editor::default()
        })
    }))
}

/// Brings the text and the lines of a node up to date, so that questions about positions have the right answers also
/// between two frames.
pub(super) fn prepare(scene: &mut Scene, ix: u32) {
    let node = &scene.nodes[ix];
    if !node.has(Flags::ATTACHED) {
        return;
    }
    if node.kind == NodeKind::TextInput && node.dirty & (dirty::CONTENT | dirty::RULES) != 0 {
        super::update(scene, ix);
    }
    if scene.nodes[ix].has(Flags::STALE_TEXT) {
        scene.refresh_text(ix);
    }
    let width = content_box(scene, ix).width;
    if let Some(block) = block_of(&scene.nodes[ix]) {
        block.settle(&mut scene.fonts.borrow_mut(), width);
    }
}

/// What the user may do to a field.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Rights {
    /// Most characters.
    pub most: usize,
    pub multiline: bool,
}

/// Nothing if the user can't change the text.
pub(super) fn rights(scene: &Scene, ix: u32) -> Option<Rights> {
    let node = &scene.nodes[ix];
    let input = field(scene, ix)?;
    let read_only = matches!(scene.value(ix, PropId::ReadOnly), Value::Bool(true));
    if read_only || node.is(Interaction::Disabled) {
        return None;
    }
    let most = whole(&scene.value(ix, PropId::MaxLength));
    Some(Rights {
        most: if most > 0 { most as usize } else { usize::MAX },
        multiline: input.multiline,
    })
}

/// The caret or the selection changed.
pub(super) fn selection_changed(scene: &mut Scene, ix: u32) {
    scene.mark_paint(ix, Flags::REPAINT);
    scene.edit.restart = true;
    scene.edit.reveal = true;
    access::changed(scene, ix);
}

/// Moves the caret or selects something. Positions are in characters of the text on the screen.
pub(super) fn select(scene: &mut Scene, ix: u32, to: Selection) {
    let Some(editor) = editor(scene, ix) else {
        return;
    };
    let same = editor.selection == to;
    editor.selection = to;
    if !same {
        editor.history.close();
        editor.refused = None;
        selection_changed(scene, ix);
    } else {
        // It is where the user looks, so it should be visible.
        scene.edit.restart = true;
        scene.edit.reveal = true;
    }
}

/// Selects from one position to another, or as close as possible.
pub(super) fn select_between(scene: &mut Scene, ix: u32, from: usize, to: usize) {
    if let Some(input) = field(scene, ix) {
        let text = input.text();
        let to = Selection::new(after_cluster(text, from), after_cluster(text, to));
        select(scene, ix, to);
    }
}

/// Where a field would be scrolled to by a distance, if it can move that way.
pub(super) fn scrolled_by(scene: &Scene, ix: u32, by: Point) -> Option<Point> {
    let input = field(scene, ix)?;
    let Rect { width, height, .. } = content_box(scene, ix);
    let (least, most) = input.limits(width, height);
    if least == most {
        return None;
    }
    let now = input.offset(width, height);
    let to = Point {
        x: (now.x + by.x).clamp(least.x, most.x),
        y: (now.y + by.y).clamp(least.y, most.y),
    };
    (to != now && !to.x.is_nan() && !to.y.is_nan()).then_some(to)
}

/// Scrolls what is inside a field. True if it moved.
pub(super) fn scroll_by(scene: &mut Scene, ix: u32, by: Point) -> bool {
    let Some(to) = scrolled_by(scene, ix, by) else {
        return false;
    };
    if let Some(editor) = editor(scene, ix) {
        editor.offset = to;
    }
    scene.mark_paint(ix, Flags::REPAINT);
    true
}

/// Where a field is scrolled to, and the least and the most that is possible.
pub(super) fn places(scene: &Scene, ix: u32) -> Option<(Point, Point, Point)> {
    let input = field(scene, ix)?;
    let Rect { width, height, .. } = content_box(scene, ix);
    let (least, most) = input.limits(width, height);
    Some((input.offset(width, height), least, most))
}

/// Scrolls so that the caret can be seen, in the field and in what is around it.
pub(super) fn reveal(scene: &mut Scene, ix: u32) {
    prepare(scene, ix);
    // What a finger has started would go away from it again.
    motion::hold(scene, ix);
    let inner = content_box(scene, ix);
    let Some(input) = field_mut(scene, ix) else {
        return;
    };
    let offset = input.offset_for_caret(inner.width, inner.height);
    let caret = input.caret();
    if let Some(editor) = &mut input.editor
        && editor.offset != offset
    {
        editor.offset = offset;
        scene.mark_paint(ix, Flags::REPAINT);
    }
    let caret = Rect {
        x: inner.x + caret.x - offset.x,
        y: inner.y + caret.y - offset.y,
        width: CARET,
        height: caret.height,
    };
    show(scene, ix, caret);
}

/// Moves every `Scroll` around a node as little as needed to show a part of the node. If that is too large, its top left
/// corner is shown. The part is in px, relative to the corner of the node. Turned and scaled views are taken as they
/// would be without that.
pub(super) fn show(scene: &mut Scene, ix: u32, part: Rect) {
    let mut part = part;
    let mut at = ix;
    while !scene.nodes[at].is_layer()
        && let Some(parent) = scene.nodes.parent(at)
    {
        let rect = scene.nodes[at].rect();
        // With `sticky`, it can be seen somewhere else than where it belongs.
        let stuck = match scene.nodes[at].layout.sticky {
            Sticky::Off => Point::default(),
            _ => scene.stuck_by(at),
        };
        part.x += rect.x + stuck.x;
        part.y += rect.y + stuck.y;
        at = parent;
        let node = &scene.nodes[at];
        let Some(scroll) = node.scroll() else {
            continue;
        };
        let [top, _, _, left] = scene.geometry().borders(node);
        let s = scene.window.scale;
        let (left, top) = (left / s, top / s);
        let near = |now: f32, from: f32, size: f32, room: f32| {
            now.max(from + size - room).min(from.max(now.min(from)))
        };
        let (offset, view) = (scroll.offset, scroll.viewport);
        let axis = node.layout.axis;
        let to = Point {
            x: match axis {
                Axis::Vertical => offset.x,
                _ => near(offset.x, part.x - left, part.width, view.width),
            },
            y: match axis {
                Axis::Horizontal => offset.y,
                _ => near(offset.y, part.y - top, part.height, view.height),
            },
        };
        scene.set_offset(at, to);
        if let Some(scroll) = scene.nodes[at].scroll() {
            part.x -= scroll.offset.x;
            part.y -= scroll.offset.y;
        }
    }
}
