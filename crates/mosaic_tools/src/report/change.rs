//! What a fix changes, as lines that go and lines that come.

use std::fmt::Write;
use std::ops::Range;

use mosaic_base::{Edit, FileId, Fix, SourceMap};

use super::snippet::{Frame, title};

/// More lines than this aren't shown. What a fix does is in its title.
const LINES: usize = 8;

/// The lines that a fix changes.
pub struct Change {
    hunks: Vec<Hunk>,
}

/// Changed lines without unchanged ones between them.
#[derive(PartialEq, Eq, Debug)]
struct Hunk {
    file: FileId,
    /// The first line, from 0.
    line: usize,
    old: Vec<String>,
    new: Vec<String>,
}

impl Change {
    pub fn new(sources: &SourceMap, fix: &Fix) -> Self {
        let mut edits: Vec<&Edit> = fix.edits.iter().collect();
        edits.sort_by_key(|edit| (edit.span.file, edit.span.start, edit.span.end));
        let mut hunks: Vec<Hunk> = Vec::new();
        let mut rest = &edits[..];
        while let Some(first) = rest.first() {
            // Edits in the same line, or in the next one, are one change.
            let file = sources.file(first.span.file);
            let from = file.line_index(first.span.start);
            let mut to = file.line_index(first.span.end);
            let mut taken = 1;
            while let Some(edit) = rest.get(taken)
                && edit.span.file == first.span.file
                && file.line_index(edit.span.start) <= to + 1
            {
                to = to.max(file.line_index(edit.span.end));
                taken += 1;
            }
            let start = file.line_start(from);
            let end = file.line_start(to) + file.line_text(to).len() as u32;
            let old = &file.text[start as usize..end as usize];
            let new = apply(&file.text, start..end, &rest[..taken]);
            hunks.extend(Hunk::between(first.span.file, from, old, &new));
            rest = &rest[taken..];
        }
        Self { hunks }
    }

    /// The largest line number that is shown.
    pub fn last_line(&self) -> u32 {
        let last = self
            .hunks
            .iter()
            .map(|hunk| hunk.line + hunk.old.len().max(hunk.new.len()).min(LINES));
        last.max().unwrap_or(1) as u32
    }

    /// Shows the title and the lines. Those in `seen` are on the screen already.
    pub fn text(
        &self,
        out: &mut String,
        sources: &SourceMap,
        frame: &Frame,
        fix: &Fix,
        seen: &[(FileId, usize)],
    ) {
        let style = frame.style;
        let _ = writeln!(out, "{}", title(style, fix, false));
        let mut left = LINES;
        let mut hidden = 0;
        let mut last_file = seen.first().map(|(file, _)| *file);
        for hunk in &self.hunks {
            if last_file != Some(hunk.file) && left > 0 {
                let file = sources.file(hunk.file);
                let line = hunk.line.min(file.line_count() - 1);
                frame.place(out, file, file.line_start(line));
                last_file = Some(hunk.file);
            }
            let is_seen = (0..hunk.old.len()).all(|i| seen.contains(&(hunk.file, hunk.line + i)));
            let changed = hunk.changed_parts();
            let old = hunk.old.iter().map(|line| ("-", line)).enumerate();
            let new = hunk.new.iter().map(|line| ("+", line)).enumerate();
            for (i, (sign, line)) in old.filter(|_| !is_seen).chain(new) {
                if left == 0 {
                    hidden += 1;
                    continue;
                }
                left -= 1;
                let is_new = sign == "+";
                let paint = |text: &str| {
                    if is_new {
                        style.good(text)
                    } else {
                        style.bad(text)
                    }
                };
                let part = changed.as_ref().map(|parts| {
                    let (old, new) = parts[i].clone();
                    if is_new { new } else { old }
                });
                let cut = frame.cut(line, part.clone().unwrap_or(0..line.len()));
                let shown = match part {
                    None => paint(&cut.text),
                    Some(part) => {
                        let part = cut.shown(part);
                        format!(
                            "{}{}{}",
                            &cut.text[..part.start],
                            paint(&cut.text[part.clone()]),
                            &cut.text[part.end..]
                        )
                    }
                };
                let number = (hunk.line + i + 1).to_string();
                let gutter = frame.gutter(&number, &paint(sign));
                let _ = writeln!(out, "{}", format!("{gutter}{shown}").trim_end());
            }
        }
        if hidden > 0 {
            let _ = writeln!(
                out,
                "{}{}",
                frame.gutter("", " "),
                style.dim(&format!("… {}", super::count(hidden, "more line")))
            );
        }
    }
}

/// A part of a text with its edits made. They are sorted and don't overlap.
fn apply(text: &str, part: Range<u32>, edits: &[&Edit]) -> String {
    let mut out = String::new();
    let mut at = part.start;
    for edit in edits {
        let start = edit.span.start.max(at);
        out.push_str(&text[at as usize..start as usize]);
        out.push_str(&edit.text);
        at = edit.span.end.max(start);
    }
    out.push_str(&text[at.min(part.end) as usize..part.end as usize]);
    out
}

impl Hunk {
    /// The lines in which two texts differ, if they do.
    fn between(file: FileId, line: usize, old: &str, new: &str) -> Option<Self> {
        let lines = |text: &str| -> Vec<String> {
            let lines = text.split('\n');
            lines
                .map(|l| l.strip_suffix('\r').unwrap_or(l).to_owned())
                .collect()
        };
        let (mut old, mut new) = (lines(old), lines(new));
        let same = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        old.drain(..same);
        new.drain(..same);
        while !old.is_empty() && old.last() == new.last() {
            old.pop();
            new.pop();
        }
        (old != new).then_some(Self {
            file,
            line: line + same,
            old,
            new,
        })
    }

    /// The bytes that differ in each line, if as many lines come as go and they are alike.
    fn changed_parts(&self) -> Option<Vec<(Range<usize>, Range<usize>)>> {
        (self.old.len() == self.new.len()).then(|| {
            let pairs = self.old.iter().zip(&self.new);
            pairs.map(|(old, new)| differing(old, new)).collect()
        })
    }
}

/// The part of each text that isn't in the other, without splitting characters.
fn differing(old: &str, new: &str) -> (Range<usize>, Range<usize>) {
    let same = old.chars().zip(new.chars()).take_while(|(a, b)| a == b);
    let start: usize = same.map(|(c, _)| c.len_utf8()).sum();
    let (a, b) = (&old[start..], &new[start..]);
    let same = a
        .chars()
        .rev()
        .zip(b.chars().rev())
        .take_while(|(a, b)| a == b);
    let end: usize = same.map(|(c, _)| c.len_utf8()).sum();
    (start..old.len() - end, start..new.len() - end)
}

#[cfg(test)]
mod tests {
    use mosaic_base::{FixStatus, Span};

    use super::*;

    fn hunks(text: &str, edits: &[(u32, u32, &str)]) -> Vec<(usize, String, String)> {
        let mut sources = SourceMap::new();
        let file = sources.add("a.mos", text);
        let edits = edits.iter().map(|(start, end, text)| Edit {
            span: Span::new(file, *start, *end),
            text: (*text).to_owned(),
        });
        let fix = Fix {
            title: String::new(),
            edits: edits.collect(),
            status: FixStatus::Certain,
        };
        let change = Change::new(&sources, &fix);
        let hunks = change.hunks.iter();
        hunks
            .map(|h| (h.line, h.old.join("|"), h.new.join("|")))
            .collect()
    }

    #[test]
    fn only_lines_that_change() {
        let text = "one\ntwo\nthree\nfour\n";
        let of = |line, old: &str, new: &str| (line, old.to_owned(), new.to_owned());
        assert_eq!(hunks(text, &[(4, 7, "zwei")]), [of(1, "two", "zwei")]);
        // A new line before another.
        assert_eq!(hunks(text, &[(4, 4, "x\n")]), [of(1, "", "x")]);
        // A line that goes.
        assert_eq!(hunks(text, &[(4, 8, "")]), [of(1, "two", "")]);
        // In any order, and near each other.
        assert_eq!(
            hunks(text, &[(4, 7, "2"), (0, 3, "1")]),
            [of(0, "one|two", "1|2")]
        );
        assert_eq!(
            hunks(text, &[(0, 3, "1"), (14, 18, "4")]),
            [of(0, "one", "1"), of(3, "four", "4")]
        );
        assert_eq!(hunks(text, &[(4, 7, "two")]), []);
        // At the very end.
        assert_eq!(hunks(text, &[(19, 19, "five\n")]), [of(4, "", "five")]);
        assert_eq!(hunks("", &[(0, 0, "a\n")]), [of(0, "", "a")]);
    }

    #[test]
    fn line_breaks_of_windows() {
        let of = |line, old: &str, new: &str| (line, old.to_owned(), new.to_owned());
        assert_eq!(
            hunks("one\r\ntwo\r\n", &[(5, 5, "x\r\n")]),
            [of(1, "", "x")]
        );
        assert_eq!(hunks("one\r\ntwo\r\n", &[(5, 5, "x\n")]), [of(1, "", "x")]);
    }

    #[test]
    fn what_differs_in_a_line() {
        assert_eq!(differing("abc", "axc"), (1..2, 1..2));
        assert_eq!(differing("aa", "aaa"), (2..2, 2..3));
        assert_eq!(differing("é", "è"), (0..2, 0..2));
        assert_eq!(differing("same", "same"), (4..4, 4..4));
    }
}
