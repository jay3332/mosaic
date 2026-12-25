//! What a person has written while an input method changed a text.

use std::ops::Range;

/// The part of a text that was written over, in characters, and what stands there now. `None` if nothing has to be told:
/// nothing has changed, or what was selected is gone and nothing has come for it, because composing was given up.
///
/// What is the same before the selection and behind it is left out. A keyboard can take in a whole word because the caret
/// touches it, and nobody wants to hear that the word went away and came back.
pub(super) fn told<'a>(
    before: &str,
    after: &'a str,
    selected: &Range<usize>,
) -> Option<(Range<usize>, &'a str)> {
    if before == after {
        return None;
    }
    let same = |(a, b): &(char, char)| a == b;
    let start = before.chars().zip(after.chars()).take(selected.start);
    let start: String = start.take_while(same).map(|(c, _)| c).collect();
    let first = start.chars().count();
    let rest = &after[start.len()..];
    let count = before.chars().count();
    let end = before.chars().rev().zip(rest.chars().rev());
    let end = end.take(count.saturating_sub(selected.end));
    let (last, bytes) = end
        .take_while(same)
        .fold((0, 0), |(n, bytes), (c, _)| (n + 1, bytes + c.len_utf8()));
    let over = first..count - last;
    let more = &rest[..rest.len() - bytes];
    let is_given_up = more.is_empty() && over == *selected;
    (!is_given_up).then_some((over, more))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::Random;

    /// A text with `|` or `[ ]` in it, without them, and where they were.
    fn marked(text: &str) -> (String, Range<usize>) {
        let is_mark = |c: &char| "|[]".contains(*c);
        let mut places = (text.chars().enumerate())
            .filter(|(_, c)| is_mark(c))
            .enumerate()
            .map(|(before, (at, _))| at - before);
        let start = places.next().expect("a caret");
        let end = places.next().unwrap_or(start);
        (text.chars().filter(|c| !is_mark(c)).collect(), start..end)
    }

    #[test]
    fn table() {
        let table = include_str!("told.txt");
        let (_, cases) = table.split_once("\n\n").expect("a head");
        for line in cases.lines() {
            // Two spaces or more are between the columns.
            let columns = line.split("  ").map(str::trim).filter(|c| !c.is_empty());
            let columns: Vec<&str> = columns.collect();
            let [before, after, right] = columns[..] else {
                panic!("{line}: {columns:?}")
            };
            let ((before, selected), (after, _)) = (marked(before), marked(after));
            let found = match told(&before, &after, &selected) {
                Some((over, more)) => format!("{more:?} {}..{}", over.start, over.end),
                None => "none".into(),
            };
            assert_eq!(found, right, "{line}");
        }
    }

    #[test]
    fn whoever_does_what_is_told_has_the_text() {
        let mut random = Random::new(3);
        let mut word = |most: u32| -> String {
            let count = random.below(most + 1);
            (0..count)
                .map(|_| ['a', 'b', 'é', '😀'][random.below(4) as usize])
                .collect()
        };
        for _ in 0..20_000 {
            let [head, selected, tail, new] = [word(4), word(2), word(4), word(4)];
            let before = [&*head, &*selected, &*tail].concat();
            let start = head.chars().count();
            let selected = start..start + selected.chars().count();
            // Composed for the selection, or together with some of what is around it.
            for after in [[&*head, &*new, &*tail].concat(), new.clone()] {
                let Some((over, more)) = told(&before, &after, &selected) else {
                    let without = [&*head, &*tail].concat();
                    assert!(after == before || after == without);
                    continue;
                };
                assert!(over.start <= selected.start && over.end >= selected.end);
                let part = |from, to| before.chars().skip(from).take(to - from);
                let count = before.chars().count();
                let made: String = part(0, over.start)
                    .chain(more.chars())
                    .chain(part(over.end, count))
                    .collect();
                assert_eq!(made, after);
            }
        }
    }
}
