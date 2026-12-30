//! The files that are checked together.

use std::path::PathBuf;
use std::sync::{Arc, LazyLock, OnceLock};

use mosaic_base::source::without_ending;
use mosaic_base::{FileId, IndexVec, SourceMap, Span, define_index};
use mosaic_package::Standards;
use mosaic_syntax::Parsed;

use crate::assets::Elsewhere;
use crate::library::{Home, Reach, home_of, is_small, reach};

include!(concat!(env!("OUT_DIR"), "/std.rs"));

define_index! {
    /// A package of a [`Project`].
    PackageId;
}

/// The library alone.
static ONLY_STD: LazyLock<Project> = LazyLock::new(Project::with_std);

/// A package: a folder with modules.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Package {
    /// The name in its `mosaic.toml`.
    pub name: String,
    /// The version in its `mosaic.toml`.
    pub version: String,
    /// The folder with its `mosaic.toml`, on this machine.
    pub place: Option<PathBuf>,
    /// The same as shown in messages, with a `/` at the end or empty.
    pub shown: String,
    /// Files that aren't modules with what is in them, for packages without a place.
    pub assets: Vec<(String, Arc<[u8]>)>,
    /// `[assets]` in its `mosaic.toml`.
    pub elsewhere: Vec<Elsewhere>,
    /// The source root as shown in messages, such as `src/`.
    pub folder: String,
    /// Names that imports find other packages under.
    pub dependencies: Vec<(String, PackageId)>,
    /// `language` in its `mosaic.toml`: the one that its texts are written in.
    pub language: Option<(String, Span)>,
    /// Its files with translations, by their languages: `languages/de.toml`.
    pub languages: Vec<(String, FileId)>,
}

/// A file and what it is a module of.
#[derive(Clone, Debug)]
pub(crate) struct File {
    pub package: PackageId,
    /// Below the source root: `cards/track_row.mos`.
    pub path: String,
    /// Made at the first use, and again after a change. Copies of a project share it, so the library is parsed once for the
    /// whole process.
    parsed: Arc<OnceLock<Arc<Parsed>>>,
    /// Taken out again. Ids stay as they are.
    removed: bool,
    /// Taken out because it isn't text. Imports from it aren't mistakes.
    unreadable: bool,
}

/// Packages with their files, and the standard library.
///
/// A project keeps the syntax trees of its files, so checking again after a change parses only what has changed.
///
/// ```
/// let mut project = mosaic_check::Project::new();
/// let app = project.add_package("app", "src/");
/// let main = project.add_file(app, "main.mos", "export func twice(n: int) -> int = n * 2\n");
/// assert!(mosaic_check::check(&project).diagnostics.is_empty());
///
/// project.set_file(main, "export func twice(n: int) -> int = n * 2.0\n");
/// assert_eq!(mosaic_check::check(&project).diagnostics[0].code, "type.operator");
/// ```
#[derive(Clone, Debug)]
pub struct Project {
    pub(crate) sources: SourceMap,
    pub(crate) packages: IndexVec<PackageId, Package>,
    pub(crate) files: IndexVec<FileIx, File>,
    /// What is in the folders with assets.
    pub(crate) listed: crate::assets::Listed,
    /// `[standards]` in the `mosaic.toml` of the package that is built.
    standards: Standards,
    /// Files know only the names of [`crate::library::PRELUDE`] without an import, and not the whole library.
    has_small_prelude: bool,
}

define_index! {
    /// The same number as the [`FileId`].
    FileIx;
}

/// The version of a package that says none, such as a single file.
const UNKNOWN_VERSION: &str = "0.1.0";

/// The standard library.
pub(crate) const STD_PACKAGE: PackageId = PackageId(0);

impl Default for Project {
    fn default() -> Self {
        Self::new()
    }
}

impl Project {
    /// A project with nothing but the standard library, whose files have the first ids in every project.
    pub fn new() -> Self {
        ONLY_STD.clone()
    }

    /// The same with one of the preludes.
    pub(crate) fn with_prelude(is_small: bool) -> Self {
        let mut project = Self::new();
        project.has_small_prelude = is_small;
        project
    }

    fn with_std() -> Self {
        let mut project = Self {
            sources: SourceMap::new(),
            packages: IndexVec::new(),
            files: IndexVec::new(),
            listed: Default::default(),
            standards: Standards::default(),
            has_small_prelude: is_small(),
        };
        project.packages.push(Package {
            name: "std".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            place: None,
            shown: String::new(),
            assets: Vec::new(),
            elsewhere: Vec::new(),
            folder: "std/".into(),
            dependencies: Vec::new(),
            language: None,
            languages: Vec::new(),
        });
        for (path, text) in STD {
            project.add_file(STD_PACKAGE, path, *text);
        }
        project
    }

    /// Whether files know only a small part of the library without an import. `MOSAIC_PRELUDE=small` says it, until it is always so.
    pub fn has_small_prelude(&self) -> bool {
        self.has_small_prelude
    }

    /// Lets files know only a small part of the library without an import, whatever the environment says.
    pub fn use_small_prelude(&mut self) {
        self.has_small_prelude = true;
    }

    /// A project whose only package is a single file.
    pub fn single(path: &str, text: impl Into<Arc<str>>) -> Self {
        let mut project = Self::new();
        let (folder, file) = path.rsplit_once('/').map_or(("", path), |(f, p)| (f, p));
        let folder = if folder.is_empty() {
            String::new()
        } else {
            format!("{folder}/")
        };
        let name = without_ending(file).unwrap_or(file);
        let package = project.add_package(name, folder);
        project.add_file(package, file, text);
        project
    }

    /// Adds a package. The first one is the one that is built, the others are found by [`Self::add_dependency`].
    ///
    /// `folder` is the source root as messages should show it, with a `/` at the end or empty.
    pub fn add_package(&mut self, name: &str, folder: impl Into<String>) -> PackageId {
        self.packages.push(Package {
            name: name.into(),
            version: UNKNOWN_VERSION.into(),
            place: None,
            shown: String::new(),
            assets: Vec::new(),
            elsewhere: Vec::new(),
            folder: folder.into(),
            dependencies: Vec::new(),
            language: None,
            languages: Vec::new(),
        })
    }

    /// Sets the version of a package, which its app has unless it says something else.
    pub fn set_version(&mut self, package: PackageId, version: &str) {
        self.packages[package].version = version.into();
    }

    /// Lets imports in `of` find the package `on` under `name`.
    pub fn add_dependency(&mut self, of: PackageId, name: &str, on: PackageId) {
        self.packages[of].dependencies.push((name.into(), on));
    }

    /// Whether a package uses another one, itself or by way of others.
    pub(crate) fn depends_on(&self, package: PackageId, on: PackageId) -> bool {
        let mut seen = vec![package];
        let mut next = 0;
        while let Some(of) = seen.get(next).copied() {
            next += 1;
            for (_, used) in &self.packages[of].dependencies {
                if *used == on {
                    return true;
                }
                if !seen.contains(used) {
                    seen.push(*used);
                }
            }
        }
        false
    }

    /// Adds a file. `path` leads to it below the source root of the package: `cards/track_row.mos`.
    pub fn add_file(
        &mut self,
        package: PackageId,
        path: &str,
        text: impl Into<Arc<str>>,
    ) -> FileId {
        let shown = format!("{}{path}", self.packages[package].folder);
        let id = self.sources.add(shown, text);
        let file = File {
            package,
            path: path.into(),
            parsed: Arc::default(),
            removed: false,
            unreadable: false,
        };
        let ix = self.files.push(file);
        debug_assert_eq!(ix.0, id.0);
        id
    }

    /// Says in which language the texts of a package are written, by the value in its `mosaic.toml`. Otherwise that is English.
    pub fn set_language(&mut self, package: PackageId, tag: &str, span: Span) {
        self.packages[package].language = Some((tag.into(), span));
    }

    /// Says which standards the program is to meet, as `[standards]` in the `mosaic.toml` of the package that is built does.
    ///
    /// ```
    /// use mosaic_check::package::{Standards, Wcag};
    ///
    /// let code = "component A { Text(\"b\", color: raw #dddddd, background: raw #ffffff) }\n";
    /// let mut project = mosaic_check::Project::single("a.mos", code);
    /// assert!(mosaic_check::check(&project).is_ok());
    /// project.set_standards(Standards { wcag: Some(Wcag::V22), ..Standards::default() });
    /// assert!(!mosaic_check::check(&project).is_ok());
    /// ```
    pub fn set_standards(&mut self, standards: Standards) {
        self.standards = standards;
    }

    /// The standards that the program is to meet.
    pub fn standards(&self) -> Standards {
        self.standards
    }

    /// Adds the translations of a package into a language. `path` is how messages show the file: `languages/de.toml`. It isn't one of
    /// the [`Self::files`], which are modules.
    pub fn add_translations(
        &mut self,
        package: PackageId,
        tag: &str,
        path: &str,
        text: impl Into<Arc<str>>,
    ) -> FileId {
        let file = self.add_other_file(package, path, text);
        self.packages[package].languages.push((tag.into(), file));
        file
    }

    /// Forgets the translations in a file of [`Self::add_translations`].
    pub fn remove_translations(&mut self, file: FileId) {
        for package in self.packages.iter_mut() {
            package.languages.retain(|(_, other)| *other != file);
        }
    }

    /// The files with translations of all packages.
    pub fn translations(&self) -> impl Iterator<Item = FileId> + '_ {
        let packages = self.packages.iter();
        packages.flat_map(|package| package.languages.iter().map(|(_, file)| *file))
    }

    /// Adds a file that isn't a module, for messages. `path` is how they show it.
    pub(crate) fn add_other_file(
        &mut self,
        package: PackageId,
        path: &str,
        text: impl Into<Arc<str>>,
    ) -> FileId {
        // The path of a module is shown below the folder of its package.
        let folder = std::mem::take(&mut self.packages[package].folder);
        let file = self.add_file(package, path, text);
        self.packages[package].folder = folder;
        self.remove_file(file);
        file
    }

    /// Replaces the text of a file.
    pub fn set_file(&mut self, file: FileId, text: impl Into<Arc<str>>) {
        let text = text.into();
        let is_module = !self.translations().any(|other| other == file);
        let entry = &mut self.files[FileIx(file.0)];
        entry.removed &= !is_module;
        entry.unreadable &= !is_module;
        if *self.sources.file(file).text != *text {
            entry.parsed = Arc::default();
            self.sources.update(file, text);
        }
    }

    /// Whether another project is the same, but for the text of one file.
    pub fn is_same_but_for(&self, file: FileId, other: &Self) -> bool {
        let is_same_text = |id: FileId| {
            let (a, b) = (self.sources.file(id), other.sources.file(id));
            Arc::ptr_eq(&a.text, &b.text) || a.text == b.text
        };
        let mut files = self.files.iter_enumerated();
        self.files.len() == other.files.len()
            && self.packages == other.packages
            && files.all(|(ix, a)| {
                let (id, b) = (FileId(ix.0), &other.files[ix]);
                a.removed == b.removed
                    && a.unreadable == b.unreadable
                    && a.package == b.package
                    && a.path == b.path
                    && (id == file || is_same_text(id))
            })
    }

    /// Takes a file out. Its id isn't used again, except by [`Self::set_file`], which puts it back.
    pub fn remove_file(&mut self, file: FileId) {
        self.files[FileIx(file.0)].removed = true;
    }

    /// Takes out a module that isn't text, which has been reported.
    pub(crate) fn remove_unreadable(&mut self, file: FileId) {
        self.remove_file(file);
        self.files[FileIx(file.0)].unreadable = true;
    }

    /// The packages and paths of the modules that aren't text, such as `cards.track`.
    pub(crate) fn unreadable(&self) -> impl Iterator<Item = (PackageId, String)> + '_ {
        let files = self.files.iter().filter(|file| file.unreadable);
        files.map(|file| {
            let path = without_ending(&file.path).unwrap_or(&file.path);
            (file.package, path.replace('/', "."))
        })
    }

    /// The texts of all files.
    pub fn sources(&self) -> &SourceMap {
        &self.sources
    }

    /// Goes on with the files that [`check`](crate::check) has found for a project before this one, such as `menu.toml`, so that its messages can
    /// still be shown.
    pub fn go_on_after(&mut self, before: &Self) {
        self.sources.go_on_with(before.sources.found());
    }

    /// The file with this path as messages show it.
    pub fn find(&self, path: &str) -> Option<FileId> {
        self.sources.find(path)
    }

    /// The package that is built, if there is one.
    pub fn root(&self) -> Option<PackageId> {
        (self.packages.len() > 1).then_some(PackageId(1))
    }

    /// All packages, first the standard library and then the one that is built.
    pub fn packages(&self) -> impl Iterator<Item = PackageId> + '_ {
        self.packages.iter_enumerated().map(|(id, _)| id)
    }

    /// The package that a file belongs to, whether it is a module or something else.
    pub fn package_of(&self, file: FileId) -> PackageId {
        self.files[FileIx(file.0)].package
    }

    /// The path of a file in its package, as it was added: `cards/track_row.mos`.
    pub fn path_in_package(&self, file: FileId) -> &str {
        &self.files[FileIx(file.0)].path
    }

    /// The packages that imports in this one find, with the names that they have there.
    pub fn dependencies(&self, of: PackageId) -> impl Iterator<Item = (&str, PackageId)> + '_ {
        let all = self.packages[of].dependencies.iter();
        all.map(|(name, on)| (&**name, *on))
    }

    /// The language that the texts of a package are written in, if its `mosaic.toml` says it.
    pub fn language(&self, package: PackageId) -> Option<&str> {
        let (tag, _) = self.packages[package].language.as_ref()?;
        Some(tag)
    }

    /// The translations of a package: the language and the file of each.
    pub fn languages(&self, package: PackageId) -> impl Iterator<Item = (&str, FileId)> + '_ {
        let all = self.packages[package].languages.iter();
        all.map(|(tag, file)| (&**tag, *file))
    }

    /// The version of a package.
    pub fn version(&self, package: PackageId) -> &str {
        &self.packages[package].version
    }

    /// The name of a package.
    pub fn package_name(&self, package: PackageId) -> &str {
        &self.packages[package].name
    }

    /// How the module that exports a name of a file is written in the imports of another one: `cards.track_row`, `charts.axis` in a package that
    /// is found under the name `charts`, or `std.ui` for the library. `None` if it can't be imported there, as what needs no import, and for
    /// files with data.
    ///
    /// ```
    /// let mut project = mosaic_check::Project::new();
    /// let app = project.add_package("app", "");
    /// let main = project.add_file(app, "main.mos", "");
    /// let types = project.find("std/core/types.mos").unwrap();
    /// assert_eq!(project.import_path("Point", types, main).as_deref(), Some("std.drawing"));
    /// assert_eq!(project.import_path("Order", types, main), None);
    /// ```
    pub fn import_path(&self, name: &str, file: FileId, from: FileId) -> Option<String> {
        if !self.is_std(file) {
            return self.path_from(file, from);
        }
        match home_of(&self.module_path(file), name)? {
            Home::Module(module) => Some(format!("std.{module}")),
            Home::Prelude | Home::Behind => None,
        }
    }

    /// The same for a file as a whole, which is a module by itself. Of the library, only a few are.
    pub fn path_from(&self, file: FileId, from: FileId) -> Option<String> {
        if SourceMap::is_found(file) || SourceMap::is_found(from) {
            return None;
        }
        let (to, from) = (&self.files[FileIx(file.0)], &self.files[FileIx(from.0)]);
        let path = self.module_path(file);
        if to.package == from.package {
            return Some(path);
        }
        if to.package == STD_PACKAGE {
            return match reach(&path) {
                Reach::Import(name) => Some(name.to_owned()),
                Reach::Everywhere | Reach::Inside => None,
            };
        }
        let mut dependencies = self.packages[from.package].dependencies.iter();
        let (name, _) = dependencies.find(|(_, on)| *on == to.package)?;
        // A package can have a module with its own name, which stands for all of it.
        Some(match path == *name {
            true => path,
            false => format!("{name}.{path}"),
        })
    }

    /// Where a program finds what a file of the library declares with this name. Another file can have something else with the same one.
    pub fn home(&self, name: &str, file: FileId) -> Option<Home> {
        let path = self.is_std(file).then(|| self.module_path(file))?;
        home_of(&path, name)
    }

    /// The path of a file as a module in its package: `cards.track_row`.
    pub(crate) fn module_path(&self, file: FileId) -> String {
        let path = &self.files[FileIx(file.0)].path;
        without_ending(path).unwrap_or(path).replace('/', ".")
    }

    /// Whether a file belongs to the standard library.
    pub fn is_std(&self, file: FileId) -> bool {
        !SourceMap::is_found(file) && self.files[FileIx(file.0)].package == STD_PACKAGE
    }

    /// Whether a file has the icons of the library. They are half of its text. The list of all of them, in `icons/all.mos`, isn't one.
    pub(crate) fn has_icons(&self, file: FileId) -> bool {
        self.is_std(file) && self.files[FileIx(file.0)].path == "icons/lucide.mos"
    }

    /// Whether the files of the library are those that this program was built with.
    pub(crate) fn has_usual_library(&self) -> bool {
        let usual = &ONLY_STD.files;
        // A file with another text has a new place for its syntax tree.
        let is_usual = |(a, b): (&File, &File)| !a.removed && Arc::ptr_eq(&a.parsed, &b.parsed);
        self.files.iter().zip(usual.iter()).all(is_usual)
            && self
                .files
                .iter()
                .skip(usual.len())
                .all(|file| file.package != STD_PACKAGE)
    }

    /// Tokens, comments and syntax tree of a file.
    pub fn parsed(&self, file: FileId) -> &Arc<Parsed> {
        let text = &self.sources.file(file).text;
        let entry = &self.files[FileIx(file.0)];
        entry
            .parsed
            .get_or_init(|| Arc::new(mosaic_syntax::parse(file, text)))
    }

    /// Ids of the files that are there.
    pub fn files(&self) -> impl Iterator<Item = FileId> + '_ {
        let files = self.files.iter_enumerated();
        files
            .filter(|(_, f)| !f.removed)
            .map(|(ix, _)| FileId(ix.0))
    }

    /// Parses every file that hasn't been, on several threads when that pays off.
    pub fn parse_all(&self) {
        self.parse(self.files());
    }

    /// The same for some of the files. Those of the library come first, one after the other, so that names are met in the same
    /// order each time: their numbers say which comes first where a program is written.
    pub(crate) fn parse(&self, files: impl Iterator<Item = FileId>) {
        let (library, own): (Vec<_>, Vec<_>) = files.partition(|file| self.is_std(*file));
        for file in library {
            self.parsed(file);
        }
        let mut todo: Vec<(usize, FileId)> = own
            .into_iter()
            .filter(|f| self.files[FileIx(f.0)].parsed.get().is_none())
            .map(|f| (self.sources.file(f).text.len(), f))
            .collect();
        let total: usize = todo.iter().map(|(size, _)| size).sum();
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let threads = threads.min(todo.len()).min(total / LEAST_WORK).min(8);
        if threads < 2 {
            for (_, file) in todo {
                self.parsed(file);
            }
            return;
        }
        // Whoever is done takes the largest file that is left.
        todo.sort_by_key(|(size, file)| (std::cmp::Reverse(*size), *file));
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..threads {
                std::thread::Builder::new()
                    .stack_size(PARSER_STACK)
                    .spawn_scoped(scope, || {
                        while let Some((_, file)) =
                            todo.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                        {
                            self.parsed(*file);
                        }
                    })
                    .expect("starting a thread");
            }
        });
    }
}

/// Bytes of source for which a thread is worth starting.
const LEAST_WORK: usize = 100_000;

/// Room for the deepest nesting that the parser follows.
const PARSER_STACK: usize = 8 << 20;
