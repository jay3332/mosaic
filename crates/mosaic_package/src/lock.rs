//! `mosaic.lock`: the commits and hashes of the versions that are used.
//!
//! Other tools keep their results in the same file. Everything but the list of packages stays as it is, letter by
//! letter.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use mosaic_base::{Diagnostic, FileId, Span};

use super::store::same_repository;
use super::toml::{self, CODE, quote};
use super::version::Version;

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
        let (table, mut errors) = toml::read(file, text);
        // Entries can look wrong only because of a line that can't be read.
        let count = errors.len();
        let mut versions = Vec::new();
        let packages = table.get("package");
        if let Some(value) = packages.filter(|value| value.as_array().is_none()) {
            let message = "`package` in `mosaic.lock` is a list, so its header is `[[package]]`";
            errors.push(Diagnostic::error(CODE, value.span, message).note(AGAIN));
        }
        let packages = packages.and_then(toml::Value::as_array);
        // Where each version of a repository stands.
        let mut places: HashMap<(String, Version), (usize, Span)> = HashMap::new();
        for package in packages.unwrap_or_default() {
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
        let rest = without(text, |header| header == "[[package]]");
        (Self { versions, rest }, errors)
    }

    /// The text for the file.
    pub fn write(&self) -> String {
        // What stands before the first table stays there.
        let top = without(&self.rest, |header| !header.is_empty());
        let tables = without(&self.rest, str::is_empty);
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
        without(&self.rest, |header| !belongs(header, name))
            .trim()
            .to_owned()
    }

    /// Puts other tables in the place of those whose name starts with `name`. `text` has their headers.
    pub fn set_section(&mut self, name: &str, text: &str) {
        let mut rest = without(&self.rest, |header| belongs(header, name))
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

/// Whether `[kernel.blur]` or `[[kernel]]` is of `kernel`.
fn belongs(header: &str, name: &str) -> bool {
    let inside = header.trim_start_matches('[').trim_start();
    inside
        .strip_prefix(name)
        .is_some_and(|rest| rest.trim_start().starts_with(['.', ']']))
}

/// The lines of a file that aren't in the tables with some headers. What stands before the first header belongs to a
/// header that is empty.
///
/// The files are written by tools, so no string has a line that looks like a header.
fn without(text: &str, unwanted: impl Fn(&str) -> bool) -> String {
    let mut kept = String::new();
    let mut keep = !unwanted("");
    for line in text.split_inclusive('\n') {
        if line.starts_with('[') {
            let header = line.split('#').next().unwrap_or_default().trim_end();
            keep = !unwanted(header);
        }
        if keep {
            kept.push_str(line);
        }
    }
    kept
}
