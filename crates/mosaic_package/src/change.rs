//! Adding, removing and updating dependencies.
//!
//! `mosaic.toml` is written only when the packages could be found with the new text, and `mosaic.lock` after it. So
//! whoever stops this in the middle has the old state, or the new one with a lock that the next command completes.

use std::path::{Component, Path, PathBuf};

use mosaic_base::{Diagnostic, FileId, Severity};

use super::edit::{nowhere, remove, set, short};
use super::files::{self, MOST_MANIFEST};
use super::git::without_password;
use super::graph::{
    Here, MOST_FAILED, Packages, Resolver, Sources, canonical, find_package, read_remote,
};
use super::manifest::{
    Dependency, Manifest, Source, has_password, instead, is_address, read_manifest,
};
use super::names::{LIBRARY, is_module_name};
use super::process::at_once;
use super::store::same_repository;
use super::version::Version;

/// How often everything starts again because somebody else changed `mosaic.toml` in the meantime.
const MOST_TRIES: usize = 5;

/// How many names a message lists.
const MOST_SHOWN: usize = 6;

/// Where a package is that somebody wants to add.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Place {
    /// A folder, seen from the current one.
    Folder(PathBuf),
    /// A repository.
    Repository {
        /// Its address.
        url: String,
        /// `2`, `2.1` or `2.1.0`: the newest version that begins like this. Without it, the newest one.
        version: Option<String>,
    },
}

/// What is different now.
#[derive(Clone, Debug)]
pub struct Changed {
    /// The packages of the program, with everything that is wrong with them.
    pub packages: Packages,
    /// The dependencies that changed, in the order of `mosaic.toml`, and those that have a version that isn't compatible.
    pub changes: Vec<Change>,
}

/// A dependency that changed.
#[derive(Clone, PartialEq, Debug)]
pub struct Change {
    /// Its name.
    pub name: String,
    /// What it was, if it was there.
    pub before: Option<Source>,
    /// What it is, if it is still there.
    pub after: Option<Source>,
    /// The newest version, if it isn't compatible with the one that is used now.
    pub newer: Option<Version>,
}

/// Why nothing was changed.
#[derive(Clone, PartialEq, Debug)]
pub enum NotChanged {
    /// Mistakes in `mosaic.toml`, or in what it would have become.
    Mistakes(Vec<Diagnostic>),
    /// The dependency needs another name, for the reason in this sentence without a point.
    Name(String),
    /// What was asked for makes no sense, as a sentence without a point: something isn't there.
    Asked(String),
    /// Something else, as a sentence without a point.
    Because(String),
}

impl From<String> for NotChanged {
    fn from(message: String) -> Self {
        Self::Because(message)
    }
}

impl Place {
    /// Reads what somebody writes after `mosaic add`: `../charts`, `https://github.com/ana/charts`,
    /// `github.com/ana/charts` or `git@github.com:ana/charts`, the last three also with `@2.1` at the end.
    pub fn parse(argument: &str) -> Result<Self, String> {
        let argument = argument.trim();
        let folder = Path::new(argument);
        if argument.starts_with('.') || folder.is_absolute() || folder.is_dir() {
            return Ok(Self::Folder(folder.to_owned()));
        }
        let (address, version) = match argument.rsplit_once('@') {
            Some((address, version)) if Version::of_tag(version).is_some() => {
                let version = version.strip_prefix('v').unwrap_or(version);
                (address, Some(version.to_owned()))
            }
            // Other tools have `@latest` and `@^2`. In `git@a.b:c` and `https://me@a.b/c`, it stands in front of the rest.
            Some((address, version)) if address.contains('/') && !version.contains(['/', ':']) => {
                return Err(format!(
                    "`@{version}` isn't a version such as `@2`, `@2.1` or `@2.1.0`. Without one, the newest is taken"
                ));
            }
            _ => (argument, None),
        };
        // `github.com/ana/charts`, as it stands in the address bar of some browsers.
        let host = address.split('/').next().unwrap_or_default();
        let is_short = address.contains('/')
            && host.contains('.')
            && !host.contains([':', '@'])
            && !host.starts_with('-');
        let url = if is_short {
            format!("https://{address}")
        } else {
            address.to_owned()
        };
        if is_address(&url) {
            return Ok(Self::Repository { url, version });
        }
        if let Some((message, _)) = instead(&url) {
            return Err(message);
        }
        Err(format!(
            "`{}` is neither a folder nor the address of a repository, such as `https://github.com/ana/charts`",
            without_password(argument)
        ))
    }
}

impl Resolver {
    /// Adds a dependency to the package in a folder, or changes the version of one that is there. Without a name, it
    /// gets the one of the package.
    pub fn add(
        &self,
        folder: &Path,
        place: &Place,
        name: Option<&str>,
        sources: &mut dyn Sources,
    ) -> Result<Changed, NotChanged> {
        if let Some(name) = name
            && !is_module_name(name)
        {
            let message = format!("imports can't use the name `{name}`");
            return Err(NotChanged::Name(message));
        }
        let (own_name, source, written) = match place {
            Place::Folder(path) => {
                let shown = path.to_string_lossy();
                let target = find_package(path, &shown).map_err(NotChanged::Asked)?;
                let manifest = read_remote(&target).map_err(|why| cant_be_used(&shown, &why))?;
                let folder = canonical(folder).map_err(|error| error.to_string())?;
                if folder == target {
                    let message = "a package can't depend on itself".to_owned();
                    return Err(NotChanged::Asked(message));
                }
                let path = relative(&folder, &target).map_err(|why| format!("`{shown}` {why}"))?;
                let span = nowhere();
                (manifest.name, Source::Path { path, span }, String::new())
            }
            Place::Repository { url, .. } if has_password(url) => {
                let why = "it has a password in it, which would be in `mosaic.toml` for everybody to read, and a credential helper of `git` can keep it";
                return Err(NotChanged::Asked(cant_be_used(url, &why)));
            }
            Place::Repository { url, version } => {
                let cant = |why: &dyn std::fmt::Display| cant_be_used(url, why);
                let versions = self.store.versions(url).map_err(|why| cant(&why))?;
                let start = version.as_deref().unwrap_or_default();
                let found = versions.iter().rfind(|found| begins(**found, start));
                let Some(&version) = found else {
                    let last: Vec<String> = versions
                        .iter()
                        .rev()
                        .take(5)
                        .map(|version| short(*version))
                        .collect();
                    let withdrawn = self.store.withdrawn(url, |found| begins(found, start));
                    let why = if let Some(why) = withdrawn {
                        why
                    } else if last.is_empty() {
                        "it has no tags such as `v1.0.0`, which name versions".to_owned()
                    } else {
                        format!("it has no version {start}, but {}", last.join(", "))
                    };
                    return Err(NotChanged::Asked(cant(&why)));
                };
                let files = self.store.get(url, &[(version, None)]).remove(0);
                let files = files.map_err(|why| cant(&why))?;
                let manifest = read_remote(&files.folder).map_err(|why| cant(&why))?;
                let (url, span) = (url.clone(), nowhere());
                let source = Source::Git { url, version, span };
                (manifest.name, source, short(version))
            }
        };
        self.change(folder, sources, false, |text, manifest| {
            let name = self::name(manifest, name, &own_name, &source)?;
            // Only the version changes for a package that is there, and not how somebody has written its address.
            let mut source = source.clone();
            if let Source::Git { url, .. } = &mut source
                && let Ok(old) = find(manifest, &name)
                && let Source::Git { url: old, .. } = &old.source
                && same_repository(old) == same_repository(url)
            {
                url.clone_from(old);
            }
            let text = set(text, &name, &source, &written).ok_or_else(by_hand)?;
            Ok((text, vec![(name, None)]))
        })
    }

    /// Removes dependencies from the package in a folder. This doesn't need a network, and also works when what is left
    /// has mistakes.
    pub fn remove(
        &self,
        folder: &Path,
        names: &[&str],
        sources: &mut dyn Sources,
    ) -> Result<Changed, NotChanged> {
        self.change(folder, sources, false, |text, manifest| {
            let mut text = text.to_owned();
            for name in names {
                find(manifest, name)?;
                text = remove(&text, name).ok_or_else(by_hand)?;
            }
            Ok((text, Vec::new()))
        })
    }

    /// Changes dependencies to the newest version that is compatible, or to the newest of all. Without names, all that
    /// come from repositories.
    pub fn update(
        &self,
        folder: &Path,
        names: &[&str],
        newest: bool,
        sources: &mut dyn Sources,
    ) -> Result<Changed, NotChanged> {
        self.change(folder, sources, names.is_empty(), |text, manifest| {
            let mut wanted = Vec::new();
            for name in names {
                let dependency = find(manifest, name)?;
                let Source::Git { url, version, .. } = &dependency.source else {
                    let message = format!("`{name}` is a folder, which has no versions");
                    return Err(NotChanged::Asked(message));
                };
                wanted.push((&*dependency.name, url, *version));
            }
            if names.is_empty() {
                wanted.extend(manifest.dependencies.iter().filter_map(|dependency| {
                    match &dependency.source {
                        Source::Git { url, version, .. } => {
                            Some((&*dependency.name, url, *version))
                        }
                        Source::Path { .. } => None,
                    }
                }));
            }
            let mut text = text.to_owned();
            let mut changed = Vec::new();
            let found = at_once(&wanted, |(_, url, _)| self.store.versions(url));
            for ((name, url, version), found) in wanted.iter().zip(found) {
                let found = found.map_err(|why| cant_be_used(url, &why))?;
                let last = found.last().copied().unwrap_or(*version);
                let compatible = found.iter().rfind(|other| other.major == version.major);
                let best = if newest { Some(&last) } else { compatible };
                let best = best.copied().unwrap_or(*version).max(*version);
                if best > *version {
                    let source = Source::Git {
                        url: (*url).clone(),
                        version: best,
                        span: nowhere(),
                    };
                    text = set(&text, name, &source, &short(best)).ok_or_else(by_hand)?;
                }
                let newer = Some(last).filter(|last| last.major > best.major);
                if best > *version || newer.is_some() {
                    changed.push(((*name).to_owned(), newer));
                }
            }
            Ok((text, changed))
        })
    }

    /// Reads `mosaic.toml`, and writes what `edit` makes of it if the packages can be found then. `edit` also names the
    /// dependencies whose mistakes are a reason to change nothing. `ask`: ask again about tags
    /// that have moved.
    fn change(
        &self,
        folder: &Path,
        sources: &mut dyn Sources,
        ask: bool,
        mut edit: impl FnMut(&str, &Manifest) -> Result<Edited, NotChanged>,
    ) -> Result<Changed, NotChanged> {
        let place = folder.join("mosaic.toml");
        // If it is a link, what it leads to is written.
        let place = canonical(&place).unwrap_or(place);
        let read = || {
            let cant = |why: String| format!("`mosaic.toml` can't be read: {why}");
            let bytes = files::read(&place, MOST_MANIFEST).map_err(cant)?;
            let bytes = bytes.ok_or_else(|| cant("there is no such file".into()))?;
            String::from_utf8(bytes).map_err(|_| cant("it isn't UTF-8".into()))
        };
        let mut text = read()?;
        let mut alone = None;
        for _ in 0..MOST_TRIES {
            let (old, errors) = read_manifest(FileId(0), &text);
            if !errors.is_empty() {
                let file = sources.add(&place, &Here::now().show(&place), &text);
                return Err(NotChanged::Mistakes(read_manifest(file, &text).1));
            }
            let (new_text, touched) = edit(&text, &old)?;
            let mut found = self.find(folder, Some(&new_text), sources);
            let moved = if ask { found.moved() } else { Vec::new() };
            if !moved.is_empty() {
                drop(found);
                // This notes what they say. If they say nothing, what they said last is still known.
                let failed = at_once(&moved, |url| self.store.versions(url)).filter(Result::is_err);
                failed.take(MOST_FAILED).count();
                found = self.find(folder, Some(&new_text), sources);
            }
            let new = &found.packages().list[0].manifest;
            let own = |diagnostic: &&Diagnostic| {
                diagnostic.severity == Severity::Error
                    && touched.iter().any(|(name, _)| {
                        let mut dependencies = new.dependencies.iter();
                        dependencies
                            .find(|dependency| dependency.name == *name)
                            .is_some_and(|dependency| {
                                let (Source::Path { span, .. } | Source::Git { span, .. }) =
                                    &dependency.source;
                                [dependency.span, *span].contains(&diagnostic.span)
                            })
                    })
            };
            let mistakes: Vec<_> = found
                .packages()
                .diagnostics
                .iter()
                .filter(own)
                .cloned()
                .collect();
            if !mistakes.is_empty() {
                return Err(NotChanged::Mistakes(mistakes));
            }
            let changes = changes(&old, new, &touched);

            // Somebody may have changed the file while versions were fetched. Then all of this happens again, and this time
            // no other command can come in between.
            alone = alone.or_else(|| self.store.alone());
            let is_new = if new_text == text {
                read()? == text
            } else {
                files::change(&place, Some(&text), &new_text)
                    .map_err(|error| format!("`mosaic.toml` can't be written: {error}"))?
            };
            if !is_new {
                text = read()?;
                continue;
            }
            if self.save_lock {
                found.save_lock();
            }
            return Ok(Changed {
                packages: found.into_packages(),
                changes,
            });
        }
        Err("`mosaic.toml` keeps changing".to_owned().into())
    }
}

/// The new text, and the dependencies that it is about, with a newer version that isn't compatible.
type Edited = (String, Vec<(String, Option<Version>)>);

fn changes(old: &Manifest, new: &Manifest, touched: &[(String, Option<Version>)]) -> Vec<Change> {
    let mut changes = Vec::new();
    let source = |manifest: &Manifest, name: &str| {
        let mut dependencies = manifest.dependencies.iter();
        let found = dependencies.find(|dependency| dependency.name == name);
        found.map(|dependency| dependency.source.clone())
    };
    let added = new
        .dependencies
        .iter()
        .filter(|new| source(old, &new.name).is_none());
    for dependency in old.dependencies.iter().chain(added) {
        let name = &dependency.name;
        let (before, after) = (source(old, name), source(new, name));
        let newer = touched
            .iter()
            .find(|(other, _)| other == name)
            .and_then(|(_, newer)| *newer);
        let is_same = match (&before, &after) {
            (Some(before), Some(after)) => is_same(before, after),
            _ => false,
        };
        if !is_same || newer.is_some() {
            changes.push(Change {
                name: name.clone(),
                before,
                after,
                newer,
            });
        }
    }
    changes
}

fn is_same(a: &Source, b: &Source) -> bool {
    match (a, b) {
        (Source::Path { path: a, .. }, Source::Path { path: b, .. }) => a == b,
        (
            Source::Git {
                url: a, version: v, ..
            },
            Source::Git {
                url: b, version: w, ..
            },
        ) => a == b && v == w,
        _ => false,
    }
}

/// The name that a new dependency gets.
fn name(
    manifest: &Manifest,
    wanted: Option<&str>,
    own: &str,
    source: &Source,
) -> Result<String, NotChanged> {
    // The same package again: its version changes, whatever its name is.
    let same = manifest
        .dependencies
        .iter()
        .find(|old| match (&old.source, source) {
            (Source::Path { path: a, .. }, Source::Path { path: b, .. }) => a == b,
            (
                Source::Git {
                    url: a, version: v, ..
                },
                Source::Git {
                    url: b, version: w, ..
                },
            ) => v.major == w.major && same_repository(a) == same_repository(b),
            _ => false,
        });
    if let Some(same) = same
        && wanted.is_none_or(|wanted| wanted == same.name)
    {
        return Ok(same.name.clone());
    }
    let name = wanted.unwrap_or(own);
    if !is_module_name(name) {
        let message = format!(
            "the package is called `{own}`, which imports can't use, so it needs another name"
        );
        return Err(NotChanged::Name(message));
    }
    if name == LIBRARY {
        let message = format!("`{name}` is the standard library, so this one needs another name");
        return Err(NotChanged::Name(message));
    }
    if find(manifest, name).is_ok() {
        let message =
            format!("there is another dependency `{name}`, so this one needs another name");
        return Err(NotChanged::Name(message));
    }
    Ok(name.to_owned())
}

fn find<'m>(manifest: &'m Manifest, name: &str) -> Result<&'m Dependency, NotChanged> {
    let mut dependencies = manifest.dependencies.iter();
    let found = dependencies.find(|dependency| dependency.name == name);
    found.ok_or_else(|| {
        let names = manifest.dependencies.iter().map(|other| &*other.name);
        let mut message = format!("there is no dependency `{name}`");
        if let Some(better) = mosaic_base::diagnostic::closest(name, names.clone()) {
            message += &format!(", but `{better}`");
        } else {
            let known: Vec<String> = names.map(|name| format!("`{name}`")).collect();
            message += &match known.len() {
                0 => ", and also no other".to_owned(),
                1..=MOST_SHOWN => format!(", only {}", known.join(", ")),
                more => {
                    let some = known[..MOST_SHOWN].join(", ");
                    format!(", only {some} and {} more", more - MOST_SHOWN)
                }
            };
        }
        NotChanged::Asked(message)
    })
}

/// Whether a version starts with these numbers, of which there may be none.
fn begins(version: Version, start: &str) -> bool {
    let numbers = [version.major, version.minor, version.patch];
    let mut start = start
        .split('.')
        .filter(|part| !part.is_empty())
        .zip(numbers);
    start.all(|(part, number)| part.parse() == Ok(number))
}

fn cant_be_used(what: &str, why: &dyn std::fmt::Display) -> String {
    format!("`{}` can't be used: {why}", without_password(what))
}

fn by_hand() -> NotChanged {
    let message =
        "the dependencies in `mosaic.toml` are written in a way that can only be changed by hand";
    NotChanged::Because(message.into())
}

/// The way from one folder to another, as it is written in `mosaic.toml`, or why there is none.
fn relative(from: &Path, to: &Path) -> Result<String, &'static str> {
    let (from, to): (Vec<_>, Vec<_>) = (from.components().collect(), to.components().collect());
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let is_name = |part: &&Component| matches!(part, Component::Normal(_));
    if !from[common..].iter().all(|part| is_name(&part))
        || !to[common..].iter().all(|part| is_name(&part))
    {
        return Err("is on another drive, and the path of a dependency is relative to the package");
    }
    let mut parts = vec![".."; from.len() - common];
    for part in &to[common..] {
        let name = part.as_os_str().to_str();
        parts.push(name.ok_or("has a name that isn't Unicode, which `mosaic.toml` can't have")?);
    }
    Ok(parts.join("/"))
}
