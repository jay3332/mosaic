//! One `TextInput`: its text, its caret, and what is inside its box.

use std::borrow::Cow;
use std::ops::Range;

use mosaic_abi::{Axis, EventId, Interaction, NodeKind, PropId, Sticky, TextDirection};
use mosaic_text::unicode::{Graphemes, Props};
use mosaic_text::{Cursor, Rect};

use crate::look::{whole, yes};
use crate::node::{Content, Flags, Node, dirty};
use crate::sheet::Group;
use crate::text::Block;
use crate::{EventData, Point, Scene, Str, TextRange, Value, access, motion};

use super::Asked;
use super::history::{History, in_common};
use super::keys::Lines;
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
    /// Enter submits also with many lines.
    pub enter_submits: bool,
    /// What is selected as the program set it, if it wants to know.
    pub given: Option<TextRange>,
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

/// The last place at or before a position that isn't inside of what a person sees as one character.
fn before_cluster(text: &Str, index: usize) -> usize {
    let len = text.char_count();
    if index >= len {
        return len;
    }
    if text.is_ascii() {
        let inside = index > 0 && text.as_bytes()[index - 1..=index] == *b"\r\n";
        return index - usize::from(inside);
    }
    let mut graphemes = Graphemes::new();
    let starts = text
        .chars()
        .map(|c| graphemes.starts_cluster(Props::of(c)))
        .enumerate();
    let before = starts.take(index + 1).filter(|(_, starts)| *starts);
    before.last().map_or(0, |(at, _)| at)
}

/// A position in a text as one in the dots that are shown for it.
fn to_dots(text: &Str, index: usize) -> usize {
    let mut graphemes = Graphemes::new();
    let before = text.chars().take(index);
    before
        .filter(|&c| graphemes.starts_cluster(Props::of(c)))
        .count()
}

/// The opposite.
pub(super) fn from_dots(text: &Str, index: usize) -> usize {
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

/// What is selected in a text, as the program counts it.
pub(super) fn counted(text: &Str, secure: bool, selection: Selection) -> TextRange {
    let count = |at: usize| {
        let at = if secure { to_dots(text, at) } else { at };
        u32::try_from(at).unwrap_or(u32::MAX)
    };
    let range = selection.range();
    TextRange {
        start: count(range.start),
        end: count(range.end),
        caret_first: selection.caret.index < selection.anchor,
    }
}

/// The opposite, as close as possible: a program can give any numbers.
fn placed(text: &Str, secure: bool, range: TextRange) -> Selection {
    let (start, end) = (range.start as usize, range.end as usize);
    let (start, end) = if secure {
        (from_dots(text, start), from_dots(text, end))
    } else if start == end {
        let at = before_cluster(text, start);
        (at, at)
    } else {
        (before_cluster(text, start), after_cluster(text, end))
    };
    match range.caret_first {
        true => Selection::new(end, start),
        false => Selection::new(start, end),
    }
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
        match self.secure {
            true => to_dots(self.text(), index),
            false => index,
        }
    }

    /// A position in what is shown as one in the text.
    pub(super) fn to_text(&self, index: usize) -> usize {
        let text = self.text();
        match self.secure {
            true => from_dots(text, index),
            // The placeholder is longer than the text, which is empty then.
            false => index.min(text.char_count()),
        }
    }

    pub(super) fn lines(&self) -> Lines {
        match (self.multiline, self.enter_submits) {
            (false, _) => Lines::One,
            (true, false) => Lines::Many,
            (true, true) => Lines::WithShift,
        }
    }

    pub(super) fn selection(&self) -> Selection {
        if let Some(editor) = &self.editor {
            return editor.selection;
        }
        match self.given {
            Some(given) => placed(&self.value, self.secure, given),
            None => {
                let end = self.value.char_count();
                Selection::new(end, end)
            }
        }
    }

    /// Selects what the program says, if it says anything. While something is composed, that waits. True if it was something else.
    pub(super) fn take_given(&mut self) -> bool {
        let (Some(given), Some(editor)) = (self.given, &mut self.editor) else {
            return false;
        };
        if editor.composing.is_some() {
            return false;
        }
        editor.refused = None;
        let to = placed(&self.value, self.secure, given);
        let now = editor.selection;
        if (now.anchor, now.caret.index) == (to.anchor, to.caret.index) {
            return false;
        }
        editor.selection = to;
        editor.history.close();
        true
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
        if editor.composing.is_none() && self.given.is_none() {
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
    caret_moved(scene);
}

/// Layers at the caret follow it.
pub(super) fn caret_moved(scene: &mut Scene) {
    scene.layers_stale |= scene.has_layer_at_caret();
}

/// What a `TextInput` has by its style now, also if that isn't in it yet.
pub(super) fn given(scene: &Scene, ix: u32) -> Option<TextRange> {
    let mut found = Given::default();
    scene.each_value(ix, Group::Content, |prop, value| found.add(prop, value));
    found.range()
}

/// The three values of a `selection`.
#[derive(Default)]
pub(super) struct Given {
    start: Option<u32>,
    end: u32,
    caret_first: bool,
}

impl Given {
    pub fn add(&mut self, prop: PropId, value: &Value) {
        if *value == Value::Unset {
            return;
        }
        let number = whole(value).max(0) as u32;
        match prop {
            PropId::SelectionStart => self.start = Some(number),
            PropId::SelectionEnd => self.end = number,
            PropId::CaretFirst => self.caret_first = yes(value),
            _ => {}
        }
    }

    pub fn range(self) -> Option<TextRange> {
        let start = self.start?;
        Some(TextRange {
            start,
            end: self.end.max(start),
            caret_first: self.caret_first && self.end > start,
        })
    }
}

/// Tells a program that knows the selection that somebody wants another one. What it makes of that is shown afterwards.
pub(super) fn tell_selection(scene: &mut Scene, ix: u32, to: Selection) {
    let Some(input) = field(scene, ix) else {
        return;
    };
    let Some(known) = input.given else { return };
    let range = counted(input.text(), input.secure, to);
    let id = scene.nodes.id(ix);
    let waits = scene.edit.asked.iter().any(|asked| asked.field == id);
    if range != known || waits {
        scene.raise(ix, EventId::SelectionChange, EventData::Range(range));
        scene.edit.asked.push(Asked::about(id));
    }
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
        tell_selection(scene, ix, to);
    } else {
        // It is where the user looks, so it should be visible.
        scene.edit.restart = true;
        scene.edit.reveal = true;
    }
}

/// Selects from one position to another, or as close as possible.
pub(super) fn select_between(scene: &mut Scene, ix: u32, from: usize, to: usize) {
    if let Some(input) = field(scene, ix) {
        let count = |at: usize| u32::try_from(at).unwrap_or(u32::MAX);
        let range = TextRange {
            start: count(from.min(to)),
            end: count(from.max(to)),
            caret_first: to < from,
        };
        let to = placed(input.text(), false, range);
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
    caret_moved(scene);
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
        caret_moved(scene);
    }
    let caret = Rect {
        x: inner.x + caret.x - offset.x,
        y: inner.y + caret.y - offset.y,
        width: CARET,
        height: caret.height,
    };
    show(scene, ix, caret);
}

/// The caret of a field, as high as its line, relative to the corner of the node.
pub(super) fn caret_line(scene: &Scene, ix: u32) -> Option<Rect> {
    let inner = content_box(scene, ix);
    let input = field(scene, ix)?;
    let fonts = &mut scene.fonts.borrow_mut();
    input.block.settle(fonts, inner.width);
    let offset = input.offset(inner.width, inner.height);
    let caret = input.caret();
    Some(Rect {
        x: inner.x + (caret.x - offset.x).min(inner.width - CARET).max(0.0),
        y: inner.y + caret.y - offset.y,
        width: CARET,
        height: caret.height,
    })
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
