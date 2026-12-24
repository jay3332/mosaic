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
use std::sync::OnceLock;
use std::time::Duration;
use std::{env, fs, io, thread};

use super::Problem;
use super::sha256;
use super::tree::{Entry, Tree, brief, show};
use super::version::Version;

type Get<T> = Result<T, Problem>;

/// The most that a repository can send for the versions that are fetched together.
const MOST_DOWNLOADED: u64 = 512 << 20;
/// The most that the list of its tags can have.
const MOST_LISTED: u64 = 32 << 20;

/// The tags of a repository that name versions, with the commit of each.
pub(crate) struct Tags(BTreeMap<String, String>);

impl Tags {
    pub fn of(url: &str) -> Get<Self> {
        let output = run(git().args(["ls-remote", "--tags", "--", url]), None)?;
        let mut tags = BTreeMap::new();
        for line in String::from_utf8_lossy(&output).lines() {
            let Some((object, name)) = line.split_once('\t') else {
                continue;
            };
            let name = name.strip_prefix("refs/tags/").unwrap_or(name);
            // A tag with a message is an object of its own, and `^{}` stands for the commit behind it. It comes later.
            let name = name.strip_suffix("^{}").unwrap_or(name);
            if Version::of_tag(name).is_some() {
                tags.insert(name.to_owned(), object.to_owned());
            }
        }
        Ok(Self(tags))
    }

    /// All versions, from the oldest to the newest.
    pub fn versions(&self) -> Vec<Version> {
        let mut versions: Vec<Version> = self
            .0
            .keys()
            .filter_map(|tag| Version::of_tag(tag))
            .collect();
        versions.sort_unstable();
        versions.dedup();
        versions
    }

    /// The tag for a version, and the object that it names.
    pub fn find(&self, version: Version) -> Get<(&str, &str)> {
        let mut found = self
            .0
            .iter()
            .filter(|(tag, _)| Version::of_tag(tag) == Some(version));
        let Some((tag, commit)) = found.next() else {
            return Err(Problem::NoTag(self.versions()));
        };
        match found.find(|(_, other)| *other != commit) {
            Some((other, _)) => Err(Problem::TwoTags(tag.clone(), other.clone())),
            None => Ok((tag, commit)),
        }
    }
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
        run(command.arg(&folder), None)?;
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
            let commit = run(
                self.git().args(["rev-parse", "--verify", "--quiet", &name]),
                None,
            );
            let commit = commit.map_err(|_| {
                Problem::Refused(format!("its tag {} doesn't name a commit", show(tags[at])))
            })?;
            Ok(String::from_utf8_lossy(&commit).trim().to_owned())
        });
        commits.collect()
    }

    /// Fetches commits, whether tags still name them or not. Those that are gone are missing afterwards.
    pub fn fetch_commits(&self, commits: &[&str]) -> Get<()> {
        let what: Vec<String> = commits.iter().map(|&commit| commit.to_owned()).collect();
        if self.fetch(&what, true).is_ok() {
            return Ok(());
        }
        // One of them is gone, or the server doesn't give out any commit. All of them give out branches and tags.
        let all = ["+refs/tags/*:refs/tags/*", "+refs/heads/*:refs/heads/*"];
        self.fetch(&all.map(str::to_owned), false)
    }

    pub fn has(&self, commit: &str) -> bool {
        let name = format!("{commit}^{{commit}}");
        is_object_name(commit) && run(self.git().args(["cat-file", "-e", &name]), None).is_ok()
    }

    /// `shallow`: without the history.
    fn fetch(&self, what: &[String], shallow: bool) -> Get<()> {
        let mut command = self.git();
        command.args(["fetch", "--quiet", "--no-tags", "--no-recurse-submodules"]);
        if shallow {
            command.arg("--depth=1");
        }
        command.arg("--").arg(self.url).args(what);
        run(&mut command, Some((&self.folder, MOST_DOWNLOADED))).map(drop)
    }

    /// Lists the files of a commit. `-t` names the folders, too, so that they can be counted.
    pub fn list(&self, commit: &str) -> Get<Vec<Entry>> {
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
        Ok(tree.files)
    }

    /// Writes files into a new folder, and gives the hash of all of them.
    pub fn write(&self, mut files: Vec<Entry>, folder: &Path) -> Get<String> {
        files.sort_by(|a, b| a.path.cmp(&b.path));
        fs::create_dir_all(folder).map_err(|error| Problem::cache(folder, &error))?;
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
            scope.spawn(move || {
                if let Some(mut stdin) = stdin {
                    let _ = stdin.write_all(objects.as_bytes());
                }
            });
            // Taken in here, so that it is closed after a mistake. Otherwise the other thread could wait forever.
            let mut output = BufReader::new(stdout.expect("it is piped"));
            let mut list = HashList::default();
            let mut made = PathBuf::new();
            for file in &files {
                let content = read_object(&mut output, file.size)?;
                let place = folder.join(&file.path);
                let parent = place.parent().unwrap_or(folder);
                let mut write = || {
                    if made != parent {
                        fs::create_dir_all(parent)?;
                        made = parent.to_owned();
                    }
                    write_new(&place, &content)
                };
                match write() {
                    Ok(()) => list.add(&file.path, &content),
                    // The folder is new, so the file system takes two names for the same one.
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                        let why = format!(
                            "its file {} is there twice, with names that are the same on this system",
                            show(&file.path)
                        );
                        return Err(Problem::Refused(why));
                    }
                    Err(error) => return Err(Problem::cache(&place, &error)),
                }
            }
            Ok(list.hash())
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
        .env("GIT_ALLOW_PROTOCOL", "https:http:ssh:git:file")
        .env("LC_ALL", "C");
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

/// Runs `git` and gives what it writes. If a folder gets larger than is allowed meanwhile, it is stopped.
pub(crate) fn run(command: &mut Command, watched: Option<(&Path, u64)>) -> Get<Vec<u8>> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| cannot_start(&error))?;
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    let read = |from: Option<Box<dyn Read + Send>>, most: u64| {
        let mut text = Vec::new();
        if let Some(from) = from {
            let _ = from.take(most).read_to_end(&mut text);
        }
        text
    };
    thread::scope(|scope| {
        let output = scope.spawn(move || {
            let text = read(stdout.map(|out| Box::new(out) as _), MOST_LISTED + 1);
            (text.len() as u64 <= MOST_LISTED).then_some(text)
        });
        // The end says what went wrong, but nobody has to write megabytes for that.
        let errors = scope.spawn(move || read(stderr.map(|out| Box::new(out) as _), 1 << 20));
        let mut wait = Duration::from_millis(1);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(error) => return Err(Problem::Git(error.to_string())),
            }
            thread::sleep(wait);
            wait = (wait * 3 / 2).min(Duration::from_millis(100));
            if let Some((folder, most)) = watched
                && size_of(folder) > most
            {
                end(child, true);
                let most = most >> 20;
                return Err(Problem::Refused(format!("it sends more than {most} MB")));
            }
        };
        let (output, errors) = (output.join(), errors.join());
        let Some(output) = output.ok().flatten() else {
            return Err(Problem::Refused("it has too many tags".into()));
        };
        if status.success() {
            return Ok(output);
        }
        Err(Problem::Git(first_error(&errors.unwrap_or_default())))
    })
}

/// Waits for the end, and says whether it was a good one.
fn end(mut child: Child, stop: bool) -> bool {
    if stop {
        let _ = child.kill();
    }
    child.wait().is_ok_and(|status| status.success())
}

fn cannot_start(error: &io::Error) -> Problem {
    match error.kind() {
        io::ErrorKind::NotFound => Problem::NoGit,
        _ => Problem::Git(error.to_string()),
    }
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
    without_password(&brief(line))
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

/// The size of all files in a folder.
fn size_of(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|entry| match entry.metadata() {
            Ok(about) if about.is_dir() => size_of(&entry.path()),
            Ok(about) => about.len(),
            Err(_) => 0,
        })
        .sum()
}
