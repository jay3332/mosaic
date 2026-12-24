//! Diagnostics as text for people and as JSON for tools.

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
        d.message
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
        let _ = writeln!(out, "  {dim}note:{reset} {note}");
    }
    for fix in &d.fixes {
        let _ = writeln!(
            out,
            "  {}fix ({}):{reset} {}",
            s.code("\x1b[32m"),
            fix.status.name(),
            fix.title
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
        file.path, at.line, at.col
    );
    let _ = writeln!(out, "{dim}{number} |{reset} {}", line.replace('\t', " "));
    let before = at.col as usize - 1;
    let line_end = file.line_start(at.line as usize - 1) as usize + line.len();
    let end = (span.end as usize).min(line_end).max(span.start as usize);
    let width = file
        .text
        .get(span.start as usize..end)
        .map_or(1, |t| t.chars().count())
        .max(1);
    let _ = writeln!(
        out,
        "{pad} {dim}|{reset} {}{tint}{} {message}{reset}",
        " ".repeat(before),
        "^".repeat(width)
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
}
