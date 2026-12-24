//! What depends on the settings of the user. Each test starts itself again with other variables.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;
use std::{env, fs, thread};

use mosaic_base::{FileId, SourceMap};

use super::stores::Folder;
use crate::git::{first_error, run, without_password};
use crate::{Packages, Problem, Resolver, Sources, Store, Version};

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
        .env("GIT_CONFIG_NOSYSTEM", "1");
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

/// SSH would ask on the terminal, for several repositories at once.
#[test]
#[cfg(unix)]
fn ssh_never_asks() {
    use std::os::unix::fs::PermissionsExt;
    if is_child() {
        let store = Store {
            cache: PathBuf::from(variable("AT")).join("cache"),
            offline: false,
        };
        let expected = "git@example.invalid: Permission denied (publickey).";
        for url in [
            "git@example.invalid:ana/charts",
            "ssh://git@example.invalid/ana/charts",
        ] {
            let found = store.versions(url);
            assert_eq!(found, Err(Problem::Git(expected.to_owned())));
        }
        return;
    }
    let folder = Folder::new("ssh");
    folder.write(
        "bin/ssh",
        "#!/bin/sh\nprintf '%s ' \"$@\" >> \"$AT/calls\"\necho >> \"$AT/calls\"\n\
         echo 'git@example.invalid: Permission denied (publickey).' >&2\nexit 255\n",
    );
    let permissions = fs::Permissions::from_mode(0o755);
    fs::set_permissions(folder.at("bin/ssh"), permissions).unwrap();
    let path = env::var_os("PATH").unwrap();
    let folders = [folder.at("bin")]
        .into_iter()
        .chain(env::split_paths(&path));
    let path = env::join_paths(folders).unwrap();
    folder.write("settings", "");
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
    assert_eq!(calls.lines().count(), 2);
    assert!(
        calls.lines().all(|line| line.contains("-oBatchMode=yes")),
        "{calls}"
    );
    // Whoever has chosen something keeps it.
    let calls = run(&[("GIT_SSH_COMMAND", Path::new("ssh -v"))]);
    assert!(
        calls
            .lines()
            .all(|line| line.contains("-v") && !line.contains("Batch")),
        "{calls}"
    );
    folder.write("settings", "[core]\n\tsshCommand = ssh -4\n");
    let calls = run(&[]);
    assert!(
        calls
            .lines()
            .all(|line| line.contains("-4") && !line.contains("Batch")),
        "{calls}"
    );
}

#[test]
fn a_server_that_sends_too_much() {
    let folder = Folder::new("much");
    fs::create_dir_all(folder.at("grows")).unwrap();
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(200));
            fs::write(folder.at("grows/pack"), vec![0; 3 << 20]).unwrap();
        });
        // This waits for more to read, and nobody writes.
        let mut command = Command::new(if cfg!(windows) { "ping" } else { "sleep" });
        command.args(if cfg!(windows) {
            &["-n", "60", "127.0.0.1"][..]
        } else {
            &["60"]
        });
        let found = run(&mut command, Some((&folder.at("grows"), 2 << 20)));
        let expected = "it sends more than 2 MB".to_owned();
        assert_eq!(found, Err(Problem::Refused(expected)));
    });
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
    assert_eq!(
        without_password("https://token@a.b/c?d=e@f and ssh://git@h/x"),
        "https://a.b/c?d=e@f and ssh://h/x"
    );
    assert_eq!(without_password("a://b"), "a://b");
}
