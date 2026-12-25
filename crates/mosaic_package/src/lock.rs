//! `mosaic.lock`: the commits and hashes of the versions that are used.
//!
//! Other tools keep their results in the same file. Everything but the list of packages stays as it is, letter by
//! letter.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use mosaic_base::{Diagnostic, FileId, FixStatus, Span};

use super::store::same_repository;
use super::toml::{self, CODE, Header, Kind, Value, quote};
use super::version::Version;

/// The name of the list in the file.
const PACKAGE: &str = "package";

/// The key at the top with the number of the form that the file has. Whoever changes the form so that an older `mosaic`
/// would misread the file, or lose something from it, makes the number larger.
const FORMAT: &str = "format";

/// The form that is read and written here. A file without a number is from the time before there was one, and has this form.
const CURRENT: i64 = 1;

/// Written at the top of a new file.
const TITLE: &str =
    "# Written by `mosaic`. Keep it with the sources, so that everybody builds the same.";

/// What to do about an entry that is wrong.
const AGAIN: &str = "Remove this entry to have it written again.";

/// The files of a version.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct LockedVersion {
    /// The address of the repository, as `mosaic.toml` has it.
    pub git: String,
    /// Which version.
    pub version: Version,
    /// The commit that its tag named when it was used first.
    pub commit: String,
    /// The hash of its files: `sha256:` and 64 digits.
    pub hash: String,
}

/// The contents of a `mosaic.lock`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Lock {
    /// All versions whose files matter for the build, sorted.
    pub versions: Vec<LockedVersion>,
    /// The text without them.
    pub(crate) rest: String,
}

impl Lock {
    /// Reads the text of the file.
    pub fn read(file: FileId, text: &str) -> (Self, Vec<Diagnostic>) {
        let (table, headers, mut errors) = toml::read_all(file, text);
        if let Some(error) = table.get(FORMAT).and_then(another_form) {
            // Nobody knows what the rest means, so nothing is said about it, and whoever writes this again has all of it.
            let (versions, rest) = (Vec::new(), text.to_owned());
            return (Self { versions, rest }, vec![error]);
        }
        // Entries can look wrong only because of a line that can't be read.
        let count = errors.len();
        let mut versions = Vec::new();
        // Even an empty list in brackets would be in the way of the headers.
        let has_headers = headers.iter().any(|header| header.path == [PACKAGE]);
        let packages = match table.get(PACKAGE) {
            None => &[],
            Some(value) => value.as_array().filter(|_| has_headers).unwrap_or_else(|| {
                let message =
                    "`package` in `mosaic.lock` is a list, so its header is `[[package]]`";
                errors.push(Diagnostic::error(CODE, value.span, message).note(AGAIN));
                &[]
            }),
        };
        // Where each version of a repository stands.
        let mut places: HashMap<(String, Version), (usize, Span)> = HashMap::new();
        for package in packages {
            let text = |key| package.as_table()?.get(key)?.as_str();
            let is_hex =
                |text: &&str| text.len() >= 40 && text.bytes().all(|b| b.is_ascii_hexdigit());
            let read = (
                text("git"),
                text("version").and_then(Version::parse),
                text("commit").filter(is_hex),
                text("hash"),
            );
            let (Some(git), Some(version), Some(commit), Some(hash)) = read else {
                let message =
                    "a package in `mosaic.lock` has a `git`, `version`, `commit` and `hash`";
                errors.push(Diagnostic::error(CODE, package.span, message).note(AGAIN));
                continue;
            };
            let locked = LockedVersion {
                git: git.into(),
                version,
                commit: commit.into(),
                hash: hash.into(),
            };
            match places.entry((same_repository(git), version)) {
                Entry::Vacant(place) => {
                    place.insert((versions.len(), package.span));
                    versions.push(locked);
                }
                // Left by a merge of two branches. Nobody but a person knows which one is right.
                Entry::Occupied(place) => {
                    let (first, span) = *place.get();
                    let first: &LockedVersion = &versions[first];
                    if (&first.commit, &first.hash) != (&locked.commit, &locked.hash) {
                        let message = format!(
                            "`mosaic.lock` has two different entries for version {version} of a repository"
                        );
                        let error = Diagnostic::error(CODE, package.span, message)
                            .label(span, "the other one")
                            .note("Remove the entry with the commit that isn't wanted.");
                        errors.push(error);
                    }
                }
            }
        }
        if count > 0 {
            errors.truncate(count);
        }
        versions.sort();
        let rest = without(text, &headers, |name| name == Some(PACKAGE));
        (Self { versions, rest }, errors)
    }

    /// The text for the file.
    pub fn write(&self) -> String {
        // What stands before the first table stays there.
        let (table, headers, _) = toml::read_all(FileId(0), &self.rest);
        let top = without(&self.rest, &headers, |name| name.is_some());
        let tables = without(&self.rest, &headers, |name| name.is_none());
        let mut blocks = vec![with_title(top.trim(), table.get(FORMAT).is_some())];
        blocks.extend(self.versions.iter().map(|version| {
            format!(
                "[[package]]\ngit = {}\nversion = {}\ncommit = {}\nhash = {}",
                quote(&version.git),
                quote(&version.version.to_string()),
                quote(&version.commit),
                quote(&version.hash),
            )
        }));
        blocks.push(tables.trim().to_owned());
        blocks.retain(|block| !block.is_empty());
        blocks.join("\n\n") + "\n"
    }

    /// The lines of the tables whose name starts with `name`, such as `[kernel.blur]` for `kernel`, with their headers.
    pub fn section(&self, name: &str) -> String {
        let headers = headers(&self.rest);
        without(&self.rest, &headers, |other| other != Some(name))
            .trim()
            .to_owned()
    }

    /// Puts other tables in the place of those whose name starts with `name`. `text` has their headers.
    pub fn set_section(&mut self, name: &str, text: &str) {
        let headers = headers(&self.rest);
        let mut rest = without(&self.rest, &headers, |other| other == Some(name))
            .trim_end()
            .to_owned();
        if !text.trim().is_empty() {
            if !rest.is_empty() {
                rest.push_str("\n\n");
            }
            rest.push_str(text.trim());
            rest.push('\n');
        }
        self.rest = rest;
    }
}

/// What is wrong with the number of the form, if it isn't the one that is read here.
fn another_form(value: &Value) -> Option<Diagnostic> {
    match value.kind {
        Kind::Int(CURRENT) => None,
        Kind::Int(CURRENT..) => {
            let message =
                "`mosaic.lock` was written by a newer `mosaic`, so this one has to be updated";
            Some(Diagnostic::error(CODE, value.span, message))
        }
        _ => {
            let message = format!(
                "`{FORMAT}` in `mosaic.lock` has to be {CURRENT}, which stands for how the file is written"
            );
            let error = Diagnostic::error(CODE, value.span, message);
            if matches!(value.kind, Kind::Array(_) | Kind::Table(_)) {
                // These can have a header, or more than one.
                return Some(error);
            }
            let title = format!("write {CURRENT}");
            Some(error.fix(FixStatus::Likely, title, value.span, CURRENT.to_string()))
        }
    }
}

/// The lines before the first table, with the title and the number of the form.
fn with_title(top: &str, has_format: bool) -> String {
    let format = if has_format {
        String::new()
    } else {
        format!("\n{FORMAT} = {CURRENT}")
    };
    // It would be in the middle.
    let top = top.trim_start_matches('\u{feff}');
    let is_remark = |line: &str| line.is_empty() || line.starts_with('#');
    match top.split_once(TITLE) {
        // As it was written here, maybe with more remarks before it.
        Some((before, after)) if before.lines().all(is_remark) => {
            let (title, after) = after.split_at(after.find('\n').unwrap_or(after.len()));
            let end = if title.ends_with('\r') && !has_format {
                "\r"
            } else {
                ""
            };
            format!("{before}{TITLE}{title}{format}{end}{after}")
        }
        _ => format!("{TITLE}{format}\n\n{top}").trim_end().to_owned(),
    }
}

fn headers(text: &str) -> Vec<Header> {
    toml::read_all(FileId(0), text).1
}

/// The lines of a file that aren't in tables with some names, which are the first parts of their headers. What stands
/// before the first header has no name.
fn without(text: &str, headers: &[Header], unwanted: impl Fn(Option<&str>) -> bool) -> String {
    let mut kept = String::new();
    let (mut name, mut start) = (None, 0);
    for header in headers {
        if !unwanted(name) {
            kept.push_str(&text[start..header.start]);
        }
        (name, start) = (header.path.first().map(String::as_str), header.start);
    }
    if !unwanted(name) {
        kept.push_str(&text[start..]);
    }
    kept
}
