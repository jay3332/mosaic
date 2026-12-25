//! The files that a program reads and writes.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};
use std::{fs, io, thread};

use mosaic_interp::platform::FileFailure;

use super::storage::{make_folder, write};

/// Something to do with a file.
#[derive(Clone, Debug)]
pub(super) enum Work {
    Read,
    Write { bytes: Vec<u8>, overwrite: bool },
    Remove,
    List,
}

/// What came out.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Done {
    Bytes(Result<Vec<u8>, FileFailure>),
    Nothing(Result<(), FileFailure>),
    Names(Result<Vec<String>, FileFailure>),
}

fn failure(error: &io::Error) -> FileFailure {
    match error.kind() {
        io::ErrorKind::NotFound => FileFailure::NotFound,
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => FileFailure::Denied,
        io::ErrorKind::AlreadyExists => FileFailure::AlreadyExists,
        _ => FileFailure::Other(error.to_string()),
    }
}

/// Where a file is. A path without a start is one in the folder of the program.
fn place(folder: &Path, path: &str) -> Result<PathBuf, FileFailure> {
    if path.contains('\0') {
        return Err(FileFailure::NotFound);
    }
    Ok(folder.join("files").join(path))
}

fn list(path: &Path, is_root: bool) -> Result<Vec<String>, FileFailure> {
    let entries = match fs::read_dir(path) {
        // The folder of the program is there from the start.
        Err(error) if is_root && error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        other => other.map_err(|error| failure(&error))?,
    };
    let names = entries.map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()));
    let mut names = names
        .collect::<io::Result<Vec<_>>>()
        .map_err(|error| failure(&error))?;
    names.sort();
    Ok(names)
}

/// Writes a file that isn't there yet.
fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        make_folder(folder)?;
    }
    let mut file = fs::File::create_new(path)?;
    file.write_all(bytes).inspect_err(|_| {
        let _ = fs::remove_file(path);
    })
}

/// How a file is: when it was changed and how large it is, or nothing if there is none.
type Look = Option<(SystemTime, u64)>;

fn look_at(path: &Path) -> Look {
    let about = fs::metadata(path).ok()?;
    Some((about.modified().ok()?, about.len()))
}

/// Something that waits until a file isn't as it was.
struct Wait<Id> {
    id: Id,
    path: PathBuf,
    was: Look,
}

struct Seen<Id> {
    /// How each file was when the program used it last.
    looks: HashMap<PathBuf, Look>,
    waits: Vec<Wait<Id>>,
    /// Whether a thread looks at the files from time to time.
    is_watched: bool,
}

/// What the program knows about its files, and what waits until somebody else changes one.
pub(super) struct Watch<Id>(Arc<Mutex<Seen<Id>>>);

impl<Id> Clone for Watch<Id> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<Id: Copy + PartialEq + Send + 'static> Watch<Id> {
    const PAUSE: Duration = Duration::from_millis(300);

    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(Seen {
            looks: HashMap::new(),
            waits: Vec::new(),
            is_watched: false,
        })))
    }

    fn seen(&self) -> MutexGuard<'_, Seen<Id>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Does something with a file, and keeps in mind how it is then.
    pub fn work(&self, folder: &Path, path: &str, work: Work) -> Done {
        let Ok(place) = place(folder, path) else {
            return self::work(folder, path, work);
        };
        // Whoever changes the file while it is read has changed it afterwards. While the program writes, nobody looks.
        if matches!(work, Work::Read) {
            let look = look_at(&place);
            let done = self::work(folder, path, work);
            self.seen().looks.insert(place, look);
            return done;
        }
        let mut seen = self.seen();
        let done = self::work(folder, path, work);
        // What the program wasn't able to write is as others have left it.
        if done == Done::Nothing(Ok(())) {
            let look = look_at(&place);
            for wait in seen.waits.iter_mut().filter(|wait| wait.path == place) {
                wait.was = look;
            }
            seen.looks.insert(place, look);
        }
        done
    }

    /// Calls `tell` once when the file isn't any more as it was when the program used it last.
    pub fn wait(&self, folder: &Path, path: &str, id: Id, tell: impl Fn(Id) + Send + 'static) {
        let Ok(place) = place(folder, path) else {
            return;
        };
        let mut seen = self.seen();
        let was = *(seen.looks.entry(place.clone())).or_insert_with_key(|place| look_at(place));
        seen.waits.push(Wait {
            id,
            path: place,
            was,
        });
        if seen.is_watched {
            return;
        }
        seen.is_watched = true;
        let own = self.clone();
        thread::spawn(move || {
            loop {
                let mut seen = own.seen();
                let Seen { looks, waits, .. } = &mut *seen;
                waits.retain(|wait| {
                    let now = look_at(&wait.path);
                    if now != wait.was {
                        looks.insert(wait.path.clone(), now);
                        tell(wait.id);
                    }
                    now == wait.was
                });
                if waits.is_empty() {
                    seen.is_watched = false;
                    return;
                }
                drop(seen);
                thread::sleep(Self::PAUSE);
            }
        });
    }

    pub fn cancel(&self, id: Id) {
        self.seen().waits.retain(|wait| wait.id != id);
    }
}

/// Does it. `folder` is that of the program.
pub(super) fn work(folder: &Path, path: &str, work: Work) -> Done {
    let place = place(folder, path);
    let of = |error: io::Error| failure(&error);
    match work {
        Work::Read => Done::Bytes(place.and_then(|place| fs::read(place).map_err(of))),
        Work::Write { bytes, overwrite } => {
            let write = if overwrite { write } else { write_new };
            Done::Nothing(place.and_then(|place| write(&place, &bytes).map_err(of)))
        }
        Work::Remove => Done::Nothing(place.and_then(|place| fs::remove_file(place).map_err(of))),
        Work::List => {
            let is_root = Path::new(path)
                .components()
                .all(|part| part == Component::CurDir);
            Done::Names(place.and_then(|place| list(&place, is_root)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestFolder;

    fn put(bytes: &[u8], overwrite: bool) -> Work {
        Work::Write {
            bytes: bytes.to_vec(),
            overwrite,
        }
    }

    #[test]
    fn only_what_others_change_is_told() {
        let folder = TestFolder::new(&[]);
        let at = folder.path();
        let watch = Watch::<u32>::new();
        let (tell, told) = std::sync::mpsc::channel();
        let wait = |path: &str, id| {
            let tell = tell.clone();
            watch.wait(at, path, id, move |id| tell.send(id).unwrap());
        };
        let long = Watch::<u32>::PAUSE * 3;

        watch.work(at, "a.txt", put(b"one", true));
        wait("a.txt", 1);
        watch.work(at, "a.txt", put(b"another", true));
        assert!(told.recv_timeout(long).is_err());
        fs::write(at.join("files/a.txt"), "by somebody else").unwrap();
        assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok(1));

        // Between two waits nothing is lost.
        fs::write(at.join("files/a.txt"), "and again").unwrap();
        wait("a.txt", 2);
        assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok(2));

        // A file that isn't there yet, and one that nobody waits for any more.
        wait("b.txt", 3);
        wait("c.txt", 4);
        watch.cancel(4);
        fs::write(at.join("files/c.txt"), "").unwrap();
        fs::write(at.join("files/b.txt"), "").unwrap();
        assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok(3));
        assert!(told.recv_timeout(long).is_err());

        // Others were faster, and that is news too.
        wait("d.txt", 5);
        fs::write(at.join("files/d.txt"), "").unwrap();
        let there = Done::Nothing(Err(FileFailure::AlreadyExists));
        assert_eq!(watch.work(at, "d.txt", put(b"", false)), there);
        assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok(5));
    }

    #[test]
    fn files_of_a_program() {
        let folder = TestFolder::new(&[("outside.txt", "there")]);
        let at = folder.path();
        let names =
            |names: &[&str]| Done::Names(Ok(names.iter().map(|n| (*n).to_owned()).collect()));
        assert_eq!(work(at, "", Work::List), names(&[]));
        assert_eq!(
            work(at, "a", Work::List),
            Done::Names(Err(FileFailure::NotFound))
        );
        assert_eq!(
            work(at, "a/b.txt", put(b"one", false)),
            Done::Nothing(Ok(()))
        );
        assert_eq!(
            work(at, "a/b.txt", put(b"other", false)),
            Done::Nothing(Err(FileFailure::AlreadyExists))
        );
        assert_eq!(
            work(at, "a/b.txt", put(b"two", true)),
            Done::Nothing(Ok(()))
        );
        assert_eq!(
            work(at, "a/b.txt", Work::Read),
            Done::Bytes(Ok(b"two".to_vec()))
        );
        assert_eq!(work(at, ".", Work::List), names(&["a"]));
        assert_eq!(work(at, "a", Work::List), names(&["b.txt"]));
        assert_eq!(work(at, "a/b.txt", Work::Remove), Done::Nothing(Ok(())));
        assert_eq!(
            work(at, "a/b.txt", Work::Read),
            Done::Bytes(Err(FileFailure::NotFound))
        );
        // The whole path of a file outside.
        let outside = folder.join("outside.txt");
        assert_eq!(
            work(at, outside.to_str().unwrap(), Work::Read),
            Done::Bytes(Ok(b"there".to_vec()))
        );
        assert_eq!(
            work(at, "a\0b", Work::Read),
            Done::Bytes(Err(FileFailure::NotFound))
        );
    }
}
