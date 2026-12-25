//! Changes in the text of a file that leave everything else as somebody wrote it.
//!
//! Whatever comes out is read again and compared with what was wanted, so in a form that nobody thought of, nothing is changed instead of
//! something wrong.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::ops::Range;

use mosaic_base::FileId;
use mosaic_package::toml::{self, Kind, Table, Value, quote};
use mosaic_package::toml_places::{
    Form, close_gap, form, line_end, line_start, lines, range, replaced, statements,
};

use super::message::{Message, Part};
use super::read::Said;

/// A translation for [`set`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct New {
    /// The component, function, type, service or constant in which it counts. `None` is everywhere.
    pub scope: Option<String>,
    /// The text of the program.
    pub text: Message,
    /// The translation. [`Said::Nothing`] makes an entry that is still to be translated.
    pub said: Said,
}

/// The text of a file with translations added, or changed if they are there. New ones go behind the others of their scope.
///
/// Nothing if the file has mistakes in its TOML.
pub fn set(text: &str, new: &[New]) -> Option<String> {
    let mut wanted = plain(text)?;
    // If a text is there twice, the last one counts.
    let mut seen = HashSet::new();
    let mut last: Vec<&New> = new.iter().rev().collect();
    last.retain(|new| seen.insert((&new.scope, &new.text)));
    last.reverse();
    for new in &last {
        wanted.insert((new.scope.clone(), new.text.clone()), new.said.to_string());
    }

    let line_break = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let doc = Doc::read(text);
    let entries = doc.entries();
    let mut changes: Vec<(Range<usize>, String)> = Vec::new();
    let mut add: Vec<&New> = Vec::new();
    let mut gone: Vec<(Option<&str>, &Message)> = Vec::new();
    for new in last {
        let scope = new.scope.as_deref();
        match entries.get(&(scope, new.text.clone())) {
            Some(entry) if matches!(form(text, entry), Form::Value | Form::Inline) => {
                changes.push((range(entry.value.span), new.said.to_string()));
            }
            found => {
                if found.is_some() {
                    gone.push((scope, &new.text));
                }
                add.push(new);
            }
        }
    }
    changes.sort_by_key(|(place, _)| place.start);
    let mut changed = text.to_owned();
    for (place, value) in changes.into_iter().rev() {
        changed.replace_range(place, &value);
    }
    let mut changed = without(&changed, &gone);

    // First those with headers, because a text may have to go under one of them.
    let mut scopes: Vec<&str> = Vec::new();
    for scope in add.iter().filter_map(|new| new.scope.as_deref()) {
        if !scopes.contains(&scope) {
            scopes.push(scope);
        }
    }
    for scope in scopes {
        let mut lines: Vec<(String, String)> = Vec::new();
        // A text and a component can have the same name, and TOML has only one place for it. Then the text goes under the header.
        let name = Message::new([Part::Text(scope.to_owned())]);
        let doc = Doc::read(&changed);
        if let Some(entry) = doc.root.entries.iter().find(|entry| entry.key == scope)
            && doc.inside(entry).is_none()
        {
            lines.push((String::new(), written(&entry.value)));
            changed = without(&changed, &[(None, &name)]);
        }
        let own = add.iter().filter(|new| new.scope.as_deref() == Some(scope));
        lines.extend(own.map(|new| (new.text.to_string(), new.said.to_string())));
        changed = Doc::read(&changed).with(Some(scope), &lines, line_break);
    }
    let doc = Doc::read(&changed);
    let is_scope = |name: &str| {
        let mut entries = doc.root.entries.iter();
        entries.any(|entry| entry.key == name && doc.inside(entry).is_some())
    };
    let own = add.iter().filter(|new| new.scope.is_none());
    let own = own.map(|new| (new.text.to_string(), new.said.to_string()));
    let (under, lines): (Vec<_>, Vec<_>) = own.partition(|(text, _)| is_scope(text));
    let mut changed = doc.with(None, &lines, line_break);
    for (scope, value) in under {
        let line = [(String::new(), value)];
        changed = Doc::read(&changed).with(Some(&scope), &line, line_break);
    }
    is_as_wanted(&changed, wanted).then_some(changed)
}

/// The text of a file without the entries of some texts. A header under which nothing is left goes too, and a comment above an entry if
/// it is about nothing else.
///
/// Nothing if one of them isn't there, or if the file has mistakes in its TOML.
pub fn remove(text: &str, old: &[(Option<&str>, &Message)]) -> Option<String> {
    let mut wanted = plain(text)?;
    for (scope, message) in old {
        wanted.remove(&(scope.map(str::to_owned), (*message).clone()))?;
    }
    let changed = without(text, old);
    is_as_wanted(&changed, wanted).then_some(changed)
}

fn without(text: &str, old: &[(Option<&str>, &Message)]) -> String {
    let doc = Doc::read(text);
    let entries = doc.entries();
    let mut places = Vec::new();
    // Tables that may have nothing left: those of the components, and those with the name of a text.
    let mut scopes: BTreeSet<String> = BTreeSet::new();
    for (scope, message) in old {
        if let Some(entry) = entries.get(&(*scope, (*message).clone())) {
            statements(text, entry, &mut places);
        }
        scopes.insert(scope.map_or_else(|| message.to_string(), str::to_owned));
    }
    places.sort_by_key(|place| place.start);
    let mut text = text.to_owned();
    for place in places.into_iter().rev() {
        cut(&mut text, place);
    }
    let doc = Doc::read(&text);
    let mut headers: Vec<Range<usize>> = Vec::new();
    for entry in &doc.root.entries {
        let is_empty = entry
            .value
            .as_table()
            .is_some_and(|table| table.entries.is_empty());
        if is_empty && scopes.contains(&entry.key) && form(&text, entry) == Form::Header {
            headers.push(range(entry.value.span));
        }
    }
    headers.sort_by_key(|place| place.start);
    for header in headers.into_iter().rev() {
        cut(&mut text, header);
    }
    text
}

/// Takes out the lines of a statement, with the comment that belongs to it.
fn cut(text: &mut String, place: Range<usize>) {
    let mut start = line_start(text, place.start);
    let end = line_end(text, place.end);
    let is_header = text[place].starts_with('[');
    let above = above_comments(text, start);
    let next = text[end..].lines().next().unwrap_or("").trim_start();
    // A comment may be about several entries, or about the section that comes.
    if above < start && (next.is_empty() || next.starts_with(['#', '['])) {
        start = above;
    }
    let is_block =
        start == 0 || text[..start].ends_with("\n\n") || text[..start].ends_with("\n\r\n");
    text.replace_range(start..end, "");
    if is_header || is_block {
        close_gap(text, start);
    }
}

/// Where the comments begin that end right before a line.
fn above_comments(text: &str, line: usize) -> usize {
    let mut start = line;
    while start > 0 {
        let before = line_start(text, start - 1);
        if !text[before..start].trim_start().starts_with('#') {
            break;
        }
        start = before;
    }
    start
}

struct Doc<'a> {
    text: &'a str,
    root: Table,
}

impl<'a> Doc<'a> {
    fn read(text: &'a str) -> Self {
        let (root, _) = toml::read(FileId(0), text);
        Self { text, root }
    }

    /// The entries of a component.
    fn inside<'t>(&self, entry: &'t toml::Entry) -> Option<&'t Table> {
        let is_scope = is_name(&entry.key) && form(self.text, entry) != Form::Inline;
        entry.value.as_table().filter(|_| is_scope)
    }

    /// All entries, by their scopes and texts. Those that can't be read are left out.
    fn entries(&self) -> HashMap<(Option<&str>, Message), &toml::Entry> {
        let mut entries = HashMap::new();
        for entry in &self.root.entries {
            let Some(table) = self.inside(entry) else {
                entries.extend(Message::read(&entry.key).map(|text| ((None, text), entry)));
                continue;
            };
            for inside in &table.entries {
                let scope = Some(entry.key.as_str());
                entries.extend(if inside.key.is_empty() {
                    let name = Message::new([Part::Text(entry.key.clone())]);
                    Ok(((None, name), inside))
                } else {
                    Message::read(&inside.key).map(|text| ((scope, text), inside))
                });
            }
        }
        entries
    }

    /// Adds lines for texts that aren't there, in the way that the others of a scope are written.
    fn with(&self, scope: Option<&str>, new: &[(String, String)], line_break: &str) -> String {
        if new.is_empty() {
            return self.text.to_owned();
        }
        let lines_after = |before: &str| -> String {
            let line = |(name, value): &(String, String)| {
                format!("{before}{} = {value}{line_break}", quote(name))
            };
            new.iter().map(line).collect()
        };
        let mut headers = Vec::new();
        let mut others = Vec::new();
        for entry in &self.root.entries {
            statements(self.text, entry, &mut headers);
        }
        headers.retain(|place| self.text[place.clone()].starts_with('['));
        let first_header = headers.iter().map(|place| place.start).min();

        let Some(name) = scope else {
            // Those without a header stand before the first one.
            let limit = first_header.unwrap_or(self.text.len());
            for entry in &self.root.entries {
                statements(self.text, entry, &mut others);
            }
            others.retain(|place| place.start < limit);
            if let Some(end) = others.iter().map(|place| place.end).max() {
                return self.insert(line_end(self.text, end), &lines_after(""), line_break);
            }
            return match first_header {
                Some(header) => {
                    let lines = lines_after("") + line_break;
                    let header = line_start(self.text, header);
                    let comments = above_comments(self.text, header);
                    // A comment at the top is about the file.
                    let at = if comments == 0 { header } else { comments };
                    self.insert(at, &lines, line_break)
                }
                None => self.insert(self.text.len(), &lines_after(""), line_break),
            };
        };

        let entry = self.root.entries.iter().find(|entry| entry.key == name);
        let table = entry.and_then(|entry| Some((entry, self.inside(entry)?)));
        if let Some((entry, table)) = table {
            let is_header = form(self.text, entry) == Form::Header;
            let start = if is_header {
                line_end(self.text, range(entry.value.span).end)
            } else {
                0
            };
            let ends = table
                .entries
                .iter()
                .filter(|entry| form(self.text, entry) != Form::Header)
                .filter_map(|entry| lines(self.text, entry))
                .filter(|lines| lines.start >= start);
            match ends.map(|lines| lines.end).max() {
                Some(end) if is_header => return self.insert(end, &lines_after(""), line_break),
                Some(end) => {
                    let before = key(name) + ".";
                    return self.insert(end, &lines_after(&before), line_break);
                }
                None if is_header => return self.insert(start, &lines_after(""), line_break),
                None => {}
            }
        }
        let gap = if self.text.trim().is_empty() {
            ""
        } else {
            line_break
        };
        let lines = format!("{gap}[{}]{line_break}{}", key(name), lines_after(""));
        self.insert(self.text.len(), &lines, line_break)
    }

    fn insert(&self, at: usize, lines: &str, line_break: &str) -> String {
        // The last line may have no end.
        let before = self.text[..at].trim_start_matches('\u{feff}');
        let first = if before.is_empty() || before.ends_with('\n') {
            ""
        } else {
            line_break
        };
        replaced(self.text, at..at, &format!("{first}{lines}"))
    }
}

/// Whether a table with this name is one for the texts of a component, function, type, service or constant.
pub(super) fn is_name(key: &str) -> bool {
    !key.is_empty()
        && !key.starts_with(|c: char| c.is_ascii_digit())
        && key.chars().all(unicode_ident::is_xid_continue)
}

/// As it is written in a file.
impl fmt::Display for Said {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Said::Nothing => f.write_str("\"\""),
            Said::Text(text) => f.write_str(&quote(&text.to_string())),
            Said::Forms(forms) => {
                if let Some(by) = &forms.by {
                    write!(f, "{{ {} = ", quote(&by.to_string()))?;
                }
                f.write_str("{ ")?;
                for (i, (case, said)) in forms.cases.iter().enumerate() {
                    let comma = if i == 0 { "" } else { ", " };
                    write!(f, "{comma}{} = {said}", key(&case.name()))?;
                }
                f.write_str(if forms.by.is_some() { " } }" } else { " }" })
            }
        }
    }
}

/// A key, with quotes if it needs them.
fn key(name: &str) -> String {
    let is_bare = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-');
    if !name.is_empty() && name.bytes().all(is_bare) {
        name.to_owned()
    } else {
        quote(name)
    }
}

// Comparing.

/// What a file says, without places: the scope and the text of each entry with its value, in the form that [`Said`] has.
type Plain = HashMap<(Option<String>, Message), String>;

fn is_as_wanted(text: &str, wanted: Plain) -> bool {
    plain(text) == Some(wanted)
}

/// Nothing if the text has mistakes.
fn plain(text: &str) -> Option<Plain> {
    let (root, errors) = toml::read(FileId(0), text);
    let doc = Doc { text, root };
    let entries = doc.entries();
    let is_table = |entry: &&toml::Entry| doc.inside(entry).is_some();
    let (tables, others): (Vec<_>, Vec<_>) = doc.root.entries.iter().partition(is_table);
    let inside = tables
        .iter()
        .filter_map(|entry| Some(entry.value.as_table()?.entries.len()));
    // A text that is there twice with other spaces in its holes, or one that can't be read.
    if !errors.is_empty() || entries.len() != others.len() + inside.sum::<usize>() {
        return None;
    }
    let plain = |((scope, text), entry): ((Option<&str>, Message), &toml::Entry)| {
        ((scope.map(str::to_owned), text), written(&entry.value))
    };
    Some(entries.into_iter().map(plain).collect())
}

/// A value on one line, with holes in the form that [`Message`] gives them.
fn written(value: &Value) -> String {
    let text = |text: &str| {
        let message = Message::read(text).map(|message| message.to_string());
        message.unwrap_or_else(|_| text.to_owned())
    };
    match &value.kind {
        Kind::Str(string) => quote(&text(string)),
        Kind::Int(number) => number.to_string(),
        Kind::Float(number) => format!("{number:?}"),
        Kind::Bool(is) => is.to_string(),
        Kind::Array(items) => {
            let items: Vec<String> = items.iter().map(written).collect();
            format!("[{}]", items.join(", "))
        }
        // An empty table says as little as an empty text.
        Kind::Table(table) if table.entries.is_empty() => "\"\"".to_owned(),
        Kind::Table(table) => {
            let entry = |entry: &toml::Entry| {
                format!("{} = {}", key(&text(&entry.key)), written(&entry.value))
            };
            let entries: Vec<String> = table.entries.iter().map(entry).collect();
            format!("{{ {} }}", entries.join(", "))
        }
    }
}
