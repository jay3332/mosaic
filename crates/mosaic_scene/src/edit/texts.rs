//! Selecting in texts that aren't fields: from one `Text` with `selectable` to another, in the order of the tree.

use std::borrow::Cow;
use std::ops::Range;

use mosaic_abi::NodeKind;
use mosaic_text::{Cursor, Direction};

use crate::geometry::{Located, When};
use crate::node::{Content, Flags};
use crate::place::to_px;
use crate::{Ask, Key, Point, Scene, Str, System, access};

use super::field::{self, block_of, content_box, prepare};
use super::history::part;
use super::keys::{Command, Lines, command};
use super::moves::{Move, Selection, Ways, go};
use super::pointer::{hit, to_local};

/// One end of a selection.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct End {
    pub node: u32,
    pub cursor: Cursor,
}

/// What is selected.
pub(crate) struct Marked {
    pub anchor: End,
    pub caret: End,
    column: Option<f32>,
    /// All nodes of which something is selected, in the order of the tree.
    nodes: Vec<u32>,
}

impl Marked {
    /// Whether the selection has something to do with a node.
    pub fn is_in(&self, ix: u32) -> bool {
        self.anchor.node == ix || self.caret.node == ix || self.nodes.contains(&ix)
    }

    /// The first and the last node of which something is selected.
    pub fn ends(&self) -> Option<(u32, u32)> {
        Some((*self.nodes.first()?, *self.nodes.last()?))
    }
}

/// Selectable texts in the same layer as a node, or in the window without its layers, in the order of the tree. Those that
/// are `inert` can only be seen.
fn all_around(scene: &Scene, ix: u32) -> Vec<u32> {
    let mut found = Vec::new();
    let top = scene.layer_of(ix).unwrap_or(scene.root);
    let mut work = vec![top];
    while let Some(ix) = work.pop() {
        let node = &scene.nodes[ix];
        let is_out = ix != top && node.is_layer() || node.is_inert() || node.has(Flags::LEAVING);
        if is_out || !scene.geometry().is_shown(ix, When::Now) {
            continue;
        }
        if super::is_text(scene, ix) {
            if node.kind == NodeKind::Text {
                found.push(ix);
            }
        } else if node.kind != NodeKind::Text {
            work.extend(scene.nodes.children(ix).iter().rev());
        }
    }
    found
}

/// Whether one of two nodes of the same layer comes before the other in the tree.
pub(super) fn is_before(scene: &Scene, a: u32, b: u32) -> bool {
    let path = |ix: u32| {
        let mut path = vec![ix];
        let mut at = ix;
        while let Some(parent) = scene.nodes.parent(at) {
            path.push(parent);
            at = parent;
        }
        path.reverse();
        path
    };
    let (a, b) = (path(a), path(b));
    let same = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let (Some(&parent), Some(a), Some(b)) = (
        same.checked_sub(1).and_then(|at| a.get(at)),
        a.get(same),
        b.get(same),
    ) else {
        return a.len() < b.len();
    };
    let list = scene.nodes.children(parent);
    list.iter().find(|&ix| ix == a || ix == b) == Some(a)
}

/// The selectable text closest to a point of the window, and the position in it. Those that can't be seen or are `inert`
/// don't count. What is on the same height as the point is closer than what is above or below.
pub(super) fn nearest(scene: &Scene, node: u32, at: Point) -> Option<(u32, Cursor)> {
    if let Some(ix) = scene.hit(at)
        && scene.nodes[ix].kind == NodeKind::Text
        && super::is_text(scene, ix)
        && scene.layer_of(ix) == scene.layer_of(node)
    {
        return Some((ix, hit(scene, ix, to_local(scene, ix, at)?)));
    }
    let geometry = scene.geometry();
    let window = scene.window.pixels();
    let s = scene.window.scale;
    let (x, y) = (at.x * s, at.y * s);
    let top = scene.layer_of(node).unwrap_or(scene.root);
    let mut best: Option<(f32, f32, u32)> = None;
    let mut work: Vec<(u32, Located)> = vec![(top, geometry.locate(top, When::Now, window)?)];
    while let Some((ix, found)) = work.pop() {
        let node = &scene.nodes[ix];
        if node.kind == NodeKind::Text {
            let area = found.box_in_window();
            if area.is_empty() || !super::is_text(scene, ix) {
                continue;
            }
            let r = to_px(area);
            let distance = |at: f32, from: f32, to: f32| (from - at).max(at - to).max(0.0);
            let (dx, dy) = (distance(x, r.left, r.right), distance(y, r.top, r.bottom));
            if best.is_none_or(|(by, bx, _)| (dy, dx) < (by, bx)) {
                best = Some((dy, dx, ix));
            }
            continue;
        }
        let mut inside = found;
        geometry.cut(&mut inside, ix, When::Now);
        if inside.clip.is_empty() {
            continue;
        }
        for &child in scene.nodes.children(ix) {
            let node = &scene.nodes[child];
            let is_out = node.is_layer() || node.is_inert() || node.has(Flags::LEAVING);
            if is_out || !geometry.is_shown(child, When::Now) {
                continue;
            }
            let mut found = inside;
            geometry.enter(&mut found, child, When::Now);
            work.push((child, found));
        }
    }
    let (_, _, ix) = best?;
    Some((ix, hit(scene, ix, to_local(scene, ix, at)?)))
}

/// Where the selection started.
pub(super) fn anchor(scene: &Scene) -> Option<End> {
    scene.edit.marked.as_ref().map(|marked| marked.anchor)
}

/// What is selected of a text.
pub(super) fn selected_in(scene: &Scene, ix: u32) -> Range<usize> {
    match &scene.nodes[ix].content {
        Content::Text(text) => text.selected.0 as usize..text.selected.1 as usize,
        _ => 0..0,
    }
}

/// How many characters of a text are shown.
fn shown_len(scene: &Scene, ix: u32) -> usize {
    block_of(&scene.nodes[ix]).map_or(0, |block| {
        let text = block.paragraph.borrow();
        match text.lines().last() {
            Some(line) if text.is_truncated() => line.range().end,
            _ => text.len(),
        }
    })
}

/// Selects in one text.
pub(super) fn set(scene: &mut Scene, node: u32, to: Selection) {
    let anchor = End {
        node,
        cursor: to.anchor.into(),
    };
    let caret = End {
        node,
        cursor: to.caret,
    };
    between(scene, anchor, caret);
}

/// Moves the end of the selection that has the caret.
pub(super) fn extend_to(scene: &mut Scene, caret: End) {
    if let Some(anchor) = anchor(scene) {
        between(scene, anchor, caret);
    }
}

/// Selects from one position to another.
pub(super) fn between(scene: &mut Scene, anchor: End, caret: End) {
    let nodes = scene.edit.marked.take().map_or(Vec::new(), |m| m.nodes);
    scene.edit.marked = Some(Marked {
        anchor,
        caret,
        column: None,
        nodes,
    });
    mark(scene);
}

/// Nothing is selected anymore.
pub(super) fn clear(scene: &mut Scene) {
    if let Some(marked) = scene.edit.marked.take() {
        for ix in marked.nodes {
            set_selected(scene, ix, 0..0);
        }
        let node = marked.anchor.node;
        if scene.edit.dragging.as_ref().is_some_and(|d| d.node == node) {
            scene.edit.dragging = None;
        }
    }
}

fn set_selected(scene: &mut Scene, ix: u32, range: Range<usize>) {
    let new = if range.is_empty() {
        (0, 0)
    } else {
        (range.start as u32, range.end as u32)
    };
    if let Content::Text(text) = &mut scene.nodes[ix].content
        && text.selected != new
    {
        text.selected = new;
        scene.mark_paint(ix, Flags::REPAINT);
        access::changed(scene, ix);
    }
}

/// Finds out again which part of each text is selected.
fn mark(scene: &mut Scene) {
    let Some(marked) = &scene.edit.marked else {
        return;
    };
    let (anchor, caret) = (marked.anchor, marked.caret);
    let mut around = std::iter::successors(Some(anchor.node), |&at| scene.nodes.parent(at));
    if around.any(|at| scene.nodes[at].is_inert()) {
        return clear(scene);
    }
    let selected = if anchor.node == caret.node {
        if !super::is_text(scene, anchor.node) {
            return clear(scene);
        }
        vec![anchor.node]
    } else {
        let mut all = all_around(scene, anchor.node);
        let at = |end: End| all.iter().position(|&ix| ix == end.node);
        let (Some(a), Some(b)) = (at(anchor), at(caret)) else {
            return clear(scene);
        };
        all.truncate(a.max(b) + 1);
        all.drain(..a.min(b));
        all
    };
    let backward = if anchor.node == caret.node {
        caret.cursor.index < anchor.cursor.index
    } else {
        selected.first() == Some(&caret.node)
    };
    let (first, last) = if backward {
        (caret, anchor)
    } else {
        (anchor, caret)
    };
    let mut new = Vec::new();
    for ix in selected {
        let len = shown_len(scene, ix);
        let from = if ix == first.node {
            first.cursor.index.min(len)
        } else {
            0
        };
        let to = if ix == last.node {
            last.cursor.index.min(len)
        } else {
            len
        };
        if from < to {
            set_selected(scene, ix, from..to);
            new.push(ix);
        }
    }
    let Some(marked) = &mut scene.edit.marked else {
        return;
    };
    let mut still = new.clone();
    let number = |ix: &u32| ix.cast_signed();
    crate::sort::sort_by(&mut still, number);
    for ix in std::mem::replace(&mut marked.nodes, new) {
        if still.binary_search_by_key(&number(&ix), number).is_err() {
            set_selected(scene, ix, 0..0);
        }
    }
}

/// Texts may have come, gone or changed.
pub(super) fn after_layout(scene: &mut Scene) {
    if scene.edit.marked.is_some() && !scene.repaint.is_empty() {
        mark(scene);
    }
}

/// A node leaves the tree.
pub(super) fn detached(scene: &mut Scene, ix: u32) {
    let Some(marked) = &mut scene.edit.marked else {
        return;
    };
    if marked.anchor.node == ix || marked.caret.node == ix {
        clear(scene);
    } else if let Some(at) = marked.nodes.iter().position(|&other| other == ix) {
        marked.nodes.remove(at);
        set_selected(scene, ix, 0..0);
    }
}

/// What a `Text` says, with its spans.
fn text_of(scene: &Scene, ix: u32) -> Cow<'_, Str> {
    let children = scene.nodes[ix].children.for_layout();
    let spans = children
        .iter()
        .filter_map(|&ix| match &scene.nodes[ix].content {
            Content::Span(span) => Some(&*span.text),
            _ => None,
        });
    let joined: String = spans.collect();
    match &scene.nodes[ix].content {
        Content::Text(text) if joined.is_empty() => Cow::Borrowed(&text.text),
        _ => Cow::Owned(joined.into()),
    }
}

/// Everything that is selected. Texts next to each other are divided by a space, others by a line break.
fn copied(scene: &Scene) -> Option<Str> {
    let marked = scene.edit.marked.as_ref()?;
    let mut all = String::new();
    let mut before = None;
    for &ix in &marked.nodes {
        let r = scene.geometry().window_rect(ix, When::Now);
        if let Some(bottom) = before {
            let beside = r.y < bottom;
            all.push(if beside { ' ' } else { '\n' });
        }
        // A little overlap doesn't make a row.
        before = Some(r.y + r.height * 0.5);
        let range = selected_in(scene, ix);
        all.push_str(part(&text_of(scene, ix), range.start, range.end));
    }
    (!all.is_empty()).then(|| all.into())
}

/// A key while no field has the focus.
pub(super) fn key(scene: &mut Scene, key: &Key) -> bool {
    let Some(marked) = &scene.edit.marked else {
        return false;
    };
    let caret = marked.caret;
    let command = command(key, scene.system, Lines::Many);
    if matches!(command, Some(Command::SelectAll | Command::Select(_))) {
        // A pointer that is still down doesn't take back what the key does.
        scene.edit.dragging = None;
    }
    match command {
        Some(Command::Copy) => match copied(scene) {
            Some(text) => scene.asks.push(Ask::Copy(text)),
            None => return false,
        },
        Some(Command::SelectAll) => {
            let all = all_around(scene, caret.node);
            let (Some(&first), Some(&last)) = (all.first(), all.last()) else {
                return false;
            };
            let end = |node: u32, at: usize| End {
                node,
                cursor: at.into(),
            };
            let len = shown_len(scene, last);
            between(scene, end(first, 0), end(last, len));
        }
        Some(Command::Select(how)) => extend(scene, how),
        _ => return false,
    }
    true
}

/// Moves the end of the selection by a key.
fn extend(scene: &mut Scene, how: Move) {
    let Some(marked) = &scene.edit.marked else {
        return;
    };
    let (caret, column) = (marked.caret, marked.column);
    let ix = caret.node;
    prepare(scene, ix);
    let Some(block) = block_of(&scene.nodes[ix]) else {
        return;
    };
    let text = block.paragraph.borrow();
    let from = Selection {
        anchor: 0,
        caret: caret.cursor,
        column,
    };
    let ways = Ways {
        to_next_word: scene.system == System::Windows,
        secret: false,
        page: 10,
    };
    let (to, column) = go(&text, &from, how, ways);
    let rtl = text.direction_at(caret.cursor.index) == Direction::RightToLeft;
    drop(text);
    let mut end = End {
        node: ix,
        cursor: to,
    };
    if to.index == caret.cursor.index {
        // It is at the end of this text already.
        let forward = match how {
            Move::Left | Move::WordLeft | Move::LineLeft => rtl,
            Move::Right | Move::WordRight | Move::LineRight => !rtl,
            Move::After | Move::WordAfter | Move::Down | Move::PageDown => true,
            Move::ParagraphEnd | Move::End => true,
            _ => false,
        };
        let stays = matches!(
            how,
            Move::LineLeft | Move::LineRight | Move::LineStart | Move::LineEnd
        );
        let all = all_around(scene, ix);
        let at = all.iter().position(|&other| other == ix);
        let next = at
            .filter(|_| !stays)
            .and_then(|at| {
                if forward {
                    Some(at + 1)
                } else {
                    at.checked_sub(1)
                }
            })
            .and_then(|at| all.get(at));
        if let Some(&next) = next {
            let at = if forward { 0 } else { shown_len(scene, next) };
            end = End {
                node: next,
                cursor: at.into(),
            };
        }
    }
    extend_to(scene, end);
    if let Some(marked) = &mut scene.edit.marked {
        marked.column = column.filter(|_| end.node == ix);
    }
    let inner = content_box(scene, end.node);
    if let Some(block) = block_of(&scene.nodes[end.node]) {
        let mut rect = block.paragraph.borrow().caret(end.cursor);
        rect.x += inner.x;
        rect.y += inner.y;
        field::show(scene, end.node, rect);
    }
}
