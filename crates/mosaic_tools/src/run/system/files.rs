//! The files that a program reads and writes.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};
use std::{fs, io, thread};

use mosaic_interp::Str;
use mosaic_interp::platform::{Alteration, FileEntry, FileFailure};

use super::disk::{self, Entry, Make, Problem};
use super::storage::make_folder;

/// Something to do with a file.
#[derive(Clone, Debug)]
pub(super) enum Work {
    Read,
    Part {
        from: i64,
        to: i64,
        whole_lines: bool,
    },
    Write {
        bytes: Vec<u8>,
        overwrite: bool,
    },
    Append {
        bytes: Vec<u8>,
        make: Make,
    },
    Alter {
        how: Alteration,
        to: String,
        make: Make,
    },
    Remove,
    Entry,
    Entries,
    Whole {
        make: Make,
    },
}

/// What came out.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Done {
    Bytes(Result<Vec<u8>, FileFailure>),
    Nothing(Result<(), FileFailure>),
    Entry(Result<Entry, FileFailure>),
    Entries(Result<Vec<Entry>, FileFailure>),
}

fn failure(problem: Problem) -> FileFailure {
    match problem {
        Problem::NotFound => FileFailure::NotFound,
        Problem::Denied => FileFailure::Denied,
        Problem::AlreadyExists => FileFailure::AlreadyExists,
        Problem::Failed(why) => FileFailure::Other(why),
    }
}

/// Where a file is. A path without a start begins in the folder for files.
fn place(folder: &Path, path: &str) -> Result<PathBuf, FileFailure> {
    if path.contains('\0') {
        return Err(FileFailure::NotFound);
    }
    Ok(disk::real(folder.join(path)))
}

/// What a program gets for it. Its texts stay on the thread of the program.
pub(super) fn given(entry: Entry) -> FileEntry {
    FileEntry {
        path: Str::new(&entry.path),
        name: Str::new(&entry.name),
        size: entry.size,
        changed: entry.changed,
        is_folder: entry.is_folder,
    }
}

/// A pipe or a device at this path, if it is one.
pub(super) fn pipe(folder: &Path, path: &str) -> Option<PathBuf> {
    place(folder, path)
        .ok()
        .filter(|place| disk::is_stream(place))
}

/// All that comes out of it, which can take as long as the program runs.
pub(super) fn read_pipe(place: &Path) -> Done {
    Done::Bytes(disk::stream(place).map_err(failure))
}

/// Writes a file where somebody has chosen to save it, in one step.
///
/// # Errors
/// When the system refuses it.
pub fn save(path: &Path, bytes: &[u8]) -> io::Result<()> {
    disk::replace(path, bytes, true).map(drop)
}

/// What a program gets for files or folders that somebody has chosen or dropped. Those that can't be used are left out.
pub fn chosen(paths: &[PathBuf]) -> Vec<FileEntry> {
    let look = |path: &PathBuf| disk::entry(path, &disk::shown(path)).ok().map(given);
    paths.iter().filter_map(look).collect()
}

/// The same for the place that somebody has chosen for a file, which may be there already.
pub fn chosen_place(path: &Path) -> FileEntry {
    let shown = disk::shown(path);
    disk::entry(path, &shown).map_or_else(
        |_| FileEntry {
            name: Str::new(&path.file_name().unwrap_or_default().to_string_lossy()),
            path: Str::new(&shown),
            size: 0,
            changed: None,
            is_folder: false,
        },
        given,
    )
}

/// All of a file.
fn read(place: &Path) -> Result<Vec<u8>, Problem> {
    let mut file = disk::open(place)?;
    if file.metadata()?.len() > disk::MOST {
        return Err(Problem::Failed(disk::LARGER.to_owned()));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn write(place: &Path, bytes: &[u8], overwrite: bool) -> Result<(), Problem> {
    disk::make_above(place, make_folder)?;
    disk::write(place, bytes, overwrite).map(drop)
}

/// How a file is: when it was changed and how large it is, or nothing if there is none.
type Look = Option<(SystemTime, u64)>;

fn look_at(path: &Path) -> Look {
    let about = fs::metadata(path).ok()?;
    Some((about.modified().ok()?, about.len()))
}

/// What a file isn't any more when a wait ends.
#[derive(Clone, Copy)]
enum Before {
    /// How the program saw it last.
    Known(Look),
    /// The size and the time that the program has from it.
    Given(u64, Option<f64>),
}

impl Before {
    fn is_now(self, path: &Path) -> bool {
        match self {
            Self::Known(look) => look_at(path) == look,
            Self::Given(size, time) => {
                fs::metadata(path).is_ok_and(|about| disk::size_and_time(&about) == (size, time))
            }
        }
    }
}

struct Wait<Id> {
    id: Id,
    path: PathBuf,
    was: Before,
}

struct Seen<Id> {
    /// How each file was when the program used it last.
    looks: HashMap<PathBuf, Look>,
    waits: Vec<Wait<Id>>,
    /// What the program changes at this moment.
    own: Vec<PathBuf>,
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
            own: Vec::new(),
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
        let mut own = vec![place.clone()];
        match &work {
            // Whoever changes the file while it is read has changed it afterwards.
            Work::Read => {
                let look = look_at(&place);
                let done = self::work(folder, path, work);
                self.seen().looks.insert(place, look);
                return done;
            }
            Work::Part { .. } | Work::Entry | Work::Entries | Work::Whole { .. } => {
                return self::work(folder, path, work);
            }
            Work::Alter { to, .. } => own.extend(self::place(folder, to)),
            Work::Write { .. } | Work::Append { .. } | Work::Remove => {}
        }
        self.seen().own.clone_from(&own);
        let done = self::work(folder, path, work);
        let mut seen = self.seen();
        seen.own.clear();
        // What the program wasn't able to write is as others have left it.
        if done == Done::Nothing(Ok(())) {
            let is_own = |path: &Path| own.iter().any(|own| path.starts_with(own));
            let Seen { looks, waits, .. } = &mut *seen;
            for wait in waits.iter_mut().filter(|wait| is_own(&wait.path)) {
                if let Before::Known(look) = &mut wait.was {
                    *look = look_at(&wait.path);
                }
            }
            for (path, look) in looks.iter_mut().filter(|(path, _)| is_own(path)) {
                *look = look_at(path);
            }
            looks.extend(own.iter().map(|path| (path.clone(), look_at(path))));
        }
        done
    }

    /// Calls `tell` once when the file isn't any more as it was when the program used it last, or as it is `given`.
    pub fn wait(
        &self,
        folder: &Path,
        path: &str,
        given: Option<(u64, Option<f64>)>,
        id: Id,
        tell: impl Fn(Id) + Send + 'static,
    ) {
        let Ok(place) = place(folder, path) else {
            return;
        };
        let mut seen = self.seen();
        let was = match given {
            Some((size, time)) => Before::Given(size, time),
            None => {
                let look = seen.looks.entry(place.clone());
                Before::Known(*look.or_insert_with_key(|place| look_at(place)))
            }
        };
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
                let Seen {
                    looks, waits, own, ..
                } = &mut *seen;
                waits.retain(|wait| {
                    let is_known = matches!(wait.was, Before::Known(_));
                    if is_known && own.iter().any(|own| wait.path.starts_with(own)) {
                        return true;
                    }
                    let is_same = wait.was.is_now(&wait.path);
                    if !is_same {
                        if is_known {
                            looks.insert(wait.path.clone(), look_at(&wait.path));
                        }
                        tell(wait.id);
                    }
                    is_same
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

/// Does it. `folder` is where paths begin.
pub(super) fn work(folder: &Path, path: &str, work: Work) -> Done {
    let place = place(folder, path);
    match work {
        Work::Read => Done::Bytes(place.and_then(|place| read(&place).map_err(failure))),
        Work::Write { bytes, overwrite } => {
            Done::Nothing(place.and_then(|place| write(&place, &bytes, overwrite).map_err(failure)))
        }
        Work::Remove => {
            Done::Nothing(place.and_then(|place| disk::remove(&place).map_err(failure)))
        }
        Work::Part {
            from,
            to,
            whole_lines,
        } => Done::Bytes(
            place.and_then(|place| disk::part(&place, from, to, whole_lines).map_err(failure)),
        ),
        Work::Append { bytes, make } => Done::Nothing(place.and_then(|place| {
            let done = disk::append(&place, &bytes, make);
            done.map(drop).map_err(failure)
        })),
        Work::Alter { how, to, make } => Done::Nothing(place.and_then(|from| {
            let to = self::place(folder, &to)?;
            let done = match how {
                Alteration::MakeFolder => disk::make_folder(&from, make),
                Alteration::Move => disk::rename(&from, &to, make),
                Alteration::Copy => disk::copy(&from, &to, make),
                Alteration::Replace => disk::move_over(&from, &to, make),
            };
            done.map_err(failure)
        })),
        Work::Entry => {
            Done::Entry(place.and_then(|place| disk::entry(&place, path).map_err(failure)))
        }
        Work::Entries => {
            Done::Entries(place.and_then(|place| disk::entries(&place, path).map_err(failure)))
        }
        Work::Whole { make } => Done::Bytes(place.and_then(|place| {
            let whole = disk::whole_path(&place, make);
            whole.map(String::into_bytes).map_err(failure)
        })),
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
        let at = &folder.join("files");
        let watch = Watch::<u32>::new();
        let (tell, told) = std::sync::mpsc::channel();
        let wait = |path: &str, id| {
            let tell = tell.clone();
            watch.wait(at, path, None, id, move |id| tell.send(id).unwrap());
        };
        let long = Watch::<u32>::PAUSE * 3;

        watch.work(at, "a.txt", put(b"one", true));
        wait("a.txt", 1);
        watch.work(at, "a.txt", put(b"another", true));
        assert!(told.recv_timeout(long).is_err());
        fs::write(at.join("a.txt"), "by somebody else").unwrap();
        assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok(1));

        // Between two waits nothing is lost.
        fs::write(at.join("a.txt"), "and again").unwrap();
        wait("a.txt", 2);
        assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok(2));

        // A file that isn't there yet, and one that nobody waits for any more.
        wait("b.txt", 3);
        wait("c.txt", 4);
        watch.cancel(4);
        fs::write(at.join("c.txt"), "").unwrap();
        fs::write(at.join("b.txt"), "").unwrap();
        assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok(3));
        assert!(told.recv_timeout(long).is_err());

        // Others were faster, and that is news too.
        wait("d.txt", 5);
        fs::write(at.join("d.txt"), "").unwrap();
        let there = Done::Nothing(Err(FileFailure::AlreadyExists));
        assert_eq!(watch.work(at, "d.txt", put(b"", false)), there);
        assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok(5));

        // A whole folder of the program goes elsewhere, and a file in it is waited for.
        watch.work(at, "e/f.txt", put(b"", true));
        wait("e/f.txt", 6);
        let alter = Work::Alter {
            how: Alteration::Move,
            to: "g".to_owned(),
            make: |path| fs::create_dir_all(path),
        };
        assert_eq!(watch.work(at, "e", alter), Done::Nothing(Ok(())));
        assert!(told.recv_timeout(long).is_err());

        // What a file was like is known.
        let about = fs::metadata(at.join("g/f.txt")).unwrap();
        let (size, time) = disk::size_and_time(&about);
        for (given, id) in [((size, time), 7), ((size + 1, time), 8)] {
            let tell = tell.clone();
            watch.wait(at, "g/f.txt", Some(given), id, move |id| {
                tell.send(id).unwrap();
            });
        }
        assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok(8));
        fs::write(at.join("g/f.txt"), "more").unwrap();
        assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok(7));
    }

    #[test]
    fn files_of_a_program() {
        let folder = TestFolder::new(&[("outside.txt", "there")]);
        let at = &folder.join("files");
        let entries = |path: &str| match work(at, path, Work::Entries) {
            Done::Entries(Ok(all)) => all.iter().map(|file| file.path.to_string()).collect(),
            _ => vec!["?".to_owned()],
        };
        assert_eq!(entries(""), Vec::<String>::new());
        assert_eq!(
            work(at, "a", Work::Entries),
            Done::Entries(Err(FileFailure::NotFound))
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
        assert_eq!(entries("."), ["a"]);
        assert_eq!(entries("a"), ["a/b.txt"]);
        let make: Make = |path| fs::create_dir_all(path);
        let whole = at.join("c/d.db").to_str().unwrap().as_bytes().to_vec();
        assert_eq!(
            work(at, "c/d.db", Work::Whole { make }),
            Done::Bytes(Ok(whole))
        );
        assert_eq!(entries("c"), Vec::<String>::new());
        fs::remove_dir(at.join("c")).unwrap();
        let part = Work::Part {
            from: 1,
            to: 9,
            whole_lines: false,
        };
        assert_eq!(work(at, "a/b.txt", part), Done::Bytes(Ok(b"wo".to_vec())));
        let more = Work::Append {
            bytes: b"!".to_vec(),
            make: |path| fs::create_dir_all(path),
        };
        assert_eq!(work(at, "a/b.txt", more), Done::Nothing(Ok(())));
        let Done::Entry(Ok(file)) = work(at, "a/b.txt", Work::Entry) else {
            panic!("it is there");
        };
        assert_eq!(
            (&*file.name, file.size, file.is_folder),
            ("b.txt", 4, false)
        );
        assert_eq!(chosen(&[at.join("a/b.txt"), at.join("c")]).len(), 1);
        assert_eq!(&*chosen_place(&at.join("c.txt")).name, "c.txt");
        let is_folder = FileFailure::Other("this is a folder".to_owned());
        assert_eq!(
            work(at, "a", Work::Read),
            Done::Bytes(Err(is_folder.clone()))
        );
        for refused in [put(b"x", true), Work::Remove] {
            assert_eq!(
                work(at, "a", refused),
                Done::Nothing(Err(is_folder.clone()))
            );
        }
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
