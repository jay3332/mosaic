//! Diagnostics as text for people and as JSON for tools.

use std::borrow::Cow;
use std::fmt::Write as _;

use crate::diagnostic::{Diagnostic, Severity};
use crate::json::Json;
use crate::obj;
use crate::source::{SourceMap, Span};

struct Style {
    on: bool,
}

impl Style {
    const fn code(&self, code: &'static str) -> &'static str {
        if self.on { code } else { "" }
    }
}

/// Whether a character does something to a terminal instead of being shown: it controls the terminal, ends a line, or turns the
/// direction of the text around it.
fn is_unsafe(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// A text as a terminal can show it, with `<U+202E>` for a character that would do something else.
fn printable(text: &str) -> Cow<'_, str> {
    if !text.contains(is_unsafe) {
        return text.into();
    }
    let mut out = String::with_capacity(text.len() + 16);
    for c in text.chars() {
        match c {
            '\t' => out.push(' '),
            '\n' => out.push('\n'),
            c if is_unsafe(c) => {
                let _ = write!(out, "<U+{:04X}>", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.into()
}

/// How many columns a part of a line takes.
fn columns(text: &str) -> usize {
    printable(text).chars().count()
}

/// Shows a diagnostic for people, with the source line underneath.
pub fn text(map: &SourceMap, d: &Diagnostic, color: bool) -> String {
    let s = Style { on: color };
    let (bold, dim, reset) = (s.code("\x1b[1m"), s.code("\x1b[2m"), s.code("\x1b[0m"));
    let tint = s.code(match d.severity {
        Severity::Error => "\x1b[31m",
        Severity::Warning => "\x1b[33m",
        Severity::Info => "\x1b[36m",
    });
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{bold}{tint}{}[{}]{reset}{bold}: {}{reset}",
        d.severity.name(),
        d.code,
        printable(&d.message)
    );
    snippet(&mut out, map, d.span, "", tint, dim, reset);
    for label in &d.labels {
        snippet(
            &mut out,
            map,
            label.span,
            &label.message,
            s.code("\x1b[36m"),
            dim,
            reset,
        );
    }
    for note in &d.notes {
        let _ = writeln!(out, "  {dim}note:{reset} {}", printable(note));
    }
    for fix in &d.fixes {
        let _ = writeln!(
            out,
            "  {}fix ({}):{reset} {}",
            s.code("\x1b[32m"),
            fix.status.name(),
            printable(&fix.title)
        );
    }
    out
}

fn snippet(
    out: &mut String,
    map: &SourceMap,
    span: Span,
    message: &str,
    tint: &str,
    dim: &str,
    reset: &str,
) {
    let file = map.file(span.file);
    let at = file.line_col(span.start);
    let line = file.line_text(at.line as usize - 1);
    let number = at.line.to_string();
    let pad = " ".repeat(number.len());
    let _ = writeln!(
        out,
        "{pad}{dim}-->{reset} {}:{}:{}",
        printable(&file.path),
        at.line,
        at.col
    );
    let _ = writeln!(out, "{dim}{number} |{reset} {}", printable(line));
    let start = file.line_start(at.line as usize - 1);
    let inside = |offset: u32| ((offset - start) as usize).min(line.len());
    let (from, to) = (inside(span.start), inside(span.end.max(span.start)));
    let before = columns(line.get(..from).unwrap_or(line));
    let width = line.get(from..to).map_or(1, columns).max(1);
    let _ = writeln!(
        out,
        "{pad} {dim}|{reset} {}{tint}{} {message}{reset}",
        " ".repeat(before),
        "^".repeat(width),
        message = printable(message)
    );
}

fn range(map: &SourceMap, span: Span) -> Json {
    let file = map.file(span.file);
    let (from, to) = (file.line_col(span.start), file.line_col(span.end));
    obj! {
        "file" => file.path.as_str(),
        "line" => from.line, "col" => from.col,
        "end_line" => to.line, "end_col" => to.col,
        "start" => span.start, "end" => span.end,
    }
}

/// A diagnostic as JSON, in the stable schema described in `docs/tools/json.md`.
pub fn json(map: &SourceMap, d: &Diagnostic) -> Json {
    let mut fields = vec![
        ("code".to_string(), Json::from(d.code)),
        ("severity".into(), d.severity.name().into()),
        ("message".into(), d.message.as_str().into()),
        ("at".into(), map.locate(d.span).into()),
        ("range".into(), range(map, d.span)),
    ];
    if !d.labels.is_empty() {
        let labels = d.labels.iter().map(|l| {
            obj! { "message" => l.message.as_str(), "at" => map.locate(l.span), "range" => range(map, l.span) }
        });
        fields.push(("related".into(), Json::Arr(labels.collect())));
    }
    if !d.notes.is_empty() {
        fields.push((
            "notes".into(),
            Json::Arr(d.notes.iter().map(|n| n.as_str().into()).collect()),
        ));
    }
    for (key, value) in &d.data {
        fields.push((
            (*key).into(),
            Json::parse(value).unwrap_or_else(|_| value.as_str().into()),
        ));
    }
    if !d.fixes.is_empty() {
        let fixes = d.fixes.iter().map(|fix| {
            let edits = fix.edits.iter().map(|e| {
                let mut edit = range(map, e.span);
                if let Json::Obj(fields) = &mut edit {
                    fields.push(("text".into(), e.text.as_str().into()));
                }
                edit
            });
            obj! { "title" => fix.title.as_str(), "status" => fix.status.name(), "edits" => Json::Arr(edits.collect()) }
        });
        fields.push(("fixes".into(), Json::Arr(fixes.collect())));
    }
    Json::Obj(fields)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic::FixStatus;

    #[test]
    fn both_forms() {
        let mut map = SourceMap::new();
        let file = map.add("a.mos", "let x = tru\n");
        let span = Span::new(file, 8, 11);
        let d = Diagnostic::error("name.unknown", span, "nothing is named `tru`").fix(
            FixStatus::Certain,
            "change it to `true`",
            span,
            "true",
        );
        let shown = text(&map, &d, false);
        assert!(
            shown.contains("a.mos:1:9") && shown.contains("        ^^^"),
            "{shown}"
        );
        let j = json(&map, &d);
        assert_eq!(
            j.at("fixes.0.edits.0.text").and_then(Json::as_str),
            Some("true")
        );
        assert_eq!(j.at("range.line").and_then(Json::as_i64), Some(1));
    }

    /// What controls the terminal or turns text is shown and not done, and the marks stand below the right place.
    #[test]
    fn no_character_does_something() {
        let mut map = SourceMap::new();
        let source = "let\ta = \"\u{202e}b\u{1b}[31m\" + tru\r\n";
        let file = map.add("a\u{1b}.mos", source);
        let find = |part: &str| {
            let start = source.find(part).unwrap() as u32;
            Span::new(file, start, start + part.len() as u32)
        };
        let d = Diagnostic::error("name.unknown", find("tru"), "`\u{202e}` and `tru`")
            .label(find("\u{202e}b"), "\u{2066}here")
            .note("one\ntwo\u{7}")
            .fix(FixStatus::Certain, "change \u{200f}", find("tru"), "true");
        let line = "1 | let a = \"<U+202E>b<U+001B>[31m\" + tru";
        let wanted = format!(
            "error[name.unknown]: `<U+202E>` and `tru`
 --> a<U+001B>.mos:1:21
{line}
  | {}^^^ 
 --> a<U+001B>.mos:1:10
{line}
  | {}^^^^^^^^^ <U+2066>here
  note: one
two<U+0007>
  fix (certain): change <U+200F>
",
            // Below what they are about, after the number of the line.
            " ".repeat(line.find("tru").unwrap() - 4),
            " ".repeat(line.find("<U+202E>").unwrap() - 4),
        );
        assert_eq!(text(&map, &d, false), wanted);
    }

    /// Whatever is in a line and wherever the place ends, the marks are below it.
    #[test]
    fn marks_in_any_line() {
        let pieces = [
            "\t", "a", "漢", "🦊", "e\u{301}", "\u{202e}", "\u{1b}", "\r", "\r\n", "\n", " ",
            "\u{2028}", "\0",
        ];
        let mut seed = 9u64;
        let mut random = |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        for _ in 0..5000 {
            let count = random(12);
            let source: String = (0..count).map(|_| pieces[random(pieces.len())]).collect();
            let mut map = SourceMap::new();
            let file = map.add("a.mos", source.as_str());
            let ends = (0..=source.len()).filter(|at| source.is_char_boundary(*at));
            let ends: Vec<usize> = ends.collect();
            let (a, b) = (ends[random(ends.len())], ends[random(ends.len())]);
            let (from, to) = (a.min(b), a.max(b));
            let d = Diagnostic::error("a.b", Span::new(file, from as u32, to as u32), "c");
            let shown = text(&map, &d, false);
            let lines: Vec<&str> = shown.split('\n').collect();
            assert!(!shown.replace('\n', "").contains(is_unsafe), "{shown:?}");
            assert_eq!(lines.len(), 5, "{source:?} {from}..{to}: {shown}");
            let line = lines[2].split_once("| ").unwrap().1;
            let marks = lines[3].split_once("| ").unwrap().1.trim_end();
            let before = marks.len() - marks.trim_start().len();
            let marked = line.chars().skip(before).take(marks.len() - before);
            // What is marked, up to the end of the first line. At the end of one there is a single mark.
            let start = source[..from].rfind('\n').map_or(0, |at| at + 1);
            let end = source[from..]
                .find('\n')
                .map_or(source.len(), |at| from + at);
            let end = source[..end].trim_end_matches('\r').len().max(start);
            let (from, to) = (from.min(end), to.min(end));
            let expected = printable(&source[from..to]);
            let ahead = printable(&source[start..from]).chars().count();
            assert_eq!(before, ahead, "{source:?} {from}..{to}: {shown}");
            match expected.is_empty() {
                true => assert_eq!(marks.trim_start(), "^", "{source:?} {from}..{to}: {shown}"),
                false => assert_eq!(marked.collect::<String>(), expected, "{source:?}: {shown}"),
            }
        }
    }
}
