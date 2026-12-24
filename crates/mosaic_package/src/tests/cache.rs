//! What time, other programs and other people do to the cache.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::stores::Folder;
use crate::Files;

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
