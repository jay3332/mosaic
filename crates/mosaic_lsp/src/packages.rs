//! The packages that are open, with the documents in them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use mosaic_base::source::without_ending;
use mosaic_base::{Diagnostic, FileId, Span};
use mosaic_check::{Checked, Project, Seen, package::Loader};
use mosaic_tools::Workspace;

use crate::analysis::{Analysis, Early};
use crate::documents::{Document, Place};
use crate::library::Library;
use crate::protocol::Problem;
use crate::uri;

/// More old checks than this aren't kept, even if somebody always waits for an answer.
const MOST_OLD: usize = 8;

/// A package or single file that is open.
pub struct Package {
    /// A number that no other one gets.
    pub number: u64,
    content: Content,
    /// Counts everything that changes in it.
    pub changes: u64,
    /// The files at the moment, shared by those who check them.
    project: Option<Arc<Project>>,
    /// The last check of everything, with the number of changes before it.
    full: Option<(u64, Arc<Analysis>)>,
    /// The file whose text has changed last, until somebody looks at it.
    changed_file: Option<FileId>,
    /// What was found early in files that have changed since the last check of everything.
    early: Vec<Early>,
    /// The same for that check itself.
    early_of_full: Vec<Early>,
    /// The number of changes when files last came from the disk. They can have other ids since then.
    read: u64,
    /// The last checks of one file with what it needs, the same way.
    near: Vec<(FileId, Arc<Analysis>)>,
    /// The last checks of single declarations, by their places.
    around: Vec<(Span, Arc<Analysis>)>,
    /// Those from before the last changes. They are freed when nobody waits for an answer.
    old: Vec<Arc<Analysis>>,
    /// The folders of the editor that are in it. With one, it stays open without documents.
    folders: Vec<PathBuf>,
    /// Files have changed on the disk since the last check, which editors don't know.
    pub is_other: bool,
}

enum Content {
    /// On the disk, with what editors have changed.
    Disk(Box<Workspace>),
    /// A document that isn't on the disk.
    Memory { project: Project, uri: String },
    /// A program in memory, whose files somebody else has.
    Given(Arc<Project>),
}

impl Package {
    fn new(number: u64, content: Content) -> Self {
        Self {
            number,
            content,
            changes: 0,
            project: None,
            full: None,
            changed_file: None,
            early: Vec::new(),
            early_of_full: Vec::new(),
            read: 0,
            near: Vec::new(),
            around: Vec::new(),
            old: Vec::new(),
            folders: Vec::new(),
            is_other: false,
        }
    }

    /// The files of the package, those that it depends on, and the library.
    pub fn project(&self) -> &Project {
        match &self.content {
            Content::Disk(workspace) => workspace.project(),
            Content::Memory { project, .. } => project,
            Content::Given(project) => project,
        }
    }

    /// The workspace, if the package is on the disk.
    pub fn workspace(&self) -> Option<&Workspace> {
        match &self.content {
            Content::Disk(workspace) => Some(workspace),
            Content::Memory { .. } | Content::Given(_) => None,
        }
    }

    /// Notes that anything can be different now.
    fn changed(&mut self) {
        self.changed_in(None);
        self.early.clear();
        self.early_of_full.clear();
        self.read = self.changes;
    }

    /// Notes that this file has a new text, and nothing else is different.
    fn changed_in(&mut self, file: Option<FileId>) {
        self.changed_file = file;
        self.changes += 1;
        self.project = None;
        if self.old.len() > MOST_OLD {
            self.old.clear();
        }
        let near = self.near.drain(..).map(|(_, near)| near);
        let around = self.around.drain(..).map(|(_, around)| around);
        self.old.extend(near.chain(around));
    }

    /// The file whose text has changed since this was asked last. If there were several, the last one.
    pub fn take_changed_file(&mut self) -> Option<FileId> {
        self.changed_file.take()
    }

    /// Frees what isn't needed any more.
    pub fn clean(&mut self) {
        self.old.clear();
    }

    /// The files as they are, for somebody who keeps them.
    pub fn snapshot(&mut self) -> Arc<Project> {
        if let Some(project) = &self.project {
            return project.clone();
        }
        // What is parsed here is there for all copies.
        self.project().parse_all();
        let project = match &self.content {
            Content::Given(project) => project.clone(),
            _ => Arc::new(self.project().clone()),
        };
        self.project = Some(project.clone());
        project
    }

    /// The check of everything, if nothing has changed since then.
    pub fn full(&self) -> Option<&Arc<Analysis>> {
        let (changes, full) = self.full.as_ref()?;
        (*changes == self.changes).then_some(full)
    }

    /// The last check of everything, however old.
    pub fn last_full(&self) -> Option<&Arc<Analysis>> {
        self.full.as_ref().map(|(_, full)| full)
    }

    /// What was found early in files that have changed since the last check of everything.
    pub fn early(&self) -> &[Early] {
        &self.early
    }

    /// What was found early in a file as the last check of everything had it, if somebody has looked.
    pub fn early_of_full(&self, file: FileId) -> Option<&Early> {
        self.early_of_full.iter().find(|early| early.file == file)
    }

    /// Keeps what was found early in a file. False if that is no news: everything was checked in the meantime, or
    /// something has changed again.
    pub fn set_early(&mut self, early: Early) -> bool {
        let full = self.full.as_ref().map(|(changes, _)| *changes);
        if early.changes.min(full.unwrap_or(self.read)) < self.read {
            return false;
        }
        let is_new = full.is_none_or(|full| full < early.changes);
        let list = match is_new {
            true => &mut self.early,
            // Another look can say what of that check is found early.
            false if full == Some(early.changes) => &mut self.early_of_full,
            false => return false,
        };
        let is_current = early.changes == self.changes;
        list.retain(|old| old.file != early.file);
        list.push(early);
        is_new && is_current
    }

    /// Keeps the result of a check. Gives the one before.
    pub fn set_full(&mut self, changes: u64, analysis: Arc<Analysis>) -> Option<Arc<Analysis>> {
        for early in self.early.extract_if(.., |early| early.changes <= changes) {
            self.early_of_full.retain(|old| old.file != early.file);
            self.early_of_full.push(early);
        }
        // What was found in an older text of a file says nothing about this one.
        self.early_of_full.retain(|early| {
            let text = |project: &Project| project.sources().file(early.file).text.clone();
            text(&early.project) == text(&analysis.project)
        });
        let old = self.full.replace((changes, analysis));
        old.map(|(_, old)| old)
    }

    /// What is known about a file as it is now: everything, or at least what the file needs. This checks if it has to. A check of
    /// everything has only a part of the library's code.
    pub fn near(&mut self, file: FileId, stop: &AtomicBool) -> Result<Arc<Analysis>, Problem> {
        if let Some(full) = self.full().filter(|_| !self.project().is_std(file)) {
            return Ok(full.clone());
        }
        if let Some((_, near)) = self.near.iter().find(|(of, _)| *of == file) {
            return Ok(near.clone());
        }
        let analysis = Analysis::among(self.snapshot(), &[file], stop).ok_or(Problem::Canceled)?;
        let analysis = Arc::new(analysis);
        self.near.push((file, analysis.clone()));
        Ok(analysis)
    }

    /// What is known about the declaration at a place, or about more than that. This checks if it has to, but no other code.
    pub fn around(&mut self, at: Span, stop: &AtomicBool) -> Result<Arc<Analysis>, Problem> {
        let is_known = self.full().is_some() || self.near.iter().any(|(of, _)| *of == at.file);
        if is_known {
            return self.near(at.file, stop);
        }
        let project = self.snapshot();
        let items = project.parsed(at.file).module.items.iter();
        let touched = items
            .map(|item| item.span)
            .filter(|item| item.touches(at.start));
        let whole = touched.reduce(Span::to).unwrap_or(at);
        if let Some((_, known)) = self.around.iter().find(|(of, _)| *of == whole) {
            return Ok(known.clone());
        }
        let analysis = Analysis::around(project, at, stop).ok_or(Problem::Canceled)?;
        let analysis = Arc::new(analysis);
        self.around.push((whole, analysis.clone()));
        Ok(analysis)
    }

    /// Whether the user can change a file.
    pub fn can_edit(&self, file: FileId) -> bool {
        match &self.content {
            Content::Disk(workspace) => workspace.can_edit(file),
            Content::Memory { .. } | Content::Given(_) => !self.project().is_std(file),
        }
    }

    /// What is wrong with the package itself, such as mistakes in `mosaic.toml`.
    pub fn problems(&self) -> &[Diagnostic] {
        match &self.content {
            Content::Disk(workspace) => &workspace.loaded().diagnostics,
            Content::Memory { .. } | Content::Given(_) => &[],
        }
    }

    /// Whether something that comes from a repository isn't there yet.
    pub fn misses_packages(&self) -> bool {
        let problems = self.problems().iter();
        problems
            .into_iter()
            .any(|d| d.message.contains("while offline"))
    }

    /// The folder or file that was opened.
    pub fn folder(&self) -> Option<&Path> {
        self.workspace().map(|w| w.package().folder.as_path())
    }

    /// The files besides the modules that the last check of everything has looked at.
    pub fn seen(&self) -> &[Seen] {
        self.last_full().map_or(&[], |full| &full.checked.seen)
    }

    /// Whether what is known about the program as it is now comes from files that are different by now, and that aren't modules. An editor
    /// doesn't say so for all of them.
    pub fn is_outdated(&self) -> bool {
        let near = self.near.iter().map(|(_, near)| near);
        let mut known = self.full().into_iter().chain(near);
        known.any(|known| known.checked.seen.iter().any(Seen::has_changed))
    }

    /// Reads everything from the disk again.
    pub fn refresh(&mut self) {
        let is_outdated = self.is_outdated();
        if let Content::Disk(workspace) = &mut self.content
            && (matches!(workspace.refresh(), Ok(true)) || is_outdated)
        {
            self.is_other = true;
            self.changed();
        }
    }
}

/// All packages that are open.
pub struct Packages {
    list: Vec<Package>,
    next: u64,
    loader: Loader,
    /// The addresses of open documents, as the client writes them.
    names: HashMap<PathBuf, String>,
    /// The library by itself, for its documents when no package is open.
    library: Package,
    /// Where files of the library are, for clients that can only open files.
    pub library_files: Library,
    /// The number of the package that was used last, which answers for documents of the library.
    last: u64,
}

/// A file of a package that is open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target {
    /// The place of the package in the list, or nothing for the library by itself.
    package: Option<usize>,
    /// The file.
    pub file: FileId,
}

impl Packages {
    /// Nothing is open. Packages from repositories are looked for in the folder `cache`.
    pub fn new(library_files: Library, cache: PathBuf) -> Self {
        let project = Project::new();
        let uri = String::new();
        Self {
            list: Vec::new(),
            next: 1,
            loader: Loader {
                cache,
                offline: true,
                save_lock: false,
                files: None,
            },
            names: HashMap::new(),
            library: Package::new(0, Content::Memory { project, uri }),
            library_files,
            last: 0,
        }
    }

    /// The packages to read from.
    pub fn iter(&self) -> impl Iterator<Item = &Package> {
        self.list.iter()
    }

    /// The packages.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Package> {
        self.list.iter_mut()
    }

    /// A number that is another one after something has changed in one of them, or one was closed.
    pub fn changes(&self) -> u64 {
        let changes = self.list.iter().map(|package| package.changes).sum::<u64>();
        changes + ((self.list.len() as u64) << 32)
    }

    /// The package with a number.
    pub fn numbered(&mut self, number: u64) -> Option<&mut Package> {
        self.list.iter_mut().find(|p| p.number == number)
    }

    /// The same to read from.
    pub fn with_number(&self, number: u64) -> Option<&Package> {
        self.list.iter().find(|p| p.number == number)
    }

    /// The package of a target.
    pub fn at(&mut self, target: Target) -> &mut Package {
        match target.package {
            Some(package) => &mut self.list[package],
            None => &mut self.library,
        }
    }

    /// The same to read from.
    pub fn of(&self, target: Target) -> &Package {
        match target.package {
            Some(package) => &self.list[package],
            None => &self.library,
        }
    }

    /// Opens the package that a folder of the editor belongs to, if there is one.
    pub fn open_folder(&mut self, folder: &Path) {
        let is_package = folder.ancestors().any(|f| f.join("mosaic.toml").is_file());
        if !is_package {
            return;
        }
        let known = self
            .list
            .iter_mut()
            .find(|p| p.folder().is_some_and(|f| folder.starts_with(f)));
        if let Some(known) = known {
            known.folders.push(folder.to_owned());
        } else if let Ok(workspace) = Workspace::open_with(folder, self.loader.clone()) {
            let package = self.push(Content::Disk(Box::new(workspace)));
            package.folders.push(folder.to_owned());
        }
    }

    /// Forgets a folder that the editor has closed. Gives the packages that nobody needs any more.
    pub fn close_folder(&mut self, folder: &Path, open: &[&Document]) -> Vec<Package> {
        for package in &mut self.list {
            package.folders.retain(|known| known != folder);
        }
        self.take_unused(open)
    }

    fn push(&mut self, content: Content) -> &mut Package {
        let number = self.next;
        self.next += 1;
        self.list.push(Package::new(number, content));
        self.list.last_mut().expect("it was added")
    }

    /// Takes in a document that was opened. The same document can be open only once.
    pub fn open(&mut self, document: &Document) {
        match &document.place {
            Place::Library(_) => {}
            Place::Memory => {
                let mut project = Project::new();
                let package = project.add_package("untitled", "");
                let name = uri::name(&document.uri);
                let name = without_ending(&name).unwrap_or(&name);
                // The name of a module, which says nothing here, has to be a good one.
                let good = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
                let name: String = name.chars().map(good).collect();
                let path = format!("{}.mos", name.to_ascii_lowercase());
                project.add_file(package, &path, document.text.clone());
                let uri = document.uri.clone();
                self.push(Content::Memory { project, uri });
            }
            Place::Disk(path) => {
                self.names.insert(path.clone(), document.uri.clone());
                if self.put(path, &document.text) {
                    return;
                }
                match Workspace::open_with(path, self.loader.clone()) {
                    Ok(workspace) => {
                        self.push(Content::Disk(Box::new(workspace)));
                        self.put(path, &document.text);
                    }
                    // It isn't on the disk, and not in a package.
                    Err(_) => {
                        let mut document = document.clone();
                        document.place = Place::Memory;
                        self.open(&document);
                    }
                }
            }
        }
    }

    /// Gives a file its text in the package that has it. False if there is none.
    fn put(&mut self, path: &Path, text: &Arc<str>) -> bool {
        // A package can be inside of the folder of another.
        let depth = |p: &Package| p.folder().map_or(0, |f| f.components().count());
        let mut around: Vec<&mut Package> = self
            .list
            .iter_mut()
            .filter(|p| p.workspace().is_some_and(|w| belongs(w, path)))
            .collect();
        around.sort_by_key(|p| std::cmp::Reverse(depth(p)));
        for package in around {
            let Content::Disk(workspace) = &mut package.content else {
                continue;
            };
            let old = workspace.file_at(path).map(|file| {
                let file = workspace.sources().file(file);
                file.text.clone()
            });
            if workspace.set_text(path, text.clone()) {
                if old.as_deref() != Some(&**text) {
                    let file = workspace.file_at(path);
                    package.changed_in(file);
                }
                return true;
            }
        }
        false
    }

    /// Takes in a new text of a document that is open.
    pub fn change(&mut self, document: &Document) {
        if let Place::Disk(path) = &document.place
            && self.put(path, &document.text)
        {
            return;
        }
        for package in &mut self.list {
            if let Content::Memory { project, uri } = &mut package.content
                && *uri == document.uri
            {
                let file = own_file(project);
                project.set_file(file, document.text.clone());
                package.changed_in(Some(file));
                return;
            }
        }
    }

    /// Forgets a document that was closed. Gives the packages that nobody needs any more.
    pub fn close(&mut self, document: &Document, others: &[&Document]) -> Vec<Package> {
        if let Place::Disk(path) = &document.place {
            self.names.remove(path);
            for package in &mut self.list {
                if let Content::Disk(workspace) = &mut package.content
                    && workspace.is_open_in_editor(path)
                {
                    match workspace.forget_text(path) {
                        Ok(false) => {}
                        Ok(true) => package.changed(),
                        // Its files are gone. It ends with its last document.
                        Err(_) => package.folders.clear(),
                    }
                }
            }
        }
        self.take_unused(others)
    }

    /// Takes away the packages that have neither a folder of the editor nor one of the documents that are open.
    fn take_unused(&mut self, open: &[&Document]) -> Vec<Package> {
        let mut gone = Vec::new();
        let mut i = 0;
        while i < self.list.len() {
            let package = &self.list[i];
            let is_used = !package.folders.is_empty()
                || open
                    .iter()
                    .any(|other| match (&package.content, &other.place) {
                        (Content::Disk(workspace), Place::Disk(path)) => {
                            workspace.is_open_in_editor(path)
                        }
                        (Content::Memory { uri, .. }, _) => *uri == other.uri,
                        _ => false,
                    });
            if is_used {
                i += 1;
            } else {
                gone.push(self.list.remove(i));
            }
        }
        gone
    }

    /// The file that a document is, for a request about it.
    pub fn find(&mut self, document: &Document) -> Option<Target> {
        let found = self.look_for(document)?;
        if let Some(package) = found.package {
            self.last = self.list[package].number;
        }
        Some(found)
    }

    /// The number of the package that a document is in.
    pub fn number_of(&self, document: &Document) -> Option<u64> {
        let found = self.look_for(document)?;
        found.package.map(|package| self.list[package].number)
    }

    fn look_for(&self, document: &Document) -> Option<Target> {
        let list = self.list.iter().enumerate();
        if let Place::Library(file) = document.place {
            let package = list.into_iter().find(|(_, p)| p.number == self.last);
            return Some(Target {
                package: package.map(|(i, _)| i),
                file,
            });
        }
        let mut in_memory = None;
        for (i, package) in list {
            let target = |file| Target {
                package: Some(i),
                file,
            };
            match (&package.content, &document.place) {
                (Content::Disk(workspace), Place::Disk(path))
                    if workspace.is_open_in_editor(path) =>
                {
                    if let Some(file) = workspace.file_at(path) {
                        return Some(target(file));
                    }
                }
                (Content::Memory { project, uri }, _) if *uri == document.uri => {
                    in_memory = Some(target(own_file(project)));
                }
                _ => {}
            }
        }
        in_memory
    }

    /// The address of a file of a package. `None` for files that nobody can open.
    pub fn uri(&self, package: &Package, file: FileId) -> Option<String> {
        let project = package.project();
        if project.is_std(file) {
            let shown = &project.sources().file(file).path;
            return self
                .library_files
                .uri(shown, &project.sources().file(file).text);
        }
        match &package.content {
            Content::Disk(workspace) => {
                let place = workspace.place(file)?;
                let name = self.names.iter().find(|(path, _)| same(path, place));
                Some(name.map_or_else(|| uri::of_path(place), |(_, uri)| uri.clone()))
            }
            Content::Memory { uri, .. } => Some(uri.clone()),
            Content::Given(project) => Some(uri::of_play(&project.sources().file(file).path)),
        }
    }

    /// Takes the files of a program in memory in place of those that were there.
    pub fn give(&mut self, project: Arc<Project>) {
        let given = |package: &&mut Package| matches!(package.content, Content::Given(_));
        match self.list.iter_mut().find(given) {
            Some(package) => {
                package.content = Content::Given(project);
                package.changed();
            }
            None => {
                self.push(Content::Given(project));
            }
        }
    }

    /// Takes what checking the program of [`Self::give`] has found out.
    pub fn give_checked(&mut self, checked: &Arc<Checked>) {
        let given = |package: &&mut Package| matches!(package.content, Content::Given(_));
        if let Some(package) = self.list.iter_mut().find(given)
            && package.full().is_none()
        {
            let analysis = Analysis {
                project: package.snapshot(),
                checked: checked.clone(),
            };
            package.set_full(package.changes, Arc::new(analysis));
        }
    }

    /// The file with an address in the program of [`Self::give`], or in the library beside it.
    pub fn given(&self, uri: &str) -> Option<Target> {
        let mut list = self.list.iter().enumerate();
        let (package, project) = list.find_map(|(i, package)| match &package.content {
            Content::Given(project) => Some((i, project)),
            _ => None,
        })?;
        let file = match uri::to_std(uri) {
            Some(shown) => project.find(&shown).filter(|file| project.is_std(*file))?,
            None => {
                let path = uri::to_play(uri)?;
                let sources = project.sources();
                let mut files = project.files().filter(|file| !project.is_std(*file));
                files.find(|file| sources.file(*file).path == path)?
            }
        };
        Some(Target {
            package: Some(package),
            file,
        })
    }
}

/// The file of a document that isn't on the disk: the last one of its project.
fn own_file(project: &Project) -> FileId {
    project.files().last().expect("a project has files")
}

/// Whether a file is in one of the packages of a workspace, or could be.
fn belongs(workspace: &Workspace, path: &Path) -> bool {
    workspace.file_at(path).is_some()
        || workspace
            .loaded()
            .packages
            .iter()
            .any(|p| p.git.is_none() && p.version.is_some() && same_start(path, &p.source))
}

fn same(a: &Path, b: &Path) -> bool {
    a == b || a.file_name() == b.file_name() && std::fs::canonicalize(a).is_ok_and(|a| a == b)
}

fn same_start(path: &Path, folder: &Path) -> bool {
    path.starts_with(folder)
        || path
            .parent()
            .and_then(|parent| std::fs::canonicalize(parent).ok())
            .is_some_and(|parent| parent.starts_with(folder))
}
