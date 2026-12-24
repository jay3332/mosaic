//! The text field with the focus, and what an input method does to it.

use std::cell::{Cell, RefCell};

use super::activity::Activity;
use super::input::editor;
use crate::event::Ime;
use crate::field::Field;
use crate::options::TextInput;

#[derive(Default)]
pub(super) struct Text {
    field: RefCell<Option<Field>>,
    /// The program is being told what the input method did, so what it says now is an answer to that.
    editing: Cell<bool>,
    /// A key was pressed that may have changed the text.
    typed: Cell<bool>,
    /// The user has touched the program since it asked for the keyboard.
    touched: Cell<bool>,
}

/// Where the caret goes after text was put in: from its end when positive, and from its start otherwise.
fn caret_after(start: usize, length: usize, caret: i32) -> usize {
    let distance = caret.unsigned_abs() as usize;
    if caret > 0 {
        start + length + (distance - 1)
    } else {
        start.saturating_sub(distance)
    }
}

impl Text {
    pub(super) fn read<R>(&self, f: impl FnOnce(&Field) -> R) -> Option<R> {
        self.field.borrow().as_ref().map(f)
    }

    pub(super) fn touched(&self) {
        self.touched.set(true);
    }

    pub(super) fn typed(&self) {
        self.typed.set(true);
    }

    /// Changes the field and tells the program.
    fn edit(&self, change: impl FnOnce(&mut Field) -> Vec<Ime>, tell: impl Fn(Ime)) {
        let events = self
            .field
            .borrow_mut()
            .as_mut()
            .map(change)
            .unwrap_or_default();
        let before = self.editing.replace(true);
        events.into_iter().for_each(tell);
        self.editing.set(before);
    }

    pub(super) fn commit(&self, text: &str, caret: i32, tell: impl Fn(Ime)) {
        let change = |field: &mut Field| {
            let start = field.marked().unwrap_or(field.selected()).start;
            let mut events = field.insert(text, None);
            if caret != 1 {
                let caret = caret_after(start, field.selected().end - start, caret);
                events.extend(field.select(caret..caret));
            }
            events
        };
        self.edit(change, tell);
    }

    pub(super) fn compose(&self, text: &str, caret: i32, tell: impl Fn(Ime)) {
        // It can't leave the composition.
        let length = text.encode_utf16().count();
        let caret = caret_after(0, length, caret).min(length);
        self.edit(|field| field.mark(text, caret..caret, None), tell);
    }

    pub(super) fn compose_range(&self, start: i32, end: i32, tell: impl Fn(Ime)) {
        self.edit(
            |field| field.mark_existing(start.max(0) as usize..end.max(0) as usize),
            tell,
        );
    }

    pub(super) fn finish(&self, tell: impl Fn(Ime)) {
        self.edit(Field::unmark, tell);
    }

    pub(super) fn delete_around(&self, before: i32, after: i32, tell: impl Fn(Ime)) {
        self.edit(
            |field| field.delete_around(before.max(0) as usize, after.max(0) as usize),
            tell,
        );
    }

    pub(super) fn select(&self, start: i32, end: i32, tell: impl Fn(Ime)) {
        let (start, end) = (start.max(0) as usize, end.max(0) as usize);
        self.edit(|field| field.select(start.min(end)..start.max(end)), tell);
    }

    /// The program has a field, or another state of it, or none. Returns what it has to hear.
    pub(super) fn set(
        &self,
        activity: &Activity,
        input: Option<TextInput>,
        scale: f32,
    ) -> Vec<Ime> {
        let typed = self.typed.take();
        let Some(input) = input else {
            if self.field.take().is_some() {
                activity.stop_field();
            }
            return Vec::new();
        };
        let caret = [
            input.caret.x * scale,
            input.caret.y * scale,
            input.caret.height * scale,
        ];
        let same = self.read(|f| editor(f.input()) == editor(&input));
        if same != Some(true) {
            let (kind, enter) = editor(&input);
            self.field.replace(Some(Field::new(input)));
            activity.start_field(kind, enter);
            activity.update_field(false, caret);
            activity.show_keyboard();
            self.touched.set(false);
            return Vec::new();
        }
        let mut events = Vec::new();
        let (mut text, mut moved) = (false, false);
        if let Some(field) = &mut *self.field.borrow_mut() {
            let (document, selected, place) =
                (field.document(), field.selected(), field.input().caret);
            field.update(input);
            text = field.document() != document;
            let elsewhere = text || field.selected() != selected;
            if elsewhere && field.is_composing() && !self.editing.get() {
                // The program goes on somewhere else, so what was being composed is over.
                events = field.discard();
                text = true;
            }
            moved = elsewhere || field.input().caret != place;
        }
        // Input methods notice what was typed or what they did themselves by the caret. Anything else they have to be told.
        let restart = text && !typed && !self.editing.get();
        if restart || moved {
            activity.update_field(restart, caret);
        }
        if self.touched.take() {
            activity.show_keyboard();
        }
        events
    }
}
