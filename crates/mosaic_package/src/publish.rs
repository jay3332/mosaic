//! Writing the [files of a list](super::site) from the list that people write.
//!
//! [`Job::run`] visits each repository in the list, and adds the versions that the files don't have yet. What is there stays as it is, byte
//! for byte: an archive is never written again, and a line about a version only gets why it was withdrawn. A tag that has moved changes
//! nothing.
//!
//! The list and the repositories are written by strangers. Nothing of them runs here: `git` only fetches, and a package is only checked, by
//! another process that may take some time and memory and no more.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};
use std::{fs, io};

use mosaic_base::json::Json;

use super::archive::{self, Archive, pack};
use super::files::{self, replace};
use super::git::Tags;
use super::graph::{canonical, find_package, read_remote};
use super::list::{List, Listed};
use super::manifest::Source;
use super::names::looks_of;
use super::process::{self, Limits, at_once};
use super::site::{
    LIST, MOST_JSON, Release, Releases, STATE, State, VERSIONS, archive_path, hash_of, read_list,
    write_list,
};
use super::store::{Store, Work, hold, same_repository};
use super::toml::quote;
use super::tree::{brief, show};
use super::{Moved, Problem, Version};

type Get<T> = Result<T, Problem>;

/// How many new versions of a package are looked at in one run, the newest ones first. A repository can have a million tags.
const MOST_NEW: usize = 50;
/// How long a package may be checked.
const LONGEST_CHECK: Duration = Duration::from_secs(10 * 60);
const MOST_MEMORY: u64 = 2 << 30;
/// The most that a check can say.
const MOST_SAID: u64 = 16 << 20;
/// How long to wait for somebody who sweeps the cache.
const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// What is to be done.
pub struct Job<'a> {
    /// The folder with the list that people write, as [`List::read`] reads it.
    pub list: &'a Path,
    /// The folder with the files for a server. It may be empty.
    pub files: &'a Path,
    /// Where repositories are fetched to.
    pub cache: &'a Path,
    /// The day, as it is written in the files: `2026-05-15`.
    pub day: &'a str,
    /// Also visit repositories that aren't at an `https://` address. With the keys and folders of this computer, a list could make
    /// something public that isn't.
    pub others: bool,
    /// Checks a version as a program sees it that depends on it, or says what is wrong.
    pub check: &'a (dyn Fn(&Listed, Version) -> Result<(), String> + Sync),
}

/// What is different now.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Published {
    /// The number of the new state, if anything is different.
    pub number: Option<i64>,
    /// New versions.
    pub added: Vec<(String, Version)>,
    /// Versions that nobody should choose any more.
    pub withdrawn: Vec<(String, Version)>,
    /// What their authors have to know: the package, perhaps the version, and a sentence without a point.
    pub told: Vec<(String, Option<Version>, String)>,
    /// What is wrong with the list: a file, and a sentence without a point.
    pub mistakes: Vec<(String, String)>,
}

/// A package while it is visited.
struct Visited {
    /// What `versions.json` says now, and what it said before, if it was there.
    releases: Releases,
    before: Option<String>,
    published: Published,
}

impl Job<'_> {
    /// Does it.
    ///
    /// # Errors
    /// When the list can't be read, the files are not as this writes them, or can't be written. What is wrong with a single package is no
    /// reason to leave out the others.
    pub fn run(&self) -> Get<Published> {
        let list = List::read(self.list)?;
        for folder in [self.cache, self.files] {
            fs::create_dir_all(folder).map_err(|error| Problem::cache(folder, &error))?;
        }
        let _alone = hold(&self.cache.join("publish"), LONGEST_WAIT)?;

        let state = match self.read(STATE)? {
            Some(text) => State::read(text.as_bytes()).map_err(|why| self.wrong(STATE, &why))?,
            None => State::default(),
        };
        let old_list = self.read(LIST)?;
        let known = match &old_list {
            Some(text) => read_list(text.as_bytes()).map_err(|why| self.wrong(LIST, &why))?,
            None => Vec::new(),
        };
        // A line that this doesn't understand would be lost.
        if old_list
            .as_ref()
            .is_some_and(|text| write_list(&known) != *text)
        {
            return Err(self.wrong(LIST, "it isn't as this command writes it"));
        }

        let mut published = Published {
            mistakes: list.mistakes.clone(),
            ..Published::default()
        };
        let mut open = Vec::new();
        for package in &list.packages {
            let name = &package.name;
            match self.why_not(package, &list, &known) {
                Some(why) => published.told.push((name.clone(), None, why)),
                None => open.push((package, self.releases(name)?)),
            }
        }
        // Those that others may need.
        let there: HashMap<String, &str> = known
            .iter()
            .chain(open.iter().map(|(package, _)| *package))
            .map(|package| (same_repository(&package.git), &*package.name))
            .collect();
        let visited: Vec<Get<Visited>> =
            at_once(&open, |(package, old)| self.visit(package, old, &there)).collect();

        // From here on, whoever is stopped leaves archives and lines that no state names yet, and the next one goes on with them.
        let known = known.iter().cloned();
        let mut packages: BTreeMap<String, Listed> = known
            .map(|package| (package.name.clone(), package))
            .collect();
        let mut new_state = State {
            day: self.day.to_owned(),
            ..state.clone()
        };
        for ((package, _), visited) in open.iter().zip(visited) {
            let Visited {
                releases,
                before,
                published: own,
            } = visited?;
            published.added.extend(own.added);
            published.withdrawn.extend(own.withdrawn);
            published.told.extend(own.told);
            if releases.versions.is_empty() {
                continue;
            }
            let text = releases.write();
            if before.as_ref() != Some(&text) {
                self.write(&format!("{}/{VERSIONS}", package.name), &text)?;
            }
            let hash = hash_of(text.as_bytes());
            new_state.packages.insert(package.name.clone(), hash);
            let package = Listed {
                git: releases.git.clone(),
                version: releases.offered().last(),
                withdrawn: Vec::new(),
                ..Listed::clone(package)
            };
            packages.insert(package.name.clone(), package);
        }
        let packages: Vec<Listed> = packages.into_values().collect();
        let text = write_list(&packages);
        if old_list.as_ref() != Some(&text) {
            self.write(LIST, &text)?;
        }
        new_state.list = hash_of(text.as_bytes());
        if new_state.list != state.list || new_state.packages != state.packages {
            new_state.number += 1;
            self.write(STATE, &new_state.write())?;
            published.number = Some(new_state.number);
        }
        Ok(published)
    }

    /// Why a package isn't visited.
    fn why_not(&self, package: &Listed, list: &List, known: &[Listed]) -> Option<String> {
        let Listed { name, git, .. } = package;
        if !self.others && !git.starts_with("https://") {
            return Some("only repositories at an `https://` address are visited".into());
        }
        // Who was there first keeps the name and the repository.
        let mut others = known.iter().filter(|one| one.name != *name);
        let looks = looks_of(name);
        let repository = same_repository(git);
        if let Some(other) = others.clone().find(|one| looks_of(&one.name) == looks) {
            return Some(format!(
                "its name looks like `{}`, which is taken",
                other.name
            ));
        }
        if let Some(other) = others.find(|one| same_repository(&one.git) == repository) {
            return Some(format!("its repository is the one of `{}`", other.name));
        }
        // Of two new ones, nobody knows which one is meant. The list has told that already.
        let file = format!("{name}.toml");
        let is_wrong = list.mistakes.iter().any(|(wrong, _)| *wrong == file);
        let is_new = known.iter().all(|one| one.name != *name);
        (is_wrong && is_new).then(|| "it has to wait until its file is right".into())
    }

    /// Looks for new versions of a package, and writes their archives.
    fn visit(
        &self,
        package: &Listed,
        old: &Option<(String, Releases)>,
        there: &HashMap<String, &str>,
    ) -> Get<Visited> {
        let mut published = Published::default();
        let mut tell = |version, why: String| {
            let why = brief(&why);
            published.told.push((package.name.clone(), version, why));
        };
        let mut releases = match old {
            Some((_, releases)) => releases.clone(),
            None => Releases {
                name: package.name.clone(),
                git: package.git.clone(),
                since: 0,
                versions: Vec::new(),
            },
        };
        for release in &releases.versions {
            let place = self
                .files
                .join(archive_path(&package.name, release.version));
            let is_there = fs::metadata(&place).is_ok_and(|about| about.len() == release.size);
            if !is_there {
                let why = "its archive isn't there any more, or has another size".to_owned();
                tell(Some(release.version), why);
            }
        }
        let is_same = same_repository(&releases.git) == same_repository(&package.git);
        // Nobody gets the code of another person with `mosaic update`.
        let least = match releases.versions.first() {
            Some(newest) if !is_same => newest.version.major.saturating_add(1),
            _ => releases.since,
        };
        match Tags::of(&package.git) {
            Err(why) => tell(None, format!("its repository can't be asked: {why}")),
            Ok(tags) => {
                for release in releases.versions.iter().filter(|_| is_same) {
                    if let Some(Moved::To(_)) = tags.moved(release.version, &release.commit) {
                        let why =
                            "its tag names another commit now, and the version stays as it was";
                        tell(Some(release.version), why.to_owned());
                    }
                }
                let new = tags.versions.iter().rev().copied();
                let new = new
                    .filter(|version| version.major >= least && releases.get(*version).is_none());
                let new: Vec<Version> = new.take(MOST_NEW).collect();
                let mut added = Vec::new();
                for version in new {
                    match self.release(package, version, &tags, there) {
                        Ok(release) => added.push(release),
                        // Nothing can be written there, so it isn't the fault of the package.
                        Err(why @ Problem::Cache(..)) => return Err(why),
                        Err(why) => tell(Some(version), why.to_string()),
                    }
                }
                if !added.is_empty() {
                    releases.git.clone_from(&package.git);
                    releases.since = least;
                }
                releases.versions.extend(added.iter().cloned());
                let names = added.iter().rev();
                let names = names.map(|one| (package.name.clone(), one.version));
                published.added.extend(names);
            }
        }
        for (version, _) in &package.withdrawn {
            if releases.get(*version).is_none() {
                tell(
                    Some(*version),
                    "it is withdrawn, but isn't there".to_owned(),
                );
            }
        }
        releases
            .versions
            .sort_by_key(|one| std::cmp::Reverse(one.version));
        for release in &mut releases.versions {
            let mut reasons = package.withdrawn.iter();
            let reason = reasons.find(|(version, _)| *version == release.version);
            let reason = reason.map(|(_, why)| why.clone());
            if reason.is_some() && release.withdrawn != reason {
                published
                    .withdrawn
                    .push((package.name.clone(), release.version));
            }
            release.withdrawn = reason;
        }
        Ok(Visited {
            releases,
            before: old.as_ref().map(|(text, _)| text.clone()),
            published,
        })
    }

    /// Fetches a version, checks it and writes its archive.
    fn release(
        &self,
        package: &Listed,
        version: Version,
        tags: &Tags,
        there: &HashMap<String, &str>,
    ) -> Get<Release> {
        let (tag, _) = tags.find(version)?;
        let store = Store {
            cache: self.cache.to_owned(),
            offline: false,
            files: None,
        };
        let files = store.get(&package.git, &[(version, None)]).remove(0)?;
        let refuse = |why: String| Problem::Refused(why);
        let manifest = read_remote(&files.folder).map_err(refuse)?;
        if manifest.name != package.name {
            let why = format!("its `mosaic.toml` calls it {}", show(&manifest.name));
            return Err(Problem::Refused(why));
        }
        if manifest.version != version {
            let why = format!("its `mosaic.toml` has the version {}", manifest.version);
            return Err(Problem::Refused(why));
        }
        let needs = needs(&files.folder, there).map_err(refuse)?;
        (self.check)(package, version).map_err(refuse)?;

        let cant = |error: io::Error| Problem::cache(&files.folder, &error);
        let bytes = pack(&files.folder).map_err(cant)?;
        // Whoever fetches it does the same, so it has to be right before anybody can.
        let archive = Archive::read(&bytes).map_err(refuse)?;
        if archive.hash() != files.hash || bytes.len() as u64 > archive::MOST {
            return Err(Problem::Refused("its files can't be packed".into()));
        }
        let place = self.files.join(archive_path(&package.name, version));
        // Somebody may have been stopped right after this one.
        if fs::read(&place).ok().as_ref() != Some(&bytes) {
            self.write_bytes(&place, &bytes)?;
        }
        Ok(Release {
            version,
            hash: files.hash,
            size: bytes.len() as u64,
            archive: hash_of(&bytes),
            needs,
            tag: tag.to_owned(),
            commit: files.commit,
            day: self.day.to_owned(),
            withdrawn: None,
        })
    }

    /// `versions.json` of a package, as text and what it means.
    fn releases(&self, name: &str) -> Get<Option<(String, Releases)>> {
        let path = format!("{name}/{VERSIONS}");
        let Some(text) = self.read(&path)? else {
            return Ok(None);
        };
        let releases = Releases::read(text.as_bytes(), name);
        let releases = releases.map_err(|why| self.wrong(&path, &why))?;
        if releases.write() != text {
            return Err(self.wrong(&path, "it isn't as this command writes it"));
        }
        Ok(Some((text, releases)))
    }

    fn read(&self, path: &str) -> Get<Option<String>> {
        let bytes = files::read(&self.files.join(path), MOST_JSON);
        let bytes = bytes.map_err(|why| self.wrong(path, &why))?;
        let text = bytes.map(String::from_utf8).transpose();
        text.map_err(|_| self.wrong(path, "it isn't UTF-8"))
    }

    fn write(&self, path: &str, text: &str) -> Get<()> {
        self.write_bytes(&self.files.join(path), text.as_bytes())
    }

    fn write_bytes(&self, place: &Path, bytes: &[u8]) -> Get<()> {
        let folder = place.parent().unwrap_or(self.files);
        let written = fs::create_dir_all(folder).and_then(|()| replace(place, bytes));
        written.map_err(|error| Problem::cache(place, &error))
    }

    fn wrong(&self, path: &str, why: &str) -> Problem {
        Problem::Cache(self.files.join(path), why.to_owned())
    }
}

/// The packages of the list that a version needs, also those that packages in folders of it need. What isn't in the list could be gone
/// tomorrow, and then nobody could build with this one.
fn needs(root: &Path, there: &HashMap<String, &str>) -> Result<Vec<(String, Version)>, String> {
    let root = &canonical(root).map_err(|error| error.to_string())?;
    let mut needs = BTreeSet::new();
    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
    let mut open = vec![root.clone()];
    while let Some(folder) = open.pop() {
        if !seen.insert(folder.clone()) {
            continue;
        }
        for dependency in read_remote(&folder)?.dependencies {
            match dependency.source {
                Source::Path { path, .. } => {
                    let inner = find_package(&folder.join(&path), &path)?;
                    if !inner.starts_with(root) {
                        return Err(format!("its path {} leads out of it", show(&path)));
                    }
                    open.push(inner);
                }
                Source::Git { url, version, .. } => {
                    let Some(name) = there.get(&same_repository(&url)) else {
                        let name = show(&dependency.name);
                        return Err(format!("it needs {name}, which isn't in the list"));
                    };
                    needs.insert(((*name).to_owned(), version));
                }
            }
        }
    }
    Ok(needs.into_iter().collect())
}

/// Checks a version with `mosaic check`, in a program that only depends on it. `mosaic` is the path of the command.
///
/// # Errors
/// What is wrong, as a sentence without a point.
pub fn check(
    mosaic: &Path,
    cache: &Path,
    package: &Listed,
    version: Version,
) -> Result<(), String> {
    let work = Work::new(cache, LONGEST_WAIT).map_err(|why| why.to_string())?;
    let folder = work.folder();
    let manifest = format!(
        "name = \"program\"\nversion = \"1.0.0\"\n\n[dependencies]\n{} = {{ git = {}, version = \"{version}\" }}\n",
        package.name,
        quote(&package.git)
    );
    let write = || {
        fs::create_dir_all(folder.join("src"))?;
        fs::write(folder.join("src/main.mos"), "")?;
        fs::write(folder.join("mosaic.toml"), manifest)
    };
    write().map_err(|error| format!("nothing can be written for its check: {error}"))?;
    let mut command = Command::new(mosaic);
    command.arg("check").arg(folder).arg("--json");
    command.stdin(Stdio::null());
    // From the repository, as it was fetched, and not from a list that may have an older one.
    command
        .env("MOSAIC_CACHE", cache)
        .env("MOSAIC_PACKAGES", "");
    let limits = Limits {
        time: LONGEST_CHECK,
        memory: MOST_MEMORY,
        folder: None,
    };
    let ended = process::run(&mut command, &limits, MOST_SAID);
    let ended = ended.map_err(|why| match why {
        Problem::Refused(why) => format!("its check is stopped: {why}"),
        why => format!("it can't be checked: {why}"),
    })?;
    if ended.is_success {
        return Ok(());
    }
    let json = Json::parse(&String::from_utf8_lossy(&ended.output)).unwrap_or_default();
    let all = json.get("diagnostics").and_then(Json::as_arr);
    let is_error = |one: &&Json| one.get("severity").and_then(Json::as_str) == Some("error");
    let Some(first) = all.unwrap_or_default().iter().find(is_error) else {
        let why = json.get("error").and_then(Json::as_str);
        let why = why.unwrap_or("it ends without an answer");
        return Err(format!("`mosaic check` fails: {why}"));
    };
    let text = |name| first.get(name).and_then(Json::as_str).unwrap_or_default();
    let line = first.get("line").and_then(Json::as_i64).unwrap_or_default();
    // The folder of the cache is of no use for its author.
    let file = text("file").replace('\\', "/");
    let file = file
        .rsplit_once(&format!("/{version}-"))
        .map_or(&*file, |(_, rest)| {
            rest.split_once('/').map_or(rest, |(_, path)| path)
        });
    Err(format!(
        "`mosaic check` finds in {file}:{line}: {}",
        text("message")
    ))
}

/// The day of a moment in UTC: `2026-05-15`.
pub fn day_of(time: SystemTime) -> String {
    let seconds = time.duration_since(SystemTime::UNIX_EPOCH);
    let days = seconds.map_or(0, |seconds| seconds.as_secs() / 86_400);
    // Years begin in March here, so the day that isn't always there is the last one. 400 years have 146,097 days.
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = era * 400 + year + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}
