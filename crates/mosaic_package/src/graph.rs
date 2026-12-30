//! From the package that is built to all packages of the program.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::{env, fs, io};

use mosaic_base::progress::{self, What};
use mosaic_base::{Diagnostic, FileId, FixStatus, Severity, Span};

use super::Problem;
use super::files::{self, MOST_LOCK, MOST_MANIFEST};
use super::git::{Moved, without_password};
use super::lock::{Lock, LockedVersion};
use super::manifest::{
    Dependency, Link, Manifest, Source, has_password, read_manifest, stays_inside,
};
use super::process::{MOST_AT_ONCE, at_once};
use super::resolve::{Choice, Wanted, choose};
use super::store::{Files, Needed, Room, Store, same_repository};
use super::toml::{CODE, quote};
use super::tree::{brief, show};
use super::version::Version;

/// The code for versions that break a rule for packages of others.
const REFUSED: &str = "package.refused";

/// The code for a tag that doesn't name the commit in the lock.
const MOVED: &str = "package.moved";

/// How many circles are reported. A few packages that all depend on each other have thousands.
const MOST_CIRCLES: usize = 10;
/// How many mistakes of a version are reported. Its user can't correct them, and one is enough to refuse it.
const MOST_MISTAKES: usize = 10;
/// How many dependencies all packages together can have. Each is looked for on the disk, and a small repository can name
/// millions of them.
const MOST_DEPENDENCIES: usize = 50_000;
const TOO_MANY: &str = "the program has too many dependencies";
/// How many repositories can fail before no other one is asked. A server that says nothing takes two minutes.
pub(crate) const MOST_FAILED: usize = 40;
/// How many tags that aren't where the lock says are reported for a dependency of the user and all that it leads to. Its
/// owner can move a thousand of them, and nobody would find the one that matters.
const MOST_MOVED: usize = 5;

/// Finds the packages of a program.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Resolver {
    /// Where versions from repositories are kept.
    pub store: Store,
    /// Write `mosaic.lock` when it has changed.
    pub save_lock: bool,
}

/// Keeps the texts of files, so that messages can show them.
pub trait Sources {
    /// Adds a file. `shown` is its path as messages should have it.
    fn add(&mut self, place: &Path, shown: &str, text: &str) -> FileId;
}

/// All packages of a program, except for the standard library.
#[derive(Clone, Debug, Default)]
pub struct Packages {
    /// The first one is the one that is built.
    pub list: Vec<Package>,
    /// What is in `mosaic.lock`, or will be.
    pub lock: Lock,
    /// What is wrong.
    pub diagnostics: Vec<Diagnostic>,
}

/// A package of a program.
#[derive(Clone, Debug)]
pub struct Package {
    /// The folder with `mosaic.toml`.
    pub folder: PathBuf,
    /// The folder with its modules, which may be missing.
    pub source: PathBuf,
    /// What `mosaic.toml` says.
    pub manifest: Manifest,
    /// `mosaic.toml` among the [`Sources`], unless the package comes from a repository.
    pub file: Option<FileId>,
    /// Where it comes from, if it isn't one of the user.
    pub origin: Option<Origin>,
    /// The packages that imports find under a name, by position in the list.
    pub dependencies: Vec<(String, usize)>,
}

/// Where a package comes from that isn't one of the user.
#[derive(Clone, Debug)]
pub struct Origin {
    /// The address of the repository, as it was written first.
    pub url: String,
    /// The version that its tag names. Its `mosaic.toml` can say something else.
    pub version: Version,
    /// All files of the repository.
    pub checkout: PathBuf,
    /// The dependency of the user that led here. Mistakes in packages of others are reported there.
    pub span: Span,
}

impl Resolver {
    /// Finds all packages that the one in a folder needs. The folder has a `mosaic.toml`.
    pub fn packages(&self, folder: &Path, sources: &mut dyn Sources) -> Packages {
        let mut found = self.find(folder, None, sources);
        if self.save_lock && found.old_versions.is_some() {
            let _alone = self.store.alone();
            found.save_lock();
        }
        found.out
    }

    /// The same without writing anything, and with a text instead of what is in `mosaic.toml` now.
    pub(crate) fn find<'a>(
        &'a self,
        folder: &Path,
        text: Option<&'a str>,
        sources: &'a mut dyn Sources,
    ) -> Finding<'a> {
        let mut finding = Finding {
            store: &self.store,
            room: Room::default(),
            sources,
            here: Here::now(),
            out: Packages::default(),
            by_folder: HashMap::new(),
            versions: HashMap::new(),
            instead: text,
            lock_place: folder.join("mosaic.lock"),
            old_lock: None,
            old_versions: None,
            dependencies: 0,
            failed: Cell::new(0),
            moved: Vec::new(),
        };
        finding.all(folder);
        finding
    }
}

/// The current folder, from which paths in messages are seen.
#[derive(Clone, Debug)]
pub struct Here(PathBuf);

impl Here {
    /// The current folder of the process.
    pub fn now() -> Self {
        let folder = env::current_dir().and_then(|here| canonical(&here));
        Self(folder.unwrap_or_default())
    }

    /// A path as in messages: seen from here, if that isn't far away.
    pub fn show(&self, place: &Path) -> String {
        let common = place
            .components()
            .zip(self.0.components())
            .take_while(|(a, b)| a == b)
            .count();
        let up = self.0.components().count() - common;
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
    pub fn show_folder(&self, folder: &Path) -> String {
        let shown = self.show(folder);
        if shown.is_empty() || shown.ends_with('/') {
            shown
        } else {
            shown + "/"
        }
    }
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

/// The search for the packages of a program.
pub(crate) struct Finding<'a> {
    store: &'a Store,
    room: Room,
    sources: &'a mut dyn Sources,
    here: Here,
    out: Packages,
    by_folder: HashMap<PathBuf, usize>,
    versions: HashMap<Wanted, Asked>,
    /// The text of the first `mosaic.toml`, if it isn't the one in the file.
    instead: Option<&'a str>,
    lock_place: PathBuf,
    /// What is in `mosaic.lock` now.
    old_lock: Option<String>,
    /// The versions there, if they should be others.
    old_versions: Option<Vec<LockedVersion>>,
    /// How many dependencies were looked at.
    dependencies: usize,
    /// How many repositories had a version that can't be used.
    failed: Cell<usize>,
    /// The warnings about tags that aren't where the lock says, with the repository of each.
    moved: Vec<(String, Diagnostic)>,
}

impl Finding<'_> {
    pub fn packages(&self) -> &Packages {
        &self.out
    }

    pub fn into_packages(self) -> Packages {
        self.out
    }

    fn all(&mut self, folder: &Path) {
        self.local(folder);
        self.read_lock();
        let choice = self.choose_versions();
        self.report_moved();
        // Whatever is wrong can hide a dependency. If its entry were lost, the next build would take the commit that the tag
        // names by then, so the lock stays as it is until all is well.
        let is_complete = !self.out.diagnostics.iter().any(Diagnostic::is_error);
        self.connect(&choice);
        self.find_cycles();
        self.find_twins();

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
        if is_complete && versions != self.out.lock.versions {
            let old = std::mem::replace(&mut self.out.lock.versions, versions);
            self.old_versions = Some(old);
        }
    }

    /// Writes `mosaic.lock` if it has changed. Whoever calls this holds [`Store::alone`].
    pub fn save_lock(&mut self) {
        let Some(old_versions) = self.old_versions.take() else {
            return;
        };
        // Others may have written there while versions were fetched. What isn't about packages is theirs. If they have
        // other versions, these come from an older `mosaic.toml` or an older lock, and the next build looks again.
        let now = match files::read(&self.lock_place, MOST_LOCK) {
            Ok(bytes) => bytes.and_then(|bytes| String::from_utf8(bytes).ok()),
            Err(_) => return,
        };
        if now != self.old_lock {
            let (lock, errors) = Lock::read(FileId(0), now.as_deref().unwrap_or_default());
            if !errors.is_empty() || lock.versions != old_versions {
                return;
            }
            let versions = std::mem::take(&mut self.out.lock.versions);
            self.out.lock = Lock { versions, ..lock };
        }
        let text = self.out.lock.write();
        if now.as_ref() == Some(&text) {
            return;
        }
        // If it is a link, what it leads to is written. Links come with projects of strangers, and nobody expects that
        // looking at one changes a file somewhere else.
        let place = canonical(&self.lock_place).unwrap_or_else(|_| self.lock_place.clone());
        let folder = self
            .lock_place
            .parent()
            .and_then(|folder| canonical(folder).ok());
        let written = if folder.is_none_or(|folder| place.starts_with(folder)) {
            files::change(&place, now.as_deref(), &text).map(drop)
        } else {
            Err(io::Error::other(
                "it is a link that leads out of the package",
            ))
        };
        if let Err(error) = written {
            let message = format!("`mosaic.lock` can't be written: {error}");
            self.about_lock(Severity::Warning, message);
        }
    }

    /// Reports something about all of `mosaic.lock`.
    fn about_lock(&mut self, severity: Severity, message: String) {
        let shown = self.here.show(&self.lock_place);
        let file = self.sources.add(&self.lock_place, &shown, "");
        let start = Span::new(file, 0, 0);
        let diagnostic = Diagnostic::new(severity, CODE, start, message);
        self.out.diagnostics.push(diagnostic);
    }

    fn read_lock(&mut self) {
        let bytes = match files::read(&self.lock_place, MOST_LOCK) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return,
            Err(why) => {
                let message = format!("`mosaic.lock` can't be read: {why}");
                self.about_lock(Severity::Error, message);
                return;
            }
        };
        let read = |file| match mosaic_syntax::decode(file, &bytes) {
            Ok(text) => Lock::read(file, text),
            Err(error) => {
                let error = Diagnostic::error(CODE, error.span, error.message);
                (Lock::default(), vec![error])
            }
        };
        let (lock, errors) = read(FileId(0));
        self.out.lock = lock;
        let text = String::from_utf8_lossy(&bytes);
        if !errors.is_empty() {
            // Again with the right places.
            let shown = self.here.show(&self.lock_place);
            let file = self.sources.add(&self.lock_place, &shown, &text);
            self.out.diagnostics.extend(read(file).1);
        }
        self.old_lock = Some(text.into_owned());
    }

    /// Whether another dependency can still be looked at.
    fn has_room(&mut self) -> bool {
        self.dependencies += 1;
        self.dependencies <= MOST_DEPENDENCIES
    }

    // Packages of the user.

    /// Adds a package and all that its paths lead to.
    fn local(&mut self, folder: &Path) {
        // The next one is at the end. A chain of them can be longer than a stack.
        let mut open = vec![folder.to_owned()];
        while let Some(folder) = open.pop() {
            if !self.by_folder.contains_key(&folder) {
                let mut next = self.local_package(&folder);
                next.reverse();
                open.append(&mut next);
            }
        }
    }

    /// Adds a package, and gives the folders that its paths lead to.
    fn local_package(&mut self, folder: &Path) -> Vec<PathBuf> {
        let place = folder.join("mosaic.toml");
        let read = match self.instead.take() {
            Some(text) => Ok(Some(text.as_bytes().to_vec())),
            None => files::read(&place, MOST_MANIFEST),
        };
        let (bytes, problem) = match read {
            Ok(bytes) => (bytes.unwrap_or_default(), None),
            Err(why) => (Vec::new(), Some(why)),
        };
        let text = String::from_utf8_lossy(&bytes);
        let file = self.sources.add(&place, &self.here.show(&place), &text);
        let (manifest, mut errors) = read_manifest(file, &text);
        if let Some(why) = problem {
            let message = format!("`mosaic.toml` can't be read: {why}");
            errors = vec![Diagnostic::error(CODE, Span::new(file, 0, 0), message)];
        } else if let Err(error) = mosaic_syntax::decode(file, &bytes) {
            errors = vec![Diagnostic::error(CODE, error.span, error.message)];
        }
        self.out.diagnostics.append(&mut errors);

        let package = self.add(folder, manifest, None);
        self.out.list[package].file = Some(file);
        let mut next = Vec::new();
        for dependency in self.out.list[package].manifest.dependencies.clone() {
            if !self.has_room() {
                let message = TOO_MANY.to_owned();
                let error = Diagnostic::error(REFUSED, dependency.span, message);
                self.out.diagnostics.push(error);
                break;
            }
            match &dependency.source {
                Source::Path { path, span } => match find_package(&folder.join(path), path) {
                    Ok(folder) => next.push(folder),
                    Err(message) => self
                        .out
                        .diagnostics
                        .push(Diagnostic::error(CODE, *span, message)),
                },
                Source::Git { url, .. } if has_password(url) => {
                    let message = format!(
                        "the address of `{}` has a password in it, which everybody can read",
                        brief(&dependency.name)
                    );
                    let warning =
                        Diagnostic::new(Severity::Warning, CODE, dependency.span, message)
                            .note("A credential helper of `git` can keep it.");
                    self.out.diagnostics.push(warning);
                }
                Source::Git { .. } => {}
            }
        }
        next
    }

    fn add(&mut self, folder: &Path, manifest: Manifest, origin: Option<Origin>) -> usize {
        let source = folder.join(&manifest.source);
        self.out.list.push(Package {
            folder: folder.to_owned(),
            source: canonical(&source).unwrap_or(source),
            manifest,
            file: None,
            origin,
            dependencies: Vec::new(),
        });
        let at = self.out.list.len() - 1;
        self.by_folder.insert(folder.to_owned(), at);
        at
    }

    // Versions.

    fn choose_versions(&mut self) -> Choice {
        let mut start = Vec::new();
        for package in 0..self.out.list.len() {
            for dependency in self.out.list[package].manifest.dependencies.clone() {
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
        choose(start, |wanted| {
            let files = self.get(wanted, &locked);
            let found = wanted.iter().zip(files);
            found
                .flat_map(|(wanted, files)| self.asks_for(wanted, files, locked.get(wanted)))
                .collect()
        })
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

    /// Gets the files of versions, those of different repositories at once.
    fn get(
        &self,
        wanted: &[Wanted],
        locked: &HashMap<Wanted, LockedVersion>,
    ) -> Vec<Result<Files, Problem>> {
        /// The versions of a repository, with their positions in the list.
        struct Group<'a> {
            url: &'a str,
            needed: Vec<Needed<'a>>,
            positions: Vec<usize>,
        }
        let mut groups: Vec<Group> = Vec::new();
        let mut by_repository: HashMap<&str, usize> = HashMap::new();
        for (at, one) in wanted.iter().enumerate() {
            let group = *by_repository.entry(&one.0).or_insert_with(|| {
                groups.push(Group {
                    url: &self.versions[one].url,
                    needed: Vec::new(),
                    positions: Vec::new(),
                });
                groups.len() - 1
            });
            groups[group].needed.push((one.1, locked.get(one)));
            groups[group].positions.push(at);
        }

        let mut results: Vec<Option<Result<Files, Problem>>> = vec![None; wanted.len()];
        // Most of the time all of them are there, and then no thread is needed.
        let mut missing = Vec::new();
        for group in &groups {
            let known = self.store.known(group.url, &group.needed, &self.room);
            if known.iter().any(Option::is_none) {
                missing.push((group, known));
                continue;
            }
            for (at, known) in group.positions.iter().zip(known) {
                results[*at] = known;
            }
        }
        let (store, room) = (self.store, &self.room);
        let _step = (!missing.is_empty()).then(|| progress::begin(What::Fetching));
        for some in missing.chunks(MOST_AT_ONCE) {
            if self.failed.get() >= MOST_FAILED {
                for (group, known) in some {
                    for (at, known) in group.positions.iter().zip(known) {
                        results[*at].clone_from(known);
                    }
                }
                continue;
            }
            let fetched = at_once(some, |(group, known)| {
                store.fetch_missing(group.url, &group.needed, room, known.clone())
            });
            for ((group, _), fetched) in some.iter().zip(fetched) {
                if fetched.iter().any(Result::is_err) {
                    self.failed.set(self.failed.get() + 1);
                }
                for (at, files) in group.positions.iter().zip(fetched) {
                    results[*at] = Some(files);
                }
            }
        }
        results
            .into_iter()
            .map(|result| result.unwrap_or(Err(Problem::NotTried)))
            .collect()
    }

    /// Reads what a version asks for.
    fn asks_for(
        &mut self,
        wanted: &Wanted,
        files: Result<Files, Problem>,
        locked: Option<&LockedVersion>,
    ) -> Vec<Wanted> {
        let Some(asked) = self.versions.get_mut(wanted) else {
            return Vec::new();
        };
        let span = asked.span;
        let files = match files {
            Ok(files) => files,
            Err(problem) => {
                let error = describe(&problem, asked, wanted.1, locked);
                self.out.diagnostics.push(error);
                return Vec::new();
            }
        };
        if let (Some(locked), Some(moved)) = (locked, &files.moved) {
            let warning = describe_move(moved, asked, locked);
            self.moved.push((wanted.0.clone(), warning));
        }
        let name = format!("{} {}", asked.name, wanted.1);
        let is_far = !asked.url.starts_with("file://");
        let checkout = canonical(&files.folder).unwrap_or_else(|_| files.folder.clone());
        asked.files = Some(files);

        // The package at the root, and those that its paths lead to.
        let before = self.out.diagnostics.len();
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
                    self.remote_error(CODE, span, &name, &message);
                    continue;
                }
            };
            let leads_out = |path: &str| format!("its path `{path}` leads out of the repository");
            // The files that these lead to become a part of the program.
            let inner = folder.strip_prefix(&checkout).unwrap_or(Path::new(""));
            let depth = inner.components().count();
            for path in manifest.links.iter().flat_map(Link::paths) {
                if self.out.diagnostics.len() >= before + MOST_MISTAKES {
                    return wants;
                }
                if !stays_inside(path, depth) {
                    self.remote_error(REFUSED, span, &name, &leads_out(path));
                }
            }
            for dependency in &manifest.dependencies {
                if self.out.diagnostics.len() >= before + MOST_MISTAKES {
                    return wants;
                }
                if !self.has_room() {
                    self.remote_error(REFUSED, span, &name, TOO_MANY);
                    return wants;
                }
                match &dependency.source {
                    // Whether something is there is nobody's business.
                    Source::Path { path, .. } if !stays_inside(path, depth) => {
                        self.remote_error(REFUSED, span, &name, &leads_out(path));
                    }
                    Source::Path { path, .. } => match find_package(&folder.join(path), path) {
                        Ok(inner) if inner.starts_with(&checkout) => open.push(inner),
                        Ok(_) => self.remote_error(REFUSED, span, &name, &leads_out(path)),
                        Err(message) => self.remote_error(CODE, span, &name, &message),
                    },
                    // On Windows, such an address can also make this computer sign in to another one.
                    Source::Git { url, .. } if is_far && url.starts_with("file://") => {
                        let message = format!("its dependency `{}` is a folder", dependency.name);
                        self.remote_error(REFUSED, span, &name, &message);
                    }
                    Source::Git { .. } => wants.extend(self.ask(dependency, Some((&name, span)))),
                }
            }
        }
        wants
    }

    /// The repositories that only packages of others need, with a tag that isn't where the lock says.
    pub fn moved(&self) -> Vec<String> {
        let mut found = BTreeMap::new();
        for ((repository, _), asked) in &self.versions {
            let is_moved = asked.files.as_ref().is_some_and(|it| it.moved.is_some());
            if is_moved && asked.by.is_some() {
                found.entry(repository).or_insert(&asked.url);
            }
        }
        found.into_values().cloned().collect()
    }

    /// Reports the tags that aren't where the lock says, or some of them and how many others there are.
    fn report_moved(&mut self) {
        let mut counts: HashMap<(Span, String), usize> = HashMap::new();
        let mut by_dependency: BTreeMap<Span, Vec<(usize, Diagnostic)>> = BTreeMap::new();
        for (repository, warning) in std::mem::take(&mut self.moved) {
            let span = warning.span;
            let before = counts.entry((span, repository)).or_default();
            let all = by_dependency.entry(span).or_default();
            all.push((*before, warning));
            *before += 1;
        }
        for (span, mut all) in by_dependency {
            // One of each repository comes before the second of any.
            all.sort_by_key(|(before, _)| *before);
            let more = all.len().saturating_sub(MOST_MOVED);
            let some = all.into_iter().take(MOST_MOVED);
            self.out
                .diagnostics
                .extend(some.map(|(_, warning)| warning));
            if more > 0 {
                let versions = if more == 1 { "version" } else { "versions" };
                let message = format!(
                    "`mosaic.lock` has other commits than the tags for {more} more {versions} that this dependency leads to"
                );
                let warning = Diagnostic::warning(MOVED, span, message);
                self.out.diagnostics.push(warning);
            }
        }
    }

    fn remote_error(&mut self, code: &'static str, span: Span, name: &str, message: &str) {
        let message = format!("{} can't be used: {}", show(name), brief(message));
        let error = Diagnostic::error(code, span, message);
        if !self.out.diagnostics.contains(&error) {
            self.out.diagnostics.push(error);
        }
    }

    // The packages together.

    /// Finds the package that each dependency means, and adds the ones from repositories.
    fn connect(&mut self, choice: &Choice) {
        // Packages that are added here come to the end, and get their own dependencies in turn.
        let mut at = 0;
        while at < self.out.list.len() {
            for dependency in self.out.list[at].manifest.dependencies.clone() {
                if let Some(target) = self.target(at, &dependency, choice) {
                    let found = (dependency.name, target);
                    self.out.list[at].dependencies.push(found);
                }
            }
            at += 1;
        }
    }

    /// The package that a dependency means. Without one, something was reported.
    fn target(&mut self, of: usize, dependency: &Dependency, choice: &Choice) -> Option<usize> {
        let origin = self.out.list[of].origin.clone();
        let (folder, origin) = match &dependency.source {
            Source::Path { path, .. } => {
                let folder = find_package(&self.out.list[of].folder.join(path), path).ok()?;
                if let Some(origin) = &origin
                    && !folder.starts_with(&origin.checkout)
                {
                    return None;
                }
                (folder, origin)
            }
            Source::Git { url, version, .. } => {
                let repository = same_repository(url);
                let chosen = choice.get(&repository, *version)?;
                let asked = &self.versions.get(&(repository, chosen))?;
                let checkout = canonical(&asked.files.as_ref()?.folder).ok()?;
                let origin = Origin {
                    url: asked.url.clone(),
                    version: chosen,
                    checkout: checkout.clone(),
                    span: origin.map_or(dependency.span, |origin| origin.span),
                };
                (checkout, Some(origin))
            }
        };
        if let Some(known) = self.by_folder.get(&folder) {
            return Some(*known);
        }
        let manifest = read_remote(&folder).ok()?;
        Some(self.add(&folder, manifest, origin))
    }

    /// A repository under two addresses gives two packages, and a type of one isn't the same type of the other. Only a commit
    /// tells that it is one repository. This looks where the user can change an address.
    fn find_twins(&mut self) {
        let mut by_commit: HashMap<&str, Vec<&Wanted>> = HashMap::new();
        for (wanted, asked) in &self.versions {
            if let Some(files) = &asked.files {
                by_commit.entry(&files.commit).or_default().push(wanted);
            }
        }
        let mut seen = HashSet::new();
        let mut warnings = Vec::new();
        let own = self.out.list.iter().filter(|one| one.origin.is_none());
        for dependency in own.flat_map(|package| &package.manifest.dependencies) {
            let Source::Git { url, .. } = &dependency.source else {
                continue;
            };
            let repository = same_repository(url);
            if seen.contains(&repository) {
                continue;
            }
            let is_here = |wanted: &&&Wanted| wanted.0 == repository;
            let twin = by_commit
                .values()
                .filter(|all| all.iter().any(|wanted| is_here(&wanted)))
                .flatten()
                .filter(|wanted| !is_here(wanted))
                .min();
            seen.insert(repository.clone());
            let Some(&twin) = twin else {
                continue;
            };
            seen.insert(twin.0.clone());
            let other = &self.versions[twin];
            let message = format!(
                "another address leads to the repository of `{}`, too, so its types are there twice",
                dependency.name
            );
            let mut note = format!("It is `{}`", brief(&without_password(&other.url)));
            if let Some(by) = &other.by {
                note += &format!(", and {} asks for it", show(by));
            }
            let warning = Diagnostic::new(Severity::Warning, CODE, dependency.span, message)
                .note(note + ".")
                .note("With the same address in both places, it is one package.");
            warnings.push(warning);
        }
        self.out.diagnostics.append(&mut warnings);
    }

    fn find_cycles(&mut self) {
        let packages = self.out.list.iter();
        let edges: Vec<Vec<(String, usize)>> = packages
            .map(|package| package.dependencies.clone())
            .collect();
        let mut done = vec![false; edges.len()];
        let mut is_on_way = vec![false; edges.len()];
        let mut count = 0;
        for start in 0..edges.len() {
            // The way to the package that is looked at, with the next dependency to follow for each.
            let mut way = vec![(start, 0)];
            is_on_way[start] = true;
            while let Some((at, next)) = way.last_mut() {
                let at = *at;
                let Some((name, target)) = edges[at].get(*next).filter(|_| !done[at]) else {
                    done[at] = true;
                    is_on_way[at] = false;
                    way.pop();
                    continue;
                };
                *next += 1;
                if is_on_way[*target] {
                    let circle = way.iter().map(|(at, _)| *at);
                    let circle: Vec<usize> = circle.skip_while(|at| at != target).collect();
                    self.cycle(&circle, at, name);
                    count += 1;
                    if count == MOST_CIRCLES {
                        return;
                    }
                } else if !done[*target] {
                    is_on_way[*target] = true;
                    way.push((*target, 0));
                }
            }
        }
    }

    /// Reports that the last package on a way depends on the first one, by the dependency `name`.
    fn cycle(&mut self, circle: &[usize], last: usize, name: &str) {
        let node = &self.out.list[last];
        let own = node
            .manifest
            .dependencies
            .iter()
            .find(|dependency| dependency.name == name);
        let span = match (&node.origin, own) {
            (Some(origin), _) => origin.span,
            (None, Some(own)) => own.span,
            (None, None) => return,
        };
        let names: Vec<&str> = circle
            .iter()
            .map(|at| &*self.out.list[*at].manifest.name)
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
            let circle = format!("The circle is {} → {first}.", names.join(" → "));
            error = error.note(brief(&circle));
        }
        self.out.diagnostics.push(error);
    }
}

/// The folder of a package, or what is wrong with the path to it.
pub(crate) fn find_package(place: &Path, written: &str) -> Result<PathBuf, String> {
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
pub(crate) fn read_remote(folder: &Path) -> Result<Manifest, String> {
    let bytes = files::read(&folder.join("mosaic.toml"), MOST_MANIFEST)
        .map_err(|why| format!("its `mosaic.toml` can't be read: {why}"))?
        .ok_or("it has no `mosaic.toml`")?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| "its `mosaic.toml` can't be read: it isn't UTF-8")?;
    let (manifest, errors) = read_manifest(FileId(0), text);
    match errors.first() {
        Some(error) => Err(brief(&format!("in its `mosaic.toml`, {}", error.message))),
        None => Ok(manifest),
    }
}

fn describe(
    problem: &Problem,
    asked: &Asked,
    version: Version,
    locked: Option<&LockedVersion>,
) -> Diagnostic {
    let name = &brief(&asked.name);
    let error = |message: String| Diagnostic::error("package.version", asked.span, message);
    let mut result = match problem {
        Problem::NoTag(versions) => {
            let mut result = error(format!("`{name}` has no version {version}"));
            let until = versions.partition_point(|other| other.major <= version.major);
            let same = versions[..until].last();
            let same = same.filter(|other| other.major == version.major);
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
        Problem::NotTried => error(format!(
            "nobody asked for version {version} of `{name}`, because too many others can't be used"
        )),
        Problem::NoGit => error(format!(
            "`{name}` comes from a repository, and `git` isn't installed"
        )),
        Problem::Git(message) => error(format!("version {version} of `{name}` can't be fetched"))
            .note(format!("`git` says: {message}")),
        Problem::Files(why) => {
            error(format!("version {version} of `{name}` can't be fetched")).note(why.clone())
        }
        Problem::Refused(why) => {
            let message = format!("version {version} of `{name}` can't be used: {why}");
            Diagnostic::error(REFUSED, asked.span, message)
        }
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
        Problem::NoPlace => error(format!(
            "`{name}` comes from a repository, and there is no place for its files"
        ))
        .note(
            "The system doesn't say where the folder of the user is. `MOSAIC_CACHE` can name another one.",
        ),
        Problem::Cache(place, message) => error(format!(
            "the files of `{name}` can't be kept in `{}`: {message}",
            place.display()
        )),
    };
    result.notes.extend(who_asks(asked, locked));
    result
}

/// Which package of somebody else asks for a version. That one has chosen the name in the message, too, and `mosaic.lock`
/// has no names. So for an entry there, this also says where it comes from.
fn who_asks(asked: &Asked, locked: Option<&LockedVersion>) -> Option<String> {
    let by = show(asked.by.as_ref()?);
    Some(match locked {
        Some(LockedVersion { git, .. }) => {
            let address = brief(&without_password(git));
            format!("{by} asks for it, from `{address}`.")
        }
        None => format!("{by} asks for it."),
    })
}

/// What to do when the tag of a version isn't at the commit in the lock. The build goes on with that commit, so this is no
/// error, but either somebody has changed a version that others use, or a line in the lock that nobody reads.
fn describe_move(moved: &Moved, asked: &Asked, locked: &LockedVersion) -> Diagnostic {
    let LockedVersion {
        commit, version, ..
    } = locked;
    // Whoever makes commits can make two that begin with the same digits.
    let len = match moved {
        Moved::To(other) => {
            let mut digits = commit.chars().zip(other.chars());
            let same = digits.position(|(a, b)| !a.eq_ignore_ascii_case(&b));
            same.map_or(usize::MAX, |same| (same + 1).max(12))
        }
        Moved::Gone => 12,
    };
    let short = |commit: &str| commit.get(..len).unwrap_or(commit).to_owned();
    let (but, why, what) = match moved {
        Moved::To(other) => (
            format!("the tag of this version names {}", short(other)),
            "Either the author has changed this version since",
            "Remove its entry there only if you want the other one.",
        ),
        Moved::Gone => (
            "the repository has no tag for this version".to_owned(),
            "Either the author has withdrawn this version",
            "If the version was withdrawn, use another one.",
        ),
    };
    let message = format!(
        "`mosaic.lock` has the commit {} for `{}` {version}, but {but}",
        short(commit),
        brief(&asked.name)
    );
    let mut warning = Diagnostic::warning(MOVED, asked.span, message)
        .note(format!(
            "{why}, or somebody has changed `mosaic.lock`. Find out which."
        ))
        .note(format!("The commit in `mosaic.lock` is used. {what}"));
    warning.notes.extend(who_asks(asked, Some(locked)));
    warning
}

/// The one path to a file or folder that is there.
pub fn canonical(path: &Path) -> io::Result<PathBuf> {
    let path = fs::canonicalize(path)?;
    // The form that Windows gives isn't understood by all programs.
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(plain) if plain.as_bytes().get(1) == Some(&b':') => Ok(plain.into()),
        _ => Ok(path),
    }
}
