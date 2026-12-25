//! Changes in the text of `mosaic.toml` that leave everything else as somebody wrote it.
//!
//! A dependency can stand there in five ways: as a line under `[dependencies]`, as several lines with dots, under a
//! header of its own, at the top with dots, or in one large inline table. Inline tables can have many lines, and comments
//! in them. Whatever comes out is read again and compared with what was wanted, so in a form that nobody thought of,
//! nothing is changed instead of something wrong.

use std::ops::Range;

use mosaic_base::{FileId, Span};

use super::manifest::{Dependency, Manifest, Source, read_manifest};
use super::toml::{self, Entry, Table, quote};
use super::toml_places::{
    Form, close_gap, form, line_end, line_start, lines, range, replaced, statements,
};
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
        // The same keys, and maybe only the version is another one.
        (Some(entry), Some(Source::Git { url: old, .. }), Source::Git { url, .. }) => {
            let table = entry.value.as_table()?;
            let mut values = vec![(range(table.get("version")?.span), quote(version))];
            if old != url {
                values.push((range(table.get("git")?.span), quote(url)));
            }
            with_all(text, values)
        }
        (Some(entry), Some(Source::Path { .. }), Source::Path { path, .. }) => {
            let written = entry.value.as_table()?.get("path")?.span;
            replaced(text, range(written), &quote(path))
        }
        (Some(entry), ..) if form(text, entry) == Form::Inline => {
            let place = range(entry.value.span);
            if text[place.clone()].contains('\n') {
                file.with_other_keys(name, source, version)?
            } else {
                replaced(text, place, &value)
            }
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

    fn without(&self, name: &str) -> Option<String> {
        let dependencies = self.dependencies()?;
        let entry = self.dependency(name)?;
        if form(self.text, dependencies) == Form::Inline {
            return Some(self.without_item(dependencies, name));
        }
        let mut places = Vec::new();
        statements(self.text, entry, &mut places);
        places.sort_by_key(|part| part.start);
        let mut text = self.text.to_owned();
        for part in places.into_iter().rev() {
            let part = line_start(&text, part.start)..line_end(&text, part.end);
            let was_header = text[part.clone()].trim_start().starts_with('[');
            text.replace_range(part.clone(), "");
            if was_header {
                close_gap(&mut text, part.start);
            }
        }
        Some(text)
    }

    fn line_break(&self) -> &'static str {
        if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        }
    }

    /// Adds a dependency that isn't there, in the way that the others are written.
    fn with(&self, name: &str, value: &str, source: &Source, version: &str) -> String {
        let line_break = self.line_break();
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
        match form(self.text, dependencies) {
            Form::Inline => self.with_item(dependencies, name, value, line_break),
            Form::Header => {
                let start = line_end(self.text, range(dependencies.value.span).end);
                // The ones that stand right there, and not under a header of their own.
                let mut others: Vec<(&str, usize)> = Vec::new();
                for entry in &table.entries {
                    if form(self.text, entry) != Form::Header
                        && let Some(lines) = lines(self.text, entry)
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
                let ends = table
                    .entries
                    .iter()
                    .filter_map(|entry| lines(self.text, entry));
                let at = ends.map(|lines| lines.end).max();
                let at = at.unwrap_or(self.text.len());
                let has_headers = table
                    .entries
                    .iter()
                    .any(|entry| form(self.text, entry) == Form::Header);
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

/// What stands in an inline table: the parts of its entries, in the order of the text.
struct Item<'a> {
    /// The first part of its key.
    key: &'a str,
    /// From the first character of the key to the last one of the value.
    place: Range<usize>,
    /// The comma after it.
    comma: Option<usize>,
}

/// Inline tables, which can have several lines.
impl File<'_> {
    fn items<'t>(&self, table: &'t Entry) -> Vec<Item<'t>> {
        let entries = table.value.as_table().map(|table| &table.entries[..]);
        let mut parts = Vec::new();
        for entry in entries.unwrap_or_default() {
            let mut places = Vec::new();
            statements(self.text, entry, &mut places);
            parts.extend(places.into_iter().map(|part| (&*entry.key, part)));
        }
        parts.sort_by_key(|(_, part)| part.start);
        let mut at = range(table.value.span).start + 1;
        let items = parts.into_iter().map(|(key, part)| {
            // The part may start in the middle of a key with dots.
            let start = after_blanks(self.text, at);
            let next = after_blanks(self.text, part.end);
            let comma = self.text[next..].starts_with(',').then_some(next);
            at = comma.map_or(part.end, |comma| comma + 1);
            let place = start..part.end;
            Item { key, place, comma }
        });
        items.collect()
    }

    /// Takes out all parts of an entry. What is written in the same line goes with it if nothing else stands there, and all
    /// other comments stay.
    fn without_item(&self, table: &Entry, key: &str) -> String {
        let text = self.text;
        let (mut gone, mut commas) = (Vec::<Range<usize>>::new(), Vec::new());
        // The comma that stands before the next one, if anything does.
        let mut before = None;
        for item in self.items(table) {
            if item.key != key {
                before = item.comma;
                continue;
            }
            let mut place = item.place;
            // One comma goes along. Between it and the entry, there can be comments about something else.
            match (item.comma, before) {
                (Some(comma), _) if is_blank(&text[place.end..comma]) => place.end = comma + 1,
                (_, Some(comma)) if is_blank(&text[comma + 1..place.start]) => {
                    place.start = comma;
                    before = item.comma;
                }
                (Some(comma), _) | (None, Some(comma)) => commas.push(comma..comma + 1),
                (None, None) => {}
            }
            // Parts side by side, as in `a.git = …, a.version = …`, go as one.
            match gone.last_mut() {
                Some(last) if is_blank(&text[last.end..place.start]) => last.end = place.end,
                _ => gone.push(place),
            }
        }
        for place in &mut gone {
            let line = line_start(text, place.start)..line_end(text, place.end);
            let after = &text[place.end..line.end];
            let is_first = is_blank(&text[line.start..place.start]);
            let in_front = text[..place.start].trim_end_matches([' ', '\t']);
            if is_first && (after.trim().is_empty() || after.trim_start().starts_with('#')) {
                *place = line;
            } else if is_first || in_front.ends_with('{') {
                place.end += after.len() - after.trim_start_matches([' ', '\t']).len();
            } else {
                place.start = in_front.len();
            }
        }
        let gone = gone.into_iter().chain(commas);
        with_all(text, gone.map(|place| (place, String::new())).collect())
    }

    /// Adds an entry with a key that isn't there: in a line of its own, where it belongs from a to z, if the others have
    /// theirs.
    fn with_item(&self, table: &Entry, key: &str, value: &str, line_break: &str) -> String {
        let text = self.text;
        let braces = range(table.value.span);
        let new = format!("{key} = {value}");
        let items = self.items(table);
        let first_line = line_end(text, braces.start);
        let is_rest_empty = |at: usize| {
            let rest = text[at..line_end(text, at)].trim();
            rest.is_empty() || rest.starts_with('#')
        };
        let has_lines = first_line < braces.end && is_rest_empty(braces.start + 1);
        let Some(last) = items.last() else {
            if !has_lines {
                let end = text[..braces.end - 1].trim_end().len();
                return replaced(text, end..end, &format!(" {new}"));
            }
            let end = line_start(text, braces.end - 1);
            let outer = indentation(text, braces.start);
            return replaced(text, end..end, &format!("{outer}  {new},{line_break}"));
        };
        let after_last = last.place.end..last.place.end;
        if !has_lines {
            return replaced(text, after_last, &format!(", {new}"));
        }
        let before = if items.is_sorted_by_key(|item| item.key) {
            items.iter().rfind(|item| item.key < key)
        } else {
            Some(last)
        };
        let inner = indentation(text, items[0].place.start);
        match before {
            None => {
                let line = format!("{inner}{new},{line_break}");
                replaced(text, first_line..first_line, &line)
            }
            Some(Item {
                place,
                comma: Some(comma),
                ..
            }) if is_blank(&text[place.end..*comma]) && is_rest_empty(comma + 1) => {
                let at = line_end(text, *comma);
                replaced(text, at..at, &format!("{inner}{new},{line_break}"))
            }
            Some(Item {
                place, comma: None, ..
            }) if is_rest_empty(place.end) => {
                let at = line_end(text, place.end);
                let line = format!("{inner}{new}{line_break}");
                with_all(
                    text,
                    vec![(place.end..place.end, ",".into()), (at..at, line)],
                )
            }
            // Something else is in this line, and this is right before a comma and before the last brace.
            Some(Item { place, .. }) => replaced(text, place.end..place.end, &format!(", {new}")),
        }
    }

    /// A dependency in an inline table of several lines gets a path in the place of an address, or the other way around.
    fn with_other_keys(&self, name: &str, source: &Source, version: &str) -> Option<String> {
        let entry = self.dependency(name)?;
        let (old, key, value) = match source {
            Source::Path { path, .. } => ("git", "path", path),
            Source::Git { url, .. } => ("path", "git", url),
        };
        let items = self.items(entry);
        let place = items.iter().find(|item| item.key == old)?.place.clone();
        let text = replaced(self.text, place, &format!("{key} = {}", quote(value)));
        let file = File::read(&text);
        let entry = file.dependency(name)?;
        Some(match source {
            Source::Path { .. } => file.without_item(entry, "version"),
            Source::Git { .. } => {
                file.with_item(entry, "version", &quote(version), self.line_break())
            }
        })
    }
}

/// After spaces, line breaks and comments.
pub(crate) fn after_blanks(text: &str, mut at: usize) -> usize {
    loop {
        at = text.len() - text[at..].trim_start_matches([' ', '\t', '\r', '\n']).len();
        if !text[at..].starts_with('#') {
            return at;
        }
        at = line_end(text, at);
    }
}

/// Whether there is nothing but spaces, not even a line break.
fn is_blank(text: &str) -> bool {
    text.trim_matches([' ', '\t']).is_empty()
}

/// What stands before the first character of a line.
fn indentation(text: &str, at: usize) -> &str {
    let line = &text[line_start(text, at)..];
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// After the comments that begin in this line.
fn after_comments(text: &str, mut at: usize) -> usize {
    while text[at..].trim_start_matches([' ', '\t']).starts_with('#') {
        at = line_end(text, at);
    }
    at
}

/// The text with something else at several places, which don't overlap.
fn with_all(text: &str, mut changes: Vec<(Range<usize>, String)>) -> String {
    changes.sort_by_key(|(place, _)| place.start);
    let mut text = text.to_owned();
    for (place, by) in changes.into_iter().rev() {
        text.replace_range(place, &by);
    }
    text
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
    if let Some((_, span)) = &mut manifest.language {
        *span = nowhere();
    }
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
