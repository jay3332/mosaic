//! Files of a package outside of its modules: pictures as in `asset("logo.png")`, the `icon` of an app, and texts and folders that are read
//! while compiling.

mod reading;
#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Path, PathBuf};

use mosaic_base::{Diagnostic, FixStatus, Span};

pub use self::reading::Seen;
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
const KINDS: [(&str, &[&str]); 1] = [("image", &["png", "jpg", "jpeg", "webp", "gif", "svg"])];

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
    /// `icon = "logo.png"` of an app.
    Icon,
    /// `asset.text("notes.md")`
    Text,
    /// `asset.names("chapters")`
    Names,
}

impl Wanted {
    /// What the path leads to.
    fn what(self) -> &'static str {
        if self == Self::Names {
            "folder"
        } else {
            "file"
        }
    }

    /// Whether something else at this path could be meant.
    fn accepts(self, path: &str, is_folder: bool) -> bool {
        match self {
            Self::Picture | Self::Icon => !is_folder && kind(path).is_some(),
            Self::Text => !is_folder,
            Self::Names => is_folder,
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

impl Project {
    /// Says which folder a package is in, the one with its `mosaic.toml`. Its assets are found there.
    pub fn set_place(&mut self, package: PackageId, folder: impl Into<PathBuf>) {
        self.packages[package].place = Some(folder.into());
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
        let folder = self.packages[asset.package].place.as_ref()?;
        Some(folder.join(&asset.path))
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
        if self.root().is_none_or(|root| root == package) {
            return path.to_owned();
        }
        format!("{}/{path}", self.packages[package].name)
    }

    fn what_is_at(&self, package: PackageId, path: &str) -> There {
        let package = &self.packages[package];
        let Some(folder) = &package.place else {
            let mut known = package.assets.iter().map(|(known, _)| known.as_str());
            return match () {
                () if known.clone().any(|known| known == path) => There::File,
                () if known.any(|known| is_below(known, path)) => There::Folder,
                () => There::Nothing,
            };
        };
        // Some systems don't tell upper from lower case, and others do. It must be right for all.
        let mut at = folder.clone();
        for part in path.split('/').filter(|part| !part.is_empty()) {
            let is_there = fs::read_dir(&at).is_ok_and(|names| {
                let mut names = names.filter_map(Result::ok);
                names.any(|entry| entry.file_name().to_str() == Some(part))
            });
            if !is_there {
                return There::Nothing;
            }
            at.push(part);
        }
        let inside = |(folder, at): (PathBuf, PathBuf)| at.starts_with(folder);
        let real = fs::canonicalize(folder).and_then(|f| Ok((f, fs::canonicalize(&at)?)));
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
        found.sort_unstable();
        found.dedup();
        found
    }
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
            Wanted::Picture if kind(self.path).is_none() => {
                let message = match ending(self.path) {
                    Some(ending) => format!("no kind of asset has the ending `.{ending}`"),
                    None => "an asset has an ending that says what it is".to_owned(),
                };
                let endings = KINDS.iter().flat_map(|(_, endings)| endings.iter());
                let endings = crate::text::list_of_names(endings.map(|e| format!(".{e}")));
                let mut diagnostic = error(message).note(format!("pictures end with {endings}"));
                let is_there = self.project.what_is_at(self.package, self.path) == There::File;
                if is_there && self.text().is_ok() {
                    diagnostic = diagnostic.note(format!(
                        "`asset.text({:?})` is the text of a file",
                        self.path
                    ));
                }
                Some(diagnostic)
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
                Wanted::Picture | Wanted::Icon => {
                    diagnostic.note("`image.url(…)` is a picture from the web")
                }
                Wanted::Text | Wanted::Names => {
                    diagnostic.note("`http.get(…)` loads something from the web")
                }
            });
        }
        let better = self.path.replace('\\', "/");
        let better = better.trim_start_matches("./").trim_matches('/');
        let mut parts = better.split('/');
        if !parts.all(|p| !p.is_empty() && p != "." && p != "..") {
            let message = format!("an asset is a {what} inside of the package");
            return Some(
                self.error(message).note(
                    "the path starts at the folder of `mosaic.toml`, and can't lead out of it",
                ),
            );
        }
        if better == self.path {
            return None;
        }
        let diagnostic = self
            .error("the path starts at the folder of `mosaic.toml`, and has `/` between folders");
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
        let is_folder = self.wanted == Wanted::Names;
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
            Ok(None) => diagnostic.note("the path starts at the folder of `mosaic.toml`"),
            Err(several) => diagnostic.note(format!(
                "there are {}",
                crate::text::list_of_names(several.iter())
            )),
        })
    }

    /// For a path, or something in the folder there.
    fn outside(self, path: &str) -> Diagnostic {
        let message = format!("`{path}` is a link that leads out of the package");
        self.error(message).note(
            "everybody who builds the package needs what the program is made of, so it has to be in there",
        )
    }

    fn with_fix(self, diagnostic: Diagnostic, better: &str) -> Diagnostic {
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
        let known = self.project.paths_like(self.package, self.wanted);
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
