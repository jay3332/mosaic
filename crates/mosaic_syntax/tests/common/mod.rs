//! What the tests share. Not every test uses all of it.
#![allow(dead_code)]

pub mod forms;

use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use mosaic_base::{Diagnostic, Edit, FileId, Severity, Span};
use mosaic_syntax::tree::Tree;
use mosaic_syntax::{Parsed, parse};

/// The time this thread has had a processor since some moment, so that a busy machine doesn't count. Only Linux tells
/// it without further dependencies; elsewhere it is the time that passes.
pub fn thread_time() -> Duration {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    std::fs::read_to_string("/proc/thread-self/schedstat")
        .ok()
        .and_then(|text| text.split(' ').next()?.parse().ok())
        .map_or_else(|| START.elapsed(), Duration::from_nanos)
}

/// The root of the repository.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every `.mos` file under `folder`, sorted.
pub fn mos_files(folder: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut folders = vec![root().join(folder)];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "mos") {
                let text = std::fs::read_to_string(&path).unwrap();
                found.push((path.display().to_string(), text));
            }
        }
    }
    found.sort();
    assert!(!found.is_empty(), "no .mos files in {folder}");
    found
}

/// Every ```` ```mosaic ```` block of a Markdown file with the line it starts on.
pub fn code_blocks(file: &str) -> Vec<(usize, String)> {
    marked_blocks(file, "mosaic")
}

/// Every block of `file` that is marked as `language`, with the line it starts on.
pub fn marked_blocks(file: &str, language: &str) -> Vec<(usize, String)> {
    let blocks = find_blocks(file, language);
    assert!(!blocks.is_empty(), "no code in {file}");
    blocks
}

/// Like [`marked_blocks`], for a file that may have none.
pub fn find_blocks(file: &str, language: &str) -> Vec<(usize, String)> {
    let text = std::fs::read_to_string(root().join(file)).unwrap();
    let mut blocks = Vec::new();
    let mut current: Option<(usize, String)> = None;
    for (i, line) in text.lines().enumerate() {
        match &mut current {
            None if line
                .split_once("```")
                .is_some_and(|(_, rest)| rest.trim_end() == language) =>
            {
                current = Some((i + 2, String::new()))
            }
            None => {}
            Some(_) if line.trim_start().starts_with("```") => blocks.extend(current.take()),
            Some((_, block)) => {
                block.push_str(line);
                block.push('\n');
            }
        }
    }
    blocks
}

/// The programs in a file, which are separated by lines with `---`.
pub fn programs(file: &str) -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    let text = std::fs::read_to_string(path).unwrap();
    let text = text.strip_suffix('\n').unwrap_or(&text);
    text.split("\n---\n").map(str::to_owned).collect()
}

pub fn parse_text(text: &str) -> Parsed {
    parse(FileId(0), text)
}

/// `line:column` of an offset, both from 1.
pub fn position(text: &str, offset: u32) -> String {
    let before = &text[..offset as usize];
    let line = before.matches('\n').count() + 1;
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    format!("{line}:{}", before[start..].chars().count() + 1)
}

/// Diagnostics as text, one per line, with notes, labels and titles of fixes.
pub fn show_diagnostics(text: &str, diagnostics: &[Diagnostic]) -> String {
    let mut out = String::new();
    for d in diagnostics {
        let severity = match d.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            _ => "note",
        };
        let place = position(text, d.span.start);
        let shown = text[d.span.start as usize..d.span.end as usize]
            .lines()
            .next()
            .unwrap_or("");
        out.push_str(&format!(
            "{place} {severity} {} at `{shown}`: {}\n",
            d.code, d.message
        ));
        for label in &d.labels {
            let place = position(text, label.span.start);
            out.push_str(&format!("    {place} {}\n", label.message));
        }
        for note in &d.notes {
            out.push_str(&format!("    note: {note}\n"));
        }
        for fix in &d.fixes {
            out.push_str(&format!("    fix ({:?}): {}\n", fix.status, fix.title));
        }
    }
    out
}

/// Applies the first fix of every diagnostic. Edits that overlap an earlier one are left out.
pub fn apply_fixes(text: &str, diagnostics: &[Diagnostic]) -> String {
    let mut edits: Vec<&Edit> = Vec::new();
    for fix in diagnostics.iter().filter_map(|d| d.fixes.first()) {
        let clash = fix.edits.iter().any(|new| {
            edits.iter().any(|old| {
                new.span.start < old.span.end && old.span.start < new.span.end
                    || (new.span == old.span && new.text != old.text)
            })
        });
        if !clash {
            for new in &fix.edits {
                if !edits.contains(&new) {
                    edits.push(new);
                }
            }
        }
    }
    apply(text, edits)
}

/// Applies edits that don't overlap.
pub fn apply(text: &str, mut edits: Vec<&Edit>) -> String {
    edits.sort_by_key(|e| (e.span.start, e.span.end));
    let mut out = String::new();
    let mut at = 0;
    for edit in edits {
        let (start, end) = (edit.span.start as usize, edit.span.end as usize);
        assert!(at <= start, "edits overlap at {start} in {text:?}");
        out.push_str(&text[at..start]);
        out.push_str(&edit.text);
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// Checks that spans lie in the file on character boundaries, and those of children inside those of parents.
pub fn check_spans(text: &str, tree: &Tree) -> Result<(), String> {
    fn inside(text: &str, span: Span) -> bool {
        span.start <= span.end
            && text.is_char_boundary(span.start as usize)
            && text.is_char_boundary(span.end as usize)
            && span.end as usize <= text.len()
    }
    // The tree may be deep, but no deeper than the parser allows.
    fn walk(text: &str, tree: &Tree, outer: Span) -> Result<(), String> {
        let mut here = outer;
        if let Some(span) = tree.span {
            if !inside(text, span) {
                return Err(format!("{} has the bad span {span:?}", tree.label));
            }
            if span.start < outer.start || span.end > outer.end {
                return Err(format!(
                    "{} at {}..{} reaches out of its parent at {}..{}",
                    tree.label, span.start, span.end, outer.start, outer.end
                ));
            }
            here = span;
        }
        tree.children.iter().try_for_each(|c| walk(text, c, here))
    }
    walk(
        text,
        tree,
        Span::new(FileId(0), 0, u32::try_from(text.len()).unwrap()),
    )
}

/// Everything that must hold for any input.
pub fn check_invariants(text: &str, parsed: &Parsed) -> Result<(), String> {
    check_spans(text, &Tree::from(&parsed.module))?;
    let inside = |span: Span| {
        span.start <= span.end && text.get(span.start as usize..span.end as usize).is_some()
    };
    for d in &parsed.diagnostics {
        let labels = d.labels.iter().map(|l| l.span);
        let edits = d.fixes.iter().flat_map(|f| f.edits.iter().map(|e| e.span));
        for span in std::iter::once(d.span).chain(labels).chain(edits) {
            if !inside(span) {
                return Err(format!(
                    "{}: {} has the bad span {span:?}",
                    d.code, d.message
                ));
            }
        }
        for fix in &d.fixes {
            let mut edits: Vec<_> = fix.edits.iter().collect();
            edits.sort_by_key(|e| (e.span.start, e.span.end));
            if edits.windows(2).any(|w| w[0].span.end > w[1].span.start) {
                return Err(format!("{}: a fix has overlapping edits", d.code));
            }
        }
    }
    // Tokens and comments are in order and cover everything but white space.
    let mut pieces: Vec<Span> = parsed.tokens.iter().map(|t| t.span).collect();
    pieces.extend(parsed.comments.iter().map(|c| c.span));
    pieces.sort_by_key(|s| (s.start, s.end));
    let mut at = 0;
    for span in pieces {
        if !inside(span) {
            return Err(format!("a token has the bad span {span:?}"));
        }
        let Some(gap) = text.get(at as usize..span.start as usize) else {
            return Err(format!("tokens overlap at {}", span.start));
        };
        // Lifetimes of Rust are no tokens. A message tells about them.
        let is_told = || {
            let mut told = parsed
                .diagnostics
                .iter()
                .filter(|d| d.code == "syntax.unexpected");
            let from = at + (gap.len() - gap.trim_start().len()) as u32;
            let to = at + gap.trim_end().len() as u32;
            told.any(|d| d.span.start <= from && to <= d.span.end)
        };
        if !gap.chars().all(|c| c.is_whitespace() || c == '\u{feff}') && !is_told() {
            return Err(format!("no token covers {gap:?} at {at}"));
        }
        at = span.end;
    }
    let in_order = parsed
        .tokens
        .windows(2)
        .all(|w| w[0].span.end <= w[1].span.start);
    if !in_order {
        return Err("tokens are out of order".to_owned());
    }
    match parsed.tokens.last() {
        Some(last) if last.span.end as usize == text.len() => Ok(()),
        _ => Err("the last token is not at the end".to_owned()),
    }
}

/// A small generator of random numbers that is the same on every machine.
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// Below `limit`, which is not 0.
    pub fn below(&mut self, limit: usize) -> usize {
        ((self.next() >> 32) as usize) % limit
    }

    pub fn pick<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.below(from.len())]
    }
}

/// Compares a file of cases with what the code gives now. Each case is a `=== name` line, the source, a `---` line and
/// the output. `UPDATE_GOLDEN=1 cargo test` rewrites the outputs.
pub fn golden(file: &str, output: impl Fn(&str) -> String) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(file);
    let text = std::fs::read_to_string(&path).unwrap();
    let mut out = String::new();
    let mut wrong = Vec::new();
    for case in text.split("\n=== ") {
        let case = case.strip_prefix("=== ").unwrap_or(case);
        let (name, rest) = case.split_once('\n').unwrap_or((case, ""));
        let (source, expected) = rest.split_once("\n---\n").unwrap_or((rest, ""));
        let source = source.trim_end_matches('\n');
        // `⏎` at the end keeps white space there visible.
        let input = source.replace("⏎", "\n");
        let actual = output(&input);
        let actual = actual.trim_end_matches('\n');
        if actual != expected.trim_end_matches('\n') {
            wrong.push(format!(
                "=== {name}\n{source}\n--- expected\n{}\n--- actual\n{actual}\n",
                expected.trim_end_matches('\n')
            ));
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!("=== {name}\n{source}\n---\n{actual}\n"));
    }
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, out).unwrap();
        return;
    }
    assert!(
        wrong.is_empty(),
        "{} of the cases in {file} changed:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
