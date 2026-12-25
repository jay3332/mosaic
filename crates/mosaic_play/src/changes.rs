//! What is different between two texts, in small pieces, so that an editor keeps its cursor and its history.

/// A piece of a text with what comes in its place.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Change<'a> {
    /// The first byte in the old text.
    pub start: usize,
    /// One past the last byte in the old text.
    pub end: usize,
    /// The new text for it.
    pub text: &'a str,
}

/// Above this many pairs of lines to compare, everything between the first and the last difference is one change.
const MOST_PAIRS: usize = 4_000_000;

/// The changes that make `new` out of `old`, in the order of their places, which don't touch each other.
pub fn changes<'a>(old: &str, new: &'a str) -> Vec<Change<'a>> {
    let (a, b): (Vec<&str>, Vec<&str>) = (
        old.split_inclusive('\n').collect(),
        new.split_inclusive('\n').collect(),
    );
    let mut out = Vec::new();
    // Lines and bytes up to which both are done.
    let (mut i, mut j) = (0, 0);
    let (mut from, mut new_from) = (0, 0);
    let size = |lines: &[&str]| lines.iter().map(|line| line.len()).sum::<usize>();
    for (x, y) in same_lines(&a, &b).into_iter().chain([(a.len(), b.len())]) {
        // Where as many lines come as go, each stands for the one in its place.
        let is_pairwise = x - i == y - j;
        while i < x || j < y {
            let (to_i, to_j) = if is_pairwise { (i + 1, j + 1) } else { (x, y) };
            let (end, new_end) = (from + size(&a[i..to_i]), new_from + size(&b[j..to_j]));
            out.extend(change(old, from..end, new, new_from..new_end));
            (i, j, from, new_from) = (to_i, to_j, end, new_end);
        }
        let same = a.get(x).map_or(0, |line| line.len());
        (i, j, from, new_from) = (x + 1, y + 1, from + same, new_from + same);
    }
    out
}

/// The change without what is the same at both ends.
fn change<'a>(
    old: &str,
    range: std::ops::Range<usize>,
    new: &'a str,
    new_range: std::ops::Range<usize>,
) -> Option<Change<'a>> {
    let (a, b) = (&old[range.clone()], &new[new_range]);
    let same = |(x, y): &(char, char)| x == y;
    let start = a.chars().zip(b.chars()).take_while(same);
    let start: usize = start.map(|(c, _)| c.len_utf8()).sum();
    let (a, b) = (&a[start..], &b[start..]);
    let end = a.chars().rev().zip(b.chars().rev()).take_while(same);
    let end: usize = end.map(|(c, _)| c.len_utf8()).sum();
    let text = &b[..b.len() - end];
    (a.len() > end || !text.is_empty()).then_some(Change {
        start: range.start + start,
        end: range.end - end,
        text,
    })
}

/// Pairs of lines that stay, as many as there can be.
fn same_lines(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (middle_a, middle_b) = (&a[start..], &b[start..]);
    let ends = middle_a.iter().rev().zip(middle_b.iter().rev());
    let end = ends.take_while(|(x, y)| x == y).count();
    let (middle_a, middle_b) = (
        &middle_a[..middle_a.len() - end],
        &middle_b[..middle_b.len() - end],
    );
    let middle = longest(middle_a, middle_b);
    let middle = middle.into_iter().map(|(x, y)| (x + start, y + start));
    let last = (0..end).rev().map(|i| (a.len() - 1 - i, b.len() - 1 - i));
    (0..start)
        .map(|i| (i, i))
        .chain(middle)
        .chain(last)
        .collect()
}

/// The longest common subsequence, by the usual table.
fn longest(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    let width = b.len() + 1;
    if a.len().saturating_mul(b.len()) > MOST_PAIRS {
        return Vec::new();
    }
    // How many lines can stay from each pair of places on.
    let mut table = vec![0u32; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            table[i * width + j] = if a[i] == b[j] {
                table[(i + 1) * width + j + 1] + 1
            } else {
                table[(i + 1) * width + j].max(table[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if table[(i + 1) * width + j] >= table[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(old: &str, changes: &[Change<'_>]) -> String {
        let mut out = String::new();
        let mut at = 0;
        for change in changes {
            assert!(
                at <= change.start && change.start <= change.end,
                "{changes:?}"
            );
            out.push_str(&old[at..change.start]);
            out.push_str(change.text);
            at = change.end;
        }
        out + &old[at..]
    }

    #[test]
    fn only_what_differs() {
        let old = "a\n  b( 1)\nc\n\n\n\nd é\n";
        let new = "a\n  b(1)\nc\n\nd è\n";
        let found = changes(old, new);
        assert_eq!(apply(old, &found), new);
        let small = |start, end, text| Change { start, end, text };
        assert_eq!(found[0], small(6, 7, ""));
        // Fewer lines than before are one change with the one after them.
        assert_eq!(found[1..], [small(13, 19, "d è")]);
        assert!(changes(old, old).is_empty());
        assert_eq!(changes("", "a"), [small(0, 0, "a")]);
        assert_eq!(changes("a", ""), [small(0, 1, "")]);
    }

    #[test]
    fn any_two_texts() {
        // A small generator, so that the same texts come up every time.
        let mut seed = 7u64;
        let mut random = |n: u64| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % n
        };
        for _ in 0..5000 {
            let mut text = || -> String {
                let lines = (0..random(12)).map(|_| {
                    let line = ["a\n", "b\n", "ä b\n", "ö b\n", "\n", "  a\n", "a\r\n", "x"];
                    line[random(8) as usize]
                });
                lines.collect()
            };
            let (old, new) = (text(), text());
            let found = changes(&old, &new);
            assert_eq!(apply(&old, &found), new, "{old:?} {new:?}");
        }
    }

    #[test]
    fn large_texts_that_have_nothing_in_common() {
        let old: String = (0..5000).map(|i| format!("a{i}\n")).collect();
        let new: String = (0..5000).map(|i| format!("b{i}\n")).collect();
        assert_eq!(apply(&old, &changes(&old, &new)), new);
    }
}
