//! From a path to a [`Project`] with every file of the program.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::{env, fs, io};

use mosaic_base::{Diagnostic, FileId, FixStatus, Severity, Span};

use super::files;
use super::git::{Files, Problem, Store, default_cache, same_repository};
use super::lock::{Lock, LockedVersion};
use super::manifest::{Dependency, Link, Manifest, Source, read_manifest};
use super::resolve::{Choice, Wanted, choose};
use super::toml::{CODE, quote};
use super::version::Version;
use crate::project::{PackageId, Project};

/// Loads the package that a file or folder belongs to. See [`Loader::load`].
pub fn load(path: impl AsRef<Path>) -> Loaded {
    Loader::default().load(path.as_ref())
}

/// How packages are loaded.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Loader {
    /// Where versions from repositories are kept.
    pub cache: PathBuf,
    /// Never use the network. What isn't in the cache is an error.
    pub offline: bool,
    /// Write `mosaic.lock` when it has changed.
    pub save_lock: bool,
}

impl Default for Loader {
    /// With the cache in `$MOSAIC_CACHE` or the folder for caches of the user, using the network and writing the lock.
    fn default() -> Self {
        Self {
            cache: default_cache(),
            offline: false,
            save_lock: true,
        }
    }
}

/// A program with all its files.
#[derive(Clone, Debug, Default)]
pub struct Loaded {
    /// The packages with their modules. Also when something is wrong: then it has what was found.
    pub project: Project,
    /// The packages other than the standard library. The first one is the one that is built.
    pub packages: Vec<LoadedPackage>,
    /// What is wrong with the packages. Mistakes inside of modules are found by checking.
    pub diagnostics: Vec<Diagnostic>,
    /// What is in `mosaic.lock`, or will be.
    pub lock: Lock,
    /// Where files are.
    places: HashMap<FileId, PathBuf>,
}

impl Loaded {
    /// Where a file is, except for those of the standard library.
    pub fn place(&self, file: FileId) -> Option<&Path> {
        self.places.get(&file).map(PathBuf::as_path)
    }

    /// The file at a place.
    pub fn file_at(&self, place: &Path) -> Option<FileId> {
        let place = canonical(place).unwrap_or_else(|_| place.to_owned());
        self.places
            .iter()
            .find(|(_, path)| **path == place)
            .map(|(file, _)| *file)
    }

    /// Where `mosaic.lock` is or would be. A single file has none.
    pub fn lock_path(&self) -> Option<PathBuf> {
        let package = self.packages.first()?;
        package
            .manifest
            .is_some()
            .then(|| package.folder.join("mosaic.lock"))
    }
}

/// A package of a program.
#[derive(Clone, Debug)]
pub struct LoadedPackage {
    /// Its number in the project.
    pub id: PackageId,
    /// `name` in its `mosaic.toml`, or the name of the single file.
    pub name: String,
    /// Its version. A single file has none.
    pub version: Option<Version>,
    /// The folder with `mosaic.toml`, or with the single file.
    pub folder: PathBuf,
    /// The folder with its modules.
    pub source: PathBuf,
    /// Its `mosaic.toml`, unless it is a single file or comes from a repository.
    pub manifest: Option<FileId>,
    /// The address of the repository that it comes from.
    pub git: Option<String>,
    /// Its settings for native libraries.
    pub links: Vec<Link>,
}

impl Loader {
    /// Loads the package that a path belongs to: a folder with a `mosaic.toml`, or anything inside of its source root.
    /// A `.mos` file that isn't in a package is one by itself.
    pub fn load(&self, path: &Path) -> Loaded {
        let mut loading = Loading {
            store: Store {
                cache: self.cache.clone(),
                offline: self.offline,
            },
            out: Loaded {
                project: Project::new(),
                packages: Vec::new(),
                diagnostics: Vec::new(),
                lock: Lock::default(),
                places: HashMap::new(),
            },
            here: env::current_dir()
                .and_then(|here| canonical(&here))
                .unwrap_or_default(),
            nodes: Vec::new(),
            by_folder: HashMap::new(),
            versions: HashMap::new(),
            failed: false,
        };
        match locate(path) {
            Ok(Place::File(file)) => loading.single(&file),
            Ok(Place::Package(folder)) => loading.package(&folder, self.save_lock),
            Err((message, note)) => {
                let shown = path.to_string_lossy().into_owned();
                let mut error = Diagnostic::error(CODE, loading.nowhere(&shown), message);
                error.notes.extend(note);
                loading.out.diagnostics.push(error);
            }
        }
        loading.out
    }
}

/// What a path leads to.
enum Place {
    /// A module that is a package by itself.
    File(PathBuf),
    /// A folder with a `mosaic.toml`.
    Package(PathBuf),
}

/// Finds the package of a path. Otherwise says what is wrong, perhaps with something to try.
fn locate(path: &Path) -> Result<Place, (String, Option<String>)> {
    let shown = path.display();
    let Ok(place) = canonical(path) else {
        return Err((format!("there is no file or folder `{shown}`"), None));
    };
    let has_manifest = |folder: &&Path| folder.join("mosaic.toml").is_file();
    if place.is_file() {
        let folder = place.parent().unwrap_or(&place);
        if place.file_name().is_some_and(|name| name == "mosaic.toml") {
            return Ok(Place::Package(folder.to_owned()));
        }
        if place.extension().is_none_or(|extension| extension != "mos") {
            return Err((
                format!("`{shown}` is neither a package nor a `.mos` file"),
                None,
            ));
        }
        // A file next to a package, such as a script, doesn't belong to it.
        if let Some(package) = folder.ancestors().find(has_manifest) {
            let text = fs::read_to_string(package.join("mosaic.toml")).unwrap_or_default();
            let (manifest, _) = read_manifest(FileId(0), &text);
            if canonical(&package.join(manifest.source))
                .is_ok_and(|source| place.starts_with(source))
            {
                return Ok(Place::Package(package.to_owned()));
            }
        }
        return Ok(Place::File(place));
    }
    if let Some(package) = place.ancestors().find(has_manifest) {
        return Ok(Place::Package(package.to_owned()));
    }
    let mut files: Vec<String> = fs::read_dir(&place)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".mos"))
        .collect();
    files.sort();
    let note = files.first().map(|name| {
        let file = path.join(name);
        format!("A single file is a package, too: `{}`.", file.display())
    });
    Err((
        format!("`{shown}` has no `mosaic.toml`, so it isn't a package"),
        note,
    ))
}

/// A package that was found.
struct Node {
    manifest: Manifest,
    /// The package in a repository that it belongs to.
    remote: Option<Remote>,
}

/// Where a package comes from that isn't one of the user.
#[derive(Clone)]
struct Remote {
    url: String,
    /// All files of the repository.
    checkout: PathBuf,
    /// The dependency of the user that led here. Mistakes in packages of others are reported there.
    span: Span,
}

/// A version that somebody asks for.
struct Asked {
    /// The address as it was written first.
    url: String,
    /// The name of the dependency.
    name: String,
    /// Which package of a repository asks, if it isn't one of the user.
    by: Option<String>,
    /// The version in the file of the user, or the dependency that led to it.
    span: Span,
    files: Option<Files>,
}

struct Loading {
    store: Store,
    out: Loaded,
    here: PathBuf,
    /// In the order of `out.packages`.
    nodes: Vec<Node>,
    by_folder: HashMap<PathBuf, usize>,
    versions: HashMap<Wanted, Asked>,
    /// A version isn't there, so the lock isn't complete.
    failed: bool,
}

impl Loading {
    fn single(&mut self, file: &Path) {
        let folder = file.parent().unwrap_or(file).to_owned();
        let path = file
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let name = path.trim_end_matches(".mos").to_owned();
        let id = self
            .out
            .project
            .add_package(&name, self.show_folder(&folder));
        self.out.packages.push(LoadedPackage {
            id,
            name,
            version: None,
            folder: folder.clone(),
            source: folder,
            manifest: None,
            git: None,
            links: Vec::new(),
        });
        self.module(id, &path, file);
    }

    fn package(&mut self, folder: &Path, save_lock: bool) {
        self.local(folder);
        let lock_place = folder.join("mosaic.lock");
        let old_lock = self.read_lock(&lock_place);
        let choice = self.choose_versions();
        self.connect(&choice);
        self.find_cycles();
        for package in 0..self.nodes.len() {
            self.modules(package);
        }

        // The lock has everything that was asked for, not only what was chosen: to choose again, one has to know what
        // the other versions ask for.
        let mut versions: Vec<LockedVersion> = self
            .versions
            .iter()
            .filter_map(|((_, version), asked)| {
                let files = asked.files.as_ref()?;
                Some(LockedVersion {
                    git: asked.url.clone(),
                    version: *version,
                    commit: files.commit.clone(),
                    hash: files.hash.clone(),
                })
            })
            .collect();
        versions.sort();
        let has_changed = versions != self.out.lock.versions;
        if self.failed || !has_changed {
            return;
        }
        self.out.lock.versions = versions;
        let text = self.out.lock.write();
        if save_lock
            && old_lock.as_ref() != Some(&text)
            && let Err(error) = fs::write(&lock_place, text)
        {
            let start = self.nowhere(&self.show(&lock_place));
            let message = format!("`mosaic.lock` can't be written: {error}");
            self.out
                .diagnostics
                .push(Diagnostic::new(Severity::Warning, CODE, start, message));
        }
    }

    fn read_lock(&mut self, place: &Path) -> Option<String> {
        let text = fs::read_to_string(place).ok()?;
        let (lock, errors) = Lock::read(FileId(0), &text);
        self.out.lock = lock;
        if !errors.is_empty() {
            // Again with the right places.
            let file = self.other_file(PackageId(1), place, &text);
            self.out.diagnostics.extend(Lock::read(file, &text).1);
            self.failed = true;
        }
        Some(text)
    }

    // Packages of the user.

    /// Adds a package and all that its paths lead to.
    fn local(&mut self, folder: &Path) -> usize {
        if let Some(known) = self.by_folder.get(folder) {
            return *known;
        }
        let id = self.out.project.add_package("", self.show_folder(folder));
        let place = folder.join("mosaic.toml");
        let bytes = fs::read(&place).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let file = self.other_file(id, &place, &text);
        let (manifest, mut errors) = read_manifest(file, &text);
        if let Err(error) = mosaic_syntax::decode(file, &bytes) {
            errors = vec![Diagnostic::error(CODE, error.span, error.message)];
        }
        self.out.diagnostics.append(&mut errors);

        let node = self.add(id, folder, manifest, None);
        self.out.packages[node].manifest = Some(file);
        for dependency in self.nodes[node].manifest.dependencies.clone() {
            if let Source::Path { path, span } = &dependency.source {
                match find_package(&folder.join(path), path) {
                    Ok(folder) => {
                        self.local(&folder);
                    }
                    Err(message) => self
                        .out
                        .diagnostics
                        .push(Diagnostic::error(CODE, *span, message)),
                }
            }
        }
        node
    }

    fn add(
        &mut self,
        id: PackageId,
        folder: &Path,
        manifest: Manifest,
        remote: Option<Remote>,
    ) -> usize {
        let source = folder.join(&manifest.source);
        let source = canonical(&source).unwrap_or(source);
        let shown = self.show_folder(&source);
        let package = &mut self.out.project.packages[id];
        package.name = manifest.name.clone();
        package.folder = shown;
        self.out.packages.push(LoadedPackage {
            id,
            name: manifest.name.clone(),
            version: Some(manifest.version),
            folder: folder.to_owned(),
            source,
            manifest: None,
            git: remote.as_ref().map(|remote| remote.url.clone()),
            links: manifest.links.clone(),
        });
        self.nodes.push(Node { manifest, remote });
        self.by_folder
            .insert(folder.to_owned(), self.nodes.len() - 1);
        self.nodes.len() - 1
    }

    // Versions.

    fn choose_versions(&mut self) -> Choice {
        let mut start = Vec::new();
        for node in 0..self.nodes.len() {
            for dependency in self.nodes[node].manifest.dependencies.clone() {
                start.extend(self.ask(&dependency, None));
            }
        }
        let locked: HashMap<Wanted, LockedVersion> = self
            .out
            .lock
            .versions
            .iter()
            .map(|locked| {
                (
                    (same_repository(&locked.git), locked.version),
                    locked.clone(),
                )
            })
            .collect();
        choose(start, |wanted| self.asks_for(wanted, locked.get(wanted)))
    }

    /// Notes who asks for a version, if the dependency has one.
    fn ask(&mut self, dependency: &Dependency, by: Option<(&str, Span)>) -> Option<Wanted> {
        let Source::Git { url, version, span } = &dependency.source else {
            return None;
        };
        let wanted = (same_repository(url), *version);
        self.versions
            .entry(wanted.clone())
            .or_insert_with(|| Asked {
                url: url.clone(),
                name: dependency.name.clone(),
                by: by.map(|(name, _)| name.to_owned()),
                span: by.map_or(*span, |(_, span)| span),
                files: None,
            });
        Some(wanted)
    }

    /// Gets the files of a version, and reads what it asks for.
    fn asks_for(&mut self, wanted: &Wanted, locked: Option<&LockedVersion>) -> Vec<Wanted> {
        let Some(asked) = self.versions.get_mut(wanted) else {
            return Vec::new();
        };
        let span = asked.span;
        let files = match self.store.get(&asked.url, wanted.1, locked) {
            Ok(files) => files,
            Err(problem) => {
                self.failed = true;
                self.out
                    .diagnostics
                    .push(describe(&problem, asked, wanted.1, locked));
                return Vec::new();
            }
        };
        let name = format!("{} {}", asked.name, wanted.1);
        let checkout = canonical(&files.folder).unwrap_or_else(|_| files.folder.clone());
        asked.files = Some(files);

        // The package at the root, and those that its paths lead to.
        let mut wants = Vec::new();
        let mut open = vec![checkout.clone()];
        let mut seen = HashSet::new();
        while let Some(folder) = open.pop() {
            if !seen.insert(folder.clone()) {
                continue;
            }
            let manifest = match read_remote(&folder) {
                Ok(manifest) => manifest,
                Err(message) => {
                    self.remote_error(span, &name, &message);
                    continue;
                }
            };
            for dependency in &manifest.dependencies {
                match &dependency.source {
                    Source::Path { path, .. } => match find_package(&folder.join(path), path) {
                        Ok(inner) if inner.starts_with(&checkout) => open.push(inner),
                        Ok(_) => {
                            let message = format!("its path `{path}` leads out of the repository");
                            self.remote_error(span, &name, &message);
                        }
                        Err(message) => self.remote_error(span, &name, &message),
                    },
                    Source::Git { .. } => wants.extend(self.ask(dependency, Some((&name, span)))),
                }
            }
        }
        wants
    }

    fn remote_error(&mut self, span: Span, name: &str, message: &str) {
        let error = Diagnostic::error(CODE, span, format!("`{name}` can't be used: {message}"));
        if !self.out.diagnostics.contains(&error) {
            self.out.diagnostics.push(error);
        }
    }

    // The packages together.

    /// Tells the project which package each dependency means, and adds the ones from repositories.
    fn connect(&mut self, choice: &Choice) {
        // Packages that are added here come to the end, and get their own dependencies in turn.
        let mut at = 0;
        while at < self.nodes.len() {
            for dependency in self.nodes[at].manifest.dependencies.clone() {
                if let Some(target) = self.target(at, &dependency, choice) {
                    let (of, on) = (self.out.packages[at].id, self.out.packages[target].id);
                    self.out.project.add_dependency(of, &dependency.name, on);
                }
            }
            at += 1;
        }
    }

    /// The package that a dependency means. Without one, something was reported.
    fn target(&mut self, of: usize, dependency: &Dependency, choice: &Choice) -> Option<usize> {
        let remote = self.nodes[of].remote.clone();
        let (folder, remote) = match &dependency.source {
            Source::Path { path, .. } => {
                let folder = find_package(&self.out.packages[of].folder.join(path), path).ok()?;
                if let Some(remote) = &remote
                    && !folder.starts_with(&remote.checkout)
                {
                    return None;
                }
                (folder, remote)
            }
            Source::Git { url, version, .. } => {
                let repository = same_repository(url);
                let chosen = choice.get(&repository, *version)?;
                let asked = &self.versions[&(repository, chosen)];
                let checkout = canonical(&asked.files.as_ref()?.folder).ok()?;
                let remote = Remote {
                    url: asked.url.clone(),
                    checkout: checkout.clone(),
                    span: remote.map_or(dependency.span, |remote| remote.span),
                };
                (checkout, Some(remote))
            }
        };
        if let Some(known) = self.by_folder.get(&folder) {
            return Some(*known);
        }
        let manifest = read_remote(&folder).ok()?;
        let id = self.out.project.add_package("", "");
        Some(self.add(id, &folder, manifest, remote))
    }

    fn find_cycles(&mut self) {
        // The dependencies of each package, by position.
        let positions: HashMap<PackageId, usize> = self
            .out
            .packages
            .iter()
            .enumerate()
            .map(|(at, package)| (package.id, at))
            .collect();
        let edges: Vec<Vec<(String, usize)>> = self
            .out
            .packages
            .iter()
            .map(|package| {
                let dependencies = &self.out.project.packages[package.id].dependencies;
                dependencies
                    .iter()
                    .map(|(name, on)| (name.clone(), positions[on]))
                    .collect()
            })
            .collect();
        let mut done = vec![false; edges.len()];
        for start in 0..edges.len() {
            // The way to the package that is looked at, with the next dependency to follow for each.
            let mut way = vec![(start, 0)];
            while let Some((at, next)) = way.last_mut() {
                let at = *at;
                let Some((name, target)) = edges[at].get(*next).filter(|_| !done[at]) else {
                    done[at] = true;
                    way.pop();
                    continue;
                };
                *next += 1;
                if let Some(first) = way.iter().position(|(on_way, _)| on_way == target) {
                    let circle: Vec<usize> = way[first..].iter().map(|(at, _)| *at).collect();
                    self.cycle(&circle, at, name);
                } else if !done[*target] {
                    way.push((*target, 0));
                }
            }
        }
    }

    /// Reports that the last package on a way depends on the first one, by the dependency `name`.
    fn cycle(&mut self, circle: &[usize], last: usize, name: &str) {
        let node = &self.nodes[last];
        let own = node
            .manifest
            .dependencies
            .iter()
            .find(|dependency| dependency.name == name);
        let span = match (&node.remote, own) {
            (Some(remote), _) => remote.span,
            (None, Some(own)) => own.span,
            (None, None) => return,
        };
        let names: Vec<&str> = circle
            .iter()
            .map(|at| &*self.out.packages[*at].name)
            .collect();
        let first = names[0];
        let message = match &names[1..] {
            [] => format!("`{first}` depends on itself"),
            [second] => format!("`{first}` depends on itself through `{second}`"),
            others => format!(
                "`{first}` depends on itself through {} other packages",
                others.len()
            ),
        };
        let mut error = Diagnostic::error("package.cycle", span, message);
        if names.len() > 2 {
            error = error.note(format!("The circle is {} → {first}.", names.join(" → ")));
        }
        self.out.diagnostics.push(error);
    }

    // Files.

    fn modules(&mut self, at: usize) {
        let package = &self.out.packages[at];
        let (id, folder, source) = (package.id, package.folder.clone(), package.source.clone());
        let node = &self.nodes[at];
        let (written, span) = (node.manifest.source.clone(), node.manifest.source_span);
        let remote = node.remote.as_ref().map(|remote| remote.span);
        let found = match files::find(&source) {
            Ok(found) => found,
            Err(error) => {
                let message = if error.kind() == io::ErrorKind::NotFound {
                    format!("there is no folder `{written}` with the modules of the package")
                } else {
                    format!("the folder `{written}` can't be read: {error}")
                };
                let mut error = Diagnostic::error(CODE, remote.unwrap_or(span), message);
                // They are next to `mosaic.toml`.
                if remote.is_none() && files::find(&folder).is_ok_and(|files| !files.is_empty()) {
                    let line = if span.is_empty() {
                        "source = \".\"\n"
                    } else {
                        "\".\""
                    };
                    error = error.fix(
                        FixStatus::Likely,
                        "use the folder of `mosaic.toml`",
                        span,
                        line,
                    );
                }
                self.out.diagnostics.push(error);
                return;
            }
        };
        let mut added = Vec::new();
        for file in found {
            if let Some(id) = self.module(id, &file.path, &file.place) {
                added.push((file.path, id));
            }
        }
        self.out.diagnostics.extend(files::check_names(&added));
    }

    /// Adds a module, unless it isn't text.
    fn module(&mut self, package: PackageId, path: &str, place: &Path) -> Option<FileId> {
        let (text, problem) = match fs::read(place) {
            Ok(bytes) => match mosaic_syntax::decode(FileId(0), &bytes) {
                Ok(text) => (text.to_owned(), None),
                Err(error) => (String::from_utf8_lossy(&bytes).into_owned(), Some(*error)),
            },
            Err(error) => {
                let start = Span::new(FileId(0), 0, 0);
                let message = format!("this file can't be read: {error}");
                (String::new(), Some(Diagnostic::error(CODE, start, message)))
            }
        };
        let file = self.out.project.add_file(package, path, text);
        let place = canonical(place).unwrap_or_else(|_| place.to_owned());
        self.out.places.insert(file, place);
        let Some(mut problem) = problem else {
            return Some(file);
        };
        problem.span.file = file;
        self.out.diagnostics.push(problem);
        self.out.project.remove_file(file);
        None
    }

    /// Adds the text of a file that isn't a module, for messages.
    fn other_file(&mut self, package: PackageId, place: &Path, text: &str) -> FileId {
        let shown = self.show(place);
        let project = &mut self.out.project;
        // The path of a file is shown below the folder of its package.
        let folder = std::mem::take(&mut project.packages[package].folder);
        let file = project.add_file(package, &shown, text);
        project.packages[package].folder = folder;
        project.remove_file(file);
        self.out.places.insert(file, place.to_owned());
        file
    }

    /// The start of a file that isn't there.
    fn nowhere(&mut self, shown: &str) -> Span {
        let package = match self.out.project.root() {
            Some(package) => package,
            None => self.out.project.add_package("", ""),
        };
        let folder = std::mem::take(&mut self.out.project.packages[package].folder);
        let file = self.out.project.add_file(package, shown, "");
        self.out.project.packages[package].folder = folder;
        self.out.project.remove_file(file);
        Span::new(file, 0, 0)
    }

    /// A path as in messages: seen from the current folder, if that isn't far away.
    fn show(&self, place: &Path) -> String {
        let common = place
            .components()
            .zip(self.here.components())
            .take_while(|(a, b)| a == b)
            .count();
        let up = self.here.components().count() - common;
        let is_near = up <= 3
            && place
                .components()
                .take(common)
                .any(|part| matches!(part, Component::Normal(_)));
        let shown = if is_near {
            let mut path: PathBuf = std::iter::repeat_n("..", up).collect();
            path.extend(place.components().skip(common));
            path.to_string_lossy().into_owned()
        } else {
            place.to_string_lossy().into_owned()
        };
        if cfg!(windows) {
            shown.replace('\\', "/")
        } else {
            shown
        }
    }

    /// The same for a folder, with `/` at the end.
    fn show_folder(&self, folder: &Path) -> String {
        let shown = self.show(folder);
        if shown.is_empty() || shown.ends_with('/') {
            shown
        } else {
            shown + "/"
        }
    }
}

/// The folder of a package, or what is wrong with the path to it.
fn find_package(place: &Path, written: &str) -> Result<PathBuf, String> {
    let folder = canonical(place).map_err(|_| format!("there is no folder `{written}`"))?;
    if folder.join("mosaic.toml").is_file() {
        Ok(folder)
    } else {
        Err(format!(
            "`{written}` has no `mosaic.toml`, so it isn't a package"
        ))
    }
}

/// Reads the `mosaic.toml` of a package that the user can't change, or gives the first thing that is wrong with it.
fn read_remote(folder: &Path) -> Result<Manifest, String> {
    let text = fs::read_to_string(folder.join("mosaic.toml"))
        .map_err(|_| "it has no `mosaic.toml` that can be read".to_owned())?;
    let (manifest, errors) = read_manifest(FileId(0), &text);
    match errors.first() {
        Some(error) => Err(format!("in its `mosaic.toml`, {}", error.message)),
        None => Ok(manifest),
    }
}

fn describe(
    problem: &Problem,
    asked: &Asked,
    version: Version,
    locked: Option<&LockedVersion>,
) -> Diagnostic {
    let name = &asked.name;
    let error = |message: String| Diagnostic::error("package.version", asked.span, message);
    let mut result = match problem {
        Problem::NoTag(versions) => {
            let mut result = error(format!("`{name}` has no version {version}"));
            let same = versions.iter().rfind(|other| other.major == version.major);
            match (same.or(versions.last()), &versions[..]) {
                (None, _) => {
                    result = result
                        .note("The repository has no tags such as `v1.0.0`, which name versions.");
                }
                (Some(better), all) => {
                    let last: Vec<String> =
                        all.iter().rev().take(5).map(Version::to_string).collect();
                    let more = if all.len() > last.len() {
                        ", and older ones"
                    } else {
                        ""
                    };
                    result = result.note(format!("Its versions are {}{more}.", last.join(", ")));
                    if asked.by.is_none() {
                        let title = format!("use {better}");
                        result = result.fix(
                            FixStatus::Likely,
                            title,
                            asked.span,
                            quote(&better.to_string()),
                        );
                    }
                }
            }
            result
        }
        Problem::TwoTags(a, b) => error(format!(
            "it isn't clear what version {version} of `{name}` is: the tags `{a}` and `{b}` name different commits"
        )),
        Problem::Offline => error(format!(
            "version {version} of `{name}` isn't in the cache, and nothing is fetched while offline"
        )),
        Problem::NoGit => error(format!(
            "`{name}` comes from a repository, and `git` isn't installed"
        )),
        Problem::Git(message) => error(format!("version {version} of `{name}` can't be fetched"))
            .note(format!("`git` says: {message}")),
        Problem::CommitGone(commit) => {
            let commit = commit.get(..12).unwrap_or(commit);
            error(format!(
                "the commit {commit} of `{name}` {version} in `mosaic.lock` isn't in the repository any more"
            ))
            .note("Remove its entry from `mosaic.lock` to use the commit that the tag names now.")
        }
        Problem::Changed(found) => {
            let message =
                format!("the files of `{name}` {version} aren't the ones in `mosaic.lock`");
            let wanted = locked.map_or("", |locked| &locked.hash);
            Diagnostic::error("package.changed", asked.span, message)
                .note(format!(
                    "They have the hash {found}, and it should be {wanted}."
                ))
                .note("If the change is wanted, remove the entry from `mosaic.lock`.")
        }
        Problem::Cache(place, message) => error(format!(
            "the files of `{name}` can't be kept in `{}`: {message}",
            place.display()
        )),
    };
    if let Some(by) = &asked.by {
        result = result.note(format!("`{by}` asks for it."));
    }
    result
}

/// The one path to a file or folder that is there.
fn canonical(path: &Path) -> io::Result<PathBuf> {
    let path = fs::canonicalize(path)?;
    // The form that Windows gives isn't understood by all programs.
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(plain) if plain.as_bytes().get(1) == Some(&b':') => Ok(plain.into()),
        _ => Ok(path),
    }
}
