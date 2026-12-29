//! The older version: the files of a commit, in a folder of their own.
//!
//! The user's own `git` reads them. Nothing in the repository can start a program by that: no hooks, filters or settings for files
//! count, and nothing is fetched from anywhere. Links and submodules are left out, and so are paths that would lead out of the folder.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs, thread};

use mosaic_base::Span;
use mosaic_base::source::is_code;

use crate::answer::Failure;
use crate::files::{describe, shown};
use crate::workspace::Workspace;

/// Larger files that aren't code are left out: 64 MB.
const LARGEST: u64 = 64 << 20;

/// A commit, for people.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    /// The beginning of its number.
    pub id: String,
    /// The first line of its message.
    pub title: String,
}

/// A package as it was in a commit.
pub(super) struct Before {
    pub commit: Commit,
    pub workspace: Workspace,
    /// Its files are here as long as this value.
    folder: Folder,
    /// The repository that they are from.
    top: PathBuf,
}

/// A file in the list of a commit.
struct Entry {
    object: String,
    size: u64,
    path: PathBuf,
}

/// A folder for the time in which it is needed.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Result<Self, Failure> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let base = env::temp_dir();
        for _ in 0..100 {
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let place = base.join(format!("mosaic-diff-{}-{number}", std::process::id()));
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            // One that is there already belongs to somebody else.
            match builder.create(&place) {
                Ok(()) => return Ok(Self(fs::canonicalize(&place).unwrap_or(place))),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(unwritable(&place, &error)),
            }
        }
        Err(Failure::tool(format!(
            "`{}` has no room for a folder",
            shown(&base)
        )))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A folder around `inside`, written as it is there. Windows has several names for a folder, such as `\\?\C:\shop` and `C:/shop`, and Git
/// may say another one.
fn as_in(inside: &Path, folder: &Path) -> PathBuf {
    let Ok(real) = fs::canonicalize(folder) else {
        return folder.to_owned();
    };
    let is_it = |at: &&Path| fs::canonicalize(at).is_ok_and(|at| at == real);
    let found = inside.ancestors().find(is_it).map(Path::to_owned);
    found.unwrap_or(real)
}

impl Before {
    /// What a package was at a commit: `HEAD`, `main`, `v1.0.0`, `HEAD~2`, or the beginning of its number. With `within`, only with what
    /// was in that folder.
    pub fn open(now: &Workspace, name: &str, within: Option<&Path>) -> Result<Self, Failure> {
        let around = match now.path().is_dir() {
            true => now.path(),
            false => now.path().parent().unwrap_or(now.path()),
        };
        let top = text(git(around).args(["rev-parse", "--show-toplevel"]).output());
        let top = top.map_err(|why| match why.as_str() {
            "" => Failure::tool("`git` can't be started")
                .hint("`mosaic diff` needs it to read older versions."),
            why => Failure::usage(format!("{} isn't in a Git repository", now.name()))
                .hint(why.to_owned()),
        })?;
        let top = as_in(&now.package().folder, Path::new(&top));
        let commit = format!("{name}^{{commit}}");
        let id = git(&top)
            .args([
                "rev-parse",
                "--verify",
                "--quiet",
                "--end-of-options",
                &commit,
            ])
            .output();
        let id = text(id).map_err(|_| no_such_commit(&top, name))?;
        let commit = Commit {
            title: title(&top, &id),
            id: id.chars().take(9).collect(),
        };
        // The packages of this repository that are open. Those of others stay as they are.
        let packages = now.loaded().packages.iter();
        let packages = packages.filter(|package| package.git.is_none());
        let inside = packages.filter_map(|package| package.folder.strip_prefix(&top).ok());
        let inside: Vec<PathBuf> = inside.map(Path::to_owned).collect();
        let is_single = now.package().version.is_none();
        let folder = Folder::new()?;
        let mut wanted = Vec::new();
        for entry in entries(&top, &id)? {
            if within.is_some_and(|within| !top.join(&entry.path).starts_with(within)) {
                continue;
            }
            // Other packages can have been needed then, so all code comes along. Of other files, only those of these packages.
            let is_code = entry.path.to_str().is_some_and(is_code)
                || matches!(
                    entry.path.file_name().and_then(OsStr::to_str),
                    Some("mosaic.toml" | "mosaic.lock")
                );
            let is_beside = |folder: &PathBuf| match is_single {
                true => entry.path.parent() == Some(folder),
                false => entry.path.starts_with(folder),
            };
            if is_code || entry.size <= LARGEST && inside.iter().any(is_beside) {
                wanted.push(entry);
            }
        }
        take_out(&top, &folder.0, &wanted)?;
        // One file of a package stands for all of it, and can be new.
        let opened = if is_single {
            now.path()
        } else {
            &now.package().folder
        };
        let place = opened.strip_prefix(&top).map_err(|_| {
            Failure::usage(format!("{} isn't in the repository around it", now.name()))
        })?;
        let place = folder.0.join(place);
        if !place.exists() {
            let missing = format!("{name} doesn't have `{}`", shown(opened));
            return Err(Failure::usage(missing)
                .hint("It is new since then, so there is nothing to compare it with."));
        }
        let before = Self {
            commit,
            workspace: Workspace::open(&place)?,
            folder,
            top,
        };
        match within {
            Some(within) if !before.is_closed() => {
                let message = format!(
                    "{} needed something outside of `{}` at {name}",
                    now.name(),
                    shown(within)
                );
                Err(Failure::usage(message).hint("Nothing else is read here."))
            }
            _ => Ok(before),
        }
    }

    /// Whether everything in it comes from the commit, or was fetched from another repository. A `mosaic.toml` can name any folder.
    fn is_closed(&self) -> bool {
        let packages = &self.workspace.loaded().packages;
        let is_fetched = |git: &String| !git.starts_with("file:");
        let fetched = packages
            .iter()
            .filter(|package| package.git.as_ref().is_some_and(is_fetched));
        let mut allowed: Vec<&Path> = fetched.map(|package| package.folder.as_path()).collect();
        allowed.push(&self.folder.0);
        let folders = packages.iter().map(|package| package.folder.as_path());
        let files = self.workspace.sources().iter();
        let files = files.filter_map(|(file, _)| self.workspace.place(file));
        folders.chain(files).all(|place| {
            let real = fs::canonicalize(place).unwrap_or_else(|_| place.to_owned());
            allowed.iter().any(|folder| real.starts_with(folder))
        })
    }

    /// Where something was, as if the repository had the old version: `src/cards.mos:12:3`.
    pub fn locate(&self, span: Span) -> String {
        let place = self.workspace.sources().locate(span);
        let was = self.workspace.place(span.file);
        let inside = was.and_then(|was| was.strip_prefix(&self.folder.0).ok());
        match (inside, &self.workspace.sources().file(span.file).path) {
            (Some(inside), path) => {
                place.replacen(path.as_str(), &shown(&self.top.join(inside)), 1)
            }
            (None, _) => place,
        }
    }
}

fn unwritable(place: &Path, error: &std::io::Error) -> Failure {
    Failure::tool(format!(
        "`{}` can't be written: {}",
        shown(place),
        describe(error)
    ))
}

/// `git` for one repository, which starts nothing and asks nobody.
fn git(folder: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .args([
            "--no-pager",
            "--no-optional-locks",
            "-c",
            "core.fsmonitor=false",
            "-C",
        ])
        .arg(folder)
        .stdin(Stdio::null())
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        // Objects that were left out when it was cloned stay away: fetching them could start any program.
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "");
    // A hook that runs this has them for its own repository.
    for name in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_PREFIX",
        "GIT_NAMESPACE",
    ] {
        command.env_remove(name);
    }
    command
}

/// What it has printed, or the first line of why it has failed. That is empty if it couldn't be started.
fn text(output: std::io::Result<Output>) -> Result<String, String> {
    let output = output.map_err(|_| String::new())?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim_end().to_owned();
    if output.status.success() {
        return Ok(text(&output.stdout));
    }
    let why = text(&output.stderr);
    let why = why.lines().next().unwrap_or("git failed");
    Err(why.strip_prefix("fatal: ").unwrap_or(why).to_owned())
}

fn no_such_commit(top: &Path, name: &str) -> Failure {
    if text(
        git(top)
            .args(["rev-parse", "--verify", "--quiet", "HEAD"])
            .output(),
    )
    .is_err()
    {
        return Failure::usage("this repository has no commits yet")
            .hint("`mosaic diff` compares with one.");
    }
    let failure = Failure::usage(format!("there is no commit `{name}` here"));
    let tags = text(git(top).args(["tag", "--sort=-creatordate"]).output()).unwrap_or_default();
    let branches = ["for-each-ref", "--format=%(refname:short)", "refs/heads"];
    let branches = text(git(top).args(branches).output()).unwrap_or_default();
    let names = || tags.lines().chain(branches.lines());
    match mosaic_base::diagnostic::closest(name, names()) {
        Some(close) => failure.hint(format!("Is it `{close}`?")),
        None => failure.hint("Name a branch, a tag, the number of a commit, or `HEAD~1` for the one before the last."),
    }
}

/// The first line of the message of a commit.
fn title(top: &Path, id: &str) -> String {
    let commit = text(git(top).args(["cat-file", "commit", id]).output()).unwrap_or_default();
    let message = commit.split_once("\n\n").map_or("", |(_, message)| message);
    message.lines().next().unwrap_or_default().trim().to_owned()
}

/// Every file of a commit that can be written into a folder.
fn entries(top: &Path, id: &str) -> Result<Vec<Entry>, Failure> {
    let output = git(top)
        .args(["ls-tree", "-r", "-z", "-l", "--full-tree", id])
        .output();
    let output = output
        .map_err(|error| Failure::tool(format!("`git` can't be started: {}", describe(&error))))?;
    let mut all = Vec::new();
    for line in output.stdout.split(|byte| *byte == 0) {
        let Some(tab) = line.iter().position(|byte| *byte == b'\t') else {
            continue;
        };
        let about = String::from_utf8_lossy(&line[..tab]);
        let mut about = about.split_ascii_whitespace();
        let (mode, _, object, size) = (about.next(), about.next(), about.next(), about.next());
        let (Some("100644" | "100755"), Some(object), Some(size)) = (mode, object, size) else {
            continue;
        };
        let Some(path) = path_of(&line[tab + 1..]) else {
            continue;
        };
        all.push(Entry {
            object: object.to_owned(),
            size: size.parse().unwrap_or(u64::MAX),
            path,
        });
    }
    Ok(all)
}

/// A path below a folder. A commit can have any bytes in a name, and `..` too.
fn path_of(bytes: &[u8]) -> Option<PathBuf> {
    #[cfg(unix)]
    let path = PathBuf::from(<OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(bytes));
    #[cfg(not(unix))]
    let path = PathBuf::from(std::str::from_utf8(bytes).ok()?);
    let is_inside = path
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    is_inside.then_some(path)
}

/// Writes files of a commit into a folder.
fn take_out(top: &Path, folder: &Path, wanted: &[Entry]) -> Result<(), Failure> {
    let broken = || Failure::tool("`git` can't read all files of this commit");
    let mut command = git(top);
    command
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = command.spawn().map_err(|_| broken())?;
    let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(broken());
    };
    let names = wanted.iter().map(|entry| format!("{}\n", entry.object));
    let names: String = names.collect();
    // It answers while it is still being asked, and would wait for ever if nobody read that.
    let asks = thread::spawn(move || input.write_all(names.as_bytes()));
    let result = write_all(folder, wanted, BufReader::new(output));
    let _ = child.kill();
    let _ = child.wait();
    let _ = asks.join();
    result
}

/// Writes what `git cat-file --batch` answers for some files.
fn write_all(folder: &Path, wanted: &[Entry], mut output: impl BufRead) -> Result<(), Failure> {
    let broken = || Failure::tool("`git` can't read all files of this commit");
    let mut made = BTreeSet::new();
    for entry in wanted {
        let mut head = String::new();
        output.read_line(&mut head).map_err(|_| broken())?;
        // `0a1b… blob 120`, or `0a1b… missing` for what was left out when the repository was cloned.
        let parts: Vec<&str> = head.split_whitespace().collect();
        let size = match parts[..] {
            [_, "blob", size] => size.parse::<u64>().map_err(|_| broken())?,
            _ => {
                let hint =
                    "If it was cloned without all its files, `git fetch --refetch` gets them.";
                return Err(broken().hint(hint));
            }
        };
        let place = folder.join(&entry.path);
        if let Some(parent) = place.parent()
            && made.insert(parent.to_owned())
        {
            fs::create_dir_all(parent).map_err(|error| unwritable(parent, &error))?;
        }
        let mut file = fs::File::create(&place).map_err(|error| unwritable(&place, &error))?;
        let written = std::io::copy(&mut (&mut output).take(size), &mut file);
        let written = written.map_err(|error| unwritable(&place, &error))?;
        // A line break ends each.
        if written != size || output.read_exact(&mut [0]).is_err() {
            return Err(broken());
        }
    }
    Ok(())
}
