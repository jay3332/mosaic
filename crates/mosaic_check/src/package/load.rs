//! From a path to a [`Project`] with every file of the program.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

use mosaic_base::source::{is_code, is_code_at, without_ending};
use mosaic_base::{Diagnostic, FileId, FixStatus, Span};
use mosaic_package::toml::CODE;
use mosaic_package::{
    AssetFolder, Here, Link, Lock, Package, Publish, Resolver, Sources, Store, Version,
    allow_foreign, canonical, default_cache, default_files, read_manifest,
};
use mosaic_syntax::ast::ItemKind;

use super::files;
use crate::project::{PackageId, Project};

/// The folder with translations, next to `mosaic.toml`.
pub const LANGUAGES: &str = "languages";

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
    /// A list with the files of versions, which is asked before their repositories. See [`mosaic_package::Store::files`].
    pub files: Option<String>,
}

impl Default for Loader {
    /// With the cache in `$MOSAIC_CACHE` or the folder for caches of the user, the list in `$MOSAIC_PACKAGES`, using the network and writing
    /// the lock.
    fn default() -> Self {
        Self {
            cache: default_cache(),
            offline: false,
            save_lock: true,
            files: default_files(),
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
        let found = || self.project.sources().place_of_found(file);
        self.places.get(&file).map(PathBuf::as_path).or_else(found)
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
    /// What packages for systems say about it.
    pub publish: Publish,
    /// `renderer` in its manifest: one of [`mosaic_package::RENDERERS`].
    pub renderer: Option<String>,
    /// `max_script` in its manifest: how many bytes the script of a page may have at most.
    pub max_script: Option<u64>,
}

impl Loader {
    /// Loads the package that a path belongs to: a folder with a `mosaic.toml`, or anything inside of its source root.
    /// A `.mos` file that isn't in a package is one by itself.
    pub fn load(&self, path: &Path) -> Loaded {
        let mut loading = Loading {
            out: Loaded {
                project: Project::new(),
                packages: Vec::new(),
                diagnostics: Vec::new(),
                lock: Lock::default(),
                places: HashMap::new(),
            },
            here: Here::now(),
        };
        match locate(path) {
            Ok(Place::File(file)) => loading.single(&file),
            Ok(Place::Package(folder)) => loading.package(&folder, self),
            Err((message, note)) => {
                let shown = path.to_string_lossy().into_owned();
                let start = Span::new(loading.other_file(&shown, ""), 0, 0);
                let mut error = Diagnostic::error(CODE, start, message);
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
        if !is_code_at(&place) {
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
        .filter(|name| is_code(name))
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

/// The text of a file, and what is wrong with it if it isn't text or can't be read.
fn read(place: &Path) -> (String, Option<Diagnostic>) {
    match fs::read(place) {
        Ok(bytes) => match mosaic_syntax::decode(FileId(0), &bytes) {
            Ok(text) => (text.to_owned(), None),
            Err(error) => (String::from_utf8_lossy(&bytes).into_owned(), Some(*error)),
        },
        Err(error) => {
            let start = Span::new(FileId(0), 0, 0);
            let message = format!("this file can't be read: {error}");
            (String::new(), Some(Diagnostic::error(CODE, start, message)))
        }
    }
}

struct Loading {
    out: Loaded,
    here: Here,
}

/// Files that messages point into and that aren't modules.
impl Sources for Loading {
    fn add(&mut self, place: &Path, shown: &str, text: &str) -> FileId {
        let file = self.other_file(shown, text);
        self.out.places.insert(file, place.to_owned());
        file
    }
}

impl Loading {
    fn single(&mut self, file: &Path) {
        let folder = file.parent().unwrap_or(file).to_owned();
        let path = file
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let name = without_ending(&path).unwrap_or(&path).to_owned();
        let id = self
            .out
            .project
            .add_package(&name, self.here.show_folder(&folder));
        let shown = self.here.show_folder(&folder);
        self.out.project.set_place(id, &folder, shown);
        self.out.packages.push(LoadedPackage {
            id,
            name,
            version: None,
            folder: folder.clone(),
            source: folder,
            manifest: None,
            git: None,
            links: Vec::new(),
            publish: Publish::default(),
            renderer: None,
            max_script: None,
        });
        self.module(id, &path, file);
    }

    fn package(&mut self, folder: &Path, loader: &Loader) {
        let resolver = Resolver {
            store: Store {
                cache: loader.cache.clone(),
                offline: loader.offline,
                files: loader.files.clone(),
            },
            save_lock: loader.save_lock,
        };
        // The first package is the one that is built, and has the files that aren't modules.
        self.root();
        let found = resolver.packages(folder, self);
        self.out.lock = found.lock;
        self.out.diagnostics.extend(found.diagnostics);
        for (at, package) in found.list.iter().enumerate() {
            let shown = self.here.show_folder(&package.source);
            let name = &package.manifest.name;
            let id = if at == 0 {
                let root = self.root();
                let first = &mut self.out.project.packages[root];
                first.name.clone_from(name);
                first.folder = shown;
                root
            } else {
                self.out.project.add_package(name, shown)
            };
            let project = &mut self.out.project;
            if at == 0 {
                project.set_standards(package.manifest.standards);
            }
            project.set_version(id, &package.manifest.version.to_string());
            project.set_place(id, &package.folder, self.here.show_folder(&package.folder));
            self.out.packages.push(LoadedPackage {
                id,
                name: name.clone(),
                version: Some(package.manifest.version),
                folder: package.folder.clone(),
                source: package.source.clone(),
                manifest: package.file,
                git: package.origin.as_ref().map(|origin| origin.url.clone()),
                links: package.manifest.links.clone(),
                publish: package.manifest.publish.clone(),
                renderer: package.manifest.renderer.clone(),
                max_script: package.manifest.max_script,
            });
        }
        for (at, package) in found.list.iter().enumerate() {
            let id = self.out.packages[at].id;
            for (name, on) in &package.dependencies {
                let on = self.out.packages[*on].id;
                self.out.project.add_dependency(id, name, on);
            }
            self.asset_folders(id, package, at == 0);
            self.modules(id, package);
            if let Some((tag, span)) = &package.manifest.language {
                self.out.project.set_language(id, tag, *span);
            }
            self.translations(id, &package.folder);
        }
        self.foreign(&found.list);
    }

    /// Warns about each dependency of the program that brings foreign code, itself or through others, and isn't allowed to.
    fn foreign(&mut self, packages: &[Package]) {
        let Some(root) = packages.first() else {
            return;
        };
        let Some(manifest) = root.file else {
            return;
        };
        // The first one of each package.
        let mut blocks: Vec<Option<String>> = vec![None; packages.len()];
        for file in self.out.project.files() {
            let id = self.out.project.package_of(file);
            let Some(at) = self.out.packages.iter().position(|one| one.id == id) else {
                continue;
            };
            let text = &self.out.project.sources().file(file).text;
            // Reading takes time, and nearly no module has any.
            if at == 0
                || blocks[at].is_some()
                || !(text.contains("extern") || text.contains("platform"))
            {
                continue;
            }
            let items = &self.out.project.parsed(file).module.items;
            blocks[at] = items.iter().find_map(|item| match &item.kind {
                ItemKind::Extern(block) => Some(format!(
                    "extern {} \"{}\"",
                    block.lang.name, block.source.value
                )),
                ItemKind::Platform(view) => Some(format!("platform {}", view.name.name)),
                _ => None,
            });
        }
        for (name, first) in &root.dependencies {
            let mut dependencies = root.manifest.dependencies.iter();
            let Some(written) = dependencies.find(|one| one.name == *name && !one.foreign) else {
                continue;
            };
            let mut reached = vec![*first];
            let mut next = 0;
            while let Some(&at) = reached.get(next) {
                next += 1;
                for (_, on) in &packages[at].dependencies {
                    if !reached.contains(on) {
                        reached.push(*on);
                    }
                }
            }
            let mut found = reached.into_iter();
            let Some((at, block)) = found.find_map(|at| Some((at, blocks[at].as_ref()?))) else {
                continue;
            };
            let who = if at == *first {
                "It".to_owned()
            } else {
                format!("It needs `{}`, which", packages[at].manifest.name)
            };
            let message =
                format!("`{name}` brings foreign code, and `mosaic.toml` doesn't allow it");
            let mut warning = Diagnostic::warning("package.foreign", written.span, message)
                .note(format!("{who} has `{block}`."))
                .note("Mosaic can't check such code. It can do more than `needs` says, and break the program without a message.")
                .note("If you trust it, write `foreign = true` here. A later version will need that.");
            let text = &self.out.project.sources().file(manifest).text;
            if let Some((place, text)) = allow_foreign(manifest, text, name) {
                // Whom to trust is for a person to say.
                warning = warning.fix(FixStatus::Likely, "allow it", place, text);
            }
            self.out.diagnostics.push(warning);
        }
    }

    /// The package that is built.
    fn root(&mut self) -> PackageId {
        let project = &mut self.out.project;
        let known = project.root();
        known.unwrap_or_else(|| project.add_package("", ""))
    }

    fn modules(&mut self, id: PackageId, package: &Package) {
        let (written, span) = (&package.manifest.source, package.manifest.source_span);
        let remote = package.origin.as_ref().map(|origin| origin.span);
        let found = match files::find(&package.source) {
            Ok(found) => found,
            Err(error) => {
                let message = if error.kind() == io::ErrorKind::NotFound {
                    format!("there is no folder `{written}` with the modules of the package")
                } else {
                    format!("the folder `{written}` can't be read: {error}")
                };
                let mut error = Diagnostic::error(CODE, remote.unwrap_or(span), message);
                // They are next to `mosaic.toml`.
                if remote.is_none()
                    && files::find(&package.folder).is_ok_and(|files| !files.is_empty())
                {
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

    /// Adds the folders of `[assets]`, which only the package that is built can have.
    fn asset_folders(&mut self, id: PackageId, package: &Package, is_built: bool) {
        let folders = &package.manifest.assets;
        if !is_built {
            if let Some(first) = folders.first() {
                let remote = package.origin.as_ref().map(|origin| origin.span);
                let message = "a package that others use can't read files outside of its folder";
                let error =
                    Diagnostic::error("asset.outside", remote.unwrap_or(first.span), message).note(
                        "only the package that is built can have `[assets]`; it can read the files, and hand them to this one",
                    );
                self.out.diagnostics.push(error);
            }
            return;
        }
        // Some systems don't tell upper from lower case.
        let own = fs::read_dir(&package.folder).into_iter().flatten();
        let own = own.filter_map(|entry| Some(entry.ok()?.file_name().to_str()?.to_lowercase()));
        let own: Vec<String> = own.collect();
        for AssetFolder {
            name,
            span,
            path,
            path_span,
        } in folders
        {
            if own.contains(&name.to_lowercase()) {
                let message = format!(
                    "the package has a `{name}` itself, so nobody could say which of the two is meant"
                );
                let error = Diagnostic::error(CODE, *span, message)
                    .note("Give the folder outside of the package another name.");
                self.out.diagnostics.push(error);
                continue;
            }
            match canonical(&package.folder.join(path)) {
                Ok(place) if place.is_dir() => {
                    let shown = self.here.show_folder(&place);
                    let project = &mut self.out.project;
                    project.add_asset_folder(id, name, place, shown);
                }
                found => {
                    let message = match found {
                        Ok(_) => format!("`{path}` is a file, and not a folder"),
                        Err(_) => format!("there is no folder `{path}`"),
                    };
                    self.out
                        .diagnostics
                        .push(Diagnostic::error(CODE, *path_span, message));
                }
            }
        }
    }

    /// Adds the files in `languages`, next to `mosaic.toml`.
    fn translations(&mut self, id: PackageId, folder: &Path) {
        let folder = folder.join(LANGUAGES);
        let shown = self.here.show_folder(&folder);
        for (tag, place) in files::translations(&folder) {
            let (text, problem) = read(&place);
            let path = format!("{shown}{tag}.toml");
            let file = self.out.project.add_translations(id, &tag, &path, text);
            let place = canonical(&place).unwrap_or(place);
            self.out.places.insert(file, place);
            if let Some(mut problem) = problem {
                problem.span.file = file;
                self.out.diagnostics.push(problem);
            }
        }
    }

    /// Adds a module, unless it isn't text.
    fn module(&mut self, package: PackageId, path: &str, place: &Path) -> Option<FileId> {
        let (text, problem) = read(place);
        let file = self.out.project.add_file(package, path, text);
        let place = canonical(place).unwrap_or_else(|_| place.to_owned());
        self.out.places.insert(file, place);
        let Some(mut problem) = problem else {
            return Some(file);
        };
        problem.span.file = file;
        self.out.diagnostics.push(problem);
        self.out.project.remove_unreadable(file);
        None
    }

    /// Adds a file that isn't a module, for messages.
    fn other_file(&mut self, shown: &str, text: &str) -> FileId {
        let root = self.root();
        self.out.project.add_other_file(root, shown, text)
    }
}
