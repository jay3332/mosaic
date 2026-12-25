//! Files of a package that a program shows: `asset("logo.png")` and the `icon` of an app.

use std::path::{Path, PathBuf};

use mosaic_base::{Diagnostic, FixStatus, Span};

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

impl Project {
    /// Says which folder a package is in, the one with its `mosaic.toml`. Its assets are found there.
    pub fn set_place(&mut self, package: PackageId, folder: impl Into<PathBuf>) {
        self.packages[package].place = Some(folder.into());
    }

    /// Adds a file that isn't a module to a package that is in no folder. The path has `/` between its parts.
    pub fn add_asset(&mut self, package: PackageId, path: &str) {
        self.packages[package].assets.push(path.to_owned());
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
            let mut paths = package.assets.clone();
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

    fn has_file(&self, package: PackageId, path: &str) -> bool {
        let package = &self.packages[package];
        if package.assets.iter().any(|known| known == path) {
            return true;
        }
        let Some(folder) = &package.place else {
            return false;
        };
        // Some systems don't tell upper from lower case, and others do. It must be right for all.
        let mut at = folder.clone();
        path.split('/').all(|part| {
            let names = std::fs::read_dir(&at);
            let is_there = names.is_ok_and(|names| {
                names
                    .filter_map(Result::ok)
                    .any(|entry| entry.file_name().to_str() == Some(part))
            });
            at.push(part);
            is_there
        }) && at.is_file()
    }

    /// All files of a package that could be meant instead of a missing one.
    fn files_like(&self, package: PackageId, is_wanted: impl Fn(&str) -> bool) -> Vec<String> {
        let package = &self.packages[package];
        let mut found: Vec<String> = package.assets.clone();
        if let Some(folder) = &package.place {
            let mut seen = 0;
            collect(folder, "", 0, &mut seen, &mut found);
        }
        found.retain(|path| is_wanted(path));
        found.sort_unstable();
        found.dedup();
        found
    }
}

fn collect(folder: &Path, before: &str, depth: usize, seen: &mut usize, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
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
        if entry.path().is_dir() {
            if depth < DEEPEST && !SKIPPED.contains(&name) {
                collect(&entry.path(), &format!("{path}/"), depth + 1, seen, found);
            }
        } else if kind(&path).is_some() {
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
}

impl Written<'_> {
    /// What is wrong with the path of a picture.
    pub fn problem(self) -> Option<Diagnostic> {
        if let Some(wrong) = self.wrong_path() {
            return Some(wrong);
        }
        if kind(self.path).is_none() {
            let message = match ending(self.path) {
                Some(ending) => format!("no kind of asset has the ending `.{ending}`"),
                None => "an asset has an ending that says what it is".to_owned(),
            };
            let endings = KINDS.iter().flat_map(|(_, endings)| endings.iter());
            let endings = crate::text::list_of_names(endings.map(|e| format!(".{e}")));
            let diagnostic = Diagnostic::error("asset.kind", self.literal, message);
            return Some(diagnostic.note(format!("pictures end with {endings}")));
        }
        self.missing()
    }

    /// What is wrong with the path of an app's icon.
    pub fn icon_problem(self) -> Option<Diagnostic> {
        if let Some(wrong) = self.wrong_path() {
            return Some(wrong);
        }
        if !ending(self.path).is_some_and(|e| ICONS.contains(&e.as_str())) {
            let message = "an icon is a PNG or SVG file";
            return Some(Diagnostic::error("asset.kind", self.literal, message));
        }
        self.missing()
    }

    fn error(self, message: impl Into<String>) -> Diagnostic {
        Diagnostic::error("asset.missing", self.literal, message)
    }

    fn wrong_path(self) -> Option<Diagnostic> {
        if self.path.is_empty() {
            return Some(self.error("this names no file"));
        }
        if self.path.contains("://") {
            let diagnostic =
                self.error("an asset is a file of the package, and this is an address");
            return Some(diagnostic.note("`image.url(…)` is a picture from the web"));
        }
        let better = self.path.replace('\\', "/");
        let better = better.trim_start_matches("./").trim_start_matches('/');
        let mut parts = better.split('/');
        if !parts.all(|p| !p.is_empty() && p != "." && p != "..") {
            return Some(
                self.error("an asset is a file inside of the package").note(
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
            _ if self.project.has_file(self.package, better) => self.with_fix(diagnostic, better),
            Ok(Some(similar)) => self.with_fix(diagnostic, &similar),
            _ => diagnostic.note(format!("it would be `{better}`, but there is no such file")),
        })
    }

    fn missing(self) -> Option<Diagnostic> {
        if self.project.has_file(self.package, self.path) {
            return None;
        }
        let diagnostic = self.error(format!("the package has no file `{}`", self.path));
        Some(match self.similar() {
            Ok(Some(better)) => self.with_fix(diagnostic, &better),
            Ok(None) => diagnostic.note("the path starts at the folder of `mosaic.toml`"),
            Err(several) => diagnostic.note(format!(
                "there are {}",
                crate::text::list_of_names(several.iter())
            )),
        })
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
        let known = self
            .project
            .files_like(self.package, |other| kind(other).is_some());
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
