//! What `mosaic.toml` says.

use std::ops::Range;

use mosaic_base::diagnostic::closest;
use mosaic_base::{Ask, Diagnostic, FileId, FixStatus, Span};

use super::edit::after_blanks;
use super::git::without_password;
use super::names::{LIBRARY, is_module_name, is_package_name, snake_case};
use super::toml::{self, CODE, Entry, Table, Value, quote};
use super::version::Version;

/// The systems that programs run on, as `targets` of an `app` names them.
const TARGETS: [&str; 7] = [
    "web", "macos", "windows", "linux", "ios", "android", "terminal",
];

/// A `mosaic.toml`.
#[derive(Clone, PartialEq, Debug)]
pub struct Manifest {
    /// `name`
    pub name: String,
    /// `version`
    pub version: Version,
    /// `source`: the folder with the modules, relative to the package.
    pub source: String,
    /// The value of `source` if it is written, and otherwise the start of the file.
    pub source_span: Span,
    /// `edition`: one of [`EDITIONS`], for the rules of the language that the package is written with. The first if it isn't there, also
    /// when there are others.
    pub edition: &'static str,
    /// `language`: the one that the texts of the package are written in, with its place. English if it isn't there.
    pub language: Option<(String, Span)>,
    /// `renderer`: one of [`RENDERERS`], for programs with a window. Without it, the build decides.
    pub renderer: Option<String>,
    /// `max_script`: how many bytes the script of a page may have at most, for the build. 0 is a page without a script.
    pub max_script: Option<u64>,
    /// `[dependencies]`, in the order of the file.
    pub dependencies: Vec<Dependency>,
    /// `[link.x]`: how native libraries are found.
    pub links: Vec<Link>,
    /// `[assets]`: folders outside of the package whose files the program can have.
    pub assets: Vec<AssetFolder>,
    /// `[publish]`: what people read about the program before they have it.
    pub publish: Publish,
    /// `[standards]`: what the program is to meet.
    pub standards: Standards,
}

/// A folder outside of the package that `asset` and the functions beside it find under a name.
///
/// ```toml
/// [assets]
/// guide = "../docs/guide"
/// ```
///
/// Then `asset.text("guide/start.md")` is the text of `../docs/guide/start.md`. Only the package that is built can have such folders. One that
/// others use comes without what is around it.
#[derive(Clone, PartialEq, Debug)]
pub struct AssetFolder {
    /// The first part of the paths.
    pub name: String,
    /// The name in the file.
    pub span: Span,
    /// Relative to the package.
    pub path: String,
    /// The path in the file.
    pub path_span: Span,
}

/// What packages for systems and stores say about a program. Everything can be left out until something needs it.
///
/// ```toml
/// [publish]
/// publisher = "Example"
/// maintainer = "Ada Example <ada@example.com>"
/// summary = "Keeps lists of what is left to do"
/// website = "https://example.com/todo"
/// category = "productivity"
///
/// [publish.permissions]
/// contacts = "To send a parcel to somebody you know."
/// ```
///
/// What an `app` says itself isn't here: its title, icon, identifier and version. Permissions that follow from the program aren't either.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Publish {
    /// Who makes it: a person or a company.
    pub publisher: Option<String>,
    /// Name and address for mail of whoever takes care of the package. Debian wants to know.
    pub maintainer: Option<(String, String)>,
    /// What it is, in a few words.
    pub summary: Option<String>,
    /// What it is, in some sentences.
    pub description: Option<String>,
    /// Its web site.
    pub website: Option<String>,
    /// `© 2026 Example`
    pub copyright: Option<String>,
    /// One of [`CATEGORIES`].
    pub category: Option<String>,
    /// Each of [`PERMISSIONS`] that it asks people for, with the reason that they read.
    pub permissions: Vec<(String, String)>,
}

/// The standards that a program is to meet. It asks for each by itself.
///
/// ```toml
/// [standards]
/// wcag = "2.2 AA"
/// lighthouse = 95
/// ```
///
/// Only those of the package that is built count.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Standards {
    /// `wcag`: the rules for the web that everybody can use, which hold for programs that aren't pages too.
    pub wcag: Option<Wcag>,
    /// `lighthouse`: what each page reaches at least in each category of Lighthouse, from 1 to 100.
    pub lighthouse: Option<u8>,
}

/// A version of WCAG with its levels A and AA.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wcag {
    /// `2.1 AA`, which some contracts and laws still name.
    V21,
    /// `2.2 AA`
    V22,
}

impl Wcag {
    /// All of them, the newest first.
    pub const ALL: [Self; 2] = [Self::V22, Self::V21];

    /// How `mosaic.toml` names it: `2.2 AA`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::V21 => "2.1 AA",
            Self::V22 => "2.2 AA",
        }
    }
}

/// A size as `mosaic build` writes it, in bytes: `812 B`, `12.5 kB`, `4kB`, `3 MB`, and `0`. 1 kB is 1000 bytes.
pub fn read_size(text: &str) -> Option<u64> {
    let text = text.trim();
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.');
    let (number, unit) = text.split_at(end.unwrap_or(text.len()));
    let unit = match unit.trim_start().to_ascii_lowercase().as_str() {
        "" | "b" => 1.0,
        "kb" => 1e3,
        "mb" => 1e6,
        _ => return None,
    };
    let number: f64 = number.parse().ok()?;
    Some((number * unit).round() as u64)
}

/// The editions of the language, the newest last. The first is the one of every package that names none, for good: otherwise a newer Mosaic would read it by
/// other rules.
pub const EDITIONS: &[&str] = &["2027"];

/// What a program with a window is painted with: the graphics card, or the processor alone.
pub const RENDERERS: &[&str] = &["gpu", "software"];

/// Where menus and stores put programs.
pub const CATEGORIES: &[&str] = &[
    "business",
    "developer-tools",
    "education",
    "entertainment",
    "finance",
    "games",
    "graphics",
    "health",
    "music",
    "news",
    "photography",
    "productivity",
    "reference",
    "social",
    "travel",
    "utilities",
    "video",
    "weather",
];

/// What people are asked for, without what has a reason in the `app`: [`mosaic_base::ASKS`].
pub const PERMISSIONS: &[&str] = &[
    "bluetooth",
    "calendars",
    "contacts",
    "notifications",
    "photos",
];

/// A package that imports find under a name.
#[derive(Clone, PartialEq, Debug)]
pub struct Dependency {
    /// The name for imports.
    pub name: String,
    /// The name in the file.
    pub span: Span,
    /// Where the package is.
    pub source: Source,
    /// Whether it may bring code in another language, such as C, itself or through others.
    pub foreign: bool,
}

/// Where a package comes from.
#[derive(Clone, PartialEq, Debug)]
pub enum Source {
    /// A folder.
    Path {
        /// Relative to the package that depends on it.
        path: String,
        /// The value in the file.
        span: Span,
    },
    /// A repository.
    Git {
        /// Its address.
        url: String,
        /// The least version that will do.
        version: Version,
        /// The value of `version` in the file.
        span: Span,
    },
}

/// How the native library of an `extern … link "x"` is found.
///
/// ```toml
/// [link.sqlite3]
/// include = ["native"]
/// sources = ["native/sqlite3.c"]
///
/// [link.sqlite3.linux]
/// folders = ["/usr/local/lib"]
/// static = false
/// ```
///
/// In a package from a repository, all paths stay inside of it, so that one can't have the last of these.
#[derive(Clone, PartialEq, Debug)]
pub struct Link {
    /// The name after `link`.
    pub library: String,
    /// The name in the file.
    pub span: Span,
    /// What holds everywhere.
    pub settings: LinkSettings,
    /// What holds for some targets, in addition.
    pub targets: Vec<(String, LinkSettings)>,
}

impl Link {
    /// The settings for a target: lists together, and `static` from the target if it says something.
    pub fn for_target(&self, target: &str) -> LinkSettings {
        let mut settings = self.settings.clone();
        for (name, more) in &self.targets {
            if name == target {
                settings.include.extend_from_slice(&more.include);
                settings.folders.extend_from_slice(&more.folders);
                settings.sources.extend_from_slice(&more.sources);
                settings.is_static = more.is_static.or(settings.is_static);
            }
        }
        settings
    }
}

/// Settings for one library. Paths are relative to the package.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct LinkSettings {
    /// `include`: folders with headers.
    pub include: Vec<String>,
    /// `folders`: folders with the library.
    pub folders: Vec<String>,
    /// `sources`: C files that are compiled into the program. With them, no library is looked for.
    pub sources: Vec<String>,
    /// `static`: whether the library becomes a part of the program.
    pub is_static: Option<bool>,
}

impl Link {
    /// All paths, for whatever platform.
    pub(crate) fn paths(&self) -> impl Iterator<Item = &str> {
        let targets = self.targets.iter().map(|(_, settings)| settings);
        [&self.settings]
            .into_iter()
            .chain(targets)
            .flat_map(|settings| [&settings.include, &settings.folders, &settings.sources])
            .flatten()
            .map(String::as_str)
    }
}

/// Reads a `mosaic.toml`. What is missing or wrong is reported, and has a value that lets the rest go on.
pub fn read_manifest(file: FileId, text: &str) -> (Manifest, Vec<Diagnostic>) {
    let (table, errors) = toml::read(file, text);
    let mut reader = Reader { text, errors };
    reader.lost_targets(file);
    // The mark that some editors put in front of UTF-8 stays in front.
    let start = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let manifest = reader.manifest(&table, Span::new(file, start, start));
    (manifest, reader.errors)
}

/// Where to write that a dependency may bring foreign code, and the text for it. Nothing if it has no simple place.
pub fn allow_foreign(file: FileId, text: &str, name: &str) -> Option<(Span, String)> {
    let (root, errors) = toml::read(file, text);
    let dependencies = root.get("dependencies")?.as_table()?;
    let entry = dependencies
        .entries
        .iter()
        .find(|entry| entry.key == name)?;
    let parts = entry.value.as_table()?;
    if let Some(value) = parts.get("foreign") {
        return Some((value.span, "true".to_owned()));
    }
    let last = parts
        .entries
        .iter()
        .max_by_key(|part| part.value.span.end)?;
    Reader { text, errors }.after(entry, last.span, last.value.span, "foreign = true")
}

/// Where `targets = …` stands, with a list over several lines.
fn written_targets(text: &str) -> Option<Range<usize>> {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let key = line.trim_start();
        let start = at + line.len() - key.len();
        at += line.len();
        let value = key.strip_prefix("targets").map(str::trim_start);
        let Some(value) = value.and_then(|rest| rest.strip_prefix('=')) else {
            continue;
        };
        let end = match text[start..].find(']') {
            Some(end) if value.trim_start().starts_with('[') => end + 1,
            _ => key.trim_end().len(),
        };
        return Some(start..start + end);
    }
    None
}

struct Reader<'t> {
    text: &'t str,
    errors: Vec<Diagnostic>,
}

impl Reader<'_> {
    /// `targets = [.web]` can't be read. What is wrong with its form doesn't matter, because it has no meaning here in any form.
    fn lost_targets(&mut self, file: FileId) {
        let Some(place) = written_targets(self.text) else {
            return;
        };
        let count = self.errors.len();
        (self.errors).retain(|error| !place.contains(&(error.span.start as usize)));
        if self.errors.len() < count {
            self.targets(Span::new(file, place.start as u32, place.end as u32));
        }
    }

    fn targets(&mut self, span: Span) {
        let text = &self.text[span.start as usize..span.end as usize];
        let is_part = |c: char| c.is_alphanumeric() || c == '_';
        let names = text.split(|c| !is_part(c));
        let names: Vec<&str> = names
            .filter(|name| !["", "targets"].contains(name))
            .collect();
        let names = match &names[..] {
            [] => String::from("web"),
            names => names.join(", "),
        };
        let message = "the targets stand in the `app`, not here";
        self.errors
            .push(Diagnostic::error(CODE, span, message).note(format!(
                "Write `targets {{ {names} }}` in it, and leave this out."
            )));
    }

    fn manifest(&mut self, table: &Table, start: Span) -> Manifest {
        let has_errors = !self.errors.is_empty();
        let mut manifest = Manifest {
            name: "app".into(),
            version: Version::default(),
            source: "src".into(),
            source_span: start,
            edition: EDITIONS[0],
            language: None,
            renderer: None,
            max_script: None,
            dependencies: Vec::new(),
            links: Vec::new(),
            assets: Vec::new(),
            publish: Publish::default(),
            standards: Standards::default(),
        };
        let (mut name, mut version) = (false, false);
        for entry in &table.entries {
            let value = &entry.value;
            match &*entry.key {
                "name" => {
                    name = true;
                    if let Some(text) = self.name(value) {
                        manifest.name = text;
                    }
                }
                "version" => {
                    version = true;
                    if let Some(found) = self.version(value, true) {
                        manifest.version = found;
                    }
                }
                "source" => {
                    manifest.source_span = value.span;
                    if let Some(path) = self.inner_path(value) {
                        manifest.source = path;
                    }
                }
                "edition" => {
                    if let Some(edition) = self.edition(value) {
                        manifest.edition = edition;
                    }
                }
                "language" if is_year(value) => {
                    let message = "`language` is the language of the texts, such as `\"de\"`";
                    let mut error = Diagnostic::error(CODE, entry.span, message)
                        .note("The version of Mosaic's own language is `edition`.");
                    if value.as_str().is_some() && table.get("edition").is_none() {
                        error =
                            error.fix(FixStatus::Likely, "use `edition`", entry.span, "edition");
                    }
                    self.errors.push(error);
                }
                "language" => {
                    let tag = self.string(value).map(str::to_owned);
                    manifest.language = tag.map(|tag| (tag, value.span));
                }
                "targets" => self.targets(entry.span.to(value.span)),
                "renderer" => manifest.renderer = self.renderer(value),
                "max_script" => manifest.max_script = self.size(value),
                "dependencies" => {
                    if let Some(table) = self.table(value, "`charts = { path = \"../charts\" }`") {
                        let read = table
                            .entries
                            .iter()
                            .filter_map(|entry| self.dependency(entry));
                        manifest.dependencies = read.collect();
                    }
                }
                "link" => {
                    if let Some(table) = self.table(value, "`[link.sqlite3]`") {
                        let read = table.entries.iter().filter_map(|entry| self.link(entry));
                        manifest.links = read.collect();
                    }
                }
                "assets" => {
                    if let Some(table) = self.table(value, "`{ guide = \"../docs/guide\" }`") {
                        let read = table.entries.iter();
                        let read = read.filter_map(|entry| self.asset_folder(entry));
                        manifest.assets = read.collect();
                    }
                }
                "publish" => {
                    if let Some(table) = self.table(value, "`[publish]`") {
                        manifest.publish = self.publish(table);
                    }
                }
                "standards" => {
                    if let Some(table) = self.table(value, "`[standards]`") {
                        manifest.standards = self.standards(table);
                    }
                }
                // Everything stands in a table, as in the files of other languages.
                "package" | "project" if value.as_table().is_some() => {
                    (name, version) = (true, true);
                    let message = format!(
                        "`name` and `version` stand at the top, not in `[{}]`",
                        entry.key
                    );
                    let mut error = Diagnostic::error(CODE, value.span, message);
                    if value.span.start < entry.span.start {
                        error = error.fix(FixStatus::Likely, "remove the header", value.span, "");
                    }
                    self.errors.push(error);
                }
                _ => self.unknown(
                    entry,
                    &[
                        "name",
                        "version",
                        "source",
                        "edition",
                        "language",
                        "renderer",
                        "max_script",
                        "dependencies",
                        "link",
                        "assets",
                        "publish",
                        "standards",
                    ],
                ),
            }
        }
        // After a mistake in the form, the key may be there all the same.
        for (found, key, example) in [(name, "name", "app"), (version, "version", "0.1.0")] {
            if !found && !has_errors {
                let line = format!("{key} = {}\n", quote(example));
                let error = Diagnostic::error(CODE, start, format!("`{key}` is missing")).fix(
                    FixStatus::Likely,
                    format!("add `{}`", line.trim_end()),
                    start,
                    line,
                );
                self.errors.push(error);
            }
        }
        manifest
    }

    fn name(&mut self, value: &Value) -> Option<String> {
        let name = self.string(value)?;
        if is_package_name(name) {
            return Some(name.to_owned());
        }
        let message = format!("`{name}` can't be the name of a package");
        let mut error = Diagnostic::error(CODE, value.span, message)
            .note("A name has lower-case letters, digits and `_`, and starts with a letter.");
        let better = snake_case(name);
        if is_package_name(&better) {
            error = error.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                value.span,
                quote(&better),
            );
        }
        self.errors.push(error);
        None
    }

    /// `whole`: all three numbers are needed.
    fn version(&mut self, value: &Value, whole: bool) -> Option<Version> {
        let text = match &value.kind {
            toml::Kind::Str(text) => text,
            // As it is written: the numbers 2.10 and 2.1 are the same, and the versions aren't.
            toml::Kind::Int(_) | toml::Kind::Float(_) => {
                &self.text[value.span.start as usize..value.span.end as usize]
            }
            _ => "",
        };
        let form = if whole { "`\"2.1.0\"`" } else { "`\"2.1\"`" };
        let read = Version::parse_short(text.trim());
        let is_string = value.as_str().is_some();
        if let Some(version) = read
            && is_string
            && (!whole || Version::parse(text).is_some())
        {
            return Some(version);
        }
        let message = if !is_string {
            format!(
                "a version is a string such as {form}, and this is {}",
                value.describe()
            )
        } else if read.is_some() {
            format!("the version of a package has three numbers, such as {form}")
        } else {
            format!("`{text}` isn't a version such as {form}")
        };
        let mut error = Diagnostic::error(CODE, value.span, message);
        // `^2.1`, `~2.1`, `>=2.1` and `v2.1` all come close to what a version means here.
        let trimmed = text
            .trim()
            .trim_start_matches(['^', '~', '>', '=', 'v', ' ']);
        if let Some(better) = Version::parse_short(trimmed) {
            let better = if whole {
                better.to_string()
            } else {
                trimmed.to_owned()
            };
            error = error.fix(
                FixStatus::Likely,
                format!("write `\"{better}\"`"),
                value.span,
                quote(&better),
            );
        }
        if !whole && read.is_none() {
            error = error.note("It means this version or a later one with the same first number, so signs such as `^` aren't needed.");
        }
        self.errors.push(error);
        None
    }

    fn dependency(&mut self, entry: &Entry) -> Option<Dependency> {
        let name = &entry.key;
        if !is_module_name(name) {
            let message = format!("imports can't use the name `{name}`");
            let mut error = Diagnostic::error(CODE, entry.span, message)
                .note("The name of a dependency is a name as in the language, which starts with a lower-case letter.");
            let better = snake_case(name);
            if is_module_name(&better) {
                error = error.fix(
                    FixStatus::Likely,
                    format!("use `{better}`"),
                    entry.span,
                    better,
                );
            }
            self.errors.push(error);
            return None;
        }
        if name == LIBRARY {
            let message =
                format!("a dependency can't be called `{name}`, which is the standard library");
            let error = Diagnostic::error(CODE, entry.span, message);
            self.errors.push(error.note("give it another name"));
            return None;
        }
        let Some(table) = entry.value.as_table() else {
            let message = format!("`{name}` needs a `path`, or `git` and `version`");
            let mut error = Diagnostic::error(CODE, entry.value.span, message).note(
                "There is no registry of packages: a dependency is a folder or a git repository.",
            );
            if let Some(path) = entry.value.as_str()
                && path.starts_with('.')
            {
                let table = format!("{{ path = {} }}", quote(path));
                error = error.fix(FixStatus::Likely, "make it a path", entry.value.span, table);
            }
            self.errors.push(error);
            return None;
        };
        let count = self.errors.len();
        let (mut path, mut git, mut version) = (None, None, None);
        let mut foreign = false;
        let mut key = entry.span;
        for part in &table.entries {
            match &*part.key {
                "path" => path = self.string(&part.value).map(|text| (text, part.value.span)),
                "git" => {
                    key = part.span;
                    git = self.string(&part.value).map(|text| (text, part.value.span));
                }
                "version" => {
                    let read = self.version(&part.value, false);
                    version = read.map(|version| (version, part.value.span));
                }
                "tag" | "rev" | "branch" | "commit" => {
                    let message = format!("a dependency has no `{}`, only a `version`", part.key);
                    let error = Diagnostic::error(CODE, part.span, message)
                        .note("The version names a tag, and `mosaic.lock` keeps its commit.");
                    self.errors.push(error);
                }
                "foreign" => match part.value.kind {
                    toml::Kind::Bool(value) => foreign = value,
                    _ => self.wrong(&part.value, "`true` or `false`"),
                },
                _ => self.unknown(part, &["path", "git", "version", "foreign"]),
            }
        }
        if self.errors.len() > count {
            return None;
        }
        let source = match (path, git, version) {
            (Some((path, span)), None, None) => {
                if path.is_empty() || is_absolute(path) {
                    let message = "the path of a dependency is relative to the package";
                    self.errors.push(Diagnostic::error(CODE, span, message));
                    return None;
                }
                Source::Path {
                    path: path.to_owned(),
                    span,
                }
            }
            (None, Some((url, span)), Some((version, version_span))) => {
                if !is_address(url) {
                    let error = if let Some((message, better)) = instead(url) {
                        let title = format!("write `{better}`");
                        Diagnostic::error(CODE, span, message).fix(
                            FixStatus::Likely,
                            title,
                            span,
                            quote(&better),
                        )
                    } else {
                        let shown = without_password(url);
                        let message = format!("`{shown}` isn't the address of a repository");
                        Diagnostic::error(CODE, span, message)
                            .note("Addresses start with `https://`, `ssh://`, `git@` or `file:///`. For a folder, use `path`.")
                    };
                    self.errors.push(error);
                    return None;
                }
                Source::Git {
                    url: url.to_owned(),
                    version,
                    span: version_span,
                }
            }
            (None, Some((_, span)), None) => {
                let mut error =
                    Diagnostic::error(CODE, entry.span, format!("`{name}` has no `version`"));
                if let Some((place, text)) = self.after(entry, key, span, "version = \"1.0\"") {
                    error = error.fix(FixStatus::Likely, "add a version", place, text);
                }
                self.errors.push(error);
                return None;
            }
            (Some((_, span)), None, Some((_, version))) => {
                let message = "a `path` leads to one version, so there is no `version` next to it";
                self.errors
                    .push(Diagnostic::error(CODE, version, message).label(span, "the path"));
                return None;
            }
            (Some((_, path)), Some((_, git)), _) => {
                let message =
                    format!("`{name}` has a `path` and a `git`, but it comes from one place");
                self.errors
                    .push(Diagnostic::error(CODE, git, message).label(path, "the path"));
                return None;
            }
            (None, None, _) => {
                let message = format!("`{name}` needs a `path`, or `git` and `version`");
                self.errors
                    .push(Diagnostic::error(CODE, entry.span, message));
                return None;
            }
        };
        Some(Dependency {
            name: name.clone(),
            span: entry.span,
            source,
            foreign,
        })
    }

    /// Where another key of a table can be added after one that is there, and the text for it. A table can be `{ … }`, have
    /// a header, or have its name in front of each key: `charts.git = …`.
    fn after(&self, table: &Entry, key: Span, value: Span, new: &str) -> Option<(Span, String)> {
        let (before, after) = (
            &self.text[..key.start as usize],
            &self.text[value.end as usize..],
        );
        let front = &before[before.rfind('\n').map_or(0, |at| at + 1)..];
        let line = after.split_inclusive('\n').next().unwrap_or_default();
        // Only between braces.
        if after[after_blanks(after, 0)..].starts_with([',', '}']) {
            let line_break = &line[line.trim_end_matches(['\r', '\n']).len()..];
            let line = line[..line.len() - line_break.len()].strip_prefix(',');
            let line = line.filter(|line| line.trim().is_empty() || line.trim().starts_with('#'));
            // It gets a line of its own below the other one, if the comma for that is there.
            if let Some(line) = line
                && !front.contains(['{', ','])
            {
                let end = value.end + 1 + line.len() as u32;
                let place = Span::new(value.file, end, end);
                return Some((place, format!("{line_break}{front}{new},")));
            }
            let is_here = table.value.span.start <= key.start && value.end <= table.value.span.end;
            return is_here.then(|| (value.at_end(), format!(", {new}")));
        }
        let (line, line_break) = match line.trim_end_matches('\n').strip_suffix('\r') {
            Some(line) => (line, "\r\n"),
            None => (line.trim_end_matches('\n'), "\n"),
        };
        let end = value.end + line.len() as u32;
        let place = Span::new(value.file, end, end);
        Some((place, format!("{line_break}{front}{new}")))
    }

    fn asset_folder(&mut self, entry: &Entry) -> Option<AssetFolder> {
        let name = &entry.key;
        if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\', ':']) {
            let message = format!("`{name}` can't be the name of a folder");
            let error = Diagnostic::error(CODE, entry.span, message)
                .note("It is the first part of a path, as `guide` is in `asset.text(\"guide/start.md\")`.");
            self.errors.push(error);
            return None;
        }
        let path = self.string(&entry.value)?;
        if path.is_empty() || is_absolute(path) {
            let message = "the path of a folder is relative to the package";
            self.errors
                .push(Diagnostic::error(CODE, entry.value.span, message));
            return None;
        }
        Some(AssetFolder {
            name: name.clone(),
            span: entry.span,
            path: path.to_owned(),
            path_span: entry.value.span,
        })
    }

    fn link(&mut self, entry: &Entry) -> Option<Link> {
        let table = self.table(&entry.value, "`[link.sqlite3]`")?;
        let mut link = Link {
            library: entry.key.clone(),
            span: entry.span,
            settings: LinkSettings::default(),
            targets: Vec::new(),
        };
        let keys = ["include", "folders", "sources", "static"];
        for part in &table.entries {
            if self.link_setting(part, &mut link.settings) {
                continue;
            }
            if !TARGETS.contains(&&*part.key) {
                self.unknown(part, &[&keys[..], &TARGETS].concat());
                continue;
            }
            let Some(table) = self.table(&part.value, "`[link.sqlite3.linux]`") else {
                continue;
            };
            let mut settings = LinkSettings::default();
            for part in &table.entries {
                if !self.link_setting(part, &mut settings) {
                    self.unknown(part, &keys);
                }
            }
            link.targets.push((part.key.clone(), settings));
        }
        Some(link)
    }

    /// Reads one setting. `false`: it isn't one.
    fn link_setting(&mut self, entry: &Entry, settings: &mut LinkSettings) -> bool {
        let list = match &*entry.key {
            "include" => &mut settings.include,
            "folders" => &mut settings.folders,
            "sources" => &mut settings.sources,
            "static" => {
                match entry.value.kind {
                    toml::Kind::Bool(value) => settings.is_static = Some(value),
                    _ => self.wrong(&entry.value, "`true` or `false`"),
                }
                return true;
            }
            _ => return false,
        };
        let Some(items) = entry.value.as_array() else {
            let value = &entry.value;
            let message = format!(
                "this should be a list of paths, but it is {}",
                value.describe()
            );
            let mut error = Diagnostic::error(CODE, value.span, message);
            if let Some(path) = value.as_str() {
                error = error.fix(
                    FixStatus::Certain,
                    "make it a list",
                    value.span,
                    format!("[{}]", quote(path)),
                );
            }
            self.errors.push(error);
            return true;
        };
        list.extend(
            items
                .iter()
                .filter_map(|item| self.string(item))
                .map(str::to_owned),
        );
        true
    }

    // Values.

    fn string<'v>(&mut self, value: &'v Value) -> Option<&'v str> {
        let text = value.as_str();
        if text.is_none() {
            self.wrong(value, "a string");
        }
        text
    }

    fn table<'v>(&mut self, value: &'v Value, example: &str) -> Option<&'v Table> {
        let table = value.as_table();
        if table.is_none() {
            self.wrong(value, &format!("a table such as {example}"));
        }
        table
    }

    fn publish(&mut self, table: &Table) -> Publish {
        let mut publish = Publish::default();
        for entry in &table.entries {
            let value = &entry.value;
            let place = match &*entry.key {
                "publisher" => &mut publish.publisher,
                "summary" => &mut publish.summary,
                "description" => &mut publish.description,
                "website" => &mut publish.website,
                "copyright" => &mut publish.copyright,
                "category" => {
                    publish.category = self.one_of(value, CATEGORIES);
                    continue;
                }
                "maintainer" => {
                    publish.maintainer = self.maintainer(value);
                    continue;
                }
                "permissions" => {
                    let example = "`contacts = \"To invite others.\"`";
                    for entry in self
                        .table(value, example)
                        .iter()
                        .flat_map(|table| &table.entries)
                    {
                        if let Some(ask) = Ask::of_service(&entry.key) {
                            let setting = ask.setting;
                            let message = format!("the reason for `{}` is in the `app`", entry.key);
                            self.errors
                                .push(Diagnostic::error(CODE, entry.span, message).note(format!(
                                    "write `{setting} = \"…\"` in it, and leave this out"
                                )));
                        } else if !PERMISSIONS.contains(&&*entry.key) {
                            self.unknown(entry, PERMISSIONS);
                        } else if let Some(reason) = self.said(&entry.value) {
                            publish.permissions.push((entry.key.clone(), reason));
                        }
                    }
                    continue;
                }
                _ => {
                    let known = [
                        "publisher",
                        "maintainer",
                        "summary",
                        "description",
                        "website",
                        "copyright",
                        "category",
                        "permissions",
                    ];
                    self.unknown(entry, &known);
                    continue;
                }
            };
            *place = self.said(value);
        }
        publish
    }

    /// A text that says something.
    fn said(&mut self, value: &Value) -> Option<String> {
        let text = self.string(value)?.trim();
        if text.is_empty() {
            let message = "this is empty; leave it out if there is nothing to say";
            self.errors
                .push(Diagnostic::error(CODE, value.span, message));
            return None;
        }
        Some(text.to_owned())
    }

    fn standards(&mut self, table: &Table) -> Standards {
        let mut standards = Standards::default();
        for entry in &table.entries {
            match &*entry.key {
                "wcag" => standards.wcag = self.wcag(&entry.value),
                "lighthouse" => standards.lighthouse = self.points(&entry.value),
                _ => self.unknown(entry, &["wcag", "lighthouse"]),
            }
        }
        standards
    }

    fn wcag(&mut self, value: &Value) -> Option<Wcag> {
        // Nobody means another version than the newest who doesn't say so.
        let is_old = value.as_str().is_some_and(|text| text.contains("2.1"));
        let better = if is_old { Wcag::V21 } else { Wcag::V22 };
        let names = Wcag::ALL.map(Wcag::name);
        let name = self.one_of_or(value, &names, Some(better.name()))?;
        Wcag::ALL.into_iter().find(|one| one.name() == name)
    }

    /// What Lighthouse gives at most is 100.
    fn points(&mut self, value: &Value) -> Option<u8> {
        let points = match &value.kind {
            toml::Kind::Int(points) => u8::try_from(*points).ok(),
            _ => None,
        };
        let points = points.filter(|points| (1..=100).contains(points));
        if points.is_none() {
            let found = &self.text[value.span.start as usize..value.span.end as usize];
            let message =
                format!("this should be a whole number from 1 to 100, but it is `{found}`");
            self.errors
                .push(Diagnostic::error(CODE, value.span, message));
        }
        points
    }

    fn edition(&mut self, value: &Value) -> Option<&'static str> {
        let text = self.string(value)?;
        let found = EDITIONS.iter().find(|edition| **edition == text);
        if found.is_none() {
            let known: Vec<String> = EDITIONS
                .iter()
                .map(|name| format!("`\"{name}\"`"))
                .collect();
            let known = known.join(", ");
            let is_year = text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit());
            let (message, note) = if is_year && EDITIONS.iter().all(|edition| *edition < text) {
                (
                    format!("edition `{text}` needs a newer `mosaic`"),
                    format!(
                        "This is {}, which knows {known}.",
                        env!("CARGO_PKG_VERSION")
                    ),
                )
            } else {
                let message = format!("there is no edition `{text}`");
                (message, format!("This Mosaic knows {known}."))
            };
            self.errors
                .push(Diagnostic::error(CODE, value.span, message).note(note));
        }
        found.copied()
    }

    fn renderer(&mut self, value: &Value) -> Option<String> {
        // It is one letter away from its opposite.
        let better = (value.as_str() == Some("cpu")).then_some("software");
        self.one_of_or(value, RENDERERS, better)
    }

    /// A number of bytes, or a text such as `"12.5 kB"`.
    fn size(&mut self, value: &Value) -> Option<u64> {
        let size = match &value.kind {
            toml::Kind::Int(bytes) => u64::try_from(*bytes).ok(),
            toml::Kind::Str(text) => read_size(text),
            _ => None,
        };
        if size.is_none() {
            let found = &self.text[value.span.start as usize..value.span.end as usize];
            let message = format!("this should be a size, but it is `{found}`");
            self.errors.push(
                Diagnostic::error(CODE, value.span, message)
                    .note("Sizes are such as `0`, `\"800 B\"` and `\"12.5 kB\"`."),
            );
        }
        size
    }

    fn one_of(&mut self, value: &Value, all: &[&str]) -> Option<String> {
        self.one_of_or(value, all, None)
    }

    /// `better` is what somebody means who writes something else, if that isn't what looks most like it.
    fn one_of_or(&mut self, value: &Value, all: &[&str], better: Option<&str>) -> Option<String> {
        let text = self.string(value)?;
        if all.contains(&text) {
            return Some(text.to_owned());
        }
        let mut error = Diagnostic::error(CODE, value.span, format!("there is no `{text}` here"));
        if let Some(better) = better.or_else(|| closest(text, all.iter().copied())) {
            error = error.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                value.span,
                quote(better),
            );
        }
        let all: Vec<String> = all.iter().map(|name| format!("`{name}`")).collect();
        self.errors
            .push(error.note(format!("There are {}.", all.join(", "))));
        None
    }

    /// `Ada Example <ada@example.com>`
    fn maintainer(&mut self, value: &Value) -> Option<(String, String)> {
        let text = self.string(value)?;
        let parts = text
            .trim()
            .strip_suffix('>')
            .and_then(|text| text.rsplit_once('<'));
        if let Some((name, mail)) = parts {
            let is_mail = mail
                .split_once('@')
                .is_some_and(|(name, host)| !name.is_empty() && host.contains('.'));
            let is_plain = |text: &str| !text.contains(['<', '>', '\n', ',']);
            if is_mail
                && !name.trim().is_empty()
                && is_plain(name)
                && is_plain(mail)
                && !mail.contains(' ')
            {
                return Some((name.trim().to_owned(), mail.to_owned()));
            }
        }
        let error = Diagnostic::error(
            CODE,
            value.span,
            "this should be a name with an address for mail",
        );
        self.errors
            .push(error.note("It looks like `\"Ada Example <ada@example.com>\"`."));
        None
    }

    /// A path to something in the package.
    fn inner_path(&mut self, value: &Value) -> Option<String> {
        let path = self.string(value)?;
        if !stays_inside(path, 0) {
            let message = "the folder with the modules is inside of the package";
            self.errors
                .push(Diagnostic::error(CODE, value.span, message));
            return None;
        }
        Some(path.to_owned())
    }

    fn wrong(&mut self, value: &Value, wanted: &str) {
        let message = format!("this should be {wanted}, but it is {}", value.describe());
        self.errors
            .push(Diagnostic::error(CODE, value.span, message));
    }

    fn unknown(&mut self, entry: &Entry, known: &[&str]) {
        let message = format!("`{}` has no meaning here", entry.key);
        let mut error = Diagnostic::error(CODE, entry.span, message);
        if let Some(better) = closest(&entry.key, known.iter().copied()) {
            error = error.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                entry.span,
                better,
            );
        } else {
            let known: Vec<String> = known.iter().map(|key| format!("`{key}`")).collect();
            error = error.note(format!("The keys are {}.", known.join(", ")));
        }
        self.errors.push(error);
    }
}

/// `"2027"` or `2027`, which is no language that people speak.
fn is_year(value: &Value) -> bool {
    match &value.kind {
        toml::Kind::Int(_) => true,
        toml::Kind::Str(text) => {
            !text.is_empty() && text.bytes().all(|letter| letter.is_ascii_digit())
        }
        _ => false,
    }
}

/// Whether a path from a folder that is this deep in another one never leads out of the other.
pub(crate) fn stays_inside(path: &str, mut depth: usize) -> bool {
    !is_absolute(path)
        && path.split(['/', '\\']).all(|part| {
            match part {
                "" | "." => {}
                ".." => match depth.checked_sub(1) {
                    Some(less) => depth = less,
                    None => return false,
                },
                _ => depth += 1,
            }
            true
        })
}

/// On any system, so that a package works the same everywhere.
fn is_absolute(path: &str) -> bool {
    path.starts_with(['/', '\\']) || path.as_bytes().get(1) == Some(&b':')
}

/// Whether `git` can get something from there that nobody on the way has changed, and without running a program that the
/// address names.
pub(crate) fn is_address(url: &str) -> bool {
    let known = match url.split_once("://") {
        Some((scheme, rest)) => {
            let host = rest.split('/').next().unwrap_or_default();
            match scheme {
                "https" => is_host(host),
                // `git` would turn `%24` into `$` before `ssh` gets it. `%40` is an `@` in the name of a user.
                "ssh" => is_host(host) && !host.replace("%40", "").contains('%'),
                "file" => is_here(rest),
                _ => false,
            }
        }
        // `user@host:path`
        None => url.split_once(':').is_some_and(|(host, path)| {
            host.contains('@')
                && is_host(host)
                && !host.contains('%')
                && !path.is_empty()
                && !path.starts_with(':')
        }),
    };
    // Most have nothing else, and this is asked for each package in each build.
    let is_plain = url.bytes().all(|b| b.is_ascii_graphic() && b != b'%');
    known && (is_plain || !has_other_signs(url))
}

/// Whether there are spaces or signs that control something, also those that `git` reads from `%0d`. It hands the name of the
/// user on, in a line, to the program that knows the passwords. If older versions of both find a line break there, what
/// follows is a line about another computer.
fn has_other_signs(url: &str) -> bool {
    let is_control = |part: &str| {
        part.starts_with(['0', '1'])
            || part
                .get(..2)
                .is_some_and(|two| two.eq_ignore_ascii_case("7f"))
    };
    url.contains(|c: char| c.is_whitespace() || c.is_control())
        || url.split('%').skip(1).any(is_control)
}

/// Whether the rest of a `file://` address is a folder on this computer. On Windows, `file://server/x` and `file:////server/x`
/// are on another one, and looking there can sign in to it, and `/??/` begins a path that leads anywhere. This is the same on
/// all systems, so that a file means the same.
fn is_here(path: &str) -> bool {
    path.strip_prefix('/').is_some_and(|rest| {
        // `git` reads the last three as `/`, `\` and `?`.
        let first = rest.get(..3).unwrap_or_default();
        let is_written = |sign: &&str| first.eq_ignore_ascii_case(sign);
        !rest.is_empty()
            && !rest.starts_with(['/', '\\', '?'])
            && !["%2f", "%5c", "%3f"].iter().any(is_written)
    })
}

/// For an address that would work elsewhere: why it can't be used here, with what to write in its place, and that alone.
pub(crate) fn instead(url: &str) -> Option<(String, String)> {
    let shown = without_password(url);
    let (scheme, rest) = shown.split_once("://")?;
    let (better, message) = match &*scheme.to_ascii_lowercase() {
        "http" | "git" => {
            let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
            // Its port only speaks the old protocol.
            let host = match host.rsplit_once(':') {
                Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => host,
                _ => host,
            };
            let better = format!("https://{host}{path}");
            let message = format!(
                "anybody on the way can change what comes from `{shown}`, so write `{better}`"
            );
            (better, message)
        }
        "file" => {
            let better = format!("file:///{}", rest.trim_start_matches(['/', '\\']));
            let message = format!(
                "`{shown}` leads to another computer, so write `{better}` for a folder on this one"
            );
            (better, message)
        }
        _ => return None,
    };
    is_address(&better).then_some((message, better))
}

/// Whether an address says how to sign in, as in `https://ana:secret@example.com/charts`. Some servers also take a token in
/// the place of the name. Those have 26 signs or more, with digits, and nothing of a mail address.
pub(crate) fn has_password(url: &str) -> bool {
    let (scheme, rest) = url.split_once("://").unwrap_or_default();
    let host = rest.split('/').next().unwrap_or_default();
    let is_token = |user: &str| {
        scheme == "https"
            && user.len() >= 26
            && user.contains(|c: char| c.is_ascii_digit())
            && !user.contains(['.', '%'])
    };
    host.rsplit_once('@')
        .is_some_and(|(user, _)| user.contains(':') || is_token(user))
}

/// Whether the name of a computer, with a user in front and a port behind, is nothing else to any program that gets it. A
/// name such as `-oProxyCommand=…` would be an option for `ssh`, and settings for it can put names into lines for a shell.
fn is_host(host: &str) -> bool {
    let (user, host) = match host.rsplit_once('@') {
        Some((user, host)) => (Some(user), host),
        None => (None, host),
    };
    let is_plain = |text: &str, others: &str| {
        !text.is_empty()
            && !text.starts_with('-')
            && text
                .chars()
                .all(|c| c.is_alphanumeric() || others.contains(c))
    };
    is_plain(host, "-._:[]") && user.is_none_or(|user| is_plain(user, "-._~+=:%"))
}
