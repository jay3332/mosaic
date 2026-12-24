//! A text field as the text systems of Apple and Android see it.
//!
//! They count in units of UTF-16, treat the text being composed as part of the content, and ask for the content right after they changed it. The
//! program counts in bytes, keeps the composition apart, and may answer later. So changes are made here at once, and told to the program; what it
//! says later is right.

use std::ops::Range;

use crate::event::Ime;
use crate::options::TextInput;

/// Text being composed.
#[derive(Clone, Debug, PartialEq)]
struct Marked {
    text: String,
    /// The caret or the part being converted, in bytes.
    cursor: Range<usize>,
}

/// The field with the focus.
#[derive(Clone, Debug)]
pub(crate) struct Field {
    /// What the program says, and what has happened to it since.
    input: TextInput,
    /// Takes the place of the selection.
    marked: Option<Marked>,
}

/// The number of units in a text.
fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The byte at which a unit is, at most the end. The second half of a character counts as its start.
fn byte_at(text: &str, unit: usize) -> usize {
    let mut left = unit;
    for (i, c) in text.char_indices() {
        if left < c.len_utf16() {
            return i;
        }
        left -= c.len_utf16();
    }
    text.len()
}

impl Field {
    pub(crate) fn new(input: TextInput) -> Self {
        Self {
            input,
            marked: None,
        }
    }

    pub(crate) fn input(&self) -> &TextInput {
        &self.input
    }

    /// The program has something new to say. True when the text or the selection isn't what was expected here.
    pub(crate) fn update(&mut self, input: TextInput) -> bool {
        let surprise = self.input.text != input.text || self.input.selected() != input.selected();
        self.input = input;
        surprise
    }

    /// The whole text, with what is being composed.
    pub(crate) fn document(&self) -> String {
        let Some(marked) = &self.marked else {
            return self.input.text.clone();
        };
        let selected = self.input.selected();
        [
            &self.input.text[..selected.start],
            &marked.text,
            &self.input.text[selected.end..],
        ]
        .concat()
    }

    /// How long it is, in units.
    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    pub(crate) fn len(&self) -> usize {
        units(&self.document())
    }

    /// Whether something is being composed.
    pub(crate) fn is_composing(&self) -> bool {
        self.marked.is_some()
    }

    /// Where in the document the composition is, in units.
    pub(crate) fn marked(&self) -> Option<Range<usize>> {
        let marked = self.marked.as_ref()?;
        let start = units(&self.input.text[..self.input.selected().start]);
        Some(start..start + units(&marked.text))
    }

    /// The selection in the document, in units.
    pub(crate) fn selected(&self) -> Range<usize> {
        let selected = self.input.selected();
        let start = units(&self.input.text[..selected.start]);
        match &self.marked {
            Some(m) => {
                start + units(&m.text[..m.cursor.start])..start + units(&m.text[..m.cursor.end])
            }
            None => start..start + units(&self.input.text[selected]),
        }
    }

    /// A part of the document, and the units it really has: whole characters that exist.
    pub(crate) fn text(&self, range: Range<usize>) -> (String, Range<usize>) {
        let document = self.document();
        let start = byte_at(&document, range.start);
        let end = byte_at(&document, range.end).max(start);
        let first = units(&document[..start]);
        let part = &document[start..end];
        (part.to_owned(), first..first + units(part))
    }

    /// A place in the document as a byte in the text without the composition.
    fn place(&self, unit: usize) -> usize {
        let selected = self.input.selected();
        let Some(marked) = self.marked() else {
            return byte_at(&self.input.text, unit);
        };
        if unit <= marked.start {
            byte_at(&self.input.text, unit)
        } else if unit <= marked.end {
            selected.start
        } else {
            selected.end + byte_at(&self.input.text[selected.end..], unit - marked.end)
        }
    }

    /// A range in the document as bytes in the text without the composition.
    fn range(&self, range: Range<usize>) -> Range<usize> {
        let (start, mut end) = (self.place(range.start), self.place(range.end));
        // What the composition replaces goes with it.
        if self
            .marked()
            .is_some_and(|m| range.start <= m.start && range.end >= m.end)
        {
            end = end.max(self.input.selected().end);
        }
        start..end.max(start)
    }

    /// Replaces a part of the text. The caret is after it.
    fn replace(&mut self, range: Range<usize>, text: &str) -> Ime {
        let replace = (range != self.input.selected()).then(|| range.clone());
        let caret = range.start + text.len();
        self.input.text.replace_range(range, text);
        self.input.selection = (caret, caret);
        Ime::Commit {
            text: text.to_owned(),
            replace,
        }
    }

    /// Puts text in: at the selection or the composition, or instead of a part of the document.
    pub(crate) fn insert(&mut self, text: &str, instead: Option<Range<usize>>) -> Vec<Ime> {
        let range = instead.map_or_else(|| self.input.selected(), |r| self.range(r));
        self.marked = None;
        vec![self.replace(range, text)]
    }

    /// Shows text that is being composed, instead of what was being composed or of a part of the document. The cursor is in the units of the new
    /// text.
    pub(crate) fn mark(
        &mut self,
        text: &str,
        cursor: Range<usize>,
        instead: Option<Range<usize>>,
    ) -> Vec<Ime> {
        let mut events = Vec::new();
        if let Some(range) = instead
            .map(|r| self.range(r))
            .filter(|r| *r != self.input.selected())
        {
            // Taken out of the content first.
            events.push(self.replace(range, ""));
        }
        let cursor =
            byte_at(text, cursor.start)..byte_at(text, cursor.end).max(byte_at(text, cursor.start));
        let was = self.marked.take();
        if !text.is_empty() {
            self.marked = Some(Marked {
                text: text.to_owned(),
                cursor: cursor.clone(),
            });
        }
        if was.is_some() || !text.is_empty() {
            events.push(Ime::Preedit {
                text: text.to_owned(),
                cursor: (!text.is_empty()).then_some(cursor),
            });
        }
        events
    }

    /// Makes a part of the document the composition, without changing it.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn mark_existing(&mut self, range: Range<usize>) -> Vec<Ime> {
        if self.marked().is_some_and(|m| m == range) {
            return Vec::new();
        }
        let mut events = self.unmark();
        let (text, range) = self.text(range);
        if !text.is_empty() {
            // The caret stays where it is if that is in there.
            let end = range.end - range.start;
            let selected = self.selected();
            let inside = selected.start >= range.start && selected.end <= range.end;
            let cursor = if inside {
                selected.start - range.start..selected.end - range.start
            } else {
                end..end
            };
            events.extend(self.mark(&text, cursor, Some(range)));
        }
        events
    }

    /// Accepts the composition as it is.
    pub(crate) fn unmark(&mut self) -> Vec<Ime> {
        match self.marked.take() {
            Some(marked) => vec![self.replace(self.input.selected(), &marked.text)],
            None => Vec::new(),
        }
    }

    /// Forgets the composition.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn discard(&mut self) -> Vec<Ime> {
        self.mark("", 0..0, None)
    }

    /// Moves the selection.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) fn select(&mut self, range: Range<usize>) -> Vec<Ime> {
        if let Some(marked) = self.marked()
            && range.start >= marked.start
            && range.end <= marked.end
            && let Some(m) = &mut self.marked
        {
            // Inside the composition.
            let (start, end) = (range.start - marked.start, range.end - marked.start);
            m.cursor = byte_at(&m.text, start)..byte_at(&m.text, end);
            let cursor = Some(m.cursor.clone());
            return vec![Ime::Preedit {
                text: m.text.clone(),
                cursor,
            }];
        }
        let mut events = self.unmark();
        let range = self.range(range);
        if range != self.input.selected() {
            self.input.selection = (range.start, range.end);
            events.push(Ime::Select(range));
        }
        events
    }

    /// Deletes units before and after the selection, or before and after the composition.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn delete_around(&mut self, before: usize, after: usize) -> Vec<Ime> {
        let mut selected = self.input.selected();
        let mut events = Vec::new();
        let tail = selected.end..selected.end + byte_at(&self.input.text[selected.end..], after);
        let start = units(&self.input.text[..selected.start]).saturating_sub(before);
        let head = byte_at(&self.input.text, start)..selected.start;
        for (range, moves) in [(tail, false), (head, true)] {
            if range.is_empty() {
                continue;
            }
            self.input.text.replace_range(range.clone(), "");
            if moves {
                selected = selected.start - range.len()..selected.end - range.len();
            }
            events.push(Ime::Commit {
                text: String::new(),
                replace: Some(range),
            });
            self.input.selection = (selected.start, selected.end);
            // The program has put the caret where it deleted.
            events.push(Ime::Select(selected.clone()));
        }
        // To the program the composition ended, too.
        if let Some(m) = self.marked.clone().filter(|_| !events.is_empty()) {
            events.push(Ime::Preedit {
                text: m.text,
                cursor: Some(m.cursor),
            });
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program that does what the events say, so that both can be compared.
    struct Program {
        text: String,
        selection: Range<usize>,
        preedit: Option<String>,
    }

    impl Program {
        fn hear(&mut self, events: Vec<Ime>) {
            for event in events {
                match event {
                    Ime::Commit { text, replace } => {
                        let range = replace.unwrap_or(self.selection.clone());
                        self.text.replace_range(range.clone(), &text);
                        let caret = range.start + text.len();
                        self.selection = caret..caret;
                        self.preedit = None;
                    }
                    Ime::Preedit { text, cursor } => {
                        assert_eq!(cursor.is_none(), text.is_empty());
                        assert!(cursor.is_none_or(|c| text.get(c).is_some()));
                        self.preedit = (!text.is_empty()).then_some(text);
                    }
                    Ime::Select(range) => self.selection = range,
                }
            }
        }

        fn agrees(&self, field: &Field) {
            assert_eq!(self.text, field.input.text);
            assert_eq!(self.selection, field.input.selected());
            assert_eq!(self.preedit, field.marked.as_ref().map(|m| m.text.clone()));
        }
    }

    fn start(text: &str, selection: (usize, usize)) -> (Field, Program) {
        let input = TextInput {
            text: text.into(),
            selection,
            ..TextInput::default()
        };
        let selection = input.selected();
        let program = Program {
            text: text.into(),
            selection,
            preedit: None,
        };
        (Field::new(input), program)
    }

    #[test]
    fn units_and_bytes() {
        let text = "aä😀b";
        assert_eq!(units(text), 5);
        let bytes: Vec<_> = (0..7).map(|u| byte_at(text, u)).collect();
        assert_eq!(bytes, [0, 1, 3, 3, 7, 8, 8]);
        let (field, _) = start(text, (3, 7));
        assert_eq!(field.selected(), 2..4);
        assert_eq!(field.text(1..3), ("ä".into(), 1..2));
        assert_eq!(field.text(4..99), ("b".into(), 4..5));
    }

    #[test]
    fn composing_replaces_the_selection() {
        let (mut f, mut p) = start("one two", (4, 7));
        p.hear(f.mark("に", 1..1, None));
        p.agrees(&f);
        assert_eq!(
            (f.document().as_str(), f.marked(), f.selected()),
            ("one に", Some(4..5), 5..5)
        );
        p.hear(f.mark("にほ", 0..2, None));
        assert_eq!((f.len(), f.marked(), f.selected()), (6, Some(4..6), 4..6));
        p.hear(f.insert("日本", None));
        p.agrees(&f);
        assert_eq!((f.document().as_str(), f.selected()), ("one 日本", 6..6));
        assert!(!f.is_composing());
    }

    #[test]
    fn an_accent_for_the_letter_before() {
        // Holding a key and choosing one replaces the letter that was typed first.
        let (mut f, mut p) = start("cafe", (4, 4));
        let events = f.insert("é", Some(3..4));
        assert_eq!(
            events,
            [Ime::Commit {
                text: "é".into(),
                replace: Some(3..4)
            }]
        );
        p.hear(events);
        p.agrees(&f);
        assert_eq!(f.document(), "café");
    }

    #[test]
    fn a_word_that_is_there_becomes_the_composition() {
        let (mut f, mut p) = start("say helo now", (12, 12));
        p.hear(f.mark_existing(4..8));
        p.agrees(&f);
        assert_eq!(
            (f.document().as_str(), f.marked()),
            ("say helo now", Some(4..8))
        );
        assert!(f.mark_existing(4..8).is_empty());
        p.hear(f.mark("hello", 5..5, None));
        p.hear(f.unmark());
        p.agrees(&f);
        assert_eq!(
            (f.document().as_str(), f.selected()),
            ("say hello now", 9..9)
        );
        // The caret is in the middle of the word.
        let (mut f, mut p) = start("say helo now", (6, 6));
        p.hear(f.mark_existing(4..8));
        p.agrees(&f);
        assert_eq!(
            (f.document().as_str(), f.selected()),
            ("say helo now", 6..6)
        );
    }

    #[test]
    fn deleting_around_keeps_the_rest() {
        let (mut f, mut p) = start("ab😀cd", (6, 6));
        p.hear(f.delete_around(2, 1));
        p.agrees(&f);
        assert_eq!((f.document().as_str(), f.selected()), ("abd", 2..2));
        p.hear(f.mark("x", 1..1, None));
        p.hear(f.delete_around(1, 1));
        p.agrees(&f);
        assert_eq!((f.document().as_str(), f.marked()), ("ax", Some(1..2)));
        // A selection is kept.
        let (mut f, mut p) = start("abcd", (1, 3));
        p.hear(f.delete_around(5, 5));
        p.agrees(&f);
        assert_eq!((f.document().as_str(), f.selected()), ("bc", 0..2));
    }

    #[test]
    fn selections_inside_and_outside_of_the_composition() {
        let (mut f, mut p) = start("ab", (1, 1));
        p.hear(f.mark("xyz", 3..3, None));
        p.hear(f.select(2..2));
        p.agrees(&f);
        assert_eq!((f.selected(), f.marked()), (2..2, Some(1..4)));
        p.hear(f.select(0..1));
        p.agrees(&f);
        assert_eq!(
            (f.document().as_str(), f.selected(), f.marked()),
            ("axyzb", 0..1, None)
        );
        assert!(f.select(0..1).is_empty());
        // Replacing all of it, with the composition.
        p.hear(f.mark("q", 1..1, None));
        p.hear(f.insert("new", Some(0..99)));
        p.agrees(&f);
        assert_eq!(f.document(), "new");
    }

    #[test]
    fn giving_up() {
        let (mut f, mut p) = start("ab", (1, 1));
        assert!(f.discard().is_empty() && f.unmark().is_empty());
        p.hear(f.mark("x", 1..1, None));
        p.hear(f.discard());
        p.agrees(&f);
        assert_eq!(f.document(), "ab");
        let same = f.input().clone();
        assert!(!f.update(same));
        assert!(f.update(TextInput::default()));
    }
}
