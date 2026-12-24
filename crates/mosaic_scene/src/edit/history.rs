//! Undo and redo.

use crate::Str;

use super::moves::Selection;

/// What kind of change a step is. Several small ones of the same kind become one step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    /// One character was typed.
    Typing,
    /// One character was deleted.
    Deleting,
    /// Anything else, which is a step of its own.
    Whole,
}

/// Text that took the place of other text. Positions are in characters.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Step {
    at: usize,
    removed: Str,
    added: Str,
    /// What was selected before it.
    pub before: Selection,
    /// And after it.
    pub after: Selection,
    kind: Kind,
}

/// The steps of a field, the last one at the end.
#[derive(Debug, Default)]
pub(crate) struct History {
    done: Vec<Step>,
    undone: Vec<Step>,
    /// The next change may become part of the last step.
    open: bool,
    /// Size of the text in all steps.
    bytes: usize,
}

/// How many steps are kept,
const MOST_STEPS: usize = 500;
/// and how much text.
const MOST_BYTES: usize = 4 << 20;

/// The byte where a character starts, or the end of the text.
pub(crate) fn byte_at(text: &Str, index: usize) -> usize {
    if text.is_ascii() {
        return index.min(text.len());
    }
    let mut chars = text.char_indices();
    chars.nth(index).map_or(text.len(), |(at, _)| at)
}

/// A text with a part replaced. The part is in characters.
pub(crate) fn replaced(text: &Str, from: usize, to: usize, by: &str) -> Str {
    let (a, b) = (byte_at(text, from), byte_at(text, to));
    [&text[..a], by, &text[b.max(a)..]].concat().into()
}

/// A part of a text, in characters.
pub(crate) fn part(text: &Str, from: usize, to: usize) -> &str {
    let (a, b) = (byte_at(text, from), byte_at(text, to));
    &text[a..b.max(a)]
}

/// How much two texts have in common at the start and at the end, in characters.
pub(crate) fn in_common(old: &str, new: &str) -> (usize, usize) {
    let same = |(a, b): &(char, char)| a == b;
    let start = old.chars().zip(new.chars()).take_while(same);
    let (count, bytes) = start.fold((0, 0), |(n, bytes), (c, _)| (n + 1, bytes + c.len_utf8()));
    let (old, new) = (&old[bytes..], &new[bytes..]);
    let end = old.chars().rev().zip(new.chars().rev()).take_while(same);
    (count, end.count())
}

impl Step {
    pub fn new(
        at: usize,
        removed: Str,
        added: Str,
        before: Selection,
        after: Selection,
        kind: Kind,
    ) -> Self {
        Self {
            at,
            removed,
            added,
            before,
            after,
            kind,
        }
    }

    /// The smallest step from one text to another.
    pub fn between(old: &Str, new: &Str, before: Selection, after: Selection, kind: Kind) -> Self {
        let (start, end) = in_common(old, new);
        Self {
            at: start,
            removed: part(old, start, old.char_count() - end).into(),
            added: part(new, start, new.char_count() - end).into(),
            before,
            after,
            kind,
        }
    }

    pub fn undo(&self, text: &Str) -> Str {
        replaced(
            text,
            self.at,
            self.at + self.added.char_count(),
            &self.removed,
        )
    }

    pub fn redo(&self, text: &Str) -> Str {
        replaced(
            text,
            self.at,
            self.at + self.removed.char_count(),
            &self.added,
        )
    }

    fn bytes(&self) -> usize {
        self.added.len() + self.removed.len()
    }

    /// Takes in the step that came after this one, if both belong together.
    fn join(&mut self, next: &Self) -> bool {
        let adds = |step: &Self| !step.added.is_empty();
        match (self.kind, next.kind) {
            (Kind::Typing, Kind::Typing) => {
                let last = self.added.chars().next_back();
                let first = next.added.chars().next();
                let (Some(last), Some(first)) = (last, first) else {
                    return false;
                };
                let follows = next.at == self.at + self.added.char_count();
                let new_word = last.is_whitespace() && !first.is_whitespace();
                if !follows || !next.removed.is_empty() || new_word || first == '\n' {
                    return false;
                }
                self.added = [&*self.added, &*next.added].concat().into();
            }
            (Kind::Deleting, Kind::Deleting) if !adds(self) && !adds(next) => {
                if next.at + next.removed.char_count() == self.at {
                    self.at = next.at;
                    self.removed = [&*next.removed, &*self.removed].concat().into();
                } else if next.at == self.at {
                    self.removed = [&*self.removed, &*next.removed].concat().into();
                } else {
                    return false;
                }
            }
            _ => return false,
        }
        self.after = next.after;
        true
    }
}

impl History {
    /// Notes a change that the user made.
    pub fn add(&mut self, step: Step) {
        for old in self.undone.drain(..) {
            self.bytes -= old.bytes();
        }
        self.bytes += step.bytes();
        let joined = self.open && self.done.last_mut().is_some_and(|last| last.join(&step));
        if !joined {
            self.done.push(step);
        }
        self.open = true;
        while self.done.len() > MOST_STEPS || (self.bytes > MOST_BYTES && self.done.len() > 1) {
            self.bytes -= self.done.remove(0).bytes();
        }
    }

    /// The next change is a step of its own, because the caret was moved.
    pub fn close(&mut self) {
        self.open = false;
    }

    /// Forgets everything: the text is another one now.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The step that would be undone or done again next.
    pub fn next(&self, undo: bool) -> Option<&Step> {
        if undo {
            self.done.last()
        } else {
            self.undone.last()
        }
    }

    /// That step has been undone, or done again.
    pub fn moved(&mut self, undo: bool) {
        self.open = false;
        let (from, to) = if undo {
            (&mut self.done, &mut self.undone)
        } else {
            (&mut self.undone, &mut self.done)
        };
        to.extend(from.pop());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Random;

    fn typed(history: &mut History, text: &mut Str, at: usize, what: &str) {
        let new = replaced(text, at, at, what);
        let to = at + what.chars().count();
        let step = Step::between(
            text,
            &new,
            Selection::new(at, at),
            Selection::new(to, to),
            Kind::Typing,
        );
        history.add(step);
        *text = new;
    }

    #[test]
    fn typing_is_undone_by_words() {
        let mut history = History::default();
        let mut text = Str::default();
        for (at, c) in "one two  three\nfour".chars().enumerate() {
            typed(&mut history, &mut text, at, &c.to_string());
        }
        let mut seen = Vec::new();
        while let Some(step) = history.next(true) {
            text = step.undo(&text);
            seen.push(text.to_string());
            history.moved(true);
        }
        assert_eq!(
            seen,
            [
                "one two  three\n",
                "one two  three",
                "one two  ",
                "one ",
                ""
            ]
        );
        while let Some(step) = history.next(false) {
            text = step.redo(&text);
            history.moved(false);
        }
        assert_eq!(&*text, "one two  three\nfour");
    }

    #[test]
    fn a_moved_caret_starts_a_step() {
        let mut history = History::default();
        let mut text = Str::from("ab");
        typed(&mut history, &mut text, 2, "c");
        history.close();
        typed(&mut history, &mut text, 3, "d");
        assert_eq!(history.done.len(), 2);
        typed(&mut history, &mut text, 0, "e");
        assert_eq!(history.done.len(), 3);
    }

    #[test]
    fn what_is_the_same_at_both_ends() {
        assert_eq!(in_common("abc", "abc"), (3, 0));
        assert_eq!(in_common("aaa", "aaaa"), (3, 0));
        assert_eq!(in_common("äbc", "äxbc"), (1, 2));
        assert_eq!(in_common("", "x"), (0, 0));
        assert_eq!(in_common("ab", "xb"), (0, 1));
    }

    #[test]
    fn any_steps_can_be_undone_and_done_again() {
        const PIECES: [&str; 8] = ["a", " ", "ß", "漢", "\n", "word", "", "👍🏽"];
        for seed in 0..300 {
            let mut random = Random::new(seed);
            let mut history = History::default();
            let mut text = Str::from("start");
            let mut texts = vec![text.clone()];
            for _ in 0..random.below(40) {
                let len = text.char_count() as u32;
                let from = random.below(len + 1) as usize;
                let to = from + random.below(len + 1 - from as u32) as usize;
                let new = replaced(&text, from, to, PIECES[random.below(8) as usize]);
                if new == text {
                    continue;
                }
                let kind = [Kind::Typing, Kind::Deleting, Kind::Whole][random.below(3) as usize];
                let sel = Selection::default();
                history.add(Step::between(&text, &new, sel, sel, kind));
                if random.below(3) == 0 {
                    history.close();
                }
                text = new;
                texts.push(text.clone());
            }
            let last = text.clone();
            while let Some(step) = history.next(true) {
                text = step.undo(&text);
                assert!(texts.contains(&text));
                history.moved(true);
            }
            assert_eq!(&*text, "start");
            while let Some(step) = history.next(false) {
                text = step.redo(&text);
                assert!(texts.contains(&text));
                history.moved(false);
            }
            assert_eq!(text, last);
            let bytes: usize = history.done.iter().map(Step::bytes).sum();
            assert_eq!(history.bytes, bytes);
        }
    }

    #[test]
    fn old_steps_are_forgotten() {
        let mut history = History::default();
        let sel = Selection::default();
        for n in 0..MOST_STEPS + 20 {
            let (a, b) = (Str::from(n.to_string()), Str::from(format!("x{n}")));
            history.add(Step::between(&a, &b, sel, sel, Kind::Whole));
        }
        assert_eq!(history.done.len(), MOST_STEPS);
        let big = Str::from("x".repeat(MOST_BYTES / 2 + 1));
        for _ in 0..3 {
            history.add(Step::between(&Str::default(), &big, sel, sel, Kind::Whole));
        }
        assert_eq!(history.done.len(), 1);
    }
}
