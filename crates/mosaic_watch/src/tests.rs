//! The same tests for every system. A message too much is no mistake, so they ask whether everything that has changed is covered by what is told.

#[cfg(target_os = "linux")]
mod mounts;
mod random;

use std::fs::{self, File};
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;
use std::time::SystemTime;

use super::*;

/// How long a message may take on a computer that is busy.
const PATIENCE: Duration = Duration::from_secs(20);
/// After this, nothing more comes.
const SILENCE: Duration = Duration::from_millis(300);

/// A folder that is there as long as this value.
struct Folder(PathBuf);

impl Folder {
    fn new(files: &[&str]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("mosaic watch é {} {number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let folder = Self(fs::canonicalize(folder).unwrap());
        for file in files {
            folder.write(file, "one");
        }
        folder
    }

    fn at(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.at(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn rename(&self, from: &str, to: &str) {
        fs::rename(self.at(from), self.at(to)).unwrap();
    }

    /// Gives nothing where people may not make links, as on Windows without the mode for developers.
    fn link(&self, to: &str, from: &str) -> Option<()> {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(to, self.at(from));
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(to.replace('/', "\\"), self.at(from));
        const NOT_ALLOWED: i32 = 1314;
        match made {
            Err(error) if cfg!(windows) && error.raw_os_error() == Some(NOT_ALLOWED) => None,
            made => {
                made.unwrap();
                Some(())
            }
        }
    }

    /// Follows these places in it. It hears of nothing that has happened before.
    fn listen(&self, places: &[&str]) -> Listener {
        let mut listener = Listener::new();
        listener.follow(self.places(places));
        assert!(listener.hears_all());
        while listener.wait(Some(SILENCE)) != Heard::Nothing {}
        listener
    }

    fn places(&self, places: &[&str]) -> Vec<Place> {
        let place = |path: &&str| Place {
            path: self.at(path),
            counts: is_code,
        };
        places.iter().map(place).collect()
    }

    /// Waits until it was told of all these files, by themselves or by a folder around them, and gives what else it was told of: also such folders.
    #[track_caller]
    fn hears(&self, listener: &mut Listener, files: &[&str]) -> Vec<String> {
        let start = Instant::now();
        let mut missing: Vec<PathBuf> = files.iter().map(|file| self.at(file)).collect();
        let mut others = Vec::new();
        loop {
            let limit = if missing.is_empty() {
                SILENCE
            } else {
                PATIENCE
            };
            match listener.wait(Some(limit)) {
                Heard::At(places) => {
                    missing.retain(|file| !places.iter().any(|place| file.starts_with(place)));
                    let is_other =
                        |place: &PathBuf| !files.iter().any(|file| self.at(file) == *place);
                    others.extend(places.into_iter().filter(is_other));
                }
                Heard::Anywhere => {
                    missing.clear();
                    others.push(PathBuf::from("*"));
                }
                Heard::Nothing if missing.is_empty() => break,
                Heard::Nothing => {}
            }
            let is_late = !missing.is_empty() && start.elapsed() > PATIENCE;
            assert!(!is_late, "it wasn't told of {missing:?}, but of {others:?}");
        }
        let names = others.iter().map(|place| {
            let inside = place.strip_prefix(&self.0).unwrap_or(place);
            inside.to_string_lossy().replace('\\', "/")
        });
        names.collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn is_code(path: &Path) -> bool {
    path.extension().is_some_and(|ending| ending == "mos")
}

const NONE: [&str; 0] = [];

#[test]
fn a_file_is_written() {
    let folder = Folder::new(&["mosaic.toml", "src/a.mos", "src/deep/b.mos", "note.txt"]);
    let mut listener = folder.listen(&["mosaic.toml", "src"]);
    for file in ["src/a.mos", "src/deep/b.mos", "mosaic.toml", "src/new.mos"] {
        folder.write(file, "two");
        assert_eq!(folder.hears(&mut listener, &[file]), NONE);
    }
    // Emptied first, and written a moment later.
    fs::write(folder.at("src/a.mos"), "").unwrap();
    assert_eq!(folder.hears(&mut listener, &["src/a.mos"]), NONE);
    folder.write("src/a.mos", "three");
    assert_eq!(folder.hears(&mut listener, &["src/a.mos"]), NONE);
}

#[test]
fn a_file_changes_without_being_written() {
    let folder = Folder::new(&["src/a.mos", "else/b.mos"]);
    let mut listener = folder.listen(&["src"]);
    fs::hard_link(folder.at("else/b.mos"), folder.at("src/b.mos")).unwrap();
    assert_eq!(folder.hears(&mut listener, &["src/b.mos"]), NONE);
    // Only its time, as with `touch`. Windows wants to know that before.
    let mut how = File::options();
    let file = how.read(true).write(cfg!(windows));
    let file = file.open(folder.at("src/a.mos")).unwrap();
    file.set_modified(SystemTime::UNIX_EPOCH + PATIENCE)
        .unwrap();
    drop(file);
    assert_eq!(folder.hears(&mut listener, &["src/a.mos"]), NONE);
}

#[test]
fn a_file_takes_the_place_of_another() {
    let folder = Folder::new(&["mosaic.toml", "src/a.mos"]);
    let mut listener = folder.listen(&["mosaic.toml", "src"]);
    for file in ["src/a.mos", "mosaic.toml", "src/a.mos", "mosaic.toml"] {
        folder.write("src/.new", "two");
        folder.rename("src/.new", file);
        assert_eq!(folder.hears(&mut listener, &[file]), NONE);
        folder.write(file, "three");
        assert_eq!(folder.hears(&mut listener, &[file]), NONE);
    }
    // As with a backup: the old file gets another name first.
    folder.rename("src/a.mos", "src/a.mos~");
    folder.write("src/a.mos", "three");
    fs::remove_file(folder.at("src/a.mos~")).unwrap();
    folder.hears(&mut listener, &["src/a.mos"]);
    folder.write("src/a.mos", "four");
    assert_eq!(folder.hears(&mut listener, &["src/a.mos"]), NONE);
}

#[test]
fn a_file_is_deleted() {
    let folder = Folder::new(&["mosaic.toml", "src/a.mos", "src/deep/b.mos"]);
    let mut listener = folder.listen(&["mosaic.toml", "src"]);
    for file in ["src/a.mos", "src/deep/b.mos", "mosaic.toml"] {
        fs::remove_file(folder.at(file)).unwrap();
        folder.hears(&mut listener, &[file]);
    }
    folder.write("mosaic.toml", "two");
    folder.hears(&mut listener, &["mosaic.toml"]);
    folder.write("mosaic.toml", "three");
    assert_eq!(folder.hears(&mut listener, &["mosaic.toml"]), NONE);
}

#[test]
fn a_folder_comes_with_files_in_it() {
    let folder = Folder::new(&["src/a.mos", "else/where/c.mos"]);
    let mut listener = folder.listen(&["src"]);
    folder.write("src/new/deeper/b.mos", "one");
    folder.hears(&mut listener, &["src/new/deeper/b.mos"]);
    folder.write("src/new/deeper/b.mos", "two");
    assert_eq!(folder.hears(&mut listener, &["src/new/deeper/b.mos"]), NONE);
    // One that was full already.
    folder.rename("else", "src/else");
    folder.hears(&mut listener, &["src/else/where/c.mos"]);
    folder.write("src/else/where/c.mos", "two");
    assert_eq!(folder.hears(&mut listener, &["src/else/where/c.mos"]), NONE);
}

#[test]
fn a_folder_gets_another_name() {
    let folder = Folder::new(&["src/deep/er/a.mos"]);
    let mut listener = folder.listen(&["src"]);
    folder.rename("src/deep", "src/other");
    folder.hears(&mut listener, &["src/deep/er/a.mos", "src/other/er/a.mos"]);
    folder.write("src/other/er/a.mos", "two");
    folder.hears(&mut listener, &["src/other/er/a.mos"]);
    // The old name again, for another folder.
    folder.write("src/deep/er/a.mos", "three");
    folder.hears(&mut listener, &["src/deep/er/a.mos"]);
    folder.write("src/deep/er/a.mos", "four");
    assert_eq!(folder.hears(&mut listener, &["src/deep/er/a.mos"]), NONE);
    // Away, and what happens there is told no more.
    folder.rename("src/other", "away");
    folder.hears(&mut listener, &["src/other/er/a.mos"]);
    folder.write("away/er/a.mos", "five");
    assert_eq!(listener.wait(Some(SILENCE)), Heard::Nothing);
}

#[test]
fn a_place_goes_and_comes_back() {
    let folder = Folder::new(&["mosaic.toml", "src/a.mos"]);
    let mut listener = folder.listen(&["mosaic.toml", "src", "languages", "pictures/logo.mos"]);
    folder.write("languages/de.mos", "one");
    folder.hears(&mut listener, &["languages/de.mos"]);
    folder.write("languages/de.mos", "two");
    folder.hears(&mut listener, &["languages/de.mos"]);
    folder.write("pictures/logo.mos", "one");
    folder.hears(&mut listener, &["pictures/logo.mos"]);
    folder.write("pictures/logo.mos", "two");
    folder.write("pictures/other.mos", "two");
    assert_eq!(folder.hears(&mut listener, &["pictures/logo.mos"]), NONE);

    fs::remove_dir_all(folder.at("src")).unwrap();
    folder.hears(&mut listener, &["src/a.mos"]);
    folder.write("src/a.mos", "two");
    folder.hears(&mut listener, &["src/a.mos"]);
    folder.write("src/a.mos", "three");
    folder.hears(&mut listener, &["src/a.mos"]);
}

/// The new one is there before anybody has heard that the old one is gone.
#[test]
fn another_folder_takes_the_name_of_a_place() {
    let folder = Folder::new(&["src/a.mos", "pictures/logo.mos"]);
    let mut listener = folder.listen(&["src", "pictures/logo.mos"]);
    for (top, file) in [("src", "src/a.mos"), ("pictures", "pictures/logo.mos")] {
        let old = format!("old {top}");
        folder.rename(top, &old);
        folder.write(file, "two");
        folder.hears(&mut listener, &[file]);
        folder.write(file, "three");
        folder.hears(&mut listener, &[file]);
        folder.write(&file.replace(top, &old), "four");
        assert_eq!(listener.wait(Some(SILENCE)), Heard::Nothing);
        // It goes, and comes back later.
        folder.rename(top, "else");
        folder.hears(&mut listener, &[file]);
        folder.rename("else", top);
        folder.hears(&mut listener, &[file]);
        folder.write(file, "five");
        folder.hears(&mut listener, &[file]);
        fs::remove_dir_all(folder.at(&old)).unwrap();
    }
}

/// Windows allows it only while nobody follows a folder in it.
#[test]
#[cfg(not(windows))]
fn a_folder_above_gets_another_name() {
    let folder = Folder::new(&["top/app/mosaic.toml", "top/app/src/a.mos"]);
    let mut listener = folder.listen(&["top/app/mosaic.toml", "top/app/src"]);
    folder.rename("top", "old");
    folder.hears(&mut listener, &["top/app/mosaic.toml", "top/app/src/a.mos"]);
    folder.write("top/app/src/a.mos", "two");
    folder.hears(&mut listener, &["top/app/src/a.mos"]);
    folder.write("top/app/src/a.mos", "three");
    folder.hears(&mut listener, &["top/app/src/a.mos"]);
    folder.write("old/app/src/a.mos", "four");
    assert_eq!(listener.wait(Some(SILENCE)), Heard::Nothing);
}

#[test]
fn many_files_at_once() {
    let folder = Folder::new(&["src/a.mos"]);
    let mut listener = folder.listen(&["src"]);
    let names: Vec<String> = (0..2000)
        .map(|i| format!("src/f{}/n{i}.mos", i % 40))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    names.iter().for_each(|name| folder.write(name, "one"));
    folder.hears(&mut listener, &names);
    names.iter().for_each(|name| folder.write(name, "two"));
    folder.hears(&mut listener, &names);
    folder.write(names[1999], "three");
    assert_eq!(folder.hears(&mut listener, &[names[1999]]), NONE);
}

#[test]
fn a_link_to_a_file() {
    let folder = Folder::new(&["src/a.mos", "src/deep/b.mos", "else/b.mos", "else/c.mos"]);
    if folder.link("../else/b.mos", "src/link.mos").is_none() {
        return;
    }
    folder
        .link("../../else/b.mos", "src/deep/link.mos")
        .unwrap();
    let both = ["src/link.mos", "src/deep/link.mos"];
    let mut listener = folder.listen(&["src"]);
    folder.write("else/b.mos", "two");
    folder.hears(&mut listener, &both);
    folder.write("else/.new", "three");
    folder.rename("else/.new", "else/b.mos");
    folder.hears(&mut listener, &both);
    // Nobody has asked for this one yet.
    folder.write("else/c.mos", "two");
    assert_eq!(listener.wait(Some(SILENCE)), Heard::Nothing);
    fs::remove_file(folder.at("src/link.mos")).unwrap();
    folder.link("../else/c.mos", "src/link.mos").unwrap();
    folder.hears(&mut listener, &["src/link.mos"]);
    folder.write("else/c.mos", "three");
    folder.hears(&mut listener, &["src/link.mos"]);
}

/// Then what the link leads to is told by its new name.
#[test]
fn a_folder_with_a_link_gets_another_name() {
    let folder = Folder::new(&["src/deep/a.mos", "theme/a.mos", "shared/b.mos"]);
    if folder
        .link("../../shared/b.mos", "src/deep/b.mos")
        .is_none()
    {
        return;
    }
    folder.link("../../shared/b.mos", "theme/c.mos").unwrap();
    let mut listener = folder.listen(&["src"]);
    folder.rename("src/deep", "src/other");
    folder.hears(&mut listener, &["src/other/b.mos"]);
    folder.write("shared/b.mos", "two");
    folder.hears(&mut listener, &["src/other/b.mos"]);
    // From outside, where nobody has listened.
    fs::create_dir(folder.at("src/new")).unwrap();
    folder.hears(&mut listener, &["src/new"]);
    folder.rename("theme", "src/new/theme");
    folder.hears(&mut listener, &["src/new/theme/c.mos"]);
    // It leads there from one folder further down now.
    folder.write("src/shared/b.mos", "one");
    folder.hears(&mut listener, &["src/shared/b.mos"]);
    folder.rename("src/new/theme", "src/theme");
    folder.hears(&mut listener, &["src/theme/c.mos"]);
    folder.write("shared/b.mos", "three");
    folder.hears(&mut listener, &["src/theme/c.mos"]);
}

/// The folder in which a link is on the way gets another name, and a new one takes its place.
#[test]
#[cfg(unix)]
fn a_folder_above_a_link_gets_another_name() {
    let folder = Folder::new(&["one/src/a.mos", "two/src/a.mos", "work/note.txt"]);
    folder.link("../one", "work/now").unwrap();
    let mut listener = folder.listen(&["work/now/src"]);
    folder.rename("work", "old");
    fs::create_dir(folder.at("work")).unwrap();
    folder.link("../two", "work/now").unwrap();
    folder.hears(&mut listener, &["work/now/src/a.mos"]);
    folder.write("two/src/a.mos", "two");
    folder.hears(&mut listener, &["work/now/src/a.mos"]);
}

/// Linux only says that a folder is gone when nobody has it open any more, or as its current folder.
#[test]
#[cfg(unix)]
fn a_folder_that_somebody_holds() {
    let folder = Folder::new(&["top/app/mosaic.toml", "top/app/src/a.mos"]);
    let mut listener = folder.listen(&["top/app/mosaic.toml", "top/app/src"]);
    for text in ["two", "three"] {
        let held = ["top", "top/app", "top/app/src"].map(|path| File::open(folder.at(path)));
        // As version control does it: one after the other, so that somebody can listen in between.
        fs::remove_dir_all(folder.at("top/app/src")).unwrap();
        folder.hears(&mut listener, &["top/app/src/a.mos"]);
        fs::remove_dir_all(folder.at("top")).unwrap();
        folder.hears(&mut listener, &["top/app/mosaic.toml"]);
        folder.write("top/app/src/a.mos", text);
        folder.hears(&mut listener, &["top/app/src/a.mos"]);
        folder.write("top/app/src/a.mos", "one");
        folder.hears(&mut listener, &["top/app/src/a.mos"]);
        folder.write("top/app/mosaic.toml", text);
        folder.hears(&mut listener, &["top/app/mosaic.toml"]);
        drop(held);
    }
}

/// Whoever knows the name of a file can write it there, and nobody tells it.
#[test]
#[cfg(unix)]
fn a_folder_that_may_only_be_entered() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new(&["src/a.mos", "secret/b.mos"]);
    let allow = |mode| {
        let mode = fs::Permissions::from_mode(mode);
        fs::set_permissions(folder.at("secret"), mode).unwrap();
    };
    allow(0o311);
    // An administrator may read everything.
    if fs::read_dir(folder.at("secret")).is_err() {
        let mut listener = folder.listen(&["src"]);
        listener.follow(folder.places(&["src", "secret/b.mos"]));
        if listener.hears_all() {
            folder.write("secret/b.mos", "two");
            folder.hears(&mut listener, &["secret/b.mos"]);
        }
    }
    allow(0o755);
}

/// A place that is reached through a link to a folder is told as it was named.
#[test]
#[cfg(unix)]
fn a_link_on_the_way() {
    let folder = Folder::new(&["one/src/a.mos", "two/src/a.mos"]);
    folder.link("one", "app").unwrap();
    let mut listener = folder.listen(&["app/src"]);
    folder.write("one/src/a.mos", "two");
    folder.hears(&mut listener, &["app/src/a.mos"]);
    fs::remove_file(folder.at("app")).unwrap();
    folder.link("two", "app").unwrap();
    folder.hears(&mut listener, &["app/src/a.mos"]);
    folder.write("two/src/a.mos", "two");
    folder.hears(&mut listener, &["app/src/a.mos"]);
}

/// A place can be named in other letters than the disk has.
#[test]
#[cfg(any(target_os = "macos", windows))]
fn upper_and_lower_case() {
    let folder = Folder::new(&["mosaic.toml", "Src/a.mos"]);
    if !folder.at("MOSAIC.toml").exists() {
        // They are different names on this disk.
        return;
    }
    let mut listener = folder.listen(&["MOSAIC.toml", "src"]);
    for text in ["two", "three"] {
        folder.write("mosaic.toml", text);
        folder.hears(&mut listener, &["MOSAIC.toml"]);
        folder.write("Src/a.mos", text);
        folder.hears(&mut listener, &["src/a.mos"]);
    }
}

/// A single file gets the same name in other letters, or comes back with it.
#[test]
#[cfg(any(target_os = "macos", windows))]
fn a_name_in_other_letters() {
    let folder = Folder::new(&["pictures/Logo.mos", "src/a.mos"]);
    if !folder.at("pictures/logo.mos").exists() {
        return;
    }
    let mut listener = folder.listen(&["pictures/Logo.mos", "pictures/ö.mos", "src"]);
    folder.rename("pictures/Logo.mos", "pictures/logo.mos");
    // Whether this is told or not, it is the same file.
    while listener.wait(Some(SILENCE)) != Heard::Nothing {}
    folder.write("pictures/logo.mos", "two");
    folder.hears(&mut listener, &["pictures/Logo.mos"]);
    fs::remove_file(folder.at("pictures/logo.mos")).unwrap();
    folder.hears(&mut listener, &["pictures/Logo.mos"]);
    for text in ["three", "four"] {
        folder.write("pictures/LOGO.mos", text);
        folder.hears(&mut listener, &["pictures/Logo.mos"]);
    }
    // Only a Mac takes one letter and the same one in two parts for the same.
    if cfg!(target_os = "macos") {
        for text in ["one", "two"] {
            folder.write("pictures/o\u{308}.mos", text);
            folder.hears(&mut listener, &["pictures/ö.mos"]);
        }
    }
}

/// Paths can be longer than what the functions of Windows take without a word about it, and than what any function of Linux takes.
#[test]
fn long_paths() {
    let folder = Folder::new(&[]);
    let mut place = String::from("app");
    for length in [200, 300, if cfg!(target_os = "linux") { 3900 } else { 500 }] {
        while folder.at(&place).as_os_str().len() < length {
            place += "/a folder with a name that is quite long";
        }
        let (file, single) = (format!("{place}/src/a.mos"), format!("{place}/b.mos"));
        folder.write(&file, "one");
        folder.write(&single, "one");
        let mut listener = folder.listen(&[&format!("{place}/src"), &single]);
        for path in [&file, &single] {
            folder.write(path, "two");
            assert_eq!(folder.hears(&mut listener, &[path]), NONE);
        }
    }
}

/// Old programs know files by names such as `ALONGN~1.MOS`, where a disk has them.
#[test]
#[cfg(windows)]
fn names_for_old_programs() {
    let folder = Folder::new(&["src/a long name.mos", "src/a long folder/b.mos"]);
    let mut listener = folder.listen(&["src"]);
    for (short, long) in [
        ("src/ALONGN~1.MOS", "src/a long name.mos"),
        ("src/ALONGF~1/b.mos", "src/a long folder/b.mos"),
    ] {
        if folder.at(short).exists() {
            folder.write(short, "two");
            folder.hears(&mut listener, &[long]);
            // And a place itself can be named so.
            let mut listener = folder.listen(&[short]);
            for path in [short, long] {
                folder.write(path, "three");
                folder.hears(&mut listener, &[short]);
            }
        }
    }
}

/// Renames of folders with pictures in them, while somebody waits: each folder that is open would forbid it to those around it.
#[test]
#[cfg(windows)]
fn folders_in_a_project_can_be_renamed() {
    let folder = Folder::new(&[
        "mosaic.toml",
        "src/a.mos",
        "assets/icons/a.mos",
        "assets/b.mos",
    ]);
    let places = ["mosaic.toml", "src", "assets/icons/a.mos", "assets/b.mos"];
    let mut listener = folder.listen(&places);
    folder.rename("assets", "pictures");
    folder.hears(&mut listener, &["assets/icons/a.mos", "assets/b.mos"]);
    folder.rename("pictures", "assets");
    folder.hears(&mut listener, &["assets/icons/a.mos", "assets/b.mos"]);
    folder.write("assets/icons/a.mos", "two");
    folder.hears(&mut listener, &["assets/icons/a.mos"]);
}

/// Somebody has to look again and again until the disk is there.
#[test]
#[cfg(windows)]
fn a_disk_that_is_not_there() {
    let is_there = |letter: &char| Path::new(&format!("{letter}:\\")).exists();
    let Some(letter) = ('D'..='Y').find(|letter| !is_there(letter)) else {
        return;
    };
    let mut listener = Listener::new();
    let place = |path: &str| Place {
        path: format!("{letter}:\\{path}").into(),
        counts: is_code,
    };
    listener.follow(vec![place("app\\mosaic.toml"), place("app\\src")]);
    assert!(!listener.hears_all());
}

/// Some disks of other computers take every request, and only say afterwards that they can't do it.
#[test]
#[cfg(windows)]
fn a_folder_that_answers_with_errors() {
    let folder = Folder::new(&["app/mosaic.toml", "app/src/a.mos"]);
    let mut listener = Listener::new();
    listener.system.refuses = true;
    listener.follow(folder.places(&["app/mosaic.toml", "app/src"]));
    let start = Instant::now();
    while listener.wait(Some(SILENCE)) != Heard::Nothing {
        assert!(start.elapsed() < PATIENCE, "it asks again and again");
    }
    assert!(!listener.hears_all());
}

#[test]
fn what_is_not_told() {
    let folder = Folder::new(&["mosaic.toml", "src/a.mos", "src/note.txt", "src/.git/x.mos"]);
    let mut listener = folder.listen(&["mosaic.toml", "src"]);
    for file in ["src/a.mos", "mosaic.toml", "src/note.txt"] {
        fs::read(folder.at(file)).unwrap();
    }
    fs::read_dir(folder.at("src")).unwrap().for_each(drop);
    folder.write("src/note.txt", "two");
    folder.write("src/.git/x.mos", "two");
    folder.write("src/.hidden.mos", "two");
    folder.write("other.mos", "two");
    folder.write("build/deep/a.mos", "two");
    assert_eq!(listener.wait(Some(SILENCE)), Heard::Nothing);
}

#[test]
fn it_sleeps_while_nothing_happens() {
    // The folder around this one has those of the other tests, which come and go.
    let folder = Folder::new(&["app/mosaic.toml", "app/src/a.mos"]);
    let mut listener = folder.listen(&["app/mosaic.toml", "app/src"]);
    let (turns, start) = (listener.system.turns, Instant::now());
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let messages = listener.system.messages;
    assert_eq!(listener.wait(Some(4 * SILENCE)), Heard::Nothing);
    assert!(start.elapsed() >= 4 * SILENCE);
    let turns = listener.system.turns - turns;
    // On Linux, the folder for all temporary files tells when something in it is deleted.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let turns = turns.saturating_sub(listener.system.messages - messages);
    // Once when the time is over, and once more to see whether something came at that moment.
    assert!(turns <= 2, "{turns} turns");
}

/// Messages can come without an end, also about what changes nothing. Then a wait still ends.
#[test]
fn it_ends_while_messages_come() {
    const BUSY: Duration = Duration::from_secs(20);
    let folder = Folder::new(&["src/a.mos", "src/b.mos"]);
    let mut listener = folder.listen(&["src"]);
    let waker = listener.waker();
    let start = Instant::now();
    let is_over = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            while start.elapsed() < BUSY && !is_over.load(Ordering::Relaxed) {
                folder.write("src/a.mos", "one");
                let _ = fs::create_dir(folder.at("src/folder"));
                let _ = fs::remove_dir(folder.at("src/folder"));
                thread::sleep(Duration::from_millis(1));
            }
        });
        // Something is told soon, and more often than once.
        for _ in 0..3 {
            assert_ne!(listener.wait(Some(PATIENCE)), Heard::Nothing);
        }
        waker.wake();
        while listener.wait(Some(2 * BUSY)) != Heard::Nothing {}
        assert!(start.elapsed() < BUSY, "it has waited for silence");
        // It rests in between, and doesn't look at each message.
        let (turns, start) = (listener.system.turns, Instant::now());
        while start.elapsed() < SILENCE {
            listener.wait(Some(SILENCE));
        }
        is_over.store(true, Ordering::Relaxed);
        assert!(listener.system.turns - turns <= 80);
    });
}

#[test]
fn a_file_that_stays_open() {
    let folder = Folder::new(&["src/a.mos"]);
    let mut listener = folder.listen(&["src"]);
    let place = folder.at("src/a.mos");
    let mut file = File::create(&place).unwrap();
    for _ in 0..3 {
        file.write_all(b"two").unwrap();
        // Only Linux tells of it before it is closed.
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            assert_eq!(folder.hears(&mut listener, &["src/a.mos"]), NONE);
            assert!(listener.is_open(&place));
        }
    }
    drop(file);
    assert_eq!(folder.hears(&mut listener, &["src/a.mos"]), NONE);
    assert!(!listener.is_open(&place));
    // One that comes complete was never open.
    folder.write("src/.new", "three");
    folder.rename("src/.new", "src/a.mos");
    folder.hears(&mut listener, &["src/a.mos"]);
    assert!(!listener.is_open(&place));
}

#[test]
fn others_wake_it() {
    let folder = Folder::new(&["src/a.mos"]);
    let mut listener = folder.listen(&["src"]);
    let waker = listener.waker();
    waker.wake();
    waker.wake();
    assert_eq!(listener.wait(None), Heard::Nothing);
    thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(50));
            waker.wake();
        });
        assert_eq!(listener.wait(None), Heard::Nothing);
    });
    let start = Instant::now();
    assert_eq!(listener.wait(Some(SILENCE)), Heard::Nothing);
    assert!(start.elapsed() >= SILENCE, "it wakes only once");
    // Both at once: nothing is lost.
    folder.write("src/a.mos", "two");
    waker.wake();
    let mut heard = Vec::new();
    while !heard.contains(&Heard::Nothing) || heard.len() < 2 {
        heard.push(listener.wait(Some(PATIENCE)));
    }
    assert!(heard.contains(&Heard::At(vec![folder.at("src/a.mos")])));
}

#[test]
fn other_places() {
    let folder = Folder::new(&["one/a.mos", "two/a.mos"]);
    let mut listener = folder.listen(&["one"]);
    listener.follow(folder.places(&["two"]));
    assert!(listener.hears_all());
    while listener.wait(Some(SILENCE)) != Heard::Nothing {}
    folder.write("one/a.mos", "two");
    folder.write("two/a.mos", "two");
    assert_eq!(folder.hears(&mut listener, &["two/a.mos"]), NONE);
    listener.follow(Vec::new());
    folder.write("two/a.mos", "three");
    while listener.wait(Some(SILENCE)) != Heard::Nothing {}
    folder.write("two/a.mos", "four");
    assert_eq!(listener.wait(Some(SILENCE)), Heard::Nothing);
    assert_eq!(listener.system.folder_count(), 0, "all are given back");
}

/// Then somebody has to look again and again as well.
#[test]
#[cfg(target_os = "linux")]
fn when_not_everything_is_told() {
    let folder = Folder::new(&["src/a.mos", "src/deep/b.mos", "src/deep/er/c.mos"]);
    let mut listener = folder.listen(&["src"]);
    // As if the user had no more watches.
    listener.system.most = listener.system.folder_count() - 1;
    listener.follow(folder.places(&["src"]));
    assert!(!listener.hears_all());
    listener.system.most = usize::MAX;
    listener.follow(folder.places(&["src"]));
    assert!(listener.hears_all());
    // The system itself writes there, and says nothing.
    listener.follow(vec![Place {
        path: "/proc/version".into(),
        counts: is_code,
    }]);
    assert!(!listener.hears_all());
}

/// Linux keeps so many messages, 16,384 if nobody has changed it, and Windows 64 KB of them.
#[test]
#[cfg(any(target_os = "linux", windows))]
fn more_than_the_system_remembers() {
    let most = fs::read_to_string("/proc/sys/fs/inotify/max_queued_events");
    let most: usize = most.map_or(4000, |most| most.trim().parse().unwrap());
    if most > 100_000 {
        return;
    }
    let folder = Folder::new(&["mosaic.mos", "src/a.mos"]);
    let mut listener = folder.listen(&["mosaic.mos", "src"]);
    for i in 0..most / 2 {
        // Some in the folder itself, which Windows tells apart from those below it.
        let top = if i % 2 == 0 { "src/" } else { "" };
        folder.write(
            &format!("{top}a file with a long name {}.mos", i % 1000),
            "two",
        );
    }
    // Nobody hears of these folders, but they are followed afterwards.
    folder.rename("src", "old");
    folder.write("src/late/b.mos", "one");
    let start = Instant::now();
    while listener.wait(Some(PATIENCE)) != Heard::Anywhere {
        assert!(start.elapsed() < PATIENCE);
    }
    while listener.wait(Some(SILENCE)) != Heard::Nothing {}
    folder.write("src/late/b.mos", "two");
    assert_eq!(folder.hears(&mut listener, &["src/late/b.mos"]), NONE);
    folder.write("old/a.mos", "two");
    assert_eq!(listener.wait(Some(SILENCE)), Heard::Nothing);
}
