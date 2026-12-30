//! The files that are checked together.

use std::path::PathBuf;
use std::sync::{Arc, LazyLock, OnceLock};

use mosaic_base::source::without_ending;
use mosaic_base::{Diagnostic, FileId, IndexVec, SourceMap, Span, Symbol, Text, define_index};
use mosaic_syntax::Parsed;
use mosaic_syntax::ast::Module;

use crate::library::{Reach, reach};

include!(concat!(env!("OUT_DIR"), "/std.rs"));

define_index! {
    /// A package of a [`Project`].
    PackageId;
}

/// Files of the standard library, parsed once for the whole process. They have the first ids in every project. Tokens and comments, a
/// third of the memory, are left out: see [`Project::parsed`].
static STD_TREES: LazyLock<Vec<Arc<Kept>>> = LazyLock::new(|| {
    let trees: Vec<OnceLock<_>> = STD.iter().map(|_| OnceLock::new()).collect();
    let sizes = STD.iter().map(|(_, text)| text.len());
    on_threads(sizes.collect(), |i| {
        let parsed = mosaic_syntax::parse(FileId(i as u32), STD[i].1);
        let tree = Kept::new(Parsed {
            // A copy has no spare room in its lists.
            module: parsed.module.clone(),
            tokens: Vec::new(),
            comments: Vec::new(),
            diagnostics: parsed.diagnostics,
        });
        let _ = trees[i].set(tree);
    });
    let trees = trees.into_iter().map(OnceLock::into_inner);
    trees.map(|tree| tree.expect("each was parsed")).collect()
});

/// What there is of a file after it was parsed. A new text makes a new one, so nothing in it can be older than the rest.
#[derive(Debug)]
struct Kept {
    parsed: Arc<Parsed>,
    outline: Outline,
}

impl Kept {
    fn new(parsed: Parsed) -> Arc<Self> {
        Arc::new(Self {
            outline: Outline::of(&parsed.module),
            parsed: Arc::new(parsed),
        })
    }
}

/// The same with tokens and comments, for the files that somebody has asked for them.
static STD_PARSED: LazyLock<Vec<OnceLock<Arc<Parsed>>>> =
    LazyLock::new(|| STD.iter().map(|_| OnceLock::new()).collect());

/// The library alone.
pub(crate) static ONLY_STD: LazyLock<Project> = LazyLock::new(Project::with_std);

/// A package: a folder with modules.
#[derive(Clone, Debug)]
pub(crate) struct Package {
    /// The name in its `mosaic.toml`.
    pub name: String,
    /// The version in its `mosaic.toml`.
    pub version: String,
    /// The folder with its `mosaic.toml`, on this machine.
    pub place: Option<PathBuf>,
    /// Files that aren't modules, for packages without a place.
    pub assets: Vec<String>,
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
    pub path: Arc<str>,
    /// The last part of it, by which it is imported: `track_row`.
    pub name: Symbol,
    /// Made at the first use, and again after a change. One of the library has only the tree, as in [`STD_TREES`].
    kept: OnceLock<Arc<Kept>>,
    /// Taken out again. Ids stay as they are.
    removed: bool,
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
    /// A project with nothing but the standard library.
    pub fn new() -> Self {
        ONLY_STD.clone()
    }

    fn with_std() -> Self {
        let mut project = Self {
            sources: SourceMap::new(),
            packages: IndexVec::new(),
            files: IndexVec::new(),
        };
        project.packages.push(Package {
            name: "std".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            place: None,
            assets: Vec::new(),
            folder: "std/".into(),
            dependencies: Vec::new(),
            language: None,
            languages: Vec::new(),
        });
        for (path, text) in STD {
            project.add(STD_PACKAGE, path, Text::Fixed(text));
        }
        project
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
            assets: Vec::new(),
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
        self.add(package, path, Text::Read(text.into()))
    }

    fn add(&mut self, package: PackageId, path: &str, text: Text) -> FileId {
        let shown = format!("{}{path}", self.packages[package].folder);
        let id = self.sources.add(shown, text);
        let module = without_ending(path).unwrap_or(path);
        let file = File {
            package,
            path: path.into(),
            name: Symbol::new(module.rsplit('/').next().unwrap_or(module)),
            kept: OnceLock::new(),
            removed: false,
        };
        if package == STD_PACKAGE {
            let _ = file.parsed.set(STD_TREES[id.0 as usize].clone());
        }
        let ix = self.files.push(file);
        debug_assert_eq!(ix.0, id.0);
        id
    }

    /// Says in which language the texts of a package are written, by the value in its `mosaic.toml`. Otherwise that is English.
    pub fn set_language(&mut self, package: PackageId, tag: &str, span: Span) {
        self.packages[package].language = Some((tag.into(), span));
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
        let text: Arc<str> = text.into();
        let is_module = !self.translations().any(|other| other == file);
        let entry = &mut self.files[FileIx(file.0)];
        entry.removed &= !is_module;
        if *self.sources.file(file).text != *text {
            entry.kept = OnceLock::new();
            self.sources.update(file, text);
        }
    }

    /// Takes a file out. Its id isn't used again, except by [`Self::set_file`], which puts it back.
    pub fn remove_file(&mut self, file: FileId) {
        self.files[FileIx(file.0)].removed = true;
    }

    /// The texts of all files.
    pub fn sources(&self) -> &SourceMap {
        &self.sources
    }

    /// The file with this path as messages show it.
    pub fn find(&self, path: &str) -> Option<FileId> {
        self.sources.find(path)
    }

    /// The package that is built, if there is one.
    pub fn root(&self) -> Option<PackageId> {
        (self.packages.len() > 1).then_some(PackageId(1))
    }

    /// The paths of all modules of a package, as imports write them.
    pub(crate) fn module_paths(&self, package: PackageId) -> impl Iterator<Item = String> {
        let files = self.files.iter().filter(|file| !file.removed);
        let files = files.filter(move |file| file.package == package);
        files.map(|file| {
            let path = without_ending(&file.path).unwrap_or(&file.path);
            path.replace('/', ".")
        })
    }

    /// The package of a file.
    pub fn package(&self, file: FileId) -> PackageId {
        self.files[FileIx(file.0)].package
    }

    /// The name of a package.
    pub fn package_name(&self, package: PackageId) -> &str {
        &self.packages[package].name
    }

    /// How a file is written in the imports of another one: `cards.track_row`, or `charts.axis` in a package that is found
    /// under the name `charts`. `None` if it can't be imported there, and for what needs no import, as most of the standard library.
    pub fn import_path(&self, file: FileId, from: FileId) -> Option<String> {
        let (to, from) = (&self.files[FileIx(file.0)], &self.files[FileIx(from.0)]);
        let path = without_ending(&to.path).unwrap_or(&to.path);
        let path = path.replace('/', ".");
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

    /// Whether a file belongs to the standard library.
    pub fn is_std(&self, file: FileId) -> bool {
        self.files[FileIx(file.0)].package == STD_PACKAGE
    }

    /// Whether the files of the library are those that this program was built with.
    pub(crate) fn has_usual_library(&self) -> bool {
        let mut files = self.files.iter().zip(STD_TREES.iter());
        files.all(|(file, usual)| {
            !file.removed && file.kept.get().is_some_and(|kept| Arc::ptr_eq(kept, usual))
        })
    }

    /// The syntax tree of a file.
    pub fn tree(&self, file: FileId) -> &Module {
        &self.kept(file).parsed.module
    }

    /// What the parser has said about a file.
    pub fn mistakes(&self, file: FileId) -> &[Diagnostic] {
        &self.kept(file).parsed.diagnostics
    }

    /// Tokens, comments and syntax tree of a file. A file of the library is parsed once more for its tokens and comments, so take
    /// [`Self::tree`] for all files if that is enough.
    pub fn parsed(&self, file: FileId) -> &Arc<Parsed> {
        let parsed = &self.kept(file).parsed;
        // The last token is always the end of the file.
        if !parsed.tokens.is_empty() {
            return parsed;
        }
        let text = &self.sources.file(file).text;
        STD_PARSED[file.0 as usize].get_or_init(|| Arc::new(mosaic_syntax::parse(file, text)))
    }

    pub(crate) fn outline(&self, file: FileId) -> &Outline {
        &self.kept(file).outline
    }

    fn kept(&self, file: FileId) -> &Arc<Kept> {
        let text = &self.sources.file(file).text;
        let kept = &self.files[FileIx(file.0)].kept;
        kept.get_or_init(|| Kept::new(mosaic_syntax::parse(file, text)))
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
        let files = self.files();
        let files = files.filter(|f| self.files[FileIx(f.0)].kept.get().is_none());
        let files: Vec<FileId> = files.collect();
        let sizes = files.iter().map(|f| self.sources.file(*f).text.len());
        on_threads(sizes.collect(), |i| {
            self.kept(files[i]);
        });
    }
}

/// Calls `parse` with the place of each of these sizes, on several threads when that pays off.
fn on_threads(sizes: Vec<usize>, parse: impl Fn(usize) + Sync) {
    let (total, largest) = (sizes.iter().sum::<usize>(), sizes.iter().max());
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let threads = threads.min(sizes.len()).min(total / LEAST_WORK).min(8);
    // With more of them, some would only wait for the largest file. Short code takes longer than its share.
    let threads = threads.min(largest.map_or(0, |largest| 2 * total / largest.max(&1)));
    let mut todo: Vec<usize> = (0..sizes.len()).collect();
    if threads < 2 {
        return todo.into_iter().for_each(parse);
    }
    // Whoever is done takes the largest file that is left.
    todo.sort_by_key(|i| (std::cmp::Reverse(sizes[*i]), *i));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let take = || todo.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            std::thread::Builder::new()
                .stack_size(PARSER_STACK)
                .spawn_scoped(scope, || {
                    while let Some(i) = take() {
                        parse(*i);
                    }
                })
                .expect("starting a thread");
        }
    });
}

/// Bytes of source for which a thread is worth starting.
const LEAST_WORK: usize = 100_000;

/// Room for the deepest nesting that the parser follows.
const PARSER_STACK: usize = 8 << 20;
