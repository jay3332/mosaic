//! Versions of packages in git repositories, and the cache where their files are kept.
//!
//! Everything goes through the `git` command, so addresses, keys and proxies work as they do elsewhere. Files are taken
//! out of the repository byte by byte: filters, line endings and other settings of the user change nothing, so their
//! hash is the same everywhere.
//!
//! ```text
//! packages/charts-1f0c2b9a4d11/2.1.0-9b1d6c3a5e7f/…   the files
//! packages/charts-1f0c2b9a4d11/2.1.0                  the commit that the tag named, and the hash of the files
//! ```

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs, io};

use super::lock::LockedVersion;
use super::sha256;
use super::version::Version;

/// The files of a version.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Files {
    pub folder: PathBuf,
    pub commit: String,
    pub hash: String,
}

/// Why there are no files.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Problem {
    /// The repository has only these versions.
    NoTag(Vec<Version>),
    /// Two tags for the version name different commits.
    TwoTags(String, String),
    /// They would have to be fetched, but that isn't wanted.
    Offline,
    /// `git` isn't installed.
    NoGit,
    /// `git` failed and says this.
    Git(String),
    /// The commit in `mosaic.lock` isn't there any more.
    CommitGone(String),
    /// The files don't have the hash in `mosaic.lock`, but this one.
    Changed(String),
    /// The cache can't be used.
    Cache(PathBuf, String),
}

type Get<T> = Result<T, Problem>;

pub(super) struct Store {
    pub cache: PathBuf,
    pub offline: bool,
}

impl Store {
    /// The files of a version. They are only fetched if they aren't in the cache.
    pub fn get(&self, url: &str, version: Version, locked: Option<&LockedVersion>) -> Get<Files> {
        let place = self.cache.join("packages").join(folder_name(url));
        let record = place.join(version.to_string());
        let known = match locked {
            Some(locked) => Some((locked.commit.clone(), locked.hash.clone())),
            None => fs::read_to_string(&record).ok().and_then(|text| {
                let (commit, hash) = text.trim().split_once(' ')?;
                Some((commit.to_owned(), hash.to_owned()))
            }),
        };
        let mut changed = None;
        if let Some((commit, hash)) = known {
            let folder = place.join(checkout_name(version, &commit));
            if folder.is_dir() {
                let found = hash_files(&folder).map_err(|error| cache_problem(&folder, &error))?;
                if found == hash {
                    return Ok(Files {
                        folder,
                        commit,
                        hash,
                    });
                }
                // Somebody has changed the cache. The repository still has the right files, if there are any.
                changed = Some(found);
            }
        }
        if self.offline {
            return Err(changed
                .filter(|_| locked.is_some())
                .map_or(Problem::Offline, Problem::Changed));
        }

        let work = self.work_folder()?;
        let result = self.fetch(url, version, locked, &place, &work);
        let _ = fs::remove_dir_all(&work);
        let files = result?;
        if let Some(locked) = locked
            && files.hash != locked.hash
        {
            return Err(Problem::Changed(files.hash));
        }
        // Without it, the tag is looked up again next time.
        let _ = fs::write(&record, format!("{} {}\n", files.commit, files.hash));
        Ok(files)
    }

    fn fetch(
        &self,
        url: &str,
        version: Version,
        locked: Option<&LockedVersion>,
        place: &Path,
        work: &Path,
    ) -> Get<Files> {
        let repository = work.join("git");
        run(git()
            .args(["init", "--quiet", "--bare", "--template="])
            .arg(&repository))?;
        let commit = match locked {
            Some(locked) => {
                fetch_commit(&repository, url, &locked.commit)?;
                locked.commit.clone()
            }
            None => {
                let tag = find_tag(url, version)?;
                fetch_into(&repository, url, &[&format!("refs/tags/{tag}")], true)?;
                let commit = run(git_in(&repository).args(["rev-parse", "FETCH_HEAD^{commit}"]))?;
                String::from_utf8_lossy(&commit).trim().to_owned()
            }
        };

        let files = work.join("files");
        write_files(&repository, &commit, &files)?;
        let hash = hash_files(&files).map_err(|error| cache_problem(&files, &error))?;
        let folder = place.join(checkout_name(version, &commit));
        let moved = fs::create_dir_all(place).and_then(|()| {
            if folder.exists() {
                fs::remove_dir_all(&folder)?;
            }
            fs::rename(&files, &folder)
        });
        if let Err(error) = moved {
            // Another process may have been faster.
            if hash_files(&folder).ok().as_ref() != Some(&hash) {
                return Err(cache_problem(&folder, &error));
            }
        }
        Ok(Files {
            folder,
            commit,
            hash,
        })
    }

    /// A new folder that no other process uses.
    fn work_folder(&self) -> Get<PathBuf> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = self
            .cache
            .join("work")
            .join(format!("{}-{next}", std::process::id()));
        // One can be left from a process that was stopped.
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).map_err(|error| cache_problem(&folder, &error))?;
        Ok(folder)
    }
}

/// Where the cache is unless something else is wanted: `$MOSAIC_CACHE`, or the place that the system has for this.
pub(super) fn default_cache() -> PathBuf {
    let folder = |name: &str| {
        env::var_os(name)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
    };
    if let Some(cache) = folder("MOSAIC_CACHE") {
        return cache;
    }
    let base = if cfg!(windows) {
        folder("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        folder("HOME").map(|home| home.join("Library/Caches"))
    } else {
        folder("XDG_CACHE_HOME").or_else(|| folder("HOME").map(|home| home.join(".cache")))
    };
    base.unwrap_or_else(env::temp_dir).join("mosaic")
}

/// The same for two ways to write the same address.
pub(super) fn same_repository(url: &str) -> String {
    let url = url.trim_end_matches('/');
    let url = url.strip_suffix(".git").unwrap_or(url);
    // Hosts don't care about upper and lower case, paths can.
    match url.split_once("://") {
        Some((scheme, rest)) => {
            let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
            format!("{scheme}://{}{path}", host.to_lowercase())
        }
        None => url.to_owned(),
    }
}

/// The last part of an address, for people, and a hash of all of it.
fn folder_name(url: &str) -> String {
    let url = same_repository(url);
    let name = url.rsplit(['/', ':']).next().unwrap_or_default();
    let is_plain = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    let name: String = name.chars().filter(is_plain).take(40).collect();
    format!("{name}-{}", &sha256::hex(url.as_bytes())[..12])
}

fn checkout_name(version: Version, commit: &str) -> String {
    // The commit can come from a file that somebody has written.
    let commit: String = commit
        .chars()
        .filter(char::is_ascii_hexdigit)
        .take(12)
        .collect();
    format!("{version}-{commit}")
}

fn cache_problem(place: &Path, error: &io::Error) -> Problem {
    Problem::Cache(place.to_owned(), error.to_string())
}

// The files.

/// The hash of all files in a folder: of a list with the hash and path of each, sorted by path.
pub(super) fn hash_files(folder: &Path) -> io::Result<String> {
    fn collect(
        folder: &Path,
        prefix: &str,
        found: &mut BTreeMap<String, PathBuf>,
    ) -> io::Result<()> {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let path = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if entry.file_type()?.is_dir() {
                collect(&entry.path(), &format!("{path}/"), found)?;
            } else {
                found.insert(path, entry.path());
            }
        }
        Ok(())
    }
    let mut files = BTreeMap::new();
    collect(folder, "", &mut files)?;
    let mut list = String::new();
    for (path, place) in files {
        list.push_str(&format!("{}  {path}\n", sha256::hex(&fs::read(place)?)));
    }
    Ok(format!("sha256:{}", sha256::hex(list.as_bytes())))
}

/// Writes the files of a commit into a new folder. Links and other repositories inside of it are left out: they could
/// lead anywhere.
fn write_files(repository: &Path, commit: &str, folder: &Path) -> Get<()> {
    let tree = run(git_in(repository).args(["ls-tree", "-r", "-z", "--full-tree", commit]))?;
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for entry in tree.split(|byte| *byte == 0) {
        let entry = String::from_utf8_lossy(entry);
        let Some((about, path)) = entry.split_once('\t') else {
            continue;
        };
        let mut about = about.split(' ');
        let (mode, kind, object) = (about.next(), about.next(), about.next());
        let is_file = kind == Some("blob") && mode.is_some_and(|mode| mode.starts_with("100"));
        let path = Path::new(path);
        let is_inside = path
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
        if let Some(object) = object
            && is_file
            && is_inside
        {
            files.push((object.to_owned(), folder.join(path)));
        }
    }
    fs::create_dir_all(folder).map_err(|error| cache_problem(folder, &error))?;

    let mut child = git_in(repository)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Problem::NoGit)?;
    let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
    let objects: String = files
        .iter()
        .map(|(object, _)| format!("{object}\n"))
        .collect();
    let written = std::thread::scope(|scope| {
        // From another thread, because `git` stops reading while nobody takes what it writes.
        scope.spawn(move || {
            if let Some(mut stdin) = stdin {
                let _ = stdin.write_all(objects.as_bytes());
            }
        });
        let mut output = BufReader::new(stdout.expect("it is piped"));
        for (_, place) in &files {
            let content = read_object(&mut output)?;
            let folder = place.parent().unwrap_or(folder);
            fs::create_dir_all(folder)
                .and_then(|()| fs::write(place, content))
                .map_err(|error| cache_problem(place, &error))?;
        }
        Ok(())
    });
    let _ = child.kill();
    let _ = child.wait();
    written
}

/// Reads `<object> blob <size>`, the content, and a line break.
fn read_object(output: &mut impl BufRead) -> Get<Vec<u8>> {
    let mut read = || -> io::Result<Vec<u8>> {
        let mut line = String::new();
        output.read_line(&mut line)?;
        let size = line
            .trim()
            .rsplit(' ')
            .next()
            .and_then(|size| size.parse().ok());
        let size: usize = size.ok_or_else(|| io::Error::other(format!("unexpected: {line}")))?;
        let mut content = Vec::new();
        output
            .by_ref()
            .take(size as u64 + 1)
            .read_to_end(&mut content)?;
        if content.pop().is_none() || content.len() != size {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(content)
    };
    read().map_err(|error| Problem::Git(error.to_string()))
}

// The command.

/// The tag for a version.
fn find_tag(url: &str, version: Version) -> Get<String> {
    let output = run(git().args(["ls-remote", "--tags", "--", url]))?;
    let mut tags: BTreeMap<String, String> = BTreeMap::new();
    for line in String::from_utf8_lossy(&output).lines() {
        let Some((object, name)) = line.split_once('\t') else {
            continue;
        };
        let name = name.strip_prefix("refs/tags/").unwrap_or(name);
        // A tag with a message is an object of its own, and `^{}` stands for the commit behind it. It comes later.
        let name = name.strip_suffix("^{}").unwrap_or(name);
        tags.insert(name.to_owned(), object.to_owned());
    }
    let mut found = tags
        .iter()
        .filter(|(tag, _)| Version::of_tag(tag) == Some(version));
    let Some((tag, commit)) = found.next() else {
        let mut versions: Vec<Version> =
            tags.keys().filter_map(|tag| Version::of_tag(tag)).collect();
        versions.sort_unstable();
        versions.dedup();
        return Err(Problem::NoTag(versions));
    };
    match found.find(|(_, other)| *other != commit) {
        Some((other, _)) => Err(Problem::TwoTags(tag.clone(), other.clone())),
        None => Ok(tag.clone()),
    }
}

/// Brings a commit into a repository, whether a tag still names it or not.
fn fetch_commit(repository: &Path, url: &str, commit: &str) -> Get<()> {
    let is_there = || {
        let name = format!("{commit}^{{commit}}");
        run(git_in(repository).args(["cat-file", "-e", &name])).is_ok()
    };
    let is_name = commit.len() >= 40 && commit.bytes().all(|b| b.is_ascii_hexdigit());
    // Not every server gives out any commit, but all of them give out branches and tags.
    if is_name && fetch_into(repository, url, &[commit], true).is_ok() && is_there() {
        return Ok(());
    }
    let all = ["+refs/tags/*:refs/tags/*", "+refs/heads/*:refs/heads/*"];
    fetch_into(repository, url, &all, false)?;
    if is_name && is_there() {
        return Ok(());
    }
    Err(Problem::CommitGone(commit.to_owned()))
}

/// `shallow`: without the history.
fn fetch_into(repository: &Path, url: &str, what: &[&str], shallow: bool) -> Get<()> {
    let mut command = git_in(repository);
    command.args(["fetch", "--quiet", "--no-tags"]);
    if shallow {
        command.arg("--depth=1");
    }
    run(command.arg("--").arg(url).args(what))?;
    Ok(())
}

fn git_in(repository: &Path) -> Command {
    let mut command = git();
    command.arg("--git-dir").arg(repository);
    command
}

fn git() -> Command {
    let mut command = Command::new("git");
    // When this runs inside of a hook, `git` has told its own programs where the repository is.
    let own = |name: &OsStr| {
        let names = [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_PREFIX",
            "GIT_COMMON_DIR",
        ];
        names.iter().any(|own| name == *own)
            || name.to_str().is_some_and(|name| {
                name.starts_with("GIT_OBJECT") || name.starts_with("GIT_ALTERNATE")
            })
    };
    for (name, _) in env::vars_os().filter(|(name, _)| own(name)) {
        command.env_remove(name);
    }
    command
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ALLOW_PROTOCOL", "https:http:ssh:git:file")
        .env("LC_ALL", "C")
        .stdin(Stdio::null());
    command
}

fn run(command: &mut Command) -> Get<Vec<u8>> {
    let output = command.output().map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => Problem::NoGit,
        _ => Problem::Git(error.to_string()),
    })?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let text = String::from_utf8_lossy(&output.stderr);
    // The first line says what is wrong, and others what to try with `git`.
    let line = text.lines().map(str::trim).find(|line| !line.is_empty());
    let line = line.unwrap_or("it stopped without a message");
    let line = line
        .trim_start_matches("fatal: ")
        .trim_start_matches("error: ");
    Err(Problem::Git(line.to_owned()))
}
