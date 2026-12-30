use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::disk::*;

/// A folder that is gone at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("mosaic-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn at(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }

    fn write(&self, path: &str, text: &str) {
        make(self.at(path).parent().unwrap()).unwrap();
        fs::write(self.at(path), text).unwrap();
    }

    /// Everything that is in it, also what is unfinished.
    fn all(&self) -> String {
        fn look(at: &Path, start: &Path, all: &mut Vec<String>) {
            for entry in fs::read_dir(at).unwrap() {
                let path = entry.unwrap().path();
                let name = path.strip_prefix(start).unwrap().to_string_lossy();
                let name = name.replace('\\', "/");
                if fs::symlink_metadata(&path).unwrap().is_dir() {
                    all.push(format!("{name}/"));
                    look(&path, start, all);
                } else {
                    let text = fs::read_to_string(&path).unwrap_or_default();
                    all.push(format!("{name}={text}"));
                }
            }
        }
        let mut all = Vec::new();
        look(&self.0, &self.0, &mut all);
        all.sort();
        all.join(" ")
    }

    fn rename(&self, from: &str, to: &str) -> Result<(), Problem> {
        rename(&self.at(from), &self.at(to), make)
    }

    fn move_over(&self, from: &str, to: &str) -> Result<(), Problem> {
        move_over(&self.at(from), &self.at(to), make)
    }

    fn copy(&self, from: &str, to: &str) -> Result<(), Problem> {
        copy(&self.at(from), &self.at(to), make)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn make(path: &Path) -> std::io::Result<()> {
    fs::create_dir_all(path)
}

fn why(result: Result<(), Problem>) -> String {
    match result.unwrap_err() {
        Problem::Failed(why) => why,
        other => format!("{other:?}"),
    }
}

#[test]
fn parts_of_a_file() {
    let folder = Folder::new("parts");
    folder.write("a", "one\ntwo\r\nthrée\nend");
    let read = |from, to, lines| {
        let part = part(&folder.at("a"), from, to, lines).unwrap();
        String::from_utf8_lossy(&part).into_owned()
    };
    assert_eq!(read(0, 5, false), "one\nt");
    assert_eq!(read(4, 1000, false), "two\r\nthrée\nend");
    assert_eq!(read(-5, 3, false), "one");
    // Behind the end, and backwards.
    assert_eq!(read(19, 25, false), "");
    assert_eq!(read(i64::MAX - 1, i64::MAX, true), "");
    assert_eq!(read(5, 2, true), "");
    // Whole lines: the last break, the next one, and the end.
    assert_eq!(read(0, 5, true), "one\n");
    assert_eq!(read(0, 4, true), "one\n");
    assert_eq!(read(0, 3, true), "one\n");
    assert_eq!(read(4, 8, true), "two\r\n");
    // The end is in the middle of é.
    assert_eq!(read(9, 13, true), "thrée\n");
    assert_eq!(read(16, 17, true), "end");
    assert_eq!(read(16, 19, true), "end");
    assert_eq!(read(16, 100, true), "end");
    // All of it, in parts of every size.
    let all = fs::read_to_string(folder.at("a")).unwrap();
    for size in 1..30 {
        let (mut at, mut found) = (0, String::new());
        loop {
            let part = part(&folder.at("a"), at, at + size, true).unwrap();
            if part.is_empty() {
                break;
            }
            at += part.len() as i64;
            found += std::str::from_utf8(&part).unwrap();
        }
        assert_eq!(found, all, "{size}");
    }

    folder.write("empty", "");
    assert_eq!(part(&folder.at("empty"), 0, 10, true), Ok(Vec::new()));
    let missing = part(&folder.at("missing"), 5, 1, false);
    assert_eq!(missing, Err(Problem::NotFound));
    let too_large = part(&folder.at("a"), 0, 1 << 31, false);
    assert_eq!(
        why(too_large.map(drop)),
        "a part of a file can have 2 GB at most"
    );
    assert_eq!(part(&folder.at("a"), 1, 1 << 31, false).unwrap().len(), 18);
    assert_eq!(
        why(part(&folder.0, 0, 10, false).map(drop)),
        "this is a folder"
    );
}

#[test]
fn a_line_that_is_longer_than_the_part() {
    let folder = Folder::new("long-line");
    let line = "x".repeat(9_000_000) + "\n";
    folder.write("a", &(line.clone() + "second"));
    let first = part(&folder.at("a"), 0, 1000, true).unwrap();
    assert_eq!(first.len(), line.len());
    let second = part(
        &folder.at("a"),
        first.len() as i64,
        i64::from(i32::MAX),
        true,
    );
    assert_eq!(second.unwrap(), b"second");
}

/// No disk of a phone or a Windows computer makes such a file without writing all of it.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_file_of_more_than_4_gb() {
    use std::io::{Seek, Write};
    let folder = Folder::new("huge");
    let mut file = fs::File::create(folder.at("a")).unwrap();
    let at = 5 << 30;
    file.seek(std::io::SeekFrom::Start(at)).unwrap();
    file.write_all(b"\nlast").unwrap();
    assert_eq!(entry(&folder.at("a"), "a").unwrap().size, at + 5);
    let at = at as i64;
    assert_eq!(
        part(&folder.at("a"), at - 1, at + 3, false).unwrap(),
        b"\0\nla"
    );
    assert_eq!(
        part(&folder.at("a"), at + 1, at + 100, true).unwrap(),
        b"last"
    );
}

#[test]
fn what_is_in_a_folder() {
    let folder = Folder::new("entries");
    folder.write("b.txt", "12345");
    folder.write("a/c.txt", "");
    folder.write(".mosaic-1-1.new", "half of a file");
    let shown = |path: &str| {
        let all = entries(&folder.at(path), path).unwrap();
        let one = |e: Entry| format!("{}|{}|{}|{}", e.path, e.name, e.size, e.is_folder);
        all.into_iter().map(one).collect::<Vec<_>>()
    };
    assert_eq!(shown("."), ["a|a|0|true", "b.txt|b.txt|5|false"]);
    assert_eq!(shown("a"), ["a/c.txt|c.txt|0|false"]);
    assert_eq!(shown("a/"), ["a/c.txt|c.txt|0|false"]);
    assert_eq!(
        shown("a/.."),
        ["a/../a|a|0|true", "a/../b.txt|b.txt|5|false"]
    );
    assert_eq!(
        why(entries(&folder.at("b.txt"), "b.txt").map(drop)),
        "this isn't a folder"
    );
    assert_eq!(entries(&folder.at("d"), "d"), Err(Problem::NotFound));

    // The folder of a program that has written nothing yet is there, and empty.
    let none = folder.at("none");
    assert_eq!(entries(&none, ""), Ok(Vec::new()));
    let top = entry(&none, ".").unwrap();
    assert!(top.is_folder && top.name.is_empty() && top.changed.is_none());
    assert_eq!(entry(&none, "none"), Err(Problem::NotFound));
    assert_eq!(
        entry(&folder.at("b.txt/x"), "b.txt/x"),
        Err(Problem::NotFound)
    );

    let file = entry(&folder.at("a/c.txt"), "a/c.txt").unwrap();
    assert_eq!((&*file.path, &*file.name), ("a/c.txt", "c.txt"));
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let now = now.unwrap().as_secs_f64() * 1e3;
    assert!((file.changed.unwrap() - now).abs() < 60_000.0);
    set_time(&folder.at("a/c.txt"), 1_700_000_000_016.0);
    let file = entry(&folder.at("a/c.txt"), "a/c.txt").unwrap();
    assert_eq!(file.changed, Some(1_700_000_000_016.0));
}

#[test]
fn writing_at_the_end() {
    let folder = Folder::new("append");
    append(&folder.at("a/b"), b"one", make).unwrap();
    let about = append(&folder.at("a/b"), b"\0two", make).unwrap();
    assert_eq!(about.len(), 7);
    append(&folder.at("a/b"), b"", make).unwrap();
    assert_eq!(folder.all(), "a/ a/b=one\0two");
    let on_folder = append(&folder.at("a"), b"x", make).map(drop);
    assert_eq!(why(on_folder), "this is a folder");
    let in_file = append(&folder.at("a/b/c"), b"x", make).map(drop);
    assert_eq!(why(in_file), "only a folder can have files in it");
}

#[test]
fn folders_are_made() {
    let folder = Folder::new("folders");
    let made = |path: &str| make_folder(&folder.at(path), make);
    made("a/b/c").unwrap();
    made("a/b").unwrap();
    folder.write("d", "");
    assert_eq!(made("d"), Err(Problem::AlreadyExists));
    assert_eq!(why(made("d/e")), "only a folder can have files in it");
    assert_eq!(folder.all(), "a/ a/b/ a/b/c/ d=");
}

#[test]
fn moving() {
    let folder = Folder::new("move");
    folder.write("a/one", "1");
    folder.write("a/b/two", "2");
    folder.write("three", "3");
    let time = entry(&folder.at("three"), "three").unwrap().changed;
    folder.rename("three", "new/four").unwrap();
    assert_eq!(entry(&folder.at("new/four"), "").unwrap().changed, time);
    folder.rename("a", "new/a").unwrap();
    let there = "new/ new/a/ new/a/b/ new/a/b/two=2 new/a/one=1 new/four=3";
    assert_eq!(folder.all(), there);

    // Nothing is overwritten, and what fails changes nothing.
    let exists = Err(Problem::AlreadyExists);
    fs::create_dir(folder.at("empty")).unwrap();
    assert_eq!(folder.rename("new/four", "new/a/one"), exists);
    assert_eq!(folder.rename("new/four", "new/four"), exists);
    assert_eq!(folder.rename("new/four", "empty"), exists);
    assert_eq!(folder.rename("new/a", "empty"), exists);
    assert_eq!(folder.rename("new/a", "new/four"), exists);
    assert_eq!(folder.rename("nothing", "empty"), Err(Problem::NotFound));
    let itself = "a folder can't be moved into itself";
    assert_eq!(why(folder.rename("new", "new/a/new")), itself);
    assert_eq!(why(folder.rename("new", "new/x/y/z")), itself);
    assert_eq!(why(folder.rename("new", "empty/../new/z")), itself);
    let in_file = folder.rename("new/a", "new/four/x");
    assert_eq!(why(in_file), "only a folder can have files in it");
    // A name that only begins like that of the folder.
    folder.rename("new", "newer").unwrap();
    fs::remove_dir(folder.at("empty")).unwrap();
    assert_eq!(folder.all(), there.replace("new", "newer"));
    // The same name with another letter.
    folder.rename("newer/four", "newer/Four").unwrap();
    let names: Vec<_> = entries(&folder.at("newer"), "newer").unwrap();
    assert!(names.iter().any(|entry| entry.name == "Four") && names.len() == 2);
}

#[test]
fn moving_over_a_file() {
    let folder = Folder::new("over");
    folder.write("old", "1");
    folder.write("new", "2");
    folder.move_over("new", "old").unwrap();
    assert_eq!(folder.all(), "old=2");
    // Where nothing is, it is as without it.
    folder.move_over("old", "a/b").unwrap();
    assert_eq!(folder.all(), "a/ a/b=2");
    folder.move_over("a/b", "a/b").unwrap();
    let exists = Err(Problem::AlreadyExists);
    folder.write("c", "3");
    assert_eq!(folder.move_over("c", "a"), exists);
    assert_eq!(folder.move_over("a", "c"), exists);
    assert_eq!(folder.move_over("nothing", "c"), Err(Problem::NotFound));
    assert_eq!(folder.all(), "a/ a/b=2 c=3");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(folder.at("a/b"), folder.at("link")).unwrap();
        folder.move_over("c", "link").unwrap();
        assert_eq!(folder.all(), "a/ a/b=3 link=3");
    }
}

#[test]
fn moving_to_another_disk() {
    let folder = Folder::new("disks");
    folder.write("a/one", "1");
    folder.write("a/b/two", "2");
    folder.write("three", "3");
    set_time(&folder.at("three"), 1_600_000_000_000.0);
    move_by_copy(&folder.at("three"), &folder.at("four"), false).unwrap();
    let four = entry(&folder.at("four"), "").unwrap();
    assert_eq!(four.changed, Some(1_600_000_000_000.0));
    move_by_copy(&folder.at("a"), &folder.at("c"), true).unwrap();
    assert_eq!(folder.all(), "c/ c/b/ c/b/two=2 c/one=1 four=3");
    // Somebody was faster: the old one is still there, and nothing half.
    let exists = Err(Problem::AlreadyExists);
    folder.write("five", "5");
    let (four, five) = (folder.at("four"), folder.at("five"));
    assert_eq!(move_by_copy(&four, &five, false), exists);
    assert_eq!(move_by_copy(&folder.at("c"), &five, true), exists);
    assert_eq!(folder.all(), "c/ c/b/ c/b/two=2 c/one=1 five=5 four=3");

    // A real one, where there is one.
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let other = Path::new("/dev/shm").join(format!("mosaic-disks-{}", std::process::id()));
        let is_other = fs::metadata("/dev/shm")
            .is_ok_and(|shm| shm.dev() != fs::metadata(&folder.0).unwrap().dev());
        if is_other && fs::create_dir(&other).is_ok() {
            let moved = rename(&folder.at("c"), &other.join("c"), make)
                .and_then(|()| rename(&four, &other.join("four"), make));
            let text = fs::read_to_string(other.join("c/b/two"));
            let _ = fs::remove_dir_all(&other);
            moved.unwrap();
            assert_eq!(text.unwrap(), "2");
            assert_eq!(folder.all(), "five=5");
        }
    }
}

#[test]
fn copying() {
    let folder = Folder::new("copy");
    folder.write("a/one", "1");
    folder.write("a/b/two", "2");
    set_time(&folder.at("a/one"), 1_600_000_000_000.0);
    folder.copy("a", "new/a").unwrap();
    folder.copy("a/one", "one").unwrap();
    let there = "a/ a/b/ a/b/two=2 a/one=1 new/ new/a/ new/a/b/ new/a/b/two=2 new/a/one=1 one=1";
    assert_eq!(folder.all(), there);
    let copied = entry(&folder.at("one"), "").unwrap().changed.unwrap();
    assert!(copied > 1_600_000_001_000.0, "{copied}");

    let exists = Err(Problem::AlreadyExists);
    assert_eq!(folder.copy("one", "one"), exists);
    assert_eq!(folder.copy("a", "a"), exists);
    assert_eq!(folder.copy("one", "a/one"), exists);
    assert_eq!(folder.copy("nothing", "x/y"), Err(Problem::NotFound));
    let itself = "a folder can't be copied into itself";
    assert_eq!(why(folder.copy("a", "a/b/a")), itself);
    assert_eq!(why(folder.copy(".", "x")), itself);
    assert_eq!(folder.all(), there);
    // Outside Windows, this only shows when `x` is there, and it is made for the copy.
    assert_eq!(why(folder.copy("a", "x/../a/b/a")), itself);
    let itself = "a folder can't be moved into itself";
    assert_eq!(why(folder.rename("a", "y/../a/b/a")), itself);
    let _ = fs::remove_dir(folder.at("x"));
    let _ = fs::remove_dir(folder.at("y"));
    assert_eq!(folder.all(), there);
}

#[test]
fn a_folder_is_no_file() {
    let folder = Folder::new("no-file");
    folder.write("a/one", "1");
    let (a, one) = (folder.at("a"), folder.at("a/one"));
    let folder_there = "this is a folder";
    assert_eq!(why(open(&a).map(drop)), folder_there);
    assert_eq!(why(append(&a, b"x", make).map(drop)), folder_there);
    assert_eq!(why(write(&a, b"x", true).map(drop)), folder_there);
    assert_eq!(why(remove(&a)), folder_there);
    let exists = Err(Problem::AlreadyExists);
    assert_eq!(write(&a, b"x", false).map(drop), exists);
    assert_eq!(folder.all(), "a/ a/one=1");
    write(&one, b"2", true).unwrap();
    assert_eq!(folder.all(), "a/ a/one=2");
    remove(&one).unwrap();
    assert_eq!(remove(&one), Err(Problem::NotFound));
    assert_eq!(folder.all(), "a/");
}

/// Whoever opens a pipe waits for somebody at its other end.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn pipes_and_the_like_are_refused() {
    let folder = Folder::new("pipes");
    let pipe = folder.at("pipe");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.unwrap().success());
    let _socket = std::os::unix::net::UnixListener::bind(folder.at("socket")).unwrap();
    let (tell, told) = std::sync::mpsc::channel();
    let places = [pipe.clone(), folder.at("socket"), "/dev/null".into()];
    let to = folder.at("to");
    std::thread::spawn(move || {
        for place in places {
            let all = [
                open(&place).map(drop),
                part(&place, 0, 10, false).map(drop),
                append(&place, b"x", make).map(drop),
                write(&place, b"x", true).map(drop),
                copy(&place, &to, make),
            ];
            tell.send(all.map(why)).unwrap();
        }
    });
    let refused = "this is neither a file nor a folder";
    for _ in 0..3 {
        let all = told.recv_timeout(Duration::from_secs(20)).unwrap();
        assert_eq!(all, [refused; 5]);
    }
    // A folder with one can't be copied, and nothing of it stays.
    let names = || {
        let all = fs::read_dir(&folder.0).unwrap();
        let mut names: Vec<_> = all.map(|file| file.unwrap().file_name()).collect();
        names.sort();
        names
    };
    folder.write("a/b/file", "");
    fs::rename(folder.at("socket"), folder.at("a/b/socket")).unwrap();
    assert_eq!(why(folder.copy("a", "to")), refused);
    assert_eq!(names(), ["a", "pipe"]);
    // Whoever knows what it is can read it until nobody writes any more.
    assert!(is_stream(&pipe) && !is_stream(&folder.0) && !is_stream(&folder.at("a/b/file")));
    std::thread::scope(|scope| {
        let read = scope.spawn(|| stream(&pipe));
        fs::write(&pipe, "through a pipe").unwrap();
        assert_eq!(read.join().unwrap().unwrap(), b"through a pipe");
    });
    assert_eq!(entry(&pipe, "pipe").unwrap().size, 0);
    remove(&pipe).unwrap();
    assert!(!pipe.exists() && !folder.at("to").exists());
}

/// In a folder where others can write, they may put something at the names of unfinished files.
#[cfg(unix)]
#[test]
fn unfinished_files_have_names_that_nobody_knows() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let folder = Folder::new("names");
    folder.write("victim", "precious");
    folder.write("one", "1");
    folder.write("a/two", "2");
    let names = |start: usize| {
        let name = move |n| format!("shared/.mosaic-{}-{n}.new", std::process::id());
        (start..start + 2000).map(name)
    };
    make(&folder.at("shared")).unwrap();
    for name in names(0) {
        symlink(folder.at("victim"), folder.at(&name)).unwrap();
    }
    folder.copy("one", "shared/one").unwrap();
    folder.copy("a", "shared/a").unwrap();
    write(&folder.at("shared/new"), b"new", false).unwrap();
    write(&folder.at("shared/new"), b"newer", true).unwrap();
    for name in names(0) {
        assert!(fs::symlink_metadata(folder.at(&name)).unwrap().is_symlink());
        fs::remove_file(folder.at(&name)).unwrap();
    }
    assert_eq!(
        folder.all(),
        "a/ a/two=2 one=1 shared/ shared/a/ shared/a/two=2 shared/new=newer shared/one=1 victim=precious"
    );
    // What is there already is no new file, and neither is what a link leads to.
    symlink("victim", folder.at("link")).unwrap();
    symlink("nothing", folder.at("broken")).unwrap();
    for name in ["link", "broken", "victim"] {
        let new = new_file(&folder.at(name), true);
        assert_eq!(new.unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
    }
    new_file(&folder.at("private"), true).unwrap();
    let mode = fs::metadata(folder.at("private")).unwrap().permissions();
    assert_eq!(mode.mode() & 0o777, 0o600);
}

/// Attributes such as the tags of the Finder, and the streams that a file can have on Windows.
#[cfg(any(target_os = "macos", windows))]
#[test]
fn what_files_have_besides_comes_along() {
    let folder = Folder::new("besides");
    folder.write("one", "1");
    folder.write("a/two", "2");
    #[cfg(windows)]
    let (set, get) = (
        |path: &str| fs::write(folder.at(&format!("{path}:tag")), "red").unwrap(),
        |path: &str| fs::read_to_string(folder.at(&format!("{path}:tag"))).unwrap(),
    );
    #[cfg(target_os = "macos")]
    let xattr = |words: &[&str], path: &str| {
        let mut command = std::process::Command::new("xattr");
        let ran = command.args(words).arg(folder.at(path)).output().unwrap();
        String::from_utf8(ran.stdout).unwrap().trim().to_owned()
    };
    #[cfg(target_os = "macos")]
    let (set, get) = (
        |path: &str| drop(xattr(&["-w", "org.example.tag", "red"], path)),
        |path: &str| xattr(&["-p", "org.example.tag"], path),
    );
    set("one");
    set("a/two");
    folder.copy("one", "copied").unwrap();
    folder.copy("a", "b").unwrap();
    move_by_copy(&folder.at("one"), &folder.at("moved"), false).unwrap();
    move_by_copy(&folder.at("a"), &folder.at("c"), true).unwrap();
    for path in ["copied", "b/two", "moved", "c/two"] {
        assert_eq!(get(path), "red", "{path}");
    }
}

#[test]
fn names_of_devices() {
    for name in [
        "con",
        "NUL",
        "nul.txt",
        "Aux .tar.gz",
        "com1",
        "LPT9.x",
        "com²",
        "CONIN$",
    ] {
        assert!(is_device(name), "{name}");
    }
    for name in [
        "",
        "console",
        "null",
        "com",
        "com10",
        "a.con",
        "auxiliary.txt",
        "lpt",
    ] {
        assert!(!is_device(name), "{name}");
    }
    if !cfg!(windows) {
        return;
    }
    // None of them is opened: `con` would wait for the keyboard.
    let folder = Folder::new("devices");
    folder.write("one", "1");
    let no = "this is neither a file nor a folder";
    for name in ["con", "nul", "deep/aux.txt"] {
        let place = folder.at(name);
        assert_eq!(why(open(&place).map(drop)), no);
        assert_eq!(why(append(&place, b"x", make).map(drop)), no);
        assert_eq!(why(write(&place, b"x", true).map(drop)), no);
        assert_eq!(why(write(&place, b"x", false).map(drop)), no);
        assert_eq!(why(folder.copy("one", name)), no);
        assert_eq!(why(folder.rename("one", name)), no);
    }
    assert_eq!(folder.all(), "deep/ one=1");
}

/// Windows has no permissions like others, but files that are only for reading.
#[cfg(windows)]
#[test]
fn files_that_are_only_for_reading() {
    let folder = Folder::new("reading");
    let only = |path: &str, is_so: bool| {
        let mut permissions = fs::metadata(folder.at(path)).unwrap().permissions();
        permissions.set_readonly(is_so);
        fs::set_permissions(folder.at(path), permissions).unwrap();
    };
    let is_only = |path: &str| {
        fs::metadata(folder.at(path))
            .unwrap()
            .permissions()
            .readonly()
    };
    folder.write("a/one", "1");
    only("a/one", true);
    folder.copy("a", "b").unwrap();
    folder.copy("a/one", "two").unwrap();
    assert!(is_only("b/one") && is_only("two"));
    move_by_copy(&folder.at("two"), &folder.at("three"), false).unwrap();
    move_by_copy(&folder.at("b"), &folder.at("c"), true).unwrap();
    assert!(is_only("three") && is_only("c/one"));
    assert_eq!(folder.all(), "a/ a/one=1 c/ c/one=1 three=1");
    // Either it is written and stays for reading only, or it is refused and nothing is left behind.
    let written = write(&folder.at("three"), b"3", true);
    let text = match written {
        Ok(_) => "3",
        Err(why) => {
            assert_eq!(why, Problem::Denied);
            "1"
        }
    };
    assert!(is_only("three"));
    assert_eq!(folder.all(), format!("a/ a/one=1 c/ c/one=1 three={text}"));
    for path in ["a/one", "c/one", "three"] {
        only(path, false);
    }
}

/// While a private folder is copied, it is as private.
#[cfg(unix)]
#[test]
fn a_private_folder_is_private_from_the_start() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new("private");
    for n in 0..300 {
        folder.write(&format!("a/{n}"), "secret");
    }
    let mode = |path: &Path| Some(fs::metadata(path).ok()?.permissions().mode() & 0o777);
    fs::set_permissions(folder.at("a"), fs::Permissions::from_mode(0o700)).unwrap();
    fs::set_permissions(folder.at("a/0"), fs::Permissions::from_mode(0o640)).unwrap();
    std::thread::scope(|scope| {
        let copies = scope.spawn(|| folder.copy("a", "b"));
        while !copies.is_finished() {
            for entry in fs::read_dir(&folder.0).unwrap() {
                let mode = mode(&entry.unwrap().path());
                assert!(mode.is_none_or(|mode| mode == 0o700), "{mode:?}");
            }
        }
        copies.join().unwrap().unwrap();
    });
    assert_eq!(mode(&folder.at("b")), Some(0o700));
    assert_eq!(mode(&folder.at("b/0")), Some(0o640));

    // A private file never has its name with other permissions, neither a copy nor one that is written again.
    let text = "x".repeat(1 << 20);
    folder.write("key", &text);
    fs::set_permissions(folder.at("key"), fs::Permissions::from_mode(0o600)).unwrap();
    std::thread::scope(|scope| {
        let works = scope.spawn(|| {
            for n in 0..20 {
                folder.copy("key", &format!("keys/{n}")).unwrap();
                move_by_copy(&folder.at(&format!("keys/{n}")), &folder.at("moved"), false).unwrap();
                write(&folder.at("moved"), text.as_bytes(), true).unwrap();
                remove(&folder.at("moved")).unwrap();
            }
        });
        while !works.is_finished() {
            for name in (0..20)
                .map(|n| format!("keys/{n}"))
                .chain(["moved".to_owned()])
            {
                let mode = mode(&folder.at(&name));
                assert!(mode.is_none_or(|mode| mode == 0o600), "{name}: {mode:?}");
            }
        }
        works.join().unwrap();
    });
}

#[cfg(unix)]
#[test]
fn links_and_permissions() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let folder = Folder::new("links");
    folder.write("a/one", "1");
    symlink("one", folder.at("a/link")).unwrap();
    symlink("nowhere", folder.at("a/broken")).unwrap();
    symlink("..", folder.at("a/up")).unwrap();
    let mode = |path: &str, mode| {
        fs::set_permissions(folder.at(path), fs::Permissions::from_mode(mode)).unwrap();
    };
    let mode_of = |path: &str| fs::metadata(folder.at(path)).unwrap().permissions().mode() & 0o777;
    mode("a/one", 0o400);
    mode("a", 0o500);
    // A folder with a link to the one above it has an end, and one that is only for reading can be copied.
    folder.copy("a", "b").unwrap();
    assert_eq!((mode_of("b"), mode_of("b/one")), (0o500, 0o400));
    mode("a", 0o700);
    mode("b", 0o700);
    assert_eq!(
        fs::read_link(folder.at("b/link")).unwrap(),
        Path::new("one")
    );
    assert_eq!(fs::read_link(folder.at("b/up")).unwrap(), Path::new(".."));
    let all = entries(&folder.at("b"), "b").unwrap();
    let names: Vec<_> = all.iter().map(|e| (&*e.name, e.is_folder)).collect();
    let wanted = [
        ("broken", false),
        ("link", false),
        ("one", false),
        ("up", true),
    ];
    assert_eq!(names, wanted);

    // A link is moved, and copied as what it leads to.
    folder.rename("b/link", "moved").unwrap();
    assert!(
        fs::symlink_metadata(folder.at("moved"))
            .unwrap()
            .is_symlink()
    );
    folder.copy("a/link", "copied").unwrap();
    assert_eq!(fs::read_to_string(folder.at("copied")).unwrap(), "1");
    assert!(fs::symlink_metadata(folder.at("copied")).unwrap().is_file());
    // A link that leads nowhere is there too, and into itself through a link is still into itself.
    assert_eq!(
        folder.copy("a/one", "a/broken"),
        Err(Problem::AlreadyExists)
    );
    let into = folder.copy("a", "a/up/a/x");
    assert_eq!(why(into), "a folder can't be copied into itself");

    // Somebody was faster with the name, and nothing stays of a copy with a folder that is only for reading.
    folder.write("c/d/one", "1");
    mode("c/d", 0o500);
    let moved = move_by_copy(&folder.at("c"), &folder.at("copied"), true);
    assert_eq!(moved, Err(Problem::AlreadyExists));
    mode("c/d", 0o700);
    let names = entries(&folder.0, ".").unwrap().len();
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), names);

    // Without permission.
    mode("a", 0o500);
    if fs::write(folder.at("a/x"), "").is_err() {
        assert_eq!(folder.copy("a/one", "a/two"), Err(Problem::Denied));
        assert_eq!(folder.rename("a/one", "two"), Err(Problem::Denied));
        assert!(folder.at("a/one").exists() && !folder.at("two").exists());
    }
    mode("a", 0o700);
}

/// Other systems don't have such names.
#[cfg(target_os = "linux")]
#[test]
fn names_that_are_not_unicode() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let folder = Folder::new("odd");
    let odd = |name: &[u8]| folder.0.join(OsStr::from_bytes(name));
    fs::create_dir(odd(b"d\xff")).unwrap();
    fs::write(odd(b"d\xff/a\xfe"), "first").unwrap();
    fs::write(odd(b"d\xff/a\xfd"), "second").unwrap();
    let top = entries(&folder.0, ".").unwrap();
    assert_eq!(top[0].path, "d\u{fffd}");
    let place = real(folder.at(&top[0].path));
    let inside = entries(&place, &top[0].path).unwrap();
    let mut texts: Vec<_> = inside
        .iter()
        .map(|entry| fs::read_to_string(real(folder.at(&entry.path))).unwrap())
        .collect();
    texts.sort();
    assert_eq!(texts, ["first", "second"]);
    assert_ne!(inside[0].path, inside[1].path);
    // The same names the next time, and for one that somebody has chosen.
    assert_eq!(entries(&place, &top[0].path).unwrap(), inside);
    let chosen = shown(&odd(b"d\xff/a\xfe"));
    assert_eq!(fs::read_to_string(real(chosen.into())).unwrap(), "first");
}

#[test]
fn a_file_that_grows_while_it_is_read() {
    let folder = Folder::new("grows");
    folder.write("a", "one\n");
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            for n in 0..200 {
                append(&folder.at("a"), format!("line {n}\n").as_bytes(), make).unwrap();
                std::thread::sleep(Duration::from_micros(100));
            }
        });
        let (mut at, mut text) = (0, String::new());
        while !text.ends_with("line 199\n") {
            let part = part(&folder.at("a"), at, at + 64, true).unwrap();
            at += part.len() as i64;
            text += std::str::from_utf8(&part).unwrap();
        }
        writer.join().unwrap();
        assert_eq!(text, fs::read_to_string(folder.at("a")).unwrap());
    });
}
