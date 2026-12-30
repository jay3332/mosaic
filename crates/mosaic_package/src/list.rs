//! The list of packages, where a name leads to the address of a repository.
//!
//! It is a repository itself, and has a file for each package: `packages/charts.toml`. Whoever wants a package to be found adds one there.
//!
//! ```toml
//! about = "Line, bar and pie charts"
//! git = "https://github.com/ana/charts"
//! words = ["graph", "plot"]
//! ```
//!
//! `packages/charts.license` beside it can have the short name of its license. It isn't in the first file, because a `mosaic` from before
//! refuses a package with a key that it doesn't know, and skips other files.
//!
//! The list is only asked when somebody searches or adds a package by its name. What is in `mosaic.toml` afterwards is the address, so a
//! program doesn't depend on the list, and a change in it changes no program.
//!
//! A list can also be made of [files on any server](super::site), which have the packages as well.

use std::collections::HashMap;
use std::path::{self, Path, PathBuf};
use std::time::Duration;
use std::{env, fs, io};

use mosaic_base::FileId;
use mosaic_base::diagnostic::closest;

use crate::files::{age, replace};
use crate::git::{Clone, head};
use crate::manifest::{has_password, is_address};
use crate::names::{is_package_name, looks_of};
use crate::problem::Problem;
use crate::sha256;
use crate::site::{self, Newest};
use crate::store::{Store, Work, folder_name, same_repository};
use crate::toml::{self, Value};
use crate::tree::check_name;
use crate::version::Version;
use crate::web::{Host, LOOK};

type Get<T> = Result<T, Problem>;

/// Where the list is unless `MOSAIC_PACKAGES` names another one.
const USUAL: &str = "https://github.com/jay3332/mosaic-packages";
/// The folder with the files, in a list that is a repository.
const FOLDER: &str = "packages";
/// How long nobody asks for a newer one.
const MOMENT: Duration = Duration::from_secs(10 * 60);
/// How long to wait for somebody who sweeps the cache.
const LONGEST_WAIT: Duration = Duration::from_secs(60);
/// The endings of the files of a package.
const ENDINGS: [&str; 2] = [".toml", ".license"];
/// The most bytes in the file of a package.
const MOST_BYTES: u64 = 16 << 10;
/// The most letters in what a package says about itself.
const LONGEST_ABOUT: usize = 200;
/// The same for its license.
const LONGEST_LICENSE: usize = 60;

/// A package that can be found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Listed {
    /// Its name, which is that of its file.
    pub name: String,
    /// What it is for, in a sentence.
    pub about: String,
    /// The address of its repository.
    pub git: String,
    /// Other words that somebody may look for.
    pub words: Vec<String>,
    /// Its license, by the short name that SPDX has for it, such as `MIT OR Apache-2.0`. Nothing if the list doesn't say it.
    pub license: Option<String>,
    /// The newest version that can be chosen, if the list knows it.
    pub version: Option<Version>,
    /// Versions that nobody should choose any more, and why.
    pub withdrawn: Vec<(Version, String)>,
}

/// All packages that can be found.
#[derive(Clone, Default, Debug)]
pub struct List {
    /// By name.
    pub packages: Vec<Listed>,
    /// What is wrong in it: the name of a file, and a sentence without a point. Such packages can't be found, except for those that are
    /// too much like another one.
    pub mistakes: Vec<(String, String)>,
}

/// Where the list is: `$MOSAIC_PACKAGES`, the address of a server or a repository, or a folder, or the one that everybody has.
pub fn default_list() -> String {
    other_list().unwrap_or_else(|| USUAL.to_owned())
}

fn other_list() -> Option<String> {
    let other = env::var("MOSAIC_PACKAGES").ok();
    other.filter(|place| !place.is_empty())
}

/// The same for [`Store::files`]: only a list that can have the files of versions, too.
pub fn default_files() -> Option<String> {
    let place = other_list()?;
    if Host::server(&place).is_some() {
        return Some(place).filter(|place| place != USUAL);
    }
    let folder = path::absolute(place).ok()?;
    let is_served = site::is_served(&folder);
    is_served.then(|| folder.to_string_lossy().into_owned())
}

impl List {
    /// Reads the files of a folder, or those in its `packages`. One with the files for a server is a list as well.
    ///
    /// # Errors
    /// When the folder can't be read.
    pub fn read(folder: &Path) -> Get<Self> {
        if site::is_served(folder) {
            return site::list_in(folder);
        }
        let inner = folder.join(FOLDER);
        let folder = if inner.is_dir() { &*inner } else { folder };
        let cant = |error| Problem::cache(folder, &error);
        let mut list = Self::default();
        for entry in fs::read_dir(folder).map_err(cant)? {
            let place = entry.map_err(cant)?.path();
            if place.extension().is_none_or(|ending| ending != "toml") {
                continue;
            }
            let name = place.file_stem().unwrap_or_default().to_string_lossy();
            match read(&name, &place) {
                Ok(mut package) => {
                    match read_license(&place.with_extension("license")) {
                        Ok(license) => package.license = license,
                        Err(why) => list.mistakes.push((format!("{name}.license"), why)),
                    }
                    list.packages.push(package);
                }
                Err(why) => list.mistakes.push((format!("{name}.toml"), why)),
            }
        }
        list.packages.sort_by(|a, b| a.name.cmp(&b.name));
        list.compare();
        list.mistakes.sort();
        Ok(list)
    }

    /// Looks for packages that people could take for one another, and for repositories that are there twice.
    fn compare(&mut self) {
        let mut looks: HashMap<String, Vec<&str>> = HashMap::new();
        let mut places: HashMap<String, Vec<&str>> = HashMap::new();
        for Listed { name, git, .. } in &self.packages {
            looks.entry(looks_of(name)).or_default().push(name);
            places.entry(same_repository(git)).or_default().push(name);
        }
        let mut mistakes = Vec::new();
        for (groups, why) in [(looks, LOOKS_LIKE), (places, SAME_PLACE)] {
            for names in groups.values().filter(|names| names.len() > 1) {
                for name in names {
                    let other = names.iter().find(|other| *other != name);
                    let other = other.copied().unwrap_or_default();
                    mistakes.push((format!("{name}.toml"), format!("{why} `{other}`")));
                }
            }
        }
        self.mistakes.extend(mistakes);
    }

    /// The package with a name.
    pub fn get(&self, name: &str) -> Option<&Listed> {
        self.packages.iter().find(|package| package.name == name)
    }

    /// The name that is nearly this one.
    pub fn closest(&self, name: &str) -> Option<&str> {
        closest(name, self.packages.iter().map(|package| &*package.name))
    }

    /// Those that have all of the words in their name, their words or what they say, the best ones first. All without a word.
    pub fn search(&self, words: &[String]) -> Vec<&Listed> {
        let words: Vec<String> = words
            .iter()
            .flat_map(|word| word.split_whitespace())
            .map(str::to_lowercase)
            .collect();
        let mut found: Vec<(u32, &Listed)> = self
            .packages
            .iter()
            .filter_map(|package| Some((package.rank(&words)?, package)))
            .collect();
        // Those that are as good stay in the order of their names.
        found.sort_by_key(|(rank, _)| *rank);
        found.into_iter().map(|(_, package)| package).collect()
    }
}

impl Listed {
    /// How far away it is from what somebody looks for. Nothing if one of the words isn't there.
    fn rank(&self, words: &[String]) -> Option<u32> {
        let about = self.about.to_lowercase();
        let others: Vec<String> = self.words.iter().map(|word| word.to_lowercase()).collect();
        let rank = |word: &String| {
            Some(match word {
                word if self.name == *word => 0,
                word if others.contains(word) => 1,
                word if self.name.starts_with(&**word) => 2,
                word if self.name.contains(&**word) => 3,
                word if others.iter().any(|other| other.starts_with(&**word)) => 4,
                // The begin of a word, so that "art" doesn't find charts.
                word if about
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|other| other.starts_with(&**word)) =>
                {
                    5
                }
                _ => return None,
            })
        };
        words.iter().map(rank).sum()
    }
}

/// What is wrong with two packages, before the name of the other one.
const LOOKS_LIKE: &str = "without `_`, and with `0` as `o` and `1` as `l`, its name is the one of";
const SAME_PLACE: &str = "it has the same repository as";

/// Whether a package can say this about itself, or else why not.
pub(crate) fn is_listed(about: &str) -> Result<(), String> {
    if about.is_empty() || about.chars().count() > LONGEST_ABOUT {
        return Err(format!("`about` has 1 to {LONGEST_ABOUT} letters"));
    }
    if about.contains(char::is_control) {
        return Err("`about` is a single line".into());
    }
    Ok(())
}

/// Whether this can be the short name of a license.
pub(crate) fn is_license(text: &str) -> bool {
    let is_known = |byte: u8| byte.is_ascii_alphanumeric() || b" .-+()".contains(&byte);
    (1..=LONGEST_LICENSE).contains(&text.len()) && text.trim() == text && text.bytes().all(is_known)
}

/// Reads the file with the license of a package, if there is one.
fn read_license(place: &Path) -> Result<Option<String>, String> {
    let is_file = match fs::symlink_metadata(place) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        about => about.is_ok_and(|about| about.is_file() && about.len() <= MOST_BYTES),
    };
    let text = is_file.then(|| fs::read_to_string(place).ok()).flatten();
    let license = text.map(|text| text.trim().to_owned());
    let license = license.filter(|license| is_license(license));
    let wrong = "it has a short name such as `MIT` or `MIT OR Apache-2.0`, and nothing else";
    license.map(Some).ok_or_else(|| wrong.to_owned())
}

/// Reads the file of a package, or says what is wrong with it.
fn read(name: &str, place: &Path) -> Result<Listed, String> {
    if !is_package_name(name) {
        return Err(
            "a name has lower-case letters, digits and `_`, and starts with a letter".into(),
        );
    }
    // It is the name of a folder on servers and mirrors.
    check_name(name).map_err(|_| "the name is the one of a device on Windows")?;
    let size = fs::symlink_metadata(place).map_err(|error| error.to_string())?;
    if !size.is_file() || size.len() > MOST_BYTES {
        return Err(format!(
            "it isn't a file of at most {} kB",
            MOST_BYTES >> 10
        ));
    }
    let text = fs::read_to_string(place).map_err(|error| error.to_string())?;
    let (table, mistakes) = toml::read(FileId(0), &text);
    if let Some(mistake) = mistakes.first() {
        return Err(mistake.message.clone());
    }
    let text = |key: &str| {
        let value = table.get(key).and_then(Value::as_str);
        value.ok_or_else(|| format!("`{key}` is missing, or isn't a text"))
    };
    let (about, git) = (text("about")?.trim(), text("git")?);
    is_listed(about)?;
    if !is_address(git) || has_password(git) {
        return Err("`git` isn't the address of a repository that everybody can read".into());
    }
    let mut words = Vec::new();
    if let Some(all) = table.get("words") {
        let wrong = || "`words` is a list of texts".to_owned();
        for word in all.as_array().ok_or_else(wrong)? {
            words.push(word.as_str().ok_or_else(wrong)?.to_owned());
        }
    }
    let mut withdrawn = Vec::new();
    if let Some(all) = table.get("withdrawn") {
        let wrong = || {
            let example = "`withdrawn` has a reason for each version: `\"2.0.1\" = \"loses data\"`";
            example.to_owned()
        };
        for entry in &all.as_table().ok_or_else(wrong)?.entries {
            let version = Version::parse(&entry.key).ok_or_else(wrong)?;
            let why = entry.value.as_str().ok_or_else(wrong)?.trim();
            is_listed(why).map_err(|_| wrong())?;
            withdrawn.push((version, why.to_owned()));
        }
    }
    let known = ["about", "git", "words", "withdrawn"];
    let mut entries = table.entries.iter();
    if let Some(entry) = entries.find(|entry| !known.contains(&&*entry.key)) {
        return Err(format!("`{}` has no meaning here", entry.key));
    }
    Ok(Listed {
        name: name.to_owned(),
        about: about.to_owned(),
        git: git.to_owned(),
        words,
        license: None,
        version: None,
        withdrawn,
    })
}

impl Store {
    /// The list at a place: a folder, or the address of a server or a repository. Without a network it is the last one that was there.
    pub fn list(&self, place: &str) -> Get<List> {
        if is_address(place) || Host::server(place).is_some() {
            List::read(&self.list_folder(place, false)?)
        } else {
            List::read(Path::new(place))
        }
    }

    /// The folder in the cache with the newest state of a list. `now`: also if somebody has asked a moment ago.
    pub(crate) fn list_folder(&self, url: &str, now: bool) -> Get<PathBuf> {
        if self.cache.as_os_str().is_empty() {
            return Err(Problem::NoPlace);
        }
        let all = self.cache.join("lists").join(folder_name(url));
        let note = all.join("newest");
        let last = fs::read_to_string(&note).ok();
        let last = last.map(|commit| all.join(commit.trim()));
        let last = last.filter(|folder| folder.parent() == Some(&*all) && folder.is_dir());
        if let Some(last) = &last
            && (self.offline || !now && age(&note).is_some_and(|age| age <= MOMENT))
        {
            return Ok(last.clone());
        }
        if self.offline {
            return Err(Problem::Offline);
        }
        match (self.fetch_list(url, &all, &note), last) {
            (Err(_), Some(last)) => Ok(last),
            (fetched, _) => fetched,
        }
    }

    fn fetch_list(&self, url: &str, all: &Path, note: &Path) -> Get<PathBuf> {
        let host = Host::server(url).filter(|_| url != USUAL);
        let why = match host.as_ref().map(Newest::fetch) {
            Some(Ok(Some(new))) => return self.keep_served(&new, all, note),
            // Many servers for repositories answer such a question with a page.
            Some(Err(why)) => why,
            Some(Ok(None)) => {
                let state = site::STATE;
                Problem::Files(format!(
                    "it has no `{state}`, and isn't a repository. {LOOK}"
                ))
            }
            None => return self.fetch_commit(url, all, note),
        };
        if !is_address(url) {
            return Err(why);
        }
        self.fetch_commit(url, all, note).map_err(|_| why)
    }

    fn keep_served(&self, new: &Newest, all: &Path, note: &Path) -> Get<PathBuf> {
        let name = format!("files-{}", &sha256::hex(&new.state)[..32]);
        if !all.join(&name).is_dir() {
            let work = Work::new(&self.cache, LONGEST_WAIT)?;
            let folder = work.folder().join("files");
            let write = || {
                fs::create_dir_all(&folder)?;
                fs::write(folder.join(site::STATE), &new.state)?;
                fs::write(folder.join(site::LIST), &new.list)
            };
            write().map_err(|error| Problem::cache(&folder, &error))?;
            keep(&folder, all, &name)?;
        }
        let _ = replace(note, name.as_bytes());
        Ok(all.join(name))
    }

    fn fetch_commit(&self, url: &str, all: &Path, note: &Path) -> Get<PathBuf> {
        let commit = head(url)?;
        let folder = all.join(&commit);
        if !folder.is_dir() {
            let work = Work::new(&self.cache, LONGEST_WAIT)?;
            let clone = Clone::new(work.folder().join("clone"), url, &commit)?;
            clone.fetch_commits(&[&commit])?;
            let mut files = clone.list(&commit)?.files;
            files.retain(|file| {
                let name = file.path.strip_prefix(FOLDER);
                let name = name.and_then(|name| name.strip_prefix('/'));
                let is_known = |name: &str| ENDINGS.iter().any(|ending| name.ends_with(ending));
                file.size <= MOST_BYTES && name.is_some_and(is_known)
            });
            let new = work.folder().join("files");
            clone.write(files, &new)?;
            keep(&new, all, &commit)?;
        }
        // If this fails, it is only asked for again.
        let _ = replace(note, commit.as_bytes());
        Ok(folder)
    }
}

/// Moves a new state of a list to its place, and removes those from before.
fn keep(new: &Path, all: &Path, name: &str) -> Get<()> {
    let folder = all.join(name);
    fs::create_dir_all(all).map_err(|error| Problem::cache(all, &error))?;
    // Somebody else may have been faster.
    if let Err(error) = fs::rename(new, &folder)
        && !folder.is_dir()
    {
        return Err(Problem::cache(&folder, &error));
    }
    for old in fs::read_dir(all).into_iter().flatten().flatten() {
        if old.path() != folder && old.path().is_dir() {
            let _ = fs::remove_dir_all(old.path());
        }
    }
    Ok(())
}
