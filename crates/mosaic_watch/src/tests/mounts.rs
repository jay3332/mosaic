//! Disks that come and go, and single files that are mounted, as containers have them.
//!
//! Only an administrator may mount something. But anybody can be one in a space of his own, if the system allows that, and what he mounts there is
//! gone with it. So each test starts itself again in such a space.

use std::process::Command;

use super::*;

const INSIDE: &str = "MOSAIC_MOUNTS";

/// Whether this is the inner one. Otherwise this starts it, and what is wrong there is wrong here.
fn is_inside(test: &str) -> bool {
    if std::env::var_os(INSIDE).is_some() {
        return true;
    }
    let alone = || {
        let mut command = Command::new("unshare");
        command.args(["--user", "--map-root-user", "--mount"]);
        command
    };
    let is_allowed = alone().arg("true").output();
    if !is_allowed.is_ok_and(|output| output.status.success()) {
        return false;
    }
    let mut again = alone();
    again.arg(std::env::current_exe().unwrap());
    again
        .args(["--exact", test, "--nocapture"])
        .env(INSIDE, "1");
    let output = again.output().unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let is_right = output.status.success() && text(&output.stdout).contains("1 passed");
    assert!(is_right, "{}{}", text(&output.stdout), text(&output.stderr));
    false
}

#[track_caller]
fn run(command: &str, args: &[&Path]) {
    let status = Command::new(command).args(args).status().unwrap();
    assert!(status.success(), "{command} {args:?}");
}

#[test]
fn a_disk_goes_and_comes_back() {
    if !is_inside("tests::mounts::a_disk_goes_and_comes_back") {
        return;
    }
    let folder = Folder::new(&[]);
    // Spaces are written in another way in the list of what is mounted.
    let disk = folder.at("my disk");
    fs::create_dir(&disk).unwrap();
    let kind = Path::new("tmpfs");
    let mount = || run("mount", &[Path::new("-t"), kind, kind, &disk]);
    mount();
    folder.write("my disk/app/mosaic.toml", "one");
    folder.write("my disk/app/src/a.mos", "one");
    let mut listener = folder.listen(&["my disk/app/mosaic.toml", "my disk/app/src"]);
    for text in ["two", "three"] {
        run("umount", &[&disk]);
        folder.hears(&mut listener, &["my disk/app/src/a.mos"]);
        mount();
        folder.write("my disk/app/src/a.mos", text);
        folder.hears(&mut listener, &["my disk/app/src/a.mos"]);
        folder.write("my disk/app/src/a.mos", "four");
        folder.hears(&mut listener, &["my disk/app/src/a.mos"]);
        assert!(listener.hears_all());
    }
    // And over a folder in which there is something already.
    let other = folder.at("my disk/app/src");
    run("mount", &[Path::new("-t"), kind, kind, &other]);
    folder.hears(&mut listener, &["my disk/app/src/a.mos"]);
    folder.write("my disk/app/src/b.mos", "one");
    folder.hears(&mut listener, &["my disk/app/src/b.mos"]);
    run("umount", &[&other]);
    run("umount", &[&disk]);
}

/// Who writes it by its other path does that in a folder that nobody follows.
#[test]
fn a_single_file_is_mounted() {
    if !is_inside("tests::mounts::a_single_file_is_mounted") {
        return;
    }
    let folder = Folder::new(&["host/a.mos", "app/src/a.mos", "app/src/note.txt"]);
    let (host, app) = (folder.at("host/a.mos"), folder.at("app/src/a.mos"));
    let mut listener = folder.listen(&["app/src"]);
    let mount = |to: &Path| run("mount", &[Path::new("--bind"), &host, to]);
    // One that doesn't count.
    mount(&folder.at("app/src/note.txt"));
    folder.hears(&mut listener, &["app/src"]);
    assert!(listener.hears_all());
    mount(&app);
    folder.hears(&mut listener, &["app/src/a.mos"]);
    assert!(!listener.hears_all());
    // The same if it is named itself.
    listener.follow(folder.places(&["app/src/a.mos"]));
    assert!(!listener.hears_all());
    run("umount", &[&app]);
    folder.hears(&mut listener, &["app/src/a.mos"]);
    assert!(listener.hears_all());
    run("umount", &[&folder.at("app/src/note.txt")]);
}
