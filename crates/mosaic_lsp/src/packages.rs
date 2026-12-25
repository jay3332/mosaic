//! The packages that are open, with the documents in them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use mosaic_base::source::without_ending;
use mosaic_base::{Diagnostic, FileId};
use mosaic_check::{Project, importers, is_same_outside, package::Loader};
use mosaic_tools::Workspace;

use crate::analysis::Analysis;
use crate::documents::{Document, Place};
use crate::library::Library;
use crate::protocol::Problem;
use crate::uri;

/// More old checks than this aren't kept, even if somebody always waits for an answer.
const MOST_OLD: usize = 8;

/// When more files than this change at once, nobody looks at each of them before everything is checked.
const MOST_CHANGED: usize = 3;

/// What a check has said, and about which state of the files.
#[derive(Debug)]
pub struct Said {
    /// The number of changes before it.
    changes: u64,
    /// The files as they were.
    pub project: Arc<Project>,
    /// What was wrong with them.
    pub diagnostics: Vec<Diagnostic>,
}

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
    /// The checks of one file with what it needs since the last change.
    near: Vec<(FileId, Arc<Analysis>)>,
    /// Checks from before the last changes. They are freed when nobody waits for an answer.
    old: Vec<Arc<Analysis>>,
    /// The files that have changed since something was said about them.
    unsaid: Vec<FileId>,
    /// Those that have changed since the last check of everything began, with the numbers of their last changes.
    edited: Vec<(FileId, u64)>,
    /// The files that see such a change, until somebody has looked at the first ones: those that are open, and then those in the same
    /// folder.
    users: Vec<FileId>,
    /// What was said about one file since everything was checked, before somebody who has changed it had to wait for that.
    first: Vec<(FileId, Said)>,
    /// What the last check of everything has said about code by itself.
    early: Option<Said>,
    /// What else it has said.
    late: Option<Said>,
    /// The number of changes when files got the numbers that they have now. What was said before that is about others.
    numbered: u64,
    /// The editor still shows what was said before that. The next check of everything replaces it at once, and nothing is said until then.
    is_renumbered: bool,
    /// It has changed since the last check began.
    pub is_due: bool,
    /// The check that is running, and what ends it.
    pub running: Option<(u64, Arc<AtomicBool>)>,
    /// When the last check was finished, or the first one was asked for.
    pub fresh: Instant,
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
}

impl Package {
    fn new(number: u64, content: Content) -> Self {
        Self {
            number,
            content,
            changes: 0,
            project: None,
            full: None,
            near: Vec::new(),
            old: Vec::new(),
            unsaid: Vec::new(),
            edited: Vec::new(),
            users: Vec::new(),
            first: Vec::new(),
            early: None,
            late: None,
            numbered: 0,
            is_renumbered: false,
            is_due: false,
            running: None,
            fresh: Instant::now(),
            folders: Vec::new(),
            is_other: false,
        }
    }

    /// The files of the package, those that it depends on, and the library.
    pub fn project(&self) -> &Project {
        match &self.content {
            Content::Disk(workspace) => workspace.project(),
            Content::Memory { project, .. } => project,
        }
    }

    /// The workspace, if the package is on the disk.
    pub fn workspace(&self) -> Option<&Workspace> {
        match &self.content {
            Content::Disk(workspace) => Some(workspace),
            Content::Memory { .. } => None,
        }
    }

    /// Notes that a file has changed that somebody works on, or that anything can have changed.
    fn changed(&mut self, file: Option<FileId>) {
        let project = self.project();
        // Of other packages only the outside matters.
        let is_own = |file: &FileId| {
            let mut code = project.files();
            Some(project.package(*file)) == project.root() && code.any(|code| code == *file)
        };
        self.changes += 1;
        self.users.clear();
        match file.filter(is_own) {
            Some(file) => {
                self.edited.retain(|(edited, _)| *edited != file);
                self.edited.push((file, self.changes));
                if !self.unsaid.contains(&file) {
                    self.unsaid.push(file);
                }
            }
            None => self.unsaid.clear(),
        }
        if self.unsaid.len() > MOST_CHANGED {
            // The next check of everything says it.
            self.unsaid.clear();
        }
        self.project = None;
        if self.old.len() > MOST_OLD {
            self.old.clear();
        }
        let near = self.near.drain(..).map(|(_, near)| near);
        self.old.extend(near);
        self.is_due = true;
    }

    /// Notes that everything was read from the disk again, which can give files other numbers.
    fn read_again(&mut self) {
        self.changed(None);
        self.numbered = self.changes;
        self.is_renumbered = self.early.take().is_some() || self.is_renumbered;
        self.late = None;
        self.first.clear();
        self.edited.clear();
    }

    /// Gives what isn't needed any more, for somebody who has the time to free it.
    pub fn take_old(&mut self) -> Vec<Arc<Analysis>> {
        let has_full = self.full().is_some();
        if !has_full {
            // What it has said is told by now, so the next one doesn't need memory beside it.
            self.old.extend(self.full.take().map(|(_, full)| full));
        }
        for (file, near) in std::mem::take(&mut self.near) {
            // The check of everything answers what is asked about the files of the package.
            match has_full && !self.project().is_std(file) {
                true => self.old.push(near),
                false => self.near.push((file, near)),
            }
        }
        std::mem::take(&mut self.old)
    }

    /// The files as they are, for somebody who keeps them.
    pub fn snapshot(&mut self) -> Arc<Project> {
        if let Some(project) = &self.project {
            return project.clone();
        }
        // What is parsed here is there for all copies.
        self.project().parse_all();
        let project = Arc::new(self.project().clone());
        self.project = Some(project.clone());
        project
    }

    /// The check of everything, if nothing has changed since then.
    pub fn full(&self) -> Option<&Arc<Analysis>> {
        let (changes, full) = self.full.as_ref()?;
        (*changes == self.changes).then_some(full)
    }

    /// Keeps the result of a check. False if it is about files that aren't there any more.
    pub fn set_full(&mut self, changes: u64, analysis: Arc<Analysis>) -> bool {
        if changes < self.numbered {
            self.old.push(analysis);
            return false;
        }
        self.is_renumbered = false;
        let late = analysis.checked.diagnostics.iter().filter(|d| !d.is_early);
        self.late = Some(Said {
            changes,
            project: analysis.project.clone(),
            diagnostics: late.cloned().collect(),
        });
        let old = self.full.replace((changes, analysis));
        self.old.extend(old.map(|(_, old)| old));
        self.fresh = Instant::now();
        true
    }

    /// Keeps what a check of everything says before it is done. False if nobody can hear that yet.
    pub fn set_early(
        &mut self,
        changes: u64,
        project: Arc<Project>,
        diagnostics: Vec<Diagnostic>,
    ) -> bool {
        if changes < self.numbered {
            return false;
        }
        // What was said about a file after a later change is newer.
        self.first.retain(|(_, first)| first.changes > changes);
        self.edited.retain(|(_, change)| *change > changes);
        if changes == self.changes {
            self.unsaid.clear();
            self.users.clear();
        }
        self.early = Some(Said {
            changes,
            project,
            diagnostics,
        });
        !self.is_renumbered
    }

    /// A file that has changed and that nobody has said anything about yet, if it is one of those that somebody works on.
    pub fn next_unsaid(&self) -> Option<FileId> {
        // Without the last check of everything, nobody knows what to say about the others.
        let is_known = self.early.is_some() && !self.is_renumbered;
        self.unsaid.first().copied().filter(|_| is_known)
    }

    /// Keeps what [`Self::near`] says about a file, which is what the next check of everything says about its code too.
    pub fn say_first(&mut self, file: FileId, near: &Analysis) {
        self.unsaid.retain(|unsaid| *unsaid != file);
        let all = near.checked.diagnostics.iter();
        let own = all.filter(|d| d.is_early && d.span.file == file);
        let said = Said {
            changes: self.changes,
            project: near.project.clone(),
            diagnostics: own.cloned().collect(),
        };
        self.first.retain(|(of, _)| *of != file);
        self.first.push((file, said));
        if self.unsaid.is_empty() {
            self.find_users();
        }
    }

    /// Finds the files that see something of the changes since the last check of everything. About all others that one is still right.
    fn find_users(&mut self) {
        let project = self.snapshot();
        let Some(early) = &self.early else {
            return;
        };
        let edited = self.edited.iter().map(|(file, _)| *file);
        let is_seen = |file: &FileId| !is_same_outside(&early.project, &project, *file);
        let seen: Vec<FileId> = edited.filter(is_seen).collect();
        let mut users = match seen.is_empty() {
            true => Vec::new(),
            false => importers(&project, &seen),
        };
        let is_edited = |file: &FileId| self.edited.iter().any(|(edited, _)| edited == file);
        users.retain(|file| !is_edited(file));
        let folder = |file: FileId| Path::new(&project.sources().file(file).path).parent();
        let folders: Vec<_> = seen.iter().map(|file| folder(*file)).collect();
        let workspace = self.workspace();
        let is_open = |file: FileId| workspace.is_some_and(|workspace| workspace.is_open(file));
        users.sort_by_cached_key(|file| (!is_open(*file), !folders.contains(&folder(*file))));
        // What was said about a file that sees no change any more is out of date.
        let is_new = |file: &FileId| is_edited(file) || users.contains(file);
        self.first.retain(|(file, _)| is_new(file));
        self.users = users;
    }

    /// The files that see a change and that nobody has looked at yet.
    pub fn users(&self) -> &[FileId] {
        &self.users
    }

    /// Keeps what somebody says who has looked at the first ones of them. What is wrong with the others comes with the check of everything.
    pub fn say_users(&mut self, files: &[FileId], project: &Arc<Project>, early: &[Diagnostic]) {
        self.users.clear();
        self.first.retain(|(of, _)| !files.contains(of));
        for file in files {
            let own = early.iter().filter(|d| d.span.file == *file);
            let said = Said {
                changes: self.changes,
                project: project.clone(),
                diagnostics: own.cloned().collect(),
            };
            self.first.push((*file, said));
        }
    }

    /// What is wrong with the files, as far as somebody has said it, with the files as they were then.
    pub fn said(&self) -> impl Iterator<Item = (&Project, &Diagnostic)> {
        fn all(said: &Said) -> impl Iterator<Item = (&Project, &Diagnostic)> {
            let all = said.diagnostics.iter();
            all.map(|diagnostic| (&*said.project, diagnostic))
        }
        let first = self.first.iter().flat_map(|(_, said)| all(said));
        let is_newer = |file: FileId| self.first.iter().any(|(of, _)| *of == file);
        let early = self.early.iter().flat_map(all);
        let early = early.filter(move |(_, d)| !is_newer(d.span.file));
        first.chain(early).chain(self.late.iter().flat_map(all))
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

    /// Whether the user can change a file.
    pub fn can_edit(&self, file: FileId) -> bool {
        match &self.content {
            Content::Disk(workspace) => workspace.can_edit(file),
            Content::Memory { project, .. } => !project.is_std(file),
        }
    }

    /// What is wrong with the package itself, such as mistakes in `mosaic.toml`.
    pub fn problems(&self) -> &[Diagnostic] {
        match &self.content {
            Content::Disk(workspace) => &workspace.loaded().diagnostics,
            Content::Memory { .. } => &[],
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

    /// Reads everything from the disk again.
    pub fn refresh(&mut self) {
        if let Content::Disk(workspace) = &mut self.content
            && matches!(workspace.refresh(), Ok(true))
        {
            self.is_other = true;
            self.read_again();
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
    /// Nothing is open.
    pub fn new(library_files: Library) -> Self {
        let project = Project::new();
        let uri = String::new();
        Self {
            list: Vec::new(),
            next: 1,
            loader: Loader {
                offline: true,
                save_lock: false,
                ..Loader::default()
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
        let mut package = Package::new(number, content);
        package.is_due = true;
        self.list.push(package);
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
            let file = workspace.file_at(path);
            let old = file.map(|file| workspace.sources().file(file).text.clone());
            if workspace.set_text(path, text.clone()) {
                if old.as_deref() != Some(&**text) {
                    package.changed(file);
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
                package.changed(Some(file));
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
                        Ok(true) => package.read_again(),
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
        }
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
