//! What is wrong, as the client shows it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use mosaic_base::json::Json;
use mosaic_base::source::SourceFile;
use mosaic_base::{Diagnostic, FileId, Severity, Span, obj};
use mosaic_check::Project;

use crate::documents::{Document, difference};
use crate::packages::{Package, Packages};
use crate::protocol::{Client, range};

/// What the client shows now.
#[derive(Debug, Default)]
pub struct Published {
    /// For every package, what is wrong in its files, by their addresses.
    packages: HashMap<u64, BTreeMap<String, Vec<Json>>>,
    /// The versions of open documents that were told about last.
    versions: HashMap<String, i64>,
}

impl Published {
    /// Takes in what is known of a package now, and gives the messages about files in which something is different.
    pub fn update(
        &mut self,
        packages: &Packages,
        number: u64,
        documents: &HashMap<String, Document>,
        client: &Client,
    ) -> Vec<Json> {
        let Some(package) = packages.with_number(number) else {
            return Vec::new();
        };
        let mut found: BTreeMap<String, Vec<(Span, Json)>> = BTreeMap::new();
        let mut places = Places {
            packages,
            package,
            known: HashMap::new(),
        };
        let problems = package.problems().iter();
        let problems = problems.map(|problem| (package.project(), problem));
        for (project, diagnostic) in problems.chain(package.said()) {
            let file = diagnostic.span.file;
            if !package.can_edit(file) {
                continue;
            }
            if let Some(uri) = places.uri(file) {
                let shown = json(&mut places, project, diagnostic, client);
                let at = now(package, project, diagnostic.span);
                found.entry(uri).or_default().push((at, shown));
            }
        }
        let found = found.into_iter().map(|(uri, mut all)| {
            all.sort_by_key(|(at, _)| at.start);
            (uri, all.into_iter().map(|(_, shown)| shown).collect())
        });
        // Every version of an open document hears something, even that nothing is different.
        let mut versions: HashMap<&str, i64> = HashMap::new();
        if package.full().is_some() {
            let documents = documents.values();
            let own = documents.filter(|document| packages.number_of(document) == Some(number));
            versions.extend(own.map(|document| (document.uri.as_str(), document.version)));
        }
        self.replace(number, found.collect(), &versions)
    }

    /// Forgets a package, and gives the messages that take back what was said about its files.
    pub fn forget(&mut self, number: u64) -> Vec<Json> {
        let messages = self.replace(number, BTreeMap::new(), &HashMap::new());
        self.packages.remove(&number);
        messages
    }

    /// Forgets a document that was closed.
    pub fn close(&mut self, uri: &str) {
        self.versions.remove(uri);
    }

    fn replace(
        &mut self,
        number: u64,
        found: BTreeMap<String, Vec<Json>>,
        versions: &HashMap<&str, i64>,
    ) -> Vec<Json> {
        let old = self
            .packages
            .insert(number, found.clone())
            .unwrap_or_default();
        let mut changed: BTreeSet<&str> = BTreeSet::new();
        for uri in old.keys().chain(found.keys()) {
            if old.get(uri) != found.get(uri) {
                changed.insert(uri);
            }
        }
        for (uri, version) in versions {
            if self.versions.insert((*uri).to_owned(), *version) != Some(*version) {
                changed.insert(uri);
            }
        }
        let messages = changed.into_iter().map(|uri| {
            // A file can be in several packages.
            let mut all: Vec<Json> = Vec::new();
            for one in self
                .packages
                .values()
                .filter_map(|files| files.get(uri))
                .flatten()
            {
                if !all.contains(one) {
                    all.push(one.clone());
                }
            }
            let mut message = obj! { "uri" => uri, "diagnostics" => all };
            match versions.get(uri) {
                Some(version) => {
                    if let Json::Obj(fields) = &mut message {
                        fields.push(("version".into(), (*version).into()));
                    }
                }
                // Somebody who waits for everything about this version still has to hear it.
                None => {
                    self.versions.remove(uri);
                }
            }
            message
        });
        messages.collect()
    }
}

/// Where a place is now, if its file has changed since the project was like this.
fn now(package: &Package, project: &Project, span: Span) -> Span {
    let old = project.sources().file(span.file);
    let new = package.project().sources().file(span.file);
    // Copies of a project share its files.
    match std::ptr::eq(old, new) {
        true => span,
        false => moved(&old.text, &new.text, span),
    }
}

/// Where a place is after a change of the text around it.
fn moved(old: &str, new: &str, span: Span) -> Span {
    if old == new {
        return span;
    }
    let (start, end) = difference(old, new);
    let at = |offset: u32| {
        let offset = offset as usize;
        if offset <= start {
            offset
        } else {
            // Places in what was replaced move to the end of it.
            new.len() - end.min(old.len() - offset)
        }
    };
    Span::new(span.file, at(span.start) as u32, at(span.end) as u32)
}

/// The addresses of the files of a package.
struct Places<'a> {
    packages: &'a Packages,
    package: &'a Package,
    known: HashMap<FileId, Option<String>>,
}

impl Places<'_> {
    fn uri(&mut self, file: FileId) -> Option<String> {
        let find = || self.packages.uri(self.package, file);
        self.known.entry(file).or_insert_with(find).clone()
    }
}

fn json(places: &mut Places, project: &Project, diagnostic: &Diagnostic, client: &Client) -> Json {
    let package = places.package;
    let file = |id: FileId| -> &SourceFile { package.project().sources().file(id) };
    let place = |span: Span| range(file(span.file), now(package, project, span));
    let mut message = diagnostic.message.clone();
    for note in &diagnostic.notes {
        message.push('\n');
        message.push_str(note);
    }
    let severity = match diagnostic.severity {
        Severity::Error => 1,
        Severity::Warning => 2,
        Severity::Info => 3,
    };
    let mut related = Vec::new();
    for label in &diagnostic.labels {
        match places.uri(label.span.file) {
            Some(uri) if client.related_information => related.push(obj! {
                "location" => obj! { "uri" => uri, "range" => place(label.span) },
                "message" => label.message.as_str(),
            }),
            _ => {
                message.push('\n');
                message.push_str(&label.message);
            }
        }
    }
    let mut out = obj! {
        "range" => place(diagnostic.span),
        "severity" => severity,
        "code" => diagnostic.code,
        "source" => "mosaic",
        "message" => message,
    };
    if let Json::Obj(fields) = &mut out {
        if !related.is_empty() {
            fields.push(("relatedInformation".into(), related.into()));
        }
        // Editors make this code paler.
        if matches!(
            diagnostic.code,
            "import.unused" | "name.unused" | "needs.unused"
        ) {
            fields.push(("tags".into(), vec![1].into()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_move_with_the_text() {
        let old = "let a = 1\nlet b = c\n";
        let new = "let a = 1\nlet x = 2\nlet b = c\n";
        let at = |text: &str, part: &str| {
            let start = text.find(part).unwrap() as u32;
            Span::new(FileId(0), start, start + part.len() as u32)
        };
        assert_eq!(moved(old, new, at(old, "= c")), at(new, "= c"));
        assert_eq!(moved(old, new, at(old, "a = 1")), at(new, "a = 1"));
        assert_eq!(moved(new, old, at(new, "= c")), at(old, "= c"));
        // What is gone has no place, but one that is in the text.
        let gone = moved(new, "", at(new, "x"));
        assert_eq!((gone.start, gone.end), (0, 0));
    }
}
