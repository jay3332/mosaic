//! Files of a package outside of its modules: pictures as in `asset("logo.png")`, the `icon` of an app, and texts and folders that are read
//! while compiling.

pub(crate) mod data;
pub(crate) mod head;
pub(crate) mod markdown;
mod media;
mod models;
mod reading;
#[cfg(test)]
mod tests;

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};

pub use self::reading::Seen;
use crate::hash::{Map, Set};
use crate::project::{PackageId, Project};

/// A file that comes with the program.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Asset {
    /// How the program calls it: the path in the package that is built, and for other packages something with their name
    /// before it.
    pub name: String,
    /// The package that it belongs to.
    pub package: PackageId,
    /// Relative to the folder of the package, with `/`.
    pub path: String,
}

/// Endings of fonts. The last one is only for pages.
const FONTS: [&str; 4] = ["ttf", "otf", "ttc", "woff2"];

impl Asset {
    /// Whether it is one of the fonts in the folder `fonts` of a package. They come with a program without being named.
    pub fn is_font(&self) -> bool {
        self.path.starts_with("fonts/")
            && ending(&self.path).is_some_and(|e| FONTS.contains(&e.as_str()))
    }
}

/// What a file is, by its ending. Capital letters don't matter.
const KINDS: [(&str, &[&str]); 3] = [
    ("image", &["png", "jpg", "jpeg", "webp", "gif", "svg"]),
    ("ModelData", &["glb"]),
    (
        "Media",
        &["mp3", "wav", "flac", "m4a", "ogg", "opus", "mp4", "webm"],
    ),
];

/// Endings of recordings that have to be saved in another way.
const OTHER_MEDIA: [&str; 9] = [
    "aac", "aif", "aiff", "wma", "mid", "midi", "mov", "avi", "mkv",
];

/// Endings of models that have to be exported in another way.
const OTHER_MODELS: [&str; 8] = ["gltf", "obj", "fbx", "usdz", "stl", "blend", "dae", "3ds"];

/// Endings of pictures that an icon can be made from.
const ICONS: [&str; 2] = ["png", "svg"];

/// Folders that aren't searched for a file of the same name.
const SKIPPED: [&str; 4] = ["target", "node_modules", "dist", "build"];

/// How deep and how far a missing file is looked for.
const DEEPEST: usize = 6;
const MOST_FILES: usize = 5_000;

/// What a path in the code is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Wanted {
    /// `asset("logo.png")`
    Picture,
    /// `asset("chair.glb")`
    Model,
    /// `asset("song.mp3")`
    Media,
    /// `icon = "logo.png"` of an app.
    Icon,
    /// `asset.text("notes.md")`
    Text,
    /// `asset.bytes("form.pdf")`
    Bytes,
    /// `asset.names("chapters")`
    Names,
    /// `asset.value<Menu>("menu.toml")`
    Value,
    /// `markdown.files<Post>("posts")`
    Texts,
}

impl Wanted {
    /// What the path leads to.
    fn what(self) -> &'static str {
        if self.is_folder() { "folder" } else { "file" }
    }

    /// Whether the path leads to a folder.
    pub fn is_folder(self) -> bool {
        matches!(self, Self::Names | Self::Texts)
    }

    /// Whether the type that is wanted says how it is read.
    pub fn has_type(self) -> bool {
        matches!(self, Self::Model | Self::Media | Self::Value | Self::Texts)
    }

    /// Whether something else at this path could be meant.
    fn accepts(self, path: &str, is_folder: bool) -> bool {
        match self {
            Self::Picture | Self::Icon => !is_folder && is_picture(path),
            Self::Model => !is_folder && is_model(path),
            Self::Media => !is_folder && is_media(path),
            Self::Text | Self::Bytes => !is_folder,
            Self::Names | Self::Texts => is_folder,
            Self::Value => !is_folder && data::Format::of(path).is_some(),
        }
    }
}

/// How deep the folders in `fonts` are looked into.
const FONTS_DEEPEST: usize = 4;

/// The files in a folder and in those in it, because fonts from the web come like that. `mosaic_font::files` goes as deep.
fn files_in(folder: &Path, name: &str, depth: usize, paths: &mut Vec<String>) {
    let entries = std::fs::read_dir(folder);
    for entry in entries.into_iter().flatten().filter_map(Result::ok) {
        let of_file = entry.file_name();
        let Some(own) = of_file.to_str().filter(|own| !own.starts_with('.')) else {
            continue;
        };
        if paths.len() >= MOST_FILES {
            return;
        }
        let path = format!("{name}/{own}");
        if depth < FONTS_DEEPEST && entry.path().is_dir() {
            files_in(&entry.path(), &path, depth + 1, paths);
        } else {
            paths.push(path);
        }
    }
}

/// What is at a path in a package.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum There {
    Nothing,
    File,
    Folder,
    /// A link leads to something that isn't in the package.
    Outside,
}

/// A folder outside of a package that its paths find under a name: `guide = "../docs/guide"` in `[assets]` of `mosaic.toml`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Elsewhere {
    name: String,
    place: PathBuf,
    /// How messages show it, with a `/` at the end.
    shown: String,
}

/// The folder in which a path leads to something, and that it can't lead out of.
struct Around<'a> {
    folder: &'a Path,
    /// How messages show it, with a `/` at the end or empty.
    shown: &'a str,
    /// The rest of the path. Nothing for the folder itself.
    path: &'a str,
}

impl Around<'_> {
    /// Where the path leads to.
    fn place(&self) -> PathBuf {
        match self.path {
            // Otherwise there would be a `/` at the end.
            "" => self.folder.to_owned(),
            path => self.folder.join(path),
        }
    }
}

/// What is in the folders that were looked into since the program is checked. Many files can be in one folder.
#[derive(Default, Debug)]
pub(crate) struct Listed(Mutex<Map<PathBuf, Set<OsString>>>);

/// It is about one check.
impl Clone for Listed {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl Listed {
    fn all(&self) -> MutexGuard<'_, Map<PathBuf, Set<OsString>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Forgets everything, since files can have changed.
    pub fn clear(&self) {
        self.all().clear();
    }

    fn has(&self, folder: &Path, name: &str) -> bool {
        let mut all = self.all();
        if let Some(names) = all.get(folder) {
            return names.contains(OsStr::new(name));
        }
        let entries = fs::read_dir(folder).into_iter().flatten();
        let names = entries
            .filter_map(Result::ok)
            .map(|entry| entry.file_name());
        let names: Set<OsString> = names.collect();
        let has = names.contains(OsStr::new(name));
        all.insert(folder.to_owned(), names);
        has
    }
}

impl Project {
    /// Lets the paths of a package that begin with `name` find the files of another folder.
    pub fn add_asset_folder(
        &mut self,
        package: PackageId,
        name: &str,
        folder: impl Into<PathBuf>,
        shown: impl Into<String>,
    ) {
        self.packages[package].elsewhere.push(Elsewhere {
            name: name.to_owned(),
            place: folder.into(),
            shown: shown.into(),
        });
    }

    /// The name of the folder outside of a package in which a path begins.
    pub(crate) fn elsewhere(&self, package: PackageId, path: &str) -> Option<&str> {
        self.elsewhere_of(package, path).map(|of| of.name.as_str())
    }

    fn elsewhere_of(&self, package: PackageId, path: &str) -> Option<&Elsewhere> {
        let first = path.split('/').next()?;
        let mut all = self.packages[package].elsewhere.iter();
        all.find(|elsewhere| elsewhere.name == first)
    }

    /// Where a path of a package leads. Nothing for a package that is in no folder.
    fn around<'a>(&'a self, package: PackageId, path: &'a str) -> Option<Around<'a>> {
        let of = &self.packages[package];
        let folder = of.place.as_ref()?;
        Some(match self.elsewhere_of(package, path) {
            Some(elsewhere) => Around {
                folder: &elsewhere.place,
                shown: &elsewhere.shown,
                path: path.split_once('/').map_or("", |(_, rest)| rest),
            },
            None => Around {
                folder,
                shown: &of.shown,
                path,
            },
        })
    }

    /// Says which folder a package is in, the one with its `mosaic.toml`. Its assets are found there.
    ///
    /// `shown` is how messages show it, with a `/` at the end or empty.
    pub fn set_place(
        &mut self,
        package: PackageId,
        folder: impl Into<PathBuf>,
        shown: impl Into<String>,
    ) {
        let package = &mut self.packages[package];
        (package.place, package.shown) = (Some(folder.into()), shown.into());
    }

    /// Adds a file that isn't a module to a package that is in no folder. The path has `/` between its parts.
    pub fn add_asset(&mut self, package: PackageId, path: &str, content: impl Into<Vec<u8>>) {
        let content = content.into().into();
        self.packages[package]
            .assets
            .push((path.to_owned(), content));
    }

    /// Where an asset is on this machine. `None` for one of [`Self::add_asset`].
    pub fn place_of_asset(&self, asset: &Asset) -> Option<PathBuf> {
        Some(self.around(asset.package, &asset.path)?.place())
    }

    /// The fonts in the folders `fonts` of all packages.
    pub fn fonts(&self) -> Vec<Asset> {
        let mut all = Vec::new();
        for (id, package) in self.packages.iter_enumerated() {
            let given = package.assets.iter().map(|(path, _)| path.clone());
            let mut paths: Vec<String> = given.collect();
            if let Some(place) = &package.place {
                files_in(&place.join("fonts"), "fonts", 0, &mut paths);
            }
            paths.sort_unstable();
            paths.dedup();
            let fonts = paths.into_iter().map(|path| Asset {
                name: self.asset_name(id, &path),
                package: id,
                path,
            });
            all.extend(fonts.filter(Asset::is_font));
        }
        all
    }

    /// The name that a file of a package has in the program.
    pub(crate) fn asset_name(&self, package: PackageId, path: &str) -> String {
        let Some(root) = self.root().filter(|root| *root != package) else {
            return path.to_owned();
        };
        // The package that is built can have a folder with the name of one that it uses.
        let mut folder = self.packages[package].name.to_string();
        while self.what_is_at(root, &folder) != There::Nothing {
            folder.insert_str(0, "packages/");
        }
        format!("{folder}/{path}")
    }

    /// Whether a package has a file, and not a folder, at a path.
    pub(crate) fn has_file(&self, package: PackageId, path: &str) -> bool {
        self.what_is_at(package, path) == There::File
    }

    fn what_is_at(&self, package: PackageId, path: &str) -> There {
        let Some(around) = self.around(package, path) else {
            let package = &self.packages[package];
            let mut known = package.assets.iter().map(|(known, _)| known.as_str());
            return match () {
                () if known.clone().any(|known| known == path) => There::File,
                () if known.any(|known| is_below(known, path)) => There::Folder,
                () => There::Nothing,
            };
        };
        // Some systems don't tell upper from lower case, and others do. It must be right for all.
        let mut at = around.folder.to_owned();
        for part in around.path.split('/').filter(|part| !part.is_empty()) {
            if !self.listed.has(&at, part) {
                return There::Nothing;
            }
            at.push(part);
        }
        let inside = |(folder, at): (PathBuf, PathBuf)| at.starts_with(folder);
        let real = fs::canonicalize(around.folder).and_then(|f| Ok((f, fs::canonicalize(&at)?)));
        match real.map(inside) {
            Err(_) => There::Nothing,
            Ok(false) => There::Outside,
            Ok(true) if at.is_file() => There::File,
            Ok(true) if at.is_dir() => There::Folder,
            Ok(true) => There::Nothing,
        }
    }

    /// Everything in a package that could be meant instead of something that is missing.
    fn paths_like(&self, package: PackageId, wanted: Wanted) -> Vec<String> {
        let package = &self.packages[package];
        let mut found = Vec::new();
        for (path, _) in &package.assets {
            let folders = path.match_indices('/').map(|(at, _)| (&path[..at], true));
            let all = folders.chain([(path.as_str(), false)]);
            let fitting = all.filter(|(path, is_folder)| wanted.accepts(path, *is_folder));
            found.extend(fitting.map(|(path, _)| path.to_owned()));
        }
        if let Some(folder) = &package.place {
            let mut seen = 0;
            collect(folder, "", 0, wanted, &mut seen, &mut found);
        }
        for Elsewhere { name, place, .. } in &package.elsewhere {
            if wanted.accepts(name, true) {
                found.push(name.clone());
            }
            let mut seen = 0;
            collect(place, &format!("{name}/"), 0, wanted, &mut seen, &mut found);
        }
        found.sort_unstable();
        found.dedup();
        found
    }
}

/// Lets a file come with the program, and gives its name there.
pub(crate) fn shipped(
    project: &Project,
    package: PackageId,
    path: &str,
    assets: &mut Vec<Asset>,
) -> Symbol {
    let name = project.asset_name(package, path);
    let shown = Symbol::new(&name);
    let asset = Asset {
        name,
        package,
        path: path.to_owned(),
    };
    if !assets.contains(&asset) {
        assets.push(asset);
    }
    shown
}

/// The path in a package of what a file in one of its folders calls `path`. The first `least` of these folders can't be left: there, `..` stays.
pub(crate) fn path_in(folder: &str, least: usize, path: &str) -> String {
    let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "." => {}
            ".." if parts.len() > least && parts.last() != Some(&"..") => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

/// The other way round: how a file in a folder of a package calls something at `path` there.
fn path_from(folder: &str, path: &str) -> String {
    let around: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    let parts: Vec<&str> = path.split('/').collect();
    let same = around
        .iter()
        .zip(&parts)
        .take_while(|(a, b)| a == b)
        .count();
    let up = around[same..].iter().map(|_| "..");
    up.chain(parts[same..].iter().copied())
        .collect::<Vec<_>>()
        .join("/")
}

/// Whether a path leads to something in a folder, or in one of the folders there.
fn is_below(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.starts_with('/'))
}

fn collect(
    folder: &Path,
    before: &str,
    depth: usize,
    wanted: Wanted,
    seen: &mut usize,
    found: &mut Vec<String>,
) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        *seen += 1;
        if *seen > MOST_FILES {
            return;
        }
        let name = entry.file_name();
        let Some(name) = name.to_str().filter(|name| !name.starts_with('.')) else {
            continue;
        };
        let path = format!("{before}{name}");
        let is_folder = entry.path().is_dir();
        if is_folder && SKIPPED.contains(&name) {
            continue;
        }
        if is_folder && depth < DEEPEST {
            let before = format!("{path}/");
            collect(&entry.path(), &before, depth + 1, wanted, seen, found);
        }
        if wanted.accepts(&path, is_folder) {
            found.push(path);
        }
    }
}

fn ending(path: &str) -> Option<String> {
    let name = path.rsplit('/').next()?;
    let (before, ending) = name.rsplit_once('.')?;
    (!before.is_empty()).then(|| ending.to_ascii_lowercase())
}

/// Whether a file is a picture that `asset` takes, by the ending of its path.
pub fn is_picture(path: &str) -> bool {
    kind(path) == Some("image")
}

/// Whether a file is a model that `asset` takes, by the ending of its path.
pub fn is_model(path: &str) -> bool {
    kind(path) == Some("ModelData")
}

/// Whether a file is a sound or a video that `asset` takes, by the ending of its path.
pub fn is_media(path: &str) -> bool {
    kind(path) == Some("Media")
}

/// The type of an asset.
fn kind(path: &str) -> Option<&'static str> {
    let ending = ending(path)?;
    let mut kinds = KINDS.iter();
    let found = kinds.find(|(_, endings)| endings.contains(&ending.as_str()));
    found.map(|(kind, _)| *kind)
}

/// A path in a package, and where it is written, in quotes.
#[derive(Clone, Copy)]
pub(crate) struct Written<'a> {
    pub project: &'a Project,
    pub package: PackageId,
    pub path: &'a str,
    pub literal: Span,
    pub wanted: Wanted,
    /// For a path that stands in a file with data: the folder of that file in the package, from where the path is seen. `path` is the one in the
    /// package all the same.
    pub seen_from: Option<&'a str>,
}

impl Written<'_> {
    /// What is wrong with the path, if there is something.
    pub fn problem(self) -> Option<Diagnostic> {
        self.wrong_path()
            .or_else(|| self.wrong_ending())
            .or_else(|| self.missing())
    }

    fn wrong_ending(self) -> Option<Diagnostic> {
        let error = |message: String| Diagnostic::error("asset.kind", self.literal, message);
        match self.wanted {
            Wanted::Icon if !ending(self.path).is_some_and(|e| ICONS.contains(&e.as_str())) => {
                Some(error("an icon is a PNG or SVG file".to_owned()))
            }
            Wanted::Picture if !is_picture(self.path) => {
                let message = match ending(self.path) {
                    Some(ending) => format!("no kind of asset has the ending `.{ending}`"),
                    None => "an asset has an ending that says what it is".to_owned(),
                };
                let is = |known: &[&str]| ending(self.path).is_some_and(|e| known.contains(&&*e));
                if is(&OTHER_MODELS) {
                    let note = "a model ends with `.glb`: export it as glTF Binary";
                    return Some(error(message).note(note));
                }
                if is(&OTHER_MEDIA) {
                    let endings =
                        crate::text::list_of_names(KINDS[2].1.iter().map(|e| format!(".{e}")));
                    let note =
                        format!("sounds and videos end with {endings}: save it as one of these");
                    return Some(error(message).note(note));
                }
                let what = match kind(self.path) {
                    Some("ModelData") => Some("model"),
                    Some("Media") => Some("recording"),
                    _ => None,
                };
                if let Some(what) = what {
                    return Some(error(format!(
                        "this is a {what}, and a picture is wanted here"
                    )));
                }
                let endings = KINDS[0].1.iter();
                let endings = crate::text::list_of_names(endings.map(|e| format!(".{e}")));
                let mut diagnostic = error(message).note(format!("pictures end with {endings}"));
                if self.seen_from.is_none() {
                    let of = |kind: usize| {
                        crate::text::list_of_names(KINDS[kind].1.iter().map(|e| format!(".{e}")))
                    };
                    diagnostic = diagnostic.note(format!(
                        "sounds and videos end with {}, and models with {}",
                        of(2),
                        of(1)
                    ));
                }
                // Only code can ask for the text or the bytes, and not a file with data.
                let is_there = self.project.what_is_at(self.package, self.path) == There::File;
                if is_there && self.seen_from.is_none() {
                    diagnostic = diagnostic.note(match self.text() {
                        Ok(_) => format!("`asset.text({:?})` is the text of a file", self.path),
                        Err(_) => format!("`asset.bytes({:?})` are the bytes of a file", self.path),
                    });
                }
                Some(diagnostic)
            }
            Wanted::Value if data::Format::of(self.path).is_none() => {
                let message = "nothing says what this file is, because its ending isn't known here";
                let error = Diagnostic::error("asset.type", self.literal, message);
                Some(
                    error
                        .note("`asset.value` reads files that end with `.json` and `.toml`")
                        .note(format!(
                            "`asset.text({:?})` is the text of a file",
                            self.path
                        )),
                )
            }
            _ => None,
        }
    }

    fn error(self, message: impl Into<String>) -> Diagnostic {
        Diagnostic::error("asset.missing", self.literal, message)
    }

    fn wrong_path(self) -> Option<Diagnostic> {
        let what = self.wanted.what();
        if self.path.is_empty() {
            return Some(self.error(format!("this names no {what}")));
        }
        if self.path.contains("://") {
            let diagnostic =
                self.error("an asset is a file of the package, and this is an address");
            return Some(match self.wanted {
                Wanted::Model => diagnostic.note("`ModelData.read(…)` reads the bytes of a model"),
                Wanted::Media => diagnostic.note("`Media.url(…)` is a recording from the web"),
                Wanted::Picture | Wanted::Icon => {
                    diagnostic.note("`image.url(…)` is a picture from the web")
                }
                _ => diagnostic.note("`http.get(…)` loads something from the web"),
            });
        }
        let better = self.path.replace('\\', "/");
        let better = better.trim_start_matches("./").trim_matches('/');
        let mut parts = better.split('/');
        if !parts.all(|p| !p.is_empty() && p != "." && p != "..") {
            let message = format!("an asset is a {what} inside of the package");
            return Some(
                self.error(message).note(match self.seen_from {
                    None => "the path starts at the folder of `mosaic.toml`, and can't lead out of it".to_owned(),
                    Some(folder) => match self.project.elsewhere(self.package, folder) {
                        None => "the path is seen from this file, and can't lead out of the folder of `mosaic.toml`".to_owned(),
                        Some(name) => format!("the path is seen from this file, and can't lead out of the folder that `mosaic.toml` calls `{name}`"),
                    },
                }),
            );
        }
        if better == self.path {
            return None;
        }
        let diagnostic = self.error(match self.seen_from {
            None => "the path starts at the folder of `mosaic.toml`, and has `/` between folders",
            Some(_) => "a path has `/` between folders",
        });
        let plain = Written {
            path: better,
            ..self
        };
        Some(match plain.similar() {
            _ if plain.missing().is_none() => self.with_fix(diagnostic, better),
            Ok(Some(similar)) => self.with_fix(diagnostic, &similar),
            _ => diagnostic.note(format!(
                "it would be `{better}`, but there is no such {what}"
            )),
        })
    }

    fn missing(self) -> Option<Diagnostic> {
        let path = self.path;
        let is_folder = self.wanted.is_folder();
        match self.project.what_is_at(self.package, path) {
            There::File if !is_folder => return None,
            There::Folder if is_folder => return None,
            There::File => {
                let diagnostic = self.error(format!("`{path}` is a file, and not a folder"));
                return Some(diagnostic.note(format!("`asset.text({path:?})` is its text")));
            }
            There::Folder => {
                let diagnostic = self.error(format!("`{path}` is a folder, and not a file"));
                return Some(
                    diagnostic.note(format!("`asset.names({path:?})` are the files in it")),
                );
            }
            There::Outside => return Some(self.outside(path)),
            There::Nothing => {}
        }
        let what = self.wanted.what();
        let diagnostic = self.error(format!("the package has no {what} `{path}`"));
        Some(match self.similar() {
            Ok(Some(better)) => self.with_fix(diagnostic, &better),
            Ok(None) => diagnostic.note(match self.seen_from {
                None => "the path starts at the folder of `mosaic.toml`",
                Some(_) => "the path is seen from this file; one that begins with `/` is an address of the web, and stays as it is",
            }),
            Err(several) => diagnostic.note(format!(
                "there are {}",
                crate::text::list_of_names(several.iter())
            )),
        })
    }

    /// For a path, or something in the folder there.
    fn outside(self, path: &str) -> Diagnostic {
        let of = match self.project.elsewhere(self.package, path) {
            None => "the package".to_owned(),
            Some(name) => format!("the folder that `mosaic.toml` calls `{name}`"),
        };
        let message = format!("`{path}` is a link that leads out of {of}");
        self.error(message).note(
            "everybody who builds the package needs what the program is made of, so it has to be in there",
        )
    }

    fn with_fix(self, diagnostic: Diagnostic, better: &str) -> Diagnostic {
        let better = match self.seen_from {
            None => better.to_owned(),
            Some(folder) => path_from(folder, better),
        };
        let title = format!("write `{better}`");
        diagnostic.fix(
            FixStatus::Likely,
            title,
            self.literal,
            format!("{better:?}"),
        )
    }

    /// The same file in another folder, or a name that is a little different. Several with the same name are an error.
    fn similar(self) -> Result<Option<String>, Vec<String>> {
        let mut known = self.project.paths_like(self.package, self.wanted);
        if let Some(folder) = self.seen_from {
            // A file outside of the package isn't beside those of the package.
            let elsewhere = |path: &str| self.project.elsewhere(self.package, path);
            known.retain(|path| elsewhere(path) == elsewhere(folder));
        }
        let name = |path: &str| {
            let name = path.rsplit('/').next().unwrap_or(path);
            name.to_ascii_lowercase()
        };
        let is_same = |known: &&String| name(known) == name(self.path);
        let mut same: Vec<String> = known.iter().filter(is_same).cloned().collect();
        match same.len() {
            0 => {
                let known = known.iter().map(String::as_str);
                Ok(crate::suggest::similar(self.path, known).map(str::to_owned))
            }
            1 => Ok(same.pop()),
            _ => Err(same),
        }
    }
}
