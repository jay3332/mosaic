//! Problems in few words.
//!
//! It is the same report as that of `mosaic check`, in about 30 percent fewer tokens: no frames, no marks below the lines, and no
//! places in the library. What stays is what an edit needs: the line as it is, or as it should be.

use std::fmt::Write;

use mosaic_base::source::SourceFile;
use mosaic_base::{Diagnostic, Fix, FixStatus, SourceMap};
use mosaic_tools::Report;
use mosaic_tools::position::line_col;

/// How much of a line is shown.
const LINE: usize = 160;
/// How many lines a fix may bring. What it does is in its title, and `fix` can make it.
const LINES: usize = 6;
/// The longest text that is shown inside of a line.
const PART: usize = 40;

/// Problems, and how many there are.
pub fn text(report: &Report) -> String {
    let mut out = String::new();
    for problem in &report.problems {
        add(&mut out, report.sources, problem);
    }
    if !out.is_empty() {
        out.push('\n');
    }
    let _ = write!(out, "{} in {}", report.summary(), report.subject);
    if report.omitted > 0 {
        let _ = write!(out, ", {} not shown", report.omitted);
    }
    if report.fixable > 0 {
        let _ = write!(out, "; `fix` repairs {}", report.fixable);
    }
    out
}

fn add(out: &mut String, sources: &SourceMap, problem: &Diagnostic) {
    let file = sources.file(problem.span.file);
    let _ = writeln!(
        out,
        "{} {} {}: {}",
        place(file, problem.span.start),
        problem.severity.name(),
        problem.code,
        problem.message
    );
    let change = problem.fixes.first().map(|fix| change(sources, fix));
    let has_lines = change.as_ref().is_some_and(|change| change.contains('\n'));
    // An empty place at the start is about the whole file.
    if !has_lines && (!problem.span.is_empty() || problem.span.start > 0) {
        let line = file.line_text(file.line_index(problem.span.start));
        if !line.trim().is_empty() {
            let _ = writeln!(out, "  | {}", cut(line.trim()));
        }
    }
    for label in &problem.labels {
        let file = sources.file(label.span.file);
        if !file.path.starts_with("std/") {
            let _ = writeln!(out, "  {} {}", place(file, label.span.start), label.message);
        }
    }
    for note in &problem.notes {
        let _ = writeln!(out, "  {note}");
    }
    for (i, fix) in problem.fixes.iter().take(3).enumerate() {
        let word = match fix.status {
            _ if i > 0 => "or",
            FixStatus::Likely => "maybe",
            _ => "fix",
        };
        let _ = write!(out, "  {word}: {}", fix.title);
        if i == 0 {
            out.push_str(change.as_deref().unwrap_or_default());
        }
        out.push('\n');
    }
}

fn place(file: &SourceFile, offset: u32) -> String {
    let at = line_col(file, offset);
    format!("{}:{}:{}", file.path, at.line, at.col)
}

/// What a fix changes, unless its title says so: a few letters, or the lines as they will be.
fn change(sources: &SourceMap, fix: &Fix) -> String {
    let mut edits: Vec<_> = fix.edits.iter().collect();
    edits.sort_by_key(|edit| (edit.span.file, edit.span.start, edit.span.end));
    let (Some(first), Some(last)) = (edits.first(), edits.last()) else {
        return String::new();
    };
    if edits.len() == 1 && fix.title.contains(&format!("`{}`", first.text)) {
        return String::new();
    }
    let is_short =
        |text: &str| !text.trim().is_empty() && text.len() <= PART && !text.contains('\n');
    let old = sources.slice(first.span);
    if edits.len() == 1 && is_short(old) && is_short(&first.text) {
        return format!(": `{old}` -> `{}`", first.text);
    }
    if first.span.file != last.span.file {
        return String::new();
    }
    let file = sources.file(first.span.file);
    let start = file.line_start(file.line_index(first.span.start)) as usize;
    let end = file.line_index(last.span.end);
    let end = file.line_start(end) as usize + file.line_text(end).len();
    let (mut new, mut at) = (String::new(), start);
    for edit in &edits {
        new.push_str(&file.text[at..(edit.span.start as usize).max(at)]);
        new.push_str(&edit.text);
        at = at.max(edit.span.end as usize);
    }
    new.push_str(&file.text[at..end.max(at)]);
    let lines: Vec<&str> = new.lines().filter(|line| !line.trim().is_empty()).collect();
    if lines.len() > LINES {
        return String::new();
    }
    let indent = |line: &&str| line.len() - line.trim_start().len();
    let shared = lines.iter().map(indent).min().unwrap_or(0);
    let lines = lines
        .iter()
        .map(|line| format!("\n  + {}", cut(&line[shared..])));
    lines.collect()
}

fn cut(line: &str) -> String {
    match line.char_indices().nth(LINE) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_owned(),
    }
}
