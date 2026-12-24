//! `mosaic.lock`: the commits and hashes of the versions that are used.
//!
//! Other tools keep their results in the same file. Everything but the list of packages stays as it is, letter by
//! letter.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use mosaic_base::{Diagnostic, FileId, Span};

use super::store::same_repository;
use super::toml::{self, CODE, Header, quote};
use super::version::Version;

/// The name of the list in the file.
const PACKAGE: &str = "package";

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
        let headers = headers(&self.rest);
        let top = without(&self.rest, &headers, |name| name.is_some());
        let tables = without(&self.rest, &headers, |name| name.is_none());
        let mut blocks = Vec::new();
        if !top.contains(TITLE) {
            blocks.push(TITLE.to_owned());
        }
        blocks.push(top.trim().to_owned());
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
