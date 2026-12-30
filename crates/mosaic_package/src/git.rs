//! Talking to repositories with the `git` command.
//!
//! Addresses, keys and proxies work as they do elsewhere, because it is the user's own `git` with its settings. It never
//! asks for anything: several of them run at once, and there may be nobody who could answer.
//!
//! Settings of the user and the system count, but not those of the project that is built: it can be somebody else's, too, and
//! settings can name programs. So `git` runs as if it weren't in any repository.
//!
//! What comes from a repository isn't trusted. Files are taken out of it byte by byte, so nothing in it can run, and
//! filters, line endings and other settings of the user change nothing. Whatever it sends has a limit.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{self, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use std::{env, fs, io, thread};

use super::Problem;
use super::process::{self, Limits, cannot_start};
use super::sha256;
use super::tree::{Entry, Tree, brief, show};
use super::version::Version;

type Get<T> = Result<T, Problem>;

/// The most that a repository can send for the versions that are fetched together.
const MOST_DOWNLOADED: u64 = 512 << 20;
/// How long fetching may take, and writing the files of a version. A megabyte in a second is enough for the largest one.
const LONGEST: Duration = Duration::from_secs(15 * 60);
/// For everything else. A server that says nothing is noticed before, with a message that says more.
const SHORT: Limits = Limits {
    time: Duration::from_secs(2 * 60),
    memory: 512 << 20,
    folder: None,
};
/// The most that the list of its tags can have.
const MOST_LISTED: u64 = 32 << 20;

/// The tags of a repository that name versions, with the commit of each.
pub(crate) struct Tags {
    by_version: BTreeMap<Version, BTreeMap<String, String>>,
    /// From the oldest to the newest. There can be half a million, and a stranger's `mosaic.toml` can ask for thousands that
    /// aren't there, so each error has the same list.
    pub versions: Arc<[Version]>,
}

impl Tags {
    pub fn of(url: &str) -> Get<Self> {
        let output = run(git().args(["ls-remote", "--tags", "--", url]), &SHORT)?;
        let mut by_version: BTreeMap<Version, BTreeMap<String, String>> = BTreeMap::new();
        for line in String::from_utf8_lossy(&output).lines() {
            let Some((object, name)) = line.split_once('\t') else {
                continue;
            };
            let name = name.strip_prefix("refs/tags/").unwrap_or(name);
            // A tag with a message is an object of its own, and `^{}` stands for the commit behind it. It comes later.
            let name = name.strip_suffix("^{}").unwrap_or(name);
            if let Some(version) = Version::of_tag(name) {
                let tags = by_version.entry(version).or_default();
                tags.insert(name.to_owned(), object.to_owned());
            }
        }
        let versions = by_version.keys().copied().collect();
        Ok(Self {
            by_version,
            versions,
        })
    }

    fn for_version(&self, version: Version) -> impl Iterator<Item = (&String, &String)> {
        self.by_version.get(&version).into_iter().flatten()
    }

    /// Where the tag for a version is now, if it isn't at this commit.
    pub fn moved(&self, version: Version, commit: &str) -> Option<Moved> {
        let mut found = self.for_version(version).map(|(_, commit)| commit);
        let Some(first) = found.next() else {
            return Some(Moved::Gone);
        };
        // Of two tags for a version, such as `v1.0.0` and `1.0.0`, one is enough.
        let mut all = std::iter::once(first).chain(found);
        let is_there = all.any(|other| other.eq_ignore_ascii_case(commit));
        (!is_there).then(|| Moved::To(first.clone()))
    }

    /// The tag for a version, and the object that it names.
    pub fn find(&self, version: Version) -> Get<(&str, &str)> {
        let mut found = self.for_version(version);
        let Some((tag, commit)) = found.next() else {
            return Err(Problem::NoTag(self.versions.clone()));
        };
        match found.find(|(_, other)| *other != commit) {
            Some((other, _)) => Err(Problem::TwoTags(tag.clone(), other.clone())),
            None => Ok((tag, commit)),
        }
    }
}

/// The newest commit of a repository, on the branch that it shows first.
pub(crate) fn head(url: &str) -> Get<String> {
    let output = run(git().args(["ls-remote", "--", url, "HEAD"]), &SHORT)?;
    let output = String::from_utf8_lossy(&output);
    let commit = output.split_whitespace().next().unwrap_or_default();
    if !is_object_name(commit) {
        return Err(Problem::Refused("it has no commits".into()));
    }
    Ok(commit.to_owned())
}

/// What has become of the tag of a version whose commit is known.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Moved {
    /// It names this commit.
    To(String),
    /// There is no tag for the version.
    Gone,
}

/// A new repository for a moment, with some commits of another one and without their history.
pub(crate) struct Clone<'a> {
    folder: PathBuf,
    url: &'a str,
}

impl<'a> Clone<'a> {
    /// `like`: the name of any object in the other repository.
    pub fn new(folder: PathBuf, url: &'a str, like: &str) -> Get<Self> {
        let mut command = git();
        command.args(["init", "--quiet", "--bare", "--template="]);
        // The user can have chosen the other one for new repositories. Old versions of `git` know neither the variable nor
        // SHA-256.
        let hash = if like.len() == 64 { "sha256" } else { "sha1" };
        command.env("GIT_DEFAULT_HASH", hash);
        let folder = path::absolute(&folder).map_err(|error| Problem::cache(&folder, &error))?;
        run(command.arg(&folder), &SHORT)?;
        Ok(Self { folder, url })
    }

    /// Fetches the commits that tags name.
    pub fn fetch_tags(&self, tags: &[&str]) -> Get<Vec<String>> {
        let what: Vec<String> = tags
            .iter()
            .enumerate()
            .map(|(at, tag)| format!("+refs/tags/{tag}:refs/wanted/{at}"))
            .collect();
        self.fetch(&what, true)?;
        let commits = (0..tags.len()).map(|at| {
            let name = format!("refs/wanted/{at}^{{commit}}");
            let commit = run(self.git().args(["rev-parse", "--verify", &name]), &SHORT);
            let commit = commit.map_err(|problem| match problem {
                Problem::Git(message) if message.contains("expected commit type") => {
                    let tag = show(tags[at]);
                    Problem::Refused(format!("its tag {tag} doesn't name a commit"))
                }
                other => other,
            })?;
            Ok(String::from_utf8_lossy(&commit).trim().to_owned())
        });
        commits.collect()
    }

    /// Fetches commits, whether tags still name them or not. Those that are gone are missing afterwards.
    pub fn fetch_commits(&self, commits: &[&str]) -> Get<()> {
        let what: Vec<String> = commits.iter().map(|&commit| commit.to_owned()).collect();
        match self.fetch(&what, true) {
            // One of them is gone, or the server doesn't give out any commit. All of them give out branches and tags.
            Err(Problem::Git(message))
                if message.starts_with("remote error")
                    || commits.iter().any(|commit| message.contains(commit)) => {}
            other => return other,
        }
        let all = ["+refs/tags/*:refs/tags/*", "+refs/heads/*:refs/heads/*"];
        self.fetch(&all.map(str::to_owned), false)
    }

    pub fn has(&self, commit: &str) -> bool {
        let name = format!("{commit}^{{commit}}");
        is_object_name(commit) && run(self.git().args(["cat-file", "-e", &name]), &SHORT).is_ok()
    }

    /// `shallow`: without the history.
    fn fetch(&self, what: &[String], shallow: bool) -> Get<()> {
        let mut command = self.git();
        command.args(["fetch", "--quiet", "--no-tags", "--no-recurse-submodules"]);
        if shallow {
            command.arg("--depth=1");
        }
        command.arg("--").arg(self.url).args(what);
        let limits = Limits {
            time: LONGEST,
            memory: 2 << 30,
            folder: Some((&self.folder, MOST_DOWNLOADED)),
        };
        run(&mut command, &limits).map(drop)
    }

    /// Lists the files of a commit. `-t` names the folders, too, so that they can be counted.
    pub fn list(&self, commit: &str) -> Get<Tree> {
        let mut child = self
            .git()
            .args(["ls-tree", "-r", "-t", "-l", "-z", "--full-tree", commit])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| cannot_start(&error))?;
        let mut output = BufReader::new(child.stdout.take().expect("it is piped"));
        let mut tree = Tree::default();
        let mut line = Vec::new();
        // A few small trees that contain each other can stand for billions of files, so the list isn't read as a whole.
        let read = loop {
            line.clear();
            let len = (&mut output).take(1 << 16).read_until(0, &mut line);
            match len {
                Ok(0) => break Ok(()),
                Ok(_) if line.pop() == Some(0) => {
                    if let Err(why) = tree.add(&line) {
                        break Err(Problem::Refused(why));
                    }
                }
                Ok(_) => {
                    let why = "a path in it has no end".to_owned();
                    break Err(Problem::Refused(why));
                }
                Err(error) => break Err(Problem::Git(error.to_string())),
            }
        };
        let ended = end(child, read.is_err());
        read?;
        if !ended {
            return Err(Problem::Git("the files of a commit can't be listed".into()));
        }
        Ok(tree)
    }

    /// Writes files into a new folder, and gives the hash of all of them.
    pub fn write(&self, mut files: Vec<Entry>, folder: &Path) -> Get<String> {
        files.sort_by(|a, b| a.path.cmp(&b.path));
        let mut writer = Writer::new(folder)?;
        let mut child = self
            .git()
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| cannot_start(&error))?;
        let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
        let objects: String = files
            .iter()
            .map(|file| file.object.clone() + "\n")
            .collect();
        let written = thread::scope(|scope| {
            // From another thread, because `git` stops reading while nobody takes what it writes.
            let ask = move || {
                if let Some(mut stdin) = stdin {
                    let _ = stdin.write_all(objects.as_bytes());
                }
            };
            let thread = thread::Builder::new().spawn_scoped(scope, ask);
            thread.map_err(|error| cannot_start(&error))?;
            // Taken in here, so that it is closed after a mistake. Otherwise the other thread could wait forever.
            let mut output = BufReader::new(stdout.expect("it is piped"));
            let start = Instant::now();
            for file in &files {
                // A small one can be a change of a large one, and that of a larger one.
                if start.elapsed() > LONGEST {
                    let why = "it takes too long to take the files out of it";
                    return Err(Problem::Refused(why.into()));
                }
                let content = read_object(&mut output, file.size)?;
                writer.add(&file.path, &content)?;
            }
            Ok(writer.hash())
        });
        end(child, true);
        written
    }

    fn git(&self) -> Command {
        let mut command = git();
        command.arg("--git-dir").arg(&self.folder);
        command
    }
}

/// Writes the files of a version into a new folder, in the order of their paths, and makes the hash of all of them.
pub(crate) struct Writer<'a> {
    folder: &'a Path,
    /// The last folder that was made.
    made: PathBuf,
    list: HashList,
}

impl<'a> Writer<'a> {
    pub fn new(folder: &'a Path) -> Get<Self> {
        fs::create_dir_all(folder).map_err(|error| Problem::cache(folder, &error))?;
        Ok(Self {
            folder,
            made: PathBuf::new(),
            list: HashList::default(),
        })
    }

    pub fn add(&mut self, path: &str, content: &[u8]) -> Get<()> {
        let place = self.folder.join(path);
        let parent = place.parent().unwrap_or(self.folder);
        let mut write = || {
            if self.made != parent {
                fs::create_dir_all(parent)?;
                self.made = parent.to_owned();
            }
            write_new(&place, content)
        };
        match write() {
            Ok(()) => {
                self.list.add(path, content);
                Ok(())
            }
            // The folder is new, so the file system takes two names for the same one.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let why = format!(
                    "its file {} is there twice, with names that are the same on this system",
                    show(path)
                );
                Err(Problem::Refused(why))
            }
            Err(error) => Err(Problem::cache(&place, &error)),
        }
    }

    pub fn hash(&self) -> String {
        self.list.hash()
    }
}

/// Writes a file that wasn't there. Nobody should change it by accident.
fn write_new(place: &Path, content: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create_new(place)?;
    file.write_all(content)?;
    // On Windows, folders with such files are hard to remove.
    if cfg!(unix) {
        let mut permissions = file.metadata()?.permissions();
        permissions.set_readonly(true);
        file.set_permissions(permissions)?;
    }
    Ok(())
}

/// Reads `<object> blob <size>`, the content, and a line break.
fn read_object(output: &mut impl BufRead, size: u64) -> Get<Vec<u8>> {
    let mut read = || -> io::Result<Vec<u8>> {
        let mut line = String::new();
        output.by_ref().take(256).read_line(&mut line)?;
        if !line.trim_end().ends_with(&format!(" blob {size}")) {
            let message = format!("a file can't be read: {}", show(line.trim()));
            return Err(io::Error::other(message));
        }
        let mut content = Vec::new();
        output.by_ref().take(size + 1).read_to_end(&mut content)?;
        if content.pop().is_none() || content.len() as u64 != size {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(content)
    };
    read().map_err(|error| Problem::Git(error.to_string()))
}

/// The hash of files: of a list with the hash and path of each, sorted by path.
#[derive(Default)]
pub(crate) struct HashList(String);

impl HashList {
    pub fn add(&mut self, path: &str, content: &[u8]) {
        self.0 += &format!("{}  {path}\n", sha256::hex(content));
    }

    pub fn hash(&self) -> String {
        format!("sha256:{}", sha256::hex(self.0.as_bytes()))
    }
}

/// Whether a text can be the name of a commit, and nothing else to `git`.
pub(crate) fn is_object_name(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

// The command.

/// `git` in no repository, whatever the current folder is.
fn plain_git() -> Command {
    // Nothing can be there, because our own program isn't a folder.
    let program = env::current_exe().unwrap_or_else(|_| "/dev/null".into());
    let mut command = Command::new("git");
    command
        .env("GIT_DIR", program.join("no-repository"))
        .stdin(Stdio::null());
    // It stops at once in a folder that somebody has removed, which can only happen here.
    if cfg!(unix) {
        command.current_dir("/");
    }
    command
}

fn git() -> Command {
    let mut command = plain_git();
    // When this runs inside of a hook, `git` has told its own programs where the repository is.
    let own = |name: &OsStr| {
        let names = [
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_PREFIX",
            "GIT_COMMON_DIR",
            "GIT_NAMESPACE",
            "GIT_SHALLOW_FILE",
            "GIT_QUARANTINE_PATH",
        ];
        names.iter().any(|own| name == *own)
            || name.to_str().is_some_and(|name| {
                name.starts_with("GIT_OBJECT")
                    || name.starts_with("GIT_ALTERNATE")
                    || name.starts_with("GIT_TRACE")
            })
    };
    for (name, _) in env::vars_os().filter(|(name, _)| own(name)) {
        command.env_remove(name);
    }
    command
        // Neither cleans up in the background, in a folder that is about to go, nor runs hooks of the user in it.
        .args(["-c", "gc.auto=0", "-c", "maintenance.auto=false"])
        .args(["-c", "core.hooksPath=/dev/null"])
        // Nobody is asked, neither on the terminal nor in a window. `git` takes the first program for that which is set, and
        // an empty one is none. They would show up for any server that a package of a stranger names, and a script that
        // always gives the same answer would give it to all of them. Helpers for credentials know which server they are for.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "")
        .env("GCM_INTERACTIVE", "never")
        // The same for `ssh`, also with a command of the user. It would take the terminal without `force`, and this program
        // gives no answer.
        .env("SSH_ASKPASS", "false")
        .env("SSH_ASKPASS_REQUIRE", "force")
        // More than the largest file needs. Without it, a commit with a long message takes as much as it wants.
        .env("GIT_ALLOC_LIMIT", "300m")
        .env("LC_ALL", "C");
    // It would count more than the settings.
    command.env_remove("GIT_ALLOW_PROTOCOL");
    // No address has `http`, but a setting of the user can lead from one to a server that speaks nothing else. What a server
    // says can't: with `user`, `git` doesn't follow it from `https` to `http`.
    for rule in [
        "allow=never",
        "https.allow=always",
        "ssh.allow=always",
        "file.allow=always",
        "http.allow=user",
    ] {
        command.args(["-c", &format!("protocol.{rule}")]);
    }
    // Without these, a server that says nothing more is waited for until somebody stops it.
    for (name, value) in [
        ("GIT_HTTP_LOW_SPEED_LIMIT", "100"),
        ("GIT_HTTP_LOW_SPEED_TIME", "60"),
    ] {
        if env::var_os(name).is_none() {
            command.env(name, value);
        }
    }
    // Settings can send any address over SSH.
    if uses_plain_ssh() {
        let ssh = "ssh -oBatchMode=yes -oConnectTimeout=60 -oServerAliveInterval=30";
        command.env("GIT_SSH_COMMAND", ssh);
    }
    command
}

/// Whether the user hasn't chosen another program for SSH, or other options.
fn uses_plain_ssh() -> bool {
    static PLAIN: OnceLock<bool> = OnceLock::new();
    *PLAIN.get_or_init(|| {
        let has = |name| env::var_os(name).is_some_and(|value: OsString| !value.is_empty());
        let setting = plain_git()
            .args(["config", "--get", "core.sshCommand"])
            .output();
        !has("GIT_SSH_COMMAND")
            && !has("GIT_SSH")
            && setting.is_ok_and(|output| output.stdout.trim_ascii().is_empty())
    })
}

/// Runs `git` and gives what it writes.
pub(crate) fn run(command: &mut Command, limits: &Limits) -> Get<Vec<u8>> {
    let ended = process::run(command, limits, MOST_LISTED)?;
    if ended.output.len() as u64 > MOST_LISTED {
        return Err(Problem::Refused("it has too many tags".into()));
    }
    if ended.is_success {
        return Ok(ended.output);
    }
    Err(Problem::Git(first_error(&ended.errors)))
}

/// Waits for the end, and says whether it was a good one.
fn end(mut child: Child, stop: bool) -> bool {
    if stop {
        let _ = child.kill();
    }
    child.wait().is_ok_and(|status| status.success())
}

/// The line that says what is wrong. Others say what to try with `git`, or come from the server.
pub(crate) fn first_error(text: &[u8]) -> String {
    let text = String::from_utf8_lossy(text);
    let lines = || text.lines().map(str::trim).filter(|line| !line.is_empty());
    let mark = |line: &&str| line.starts_with("fatal: ") || line.starts_with("error: ");
    // What SSH says comes first, and `git` only adds that it could not read.
    let reason = lines().find(|line| {
        line.contains("Permission denied") || line.contains("Host key verification failed")
    });
    let line = reason
        .or_else(|| lines().find(mark))
        .or_else(|| lines().next());
    let line = line.unwrap_or("it stopped without a message");
    let line = line
        .trim_start_matches("fatal: ")
        .trim_start_matches("error: ");
    // In this order, because half of an address doesn't show where the password ends.
    brief(&without_password(line))
}

/// Takes names and passwords out of the addresses in a text.
pub(crate) fn without_password(text: &str) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (before, after) = rest.split_at(at + 3);
        result.push_str(before);
        let end = after
            .find(|c: char| c == '/' || c.is_whitespace() || "'\"`".contains(c))
            .unwrap_or(after.len());
        let host = &after[..end];
        result.push_str(host.rsplit_once('@').map_or(host, |(_, host)| host));
        rest = &after[end..];
    }
    result + rest
}
