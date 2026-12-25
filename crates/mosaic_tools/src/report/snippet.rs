//! A problem for people: `error[code]: message`, the line with the place, and what to do.

use std::fmt::Write;
use std::ops::Range;

use mosaic_base::source::SourceFile;
use mosaic_base::{Diagnostic, FileId, FixStatus, Severity, SourceMap, Span};

use super::change;
use crate::position::line_col;
use crate::style::{Style, char_width, is_unsafe, printable, width};

/// How much of a line is shown where nobody says how wide the terminal is.
const LINE: usize = 160;

/// How many fixes are named. Only what the first one changes is shown.
const FIXES: usize = 3;

pub fn text(sources: &SourceMap, d: &Diagnostic, style: Style) -> String {
    let mut out = String::new();
    let head = format!("{}[{}]", d.severity.name(), d.code);
    let head = paint(d.severity, style, &head);
    let used = d.severity.name().len() + d.code.len() + 4;
    let message = format!(": {}", style.fitting(&printable(&d.message), used));
    let _ = writeln!(out, "{head}{}", style.bold(&message));

    let shown = &d.fixes[..d.fixes.len().min(FIXES)];
    let change = shown.first().map(|fix| change::Change::new(sources, fix));
    let line = sources.file(d.span.file).line_index(d.span.start);
    let places = [d.span].into_iter().chain(d.labels.iter().map(|l| l.span));
    let last = places
        .map(|span| line_col(sources.file(span.file), span.end).line)
        .chain(change.iter().map(|change| change.last_line(line)))
        .max();
    let frame = Frame {
        style,
        digits: last.unwrap_or(1).to_string().len(),
    };

    // The file of the problem first, then the others that explain it.
    let mut files: Vec<FileId> = vec![d.span.file];
    for label in &d.labels {
        if !files.contains(&label.span.file) {
            files.push(label.span.file);
        }
    }
    let mut seen = Vec::new();
    let last_file = files.last().copied();
    for id in files {
        let file = sources.file(id);
        let mut marks: Vec<Mark> = Vec::new();
        if id == d.span.file && !is_about_the_file(d, file) {
            marks.push(Mark {
                span: d.span,
                message: "",
                is_main: true,
            });
        }
        marks.extend(d.labels.iter().filter(|l| l.span.file == id).map(|l| Mark {
            span: l.span,
            message: &l.message,
            is_main: false,
        }));
        let start = if id == d.span.file {
            d.span.start
        } else {
            marks.first().map_or(0, |mark| mark.span.start)
        };
        frame.place(&mut out, file, start);
        for line in frame.lines(&mut out, file, &mut marks, d.severity) {
            seen.push((id, line));
        }
    }
    for note in &d.notes {
        let used = frame.digits + 3;
        let text = style.wrap(&printable(note), used, used);
        let _ = writeln!(out, "{}{text}", frame.gutter("", "="));
    }
    if let Some(change) = change {
        change.text(&mut out, sources, &frame, &shown[0], &seen, last_file);
    }
    for fix in shown.iter().skip(1) {
        let _ = writeln!(out, "{}", title(style, fix, true));
    }
    out
}

/// `fix: change it to …`
pub fn title(style: Style, fix: &mosaic_base::Fix, is_other: bool) -> String {
    let (word, painted) = match (is_other, fix.status) {
        (true, _) => ("or", style.info("or")),
        (false, FixStatus::Likely) => ("maybe", style.info("maybe")),
        (false, _) => ("fix", style.good("fix")),
    };
    let text = style.fitting(&printable(&fix.title), word.len() + 2);
    format!("{painted}: {text}")
}

fn paint(severity: Severity, style: Style, text: &str) -> String {
    match severity {
        Severity::Error => style.error(text),
        Severity::Warning => style.warning(text),
        Severity::Info => style.info(text),
    }
}

/// Whether the first line of the file has nothing to do with the problem: its name is wrong, or it can't be read.
fn is_about_the_file(d: &Diagnostic, file: &SourceFile) -> bool {
    file.text.is_empty()
        || d.span.is_empty()
            && d.span.start == 0
            && (d.code.starts_with("module.") || d.code.starts_with("package."))
        || d.code == "syntax.encoding"
}

struct Mark<'a> {
    span: Span,
    message: &'a str,
    is_main: bool,
}

/// What is left of all lines.
pub struct Frame {
    pub style: Style,
    /// Of the largest line number.
    digits: usize,
}

impl Frame {
    /// A line number and a sign between it and the text.
    pub fn gutter(&self, number: &str, sign: &str) -> String {
        let start = format!("{number:>digits$} {sign}", digits = self.digits);
        format!("{} ", self.style.dim(&start))
    }

    /// `--> file:line:column`
    pub fn place(&self, out: &mut String, file: &SourceFile, offset: u32) {
        let at = line_col(file, offset);
        let space = " ".repeat(self.digits);
        let arrow = self.style.dim("-->");
        let path = printable(&file.path);
        let _ = writeln!(out, "{space}{arrow} {path}:{}:{}", at.line, at.col);
    }

    /// How many columns are there for a line of source.
    fn room(&self) -> usize {
        let room = self.style.width.unwrap_or(LINE);
        room.saturating_sub(self.digits + 3).max(20)
    }

    /// Shows a line of source, or the part of it around `focus`, which are bytes in it.
    pub fn cut(&self, line: &str, focus: Range<usize>) -> Cut {
        cut(line, focus, self.room())
    }

    /// Shows the lines that marks are in, with the marks below. Gives their numbers, from 0.
    fn lines(
        &self,
        out: &mut String,
        file: &SourceFile,
        marks: &mut [Mark],
        severity: Severity,
    ) -> Vec<usize> {
        let line_of = |span: Span| file.line_index(span.start.min(file.text.len() as u32));
        // In a line, what is wrong comes first.
        marks.sort_by_key(|mark| (line_of(mark.span), !mark.is_main, mark.span.start));
        let mut lines = Vec::new();
        for group in marks.chunk_by(|a, b| line_of(a.span) == line_of(b.span)) {
            let number = line_of(group[0].span);
            let line = file.line_text(number);
            let start = file.line_start(number) as usize;
            let inside = |offset: u32| (offset as usize - start).min(line.len());
            let first = group[0].span;
            let cut = self.cut(
                line,
                inside(first.start)..inside(first.end.max(first.start)),
            );
            let gutter = self.gutter(&(number + 1).to_string(), "|");
            let _ = writeln!(out, "{}", format!("{gutter}{}", cut.text).trim_end());
            for mark in group {
                let from = cut.column(inside(mark.span.start));
                let to = cut.column(inside(mark.span.end)).max(from + 1);
                // Nothing of a mark that was cut off can be shown.
                let columns = "^-".chars().nth(usize::from(!mark.is_main)).unwrap_or('^');
                let sign: String = std::iter::repeat_n(columns, to - from).collect();
                let sign = if mark.is_main {
                    paint(severity, self.style, &sign)
                } else {
                    let message = printable(mark.message);
                    self.style.info(format!("{sign} {message}").trim_end())
                };
                let gutter = self.gutter("", "|");
                let _ = writeln!(out, "{gutter}{}{sign}", " ".repeat(from));
            }
            lines.push(number);
        }
        lines
    }
}

/// A line of source, or a part of it, as it can be shown.
pub struct Cut {
    pub text: String,
    /// Bytes of the line, and the column that each character starts in.
    columns: Vec<(usize, usize)>,
    end: usize,
}

impl Cut {
    /// The column in which a byte of the line is shown.
    fn column(&self, byte: usize) -> usize {
        let after = self.columns.partition_point(|(at, _)| *at < byte);
        self.columns.get(after).map_or(self.end, |c| c.1)
    }

    /// The bytes of `text` that show these bytes of the line.
    pub fn shown(&self, bytes: Range<usize>) -> Range<usize> {
        let place = |byte: usize| {
            let column = self.column(byte);
            let mut at = 0;
            for (i, c) in self.text.char_indices() {
                if at >= column {
                    return i;
                }
                at += char_width(c);
            }
            self.text.len()
        };
        place(bytes.start)..place(bytes.end)
    }
}

/// The part of a line that fits, with `focus` in it.
fn cut(line: &str, focus: Range<usize>, room: usize) -> Cut {
    // Each character as it is shown: its place in the line, its column, and the text for it.
    let mut parts: Vec<(usize, usize, String)> = Vec::with_capacity(line.len());
    let mut column = 0;
    for (at, c) in line.char_indices() {
        let shown = match c {
            '\t' => "  ".to_owned(),
            // The mark at the start of a file.
            '\u{feff}' => String::new(),
            c if is_unsafe(c) => '\u{fffd}'.to_string(),
            c => c.to_string(),
        };
        let wide = width(&shown);
        parts.push((at, column, shown));
        column += wide;
    }
    let total = column;
    let column_of = |byte: usize| {
        let after = parts.partition_point(|(at, _, _)| *at < byte);
        parts.get(after).map_or(total, |part| part.1)
    };
    let (from, to) = (column_of(focus.start), column_of(focus.end));
    let mut first = 0;
    if total > room && to + 1 > room {
        // A little of what comes before it, but the start of the place in any case.
        let around = (room.saturating_sub(to - from) / 2).max(room / 4);
        first = from.saturating_sub(around).min(total - room + 1);
    }
    let last = first + room;
    let mut text = String::new();
    let mut columns = Vec::with_capacity(parts.len());
    let mut at = 0;
    if first > 0 {
        text.push('…');
        at = 1;
    }
    for (byte, column, shown) in &parts {
        let end = column + width(shown);
        // One column is for the sign that something is missing.
        let fits = if total <= last {
            end <= last
        } else {
            end < last
        };
        let is_in = (first == 0 || *column > first) && fits;
        columns.push((*byte, at));
        if is_in {
            text.push_str(shown);
            at += width(shown);
        }
    }
    if total > last {
        text.push('…');
    }
    Cut {
        text,
        columns,
        end: at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_that_fit_are_whole() {
        let whole = cut("a\tb", 0..1, 20);
        assert_eq!(whole.text, "a  b");
        assert_eq!(whole.column(0), 0);
        assert_eq!(whole.column(1), 1);
        assert_eq!(whole.column(2), 3);
        assert_eq!(whole.column(3), 4);
    }

    #[test]
    fn long_lines_are_cut_around_the_place() {
        let line: String = ('a'..='z').cycle().take(200).collect();
        for at in 0..200 {
            let part = cut(&line, at..at + 1, 40);
            assert!(width(&part.text) <= 40, "{}", part.text);
            let shown = &part.text[part.shown(at..at + 1)];
            assert_eq!(shown, &line[at..at + 1], "at {at}: {}", part.text);
            assert_eq!(part.text.starts_with('…'), !part.text.starts_with("abcd"));
        }
        // More than fits.
        let part = cut(&line, 50..180, 40);
        assert!(width(&part.text) <= 40);
        let start = part.shown(50..51);
        assert_eq!(&part.text[start], &line[50..51]);
    }

    #[test]
    fn wide_characters_take_two_columns() {
        let part = cut("大小 x", "大小 ".len().."大小 x".len(), 40);
        assert_eq!(part.column("大小 ".len()), 5);
        let long = "大".repeat(100);
        for at in 0..100 {
            let part = cut(&long, at * 3..at * 3 + 3, 31);
            assert!(width(&part.text) <= 31, "{}", part.text);
            assert_eq!(&part.text[part.shown(at * 3..at * 3 + 3)], "大");
        }
    }
}
