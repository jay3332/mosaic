//! Which view of one version is which of another one.
//!
//! Views have no names that stay, so this goes by what they are and what they say. Two lists of children are matched so that as much
//! as possible fits, in the same order. What is left over then is looked for in the whole window: something that is in a box now was
//! there before.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// The most pairs of children that are compared for one view. With more, only what is the same at both ends or has the same words is
/// matched.
const MOST: usize = 250_000;

/// A view as this module sees it. Those around it come before it.
#[derive(Clone, Debug, Default)]
pub(super) struct Item {
    /// The one around it.
    pub around: Option<usize>,
    /// `Card`, or its kind.
    pub name: String,
    /// `button`, or nothing.
    pub role: &'static str,
    pub id: String,
    /// Its label and text.
    pub words: String,
}

/// Something that a list of views can be matched by.
struct Tree<'a> {
    items: &'a [Item],
    children: Vec<Vec<usize>>,
    /// The same for views that say the same, with all that is inside.
    hashes: Vec<u64>,
}

impl<'a> Tree<'a> {
    fn new(items: &'a [Item]) -> Self {
        let mut children = vec![Vec::new(); items.len()];
        for (at, item) in items.iter().enumerate() {
            if let Some(around) = item.around {
                children[around].push(at);
            }
        }
        let mut hashes = vec![0; items.len()];
        for at in (0..items.len()).rev() {
            let item = &items[at];
            let mut hasher = DefaultHasher::new();
            (&item.name, item.role, &item.id, &item.words).hash(&mut hasher);
            for child in &children[at] {
                hashes[*child].hash(&mut hasher);
            }
            hashes[at] = hasher.finish();
        }
        Self {
            items,
            children,
            hashes,
        }
    }
}

/// For each of the new views, which of the old ones it is. The first view of both is the window.
pub(super) fn align(old: &[Item], new: &[Item]) -> Vec<Option<usize>> {
    let (old, new) = (Tree::new(old), Tree::new(new));
    let mut pairs = Pairs {
        of_new: vec![None; new.items.len()],
        of_old: vec![None; old.items.len()],
    };
    if old.items.is_empty() || new.items.is_empty() {
        return pairs.of_new;
    }
    pairs.add(0, 0);
    pairs.inside(&old, &new, 0, 0);
    pairs.elsewhere(&old, &new);
    pairs.of_new
}

struct Pairs {
    of_new: Vec<Option<usize>>,
    of_old: Vec<Option<usize>>,
}

impl Pairs {
    fn add(&mut self, old: usize, new: usize) {
        self.of_new[new] = Some(old);
        self.of_old[old] = Some(new);
    }

    /// Matches all that is inside of two views that belong together.
    fn inside(&mut self, old: &Tree<'_>, new: &Tree<'_>, was: usize, is: usize) {
        let mut left = vec![(was, is)];
        while let Some((was, is)) = left.pop() {
            let free = |all: &[usize], taken: &[Option<usize>]| -> Vec<usize> {
                let free = all.iter().filter(|at| taken[**at].is_none());
                free.copied().collect()
            };
            let before = free(&old.children[was], &self.of_old);
            let after = free(&new.children[is], &self.of_new);
            for (was, is) in matched(old, new, &before, &after) {
                self.add(was, is);
                left.push((was, is));
            }
        }
    }

    /// Finds what is left over in another place of the window, by its `id` or what it says.
    fn elsewhere(&mut self, old: &Tree<'_>, new: &Tree<'_>) {
        fn key(item: &Item) -> Option<(&str, &str, &str)> {
            match (item.id.is_empty(), item.words.is_empty()) {
                (false, _) => Some((&item.id, "", "")),
                (true, false) => Some((&item.words, item.role, &item.name)),
                (true, true) => None,
            }
        }
        let mut places: HashMap<_, Vec<usize>> = HashMap::new();
        for (at, item) in old.items.iter().enumerate().rev() {
            if let (None, Some(key)) = (self.of_old[at], key(item)) {
                places.entry(key).or_default().push(at);
            }
        }
        for (at, item) in new.items.iter().enumerate() {
            if self.of_new[at].is_some() {
                continue;
            }
            let Some(places) = key(item).and_then(|key| places.get_mut(&key)) else {
                continue;
            };
            while let Some(was) = places.pop() {
                // It can have been found together with what is around it.
                if self.of_old[was].is_none() {
                    self.add(was, at);
                    self.inside(old, new, was, at);
                    break;
                }
            }
        }
    }
}

/// How well two views fit: 0 if they can't be the same one.
fn fit(old: &Tree<'_>, new: &Tree<'_>, was: usize, is: usize) -> u32 {
    if old.hashes[was] == new.hashes[is] {
        return 100;
    }
    let (before, after) = (&old.items[was], &new.items[is]);
    if !before.id.is_empty() || !after.id.is_empty() {
        // An `id` is there to say which one it is. One that is new says nothing.
        if before.id == after.id {
            return 90;
        }
        if !before.id.is_empty() && !after.id.is_empty() {
            return 0;
        }
    }
    let inside = |tree: &Tree<'_>, at: usize| -> Vec<u64> {
        let children = tree.children[at].iter();
        children.map(|child| tree.hashes[*child]).collect()
    };
    let has_same_inside = || {
        let before = inside(old, was);
        inside(new, is).iter().any(|hash| before.contains(hash))
    };
    let is_same_kind =
        before.role == after.role && (before.name == after.name || !before.role.is_empty());
    match (is_same_kind, before.words == after.words) {
        (true, true) if !before.words.is_empty() => 60,
        (true, _) if has_same_inside() => 40,
        (true, true) => 20,
        (true, false) => 10,
        // A `Row` that is a `Column` now.
        (false, _) if before.role == after.role && has_same_inside() => 5,
        (false, _) => 0,
    }
}

/// The pairs of two lists that fit best, in the same order.
fn matched(
    old: &Tree<'_>,
    new: &Tree<'_>,
    before: &[usize],
    after: &[usize],
) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    let is_same = |(was, is): (&usize, &usize)| old.hashes[*was] == new.hashes[*is];
    let first = before
        .iter()
        .zip(after)
        .take_while(|both| is_same(*both))
        .count();
    pairs.extend(
        before
            .iter()
            .copied()
            .zip(after.iter().copied())
            .take(first),
    );
    let (before, after) = (&before[first..], &after[first..]);
    let last = before.iter().rev().zip(after.iter().rev());
    let last = last.take_while(|both| is_same(*both)).count();
    let (before, before_end) = before.split_at(before.len() - last);
    let (after, after_end) = after.split_at(after.len() - last);
    pairs.extend(before_end.iter().copied().zip(after_end.iter().copied()));
    if before.is_empty() || after.is_empty() || before.len() * after.len() > MOST {
        return pairs;
    }
    // The best sum for what begins at a place in both lists.
    let columns = after.len() + 1;
    let mut best = vec![0; (before.len() + 1) * columns];
    let mut fits = vec![0; before.len() * after.len()];
    for a in (0..before.len()).rev() {
        for b in (0..after.len()).rev() {
            let fit = fit(old, new, before[a], after[b]);
            fits[a * after.len() + b] = fit;
            let both = if fit > 0 {
                fit + best[(a + 1) * columns + b + 1]
            } else {
                0
            };
            best[a * columns + b] = both
                .max(best[(a + 1) * columns + b])
                .max(best[a * columns + b + 1]);
        }
    }
    let (mut a, mut b) = (0, 0);
    while a < before.len() && b < after.len() {
        let fit = fits[a * after.len() + b];
        let sum = best[a * columns + b];
        if fit > 0 && sum == fit + best[(a + 1) * columns + b + 1] {
            pairs.push((before[a], after[b]));
            a += 1;
            b += 1;
        } else if sum == best[(a + 1) * columns + b] {
            a += 1;
        } else {
            b += 1;
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Views written as in a tree: two spaces for each level, a name, and words.
    fn items(text: &str) -> Vec<Item> {
        let mut around: Vec<usize> = Vec::new();
        let lines = std::iter::once("Window").chain(text.lines());
        lines
            .enumerate()
            .map(|(at, line)| {
                let words = line.trim_start();
                let depth = if at == 0 {
                    0
                } else {
                    1 + (line.len() - words.len()) / 2
                };
                around.truncate(depth);
                let item = Item {
                    around: around.last().copied(),
                    name: words.split(' ').next().unwrap_or_default().to_owned(),
                    words: words
                        .split_once(' ')
                        .map_or("", |(_, words)| words)
                        .to_owned(),
                    ..Item::default()
                };
                around.push(at);
                item
            })
            .collect()
    }

    /// The line of the old text for each line of the new one.
    fn lines(old: &str, new: &str) -> Vec<Option<usize>> {
        align(&items(old), &items(new))
            .into_iter()
            .skip(1)
            .map(|at| at.map(|at| at - 1))
            .collect()
    }

    #[test]
    fn a_new_row_does_not_shift_the_others() {
        let old = "Column\n  Row\n    Text Ana\n  Row\n    Text Ben\n  Button More";
        let new =
            "Column\n  Row\n    Text Zoe\n  Row\n    Text Ana\n  Row\n    Text Ben\n  Button More";
        assert_eq!(
            lines(old, new),
            [
                Some(0),
                None,
                None,
                Some(1),
                Some(2),
                Some(3),
                Some(4),
                Some(5)
            ]
        );
    }

    #[test]
    fn other_words_are_still_the_same_view() {
        assert_eq!(
            lines(
                "Column\n  Text One\n  Text Two",
                "Column\n  Text One\n  Text Three"
            ),
            [Some(0), Some(1), Some(2)]
        );
        // A row that is a column has the same things in it.
        assert_eq!(
            lines(
                "Row\n  Text One\n  Text Two",
                "Column\n  Text One\n  Text Two"
            ),
            [Some(0), Some(1), Some(2)]
        );
        assert_eq!(lines("Text One", "Image One"), [None]);
    }

    #[test]
    fn what_is_in_a_box_now_was_there_before() {
        let old = "Column\n  Text One\n  Text Two";
        let new = "Column\n  Card\n    Text One\n    Text Two";
        assert_eq!(lines(old, new), [Some(0), None, Some(1), Some(2)]);
    }

    #[test]
    fn long_lists_are_matched_from_both_ends() {
        let row = |at: usize| format!("Text {at}\n");
        let old: String = (0..2000).map(row).collect();
        let new: String = (0..2000).filter(|at| *at != 1000).map(row).collect();
        let found = lines(&old, &new);
        assert_eq!(
            (found[999], found[1000], found[1998]),
            (Some(999), Some(1001), Some(1999))
        );
    }
}
