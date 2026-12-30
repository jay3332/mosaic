//! What depends on the settings of the user. Each test starts itself again with other variables.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use mosaic_base::{FileId, SourceMap};

use super::stores::Folder;
use crate::git::{first_error, run, without_password};
use crate::process::Limits;
use crate::{LockedVersion, Packages, Problem, Resolver, Sources, Store, Version};

/// Runs a test of this module as a process of its own.
fn again(test: &str, variables: &[(&str, &Path)]) -> Output {
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .args([
            "--exact",
            &format!("tests::settings::{test}"),
            "--nocapture",
        ])
        .env("CHILD", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("GIT_ASKPASS")
        .env_remove("SSH_ASKPASS");
    for (name, value) in variables {
        command.env(name, value);
    }
    command.output().unwrap()
}

fn is_child() -> bool {
    env::var_os("CHILD").is_some()
}

fn variable(name: &str) -> String {
    env::var(name).unwrap()
}

#[track_caller]
fn assert_fine(output: &Output) {
    let texts = [&output.stdout, &output.stderr].map(|text| String::from_utf8_lossy(text));
    assert!(output.status.success(), "{}{}", texts[0], texts[1]);
}

pub(super) struct Texts(pub SourceMap);

impl Sources for Texts {
    fn add(&mut self, _: &Path, shown: &str, text: &str) -> FileId {
        self.0.add(shown, text)
    }
}

fn packages(folder: &Path, cache: &Path) -> Packages {
    let resolver = Resolver {
        store: Store {
            cache: cache.to_owned(),
            offline: false,
            files: None,
        },
        save_lock: true,
    };
    resolver.packages(folder, &mut Texts(SourceMap::new()))
}

fn messages(packages: &Packages) -> Vec<&str> {
    let diagnostics = packages.diagnostics.iter();
    diagnostics.map(|one| &*one.message).collect()
}

fn manifest(name: &str, dependencies: &[(&str, &str)]) -> String {
    let mut text = format!("name = \"{name}\"\nversion = \"1.0.0\"\n\n[dependencies]\n");
    for (name, url) in dependencies {
        text += &format!("{name} = {{ git = \"{url}\", version = \"1\" }}\n");
    }
    text
}

/// Settings that send an address on the network to a folder here.
fn redirect(folder: &Folder) -> PathBuf {
    let text = format!(
        "[url \"{}/\"]\n\tinsteadOf = https://example.invalid/\n",
        folder.url("")
    );
    folder.write("settings", &text);
    folder.at("settings")
}

#[test]
fn a_package_from_the_network_leads_to_no_folder() {
    if is_child() {
        let at = PathBuf::from(variable("AT"));
        let found = packages(&at.join("app"), &at.join("cache"));
        assert_eq!(
            messages(&found),
            ["`far 1.0.0` can't be used: its dependency `secret` is a folder"]
        );
        assert!(!at.join("app/mosaic.lock").exists());
        // One in a folder may lead to others.
        let found = packages(&at.join("near"), &at.join("cache"));
        assert_eq!(messages(&found), [""; 0]);
        assert_eq!(found.list.len(), 3);
        return;
    }
    let folder = Folder::new("far");
    folder.write("secret/mosaic.toml", &manifest("secret", &[]));
    folder.commit("secret", &["1.0.0"]);
    let secret = folder.url("secret");
    folder.write("far/mosaic.toml", &manifest("far", &[("secret", &secret)]));
    folder.commit("far", &["1.0.0"]);
    let far = "https://example.invalid/far";
    folder.write("app/mosaic.toml", &manifest("app", &[("far", far)]));
    let near = folder.url("far");
    folder.write("near/mosaic.toml", &manifest("near", &[("far", &near)]));
    let settings = redirect(&folder);
    let output = again(
        "a_package_from_the_network_leads_to_no_folder",
        &[("AT", &folder.at("")), ("GIT_CONFIG_GLOBAL", &settings)],
    );
    assert_fine(&output);
}

/// `git` runs hooks of the user in every repository, if there is a folder for them.
#[test]
#[cfg(unix)]
fn nothing_runs() {
    use std::os::unix::fs::PermissionsExt;
    if is_child() {
        let at = PathBuf::from(variable("AT"));
        let store = Store {
            cache: at.join("cache"),
            offline: false,
            files: None,
        };
        let files = store.get(&variable("URL"), &[(Version::new(1, 0, 0), None)]);
        // Attributes would take the file out or change it.
        let folder = &files[0].as_ref().unwrap().folder;
        assert_eq!(fs::read(folder.join("a.txt")).unwrap(), b"$Id$\n");
        return;
    }
    let folder = Folder::new("runs");
    folder.write("charts/a.txt", "$Id$\n");
    folder.write("charts/.gitattributes", "* ident filter=evil eol=crlf\n");
    folder.commit("charts", &["1.0.0"]);
    let ran = folder.at("ran");
    let script = format!("#!/bin/sh\necho \"$0\" >> '{}'\n", ran.display());
    for name in ["reference-transaction", "post-checkout", "pre-auto-gc"] {
        let path = format!("hooks/{name}");
        folder.write(&path, &script);
        let permissions = fs::Permissions::from_mode(0o755);
        fs::set_permissions(folder.at(&path), permissions).unwrap();
    }
    let settings = format!(
        "[core]\n\thooksPath = {}\n[filter \"evil\"]\n\tsmudge = touch '{}'\n\trequired = true\n",
        folder.at("hooks").display(),
        ran.display()
    );
    folder.write("settings", &settings);
    let output = again(
        "nothing_runs",
        &[
            ("AT", &folder.at("")),
            ("URL", Path::new(&folder.url("charts"))),
            ("GIT_CONFIG_GLOBAL", &folder.at("settings")),
        ],
    );
    assert_fine(&output);
    assert!(!ran.exists(), "{}", fs::read_to_string(ran).unwrap());
}

/// The folder of the project is somebody else's, too. `git` would take it for a repository, and its settings name programs.
#[test]
fn settings_in_the_current_folder_mean_nothing() {
    if is_child() {
        let at = PathBuf::from(variable("AT"));
        let project = at.join(variable("PROJECT"));
        env::set_current_dir(&project).unwrap();
        if cfg!(unix) && project.ends_with("removed") {
            fs::remove_dir(&project).unwrap();
        }
        let store = Store {
            cache: at.join("cache"),
            offline: false,
            files: None,
        };
        // With settings that count, this names a program that `git` starts instead of `ssh`.
        assert!(store.versions("ssh://git@example.invalid/x").is_err());
        let versions = store.versions(&variable("URL"));
        assert_eq!(versions, Ok(vec![Version::new(1, 0, 0)]));
        let files = store.get(&variable("URL"), &[(Version::new(1, 0, 0), None)]);
        files[0].as_ref().unwrap();
        return;
    }
    let folder = Folder::new("around");
    folder.write("charts/a.txt", "");
    folder.commit("charts", &["1.0.0"]);
    let ran = folder.at("ran");
    let ran = ran.to_string_lossy().replace('\\', "/");
    let evil = |bare| format!("[core]\n\tbare = {bare}\n\tsshCommand = \"touch '{ran}';false\"\n");
    // A repository inside of the project, which `git clone` brings along, and one that was unpacked with it.
    for (place, bare) in [("bare", true), ("unpacked/.git", false)] {
        folder.write(&format!("{place}/config"), &evil(bare));
        folder.write(&format!("{place}/HEAD"), "ref: refs/heads/main\n");
        folder.write(&format!("{place}/objects/x"), "");
        folder.write(&format!("{place}/refs/x"), "");
    }
    // One that can't be read has nothing to do with the packages.
    folder.write("broken/.git/config", "[core\n");
    folder.write("broken/.git/HEAD", "ref: refs/heads/main\n");
    folder.write("broken/.git/objects/x", "");
    folder.write("broken/.git/refs/x", "");
    folder.write("moved/.git", "gitdir: /gone/.git/worktrees/x\n");
    fs::create_dir(folder.at("removed")).unwrap();
    folder.write("settings", "");
    for project in ["bare", "unpacked", "broken", "moved", "removed"] {
        let _ = fs::remove_dir_all(folder.at("cache"));
        let output = again(
            "settings_in_the_current_folder_mean_nothing",
            &[
                ("AT", &folder.at("")),
                ("PROJECT", Path::new(project)),
                ("URL", Path::new(&folder.url("charts"))),
                ("GIT_CONFIG_GLOBAL", &folder.at("settings")),
            ],
        );
        assert!(!folder.at("ran").exists(), "{project}");
        assert_fine(&output);
    }
}

/// SSH would ask on the terminal, for several repositories at once.
#[test]
#[cfg(unix)]
fn ssh_never_asks() {
    use std::os::unix::fs::PermissionsExt;
    if is_child() {
        let store = Store {
            cache: PathBuf::from(variable("AT")).join("cache"),
            offline: false,
            files: None,
        };
        let expected = "git@example.invalid: Permission denied (publickey).";
        for url in [
            "git@example.invalid:ana/charts",
            "ssh://git@example.invalid/ana/charts",
            // The settings below send it over SSH, as many have it for private repositories.
            "https://example.invalid/ana/charts",
        ] {
            let found = store.versions(url);
            assert_eq!(found, Err(Problem::Git(expected.to_owned())));
        }
        return;
    }
    let folder = Folder::new("ssh");
    folder.write(
        "bin/ssh",
        "#!/bin/sh\necho \"$@\" \"asks=$SSH_ASKPASS_REQUIRE,$SSH_ASKPASS\" >> \"$AT/calls\"\n\
         echo 'git@example.invalid: Permission denied (publickey).' >&2\nexit 255\n",
    );
    let permissions = fs::Permissions::from_mode(0o755);
    fs::set_permissions(folder.at("bin/ssh"), permissions).unwrap();
    let path = env::var_os("PATH").unwrap();
    let folders = [folder.at("bin")]
        .into_iter()
        .chain(env::split_paths(&path));
    let path = env::join_paths(folders).unwrap();
    let over_ssh = "[url \"git@example.invalid:\"]\n\tinsteadOf = https://example.invalid/\n";
    folder.write("settings", over_ssh);
    let settings = folder.at("settings");
    let run = |own: &[(&str, &Path)]| {
        let _ = fs::remove_file(folder.at("calls"));
        let at = folder.at("");
        let mut variables = vec![
            ("AT", &*at),
            ("PATH", Path::new(&path)),
            ("GIT_CONFIG_GLOBAL", &*settings),
        ];
        variables.extend(own);
        assert_fine(&again("ssh_never_asks", &variables));
        fs::read_to_string(folder.at("calls")).unwrap()
    };
    let calls = run(&[]);
    assert_eq!(calls.lines().count(), 3);
    assert!(
        calls.lines().all(|line| line.contains("-oBatchMode=yes")),
        "{calls}"
    );
    // Whoever has chosen something keeps it, and isn't asked either.
    let is_kept = |calls: &str, option: &str| {
        let mut lines = calls.lines();
        lines.all(|line| {
            line.contains(option) && !line.contains("Batch") && line.ends_with(" asks=force,false")
        })
    };
    let own = Path::new("ssh -v");
    let calls = run(&[("GIT_SSH_COMMAND", own), ("SSH_ASKPASS", own)]);
    assert!(is_kept(&calls, "-v"), "{calls}");
    folder.write(
        "settings",
        &format!("{over_ssh}[core]\n\tsshCommand = ssh -4\n"),
    );
    let calls = run(&[]);
    assert!(is_kept(&calls, "-4"), "{calls}");
}

/// A server on this computer that gives the same answer to everything.
struct Server {
    address: String,
    asked: thread::JoinHandle<Vec<String>>,
}

impl Server {
    fn new(answer: &'static str) -> Self {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap().to_string();
        let asked = thread::spawn(move || {
            let mut asked = Vec::new();
            for connection in server.incoming() {
                let mut connection = connection.unwrap();
                let lines = BufReader::new(connection.try_clone().unwrap()).lines();
                let mut lines = lines.map_while(|line| line.ok().filter(|line| !line.is_empty()));
                let first = lines.next().unwrap_or_default();
                if first == "stop" {
                    return asked;
                }
                lines.for_each(drop);
                asked.push(
                    first
                        .split(['?', ' '])
                        .nth(1)
                        .unwrap_or_default()
                        .to_owned(),
                );
                let end = "Content-Length: 0\r\nConnection: close\r\n\r\n";
                connection
                    .write_all(format!("HTTP/1.1 {answer}\r\n{end}").as_bytes())
                    .unwrap();
            }
            asked
        });
        Self { address, asked }
    }

    /// The paths that somebody has asked for.
    fn stop(self) -> Vec<String> {
        let mut connection = TcpStream::connect(self.address).unwrap();
        connection.write_all(b"stop\n").unwrap();
        self.asked.join().unwrap()
    }
}

/// `git` follows servers to other addresses, and from there on anybody could have written what comes.
#[test]
fn a_server_that_leads_to_http() {
    if is_child() {
        let store = Store {
            cache: PathBuf::from(variable("AT")).join("cache"),
            offline: false,
            files: None,
        };
        let found = store.versions("https://example.invalid/charts");
        assert!(matches!(found, Err(Problem::Git(_))), "{found:?}");
        return;
    }
    let folder = Folder::new("leads-to-http");
    let server = Server::new("301 Moved Permanently\r\nLocation: /other");
    // The way for whoever has a server without encryption. It also shows that a server isn't followed from there.
    let settings = format!(
        "[url \"http://{}/\"]\n\tinsteadOf = https://example.invalid/\n",
        server.address
    );
    folder.write("settings", &settings);
    for (name, value) in [("OTHER", ""), ("GIT_ALLOW_PROTOCOL", "http:https")] {
        let output = again(
            "a_server_that_leads_to_http",
            &[
                ("AT", &folder.at("")),
                ("GIT_CONFIG_GLOBAL", &folder.at("settings")),
                (name, Path::new(value)),
                ("NO_PROXY", Path::new("*")),
                ("no_proxy", Path::new("*")),
            ],
        );
        assert_fine(&output);
    }
    assert_eq!(server.stop(), ["/charts/info/refs"; 2]);
}

/// A setting that leads there isn't enough for a protocol without encryption that nobody needs any more.
#[test]
fn a_setting_that_leads_to_git() {
    if is_child() {
        let store = Store {
            cache: PathBuf::from(variable("AT")).join("cache"),
            offline: false,
            files: None,
        };
        let found = store.versions("https://example.invalid/charts");
        let Err(Problem::Git(message)) = found else {
            panic!("{found:?}");
        };
        assert!(message.contains("'git' not allowed"), "{message}");
        return;
    }
    let folder = Folder::new("leads-to-git");
    let settings = "[url \"git://127.0.0.1:1/\"]\n\tinsteadOf = https://example.invalid/\n";
    folder.write("settings", settings);
    let output = again(
        "a_setting_that_leads_to_git",
        &[
            ("AT", &folder.at("")),
            ("GIT_CONFIG_GLOBAL", &folder.at("settings")),
        ],
    );
    assert_fine(&output);
}

/// Desktops and editors have programs that ask in a window, and which server wants a password is up to a stranger.
#[test]
#[cfg(unix)]
fn no_window_asks() {
    use std::os::unix::fs::PermissionsExt;
    if is_child() {
        let store = Store {
            cache: PathBuf::from(variable("AT")).join("cache"),
            offline: false,
            files: None,
        };
        let found = store.versions(&variable("URL"));
        assert!(matches!(found, Err(Problem::Git(_))), "{found:?}");
        return;
    }
    let folder = Folder::new("window");
    let asked = folder.at("asked");
    let script = format!("#!/bin/sh\necho \"$1\" >> '{}'\n", asked.display());
    folder.write("ask", &script);
    let ask = folder.at("ask");
    fs::set_permissions(&ask, fs::Permissions::from_mode(0o755)).unwrap();
    let setting = format!("[core]\n\taskPass = {}\n", ask.display());
    for (name, setting) in [
        ("SSH_ASKPASS", ""),
        ("GIT_ASKPASS", ""),
        ("OTHER", &*setting),
    ] {
        folder.write("settings", setting);
        let server = Server::new("401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\"");
        let url = format!("http://{}/ana/charts", server.address);
        let output = again(
            "no_window_asks",
            &[
                ("AT", &folder.at("")),
                ("URL", Path::new(&url)),
                ("GIT_CONFIG_GLOBAL", &folder.at("settings")),
                (name, &ask),
                ("DISPLAY", Path::new(":0")),
                ("NO_PROXY", Path::new("*")),
                ("no_proxy", Path::new("*")),
            ],
        );
        let questions = fs::read_to_string(&asked).unwrap_or_default();
        assert_eq!(questions, "", "{name}");
        assert_fine(&output);
        // Once, because nobody has a password.
        assert_eq!(server.stop(), ["/ana/charts/info/refs"]);
    }
}

/// A moment without a network isn't a reason to fetch the whole history, and nothing that is wrong with a tag.
#[test]
#[cfg(unix)]
fn a_moment_without_a_network() {
    use std::os::unix::fs::PermissionsExt;
    if is_child() {
        let store = Store {
            cache: PathBuf::from(variable("AT")).join("cache"),
            offline: false,
            files: None,
        };
        let locked = LockedVersion {
            git: variable("URL"),
            version: Version::new(1, 0, 0),
            commit: "1".repeat(40),
            hash: String::new(),
        };
        let locked = (variable("FAILS") != "rev-parse").then_some(&locked);
        let files = store.get(&variable("URL"), &[(Version::new(1, 0, 0), locked)]);
        let expected = Problem::Git("Could not resolve host: x".to_owned());
        assert_eq!(files, [Err(expected)]);
        return;
    }
    let folder = Folder::new("moment");
    folder.write("charts/a.txt", "");
    folder.commit("charts", &["1.0.0"]);
    let path = env::var_os("PATH").unwrap();
    let script = "#!/bin/sh\ncase \"$*\" in *\" $FAILS \"*)\n\
                  echo \"$FAILS\" >> \"$AT/calls\"\n\
                  echo 'fatal: Could not resolve host: x' >&2; exit 128;; esac\n\
                  PATH=$OLD exec git \"$@\"\n";
    folder.write("bin/git", script);
    let permissions = fs::Permissions::from_mode(0o755);
    fs::set_permissions(folder.at("bin/git"), permissions).unwrap();
    let mut new_path = folder.at("bin").into_os_string();
    new_path.push(":");
    new_path.push(&path);
    folder.write("settings", "");
    for fails in ["fetch", "rev-parse", "ls-remote"] {
        let output = again(
            "a_moment_without_a_network",
            &[
                ("AT", &folder.at("")),
                ("URL", Path::new(&folder.url("charts"))),
                ("GIT_CONFIG_GLOBAL", &folder.at("settings")),
                ("PATH", Path::new(&new_path)),
                ("OLD", Path::new(&path)),
                ("FAILS", Path::new(fails)),
            ],
        );
        assert_fine(&output);
        let calls = fs::read_to_string(folder.at("calls")).unwrap();
        assert_eq!(calls, format!("{fails}\n"));
        fs::remove_file(folder.at("calls")).unwrap();
    }
}

/// Whoever can write into the cache decides what is built, so it is never a folder that belongs to everybody. And it is the
/// same one wherever this is started.
#[test]
#[cfg(all(unix, not(target_os = "macos")))]
fn places_of_the_cache() {
    use crate::default_cache;

    if is_child() {
        env::set_current_dir(variable("AT")).unwrap();
        println!("cache={}", default_cache().display());
        let store = Store {
            cache: default_cache(),
            offline: false,
            files: None,
        };
        let files = store.get(&variable("URL"), &[(Version::new(1, 0, 0), None)]);
        match &files[0] {
            Ok(files) => println!("folder={}", files.folder.display()),
            Err(problem) => println!("problem={problem}"),
        }
        return;
    }
    let folder = Folder::new("places");
    folder.write("charts/a.txt", "");
    folder.commit("charts", &["1.0.0"]);
    folder.write("settings", "");
    let nothing = "there is no place for its files, and `MOSAIC_CACHE` can name one";
    let at = folder.at("").display().to_string();
    let at = at.trim_end_matches('/');
    for (cache, xdg, home, expected) in [
        ("/m", "/x", "/h", format!("{at}/m")),
        ("", "/x", "/h", format!("{at}/x/mosaic")),
        ("", "", "/h", format!("{at}/h/.cache/mosaic")),
        // The standard for this variable says that one from here doesn't count.
        ("", "x", "/h", format!("{at}/h/.cache/mosaic")),
        ("", "", "", String::new()),
        ("", "", "h", String::new()),
        // From where it is started, which is the most that can be done with it.
        ("-m", "", "", format!("{at}/-m")),
    ] {
        let full = |path: &str| path.replace('/', &format!("{at}/"));
        let [cache, xdg, home] = [cache, xdg, home].map(full);
        let output = again(
            "places_of_the_cache",
            &[
                ("AT", &folder.at("")),
                ("URL", Path::new(&folder.url("charts"))),
                ("GIT_CONFIG_GLOBAL", &folder.at("settings")),
                ("MOSAIC_CACHE", Path::new(&cache)),
                ("XDG_CACHE_HOME", Path::new(&xdg)),
                ("HOME", Path::new(&home)),
            ],
        );
        assert_fine(&output);
        let output = String::from_utf8(output.stdout).unwrap();
        let line = |name: &str| output.lines().find_map(|line| line.strip_prefix(name));
        assert_eq!(line("cache="), Some(&*expected));
        if expected.is_empty() {
            assert_eq!(line("problem="), Some(nothing));
        } else {
            assert!(line("folder=").unwrap().starts_with(&expected), "{output}");
        }
    }
}

/// What the hooks of a server have around them, and what somebody has chosen for new repositories.
#[test]
fn variables_of_git() {
    if is_child() {
        let store = Store {
            cache: PathBuf::from(variable("AT")).join("cache"),
            offline: false,
            files: None,
        };
        let files = store.get(&variable("URL"), &[(Version::new(1, 0, 0), None)]);
        files[0].as_ref().unwrap();
        return;
    }
    let folder = Folder::new("variables");
    folder.write("charts/a.txt", "");
    folder.commit("charts", &["1.0.0"]);
    folder.write("settings", "");
    for (name, value) in [
        ("GIT_QUARANTINE_PATH", "/tmp/x"),
        ("GIT_DEFAULT_HASH", "sha256"),
        ("GIT_DEFAULT_REF_FORMAT", "reftable"),
        ("GIT_DIR", "/tmp/x"),
    ] {
        let _ = fs::remove_dir_all(folder.at("cache"));
        let output = again(
            "variables_of_git",
            &[
                ("AT", &folder.at("")),
                ("URL", Path::new(&folder.url("charts"))),
                ("GIT_CONFIG_GLOBAL", &folder.at("settings")),
                (name, Path::new(value)),
            ],
        );
        assert_fine(&output);
    }
}

/// Something that takes a minute and says nothing.
fn waiting() -> Command {
    let mut command = Command::new(if cfg!(windows) { "ping" } else { "sleep" });
    command.args(if cfg!(windows) {
        &["-n", "60", "127.0.0.1"][..]
    } else {
        &["60"]
    });
    command
}

fn limits(time: Duration, folder: Option<(&Path, u64)>) -> Limits<'_> {
    Limits {
        time,
        memory: 50 << 20,
        folder,
    }
}

const LONG: Duration = Duration::from_secs(3600);

#[test]
fn a_server_that_sends_too_much() {
    let folder = Folder::new("much");
    fs::create_dir_all(folder.at("grows")).unwrap();
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(200));
            fs::write(folder.at("grows/pack"), vec![0; 3 << 20]).unwrap();
        });
        let grows = folder.at("grows");
        let found = run(&mut waiting(), &limits(LONG, Some((&grows, 2 << 20))));
        let expected = "it sends more than 2 MB".to_owned();
        assert_eq!(found, Err(Problem::Refused(expected)));
    });
}

#[test]
fn a_server_that_says_nothing() {
    let start = Instant::now();
    let found = run(&mut waiting(), &limits(Duration::from_millis(100), None));
    let expected = "it takes longer than 0 minutes".to_owned();
    assert_eq!(found, Err(Problem::Refused(expected)));
    assert!(start.elapsed() < Duration::from_secs(30));
}

/// `git` remembers every branch that a server names before it writes the first one.
#[test]
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn a_server_that_fills_the_memory() {
    let mut command = Command::new("sh");
    // Not the shell that is started here, but another one that it starts.
    let inner = "x=$(head -c 100000000 /dev/zero | tr '\\0' a); sleep 60; echo $x";
    command.args(["-c", "sh -c \"$1\"; exit 1", "sh", inner]);
    let found = run(&mut command, &limits(LONG, None));
    let expected = "it takes more than 50 MB of memory".to_owned();
    assert_eq!(found, Err(Problem::Refused(expected)));
}

/// `git` starts others, and it can be a script itself. If they stay, they go on filling the disk.
#[test]
#[cfg(unix)]
fn stopping_stops_everything() {
    let folder = Folder::new("everything");
    let mut command = Command::new("sh");
    let script = "sh -c 'sleep 60; echo x' & echo $! > \"$0\"; wait";
    command.args(["-c", script]).arg(folder.at("number"));
    let found = run(&mut command, &limits(Duration::from_secs(1), None));
    assert!(matches!(found, Err(Problem::Refused(_))), "{found:?}");
    let number = fs::read_to_string(folder.at("number")).unwrap();
    // Those that have ended can still be listed, until somebody asks how it went.
    let is_there = || {
        let mut command = Command::new("ps");
        command.args(["-o", "stat=", "-p", number.trim()]);
        let state = command.output().unwrap().stdout;
        !state.trim_ascii().is_empty() && !state.starts_with(b"Z")
    };
    for _ in 0..100 {
        if !is_there() {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("{number} is still there");
}

/// A helper for credentials can leave an agent in the background, with all that it was given.
#[test]
#[cfg(unix)]
fn nobody_waits_for_the_background() {
    let start = Instant::now();
    let mut command = Command::new("sh");
    command.args(["-c", "sleep 30 & echo out; echo 'fatal: no' >&2; exit $0"]);
    assert_eq!(
        run(command.arg("0"), &limits(LONG, None)),
        Ok(b"out\n".to_vec())
    );
    let mut command = Command::new("sh");
    command.args(["-c", "sleep 30 & echo out; echo 'fatal: no' >&2; exit $0"]);
    let found = run(command.arg("1"), &limits(LONG, None));
    assert_eq!(found, Err(Problem::Git("no".to_owned())));
    assert!(start.elapsed() < Duration::from_secs(20));
}

#[test]
fn what_git_says() {
    let line = |text: &str| first_error(text.as_bytes());
    assert_eq!(line(""), "it stopped without a message");
    assert_eq!(
        line("remote: Hello!\nfatal: repository 'x' not found\nhint: try\n"),
        "repository 'x' not found"
    );
    assert_eq!(
        line("Host key verification failed.\nfatal: Could not read from remote repository.\n"),
        "Host key verification failed."
    );
    // Nothing that a terminal would obey, and no secrets.
    assert_eq!(line("fatal: \u{1b}[2Jgone\u{7}"), "[2Jgone");
    assert_eq!(
        line("fatal: unable to access 'https://ana:secret@example.com/x/': no"),
        "unable to access 'https://example.com/x/': no"
    );
    // Some are longer than what is shown of a line.
    let long = format!("fatal: 'https://ana:{}@a.b/' not found", "x".repeat(1000));
    assert_eq!(line(&long), "'https://a.b/' not found");
    assert_eq!(
        without_password("https://token@a.b/c?d=e@f and ssh://git@h/x"),
        "https://a.b/c?d=e@f and ssh://h/x"
    );
    assert_eq!(without_password("a://b"), "a://b");
}
