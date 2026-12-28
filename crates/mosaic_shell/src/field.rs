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
    /// The part of the text that it takes the place of, in bytes: the selection, or a word that was there and is composed again.
    over: Range<usize>,
    /// It took in such a word. If nothing is left of that, it was deleted, and not given up.
    is_taken: bool,
}

/// The field with the focus.
#[derive(Clone, Debug)]
pub(crate) struct Field {
    /// What the program says, and what has happened to it since. The text is without the composition.
    input: TextInput,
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

/// The last place at or before a byte where a character starts.
fn floor_boundary(text: &str, byte: usize) -> usize {
    let mut at = byte.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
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
        let was_selected = self.input.selected();
        let other_text = self.input.text != input.text;
        let surprise = other_text || was_selected != input.selected();
        self.input = input;
        if let Some(marked) = &mut self.marked {
            if marked.over == was_selected {
                marked.over = self.input.selected();
            } else if other_text {
                // The word can be anywhere now.
                let floor = |at| floor_boundary(&self.input.text, at);
                marked.over = floor(marked.over.start)..floor(marked.over.end);
            }
        }
        surprise
    }

    /// The part of the text that new text takes the place of, in bytes.
    fn target(&self) -> Range<usize> {
        match &self.marked {
            Some(marked) => marked.over.clone(),
            None => self.input.selected(),
        }
    }

    /// The whole text, with what is being composed.
    pub(crate) fn document(&self) -> String {
        let Some(marked) = &self.marked else {
            return self.input.text.clone();
        };
        [
            &self.input.text[..marked.over.start],
            &marked.text,
            &self.input.text[marked.over.end..],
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
        let start = units(&self.input.text[..marked.over.start]);
        Some(start..start + units(&marked.text))
    }

    /// The selection in the document, in units.
    pub(crate) fn selected(&self) -> Range<usize> {
        let target = self.target();
        let start = units(&self.input.text[..target.start]);
        match &self.marked {
            Some(m) => {
                start + units(&m.text[..m.cursor.start])..start + units(&m.text[..m.cursor.end])
            }
            None => start..start + units(&self.input.text[target]),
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
        let Some(marked) = self.marked() else {
            return byte_at(&self.input.text, unit);
        };
        let over = self.target();
        if unit <= marked.start {
            byte_at(&self.input.text, unit)
        } else if unit <= marked.end {
            over.start
        } else {
            over.end + byte_at(&self.input.text[over.end..], unit - marked.end)
        }
    }

    /// A range in the document as bytes in the text without the composition. The composition has to be all in it, or not to be there.
    fn range(&self, range: Range<usize>) -> Range<usize> {
        let (start, mut end) = (self.place(range.start), self.place(range.end));
        if self.is_composing() {
            // What the composition replaces goes with it.
            end = end.max(self.target().end);
        }
        start..end.max(start)
    }

    /// A range in the document as bytes in the text without the composition. If the composition isn't all in it, it is accepted first.
    fn range_without_marked(&mut self, range: Range<usize>) -> (Vec<Ime>, Range<usize>) {
        let is_inside = |m: Range<usize>| range.start <= m.start && range.end >= m.end;
        let events = match self.marked().is_none_or(is_inside) {
            true => Vec::new(),
            false => self.unmark(),
        };
        (events, self.range(range))
    }

    /// Replaces a part of the text, which ends the composition. The caret is after it.
    fn replace(&mut self, range: Range<usize>, text: &str) -> Ime {
        let replace = (range != self.target()).then(|| range.clone());
        let caret = range.start + text.len();
        self.input.text.replace_range(range, text);
        self.input.selection = (caret, caret);
        self.marked = None;
        Ime::Commit {
            text: text.to_owned(),
            replace,
        }
    }

    /// Puts text in: at the selection or the composition, or instead of a part of the document.
    pub(crate) fn insert(&mut self, text: &str, instead: Option<Range<usize>>) -> Vec<Ime> {
        let (mut events, range) = match instead {
            Some(range) => self.range_without_marked(range),
            None => (Vec::new(), self.target()),
        };
        events.push(self.replace(range, text));
        events
    }

    /// Shows text that is being composed, instead of what was being composed or of a part of the document. The cursor is in the units of the new
    /// text.
    pub(crate) fn mark(
        &mut self,
        text: &str,
        cursor: Range<usize>,
        instead: Option<Range<usize>>,
    ) -> Vec<Ime> {
        let (mut events, over, is_taken) = match instead {
            Some(range) => {
                let (events, over) = self.range_without_marked(range);
                let is_new = over != self.target();
                let is_taken = match &self.marked {
                    Some(marked) => is_new || marked.is_taken,
                    None => is_new,
                };
                (events, over, is_taken)
            }
            None => {
                let is_taken = self.marked.as_ref().is_some_and(|m| m.is_taken);
                (Vec::new(), self.target(), is_taken)
            }
        };
        events.extend(self.compose(text, cursor, over, is_taken));
        events
    }

    /// Shows text that is being composed instead of a part of the text.
    fn compose(
        &mut self,
        text: &str,
        cursor: Range<usize>,
        over: Range<usize>,
        is_taken: bool,
    ) -> Option<Ime> {
        if !text.is_empty() {
            let start = byte_at(text, cursor.start);
            self.marked = Some(Marked {
                text: text.to_owned(),
                cursor: start..byte_at(text, cursor.end).max(start),
                over,
                is_taken,
            });
            return self.preedit();
        }
        if is_taken && !over.is_empty() {
            return Some(self.replace(over, ""));
        }
        self.marked.take().map(|_| Ime::Preedit {
            text: String::new(),
            replace: None,
            cursor: None,
        })
    }

    /// The composition, as the program has to hear of it.
    fn preedit(&self) -> Option<Ime> {
        self.marked.as_ref().map(|marked| Ime::Preedit {
            text: marked.text.clone(),
            replace: (marked.over != self.input.selected()).then(|| marked.over.clone()),
            cursor: Some(marked.cursor.clone()),
        })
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
            let over = self.range(range);
            events.extend(self.compose(&text, cursor, over, true));
        }
        events
    }

    /// Accepts the composition as it is.
    pub(crate) fn unmark(&mut self) -> Vec<Ime> {
        let Some(marked) = self.marked.clone() else {
            return Vec::new();
        };
        let mut events = vec![self.replace(marked.over.clone(), &marked.text)];
        if marked.is_taken {
            // The caret is where it was in the word.
            let at = |place| marked.over.start + place;
            events.extend(self.move_to(at(marked.cursor.start)..at(marked.cursor.end)));
        }
        events
    }

    /// Forgets the composition. A word that it took in is there again.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn discard(&mut self) -> Vec<Ime> {
        let over = self.target();
        self.compose("", 0..0, over, false).into_iter().collect()
    }

    /// Selects a part of the text, in bytes.
    fn move_to(&mut self, range: Range<usize>) -> Option<Ime> {
        (range != self.input.selected()).then(|| {
            self.input.selection = (range.start, range.end);
            Ime::Select(range)
        })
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
            return self.preedit().into_iter().collect();
        }
        let mut events = self.unmark();
        let range = self.range(range);
        events.extend(self.move_to(range));
        events
    }

    /// Deletes units before and after the selection, or before and after the composition.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn delete_around(&mut self, before: usize, after: usize) -> Vec<Ime> {
        let around = self.target();
        let mut events = Vec::new();
        let tail = around.end..around.end + byte_at(&self.input.text[around.end..], after);
        let start = units(&self.input.text[..around.start]).saturating_sub(before);
        let head = byte_at(&self.input.text, start)..around.start;
        for range in [tail, head] {
            if range.is_empty() {
                continue;
            }
            let moved = |place: usize| match place {
                p if p <= range.start => p,
                p => p.max(range.end) - range.len(),
            };
            let moved = |r: Range<usize>| moved(r.start)..moved(r.end);
            let selected = moved(self.input.selected());
            self.input.text.replace_range(range.clone(), "");
            self.input.selection = (selected.start, selected.end);
            if let Some(marked) = &mut self.marked {
                marked.over = moved(marked.over.clone());
            }
            events.push(Ime::Commit {
                text: String::new(),
                replace: Some(range.clone()),
            });
            // The program has put the caret where it deleted.
            events.push(Ime::Select(selected));
        }
        if !events.is_empty() {
            // To the program the composition ended, too.
            events.extend(self.preedit());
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
        /// What is composed, and the part of the text that it is shown for.
        preedit: Option<(String, Range<usize>)>,
    }

    impl Program {
        fn hear(&mut self, events: Vec<Ime>) {
            for event in events {
                match event {
                    Ime::Commit { text, replace } => {
                        let composed = self.preedit.take().map(|(_, over)| over);
                        let usual = composed.unwrap_or(self.selection.clone());
                        assert_ne!(replace, Some(usual.clone()), "said without need");
                        let range = replace.unwrap_or(usual);
                        self.text.replace_range(range.clone(), &text);
                        let caret = range.start + text.len();
                        self.selection = caret..caret;
                    }
                    Ime::Preedit {
                        text,
                        cursor,
                        replace,
                    } => {
                        assert_eq!(cursor.is_none(), text.is_empty());
                        assert!(cursor.is_none_or(|c| text.get(c).is_some()));
                        let over = replace.unwrap_or(self.selection.clone());
                        self.preedit = (!text.is_empty()).then_some((text, over));
                    }
                    Ime::Select(range) => self.selection = range,
                }
            }
        }

        fn agrees(&self, field: &Field) {
            assert_eq!(self.text, field.input.text);
            assert_eq!(self.selection, field.input.selected());
            let marked = field.marked.as_ref();
            let marked = marked.map(|m| (m.text.clone(), m.over.clone()));
            assert_eq!(self.preedit, marked);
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
    fn a_word_that_is_composed_again_stays_until_the_end() {
        // Nothing is deleted when a keyboard takes the word in.
        let (mut f, mut p) = start("say helo now", (6, 6));
        let events = f.mark_existing(4..8);
        let taken = Ime::Preedit {
            text: "helo".into(),
            cursor: Some(2..2),
            replace: Some(4..8),
        };
        assert_eq!(events, [taken]);
        p.hear(events);
        // It touched the word, no more.
        p.hear(f.unmark());
        p.agrees(&f);
        assert_eq!(
            (f.input.text.as_str(), f.selected()),
            ("say helo now", 6..6)
        );
        // Given up, and the word is there again. The caret too.
        p.hear(f.mark_existing(4..8));
        p.hear(f.mark("hello", 5..5, None));
        assert_eq!(f.document(), "say hello now");
        p.hear(f.discard());
        p.agrees(&f);
        assert_eq!(
            (f.document().as_str(), f.selected()),
            ("say helo now", 6..6)
        );
        // Corrected.
        p.hear(f.mark_existing(4..8));
        p.hear(f.insert("hello", None));
        p.agrees(&f);
        assert_eq!(
            (f.document().as_str(), f.selected()),
            ("say hello now", 9..9)
        );
        // Deleted.
        p.hear(f.mark_existing(4..9));
        let events = f.mark("", 0..0, None);
        let gone = Ime::Commit {
            text: String::new(),
            replace: None,
        };
        assert_eq!(events, [gone]);
        p.hear(events);
        p.agrees(&f);
        assert_eq!((f.document().as_str(), f.selected()), ("say  now", 4..4));
        // Another part than the one that is composed: that one is accepted first.
        p.hear(f.mark("so", 2..2, None));
        p.hear(f.mark("we", 2..2, Some(0..3)));
        p.agrees(&f);
        assert_eq!(
            (f.document().as_str(), f.marked()),
            ("we so now", Some(0..2))
        );
    }

    #[test]
    fn the_program_says_something_else_meanwhile() {
        let (mut f, _) = start("say helo now", (8, 8));
        f.mark_existing(4..8);
        // The answer to what it heard.
        let same = f.input().clone();
        assert!(!f.update(same));
        assert_eq!(f.marked(), Some(4..8));
        // A shorter text, in which a character is where the word began.
        let other = TextInput {
            text: "say ä".into(),
            selection: (0, 0),
            ..TextInput::default()
        };
        assert!(f.update(other));
        assert_eq!(f.document(), "say helo");
        f.discard();
        assert_eq!(f.document(), "say ä");
    }

    /// What Android does with its own copy of the text: one text, a selection in it, and a part that is being composed.
    #[test]
    fn random_changes_are_those_of_an_editor() {
        let state = std::cell::Cell::new(7u64);
        let random = |below: usize| {
            let next = state.get().wrapping_mul(6_364_136_223_846_793_005);
            state.set(next.wrapping_add(1_442_695_040_888_963_407));
            (state.get() >> 33) as usize % below
        };
        let words = ["a", "é", "日本", "x😀", "word "];
        for _ in 0..3000 {
            let (mut f, mut p) = start("on 😀 the", (3, 3));
            // In units.
            let mut text: Vec<u16> = f.document().encode_utf16().collect();
            let mut composed: Option<Range<usize>> = None;
            for _ in 0..12 {
                // A place between characters.
                let place = |text: &[u16]| {
                    let at = random(text.len() + 1);
                    at - usize::from(at < text.len() && (0xDC00..0xE000).contains(&text[at]))
                };
                let (a, b) = (place(&text), place(&text));
                let range = a.min(b)..a.max(b);
                let selected = f.selected();
                let word = words[random(words.len())];
                let new: Vec<u16> = word.encode_utf16().collect();
                let target = composed.clone().unwrap_or(selected.clone());
                match random(6) {
                    0 => {
                        p.hear(f.insert(word, None));
                        text.splice(target, new);
                        composed = None;
                    }
                    1 => {
                        p.hear(f.mark(word, new.len()..new.len(), None));
                        composed = Some(target.start..target.start + new.len());
                        text.splice(target, new);
                    }
                    2 => {
                        p.hear(f.mark_existing(range.clone()));
                        composed = (!range.is_empty()).then_some(range);
                    }
                    3 => {
                        p.hear(f.unmark());
                        composed = None;
                    }
                    4 => {
                        p.hear(f.select(range.clone()));
                        let inside =
                            |c: &Range<usize>| range.start >= c.start && range.end <= c.end;
                        composed = composed.filter(inside);
                        assert_eq!(f.selected(), range);
                    }
                    _ => {
                        let (before, after) = (target.start - place(&text[..target.start]), 0);
                        p.hear(f.delete_around(before, after));
                        text.drain(target.start - before..target.start);
                        composed = composed.map(|c| c.start - before..c.end - before);
                    }
                }
                p.agrees(&f);
                assert_eq!(f.document(), String::from_utf16(&text).unwrap());
                assert_eq!(f.marked(), composed);
            }
        }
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
