//! What is wrong, as the client shows it.

use std::collections::{BTreeMap, BTreeSet, HashMap};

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
    /// Takes in the last check of a package and what was found early since then, and gives the messages about files in which something is
    /// different now.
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
        let mut found: BTreeMap<String, Vec<Json>> = BTreeMap::new();
        let mut places = Places {
            packages,
            package,
            known: HashMap::new(),
        };
        for (diagnostic, then) in said(package) {
            let file = diagnostic.span.file;
            if !package.can_edit(file) {
                continue;
            }
            if let Some(uri) = places.uri(file) {
                let shown = json(&mut places, diagnostic, then, client);
                found.entry(uri).or_default().push(shown);
            }
        }
        // Every version of an open document hears something, even that nothing is different. Who waits for a version wants everything, so it
        // isn't named before that is there.
        let mut versions: HashMap<&str, i64> = HashMap::new();
        if package.full().is_some() {
            let documents = documents.values();
            let own = documents.filter(|document| packages.number_of(document) == Some(number));
            versions.extend(own.map(|document| (document.uri.as_str(), document.version)));
        }
        self.replace(number, found, &versions)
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
            if let Some(version) = versions.get(uri)
                && let Json::Obj(fields) = &mut message
            {
                fields.push(("version".into(), (*version).into()));
            }
            message
        });
        messages.collect()
    }
}

/// What is wrong with a package as far as it is known now, each with the files as they were then if they have changed.
fn said(package: &Package) -> Vec<(&Diagnostic, Option<&Project>)> {
    let last = package.last_full();
    let then = last.filter(|_| package.full().is_none());
    let then = then.map(|last| &*last.project);
    let mut said: Vec<_> = package.problems().iter().map(|d| (d, then)).collect();
    let of_all = last.into_iter().flat_map(|last| &last.checked.diagnostics);
    said.extend(
        of_all
            .filter(|d| !is_replaced(package, then, d))
            .map(|d| (d, then)),
    );
    for early in package.early() {
        said.extend(early.found.iter().map(|d| (d, Some(&*early.project))));
    }
    said
}

/// Whether something that the last check of everything has said is known better by now, because somebody has looked at its file since then: what
/// can be found early is gone, or is said again. The rest stays until everything is checked.
fn is_replaced(package: &Package, then: Option<&Project>, d: &Diagnostic) -> bool {
    let file = d.span.file;
    let Some(early) = package.early().iter().find(|early| early.file == file) else {
        return false;
    };
    let is_like = |other: &Diagnostic| other.code == d.code && other.message == d.message;
    if let Some(before) = package.early_of_full(file)
        && before.found.iter().any(|b| is_like(b) && b.span == d.span)
    {
        return true;
    }
    let at = now(package, then, d.span);
    let mut again = early.found.iter();
    again.any(|e| is_like(e) && now(package, Some(&early.project), e.span) == at)
}

/// Where a place is now that was found in these files, if they have changed since then.
fn now(package: &Package, then: Option<&Project>, span: Span) -> Span {
    let Some(then) = then else {
        return span;
    };
    let old = &then.sources().file(span.file).text;
    let new = &package.project().sources().file(span.file).text;
    moved(old, new, span)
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

fn json(
    places: &mut Places,
    diagnostic: &Diagnostic,
    then: Option<&Project>,
    client: &Client,
) -> Json {
    let package = places.package;
    let file = |id: FileId| -> &SourceFile { package.project().sources().file(id) };
    let place = |span: Span| range(file(span.file), now(package, then, span));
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
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::thread;

    use mosaic_check::{LOOK_STACK, Look, first_look, look};

    use super::*;
    use crate::analysis::{Analysis, Early};
    use crate::documents::Place;
    use crate::library::Library;

    /// A document of one package, and what the client hears about it.
    struct Told {
        packages: Packages,
        document: Document,
        published: Published,
        codes: Vec<String>,
        version: Option<i64>,
    }

    impl Told {
        fn new(text: &str) -> Self {
            let mut packages = Packages::new(Library::Asked, PathBuf::new());
            let document = Document {
                uri: "untitled:a".into(),
                version: 1,
                text: text.into(),
                place: Place::Memory,
            };
            packages.open(&document);
            Self {
                packages,
                document,
                published: Published::default(),
                codes: Vec::new(),
                version: None,
            }
        }

        fn change(&mut self, text: &str) {
            self.document.version += 1;
            self.document.text = text.into();
            self.packages.change(&self.document);
        }

        fn package(&mut self) -> &mut Package {
            self.packages.iter_mut().next().expect("it is open")
        }

        fn look_first(&mut self) -> bool {
            let package = self.package();
            let project = package.snapshot();
            let file = package.take_changed_file().expect("it has changed");
            let found = thread::scope(|scope| {
                let looking = thread::Builder::new().stack_size(LOOK_STACK);
                let work = || first_look(&project, file, &AtomicBool::new(false));
                let looking = looking.spawn_scoped(scope, work).expect("a thread");
                looking.join().expect("it can look")
            });
            let early = Early {
                package: package.number,
                changes: package.changes,
                project,
                file,
                found: found.expect("nothing stops it").diagnostics,
            };
            let is_news = package.set_early(early);
            self.hear();
            is_news
        }

        fn check(&mut self) {
            let package = self.package();
            let project = package.snapshot();
            let checked = look(&project, &Look::default()).expect("nothing stops it");
            let checked = Arc::new(checked.checked);
            package.set_full(package.changes, Arc::new(Analysis { project, checked }));
            self.hear();
        }

        fn hear(&mut self) {
            let number = self.package().number;
            let documents = HashMap::from([(self.document.uri.clone(), self.document.clone())]);
            let client = Client::default();
            let messages = self
                .published
                .update(&self.packages, number, &documents, &client);
            for message in messages {
                let all = message.get("diagnostics").and_then(Json::as_arr);
                let all = all.unwrap_or_default().iter();
                let codes = all.filter_map(|d| d.get("code").and_then(Json::as_str));
                self.codes = codes.map(str::to_owned).collect();
                self.codes.sort_unstable();
                self.version = message.get("version").and_then(Json::as_i64);
            }
        }
    }

    #[test]
    fn mistakes_are_told_before_everything_is_checked() {
        let mut told = Told::new("func f() -> int = \"a\"\n");
        told.check();
        assert_eq!(told.codes, ["type.mismatch"]);
        assert_eq!(told.version, Some(1));
        // The new one is there early, and the old one only once. The version waits for the rest.
        told.change("// Two\nfunc f() -> int = \"a\"\nconst b = c\n");
        assert!(told.look_first());
        assert_eq!(told.codes, ["name.unknown", "type.mismatch"]);
        assert_eq!(told.version, None);
        told.check();
        assert_eq!(told.codes, ["name.unknown", "type.mismatch"]);
        assert_eq!(told.version, Some(2));
        // Now it is known that both would be found early, so they go early too.
        told.change("func f() -> int = 1\nconst d: int = 2147483647 + 1\n");
        assert!(told.look_first());
        assert_eq!(told.codes, [""; 0]);
        // This one needs the whole program, so it also stays until that is checked.
        told.check();
        let late = told.codes.clone();
        assert_eq!(late.len(), 1, "{late:?}");
        told.change("func f() -> int = 1\nconst d: int = 1\nconst b = c\n");
        assert!(told.look_first());
        assert_eq!(told.codes.len(), 2, "{:?}", told.codes);
        assert!(told.codes.contains(&late[0]), "{:?}", told.codes);
        told.check();
        assert_eq!(told.codes, ["name.unknown"]);
        // What comes too late is no news.
        told.change("const e = 1\n");
        told.check();
        assert!(!told.look_first());
        assert_eq!(told.codes, [""; 0]);
    }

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
