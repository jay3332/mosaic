//! Adding, removing and updating the dependencies of a package, and what is different afterwards.
//!
//! `mosaic_package` finds the versions and writes `mosaic.toml` and `mosaic.lock`. Here is which package that happens in, and
//! how it is told: one line for each package that changed, with those that only other packages use.

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, FileId, SourceMap, obj};
use mosaic_check::package::Loader;
use mosaic_package::{
    Change, Changed, Lock, NotChanged, Package, Packages, Place, Resolver, Source, Sources, Store,
    Version, default_list, is_package_name, read_manifest, same_repository,
};

use crate::answer::{Answer, Exit, Failure};
use crate::files::modules_below;
use crate::packages::unreadable;
use crate::report::{Report, View};
use crate::style::{Style, printable};
use crate::workspace::one_path;

/// How many modules of a new package are named.
const MOST_MODULES: usize = 8;

/// The dependencies of a package that can be changed.
#[derive(Clone, Debug)]
pub struct Dependencies {
    /// The folder with its `mosaic.toml`.
    folder: PathBuf,
    resolver: Resolver,
    /// Where packages are found by name: the address of a server or a repository, or a folder.
    pub list: String,
}

/// Files that were read, for messages.
#[derive(Default)]
struct Files(SourceMap);

impl Sources for Files {
    fn add(&mut self, _: &Path, shown: &str, text: &str) -> FileId {
        self.0.add(shown, text)
    }
}

impl Dependencies {
    /// Those of the package that a path belongs to: a folder with a `mosaic.toml`, or something inside of one.
    pub fn of(path: &Path) -> Result<Self, Failure> {
        Self::with(path, Loader::default())
    }

    /// The same with settings for packages from repositories.
    pub fn with(path: &Path, loader: Loader) -> Result<Self, Failure> {
        let place = one_path(path);
        let mut around = place.ancestors();
        let Some(folder) = around.find(|folder| folder.join("mosaic.toml").is_file()) else {
            let message = format!(
                "`{}` has no `mosaic.toml`, so it isn't a package",
                path.display()
            );
            return Err(Failure::usage(message)
                .hint("`--in <folder>` names another package to change.")
                .hint("`mosaic new <folder>` makes one."));
        };
        Ok(Self {
            folder: folder.to_owned(),
            resolver: Resolver {
                store: Store {
                    cache: loader.cache,
                    offline: loader.offline,
                    files: loader.files,
                },
                save_lock: loader.save_lock,
            },
            list: default_list(),
        })
    }

    /// The names that they have now.
    pub fn names(&self) -> Vec<String> {
        let text = fs::read_to_string(self.folder.join("mosaic.toml")).unwrap_or_default();
        let (manifest, _) = read_manifest(FileId(0), &text);
        let names = manifest.dependencies.into_iter();
        names.map(|dependency| dependency.name).collect()
    }

    /// Adds a folder, a repository or a package of the list, or changes the version of one that is there. Without a name, it gets the
    /// one of the package.
    pub fn add(&self, place: &str, name: Option<&str>) -> Result<Changes, Failure> {
        let listed = self.listed(place)?;
        let place = Place::parse(listed.as_deref().unwrap_or(place)).map_err(Failure::usage)?;
        self.change(|sources| self.resolver.add(&self.folder, &place, name, sources))
    }

    /// The address of a package that is named as in the list, `charts` or `charts@2`, with its version. Nothing if it isn't such a name.
    fn listed(&self, place: &str) -> Result<Option<String>, Failure> {
        let (name, version) = match place.split_once('@') {
            Some((name, version)) => (name, Some(version)),
            None => (place, None),
        };
        if !is_package_name(name) || Path::new(place).is_dir() {
            return Ok(None);
        }
        let docs = format!("What comes with Mosaic is always there: `mosaic docs {name}`.");
        let list = self.resolver.store.list(&self.list).map_err(|why| {
            unreadable(&self.list, &why)
                .hint("The address of a repository works without the list: `mosaic add github.com/ana/charts`.")
                .hint(docs.clone())
        })?;
        let Some(package) = list.get(name) else {
            let failure = Failure::usage(format!("there is no package `{name}` in the list"));
            let failure = match list.closest(name) {
                Some(other) => failure.hint(format!("There is `{other}`.")),
                None => failure.hint(format!(
                    "`mosaic search {name}` looks at what packages say about themselves."
                )),
            };
            return Err(failure.hint(docs));
        };
        Ok(Some(match version {
            Some(version) => format!("{}@{version}", package.git),
            None => package.git.clone(),
        }))
    }

    /// Removes some.
    pub fn remove(&self, names: &[&str]) -> Result<Changes, Failure> {
        self.change(|sources| self.resolver.remove(&self.folder, names, sources))
    }

    /// Changes some, or all without names, to the newest version that is compatible, or to the newest of all.
    pub fn update(&self, names: &[&str], newest: bool) -> Result<Changes, Failure> {
        self.change(|sources| self.resolver.update(&self.folder, names, newest, sources))
    }

    fn change(
        &self,
        run: impl FnOnce(&mut Files) -> Result<Changed, NotChanged>,
    ) -> Result<Changes, Failure> {
        let name = self.folder.file_name().unwrap_or_default();
        let mut changes = Changes {
            package: name.to_string_lossy().into_owned(),
            is_done: false,
            changes: Vec::new(),
            others: Vec::new(),
            modules: Vec::new(),
            diagnostics: Vec::new(),
            sources: SourceMap::new(),
        };
        let before = match fs::read_to_string(self.folder.join("mosaic.lock")) {
            Ok(text) => chosen(&Lock::read(FileId(0), &text).0),
            Err(_) => BTreeMap::new(),
        };
        let mut files = Files::default();
        match run(&mut files) {
            Ok(changed) => {
                let after = chosen(&changed.packages.lock);
                changes.others = others(&before, &after, &changed);
                changes.is_done = true;
                changes.changes = changed
                    .changes
                    .into_iter()
                    .map(|c| used(c, &after))
                    .collect();
                changes.modules = modules(&changed.packages, &changes.changes);
                if let Some(package) = changed.packages.list.first() {
                    changes.package.clone_from(&package.manifest.name);
                }
                changes.diagnostics = changed.packages.diagnostics;
            }
            Err(NotChanged::Mistakes(mistakes)) => changes.diagnostics = mistakes,
            Err(NotChanged::Name(message)) => {
                return Err(Failure::usage(message).hint("`--name <name>` gives it one."));
            }
            Err(NotChanged::Asked(message)) => return Err(Failure::usage(message)),
            Err(NotChanged::Because(message)) => return Err(Failure::tool(message)),
        }
        changes.sources = files.0;
        Ok(changes)
    }
}

/// What a command did with the dependencies of a package.
#[derive(Clone, Debug)]
pub struct Changes {
    /// The name of the package.
    pub package: String,
    /// Whether `mosaic.toml` is as it was wanted. If not, nothing was written, and [`Self::diagnostics`] says why.
    pub is_done: bool,
    /// The dependencies that changed, and those that have a newer version which isn't compatible.
    pub changes: Vec<Used>,
    /// Packages that others need and that changed.
    pub others: Vec<Other>,
    /// The modules of a package that was added, as imports name them.
    pub modules: Vec<String>,
    /// What is wrong with the packages.
    pub diagnostics: Vec<Diagnostic>,
    /// The files that they are in.
    pub sources: SourceMap,
}

/// A dependency that changed, and what is really used.
#[derive(Clone, PartialEq, Debug)]
pub struct Used {
    /// What changed in `mosaic.toml`.
    pub change: Change,
    /// The version that is used, if another package asks for a newer one.
    pub instead: Option<Version>,
}

/// A package that isn't in `mosaic.toml` itself.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Other {
    /// Its name, or the end of its address if it isn't there anymore.
    pub name: String,
    /// The address of its repository.
    pub git: String,
    /// The version that was used.
    pub before: Option<Version>,
    /// The version that is used now.
    pub after: Option<Version>,
}

/// The versions that are used, by repository and first number, with the address as it is written.
type Chosen = BTreeMap<(String, u32), (Version, String)>;

/// The lock has every version that somebody asks for. The newest of those that are compatible is used.
fn chosen(lock: &Lock) -> Chosen {
    let mut chosen = Chosen::new();
    for locked in &lock.versions {
        let key = (same_repository(&locked.git), locked.version.major);
        let new = (locked.version, locked.git.clone());
        chosen
            .entry(key)
            .and_modify(|old| {
                if new.0 > old.0 {
                    old.clone_from(&new);
                }
            })
            .or_insert(new);
    }
    chosen
}

fn key(source: Option<&Source>) -> Option<(String, u32)> {
    match source? {
        Source::Git { url, version, .. } => Some((same_repository(url), version.major)),
        Source::Path { .. } => None,
    }
}

fn used(change: Change, after: &Chosen) -> Used {
    let instead = key(change.after.as_ref()).and_then(|key| {
        let used = after.get(&key)?.0;
        let is_other =
            matches!(&change.after, Some(Source::Git { version, .. }) if *version != used);
        is_other.then_some(used)
    });
    Used { change, instead }
}

fn others(before: &Chosen, after: &Chosen, changed: &Changed) -> Vec<Other> {
    // What `mosaic.toml` says is told already.
    let own: Vec<_> = changed
        .changes
        .iter()
        .flat_map(|change| [key(change.before.as_ref()), key(change.after.as_ref())])
        .flatten()
        .collect();
    let keys = before
        .keys()
        .chain(after.keys().filter(|key| !before.contains_key(*key)));
    let mut others = Vec::new();
    for key in keys.filter(|key| !own.contains(key)) {
        let (old, new) = (before.get(key), after.get(key));
        let versions = (old.map(|old| old.0), new.map(|new| new.0));
        if versions.0 == versions.1 {
            continue;
        }
        let git = &new.or(old).expect("the key is from one of them").1;
        let package = package_at(&changed.packages, key);
        // The lock can have a version for a package that isn't used in the end.
        if package.is_none() && new.is_some() {
            continue;
        }
        let name = package.map_or_else(|| last_part(git), |package| package.manifest.name.clone());
        others.push(Other {
            name,
            git: git.clone(),
            before: versions.0,
            after: versions.1,
        });
    }
    others.sort_by(|a, b| (&a.name, &a.git).cmp(&(&b.name, &b.git)));
    others
}

/// The package at the root of a repository.
fn package_at<'a>(packages: &'a Packages, key: &(String, u32)) -> Option<&'a Package> {
    packages.list.iter().find(|package| {
        package.origin.as_ref().is_some_and(|origin| {
            origin.checkout == package.folder
                && same_repository(&origin.url) == key.0
                && origin.version.major == key.1
        })
    })
}

fn last_part(url: &str) -> String {
    let url = url.trim_end_matches('/');
    let url = url.strip_suffix(".git").unwrap_or(url);
    url.rsplit(['/', ':']).next().unwrap_or(url).to_owned()
}

/// The modules of new packages that have something for others.
fn modules(packages: &Packages, changes: &[Used]) -> Vec<String> {
    let Some(root) = packages.list.first() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for Used { change, .. } in changes.iter().filter(|used| used.change.before.is_none()) {
        let mut dependencies = root.dependencies.iter();
        let Some((name, at)) = dependencies.find(|(name, _)| *name == change.name) else {
            continue;
        };
        let source = &packages.list[*at].source;
        for file in modules_below(source).0 {
            let has_exports = fs::read_to_string(&file).is_ok_and(|text| text.contains("export"));
            let path = file
                .strip_prefix(source)
                .ok()
                .map(|path| path.with_extension(""));
            let (true, Some(path)) = (has_exports, path) else {
                continue;
            };
            let parts = path.iter().map(|part| part.to_string_lossy());
            let path = parts.collect::<Vec<_>>().join(".");
            found.push(if path == *name {
                path
            } else {
                format!("{name}.{path}")
            });
        }
    }
    found.sort_by_key(|path| (path.matches('.').count(), path.clone()));
    found
}

impl Changes {
    fn report(&self) -> Report<'_> {
        // Only packages of the user are among the sources.
        let can_edit = |_| true;
        let view = View::default();
        Report::new(
            &self.sources,
            &*self.package,
            &self.diagnostics,
            &can_edit,
            view,
        )
    }
}

impl Used {
    /// What happened, as one word.
    pub fn kind(&self) -> &'static str {
        match (&self.change.before, &self.change.after) {
            (None, _) => "added",
            (_, None) => "removed",
            (Some(before), Some(after)) => match (before, after) {
                (
                    Source::Git {
                        url: a, version: v, ..
                    },
                    Source::Git {
                        url: b, version: w, ..
                    },
                ) if a == b && v <= w => {
                    if v == w {
                        "kept"
                    } else {
                        "updated"
                    }
                }
                _ => "changed",
            },
        }
    }

    fn text(&self, style: Style) -> String {
        let Change {
            name,
            before,
            after,
            newer,
        } = &self.change;
        let kind = self.kind();
        let mut out = format!("{} {}", style.good(kind), style.bold(name));
        out += &match (before, after) {
            (None, Some(Source::Git { url, version, .. })) => {
                format!(" {version} from {}", printable(url))
            }
            (None, Some(Source::Path { path, .. })) => format!(" from {}", printable(path)),
            (Some(Source::Git { version, .. }), None) => format!(" {version}"),
            (
                Some(Source::Git {
                    url: a,
                    version: before,
                    ..
                }),
                Some(Source::Git {
                    url: b,
                    version: after,
                    ..
                }),
            ) if a == b => match kind {
                "kept" => format!(" {after}"),
                "updated" => format!(" {before} to {after}"),
                _ => format!(" from {before} to {after}"),
            },
            (Some(before), Some(after)) => format!(" from {} to {}", place(before), place(after)),
            _ => String::new(),
        };
        if let Some(used) = self.instead {
            out += &format!(". {used} is used, because another package asks for it");
        }
        if let Some(newer) = newer {
            let command = style.name(&format!("mosaic update {name} --newest"));
            out += &format!(". There is {newer}, which isn't compatible: {command}");
        }
        out + "\n"
    }

    fn json(&self) -> Json {
        let change = &self.change;
        let mut fields = vec![
            ("name".to_owned(), change.name.as_str().into()),
            ("change".to_owned(), self.kind().into()),
        ];
        fields.extend(change.after.iter().flat_map(source_fields));
        if let Some(before) = &change.before {
            fields.push(("before".into(), Json::Obj(source_fields(before))));
        }
        let others = [("used", self.instead), ("newer", change.newer)];
        for (name, version) in others {
            if let Some(version) = version {
                fields.push((name.into(), version.to_string().into()));
            }
        }
        Json::Obj(fields)
    }
}

/// Where a dependency comes from.
fn place(source: &Source) -> String {
    match source {
        Source::Git { url, version, .. } => format!("{} {version}", printable(url)),
        Source::Path { path, .. } => printable(path).into_owned(),
    }
}

fn source_fields(source: &Source) -> Vec<(String, Json)> {
    match source {
        Source::Git { url, version, .. } => vec![
            ("git".into(), url.as_str().into()),
            ("version".into(), version.to_string().into()),
        ],
        Source::Path { path, .. } => vec![("path".into(), path.as_str().into())],
    }
}

impl Other {
    /// What happened, as one word.
    pub fn kind(&self) -> &'static str {
        match (self.before, self.after) {
            (None, _) => "added",
            (_, None) => "removed",
            (Some(before), Some(after)) if before < after => "updated",
            _ => "changed",
        }
    }

    fn text(&self, style: Style) -> String {
        let versions = match (self.before, self.after) {
            (Some(before), Some(after)) => format!("{before} to {after}"),
            (version, None) | (None, version) => {
                version.map_or(String::new(), |version| version.to_string())
            }
        };
        let (name, git) = (printable(&self.name), printable(&self.git));
        let kind = style.good(&format!("also {}", self.kind()));
        format!("{kind} {} {versions} from {git}\n", style.bold(&name))
    }

    fn json(&self) -> Json {
        let mut answer = obj! {
            "name" => self.name.as_str(), "change" => self.kind(), "git" => self.git.as_str(),
        };
        if let Json::Obj(fields) = &mut answer {
            if let Some(version) = self.after {
                fields.push(("version".into(), version.to_string().into()));
            }
            if let Some(version) = self.before {
                fields.push(("before".into(), obj! { "version" => version.to_string() }));
            }
        }
        answer
    }
}

impl Answer for Changes {
    fn text(&self, style: Style) -> String {
        let mut out = String::new();
        for change in &self.changes {
            out += &change.text(style);
        }
        for other in &self.others {
            out += &other.text(style);
        }
        if out.is_empty() {
            out += if self.is_done {
                format!("nothing to change in {}\n", self.package)
            } else {
                "nothing changed, because of this:\n".to_owned()
            }
            .as_str();
        }
        if !self.modules.is_empty() {
            let mut names: Vec<_> = self.modules.iter().map(|name| style.name(name)).collect();
            let rest = names.len().saturating_sub(MOST_MODULES);
            names.truncate(MOST_MODULES);
            let rest = match rest {
                0 => String::new(),
                rest => format!(" and {rest} more"),
            };
            out += &format!("\nModules to import: {}{rest}\n", names.join(", "));
        }
        if !self.diagnostics.is_empty() {
            out += &format!("\n{}", self.report().text(style));
        }
        out
    }

    fn json(&self) -> Json {
        let mut answer = obj! {
            "ok" => self.exit() == Exit::Fine,
            "changes" => Json::Arr(self.changes.iter().map(Used::json).collect()),
            "others" => Json::Arr(self.others.iter().map(Other::json).collect()),
        };
        if let (Json::Obj(fields), Json::Obj(report)) = (&mut answer, self.report().json()) {
            if !self.modules.is_empty() {
                let modules = self.modules.iter().map(String::as_str).collect::<Vec<_>>();
                fields.push(("modules".into(), modules.into()));
            }
            fields.extend(report.into_iter().filter(|(key, _)| key != "ok"));
        }
        answer
    }

    fn exit(&self) -> Exit {
        self.report().exit()
    }
}
