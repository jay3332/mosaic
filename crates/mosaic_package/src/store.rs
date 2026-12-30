//! The folder where the files of versions are kept, shared by all projects of a user.
//!
//! ```text
//! packages/charts-1f0c…/2.1.0-9b1d6c3a5e7f/…       the files of a commit
//! packages/charts-1f0c…/2.1.0-9b1d6c3a5e7f.commit  its name, the hash of the files, where they are, and what the tag of
//!                                                  the version names if it isn't this commit
//! packages/charts-1f0c…/2.1.0-9b1d6c3a5e7f.old     beside a folder that goes a day after this file was written
//! packages/charts-1f0c…/2.1.0                      the commit that the tag named
//! packages/charts-1f0c…/lock                       held by who writes there
//! packages/work/                                   what isn't finished
//! lock                                             held by who writes a `mosaic.toml` or `mosaic.lock`
//! ```
//!
//! **Stopped at any moment.** Files are written in `work`, and their folder is moved to its place as a whole. Only then the
//! note about the commit is written, which is moved to its place, too. Without the note, the folder doesn't count.
//!
//! **Several at once.** Readers need no lock, because a folder with a note is never changed or removed as long as the note
//! names it. If somebody has changed files, the right ones get another folder, and then the note names that one. Those who
//! write into the folder of a repository wait for each other, so nothing is fetched twice.

use std::ffi::OsStr;
use std::fs::TryLockError;
use std::io::Write;
use std::path::{self, Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use std::{env, fs, io, process, thread};

use super::Problem;
use super::files::{REST, age, is_older, is_own_name, own_name, patiently, replace, unfinished};
use super::git::{Clone, HashList, Moved, Tags, is_object_name};
use super::lock::LockedVersion;
use super::sha256;
use super::site::Served;
use super::tree::brief;
use super::version::Version;

type Get<T> = Result<T, Problem>;

/// The files of a version.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Files {
    /// Where they are.
    pub folder: PathBuf,
    /// The name of their commit.
    pub commit: String,
    /// `sha256:` and the hash of a list with the hash and path of each file.
    pub hash: String,
    /// How many bytes they need on the disk, or a few more.
    pub size: u64,
    /// For a version in `mosaic.lock`: what its tag names instead of the commit there, as of when somebody asked last.
    pub moved: Option<Moved>,
}

/// What all versions of a program may take together. Otherwise a few small repositories could ask for each other's versions
/// without an end, and fill the disk.
pub(crate) struct Room {
    /// How many versions and bytes there can still be.
    left: Mutex<(u64, u64)>,
}

impl Room {
    pub fn new(versions: u64, bytes: u64) -> Self {
        Self {
            left: Mutex::new((versions, bytes)),
        }
    }

    /// Takes the room for a version.
    fn take(&self, size: u64) -> Get<()> {
        let mut left = self.left.lock().unwrap_or_else(PoisonError::into_inner);
        let why = match (left.0.checked_sub(1), left.1.checked_sub(size)) {
            (Some(versions), Some(bytes)) => {
                *left = (versions, bytes);
                return Ok(());
            }
            (None, _) => "the program has too many packages",
            (_, None) => "the packages of the program are too large together",
        };
        Err(Problem::Refused(why.to_owned()))
    }
}

/// Far more than programs have.
impl Default for Room {
    fn default() -> Self {
        Self::new(5_000, 4 << 30)
    }
}

/// A folder with versions.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Store {
    /// The folder. If this is empty, there is none, and no version can be used.
    pub cache: PathBuf,
    /// Never use the network. What isn't in the folder is a [`Problem::Offline`].
    pub offline: bool,
    /// A list with the files of versions, which is asked before their repositories: the address of a server, or a folder. See
    /// [`default_files`](crate::default_files).
    pub files: Option<String>,
}

/// A version that is needed, and what `mosaic.lock` says about it.
pub type Needed<'a> = (Version, Option<&'a LockedVersion>);

/// How long nobody asks again what a tag names. Commands look for packages several times.
const MOMENT: Duration = Duration::from_secs(60);
/// How long to wait for somebody else who fetches from the same repository. Nobody needs as long as this for one version.
const LONGEST_WAIT: Duration = Duration::from_secs(20 * 60);

/// What the store knows about a version.
enum Known {
    Here(Files),
    /// Nothing, or files that somebody has changed, with their hash.
    Missing(Option<String>),
}

/// The note about a commit.
struct Note {
    commit: String,
    hash: String,
    /// The name of the folder with the files.
    folder: String,
    /// See [`Files::size`].
    size: u64,
    /// What [`stamp`] gave for the folder when the hash was made.
    stamp: u64,
    /// See [`Files::moved`]. It is kept because the files are fetched only once, and whoever builds next has to know, too.
    moved: Option<Moved>,
}

impl Note {
    fn read(place: &Path) -> Option<Self> {
        let text = fs::read_to_string(place).ok()?;
        let mut lines = text.lines();
        let mut next = |name: &str| {
            let line = lines.next()?.strip_prefix(name)?;
            line.strip_prefix(' ')
        };
        let note = Self {
            commit: next("commit")?.to_owned(),
            hash: next("hash")?.to_owned(),
            folder: next("folder")?.to_owned(),
            size: next("size")?.parse().ok()?,
            stamp: u64::from_str_radix(next("stamp")?, 16).ok()?,
            // Most have no such line.
            moved: next("moved").map(|commit| match commit {
                "" => Moved::Gone,
                _ => Moved::To(commit.to_owned()),
            }),
        };
        // It is the name of a folder, not a way out.
        (!note.folder.contains(['/', '\\']) && !note.folder.starts_with('.')).then_some(note)
    }

    fn write(&self, place: &Path) -> io::Result<()> {
        let Self {
            commit,
            hash,
            folder,
            size,
            stamp,
            moved,
        } = self;
        let moved = match moved {
            None => String::new(),
            Some(Moved::Gone) => "moved \n".to_owned(),
            Some(Moved::To(commit)) => format!("moved {commit}\n"),
        };
        let text = format!(
            "commit {commit}\nhash {hash}\nfolder {folder}\nsize {size}\nstamp {stamp:016x}\n{moved}"
        );
        replace(place, text.as_bytes())
    }
}

impl Store {
    /// The files of versions of one repository. What isn't in the folder is fetched.
    pub fn get(&self, url: &str, needed: &[Needed]) -> Vec<Get<Files>> {
        self.get_within(url, needed, &Room::default())
    }

    /// The same for a program with other packages.
    pub(crate) fn get_within(&self, url: &str, needed: &[Needed], room: &Room) -> Vec<Get<Files>> {
        self.fetch_missing(url, needed, room, self.known(url, needed, room))
    }

    /// Fetches what isn't [known](Self::known).
    pub(crate) fn fetch_missing(
        &self,
        url: &str,
        needed: &[Needed],
        room: &Room,
        mut results: Vec<Option<Get<Files>>>,
    ) -> Vec<Get<Files>> {
        if results.iter().any(Option::is_none)
            && let Err(problem) = self.fetch(url, needed, room, &mut results)
        {
            // Without a network, or in a cache that can only be read, what a tag named last is better than nothing.
            let offline = Self {
                offline: true,
                ..self.clone()
            };
            let place = self.place(url);
            for (result, (version, locked)) in results.iter_mut().zip(needed) {
                if result.is_none() {
                    let last = offline.look(&place, *version, *locked, room);
                    *result = Some(match last {
                        Ok(Some(files)) => {
                            // As if the tag still named it, so that a command that looks twice gets the same twice, and
                            // waits only once for a server that says nothing.
                            if locked.is_none() {
                                let _ =
                                    replace(&tag_note(&place, *version), files.commit.as_bytes());
                            }
                            Ok(files)
                        }
                        _ => Err(problem.clone()),
                    });
                }
            }
        }
        results
            .into_iter()
            .map(|result| result.unwrap_or(Err(Problem::Offline)))
            .collect()
    }

    /// The same without fetching: nothing for those that would have to be fetched.
    pub(crate) fn known(
        &self,
        url: &str,
        needed: &[Needed],
        room: &Room,
    ) -> Vec<Option<Get<Files>>> {
        // It would mean the current folder, where anything can be.
        if self.cache.as_os_str().is_empty() {
            return vec![Some(Err(Problem::NoPlace)); needed.len()];
        }
        let place = self.place(url);
        let needed = needed.iter();
        needed
            .map(|(version, locked)| self.look(&place, *version, *locked, room).transpose())
            .collect()
    }

    /// All versions that a repository has, from the oldest to the newest. This always asks the repository.
    pub fn versions(&self, url: &str) -> Get<Vec<Version>> {
        if self.offline {
            return Err(Problem::Offline);
        }
        let served = self.served(url);
        if let Ok(Some(package)) = &served {
            return Ok(package.releases.offered().collect());
        }
        let tags = Tags::of(url).map_err(|why| also(why, served.err()))?;
        // Whoever asks wants to know what is new, and that can be a tag, too. Somebody who fetches there does the same.
        let place = self.place(url);
        if !self.cache.as_os_str().is_empty()
            && place.is_dir()
            && let Ok(_alone) = hold(&place.join("lock"), Duration::ZERO)
        {
            compare(&place, &tags);
        }
        Ok(tags.versions.to_vec())
    }

    /// Why no version that begins like this can be chosen, if somebody has withdrawn it.
    pub(crate) fn withdrawn(&self, url: &str, is_it: impl Fn(Version) -> bool) -> Option<String> {
        let package = self.served(url).ok()??;
        let mut versions = package.releases.versions.iter();
        let found = versions.find(|one| is_it(one.version) && one.withdrawn.is_some())?;
        let why = brief(found.withdrawn.as_deref()?);
        Some(format!("version {} was withdrawn: {why}", found.version))
    }

    /// Waits until no other command changes a `mosaic.toml` or `mosaic.lock`, which takes only a moment. If this doesn't
    /// work, they are changed all the same.
    pub(crate) fn alone(&self) -> Option<fs::File> {
        if self.cache.as_os_str().is_empty() {
            return None;
        }
        fs::create_dir_all(&self.cache).ok()?;
        hold(&self.cache.join("lock"), Duration::from_secs(10)).ok()
    }

    fn place(&self, url: &str) -> PathBuf {
        self.cache.join("packages").join(folder_name(url))
    }

    /// The files if they are there, an error if there is no way to get them, and nothing if they have to be fetched.
    fn look(
        &self,
        place: &Path,
        version: Version,
        locked: Option<&LockedVersion>,
        room: &Room,
    ) -> Get<Option<Files>> {
        let commit = match locked {
            Some(locked) => Some(locked.commit.clone()).filter(|commit| is_object_name(commit)),
            // The tag may have moved. Without an entry in the lock, others would get another commit than who has it here.
            None if !self.offline
                && age(&tag_note(place, version)).is_none_or(|age| age > MOMENT) =>
            {
                None
            }
            None => fs::read_to_string(tag_note(place, version))
                .ok()
                .map(|text| text.trim().to_owned())
                .filter(|commit| is_object_name(commit)),
        };
        let known = match commit {
            Some(commit) => match find(place, version, &commit) {
                // A file that can't be read is as good as none, as long as there is another place to get it from.
                Err(_) if !self.offline => Known::Missing(None),
                found => found?,
            },
            None => Known::Missing(None),
        };
        match (known, locked) {
            (Known::Here(files), Some(locked)) if files.hash != locked.hash => {
                Err(Problem::Changed(files.hash))
            }
            (Known::Here(mut files), _) => {
                room.take(files.size)?;
                if locked.is_none() {
                    files.moved = None;
                }
                Ok(Some(files))
            }
            (Known::Missing(Some(found)), Some(_)) if self.offline => Err(Problem::Changed(found)),
            (Known::Missing(_), _) if self.offline => Err(Problem::Offline),
            (Known::Missing(_), _) => Ok(None),
        }
    }

    /// Fills in the results that are missing.
    fn fetch(
        &self,
        url: &str,
        needed: &[Needed],
        room: &Room,
        results: &mut [Option<Get<Files>>],
    ) -> Get<()> {
        let place = &self.place(url);
        fs::create_dir_all(place).map_err(|error| Problem::cache(place, &error))?;
        let _alone = hold(&place.join("lock"), LONGEST_WAIT)?;
        // Somebody else may have fetched them while this waited.
        for (result, (version, locked)) in results.iter_mut().zip(needed) {
            if result.is_none() {
                *result = self.look(place, *version, *locked, room).transpose();
            }
        }
        let open = |results: &[Option<_>]| -> Vec<usize> {
            let all = 0..needed.len();
            all.filter(|at| results[*at].is_none()).collect()
        };
        if open(results).is_empty() {
            return Ok(());
        }
        // Whatever is wrong with the list, the repository has the same files, or others with another hash.
        let why = match self.served(url) {
            Ok(Some(package)) => self
                .fetch_served(&package, place, needed, room, results)
                .err(),
            Ok(None) => None,
            Err(why) => Some(why),
        };
        let open = open(results);
        if open.is_empty() {
            sweep(place);
            return Ok(());
        }
        // Also if all of them are in the lock, which anybody can have changed: servers give out commits that no tag has ever
        // named, some of them even those that somebody else has put into a copy of the repository.
        let all = Tags::of(url).map_err(|other| also(other, why))?;
        let fetched = self.fetch_open(url, needed, room, results, &all, open);
        compare(place, &all);
        for (result, (version, locked)) in results.iter_mut().zip(needed) {
            if let Some(Ok(files)) = result {
                files.moved = locked.and_then(|_| all.moved(*version, &files.commit));
            }
        }
        sweep(place);
        fetched
    }

    /// Fills in the results that a list with files has. Gives the first problem, and goes on with the others.
    fn fetch_served(
        &self,
        package: &Served,
        place: &Path,
        needed: &[Needed],
        room: &Room,
        results: &mut [Option<Get<Files>>],
    ) -> Get<()> {
        let work = Work::new(&self.cache, LONGEST_WAIT)?;
        let mut problem = Ok(());
        for (at, (version, locked)) in needed.iter().enumerate() {
            let release = package.releases.get(*version);
            // A lock that names something else is a matter for the repository, which knows whether its tag has moved.
            let release = release.filter(|release| {
                locked.is_none_or(|locked| {
                    locked.hash == release.hash && locked.commit == release.commit
                })
            });
            let (None, Some(release)) = (&results[at], release) else {
                continue;
            };
            let known = find(place, *version, &release.commit);
            let files = match known {
                Ok(Known::Here(files)) if files.hash == release.hash => {
                    room.take(files.size).map(|()| files)
                }
                _ => {
                    let archive = match package.archive(release) {
                        Ok(archive) => archive,
                        Err(why) => {
                            problem = problem.and(Err(why));
                            continue;
                        }
                    };
                    let new = work.folder.join(at.to_string());
                    let about = (*version, release.commit.clone(), None);
                    room.take(archive.size).and_then(|()| {
                        let hash = archive.write(&new)?;
                        note_down(place, about, &new, hash, archive.size)
                    })
                }
            };
            if let (Ok(files), None) = (&files, locked) {
                let _ = replace(&tag_note(place, *version), files.commit.as_bytes());
            }
            results[at] = Some(files);
        }
        problem
    }

    /// Does this for the results at the positions `open`, by whoever holds the folder of the repository.
    fn fetch_open(
        &self,
        url: &str,
        needed: &[Needed],
        room: &Room,
        results: &mut [Option<Get<Files>>],
        all: &Tags,
        mut open: Vec<usize>,
    ) -> Get<()> {
        let place = &self.place(url);
        // Versions in the lock have a commit. The others have a tag, which may be missing.
        let mut tags: Vec<(usize, String)> = Vec::new();
        let mut like = String::new();
        for &at in &open {
            let (version, None) = needed[at] else {
                continue;
            };
            match all.find(version) {
                Ok((tag, commit)) => {
                    if let Ok(Known::Here(files)) = find(place, version, commit) {
                        let _ = replace(&tag_note(place, version), commit.as_bytes());
                        results[at] = Some(room.take(files.size).map(|()| files));
                    } else {
                        tags.push((at, tag.to_owned()));
                        commit.clone_into(&mut like);
                    }
                }
                Err(problem) => results[at] = Some(Err(problem)),
            }
        }
        open.retain(|at| results[*at].is_none());
        let locked: Vec<(usize, &str)> = open
            .iter()
            .filter_map(|&at| Some((at, &*needed[at].1?.commit)))
            .collect();
        if let Some((_, commit)) = locked.first() {
            (*commit).clone_into(&mut like);
        }
        if open.is_empty() {
            return Ok(());
        }

        let work = Work::new(&self.cache, LONGEST_WAIT)?;
        let clone = Clone::new(work.folder.join("git"), url, &like)?;
        let mut commits: Vec<(usize, String)> = Vec::new();
        if !tags.is_empty() {
            let names: Vec<&str> = tags.iter().map(|(_, tag)| &**tag).collect();
            let found = clone.fetch_tags(&names)?;
            commits.extend(tags.iter().map(|(at, _)| *at).zip(found));
        }
        if !locked.is_empty() {
            let names: Vec<&str> = locked.iter().map(|(_, commit)| *commit).collect();
            clone.fetch_commits(&names)?;
            for (at, commit) in locked {
                if clone.has(commit) {
                    commits.push((at, commit.to_owned()));
                } else {
                    results[at] = Some(Err(Problem::CommitGone(commit.to_owned())));
                }
            }
        }
        for (at, commit) in commits {
            let (version, locked) = needed[at];
            let new = work.folder.join(at.to_string());
            // Told at once: whoever stops this before the end would have a note that nobody asks about again.
            let moved = all.moved(version, &commit);
            let files = keep(&clone, place, (version, commit, moved), &new, room);
            if locked.is_none()
                && let Ok(files) = &files
            {
                // Without it, the tag is looked up again next time.
                let _ = replace(&tag_note(place, version), files.commit.as_bytes());
            }
            results[at] = Some(match (files, locked) {
                (Ok(files), Some(locked)) if files.hash != locked.hash => {
                    Err(Problem::Changed(files.hash))
                }
                (files, _) => files,
            });
        }
        Ok(())
    }
}

/// What `git` says, together with why the list was of no use. Without that, nobody would look there.
fn also(why: Problem, list: Option<Problem>) -> Problem {
    match (why, list) {
        (Problem::Git(message), Some(list)) => Problem::Git(format!(
            "{message}. The list of packages didn't have it either: {list}"
        )),
        (why, _) => why,
    }
}

/// Writes into the notes about commits whether the tags of their versions name them.
fn compare(place: &Path, tags: &Tags) {
    for entry in fs::read_dir(place).into_iter().flatten().flatten() {
        let place = entry.path();
        let Some(mut note) = read_note(&place) else {
            continue;
        };
        let name = place.file_name().and_then(OsStr::to_str);
        let version = name.and_then(|name| Version::parse(name.split_once('-')?.0));
        let Some(version) = version else { continue };
        let moved = tags.moved(version, &note.commit);
        if moved != note.moved {
            note.moved = moved;
            // The next one who fetches tries again.
            let _ = note.write(&place);
        }
    }
}

/// Looks for the files of a commit. They are only read if they don't look as they did.
fn find(place: &Path, version: Version, commit: &str) -> Get<Known> {
    let note_place = place.join(note_name(version, commit));
    let Some(mut note) = Note::read(&note_place).filter(|note| note.commit == commit) else {
        return Ok(Known::Missing(None));
    };
    let folder = place.join(&note.folder);
    let Ok(stamp) = stamp(&folder) else {
        return Ok(Known::Missing(None));
    };
    if stamp != note.stamp {
        let found = hash_files(&folder).map_err(|error| Problem::cache(&folder, &error))?;
        if found != note.hash {
            return Ok(Known::Missing(Some(found)));
        }
        // They are the same after all: a cache that was copied has other times. Two of these at once write the same.
        note.stamp = stamp;
        let _ = note.write(&note_place);
    }
    Ok(Known::Here(Files {
        folder,
        commit: note.commit,
        hash: note.hash,
        size: note.size,
        moved: note.moved,
    }))
}

/// Writes the files of a commit to `new`, moves them to their place, and makes a note.
fn keep(
    clone: &Clone,
    place: &Path,
    (version, commit, moved): (Version, String, Option<Moved>),
    new: &Path,
    room: &Room,
) -> Get<Files> {
    let tree = clone.list(&commit)?;
    let size = tree.size();
    room.take(size)?;
    let hash = clone.write(tree.files, new)?;
    note_down(place, (version, commit, moved), new, hash, size)
}

/// Does the last part of this for files that are written.
fn note_down(
    place: &Path,
    (version, commit, moved): (Version, String, Option<Moved>),
    new: &Path,
    hash: String,
    size: u64,
) -> Get<Files> {
    let stamp = stamp(new).map_err(|error| Problem::cache(new, &error))?;
    let name = move_to(new, place, &checkout_name(version, &commit))?;
    let folder = place.join(&name);
    let note = Note {
        commit,
        hash,
        folder: name,
        size,
        stamp,
        moved,
    };
    let note_place = place.join(note_name(version, &note.commit));
    if let Err(error) = note.write(&note_place) {
        // Nobody would ever find it.
        let _ = fs::remove_dir_all(&folder);
        return Err(Problem::cache(&note_place, &error));
    }
    Ok(Files {
        folder,
        commit: note.commit,
        hash: note.hash,
        size,
        moved: note.moved,
    })
}

/// The note in a file, if it is one by its name.
fn read_note(place: &Path) -> Option<Note> {
    let is_note = place.extension().is_some_and(|ending| ending == NOTE);
    is_note.then(|| Note::read(place)).flatten()
}

/// Moves a folder to its place and gives its name there, which isn't always the one that is wanted: there can be folders
/// from before, without a note or with files that somebody has changed.
pub(crate) fn move_to(new: &Path, place: &Path, wanted: &str) -> Get<String> {
    let names = (2..=1000).map(|count| format!("{wanted}-{count}"));
    let mut problem = Problem::Cache(place.to_owned(), format!("it is full of `{wanted}`"));
    for name in std::iter::once(wanted.to_owned()).chain(names) {
        let folder = place.join(&name);
        let is_taken = || fs::symlink_metadata(&folder).is_ok();
        if is_taken() {
            continue;
        }
        match patiently(|| fs::rename(new, &folder)) {
            Ok(()) => return Ok(name),
            Err(error) => problem = Problem::cache(&folder, &error),
        }
        // Without a lock, somebody else can have come first.
        if !is_taken() {
            break;
        }
    }
    Err(problem)
}

/// Removes folders that no note names, once nobody can be reading from them any more, and notes that weren't finished.
fn sweep(place: &Path) {
    let entries: Vec<fs::DirEntry> = fs::read_dir(place)
        .into_iter()
        .flatten()
        .flatten()
        .collect();
    let used: Vec<String> = entries
        .iter()
        .filter_map(|entry| Some(read_note(&entry.path())?.folder))
        .collect();
    for entry in &entries {
        // What isn't Unicode isn't ours.
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if unfinished(name).is_some() && is_older(&entry.path(), REST) {
            let _ = fs::remove_file(entry.path());
        }
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if !is_folder || used.iter().any(|used| used == name) {
            continue;
        }
        // How old the folder is doesn't say how long nobody has needed it, so the time begins with a file beside it.
        let mark = place.join(format!("{name}.{OLD}"));
        if is_older(&mark, REST) {
            // The file first. If it stayed, a folder that gets this name later would go without its day.
            let _ = fs::remove_file(mark);
            let _ = fs::remove_dir_all(entry.path());
        } else {
            let _ = fs::File::create_new(mark);
        }
    }
}

/// A folder for what isn't finished, which is removed at the end.
pub(crate) struct Work {
    folder: PathBuf,
    /// Held together with all others that work, so that nobody sweeps meanwhile.
    _lock: fs::File,
}

impl Work {
    /// `most`: how long to wait for somebody who sweeps.
    pub fn new(cache: &Path, most: Duration) -> Get<Self> {
        // Beside the versions, because folders can only be moved on the same disk, and `packages` can lead to another one.
        // No repository gets this name: theirs all have a hash.
        let all = cache.join("packages/work");
        fs::create_dir_all(&all).map_err(|error| Problem::cache(&all, &error))?;
        let lock_place = all.join("lock");
        let lock = open_lock(&lock_place).map_err(|error| Problem::cache(&lock_place, &error))?;
        // If nobody works there, whatever is there was left by somebody who was stopped.
        if lock.try_lock().is_ok() {
            sign(&lock);
            let entries = fs::read_dir(&all).into_iter().flatten().flatten();
            for entry in entries {
                if entry.file_name().to_str().is_some_and(is_own_name) {
                    let _ = fs::remove_dir_all(entry.path());
                }
            }
            let _ = lock.unlock();
        }
        wait(&lock_place, most, || lock.try_lock_shared())?;

        let folder = all.join(own_name());
        fs::create_dir(&folder).map_err(|error| Problem::cache(&folder, &error))?;
        Ok(Self {
            folder,
            _lock: lock,
        })
    }
}

impl Work {
    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn open_lock(place: &Path) -> io::Result<fs::File> {
    fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(place)
}

/// Holds a file, once nobody else does.
pub(crate) fn hold(place: &Path, most: Duration) -> Get<fs::File> {
    let file = open_lock(place).map_err(|error| Problem::cache(place, &error))?;
    wait(place, most, || file.try_lock())?;
    sign(&file);
    Ok(file)
}

/// Says who holds a file, for whoever waits. Nothing depends on it.
fn sign(mut file: &fs::File) {
    let _ = file.set_len(0);
    let _ = write!(file, "{}", process::id());
}

/// Waits until a file can be held. Whoever is killed lets go of it, but not who is only stopped, so there is an end to
/// this. Where files can't be held, this goes on without: then something may be fetched twice, and nothing worse.
fn wait(place: &Path, most: Duration, hold: impl Fn() -> Result<(), TryLockError>) -> Get<()> {
    let start = Instant::now();
    let mut wait = Duration::from_millis(1);
    while let Err(TryLockError::WouldBlock) = hold() {
        if start.elapsed() > most {
            let who = fs::read_to_string(place).unwrap_or_default();
            let who = who.trim().parse::<u32>();
            let who = who.map_or(String::new(), |number| format!(" {number}"));
            let minutes = most.as_secs() / 60;
            let message = format!("another process{who} has held it for {minutes} minutes");
            return Err(Problem::Cache(place.to_owned(), message));
        }
        thread::sleep(wait);
        wait = (wait * 3 / 2).min(Duration::from_millis(50));
    }
    Ok(())
}

/// Where the cache is unless something else is wanted: `$MOSAIC_CACHE`, or the place that the system has for this. Without
/// one, the path is empty: in a folder for everybody, such as `/tmp`, others could put files into the place of packages.
pub fn default_cache() -> PathBuf {
    let folder = |name: &str| env::var_os(name).filter(|path| !path.is_empty());
    if let Some(cache) = folder("MOSAIC_CACHE") {
        return path::absolute(cache).unwrap_or_default();
    }
    // One that depends on where this is started would be another one each time.
    let folder = |name: &str| {
        folder(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let base = if cfg!(windows) {
        folder("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        folder("HOME").map(|home| home.join("Library/Caches"))
    } else {
        folder("XDG_CACHE_HOME").or_else(|| folder("HOME").map(|home| home.join(".cache")))
    };
    base.map(|base| base.join("mosaic")).unwrap_or_default()
}

/// The same for two ways to write the same address.
pub fn same_repository(url: &str) -> String {
    let url = url.trim_end_matches('/');
    let url = url.strip_suffix(".git").unwrap_or(url);
    // Hosts don't care about upper and lower case, paths can.
    match url.split_once("://") {
        Some((scheme, rest)) => {
            let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
            format!("{scheme}://{}{path}", host.to_lowercase())
        }
        // `git@github.com:ana/charts`
        None => match url.split_once(':') {
            Some((host, path)) => format!("{}:{path}", host.to_lowercase()),
            None => url.to_owned(),
        },
    }
}

/// The last part of an address, for people, and a hash of all of it. The hash is so long that nobody finds another address
/// with the same one: whoever did could put files into the place of a repository that others trust.
pub(crate) fn folder_name(url: &str) -> String {
    let url = same_repository(url);
    let name = url.rsplit(['/', ':']).next().unwrap_or_default();
    let is_plain = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    let name: String = name.chars().filter(is_plain).take(20).collect();
    format!("{name}-{}", &sha256::hex(url.as_bytes())[..32])
}

/// The file with the commit that a tag named when somebody last asked.
fn tag_note(place: &Path, version: Version) -> PathBuf {
    place.join(version.to_string())
}

fn checkout_name(version: Version, commit: &str) -> String {
    format!("{version}-{}", commit.get(..12).unwrap_or(commit))
}

/// The ending of notes about commits.
const NOTE: &str = "commit";
/// The ending of files that say since when a folder isn't needed any more.
const OLD: &str = "old";

fn note_name(version: Version, commit: &str) -> String {
    format!("{}.{NOTE}", checkout_name(version, commit))
}

// Looking at files.

/// A number that changes with the name, size or time of any file in a folder. Nothing is read, so this is fast.
fn stamp(folder: &Path) -> io::Result<u64> {
    fn collect(folder: &Path, prefix: u64, sum: &mut u64) -> io::Result<()> {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let name = entry.file_name();
            if is_hidden(&name) {
                continue;
            }
            let about = entry.metadata()?;
            let name = mix(prefix, name.as_encoded_bytes());
            if about.is_dir() {
                collect(&entry.path(), name, sum)?;
                continue;
            }
            // A link that took the place of a file has another kind.
            let mut own = mix(name, &about.len().to_le_bytes());
            own = mix(own, &last_change(&about)?.to_le_bytes());
            own = mix(own, &[u8::from(about.is_file())]);
            // Folders come in any order.
            *sum = sum.wrapping_add(own);
        }
        Ok(())
    }
    let mut sum = 1;
    collect(folder, 0xcbf2_9ce4_8422_2325, &mut sum)?;
    Ok(sum)
}

/// When a file was changed last. Programs can put the time in `modified` back, but not this one, which that sets as well.
#[cfg(unix)]
fn last_change(about: &fs::Metadata) -> io::Result<u64> {
    use std::os::unix::fs::MetadataExt;
    let seconds = about.ctime() as u64;
    Ok(seconds
        .wrapping_mul(1_000_000_000)
        .wrapping_add(about.ctime_nsec() as u64))
}

#[cfg(not(unix))]
fn last_change(about: &fs::Metadata) -> io::Result<u64> {
    let time = about
        .modified()?
        .duration_since(std::time::SystemTime::UNIX_EPOCH);
    Ok(time.map_or(0, |time| time.as_nanos() as u64))
}

/// A version has no such files, and nobody reads them. Programs that show folders write some, such as `.DS_Store`.
fn is_hidden(name: &OsStr) -> bool {
    name.as_encoded_bytes().starts_with(b".")
}

/// Adds bytes to a hash that is fast and good enough to notice changes that nobody hides.
fn mix(mut hash: u64, bytes: &[u8]) -> u64 {
    for chunk in bytes.chunks(8) {
        let mut word = [0; 8];
        word[..chunk.len()].copy_from_slice(chunk);
        hash ^= u64::from_le_bytes(word) ^ (chunk.len() as u64) << 56;
        hash = hash.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        hash ^= hash >> 32;
    }
    hash
}

/// The hash of all files in a folder, as [`Files::hash`] has it.
pub(crate) fn hash_files(folder: &Path) -> io::Result<String> {
    let mut list = HashList::default();
    for (path, place) in files_in(folder)? {
        let is_file = !place.as_os_str().is_empty();
        let content = if is_file {
            fs::read(place)?
        } else {
            Vec::new()
        };
        list.add(&path, &content);
    }
    Ok(list.hash())
}

/// The files of a version in a folder, by their paths.
pub(crate) fn files_in(folder: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    fn collect(folder: &Path, prefix: &str, found: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let name = entry.file_name();
            if is_hidden(&name) {
                continue;
            }
            let path = format!("{prefix}{}", name.to_string_lossy());
            if entry.file_type()?.is_dir() {
                collect(&entry.path(), &format!("{path}/"), found)?;
            } else if entry.file_type()?.is_file() {
                found.push((path, entry.path()));
            } else {
                // A link or something stranger. Versions have none, so the hash has to be another one.
                found.push((format!("{path}\n"), PathBuf::new()));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    collect(folder, "", &mut files)?;
    files.sort();
    Ok(files)
}
