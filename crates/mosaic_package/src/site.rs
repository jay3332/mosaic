//! The files of a list as any server can have them, so that nobody needs a repository to find a package or to get one.
//!
//! ```text
//! state.json              a number that grows with each change, and the hash of every other JSON file
//! list.json               for each package its name, what it says about itself, its repository and its newest version
//! charts/versions.json    for each version where it comes from, the hash of its files, and the size and hash of its archive
//! charts/2.1.0.tar.gz     its files
//! ```
//!
//! [`publish`](super::publish) writes them. Here is their form, and how a build gets a version from them. The address of a repository in
//! `mosaic.toml` leads to the package in the list that comes from there, so the same files are used as from the repository, with the same
//! commit and hash in `mosaic.lock`.

use std::collections::BTreeMap;
use std::path::Path;

use mosaic_base::json::Json;
use mosaic_base::obj;

use super::Problem;
use super::archive::{self, Archive};
use super::files;
use super::git::is_object_name;
use super::list::{List, Listed, is_license, is_listed};
use super::manifest::{has_password, is_address};
use super::names::is_package_name;
use super::sha256;
use super::store::{Store, same_repository};
use super::version::Version;
use super::web::{Host, LATER};

type Get<T> = Result<T, Problem>;

/// The names of the files.
pub(crate) const STATE: &str = "state.json";
pub(crate) const LIST: &str = "list.json";
pub(crate) const VERSIONS: &str = "versions.json";

/// How the files are written. A larger number is for whoever knows more.
const FORMAT: i64 = 1;
/// The most bytes of a JSON file: enough for some fifty thousand packages.
pub(crate) const MOST_JSON: u64 = 16 << 20;
const NEWER: &str = "it is for a newer `mosaic`";
/// More fields than any object here has. Finding one that is there twice takes long in an object with a million.
const MOST_FIELDS: usize = 32;

/// `state.json`.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub(crate) struct State {
    pub number: i64,
    pub day: String,
    /// The hash of `list.json`.
    pub list: String,
    /// The hash of `versions.json` of each package.
    pub packages: BTreeMap<String, String>,
}

/// `versions.json` of a package.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Releases {
    pub name: String,
    /// The repository that new versions come from.
    pub git: String,
    /// Which first number they have at least. More than 0 after the name was given to somebody else, whose versions `mosaic update` must
    /// not choose by itself.
    pub since: u32,
    /// The newest one first, so that a new version changes no line that is there.
    pub versions: Vec<Release>,
}

/// A version in `versions.json`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Release {
    pub version: Version,
    /// The hash of its files, as in `mosaic.lock`.
    pub hash: String,
    /// The size of its archive, and the hash of that.
    pub size: u64,
    pub archive: String,
    /// The packages of the list that it needs.
    pub needs: Vec<(String, Version)>,
    pub tag: String,
    pub commit: String,
    /// When it came into the list.
    pub day: String,
    /// Why nobody should choose it any more.
    pub withdrawn: Option<String>,
}

/// The hash of a file, as it is written.
pub(crate) fn hash_of(bytes: &[u8]) -> String {
    format!("sha256:{}", sha256::hex(bytes))
}

fn is_hash(text: &str) -> bool {
    text.strip_prefix("sha256:").is_some_and(|digits| {
        let is_digit = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        digits.len() == 64 && digits.bytes().all(is_digit)
    })
}

/// The path of the archive of a version.
pub(crate) fn archive_path(name: &str, version: Version) -> String {
    format!("{name}/{version}.tar.gz")
}

// Writing.

/// An object whose last field is a list with a line for each item. So whoever compares two states sees the packages and versions that
/// changed.
fn lines(head: &Json, name: &str, items: impl Iterator<Item = Json>) -> String {
    let head = head.to_string();
    let items: Vec<String> = items.map(|item| item.to_string()).collect();
    let head = head.trim_end_matches('}');
    format!("{head},\"{name}\":[\n{}\n]}}\n", items.join(",\n"))
}

impl State {
    pub fn write(&self) -> String {
        let head = obj! {
            "format" => FORMAT,
            "number" => self.number,
            "day" => self.day.as_str(),
            "list" => self.list.as_str(),
        };
        let packages = self.packages.iter();
        lines(
            &head,
            "packages",
            packages
                .map(|(name, hash)| obj! { "name" => name.as_str(), "versions" => hash.as_str() }),
        )
    }

    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let json = parse(bytes)?;
        let fields = Fields::of(&json)?;
        if fields.number("format")? > FORMAT {
            return Err(NEWER.into());
        }
        let mut packages = BTreeMap::new();
        for item in fields.items("packages")? {
            let item = Fields::of(item)?;
            let (name, hash) = (item.name("name")?, item.hash("versions")?);
            if packages.insert(name.clone(), hash).is_some() {
                return Err(twice(&name));
            }
        }
        Ok(Self {
            number: fields.number("number")?,
            day: fields.text("day")?,
            list: fields.hash("list")?,
            packages,
        })
    }
}

/// Writes `list.json`.
pub(crate) fn write_list(packages: &[Listed]) -> String {
    let packages = packages.iter().map(|package| {
        let words = package.words.iter().map(String::as_str);
        let mut item = obj! {
            "name" => package.name.as_str(),
            "about" => package.about.as_str(),
            "git" => package.git.as_str(),
            "words" => words.collect::<Vec<_>>(),
        };
        if let Json::Obj(fields) = &mut item {
            if let Some(license) = &package.license {
                fields.push(("license".into(), license.as_str().into()));
            }
            if let Some(version) = package.version {
                fields.push(("version".into(), version.to_string().into()));
            }
        }
        item
    });
    lines(&obj! { "format" => FORMAT }, "packages", packages)
}

/// Reads `list.json`.
pub(crate) fn read_list(bytes: &[u8]) -> Result<Vec<Listed>, String> {
    let json = parse(bytes)?;
    let mut packages: Vec<Listed> = Vec::new();
    for item in Fields::of(&json)?.items("packages")? {
        let item = Fields::of(item)?;
        let name = item.name("name")?;
        if packages.last().is_some_and(|last| last.name == name) {
            return Err(twice(&name));
        }
        if packages.last().is_some_and(|last| last.name > name) {
            return Err("its packages aren't in the order of their names".into());
        }
        let mut words = Vec::new();
        for word in item.items("words")? {
            let word = word.as_str().ok_or("a word in it isn't a text")?;
            words.push(word.to_owned());
        }
        let license = match item.get("license") {
            Some(_) => Some(item.matching("license", is_license)?),
            None => None,
        };
        let version = match item.get("version") {
            Some(_) => Some(item.version("version")?),
            None => None,
        };
        let about = item.text("about")?;
        is_listed(&about).map_err(|why| format!("in `{name}`, {why}"))?;
        packages.push(Listed {
            about,
            git: item.repository("git")?,
            words,
            license,
            version,
            withdrawn: Vec::new(),
            name,
        });
    }
    Ok(packages)
}

impl Releases {
    pub fn get(&self, version: Version) -> Option<&Release> {
        self.versions.iter().find(|one| one.version == version)
    }

    /// The versions that can be chosen, from the oldest to the newest.
    pub fn offered(&self) -> impl Iterator<Item = Version> {
        let offered = self.versions.iter().rev();
        offered
            .filter(|one| one.withdrawn.is_none())
            .map(|one| one.version)
    }

    pub fn write(&self) -> String {
        let head = obj! {
            "format" => FORMAT, "name" => self.name.as_str(), "git" => self.git.as_str(), "since" => self.since,
        };
        lines(&head, "versions", self.versions.iter().map(Release::json))
    }

    /// `name`: the package that it should be about.
    pub fn read(bytes: &[u8], name: &str) -> Result<Self, String> {
        let json = parse(bytes)?;
        let fields = Fields::of(&json)?;
        if fields.name("name")? != name {
            return Err("it is about another package".into());
        }
        let mut versions: Vec<Release> = Vec::new();
        for item in fields.items("versions")? {
            let release = Release::of(&Fields::of(item)?)?;
            if versions
                .last()
                .is_some_and(|last| last.version <= release.version)
            {
                return Err(format!(
                    "{} is there twice, or behind an older version",
                    release.version
                ));
            }
            versions.push(release);
        }
        Ok(Self {
            name: name.to_owned(),
            git: fields.repository("git")?,
            since: u32::try_from(fields.number("since")?).map_err(|_| "`since` is too large")?,
            versions,
        })
    }
}

impl Release {
    fn json(&self) -> Json {
        let needs = self.needs.iter().map(
            |(name, version)| obj! { "name" => name.as_str(), "version" => version.to_string() },
        );
        let mut item = obj! {
            "version" => self.version.to_string(),
            "hash" => self.hash.as_str(),
            "size" => self.size,
            "archive" => self.archive.as_str(),
            "dependencies" => Json::Arr(needs.collect()),
            "tag" => self.tag.as_str(),
            "commit" => self.commit.as_str(),
            "day" => self.day.as_str(),
        };
        if let (Json::Obj(fields), Some(why)) = (&mut item, &self.withdrawn) {
            fields.push(("withdrawn".into(), why.as_str().into()));
        }
        item
    }

    fn of(item: &Fields) -> Result<Self, String> {
        let mut needs = Vec::new();
        for need in item.items("dependencies")? {
            let need = Fields::of(need)?;
            needs.push((need.name("name")?, need.version("version")?));
        }
        let size = u64::try_from(item.number("size")?).ok();
        let size = size.filter(|size| *size <= archive::MOST);
        let commit = item.text("commit")?;
        if !is_object_name(&commit) {
            return Err("its `commit` isn't the name of a commit".into());
        }
        let withdrawn = match item.get("withdrawn") {
            Some(_) => Some(item.text("withdrawn")?),
            None => None,
        };
        Ok(Self {
            version: item.version("version")?,
            hash: item.hash("hash")?,
            size: size.ok_or("its `size` is more than a version can have")?,
            archive: item.hash("archive")?,
            needs,
            tag: item.text("tag")?,
            commit,
            day: item.text("day")?,
            withdrawn,
        })
    }
}

// Reading.

fn twice(name: &str) -> String {
    format!("the package `{name}` is there twice")
}

fn parse(bytes: &[u8]) -> Result<Json, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "it isn't UTF-8")?;
    Json::parse(text).map_err(|why| format!("it isn't JSON: {why}"))
}

/// The fields of an object. One that is there twice means something else to each reader.
struct Fields<'a>(&'a [(String, Json)]);

impl<'a> Fields<'a> {
    fn of(json: &'a Json) -> Result<Self, String> {
        let Json::Obj(fields) = json else {
            return Err("it has something else in the place of an object".into());
        };
        let is_twice = |(at, (name, _)): (usize, &(String, Json))| {
            fields[..at].iter().any(|(other, _)| other == name)
        };
        if fields.len() > MOST_FIELDS || fields.iter().enumerate().any(is_twice) {
            return Err("an object in it has a field twice, or too many".into());
        }
        Ok(Self(fields))
    }

    fn get(&self, name: &str) -> Option<&'a Json> {
        let mut fields = self.0.iter();
        fields
            .find(|(other, _)| other == name)
            .map(|(_, value)| value)
    }

    fn read<T>(&self, name: &str, read: impl Fn(&'a Json) -> Option<T>) -> Result<T, String> {
        let value = self.get(name).and_then(read);
        value.ok_or_else(|| format!("`{name}` is missing, or isn't what it should be"))
    }

    fn text(&self, name: &str) -> Result<String, String> {
        self.read(name, |value| value.as_str().map(str::to_owned))
    }

    fn number(&self, name: &str) -> Result<i64, String> {
        self.read(name, |value| value.as_i64().filter(|number| *number >= 0))
    }

    fn items(&self, name: &str) -> Result<&'a [Json], String> {
        self.read(name, Json::as_arr)
    }

    fn matching(&self, name: &str, is_good: fn(&str) -> bool) -> Result<String, String> {
        let good = |value: &'a Json| value.as_str().filter(|text| is_good(text));
        self.read(name, good).map(str::to_owned)
    }

    fn hash(&self, name: &str) -> Result<String, String> {
        self.matching(name, is_hash)
    }

    /// The name of a package, which is a part of paths and addresses.
    fn name(&self, name: &str) -> Result<String, String> {
        self.matching(name, is_package_name)
    }

    fn repository(&self, name: &str) -> Result<String, String> {
        self.matching(name, |text| is_address(text) && !has_password(text))
    }

    fn version(&self, name: &str) -> Result<Version, String> {
        self.read(name, |value| Version::parse(value.as_str()?))
    }
}

/// What is wrong with one of the files, and what to do about it.
pub(crate) fn wrong(file: &str, why: &str) -> Problem {
    let advice = if why == NEWER {
        "Get the newest one"
    } else {
        LATER
    };
    Problem::Files(format!("its `{file}` can't be used: {why}. {advice}"))
}

/// `state.json` and `list.json`, which belong together.
pub(crate) struct Newest {
    pub state: Vec<u8>,
    pub list: Vec<u8>,
}

impl Newest {
    /// Asks for both. Nothing if there is no `state.json`: then it is something else.
    pub fn fetch(host: &Host) -> Get<Option<Self>> {
        let mut problem = None;
        // Somebody can be writing them at this moment.
        for _ in 0..2 {
            let Some(state) = host.get(STATE, MOST_JSON)? else {
                return Ok(None);
            };
            let list = host.get(LIST, MOST_JSON)?;
            let list = list.ok_or_else(|| wrong(LIST, "it isn't there"))?;
            let new = Self { state, list };
            match new.read() {
                Ok(_) => return Ok(Some(new)),
                Err(why) => problem = Some(why),
            }
        }
        Err(problem.expect("it was tried"))
    }

    fn in_folder(folder: &Path) -> Get<Self> {
        let read = |name: &str| {
            let place = folder.join(name);
            let bytes = files::read(&place, MOST_JSON);
            let bytes = bytes.map_err(|why| Problem::Cache(place, why))?;
            bytes.ok_or_else(|| wrong(name, "it isn't there"))
        };
        Ok(Self {
            state: read(STATE)?,
            list: read(LIST)?,
        })
    }

    fn read(&self) -> Get<(State, Vec<Listed>)> {
        let state = State::read(&self.state).map_err(|why| wrong(STATE, &why))?;
        if hash_of(&self.list) != state.list {
            let why = format!("it isn't the one that `{STATE}` names, or only a part of it");
            return Err(wrong(LIST, &why));
        }
        let list = read_list(&self.list).map_err(|why| wrong(LIST, &why))?;
        Ok((state, list))
    }
}

/// Whether a folder has these files, and not only those that people write.
pub(crate) fn is_served(folder: &Path) -> bool {
    folder.join(STATE).is_file()
}

/// The list in such a folder.
pub(crate) fn list_in(folder: &Path) -> Get<List> {
    let (_, packages) = Newest::in_folder(folder)?.read()?;
    Ok(List {
        packages,
        mistakes: Vec::new(),
    })
}

/// A package in a list with files.
pub(crate) struct Served {
    host: Host,
    pub releases: Releases,
}

impl Served {
    /// Fetches the archive of a version. It is the one that the list names, and has the files with the hash there.
    pub fn archive(&self, release: &Release) -> Get<Archive> {
        let path = archive_path(&self.releases.name, release.version);
        let bytes = self.host.get(&path, release.size)?;
        let bytes = bytes.ok_or_else(|| wrong(&path, "it isn't there"))?;
        if hash_of(&bytes) != release.archive {
            let why = format!("it isn't the one that `{VERSIONS}` names, or only a part of it");
            return Err(wrong(&path, &why));
        }
        let archive = Archive::read(&bytes).map_err(|why| wrong(&path, &why))?;
        if archive.hash() != release.hash {
            let why = format!("its files aren't those that `{VERSIONS}` names");
            return Err(wrong(&path, &why));
        }
        Ok(archive)
    }
}

impl Store {
    /// The package that comes from a repository, in the list that this store reads files from. Nothing if there is no such list, or if
    /// the package isn't in it.
    pub(crate) fn served(&self, url: &str) -> Get<Option<Served>> {
        let Some(place) = &self.files else {
            return Ok(None);
        };
        let server = Host::server(place);
        let mut problem = None;
        // What was fetched some minutes ago can be older than what the server has now.
        for is_again in [false, true] {
            let (host, folder) = match &server {
                Some(host) => (host.clone(), self.list_folder(place, is_again)?),
                None => (Host::Folder(place.into()), place.into()),
            };
            if !is_served(&folder) {
                return Ok(None);
            }
            let (state, packages) = Newest::in_folder(&folder)?.read()?;
            let wanted = same_repository(url);
            let mut packages = packages.into_iter();
            let Some(package) = packages.find(|one| same_repository(&one.git) == wanted) else {
                return Ok(None);
            };
            let path = format!("{}/{VERSIONS}", package.name);
            let bytes = host.get(&path, MOST_JSON)?;
            let bytes = bytes.ok_or_else(|| wrong(&path, "it isn't there"))?;
            if state.packages.get(&package.name) == Some(&hash_of(&bytes)) {
                let releases = Releases::read(&bytes, &package.name);
                let releases = releases.map_err(|why| wrong(&path, &why))?;
                return Ok(Some(Served { host, releases }));
            }
            let why = format!("it isn't the one that `{STATE}` names, or only a part of it");
            problem = Some(wrong(&path, &why));
        }
        Err(problem.expect("it was tried"))
    }
}
