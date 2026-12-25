//! What time, other programs and other people do to the cache.

use crate::left_out::left_out;
use std::path::{Path, PathBuf};
use std::sync::Barrier;
use std::time::{Duration, Instant, SystemTime};
use std::{fs, thread};

use super::stores::Folder;
use crate::lock::LockedVersion;
use crate::store::{Room, Work, hold, move_to};
use crate::{Files, Moved, Problem, Store, Version};

impl Folder {
    /// Puts a repository with a version there, and gets it.
    fn with_charts(name: &str) -> (Self, Files) {
        let folder = Self::new(name);
        folder.write("charts/a.txt", "1");
        folder.write("charts/b/c.txt", "2");
        folder.commit("charts", &["1.0.0"]);
        let files = folder.get("charts", "1").unwrap();
        (folder, files)
    }

    fn look_offline(&self) -> Result<Files, Problem> {
        let offline = Store {
            offline: true,
            ..self.store()
        };
        let needed = [(Version::new(1, 0, 0), None)];
        offline.get(&self.url("charts"), &needed).remove(0)
    }
}

/// Puts another text into a file that can only be read.
fn rewrite(place: &Path, text: &str) {
    fs::remove_file(place).unwrap();
    fs::write(place, text).unwrap();
}

fn make_old(place: &Path) {
    let time = SystemTime::now() - Duration::from_secs(2 * 24 * 60 * 60);
    let file = fs::File::options()
        .read(true)
        .write(cfg!(windows))
        .open(place);
    file.unwrap().set_modified(time).unwrap();
}

/// The file or folder beside another one that has its name and an ending.
fn beside(place: &Path, ending: &str) -> PathBuf {
    let name = place.file_name().unwrap().to_str().unwrap();
    place.with_file_name(format!("{name}.{ending}"))
}

/// The names of folders beside another one.
fn folders(beside: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(beside.parent().unwrap()).unwrap();
    let mut folders: Vec<PathBuf> = entries.map(|entry| entry.unwrap().path()).collect();
    folders.retain(|path| path.is_dir());
    folders.sort();
    folders
}

/// Somebody may be reading from a folder when another one takes its place, whenever it was made.
#[test]
fn a_folder_stays_for_a_day_after_its_time() {
    let (folder, first) = Folder::with_charts("day");
    rewrite(&first.folder.join("a.txt"), "broken");
    if cfg!(unix) {
        make_old(&first.folder);
    }
    let second = folder.get("charts", "1").unwrap();
    assert_eq!(folders(&first.folder), [&*first.folder, &*second.folder]);

    let mark = beside(&first.folder, "old");
    make_old(&mark);
    rewrite(&second.folder.join("a.txt"), "broken");
    let third = folder.get("charts", "1").unwrap();
    assert_eq!(folders(&first.folder), [&*second.folder, &*third.folder]);
    assert!(!mark.exists());
}

/// A damaged disk, or a change of rights. Getting it again is better than a message that never goes away.
#[test]
#[cfg(unix)]
fn a_file_that_cannot_be_read() {
    use std::os::unix::fs::PermissionsExt;
    let (folder, first) = Folder::with_charts("unreadable");
    let place = first.folder.join("a.txt");
    make_old(&place);
    fs::set_permissions(&place, fs::Permissions::from_mode(0o000)).unwrap();
    // Who is root can still read it, so there is nothing to see.
    let is_root = fs::read(&place).is_ok();
    let found = folder.look_offline();
    assert!(
        is_root || matches!(found, Err(Problem::Cache(_, _))),
        "{found:?}"
    );
    let second = folder.get("charts", "1").unwrap();
    assert_eq!(second.hash, first.hash);
    assert!(is_root || second.folder != first.folder);
}

/// Otherwise each try would leave all files behind.
#[test]
fn a_note_that_cannot_be_written() {
    let (folder, files) = Folder::with_charts("unwritable");
    let note = beside(&files.folder, "commit");
    fs::remove_file(&note).unwrap();
    fs::create_dir(&note).unwrap();
    fs::write(note.join("x"), "").unwrap();
    for _ in 0..3 {
        let found = folder.get("charts", "1");
        assert!(matches!(found, Err(Problem::Cache(_, _))), "{found:?}");
    }
    assert_eq!(folders(&files.folder), [files.folder, note]);
}

/// Where files can't be locked, others can take a name in the moment between looking and moving.
#[test]
fn names_that_others_take() {
    let folder = Folder::new("taken");
    fs::create_dir(folder.at("place")).unwrap();
    for number in 0..200 {
        folder.write(&format!("new/{number}/a"), "");
    }
    let start_line = Barrier::new(10);
    let names: Vec<Vec<_>> = thread::scope(|scope| {
        let start = |thread: usize| {
            let (folder, start_line) = (&folder, &start_line);
            let move_one = move |number: usize| {
                start_line.wait();
                let new = folder.at(&format!("new/{}", number * 10 + thread));
                move_to(&new, &folder.at("place"), "1.0.0")
            };
            scope.spawn(move || (0..20).map(move_one).collect())
        };
        let threads: Vec<_> = (0..10).map(start).collect();
        threads.into_iter().map(|one| one.join().unwrap()).collect()
    });
    let mut names: Vec<String> = names.concat().into_iter().map(Result::unwrap).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 200);
    assert!(
        names
            .iter()
            .all(|name| folder.at("place").join(name).join("a").exists())
    );
}

/// Whoever has little room moves the large part of the cache.
#[test]
#[cfg(target_os = "linux")]
fn packages_on_another_disk() {
    use std::os::unix::fs::{MetadataExt, symlink};
    let folder = Folder::new("disk");
    let other = PathBuf::from(format!("/dev/shm/mosaic-store-{}", std::process::id()));
    if fs::create_dir(&other).is_err() {
        return left_out("there is no other disk in memory");
    }
    let disk = |place: &Path| fs::metadata(place).unwrap().dev();
    fs::create_dir(folder.at("cache")).unwrap();
    symlink(&other, folder.at("cache/packages")).unwrap();
    let is_other = disk(&other) != disk(&folder.at("cache"));
    folder.write("charts/a.txt", "1");
    folder.commit("charts", &["1.0.0"]);
    let found = folder.get("charts", "1");
    fs::remove_dir_all(&other).unwrap();
    assert!(found.is_ok() && is_other, "{found:?}");
}

/// `cp -p`, `rsync -a` and backups put the time back.
#[test]
#[cfg(unix)]
fn a_change_with_the_old_time() {
    let (folder, files) = Folder::with_charts("time");
    let place = files.folder.join("a.txt");
    let time = fs::metadata(&place).unwrap().modified().unwrap();
    rewrite(&place, "2");
    let file = fs::File::options().write(true).open(&place).unwrap();
    file.set_modified(time).unwrap();
    let found = folder.look_offline();
    assert_eq!(found, Err(Problem::Offline));
}

/// On a Mac, looking at a folder is enough for a `.DS_Store`. A version never has hidden files, and nobody reads them.
#[test]
fn hidden_files_of_other_programs() {
    let (folder, files) = Folder::with_charts("hidden");
    fs::write(files.folder.join(".DS_Store"), "x").unwrap();
    fs::create_dir(files.folder.join("b/.thumbnails")).unwrap();
    fs::write(files.folder.join("b/.thumbnails/x"), "x").unwrap();
    assert_eq!(folder.look_offline(), Ok(files.clone()));
    // Also when it isn't clear at once that nothing else is different.
    let file = fs::File::open(files.folder.join("a.txt")).unwrap();
    let _ = file.set_modified(SystemTime::now());
    assert_eq!(folder.look_offline(), Ok(files));
}

/// Such as one that was stopped with Ctrl+Z.
#[test]
fn a_process_that_never_lets_go() {
    let folder = Folder::new("holds");
    let place = folder.at("lock");
    let first = hold(&place, Duration::from_secs(60)).unwrap();
    let found = hold(&place, Duration::from_millis(50)).map(drop);
    let Err(Problem::Cache(_, message)) = &found else {
        panic!("{found:?}");
    };
    // On Windows, nobody can read a file that somebody else holds.
    let who = if cfg!(windows) {
        String::new()
    } else {
        format!(" {}", std::process::id())
    };
    let expected = format!("another process{who} has held it for 0 minutes");
    assert_eq!(*message, expected);
    drop(first);
    hold(&place, Duration::from_millis(50)).unwrap();

    // The same while it removes what others have left.
    let cache = folder.at("cache");
    let work = |most| Work::new(&cache, most).map(drop);
    let long = Duration::from_secs(60);
    work(long).unwrap();
    let first = hold(&cache.join("packages/work/lock"), long).unwrap();
    let found = work(Duration::from_millis(50));
    let is_same = matches!(&found, Err(Problem::Cache(_, message)) if *message == expected);
    assert!(is_same, "{found:?}");
    drop(first);
    work(long).unwrap();
}

/// Without an entry in `mosaic.lock`, two people have to get the same, whatever each has in the cache.
#[test]
fn a_tag_that_has_moved() {
    let (folder, first) = Folder::with_charts("tag");
    let tag = first.folder.with_file_name("1.0.0");
    let locked = LockedVersion {
        git: folder.url("charts"),
        version: Version::new(1, 0, 0),
        commit: first.commit.clone(),
        hash: first.hash.clone(),
    };
    // Nothing has changed, so the files are the ones that are there.
    make_old(&tag);
    assert_eq!(folder.get("charts", "1"), Ok(first.clone()));
    assert!(
        tag.metadata()
            .unwrap()
            .modified()
            .unwrap()
            .elapsed()
            .unwrap()
            < Duration::from_secs(60 * 60)
    );

    folder.write("charts/a.txt", "other");
    folder.commit("charts", &["1.0.0"]);
    // It was asked a moment ago, as when a command looks for packages twice. What somebody else has heard since then is
    // about entries in a lock.
    folder.store().versions(&folder.url("charts")).unwrap();
    assert_eq!(folder.get("charts", "1"), Ok(first.clone()));
    make_old(&tag);
    assert_eq!(folder.look_offline(), Ok(first.clone()));
    let second = folder.get("charts", "1").unwrap();
    assert_ne!(second.commit, first.commit);
    assert_eq!(folder.look_offline(), Ok(second.clone()));
    // An entry in `mosaic.lock` says which one it is, and nobody is asked. What somebody else heard is known.
    let needed = [(Version::new(1, 0, 0), Some(&locked))];
    let found = folder.store().get(&folder.url("charts"), &needed);
    let moved = Some(Moved::To(second.commit.clone()));
    assert_eq!(found, [Ok(Files { moved, ..first })]);

    // Without a network, or without the repository, what was there last is better than nothing.
    make_old(&tag);
    fs::rename(folder.at("charts"), folder.at("gone")).unwrap();
    assert_eq!(folder.get("charts", "1"), Ok(second.clone()));
    // A command that looks twice gets the same twice, also when the network comes back in between.
    folder.write("gone/a.txt", "third");
    folder.commit("gone", &["1.0.0"]);
    fs::rename(folder.at("gone"), folder.at("charts")).unwrap();
    assert_eq!(folder.get("charts", "1"), Ok(second.clone()));

    // The clock was wrong when it was asked.
    let time = SystemTime::now() + Duration::from_secs(60 * 60);
    let file = fs::File::options().write(true).open(&tag).unwrap();
    file.set_modified(time).unwrap();
    drop(file);
    assert_ne!(folder.get("charts", "1").unwrap().commit, second.commit);
}

/// Nobody asks again about a commit that is there. So its note has to say from the start that no tag names it, or whoever
/// stops the first one who fetches it makes sure that nobody ever hears of it.
#[test]
fn a_note_that_is_right_from_the_start() {
    let (folder, first) = Folder::with_charts("start");
    // It takes a while until these are written, after the note about the first commit.
    for at in 0..2000 {
        folder.write(&format!("charts/{at}.txt"), "");
    }
    folder.commit("charts", &["1.0.0", "2.0.0"]);
    let second = folder.get("charts", "2").unwrap();
    fs::remove_dir_all(folder.at("cache")).unwrap();

    let locked = [(1, &first), (2, &second)].map(|(major, files)| LockedVersion {
        git: folder.url("charts"),
        version: Version::new(major, 0, 0),
        commit: files.commit.clone(),
        hash: files.hash.clone(),
    });
    let name = first.folder.file_name().unwrap().to_str().unwrap();
    let note = first.folder.with_file_name(format!("{name}.commit"));
    let until = Instant::now() + Duration::from_secs(60);
    let text = thread::scope(|scope| {
        let watching = scope.spawn(|| {
            while Instant::now() < until {
                if let Ok(text) = fs::read_to_string(&note) {
                    return text;
                }
                thread::sleep(Duration::from_millis(1));
            }
            String::new()
        });
        let needed = locked.each_ref().map(|one| (one.version, Some(one)));
        let found = folder.store().get(&folder.url("charts"), &needed);
        assert!(found.iter().all(Result::is_ok), "{found:?}");
        watching.join().unwrap()
    });
    let expected = format!("\nmoved {}\n", second.commit);
    assert!(text.ends_with(&expected), "{text}");
}

/// Whoever fetches one version says at once what the tags say about another one, which is there already.
#[test]
fn a_tag_that_moved_since_the_last_time() {
    let (folder, first) = Folder::with_charts("since");
    folder.commit("charts", &["1.0.0", "2.0.0"]);
    let locked = LockedVersion {
        git: folder.url("charts"),
        version: Version::new(1, 0, 0),
        commit: first.commit.clone(),
        hash: first.hash.clone(),
    };
    let needed = [
        (locked.version, Some(&locked)),
        (Version::new(2, 0, 0), None),
    ];
    let found = folder.store().get(&folder.url("charts"), &needed);
    let second = found[1].as_ref().unwrap();
    assert_eq!(second.moved, None);
    let moved = Some(Moved::To(second.commit.clone()));
    assert_eq!(found[0], Ok(Files { moved, ..first }));
}

/// What is there already was counted before, and isn't counted again when nothing can be fetched.
#[test]
fn room_without_a_network() {
    let (folder, first) = Folder::with_charts("room");
    folder.commit("charts", &["1.1.0"]);
    let second = folder.get("charts", "1.1").unwrap();
    make_old(&first.folder.with_file_name("1.1.0"));
    fs::rename(folder.at("charts"), folder.at("gone")).unwrap();
    let needed = [0, 1].map(|minor| (Version::new(1, minor, 0), None));
    let room = Room::new(2, 1 << 20);
    let url = folder.url("charts");
    let found = folder.store().get_within(&url, &needed, &room);
    assert_eq!(found, [Ok(first), Ok(second)]);
}
