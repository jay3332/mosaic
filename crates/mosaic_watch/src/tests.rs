//! The same tests for every system. A message too much is no mistake, so they ask whether everything that has changed is covered by what is told.

mod random;

use std::fs::{self, File};
use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};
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
        }
    }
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
    assert_eq!(listener.wait(Some(4 * SILENCE)), Heard::Nothing);
    assert!(start.elapsed() >= 4 * SILENCE);
    // Once when the time is over, and once more to see whether something came at that moment.
    assert!(listener.system.turns - turns <= 2);
}

#[test]
fn a_file_that_stays_open() {
    let folder = Folder::new(&["src/a.mos"]);
    let mut listener = folder.listen(&["src"]);
    let mut file = File::create(folder.at("src/a.mos")).unwrap();
    for _ in 0..3 {
        file.write_all(b"two").unwrap();
        // Only Linux tells of it before it is closed.
        #[cfg(any(target_os = "linux", target_os = "android"))]
        assert_eq!(folder.hears(&mut listener, &["src/a.mos"]), NONE);
    }
    drop(file);
    assert_eq!(folder.hears(&mut listener, &["src/a.mos"]), NONE);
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
}

/// Then somebody has to look again and again as well.
#[test]
#[cfg(target_os = "linux")]
fn when_not_everything_is_told() {
    let folder = Folder::new(&["src/a.mos", "src/deep/b.mos", "src/deep/er/c.mos"]);
    let mut listener = folder.listen(&["src"]);
    // As if the user had no more watches.
    listener.system.most = listener_folders(&listener) - 1;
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

#[cfg(target_os = "linux")]
fn listener_folders(listener: &Listener) -> usize {
    listener.system.folder_count()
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
    let folder = Folder::new(&["src/a.mos"]);
    let mut listener = folder.listen(&["src"]);
    for i in 0..most / 2 {
        folder.write(
            &format!("src/a file with a long name {}.mos", i % 1000),
            "two",
        );
    }
    // Nobody hears of this folder, but it is followed afterwards.
    folder.write("src/late/b.mos", "one");
    assert_eq!(listener.wait(Some(PATIENCE)), Heard::Anywhere);
    while listener.wait(Some(SILENCE)) != Heard::Nothing {}
    folder.write("src/late/b.mos", "two");
    assert_eq!(folder.hears(&mut listener, &["src/late/b.mos"]), NONE);
}
