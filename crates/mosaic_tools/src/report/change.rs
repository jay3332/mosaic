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
        let edits = fix.edits.iter().map(|edit| Edit {
            span: edit.place(sources.file(edit.span.file)),
            text: edit.text.clone(),
        });
        let mut edits: Vec<Edit> = edits.collect();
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

    /// The largest line number that can be shown for a problem in this line, from 0.
    pub fn last_line(&self, problem: usize) -> u32 {
        let last = self.hunks.iter().map(|hunk| {
            let end = hunk.line + hunk.old.len().max(hunk.new.len());
            end.min(hunk.line.max(problem) + LINES)
        });
        last.max().unwrap_or(1) as u32
    }

    /// Shows the title and the lines. Those in `seen` are on the screen already, and `file` is the one of the lines above.
    pub fn text(
        &self,
        out: &mut String,
        sources: &SourceMap,
        frame: &Frame,
        fix: &Fix,
        seen: &[(FileId, usize)],
        file: Option<FileId>,
    ) {
        let style = frame.style;
        let _ = writeln!(out, "{}", title(style, fix, false));
        let mut left = LINES;
        let mut hidden = 0;
        let mut last_file = file;
        for hunk in &self.hunks {
            if last_file != Some(hunk.file) && left > 0 {
                let file = sources.file(hunk.file);
                let line = hunk.line.min(file.line_count() - 1);
                frame.place(out, file, file.line_start(line));
                last_file = Some(hunk.file);
            }
            let shown = hunk.shown(seen, left);
            hidden += hunk.old.len() + hunk.new.len();
            if hunk.is_seen(seen) {
                hidden -= hunk.old.len();
            }
            let changed = hunk.changed_parts();
            let old = shown.old.map(|i| (i, "-", &hunk.old[i]));
            let new = shown.new.map(|i| (i, "+", &hunk.new[i]));
            for (i, sign, line) in old.chain(new) {
                left -= 1;
                hidden -= 1;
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
fn apply(text: &str, part: Range<u32>, edits: &[Edit]) -> String {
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

/// The lines of a [`Hunk`] that are shown.
struct Shown {
    old: Range<usize>,
    new: Range<usize>,
}

impl Hunk {
    /// Whether all lines that go are on the screen.
    fn is_seen(&self, seen: &[(FileId, usize)]) -> bool {
        (0..self.old.len()).all(|i| seen.contains(&(self.file, self.line + i)))
    }

    /// Which lines are shown if there is only room for some: always what goes together with what comes instead, and those of
    /// the problem rather than the first ones.
    fn shown(&self, seen: &[(FileId, usize)], room: usize) -> Shown {
        let (old, new) = match self.is_seen(seen) {
            true => (0, self.new.len()),
            false => (self.old.len(), self.new.len()),
        };
        // Half for each, and for one what the other doesn't need.
        let some_old = old.min((room / 2).max(room.saturating_sub(new)));
        let some_new = new.min(room - some_old);
        let start = match self.old.len() == self.new.len() && some_new < new {
            true => {
                let own = seen.iter().filter(|(file, _)| *file == self.file);
                let line = own.filter_map(|(_, line)| line.checked_sub(self.line));
                let at = line.min().unwrap_or(0);
                at.min(new - some_new)
            }
            false => 0,
        };
        let old_start = start.min(old - some_old);
        Shown {
            old: old_start..old_start + some_old,
            new: start..start + some_new,
        }
    }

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
        // The spaces in front of it go with it.
        assert_eq!(
            hunks("  one\n  two\n}\n", &[(2, 6, "")]),
            [of(0, "  one", "")]
        );
        assert_eq!(
            hunks("  one\n  two\n}\n", &[(8, 12, "")]),
            [of(1, "  two", "")]
        );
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
    fn little_room_shows_what_belongs_together() {
        let mut sources = SourceMap::new();
        let file = sources.add("a.mos", "");
        let hunk = |old: usize, new: usize| Hunk {
            file,
            line: 10,
            old: vec![String::new(); old],
            new: vec![String::new(); new],
        };
        let shown = |hunk: Hunk, seen: &[usize], room: usize| {
            let seen: Vec<_> = seen.iter().map(|line| (file, *line)).collect();
            let Shown { old, new } = hunk.shown(&seen, room);
            (old, new)
        };
        assert_eq!(shown(hunk(3, 3), &[], 8), (0..3, 0..3));
        // What goes is on the screen already.
        assert_eq!(shown(hunk(1, 6), &[10], 8), (0..0, 0..6));
        assert_eq!(shown(hunk(0, 30), &[], 8), (0..0, 0..8));
        assert_eq!(shown(hunk(30, 0), &[], 8), (0..8, 0..0));
        assert_eq!(shown(hunk(30, 2), &[], 8), (0..6, 0..2));
        assert_eq!(shown(hunk(30, 30), &[], 8), (0..4, 0..4));
        // The line with the problem, and the end of the change.
        assert_eq!(shown(hunk(30, 30), &[25], 8), (15..19, 15..19));
        assert_eq!(shown(hunk(30, 30), &[39], 8), (26..30, 26..30));
        assert_eq!(shown(hunk(30, 30), &[99], 8), (26..30, 26..30));
        assert_eq!(shown(hunk(3, 3), &[], 0), (0..0, 0..0));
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
