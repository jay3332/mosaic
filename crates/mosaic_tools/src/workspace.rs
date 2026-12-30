//! A package that is open: its files, with what editors have changed in them, and what checking them gives.

#[cfg(test)]
mod tests;

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::{env, fs};

use mosaic_base::progress::{self, What};
use mosaic_base::source::{is_code, is_code_at};
use mosaic_base::{Diagnostic, FileId, SourceMap, Span};
use mosaic_check::package::{LANGUAGES, Loaded, LoadedPackage, Loader, Publish, Version};
use mosaic_check::{Checked, Project, Seen};

use crate::answer::Failure;
use crate::report::{Report, View, count};
use crate::stage::Script;
use crate::style::printable;

/// A package with everything that it depends on, kept in memory.
///
/// Checking happens when somebody asks for the result, and once after each change. Files that didn't change aren't parsed
/// again.
///
/// ```no_run
/// # fn main() -> Result<(), mosaic_tools::Failure> {
/// use mosaic_tools::{Answer, Style, View, Workspace};
///
/// let mut workspace = Workspace::open("examples/mail".as_ref())?;
/// print!("{}", workspace.report(View::default()).text(Style::default()));
///
/// // What an editor shows, before it is saved.
/// workspace.set_text("examples/mail/src/main.mos".as_ref(), "const a = b");
/// assert!(!workspace.report(View::default()).is_ok());
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct Workspace {
    /// Where to look for the package. An absolute path.
    path: PathBuf,
    loader: Loader,
    loaded: Loaded,
    /// Texts of files as editors have them, by their one absolute path. They count in place of those on the disk.
    texts: BTreeMap<PathBuf, Arc<str>>,
    /// Files that exist only in an editor so far.
    unsaved: BTreeMap<PathBuf, FileId>,
    found: Found,
}

/// What has to be known about a package that is only in memory, besides its files: see [`Workspace::in_memory_with`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryPackage {
    /// Its name.
    pub name: String,
    /// What the paths of its files begin with, with a `/` at the end. Nothing for the package that is opened.
    pub folder: String,
    /// Its version, which its app has unless it says something else.
    pub version: Option<String>,
    /// The language that its texts are written in, if that isn't English.
    pub language: Option<String>,
    /// The packages that its imports find: their names there, and their folders.
    pub uses: Vec<(String, String)>,
    /// The pictures in it, such as `images/logo.png`. Of others, `asset` says that they aren't there. Only their names are known, so a text
    /// or bytes from one are empty.
    pub assets: Vec<String>,
}

/// What was found out since the last change.
#[derive(Debug, Default)]
struct Found {
    checked: OnceCell<Checked>,
    /// The same without what the program doesn't use, where nobody has asked for more than what is wrong.
    used: OnceCell<Arc<Checked>>,
    /// What is wrong, and the files that this depends on besides the modules, where a stage has found it.
    problems: OnceCell<(Vec<Diagnostic>, Vec<Seen>)>,
    /// The program for a stage.
    scripts: RefCell<Vec<Arc<Script>>>,
}

/// Checks everything, and says how much that is. The library is checked like the rest, so it counts.
pub(crate) fn check_all(project: &Project) -> Checked {
    let step = progress::begin(What::Checking);
    if step.is_followed() {
        let texts = project
            .files()
            .map(|file| &project.sources().file(file).text);
        let (files, lines) = texts.fold((0, 0), |(files, lines), text| {
            (files + 1, lines + text.lines().count())
        });
        step.reads(files, lines);
    }
    mosaic_check::check(project)
}

impl Workspace {
    /// Opens the package that a path belongs to: a folder with a `mosaic.toml`, something inside of one, or a single file.
    ///
    /// Problems of the package are part of the [report](Self::report). It is a failure if there is nothing to open.
    pub fn open(path: &Path) -> Result<Self, Failure> {
        Self::open_with(path, Loader::default())
    }

    /// The same with settings for packages from repositories.
    pub fn open_with(path: &Path, loader: Loader) -> Result<Self, Failure> {
        let step = progress::begin(What::Reading);
        let loaded = loader.load(path);
        drop(step);
        if loaded.packages.is_empty() {
            return Err(nothing_to_open(path, &loaded));
        }
        Ok(Self {
            path: one_path(path),
            loader,
            loaded,
            texts: BTreeMap::new(),
            unsaved: BTreeMap::new(),
            found: Found::default(),
        })
    }

    /// A package that is nowhere on a disk, as in a browser. [`Self::set_modules`] says what is in it.
    ///
    /// ```
    /// # use mosaic_tools::{View, Workspace};
    /// let mut workspace = Workspace::in_memory("app");
    /// workspace.set_modules(&[("main.mos", "import cards.row.{size}\nexport const twice = size * 2\n"), ("cards/row.mos", "export const size = 1\n")]);
    /// assert!(workspace.report(View::default()).is_ok());
    /// ```
    pub fn in_memory(name: &str) -> Self {
        Self::in_memory_with(&[MemoryPackage {
            name: name.into(),
            ..MemoryPackage::default()
        }])
    }

    /// The same with other packages that it needs. The first one is the one that is opened.
    ///
    /// ```
    /// # use mosaic_tools::workspace::{MemoryPackage, Workspace};
    /// # use mosaic_tools::View;
    /// let app = MemoryPackage { name: "app".into(), uses: vec![("widgets".into(), "widgets:/".into())], ..Default::default() };
    /// let widgets = MemoryPackage { name: "widgets".into(), folder: "widgets:/".into(), ..Default::default() };
    /// let mut workspace = Workspace::in_memory_with(&[app, widgets]);
    /// workspace.set_modules(&[("main.mos", "import widgets.sizes.{small}\nexport const twice = small * 2\n"), ("widgets:/sizes.mos", "export const small = 1\n")]);
    /// assert!(workspace.report(View::default()).is_ok());
    /// ```
    pub fn in_memory_with(packages: &[MemoryPackage]) -> Self {
        let mut loaded = Loaded::default();
        for package in packages {
            let id = loaded.project.add_package(&package.name, &*package.folder);
            if let Some(version) = &package.version {
                loaded.project.set_version(id, version);
            }
            if let Some(language) = &package.language {
                loaded.project.set_language(id, language, Span::default());
            }
            for asset in &package.assets {
                // Nobody has said what is in it.
                loaded.project.add_asset(id, asset, []);
            }
            loaded.packages.push(LoadedPackage {
                id,
                name: package.name.clone(),
                version: Some(Version::default()),
                folder: PathBuf::from(&package.folder),
                source: PathBuf::from(&package.folder),
                manifest: None,
                git: None,
                links: Vec::new(),
                publish: Publish::default(),
                renderer: None,
                max_script: None,
            });
        }
        for (i, package) in packages.iter().enumerate() {
            for (name, folder) in &package.uses {
                if let Some(on) = packages.iter().position(|other| other.folder == *folder) {
                    let ids = (loaded.packages[i].id, loaded.packages[on].id);
                    loaded.project.add_dependency(ids.0, name, ids.1);
                }
            }
        }
        Self {
            path: PathBuf::new(),
            loader: Loader {
                cache: PathBuf::new(),
                offline: true,
                save_lock: false,
                files: None,
            },
            loaded,
            texts: BTreeMap::new(),
            unsaved: BTreeMap::new(),
            found: Found::default(),
        }
    }

    /// Makes these all the files of a package in memory: their paths, such as `cards/track_row.mos` or `languages/de.toml`, and their
    /// texts. What was there and isn't among them goes. Gives whether anything is different now.
    pub fn set_modules(&mut self, modules: &[(&str, &str)]) -> bool {
        let known: BTreeSet<&Path> = modules.iter().map(|(path, _)| Path::new(path)).collect();
        let places = self.unsaved.keys();
        let gone = places.filter(|place| !known.contains(place.as_path()));
        let gone: Vec<PathBuf> = gone.cloned().collect();
        self.change_modules(modules, &gone)
    }

    /// Changes some of the files of a package in memory, takes others out, and leaves the rest as it is. Gives whether anything is
    /// different now.
    pub fn change_modules(&mut self, changed: &[(&str, &str)], gone: &[PathBuf]) -> bool {
        let mut has_changed = false;
        let project = &self.loaded.project;
        let mut there: BTreeSet<FileId> = project.files().chain(project.translations()).collect();
        for (path, text) in changed {
            let place = Path::new(path);
            if let Some(file) = self.unsaved.get(place).copied() {
                if !there.contains(&file) || *self.sources().file(file).text != **text {
                    self.loaded.project.set_file(file, *text);
                    has_changed = true;
                }
                continue;
            }
            has_changed = true;
            let around = self.package_around(place).unwrap_or(self.package());
            let (package, folder) = (around.id, around.folder.to_string_lossy().into_owned());
            let inside = path.strip_prefix(&*folder).unwrap_or(path);
            let project = &mut self.loaded.project;
            let file = match inside.strip_suffix(".toml") {
                Some(language) => {
                    let tag = language.rsplit('/').next().unwrap_or(language);
                    project.add_translations(package, tag, path, *text)
                }
                None => project.add_file(package, inside, *text),
            };
            self.unsaved.insert(place.to_owned(), file);
        }
        for place in gone {
            let Some(file) = self.unsaved.get(place).copied() else {
                continue;
            };
            has_changed |= there.remove(&file);
            if self.project().translations().any(|other| other == file) {
                self.loaded.project.remove_translations(file);
                self.unsaved.remove(place);
            }
            self.loaded.project.remove_file(file);
        }
        if has_changed {
            self.found = Found::default();
        }
        has_changed
    }

    /// The absolute path that was opened: a package, or something in one.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// The packages, as they were loaded.
    pub fn loaded(&self) -> &Loaded {
        &self.loaded
    }

    /// The files of all packages and of the standard library.
    pub fn project(&self) -> &Project {
        &self.loaded.project
    }

    /// Lets files know only a small part of the library without an import, whatever the environment says.
    #[cfg(test)]
    pub(crate) fn use_small_prelude(&mut self) {
        self.loaded.project.use_small_prelude();
        self.found = Found::default();
    }

    /// The texts of all files.
    pub fn sources(&self) -> &SourceMap {
        self.loaded.project.sources()
    }

    /// The package that was opened. The others are its dependencies.
    pub fn package(&self) -> &LoadedPackage {
        &self.loaded.packages[0]
    }

    /// What checking gives. Does the work the first time after a change.
    pub fn checked(&self) -> &Checked {
        let checked = &self.found.checked;
        checked.get_or_init(|| check_all(&self.loaded.project))
    }

    /// What was found out while looking for [`Self::diagnostics`], if somebody has done that since the last change. In the library, only
    /// what the program uses was looked at: see [`mosaic_check::diagnose`].
    pub fn known(&self) -> Option<&Arc<Checked>> {
        self.found.used.get()
    }

    /// What stages have made of the program since the last change.
    pub(crate) fn scripts(&self) -> &RefCell<Vec<Arc<Script>>> {
        &self.found.scripts
    }

    /// Everything that is wrong: with the packages, and in their modules. Finding it takes less than [`Self::checked`], so who
    /// needs both asks for that first. Advice about the library isn't in it, because who uses the library can't follow it.
    pub fn diagnostics(&self) -> impl Iterator<Item = &Diagnostic> {
        let is_std = |d: &Diagnostic| self.loaded.project.is_std(d.span.file);
        let problems = (self.problems().0.iter()).filter(move |d| d.is_error() || !is_std(d));
        self.loaded.diagnostics.iter().chain(problems)
    }

    /// What is wrong in the modules, and the other files that matter to them.
    fn problems(&self) -> (&[Diagnostic], &[Seen]) {
        let Found { checked, used, .. } = &self.found;
        if let Some(checked) = checked.get() {
            return (&checked.diagnostics, &checked.seen);
        }
        if used.get().is_none()
            && let Some((problems, seen)) = self.found_by_stage()
        {
            return (problems, seen);
        }
        let used = used.get_or_init(|| {
            let _step = progress::begin(What::Checking);
            mosaic_check::diagnose(self.project()).into()
        });
        (&used.diagnostics, &used.seen)
    }

    /// The same, if a stage has looked at everything.
    fn found_by_stage(&self) -> Option<&(Vec<Diagnostic>, Vec<Seen>)> {
        let found = &self.found.problems;
        if found.get().is_none() {
            let scripts = self.found.scripts.borrow();
            let known = scripts.iter().find_map(|script| {
                let problems = script.of_everything()?;
                Some((problems.to_vec(), script.seen().to_vec()))
            });
            let _ = found.set(known?);
        }
        found.get()
    }

    /// The files and folders besides the modules that the program depends on, such as those that `asset` names. This checks it, if
    /// nobody has yet.
    pub fn seen(&self) -> Vec<Seen> {
        let known = self.known_seen();
        known.unwrap_or_else(|| self.problems().1.to_vec())
    }

    /// The same, each once, if the program was checked for whatever reason.
    fn known_seen(&self) -> Option<Vec<Seen>> {
        let checked = self.found.checked.get().map(|checked| &checked.seen[..]);
        let used = self.found.used.get().map(|used| &used.seen[..]);
        let problems = self.found.problems.get().map(|(_, seen)| &seen[..]);
        let scripts = self.found.scripts.borrow();
        let all = checked.into_iter().chain(used).chain(problems);
        let all: Vec<&[Seen]> = all
            .chain(scripts.iter().map(|script| script.seen()))
            .collect();
        if all.is_empty() {
            return None;
        }
        let mut known = HashSet::new();
        let seen = all.into_iter().flatten();
        Some(seen.filter(|one| known.insert(*one)).cloned().collect())
    }

    /// Whether what is known is out of date, because of a file that isn't a module.
    fn is_outdated(&self) -> bool {
        let seen = self.known_seen().unwrap_or_default();
        seen.iter().any(Seen::has_changed)
    }

    /// Whether the package can't be read, or these files of it can't be understood. What they mean isn't looked at.
    pub(crate) fn has_errors_in(&self, files: impl IntoIterator<Item = FileId>) -> bool {
        let mut of_package = self.loaded.diagnostics.iter();
        let mut files = files.into_iter();
        of_package.any(Diagnostic::is_error)
            || files.any(|file| !self.loaded.project.parsed(file).is_ok())
    }

    /// Everything that is wrong, ordered for people and agents.
    pub fn report(&self, view: View) -> Report<'_> {
        let subject = self.subject();
        let can_edit = |file| self.can_edit(file);
        Report::new(self.sources(), subject, self.diagnostics(), &can_edit, view)
    }

    /// What reports are about: `mail, 5 files`.
    pub(crate) fn subject(&self) -> String {
        match self.files().count() {
            // Its files can't be read, or there are none.
            0 => self.name(),
            files => format!("{}, {}", self.name(), count(files, "file")),
        }
    }

    /// The name of the package for messages.
    pub fn name(&self) -> String {
        let package = self.package();
        if package.name.is_empty() {
            let folder = package.folder.file_name().unwrap_or_default();
            printable(&folder.to_string_lossy()).into_owned()
        } else {
            package.name.clone()
        }
    }

    /// The modules of the package that was opened, in the order of their paths.
    pub fn files(&self) -> impl Iterator<Item = FileId> {
        self.files_of(self.package())
    }

    /// The modules of the package that was opened which are in a file or folder, or all of them without one.
    pub fn files_in(&self, place: Option<&Path>) -> Vec<FileId> {
        let all: Vec<FileId> = self.files().collect();
        let Some(place) = place.map(one_path) else {
            return all;
        };
        let is_meant = |file: &FileId| {
            let found = self.place(*file);
            found.is_some_and(|found| found.starts_with(&place))
        };
        let some: Vec<FileId> = all.iter().copied().filter(is_meant).collect();
        // `mosaic.toml` stands for the whole package.
        if some.is_empty() && place.ends_with("mosaic.toml") {
            all
        } else {
            some
        }
    }

    /// The modules of one of the packages.
    pub fn files_of<'a>(&'a self, package: &'a LoadedPackage) -> impl Iterator<Item = FileId> + 'a {
        let files = self.project().files();
        files.filter(|file| {
            self.place(*file)
                .and_then(|place| self.package_around(place))
                .is_some_and(|around| around.id == package.id)
        })
    }

    /// The path of a module in an import: `cards.track_row` for `src/cards/track_row.mos`. `None` for files outside of the
    /// packages, such as those of the standard library.
    pub fn module_path(&self, file: FileId) -> Option<String> {
        let place = self.place(file)?;
        let package = self.package_around(place)?;
        let inside = place.strip_prefix(&package.source).ok()?;
        let inside = inside.with_extension("");
        let parts = inside.iter().map(|part| part.to_string_lossy());
        Some(parts.collect::<Vec<_>>().join("."))
    }

    /// Where a file is. Those of the standard library are nowhere.
    pub fn place(&self, file: FileId) -> Option<&Path> {
        self.loaded.place(file).or_else(|| {
            let found = self.unsaved.iter().find(|(_, id)| **id == file);
            found.map(|(place, _)| place.as_path())
        })
    }

    /// The file at a place. Also finds `mosaic.toml` and files that can't be read, which aren't among the modules.
    pub fn file_at(&self, place: &Path) -> Option<FileId> {
        let place = one_path(place);
        let unsaved = self.unsaved.get(&place).copied();
        unsaved.or_else(|| self.loaded.file_at(&place))
    }

    /// Whether a file belongs to the user, and not to the library or a repository of somebody else.
    pub fn can_edit(&self, file: FileId) -> bool {
        let place = self.place(file);
        match place.and_then(|place| self.package_around(place)) {
            Some(package) => package.git.is_none(),
            // One in another folder that `mosaic.toml` names, which only a package of the user can do.
            None => place.is_some() && SourceMap::is_found(file),
        }
    }

    /// Whether a place belongs to one of the packages.
    pub(crate) fn is_in(&self, package: &LoadedPackage, place: &Path) -> bool {
        self.package_around(place)
            .is_some_and(|around| around.id == package.id)
    }

    /// The package that a file belongs to. The standard library isn't among them.
    pub fn package_of(&self, file: FileId) -> Option<&LoadedPackage> {
        self.package_around(self.place(file)?)
    }

    /// The package that a place is in. One can lie inside of the folder of another.
    fn package_around(&self, place: &Path) -> Option<&LoadedPackage> {
        let packages = self.loaded.packages.iter();
        let around = packages.filter(|package| {
            if package.version.is_none() {
                // A single file is all there is of its package.
                self.loaded.packages.len() == 1 && place.parent() == Some(&package.folder)
            } else {
                place.starts_with(&package.source) || place.starts_with(&package.folder)
            }
        });
        around.max_by_key(|package| package.folder.components().count())
    }

    /// Gives a file the text that an editor has, saved or not. Files that aren't on the disk yet are added if they are in a
    /// package that is open. Returns whether the file belongs to the packages that are open.
    pub fn set_text(&mut self, place: &Path, text: impl Into<Arc<str>>) -> bool {
        let place = one_path(place);
        let text = text.into();
        self.texts.insert(place.clone(), text.clone());
        let is_known = self.put(&place, &text);
        if is_known {
            self.found = Found::default();
        }
        is_known
    }

    /// Forgets the text of an editor that was closed. What is on the disk counts again.
    pub fn forget_text(&mut self, place: &Path) -> Result<bool, Failure> {
        match self.texts.remove(&one_path(place)) {
            Some(_) => self.refresh(),
            None => Ok(false),
        }
    }

    /// Whether an editor has a text for this file.
    pub fn is_open_in_editor(&self, place: &Path) -> bool {
        self.texts.contains_key(&one_path(place))
    }

    /// Puts a text in the place of the one in the project.
    fn put(&mut self, place: &Path, text: &Arc<str>) -> bool {
        let known = self.loaded.file_at(place);
        if let Some(file) = known.or_else(|| self.unsaved.get(place).copied()) {
            let is_translation = self.project().translations().any(|other| other == file);
            if !is_code_at(place) && !is_translation {
                // `mosaic.toml` says which files there are, which is read from the disk.
                return true;
            }
            self.loaded.project.set_file(file, text.clone());
            // Whatever was wrong with reading it doesn't matter any more.
            self.loaded.diagnostics.retain(|d| {
                d.span.file != file || !matches!(d.code, "syntax.encoding" | "package.file")
            });
            return true;
        }
        let Some(package) = self.package_around(place) else {
            return false;
        };
        if package.version.is_none() || package.git.is_some() || !is_code_at(place) {
            return false;
        }
        let Ok(inside) = place.strip_prefix(&package.source) else {
            return false;
        };
        let parts: Vec<_> = inside.iter().map(|part| part.to_string_lossy()).collect();
        let (id, path) = (package.id, parts.join("/"));
        let file = self.loaded.project.add_file(id, &path, text.clone());
        self.unsaved.insert(place.to_owned(), file);
        true
    }

    /// Adds an empty file for a language to the package that was opened, only in memory.
    pub(crate) fn add_language(&mut self, tag: &str, path: &str) {
        let package = self.package().id;
        self.loaded.project.add_translations(package, tag, path, "");
        self.found = Found::default();
    }

    /// Changes a text in memory, without an editor that has it.
    pub(crate) fn change(&mut self, file: FileId, text: impl Into<Arc<str>>) {
        let is_module = self.project().files().any(|other| other == file);
        self.loaded.project.set_file(file, text);
        if !is_module {
            self.loaded.project.remove_file(file);
        }
        self.found = Found::default();
    }

    /// Reads everything from the disk again, and gives whether something has changed. Numbers of files can be others then.
    ///
    /// When there is nothing to open any more, that is a failure, and everything stays as it was.
    pub fn refresh(&mut self) -> Result<bool, Failure> {
        let new = self.loader.load(&self.path);
        if new.packages.is_empty() {
            return Err(nothing_to_open(&self.path, &new));
        }
        let old = std::mem::replace(&mut self.loaded, new);
        self.loaded.project.go_on_after(&old.project);
        self.unsaved.clear();
        for (place, text) in std::mem::take(&mut self.texts) {
            self.put(&place, &text);
            self.texts.insert(place, text);
        }
        if old.diagnostics != self.loaded.diagnostics || !has_same_files(&old, &self.loaded) {
            self.found = Found::default();
            return Ok(true);
        }
        // Then the syntax trees of files that are as they were can stay.
        let mut has_changed = self.is_outdated();
        let mut project = old.project;
        let new = &self.loaded.project;
        for file in new.files().chain(new.translations()) {
            let text = &self.loaded.project.sources().file(file).text;
            if project.sources().file(file).text != *text {
                has_changed = true;
                project.set_file(file, text.clone());
            }
        }
        self.loaded.project = project;
        if has_changed {
            self.found = Found::default();
        }
        Ok(has_changed)
    }

    /// Something without code has changed, such as a picture, and [`Self::refresh`] may not have noticed, because it only looks at the
    /// time and the size. What was found out about the program may be wrong now.
    pub fn forget(&mut self) {
        self.found = Found::default();
    }

    /// Folders and files whose changes matter to this program, besides those of [`Self::seen`].
    pub fn watched(&self) -> Vec<PathBuf> {
        let mut places = Vec::new();
        for package in &self.loaded.packages {
            if package.git.is_some() {
                continue;
            }
            if package.version.is_none() {
                places.extend(
                    self.files_of(package)
                        .filter_map(|f| self.place(f))
                        .map(Path::to_owned),
                );
                continue;
            }
            places.push(package.folder.join("mosaic.toml"));
            places.push(package.source.clone());
            places.push(package.folder.join(LANGUAGES));
            places.push(package.folder.join("fonts"));
        }
        places
    }
}

/// Whether two states of a program have the same packages with the same files, whatever is in the modules.
fn has_same_files(a: &Loaded, b: &Loaded) -> bool {
    let has_same_packages = a.packages.len() == b.packages.len()
        && a.packages.iter().zip(&b.packages).all(|(a, b)| {
            (&a.name, &a.folder, &a.source, a.version) == (&b.name, &b.folder, &b.source, b.version)
        });
    let (old, new) = (a.project.sources(), b.project.sources());
    let translations: Vec<FileId> = a.project.translations().collect();
    has_same_packages
        && a.project.files().eq(b.project.files())
        && translations.iter().copied().eq(b.project.translations())
        && old.iter().count() == new.iter().count()
        && old.iter().zip(new.iter()).all(|((file, a), (_, b))| {
            // `mosaic.toml` and `mosaic.lock` say which packages depend on which.
            let has_content = is_code(&a.path) || translations.contains(&file);
            a.path == b.path && (has_content || a.text == b.text)
        })
}

/// Why there is no package at a path.
fn nothing_to_open(path: &Path, loaded: &Loaded) -> Failure {
    let message = match loaded.diagnostics.first() {
        Some(reason) => reason.message.clone(),
        None => format!("there is nothing to open at `{}`", path.display()),
    };
    let mut failure = Failure::usage(message);
    if let Some(reason) = loaded.diagnostics.first() {
        failure.hints.extend(reason.notes.iter().cloned());
    }
    if path.is_dir() {
        failure = failure.hint("`mosaic new <name>` makes a package.");
    }
    failure
}

/// The one absolute path to a file, also if it isn't there yet.
pub(crate) fn one_path(place: &Path) -> PathBuf {
    if let Ok(found) = fs::canonicalize(place) {
        return without_prefix(found);
    }
    let whole = env::current_dir().unwrap_or_default().join(place);
    // From the deepest folder that is there, the rest can only be followed by its words.
    for around in whole.ancestors().skip(1) {
        let Ok(found) = fs::canonicalize(around) else {
            continue;
        };
        let mut path = without_prefix(found);
        let rest = whole.strip_prefix(around).unwrap_or(place);
        for part in rest.components() {
            match part {
                Component::ParentDir => {
                    path.pop();
                }
                Component::CurDir => {}
                part => path.push(part),
            }
        }
        return path;
    }
    whole
}

/// Windows gives paths in a form that not all programs understand.
fn without_prefix(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(plain) if plain.as_bytes().get(1) == Some(&b':') => plain.into(),
        _ => path,
    }
}
