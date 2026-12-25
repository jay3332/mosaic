//! The folder for what a build makes. Everything is written into a new folder beside it, which takes its place at the end. So a build that is
//! stopped or fails leaves what was there before.

use std::collections::BTreeSet;
use std::fs::{self, File, TryLockError};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::answer::Failure;
use crate::files::{describe, shown};
use crate::workspace::one_path;

/// Names the files that a build has made, one in each line. What isn't in it belongs to somebody else.
const LIST: &str = ".mosaic-build";

/// A folder that is being made.
#[derive(Debug)]
pub struct Folder {
    /// Where it goes.
    place: PathBuf,
    /// Where it is until then.
    new: PathBuf,
    /// Where the one before goes for a moment.
    old: PathBuf,
    files: Vec<(String, u64)>,
    /// Nobody else builds into the same folder as long as this is open.
    _lock: Option<File>,
}

impl Folder {
    /// Begins one. Nothing is there yet that anybody could see.
    pub fn new(place: &Path) -> Result<Self, Failure> {
        let place = std::path::absolute(place).map_err(|e| cannot(place, "written", &e))?;
        // What a link leads to is replaced, and not the link.
        let place = one_path(&place);
        let (Some(parent), Some(name)) = (place.parent(), place.file_name()) else {
            return Err(Failure::usage(
                "the result can't take the place of a whole disk",
            ));
        };
        fs::create_dir_all(parent).map_err(|e| cannot(parent, "made", &e))?;
        let beside = |ending: &str| {
            let mut hidden = std::ffi::OsString::from(".");
            hidden.push(name);
            hidden.push(ending);
            parent.join(hidden)
        };
        let folder = Self {
            new: beside(".new"),
            old: beside(".old"),
            files: Vec::new(),
            _lock: lock(&place)?,
            place,
        };
        folder.recover()?;
        folder.look()?;
        fs::create_dir(&folder.new).map_err(|e| cannot(&folder.place, "written", &e))?;
        Ok(folder)
    }

    /// Clears up after a build that was stopped.
    fn recover(&self) -> Result<(), Failure> {
        if self.old.exists() {
            if self.place.exists() {
                // The files of others go first into the new folder, so what is left here can be made again.
                self.keep_others()?;
                remove(&self.old)?;
            } else {
                fs::rename(&self.old, &self.place)
                    .map_err(|e| cannot(&self.place, "written", &e))?;
            }
        }
        if self.new.exists() {
            remove(&self.new)?;
        }
        Ok(())
    }

    /// Makes sure that nothing gets lost that no build has made.
    fn look(&self) -> Result<(), Failure> {
        if !self.place.exists() {
            return Ok(());
        }
        if !self.place.is_dir() {
            return Err(Failure::usage(format!(
                "`{}` is a file, and the result needs a folder",
                shown(&self.place)
            )));
        }
        let mut inside = fs::read_dir(&self.place).map_err(|e| cannot(&self.place, "read", &e))?;
        if inside.next().is_some() && !self.place.join(LIST).is_file() {
            return Err(Failure::usage(format!(
                "`{}` has files that no build has made",
                shown(&self.place)
            ))
            .hint("Give a new or empty folder with `--out`, or empty this one."));
        }
        Ok(())
    }

    /// Where it is until it is finished, for those who write into it themselves. They say with [`Self::has`] what they have made.
    pub fn path(&self) -> &Path {
        &self.new
    }

    /// Something is in it now that was made in another way: a file, or a folder that people see as one thing.
    pub fn has(&mut self, name: &str, size: u64) {
        self.files.push((name.to_owned(), size));
    }

    /// Writes a file. Its path has `/` between its parts.
    pub fn write(&mut self, path: &str, bytes: &[u8]) -> Result<(), Failure> {
        let place = self.new.join(path);
        let write = || {
            fs::create_dir_all(place.parent().unwrap_or(&self.new))?;
            fs::write(&place, bytes)
        };
        write().map_err(|e| cannot(&self.place.join(path), "written", &e))?;
        self.files.push((path.to_owned(), bytes.len() as u64));
        Ok(())
    }

    /// Puts it in its place, and gives the files with their sizes.
    pub fn finish(mut self) -> Result<Vec<(String, u64)>, Failure> {
        let mut list = String::new();
        for path in others(&self.new)? {
            // With `/` on every system, and what isn't text is no file of a build.
            let parts = path.iter().map(|part| part.to_string_lossy());
            list.push_str(&parts.collect::<Vec<_>>().join("/"));
            list.push('\n');
        }
        fs::write(self.new.join(LIST), list).map_err(|e| cannot(&self.place, "written", &e))?;
        if self.place.exists() {
            for path in others(&self.place)? {
                if self.new.join(&path).exists() {
                    return Err(Failure::usage(format!(
                        "`{}` is in the way: the program has a file with this name, and no build has made this one",
                        shown(&self.place.join(path))
                    ))
                    .hint("Move it somewhere else."));
                }
            }
            fs::rename(&self.place, &self.old).map_err(|e| cannot(&self.place, "replaced", &e))?;
        }
        if let Err(error) = fs::rename(&self.new, &self.place) {
            let _ = fs::rename(&self.old, &self.place);
            return Err(cannot(&self.place, "written", &error));
        }
        if self.old.exists() {
            self.keep_others()?;
            remove(&self.old)?;
        }
        Ok(std::mem::take(&mut self.files))
    }

    /// Takes what others have put into the old folder over into the new one.
    fn keep_others(&self) -> Result<(), Failure> {
        for path in others(&self.old)? {
            let to = self.place.join(&path);
            if to.exists() {
                return Err(Failure::tool(format!(
                    "`{}` can't be kept, because there is another one",
                    shown(&self.old.join(path))
                )));
            }
            let parent = to.parent().unwrap_or(&self.place);
            fs::create_dir_all(parent)
                .and_then(|()| fs::rename(self.old.join(&path), &to))
                .map_err(|e| cannot(&to, "kept", &e))?;
        }
        Ok(())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // After a build that worked, it isn't there any more.
        let _ = fs::remove_dir_all(&self.new);
    }
}

/// The files in a folder that no build has made. Links are files here, wherever they lead.
fn others(folder: &Path) -> Result<Vec<PathBuf>, Failure> {
    let unreadable = |e: io::Error| cannot(folder, "read", &e);
    let list = match fs::read_to_string(folder.join(LIST)) {
        Ok(list) => list,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(unreadable(e)),
    };
    let mut made: BTreeSet<PathBuf> = list.lines().map(PathBuf::from).collect();
    made.insert(LIST.into());
    let (mut found, mut work) = (Vec::new(), vec![PathBuf::new()]);
    while let Some(below) = work.pop() {
        for entry in fs::read_dir(folder.join(&below)).map_err(unreadable)? {
            let entry = entry.map_err(unreadable)?;
            let path = below.join(entry.file_name());
            if entry.file_type().map_err(unreadable)?.is_dir() {
                work.push(path);
            } else if !made.contains(&path) {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Makes sure that only one build at a time writes into a folder. Where locks don't work, there is none.
fn lock(place: &Path) -> Result<Option<File>, Failure> {
    let mut hash = DefaultHasher::new();
    place.hash(&mut hash);
    let name = format!("mosaic-build-{:016x}.lock", hash.finish());
    let options = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(std::env::temp_dir().join(name));
    let Ok(file) = options else {
        return Ok(None);
    };
    // The one before may be about to end.
    let mut locked = file.try_lock();
    for _ in 0..10 {
        if !matches!(locked, Err(TryLockError::WouldBlock)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
        locked = file.try_lock();
    }
    match locked {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Err(Failure::tool(format!(
            "another build is writing into `{}`",
            shown(place)
        ))
        .hint("Wait until it is done, or give another folder with `--out`.")),
        Err(TryLockError::Error(_)) => Ok(None),
    }
}

fn remove(folder: &Path) -> Result<(), Failure> {
    fs::remove_dir_all(folder).map_err(|e| cannot(folder, "removed", &e))
}

fn cannot(place: &Path, what: &str, error: &io::Error) -> Failure {
    Failure::tool(format!(
        "`{}` can't be {what}: {}",
        shown(place),
        describe(error)
    ))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::Folder;

    /// An empty folder that is gone after the test.
    struct Room(PathBuf);

    impl Room {
        fn new(name: &str) -> Self {
            let place =
                std::env::temp_dir().join(format!("mosaic build {name} {}", std::process::id()));
            let _ = fs::remove_dir_all(&place);
            fs::create_dir_all(&place).expect("a folder");
            Self(place)
        }

        fn names(&self) -> Vec<String> {
            let entries = fs::read_dir(&self.0).expect("the folder");
            let names = entries.map(|e| {
                e.expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            });
            let mut names: Vec<String> = names.collect();
            names.sort();
            names
        }
    }

    impl Drop for Room {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn make(room: &Room, files: &[(&str, &str)]) -> Result<(), String> {
        let mut folder = Folder::new(&room.0.join("web")).map_err(|f| f.message)?;
        for (path, text) in files {
            folder.write(path, text.as_bytes()).map_err(|f| f.message)?;
        }
        folder.finish().map(|_| ()).map_err(|f| f.message)
    }

    #[test]
    fn takes_the_place_of_the_last_one() {
        let room = Room::new("again");
        make(&room, &[("app.js", "1"), ("assets/a.png", "a")]).expect("the first");
        let web = room.0.join("web");
        fs::write(web.join("CNAME"), "example.com").expect("a file of somebody");
        make(&room, &[("app.js", "2")]).expect("the second");
        assert_eq!(fs::read_to_string(web.join("app.js")).expect("made"), "2");
        assert_eq!(
            fs::read_to_string(web.join("CNAME")).expect("kept"),
            "example.com"
        );
        assert!(!web.join("assets").exists());
        assert_eq!(room.names(), ["web"]);
    }

    #[test]
    fn leaves_what_was_there() {
        let room = Room::new("stopped");
        make(&room, &[("app.js", "1")]).expect("the first");
        let mut second = Folder::new(&room.0.join("web")).expect("a folder");
        second.write("app.js", b"2").expect("a file");
        let other = Folder::new(&room.0.join("web")).expect_err("only one at a time");
        assert!(
            other.message.starts_with("another build is writing into"),
            "{}",
            other.message
        );
        drop(second);
        assert_eq!(
            fs::read_to_string(room.0.join("web/app.js")).expect("still there"),
            "1"
        );
        assert_eq!(room.names(), ["web"]);
    }

    #[test]
    fn goes_on_after_a_crash() {
        let room = Room::new("crash");
        make(&room, &[("app.js", "1")]).expect("the first");
        let web = room.0.join("web");
        fs::write(web.join("mine"), "mine").expect("a file of somebody");
        // Between the two steps at the end.
        fs::rename(&web, room.0.join(".web.old")).expect("moved");
        fs::create_dir(room.0.join(".web.new")).expect("a folder");
        make(&room, &[("app.js", "2")]).expect("the second");
        assert_eq!(fs::read_to_string(web.join("app.js")).expect("made"), "2");
        assert_eq!(fs::read_to_string(web.join("mine")).expect("kept"), "mine");
        // After both.
        fs::create_dir(room.0.join(".web.old")).expect("a folder");
        fs::rename(web.join("mine"), room.0.join(".web.old/mine")).expect("moved");
        make(&room, &[("app.js", "3")]).expect("the third");
        assert_eq!(fs::read_to_string(web.join("mine")).expect("kept"), "mine");
        assert_eq!(room.names(), ["web"]);
    }

    #[test]
    fn touches_nothing_of_others() {
        let room = Room::new("others");
        let web = room.0.join("web");
        fs::create_dir(&web).expect("a folder");
        fs::write(web.join("thesis.txt"), "years").expect("a file of somebody");
        let refused = make(&room, &[("app.js", "1")]).expect_err("not ours");
        assert!(
            refused.ends_with("has files that no build has made"),
            "{refused}"
        );
        fs::remove_file(web.join("thesis.txt")).expect("removed");
        make(&room, &[("app.js", "1")]).expect("an empty folder is fine");
        fs::create_dir(web.join("assets")).expect("a folder");
        fs::write(web.join("assets/a.png"), "mine").expect("a file of somebody");
        let refused = make(&room, &[("assets/a.png", "a")]).expect_err("in the way");
        assert!(refused.contains("is in the way"), "{refused}");
        assert_eq!(
            fs::read_to_string(web.join("assets/a.png")).expect("there"),
            "mine"
        );
        assert_eq!(fs::read_to_string(web.join("app.js")).expect("there"), "1");
        assert_eq!(room.names(), ["web"]);
    }
}
