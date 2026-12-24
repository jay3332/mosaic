//! Changes in the text of `mosaic.toml` that leave everything else as somebody wrote it.
//!
//! A dependency can stand there in five ways: as a line under `[dependencies]`, as several lines with dots, under a
//! header of its own, at the top with dots, or in one large inline table. Whatever comes out is read again and compared
//! with what was wanted, so in a form that nobody thought of, nothing is changed instead of something wrong.

use std::ops::Range;

use mosaic_base::{FileId, Span};

use super::manifest::{Dependency, Manifest, Source, read_manifest};
use super::toml::{self, Entry, Table, quote};
use super::version::Version;

/// The text with a dependency added or changed. `version` is how the version is written, and has no meaning for a path.
///
/// Nothing if that isn't possible, or if the text has mistakes.
pub(crate) fn set(text: &str, name: &str, source: &Source, version: &str) -> Option<String> {
    let old = plain(text)?;
    let mut wanted = old.clone();
    let new = Dependency {
        name: name.to_owned(),
        span: nowhere(),
        source: without_spans(source.clone()),
    };
    match wanted.dependencies.iter_mut().find(|old| old.name == name) {
        Some(old) => *old = new,
        None => wanted.dependencies.push(new),
    }

    let file = File::read(text);
    let entry = file.dependency(name);
    let before = old.dependencies.iter().find(|old| old.name == name);
    let value = match source {
        Source::Path { path, .. } => format!("{{ path = {} }}", quote(path)),
        Source::Git { url, .. } => {
            format!("{{ git = {}, version = {} }}", quote(url), quote(version))
        }
    };
    let changed = match (entry, before.map(|before| &before.source), source) {
        // Only the version is another one.
        (Some(entry), Some(Source::Git { url: old, .. }), Source::Git { url, .. })
            if old == url =>
        {
            let written = entry.value.as_table()?.get("version")?.span;
            replaced(text, range(written), &quote(version))
        }
        (Some(entry), ..) if file.form(entry) == Form::Inline => {
            replaced(text, range(entry.value.span), &value)
        }
        (Some(_), ..) => {
            let without = file.without(name)?;
            File::read(&without).with(name, &value, source, version)
        }
        (None, ..) => file.with(name, &value, source, version),
    };
    is_as_wanted(&changed, wanted).then_some(changed)
}

/// The text without a dependency. Nothing if it isn't there, or if the text has mistakes.
pub(crate) fn remove(text: &str, name: &str) -> Option<String> {
    let mut wanted = plain(text)?;
    wanted.dependencies.retain(|old| old.name != name);
    let changed = File::read(text).without(name)?;
    is_as_wanted(&changed, wanted).then_some(changed)
}

/// How a table is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Form {
    /// `[a]`
    Header,
    /// `{ b = 1 }`
    Inline,
    /// By what is in it: `a.b = 1` or `[a.b]`.
    Implied,
    /// It isn't a table.
    Value,
}

struct File<'a> {
    text: &'a str,
    root: Table,
}

impl<'a> File<'a> {
    fn read(text: &'a str) -> Self {
        let (root, _) = toml::read(FileId(0), text);
        Self { text, root }
    }

    fn dependencies(&self) -> Option<&Entry> {
        let mut entries = self.root.entries.iter();
        entries.find(|entry| entry.key == "dependencies")
    }

    fn dependency(&self, name: &str) -> Option<&Entry> {
        let table = self.dependencies()?.value.as_table()?;
        table.entries.iter().find(|entry| entry.key == name)
    }

    fn form(&self, entry: &Entry) -> Form {
        if entry.value.as_table().is_none() {
            return Form::Value;
        }
        match self.text.as_bytes().get(entry.value.span.start as usize) {
            Some(b'[') => Form::Header,
            Some(b'{') => Form::Inline,
            _ => Form::Implied,
        }
    }

    /// The places from the first character of a key to the last one of its value that an entry consists of, and the
    /// headers. For a key with dots, only its last part counts.
    fn statements(&self, entry: &Entry, into: &mut Vec<Range<usize>>) {
        let form = self.form(entry);
        match form {
            Form::Value | Form::Inline => {
                into.push(range(entry.span).start..range(entry.value.span).end);
            }
            Form::Header => into.push(range(entry.value.span)),
            Form::Implied => {}
        }
        if let (Form::Header | Form::Implied, Some(table)) = (form, entry.value.as_table()) {
            for entry in &table.entries {
                self.statements(entry, into);
            }
        }
    }

    /// The whole lines from the first to the last statement of an entry.
    fn lines(&self, entry: &Entry) -> Option<Range<usize>> {
        let mut statements = Vec::new();
        self.statements(entry, &mut statements);
        let start = statements.iter().map(|part| part.start).min()?;
        let end = statements.iter().map(|part| part.end).max()?;
        Some(line_start(self.text, start)..line_end(self.text, end))
    }

    fn without(&self, name: &str) -> Option<String> {
        let entry = self.dependency(name)?;
        let mut statements = Vec::new();
        self.statements(entry, &mut statements);
        statements.sort_by_key(|part| part.start);
        let is_inline = self.form(self.dependencies()?) == Form::Inline;
        let mut text = self.text.to_owned();
        for part in statements.into_iter().rev() {
            let part = if is_inline {
                item(&text, part)
            } else {
                line_start(&text, part.start)..line_end(&text, part.end)
            };
            let was_header = text[part.clone()].trim_start().starts_with('[');
            text.replace_range(part.clone(), "");
            if was_header {
                close_gap(&mut text, part.start);
            }
        }
        Some(text)
    }

    /// Adds a dependency that isn't there, in the way that the others are written.
    fn with(&self, name: &str, value: &str, source: &Source, version: &str) -> String {
        let line_break = if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let Some(dependencies) = self.dependencies() else {
            let gap = if self.text.trim().is_empty() {
                ""
            } else {
                line_break
            };
            let lines = format!("{gap}[dependencies]{line_break}{name} = {value}{line_break}");
            return self.with_lines(self.text.len(), &lines, line_break);
        };
        let empty = Table::default();
        let table = dependencies.value.as_table().unwrap_or(&empty);
        match self.form(dependencies) {
            Form::Inline => {
                let inside = range(dependencies.value.span);
                let inner = &self.text[inside.start..inside.end - 1];
                let end = inside.start + inner.trim_end().len();
                let comma = if table.entries.is_empty() { " " } else { ", " };
                replaced(self.text, end..end, &format!("{comma}{name} = {value}"))
            }
            Form::Header => {
                let start = line_end(self.text, range(dependencies.value.span).end);
                // The ones that stand right there, and not under a header of their own.
                let mut others: Vec<(&str, usize)> = Vec::new();
                for entry in &table.entries {
                    if self.form(entry) != Form::Header
                        && let Some(lines) = self.lines(entry)
                        && lines.start >= start
                    {
                        others.push((&entry.key, lines.end));
                    }
                }
                // In a list from a to z, it goes where it belongs, and otherwise to the end.
                let before = if others.is_sorted() {
                    others.iter().rfind(|(other, _)| *other < name)
                } else {
                    others.last()
                };
                let at = match before {
                    Some((_, end)) => *end,
                    None if others.is_empty() => after_comments(self.text, start),
                    None => start,
                };
                let line = format!("{name} = {value}{line_break}");
                self.with_lines(at, &line, line_break)
            }
            Form::Implied | Form::Value => {
                let ends = table.entries.iter().filter_map(|entry| self.lines(entry));
                let at = ends.map(|lines| lines.end).max();
                let at = at.unwrap_or(self.text.len());
                let has_headers = table
                    .entries
                    .iter()
                    .any(|entry| self.form(entry) == Form::Header);
                let lines = match source {
                    _ if !has_headers => format!("dependencies.{name} = {value}{line_break}"),
                    Source::Path { path, .. } => format!(
                        "{line_break}[dependencies.{name}]{line_break}path = {}{line_break}",
                        quote(path)
                    ),
                    Source::Git { url, .. } => format!(
                        "{line_break}[dependencies.{name}]{line_break}git = {}{line_break}version = {}{line_break}",
                        quote(url),
                        quote(version)
                    ),
                };
                self.with_lines(at, &lines, line_break)
            }
        }
    }

    fn with_lines(&self, at: usize, lines: &str, line_break: &str) -> String {
        // The last line may have no end.
        let is_open =
            at > 0 && !self.text[..at].ends_with('\n') && !self.text[..at].ends_with('\u{feff}');
        let first = if is_open { line_break } else { "" };
        replaced(self.text, at..at, &format!("{first}{lines}"))
    }
}

/// An entry of an inline table, with the comma that goes with it.
fn item(text: &str, part: Range<usize>) -> Range<usize> {
    // What stands before the last part of a key with dots.
    let start = text[..part.start]
        .rfind([',', '{'])
        .map_or(part.start, |at| at + 1);
    if text[..start].ends_with(',') {
        return start - 1..part.end;
    }
    let after = &text[part.end..];
    match after.trim_start().strip_prefix(',') {
        Some(rest) => start..text.len() - rest.len(),
        None => start..part.end,
    }
}

/// Where a section was taken out, one empty line stays between its neighbours, and none at the end.
fn close_gap(text: &mut String, at: usize) {
    let is_after_gap = {
        let before = &text[..at];
        let line = before.strip_suffix('\n').unwrap_or(before);
        before.is_empty() || line.is_empty() || line.ends_with('\n') || line.ends_with("\n\r")
    };
    if is_after_gap {
        let rest = text[at..].trim_start_matches(['\r', '\n']).len();
        let end = text.len() - rest;
        text.replace_range(at..end, "");
    }
    if text[at..].is_empty() {
        let line_break = if text.ends_with("\r\n") { "\r\n" } else { "\n" };
        let len = text.trim_end_matches(['\r', '\n']).len();
        text.truncate(len);
        if !text.is_empty() {
            text.push_str(line_break);
        }
    }
}

/// After the comments that begin in this line.
fn after_comments(text: &str, mut at: usize) -> usize {
    while text[at..].trim_start_matches([' ', '\t']).starts_with('#') {
        at = line_end(text, at);
    }
    at
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |end| end + 1)
}

/// After the line break.
fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |len| at + len + 1)
}

fn replaced(text: &str, range: Range<usize>, by: &str) -> String {
    [&text[..range.start], by, &text[range.end..]].concat()
}

fn range(span: Span) -> Range<usize> {
    span.start as usize..span.end as usize
}

// Comparing.

fn is_as_wanted(text: &str, mut wanted: Manifest) -> bool {
    let Some(mut found) = plain(text) else {
        return false;
    };
    for manifest in [&mut found, &mut wanted] {
        manifest.dependencies.sort_by(|a, b| a.name.cmp(&b.name));
    }
    found == wanted
}

/// What the text says, without places. Nothing if it has mistakes.
fn plain(text: &str) -> Option<Manifest> {
    let (mut manifest, errors) = read_manifest(FileId(0), text);
    if !errors.is_empty() {
        return None;
    }
    manifest.source_span = nowhere();
    for dependency in &mut manifest.dependencies {
        dependency.span = nowhere();
        dependency.source = without_spans(dependency.source.clone());
    }
    for link in &mut manifest.links {
        link.span = nowhere();
    }
    Some(manifest)
}

fn without_spans(source: Source) -> Source {
    let span = nowhere();
    match source {
        Source::Path { path, .. } => Source::Path { path, span },
        Source::Git { url, version, .. } => Source::Git { url, version, span },
    }
}

pub(crate) fn nowhere() -> Span {
    Span::new(FileId(0), 0, 0)
}

/// A version as people write it in a dependency: `2.1`, and `2.1.3` where the last number matters.
pub(crate) fn short(version: Version) -> String {
    let Version {
        major,
        minor,
        patch,
    } = version;
    if patch == 0 {
        format!("{major}.{minor}")
    } else {
        version.to_string()
    }
}
