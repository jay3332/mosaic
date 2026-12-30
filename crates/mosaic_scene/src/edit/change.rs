//! Changing the text of a field, together with the program.
//!
//! These are the rules of "Edit" in the specification: the user's action gives a new text, the program is told, and then
//! the field shows whatever the program wants. The caret stays as far from the end as it was in the new text, which is
//! right for programs that write everything in capitals or put spaces into numbers.

use std::borrow::Cow;
use std::ops::Range;

use mosaic_abi::{EventId, PropId};
use mosaic_text::unicode::{Graphemes, Props};

use crate::text::string;
use crate::{EventData, Host, Scene, Str};

use super::field::{
    Composing, InputNode, Rights, after_cluster, counted, editor, field, field_mut, given,
    line_break, prepare, rights, selection_changed, tell_selection,
};
use super::history::{Kind, Step, part, replaced};
use super::moves::Selection;
use super::told::told;
use super::{Asked, Back};

/// Text and what is selected in it.
struct Before {
    text: Str,
    selection: Selection,
    /// The part that text takes the place of, in characters: what is selected, or what was composed again.
    over: Range<usize>,
    /// The program knows of what was composed already.
    composed: bool,
}

/// A part of a text that an input method knows by its numbers.
fn known(text: &Str, (from, to): (u32, u32)) -> Range<usize> {
    let at = |place: u32| (place as usize).min(text.char_count());
    at(from.min(to))..at(from.max(to))
}

/// Text as it can be put into a field: with the right line breaks, and no longer than there is room.
fn fitting(text: &str, multiline: bool, room: usize) -> Cow<'_, str> {
    let clean = if !text.contains(line_break) {
        Cow::Borrowed(text)
    } else if multiline {
        Cow::Owned(text.replace("\r\n", "\n").replace(line_break, "\n"))
    } else {
        Cow::Owned(text.replace(line_break, ""))
    };
    if clean.len() <= room || clean.chars().count() <= room {
        return clean;
    }
    let mut graphemes = Graphemes::new();
    let mut end = 0;
    for (at, c) in clean.char_indices().take(room + 1) {
        if graphemes.starts_cluster(Props::of(c)) {
            end = at;
        }
    }
    Cow::Owned(clean[..end].into())
}

/// What is typed takes the place of a part of a text. The result is the new text, what was put into it, and the caret.
fn put(base: &Str, range: &Range<usize>, by: &str, rights: Rights) -> (Str, Str, Selection) {
    let kept = base.char_count() - range.len();
    let by: Str = fitting(by, rights.multiline, rights.most.saturating_sub(kept))
        .as_ref()
        .into();
    let new = replaced(base, range.start, range.end, &by);
    let caret = after_cluster(&new, range.start + by.char_count());
    (new, by, Selection::new(caret, caret))
}

/// The caret at a distance from the end of a text.
fn from_end(text: &Str, distance: usize) -> Selection {
    let at = after_cluster(text, text.char_count().saturating_sub(distance));
    Selection::new(at, at)
}

/// Tells the program about a new text and what is selected in it then, and gets the text it wants. `None` if the field is gone.
fn ask(
    scene: &mut Scene,
    ix: u32,
    new: &Str,
    after: Selection,
    host: &mut dyn Host,
) -> Option<Str> {
    let id = scene.nodes.id(ix);
    // What happened before comes first. It can change the text too.
    if scene.deliver(host) {
        if scene.nodes.find(id) != Some(ix) {
            return None;
        }
        prepare(scene, ix);
    }
    let input = field(scene, ix)?;
    if *new != input.value {
        let text = new.clone();
        let data = match input.given {
            Some(_) => EventData::Edited {
                text,
                selection: counted(new, input.secure, after),
            },
            None => EventData::Text(text),
        };
        if scene.nodes[ix].listens(EventId::Change) {
            host.event(scene, id, EventId::Change, &data);
            if scene.nodes.find(id) != Some(ix) {
                return None;
            }
        }
    }
    let value = string(&scene.value(ix, PropId::Value));
    let given = given(scene, ix);
    let input = field_mut(scene, ix)?;
    input.value = value.clone();
    input.given = given;
    Some(value)
}

/// If the program doesn't take a text, it hears again what was selected before.
fn tell_back(scene: &mut Scene, ix: u32, old: (&Str, Selection), new: (&Str, Selection)) {
    let Some(input) = field(scene, ix).filter(|input| input.given.is_some()) else {
        return;
    };
    let count = |(text, selection): (&Str, Selection)| counted(text, input.secure, selection);
    let (selection, told) = (count(old), count(new));
    let back = (selection != told).then(|| Back {
        text: old.0.clone(),
        selection,
        told,
    });
    let field = scene.nodes.id(ix);
    scene.edit.asked.push(Asked { field, back });
}

/// Shows what the program made of a change that would have given the text `new` with the caret of `after`.
fn show(scene: &mut Scene, ix: u32, value: &Str, new: Str, after: Selection) {
    let distance = new.char_count() - after.caret.index;
    let taken = *value == new;
    if let Some(editor) = editor(scene, ix) {
        editor.selection = if taken {
            after
        } else {
            from_end(value, distance)
        };
        editor.refused = (!taken).then_some((new, distance));
    }
    if let Some(input) = field_mut(scene, ix) {
        input.take_given();
    }
    scene.stale_text(ix);
    selection_changed(scene, ix);
}

/// Takes what is being composed out of a field. The result is what was there before.
fn before(scene: &mut Scene, ix: u32) -> Option<Before> {
    let input = field_mut(scene, ix)?;
    let selection = input.selection();
    let composing = input.editor.as_mut().and_then(|e| e.composing.take());
    Some(match composing {
        Some(composing) => Before {
            text: composing.base,
            selection: composing.before,
            over: composing.over,
            composed: true,
        },
        None => Before {
            text: input.value.clone(),
            selection,
            over: selection.range(),
            composed: false,
        },
    })
}

/// Replaces a part of a text, unless the user may not do that.
fn change(
    scene: &mut Scene,
    ix: u32,
    before: Before,
    range: Range<usize>,
    by: &str,
    kind: Kind,
    host: &mut dyn Host,
) {
    let Some(rights) = rights(scene, ix) else {
        return;
    };
    let (new, by, after) = put(&before.text, &range, by, rights);
    if !before.composed && field(scene, ix).is_some_and(|input| input.value == new) {
        // The same letters again, with the caret behind them.
        tell_selection(scene, ix, after);
    }
    let Some(value) = ask(scene, ix, &new, after, host) else {
        return;
    };
    let taken = value == new;
    scene.edit.handles.by_touch = false;
    if value == before.text && !taken {
        let old = (&before.text, before.selection);
        tell_back(scene, ix, old, (&new, after));
    }
    show(scene, ix, &value, new, after);
    if value == before.text {
        return;
    }
    let Some(editor) = editor(scene, ix) else {
        return;
    };
    let after = editor.selection;
    editor.history.add(if taken {
        // A word that a keyboard took in is no part of the step, as far as it is the same.
        let (over, by) = match told(&before.text, &value, &before.selection.range()) {
            Some((over, more)) if kind == Kind::Whole => (over, more.into()),
            _ => (range, by),
        };
        let removed = part(&before.text, over.start, over.end).into();
        Step::new(over.start, removed, by, before.selection, after, kind)
    } else {
        Step::between(&before.text, &value, before.selection, after, Kind::Whole)
    });
}

/// Text that was typed, pasted, or that an input method is done with.
pub(super) fn insert(scene: &mut Scene, ix: u32, text: &Str, host: &mut dyn Host) {
    prepare(scene, ix);
    let composed = field(scene, ix).is_some_and(InputNode::is_composing);
    if text.is_empty() && !composed {
        return;
    }
    if composed && rights(scene, ix).is_none() {
        return settle(scene, ix);
    }
    let Some(before) = before(scene, ix) else {
        return;
    };
    let single = text.chars().count() == 1 && !composed;
    let kind = if single { Kind::Typing } else { Kind::Whole };
    let range = before.over.clone();
    change(scene, ix, before, range, text, kind, host);
}

/// Text of an input method takes the place of a part of the text. What was being composed is forgotten.
pub(super) fn insert_over(
    scene: &mut Scene,
    ix: u32,
    over: (u32, u32),
    text: &Str,
    host: &mut dyn Host,
) {
    prepare(scene, ix);
    if rights(scene, ix).is_none() {
        return settle(scene, ix);
    }
    let Some(before) = before(scene, ix) else {
        return;
    };
    let range = known(&before.text, over);
    change(scene, ix, before, range, text, Kind::Whole, host);
}

/// Deletes a part of the text, in characters.
pub(super) fn delete(
    scene: &mut Scene,
    ix: u32,
    range: Range<usize>,
    single: bool,
    host: &mut dyn Host,
) {
    if range.is_empty() {
        return;
    }
    let Some(before) = before(scene, ix) else {
        return;
    };
    let kind = if single { Kind::Deleting } else { Kind::Whole };
    change(scene, ix, before, range, "", kind, host);
}

/// Another text takes the place of all of it.
pub(super) fn replace(scene: &mut Scene, ix: u32, text: &Str, host: &mut dyn Host) {
    prepare(scene, ix);
    settle(scene, ix);
    if let Some(before) = before(scene, ix) {
        let range = 0..before.text.char_count();
        change(scene, ix, before, range, text, Kind::Whole, host);
    }
}

/// Text that an input method is still working on. It stays on the screen as it is, whatever the program makes of it.
pub(super) fn compose(
    scene: &mut Scene,
    ix: u32,
    text: &Str,
    over: Option<(u32, u32)>,
    selection: Option<(u32, u32)>,
    host: &mut dyn Host,
) {
    prepare(scene, ix);
    let composes = field(scene, ix).is_some_and(InputNode::is_composing);
    let Some(rights) = rights(scene, ix) else {
        return settle(scene, ix);
    };
    if text.is_empty() && !composes {
        return;
    }
    let Some(Before {
        text: base,
        selection: before,
        ..
    }) = before(scene, ix)
    else {
        return;
    };
    if text.is_empty() {
        // As if it had never begun.
        if field(scene, ix).is_some_and(|input| input.value == base) {
            tell_selection(scene, ix, before);
        }
        if let Some(value) = ask(scene, ix, &base, before, host) {
            show(scene, ix, &value, base.clone(), before);
            if value != base
                && let Some(editor) = editor(scene, ix)
            {
                editor.history.clear();
            }
        }
        return;
    }
    // How long it may be only counts when it is done.
    let by = fitting(text, rights.multiline, usize::MAX);
    let over = over.map_or(before.range(), |over| known(&base, over));
    let count = by.chars().count();
    let shown = replaced(&base, over.start, over.end, &by);
    let at = |n: u32| over.start + (n as usize).min(count);
    let (from, to) = selection.unwrap_or((u32::MAX, u32::MAX));
    let selection = Selection::new(at(from), at(to));
    let range = over.start..over.start + count;
    let over_end = range.end;
    let Some(editor) = editor(scene, ix) else {
        return;
    };
    editor.selection = selection;
    editor.history.close();
    editor.composing = Some(Box::new(Composing {
        base,
        before,
        over,
        shown: shown.clone(),
        range,
    }));
    scene.edit.handles.by_touch = false;
    // The input method can have its caret in the middle. The program hears where the text ends. A word that is only composed again tells
    // nothing.
    let end = Selection::new(over_end, over_end);
    if ask(scene, ix, &shown, end, host).is_some() {
        scene.stale_text(ix);
        selection_changed(scene, ix);
    }
}

/// Ends composing with what is there, because the user does something else. The program hears of the text after this
/// input if it doesn't have it already.
pub(super) fn settle(scene: &mut Scene, ix: u32) {
    let rights = rights(scene, ix);
    let Some(input) = field_mut(scene, ix) else {
        return;
    };
    let value = input.value.clone();
    let Some(editor) = &mut input.editor else {
        return;
    };
    let Some(composing) = editor.composing.take() else {
        return;
    };
    let Composing {
        base,
        before,
        over,
        shown,
        range,
    } = *composing;
    let at = editor.selection;
    let (new, _, end) = match rights {
        Some(rights) => {
            let by = part(&shown, range.start, range.end);
            put(&base, &over, by, rights)
        }
        None => (value.clone(), Str::default(), from_end(&value, 0)),
    };
    // The caret can be in the middle of what was composed.
    let after = if new == shown { at } else { end };
    show(scene, ix, &value, new.clone(), after);
    if let Some(editor) = super::field::editor(scene, ix)
        && value != base
    {
        let step = Step::between(&base, &value, before, editor.selection, Kind::Whole);
        editor.history.add(step);
    }
    let Some(input) = field(scene, ix) else {
        return;
    };
    let Some(given) = input.given else {
        if new != value {
            scene.raise(ix, EventId::Change, EventData::Text(new));
        }
        return;
    };
    if new != value {
        let selection = counted(&new, input.secure, after);
        tell_back(scene, ix, (&base, before), (&new, after));
        let data = EventData::Edited {
            text: new,
            selection,
        };
        scene.raise(ix, EventId::Change, data);
    } else if given == counted(&new, input.secure, end) {
        // The program didn't want the caret elsewhere, so it is where the input method had it.
        tell_selection(scene, ix, after);
    }
}

/// Goes one step back or forward in what the user did. False if there is none.
pub(super) fn undo(scene: &mut Scene, ix: u32, undo: bool, host: &mut dyn Host) -> bool {
    if rights(scene, ix).is_none() {
        return false;
    }
    let Some(input) = field(scene, ix) else {
        return false;
    };
    let step = input.editor.as_ref().and_then(|e| e.history.next(undo));
    let Some(step) = step.cloned() else {
        return false;
    };
    let was = input.selection();
    let old = input.value.clone();
    let (new, after) = if undo {
        (step.undo(&old), step.before)
    } else {
        (step.redo(&old), step.after)
    };
    let Some(value) = ask(scene, ix, &new, after, host) else {
        return true;
    };
    let (taken, same) = (value == new, value == old);
    if same && !taken {
        tell_back(scene, ix, (&old, was), (&new, after));
    }
    show(scene, ix, &value, new, after);
    if let Some(editor) = editor(scene, ix) {
        if taken {
            editor.history.moved(undo);
        } else if !same {
            // The other steps are about texts that never were.
            editor.history.clear();
        }
    }
    true
}
