//! Input methods with `zwp_text_input_v3`.

use std::ops::Range;

use super::Wayland;
use super::ffi::{Arg, Connection, Incoming, Proxy};
use super::protocol::*;
use crate::event::{Event, Ime};
use crate::options::{Purpose, TextInput};
use crate::platform::Item;

/// The protocol's limit for the text around the caret, less a little.
const MAX_TEXT: usize = 3900;

/// What an input method did since the last `done`.
#[derive(Default)]
struct Pending {
    preedit: Option<(String, i32, i32)>,
    commit: Option<String>,
    /// Bytes to delete before and after the caret.
    delete: (usize, usize),
}

#[derive(Default)]
pub(super) struct Text {
    input: Option<Proxy>,
    /// The surface that the input method is with.
    entered: Option<Proxy>,
    /// What the server knows about the field.
    sent: Option<TextInput>,
    pending: Pending,
    composing: bool,
    /// The server says in characters instead of bytes where the caret of a composition ends. GNOME 46 does, which shows after the first longer one.
    counts_characters: bool,
    /// The last change came from the input method.
    answered: bool,
}

impl Text {
    pub(super) fn connect(&mut self, c: &Connection, manager: Proxy, seat: Proxy) {
        if self.input.is_none() {
            let args = [Arg::New, Arg::Object(seat)];
            let opcode = zwp_text_input_manager_v3::GET_TEXT_INPUT;
            self.input = Some(c.create(manager, opcode, &ZWP_TEXT_INPUT_V3, &args));
        }
    }

    pub(super) fn destroy(&mut self, c: &Connection) {
        if let Some(input) = self.input.take() {
            c.end(input, zwp_text_input_v3::DESTROY);
        }
        *self = Self::default();
    }

    /// Tells the server about the field that has the focus in the window it is with.
    fn update(&mut self, c: &Connection, field: Option<&TextInput>) {
        let Some(input) = self.input else { return };
        let Some(field) = field.filter(|_| self.entered.is_some()) else {
            if self.sent.take().is_some() && self.entered.is_some() {
                c.call(input, zwp_text_input_v3::DISABLE, &[]);
                c.call(input, zwp_text_input_v3::COMMIT, &[]);
            }
            self.composing = false;
            return;
        };
        if self.sent.as_ref() == Some(field) {
            return;
        }
        if self.sent.is_none() {
            c.call(input, zwp_text_input_v3::ENABLE, &[]);
        } else if !self.answered {
            const OTHER: u32 = 1;
            c.call(
                input,
                zwp_text_input_v3::SET_TEXT_CHANGE_CAUSE,
                &[Arg::Uint(OTHER)],
            );
        }
        self.answered = false;
        if field.purpose != Purpose::Password {
            let (part, cursor, anchor) = surrounding(field);
            // A zero byte would end it early, and offsets behind it would point outside.
            if !field.text[part.clone()].contains('\0')
                && let Ok(text) = std::ffi::CString::new(&field.text[part])
            {
                let args = [
                    Arg::Text(&text),
                    Arg::Int(cursor as i32),
                    Arg::Int(anchor as i32),
                ];
                c.call(input, zwp_text_input_v3::SET_SURROUNDING_TEXT, &args);
            }
        }
        let (hint, purpose) = content_type(field);
        let args = [Arg::Uint(hint), Arg::Uint(purpose)];
        c.call(input, zwp_text_input_v3::SET_CONTENT_TYPE, &args);
        let caret = field.caret;
        let args = [
            caret.x,
            caret.y,
            caret.width.max(1.0),
            caret.height.max(1.0),
        ]
        .map(|v| Arg::Int(v as i32));
        c.call(input, zwp_text_input_v3::SET_CURSOR_RECTANGLE, &args);
        c.call(input, zwp_text_input_v3::COMMIT, &[]);
        self.sent = Some(field.clone());
    }

    /// Everything since the last `done` as events, in the order that the protocol prescribes.
    fn finish(&mut self) -> Vec<Ime> {
        let pending = std::mem::take(&mut self.pending);
        let mut events = Vec::new();
        let delete = pending.delete != (0, 0);
        if pending.commit.is_some() || delete {
            let replace = self
                .sent
                .as_ref()
                .filter(|_| delete)
                .map(|field| deleted(field, pending.delete));
            events.push(Ime::Commit {
                text: pending.commit.unwrap_or_default(),
                replace,
            });
            self.composing = false;
        }
        match pending.preedit {
            Some((text, begin, end)) if !text.is_empty() => {
                let number = |i: i32| usize::try_from(i).ok();
                let at = |i: i32| number(i).filter(|&i| text.is_char_boundary(i));
                let mut ends = text.char_indices().map(|(i, _)| i).chain([text.len()]);
                let after = number(end).and_then(|n| ends.nth(n));
                self.counts_characters |= at(end).is_none() && after.is_some();
                let end = if self.counts_characters {
                    after
                } else {
                    at(end)
                };
                let cursor = at(begin).zip(end).map(|(a, b)| a.min(b)..a.max(b));
                events.push(Ime::Preedit {
                    text,
                    replace: None,
                    cursor,
                });
                self.composing = true;
            }
            _ if self.composing => {
                self.composing = false;
                events.push(Ime::Preedit {
                    replace: None,
                    text: String::new(),
                    cursor: None,
                });
            }
            _ => {}
        }
        self.answered |= !events.is_empty();
        events
    }
}

/// The part of a field's text to send, and in it the caret and the other end of the selection.
fn surrounding(field: &TextInput) -> (Range<usize>, usize, usize) {
    let text = &field.text;
    let selected = field.selected();
    let (anchor, caret) = if field.selection.0 <= field.selection.1 {
        (selected.start, selected.end)
    } else {
        (selected.end, selected.start)
    };
    let mut start = if text.len() <= MAX_TEXT {
        0
    } else {
        caret.saturating_sub(MAX_TEXT / 2)
    };
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let mut end = (start + MAX_TEXT).min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (start..end, caret - start, anchor.clamp(start, end) - start)
}

/// What to replace when an input method deletes this many bytes around the caret.
fn deleted(field: &TextInput, (before, after): (usize, usize)) -> Range<usize> {
    let selected = field.selected();
    let caret = if field.selection.0 <= field.selection.1 {
        selected.end
    } else {
        selected.start
    };
    let mut start = caret.saturating_sub(before).min(selected.start);
    let mut end = caret
        .saturating_add(after)
        .min(field.text.len())
        .max(selected.end);
    while !field.text.is_char_boundary(start) {
        start -= 1;
    }
    while !field.text.is_char_boundary(end) {
        end += 1;
    }
    start..end
}

/// Hints and purpose as numbers of the protocol.
fn content_type(field: &TextInput) -> (u32, u32) {
    const COMPLETION: u32 = 0x1;
    const SPELLCHECK: u32 = 0x2;
    const HIDDEN: u32 = 0x40;
    const SENSITIVE: u32 = 0x80;
    const MULTILINE: u32 = 0x200;
    let (hint, purpose) = match field.purpose {
        Purpose::Text => (COMPLETION | SPELLCHECK, 0),
        Purpose::Search => (COMPLETION, 0),
        Purpose::Number => (0, 2),
        Purpose::Decimal => (0, 3),
        Purpose::Phone => (0, 4),
        Purpose::Url => (0, 5),
        Purpose::Email => (0, 6),
        Purpose::Name | Purpose::GivenName | Purpose::FamilyName | Purpose::CardName => {
            (COMPLETION, 7)
        }
        Purpose::Organization
        | Purpose::Street
        | Purpose::City
        | Purpose::Region
        | Purpose::Country => (COMPLETION, 0),
        Purpose::Username | Purpose::PostalCode => (0, 0),
        Purpose::CardExpiry => (SENSITIVE, 0),
        Purpose::Password => (HIDDEN | SENSITIVE, 8),
        Purpose::OneTimeCode | Purpose::CardCode => (SENSITIVE, 9),
        Purpose::CardNumber => (SENSITIVE, 2),
    };
    (hint | if field.multiline { MULTILINE } else { 0 }, purpose)
}

impl Wayland {
    pub(super) fn update_text_input(&mut self) {
        let entered = self.text.entered;
        let field = self.windows.iter().find(|w| Some(w.surface) == entered);
        self.text
            .update(&self.c, field.and_then(|w| w.text_input.as_ref()));
    }

    pub(super) fn on_text_input(&mut self, e: &Incoming) {
        let text = &mut self.text;
        if text.input != Some(e.object) {
            return;
        }
        let pending = &mut text.pending;
        match e.opcode {
            zwp_text_input_v3::ON_ENTER => {
                text.entered = e.object(0);
                text.sent = None;
                self.update_text_input();
            }
            zwp_text_input_v3::ON_LEAVE => {
                let composing = text.composing;
                // The server has turned it off by itself, but wants to hear it.
                self.text.update(&self.c, None);
                self.text.pending = Pending::default();
                if composing
                    && let Some(w) = self.windows.iter().find(|w| Some(w.surface) == e.object(0))
                {
                    self.common.event(w.id, super::input::no_preedit());
                }
                self.text.entered = None;
            }
            zwp_text_input_v3::ON_PREEDIT_STRING => {
                let text = e.text(0).unwrap_or_default().to_owned();
                pending.preedit = Some((text, e.int(1), e.int(2)));
            }
            zwp_text_input_v3::ON_COMMIT_STRING => pending.commit = e.text(0).map(str::to_owned),
            zwp_text_input_v3::ON_DELETE_SURROUNDING_TEXT => {
                pending.delete = (e.uint(0) as usize, e.uint(1) as usize);
            }
            zwp_text_input_v3::ON_DONE => {
                let events = text.finish();
                if let Some(w) = self
                    .windows
                    .iter()
                    .find(|w| Some(w.surface) == self.text.entered)
                {
                    let events = events.into_iter().map(|e| Item::Event(w.id, Event::Ime(e)));
                    self.common.queue.extend(events);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(text: &str, selection: (usize, usize)) -> TextInput {
        TextInput {
            text: text.into(),
            selection,
            ..TextInput::default()
        }
    }

    #[test]
    fn long_texts_are_cut_around_the_caret() {
        assert_eq!(surrounding(&field("häb", (4, 1))), (0..4, 1, 4));
        let long = "ä".repeat(10_000);
        let (part, caret, anchor) = surrounding(&field(&long, (0, 10_000)));
        assert!(part.len() <= MAX_TEXT && part.len() > MAX_TEXT - 4);
        assert_eq!(part.start + caret, 10_000);
        assert_eq!(anchor, 0);
        assert!(long.is_char_boundary(part.start) && long.is_char_boundary(part.end));
        let (part, caret, _) = surrounding(&field(&long, (20_000, 20_000)));
        assert_eq!((part.end, part.start + caret), (20_000, 20_000));
    }

    #[test]
    fn deleting_around_the_caret_replaces_a_range() {
        assert_eq!(deleted(&field("hello", (3, 3)), (2, 1)), 1..4);
        assert_eq!(deleted(&field("hello", (1, 3)), (0, 1)), 1..4);
        assert_eq!(deleted(&field("ä", (2, 2)), (1, 9)), 0..2);
    }

    #[test]
    fn events_follow_the_order_of_the_protocol() {
        let mut t = Text {
            sent: Some(field("ab", (2, 2))),
            ..Text::default()
        };
        t.pending.preedit = Some(("ni".into(), 2, 2));
        let preedit = |text: &str, cursor| Ime::Preedit {
            replace: None,
            text: text.into(),
            cursor,
        };
        assert_eq!(t.finish(), [preedit("ni", Some(2..2))]);
        t.pending.commit = Some("你".into());
        t.pending.delete = (1, 0);
        t.pending.preedit = Some(("h".into(), -1, -1));
        let commit = Ime::Commit {
            text: "你".into(),
            replace: Some(1..2),
        };
        assert_eq!(t.finish(), [commit, preedit("h", None)]);
        // Nothing new means that the composition is over.
        assert_eq!(t.finish(), [preedit("", None)]);
        assert_eq!(t.finish(), []);
        // The words of a sentence, as they come from a server that counts right, and from GNOME.
        for (preedits, right) in [
            ([("に", 3, 3), ("にほん", 3, 9)], 3..9),
            ([("に", 3, 1), ("にほん", 3, 3)], 3..9),
            ([("に", 3, 1), ("にほん", 9, 3)], 9..9),
        ] {
            let mut t = Text::default();
            let [first, second] = preedits.map(|(text, begin, end)| {
                t.pending.preedit = Some((text.into(), begin, end));
                t.finish()
            });
            assert_eq!(first, [preedit("に", Some(3..3))]);
            assert_eq!(second, [preedit("にほん", Some(right))]);
        }
    }
}
