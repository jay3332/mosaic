//! What keys do in a field.

use mosaic_abi::EventId;
use mosaic_text::Direction;

use crate::{Ask, EventData, Host, Key, Point, Scene, System};

use super::change;
use super::field::{InputNode, content_box, field, prepare, rights, scroll_by, select};
use super::history::part;
use super::keys::{Command, command};
use super::moves::{Move, Selection, Ways, go};

/// Runs what a key stands for. True if that is something.
pub(super) fn key(scene: &mut Scene, ix: u32, key: &Key, host: &mut dyn Host) -> bool {
    prepare(scene, ix);
    let Some(input) = field(scene, ix) else {
        return false;
    };
    let Some(command) = command(key, scene.system, input.lines()) else {
        return false;
    };
    if input.is_composing() {
        change::settle(scene, ix);
        let id = scene.nodes.id(ix);
        scene.deliver(host);
        if scene.nodes.find(id) != Some(ix) {
            return true;
        }
        prepare(scene, ix);
    }
    scene.edit.handles.by_touch = false;
    if command != Command::Copy {
        // A pointer that is still down doesn't take back what the key does.
        scene.edit.dragging = None;
    }
    match command {
        Command::Go(how) => {
            let to = walk(scene, ix, how, false);
            select(scene, ix, to);
        }
        Command::Select(how) => {
            let to = walk(scene, ix, how, true);
            select(scene, ix, to);
        }
        Command::SelectAll => {
            let end = field(scene, ix).map_or(0, |input| input.text().char_count());
            select(scene, ix, Selection::new(0, end));
        }
        Command::Delete(how) => {
            let Some(selection) = field(scene, ix).map(InputNode::selection) else {
                return true;
            };
            let single = selection.is_empty() && matches!(how, Move::Before | Move::After);
            let range = if selection.is_empty() {
                let to = walk(scene, ix, how, true);
                Selection::new(selection.caret.index, to.caret.index).range()
            } else {
                selection.range()
            };
            change::delete(scene, ix, range, single, host);
        }
        Command::Break => change::insert(scene, ix, &"\n".into(), host),
        Command::Submit => {
            let node = &scene.nodes[ix];
            let submits =
                node.listens(EventId::Submit) && !node.is(mosaic_abi::Interaction::Disabled);
            if submits {
                let id = scene.nodes.id(ix);
                host.event(scene, id, EventId::Submit, &EventData::None);
            }
            return submits;
        }
        // With nothing to copy or to undo, the program can use the key. In a terminal, Ctrl+C ends it.
        Command::Copy => return copy(scene, ix),
        Command::Cut => {
            if copy(scene, ix)
                && let Some(input) = field(scene, ix)
            {
                let range = input.selection().range();
                change::delete(scene, ix, range, false, host);
            }
        }
        Command::Paste => {
            let items = scene.hears_paste();
            if items || rights(scene, ix).is_some() {
                scene.asks.push(Ask::Paste { items });
            }
        }
        Command::Undo => return change::undo(scene, ix, true, host),
        Command::Redo => return change::undo(scene, ix, false, host),
        Command::Show(how) => {
            let height = content_box(scene, ix).height;
            let y = match how {
                Move::Start => f32::MIN,
                Move::End => f32::MAX,
                Move::PageUp => -height,
                _ => height,
            };
            return scroll_by(scene, ix, Point::new(0.0, y));
        }
    }
    true
}

/// Puts what is selected on the clipboard. False if nothing is, or if it is a secret.
fn copy(scene: &mut Scene, ix: u32) -> bool {
    let Some(input) = field(scene, ix) else {
        return false;
    };
    let range = input.selection().range();
    if range.is_empty() || input.secure {
        return false;
    }
    let text = part(input.text(), range.start, range.end).into();
    scene.asks.push(Ask::Copy(text));
    true
}

/// What is selected after moving the caret, or only its end.
fn walk(scene: &Scene, ix: u32, how: Move, extend: bool) -> Selection {
    let Some(input) = field(scene, ix) else {
        return Selection::default();
    };
    let own = input.selection();
    if input.text().is_empty() {
        // The placeholder is no text to move through.
        return Selection::default();
    }
    let from = input.shown_selection();
    let paragraph = input.block.paragraph.borrow();
    let line = paragraph.lines().first().map_or(0.0, |line| line.height());
    let page = content_box(scene, ix).height / line.max(1.0);
    let ways = Ways {
        to_next_word: scene.system == System::Windows,
        secret: input.secure,
        page: (page as usize).saturating_sub(1),
    };
    let to = if extend || from.is_empty() {
        let (caret, column) = go(&paragraph, &from, how, ways);
        Selection {
            anchor: from.anchor,
            caret,
            column,
        }
    } else {
        leave(&paragraph, &from, how, ways, scene.system)
    };
    let mut to = to;
    to.caret.index = input.to_text(to.caret.index);
    to.anchor = own.anchor;
    if !extend {
        to.anchor = to.caret.index;
    }
    to
}

/// Moving away from a selection.
pub(super) fn leave(
    text: &mosaic_text::Paragraph,
    from: &Selection,
    how: Move,
    ways: Ways,
    system: System,
) -> Selection {
    let range = from.range();
    let rtl = text.direction_at(from.caret.index) == Direction::RightToLeft;
    let back = match how {
        Move::Left | Move::WordLeft | Move::LineLeft => !rtl,
        Move::Right | Move::WordRight | Move::LineRight => rtl,
        Move::Before
        | Move::WordBefore
        | Move::LineStart
        | Move::ParagraphStart
        | Move::Up
        | Move::PageUp
        | Move::Start => true,
        _ => false,
    };
    let end = if back { range.start } else { range.end };
    if matches!(how, Move::Left | Move::Right | Move::Before | Move::After) {
        return Selection::new(end, end);
    }
    // Apple systems go on from the end of the selection that is on this side, others from where the caret is.
    let from = if system == System::Apple && end != from.caret.index {
        Selection::new(end, end)
    } else {
        Selection {
            anchor: from.caret.index,
            ..*from
        }
    };
    let (caret, column) = go(text, &from, how, ways);
    Selection {
        anchor: caret.index,
        caret,
        column,
    }
}
