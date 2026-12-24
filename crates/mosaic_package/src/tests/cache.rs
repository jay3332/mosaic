//! What time, other programs and other people do to the cache.

use std::path::{Path, PathBuf};
use std::sync::Barrier;
use std::time::{Duration, SystemTime};
use std::{fs, thread};

use super::stores::Folder;
use crate::store::move_to;
use crate::{Files, Problem};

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
        .write(place.is_file())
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
