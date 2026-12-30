//! Waiting for changes to files.
//!
//! The system tells when something happens to a file, and then this looks at it. What was told is only a reason to look: what counts is what is
//! found. So a change is noticed a few milliseconds after a file was saved, however many there are, and nothing is done while nothing happens.
//!
//! Not everything is told everywhere, such as on network disks. There this also looks at all files again and again. A look at a thousand files
//! takes a few milliseconds, and the pause between two grows with the time that one takes, so that waiting needs about two percent of a
//! processor at most.
//!
//! No system says everything that it doesn't tell. So this also looks where everything should be told, but rarely. When it finds something twice
//! that nobody has told, it doesn't rely on the system any more.

use std::collections::BTreeMap;
use std::fs::{self, FileType, Metadata};
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher, Hash};
use std::ops::Bound;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use mosaic_base::source::is_code_at;
use mosaic_check::Seen;
use mosaic_check::package::LANGUAGES;
pub use mosaic_watch::Waker;
use mosaic_watch::{Heard, Listener, Place};

use crate::Workspace;

/// The shortest pause between two looks at all files.
const PAUSE: Duration = Duration::from_millis(60);

/// The same while everything is told. This is only for what nobody has thought of.
const RARELY: Duration = Duration::from_secs(2);

/// How long nothing must change before a change counts as complete: editors and version control write many files at once.
const QUIET: Duration = Duration::from_millis(30);

/// The same while one of the changed files is empty, or while a program still has it open to write it. Many programs empty a file before they
/// write it, and an empty file has no mistakes.
const BETWEEN: Duration = Duration::from_millis(250);

/// A file that is open longer than this isn't waited for any more. Some programs only close it when they end.
const PATIENCE: Duration = Duration::from_secs(2);

/// Some systems only remember to the second or two when a file was changed. So a file that was changed a moment ago is
/// also compared by what is in it.
const RECENT: Duration = Duration::from_millis(2500);

/// Notices when files change.
#[derive(Debug)]
pub struct Watcher {
    /// Files and folders to look at, sorted. A program can have thousands of them, and for each message this looks for the few that it is about.
    places: Vec<PathBuf>,
    /// Folders in which only the names of the files count.
    listed: Vec<Seen>,
    /// Which files in the other folders count.
    filter: fn(&Path) -> bool,
    known: BTreeMap<PathBuf, State>,
    /// Hears from the system what happens to the files.
    listener: Listener,
    /// The listener has these places by now. It has nothing before somebody waits.
    is_listening: bool,
    /// Something has happened, and nobody knows where. So this has to look at all files soon.
    must_look: bool,
    /// What the last rare look has found although nobody had told it. That may still come: a message can be on its way during a look.
    untold: Vec<PathBuf>,
    /// It never came. So the system doesn't tell everything here, whatever it says.
    is_deaf: bool,
    /// When this has looked at all files for the last time, and how long that took.
    looked: Instant,
    took: Duration,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct State {
    changed: Option<SystemTime>,
    size: u64,
    /// Of what is in the file, if it was changed a moment ago.
    content: Option<u64>,
    /// It has more than one name (a hard link). Nobody tells when it is written by another one.
    is_shared: bool,
}

impl Watcher {
    /// Remembers how the files are now. `filter` says which files in folders count; hidden ones never do.
    pub fn new(mut places: Vec<PathBuf>, filter: fn(&Path) -> bool) -> Self {
        let start = Instant::now();
        places.sort();
        let known = look(&places, &[], filter, &BTreeMap::new());
        Self {
            places,
            listed: Vec::new(),
            filter,
            known,
            listener: Listener::new(),
            is_listening: false,
            must_look: false,
            untold: Vec::new(),
            is_deaf: false,
            looked: Instant::now(),
            took: start.elapsed(),
        }
    }

    /// For everything that a program is made of: its sources, and what `asset` names. [`Self::follow`] keeps it right.
    pub fn for_workspace(workspace: &Workspace) -> Self {
        let mut watcher = Self::for_sources(Vec::new());
        watcher.follow(workspace);
        watcher
    }

    /// Looks at what the program is made of now. This checks it, if nobody has yet.
    pub fn follow(&mut self, workspace: &Workspace) {
        let seen = workspace.seen().into_iter();
        let (listed, files): (Vec<_>, Vec<_>) = seen.partition(Seen::is_folder);
        let files = files.iter().map(|seen| seen.place().to_owned());
        self.look_at(
            workspace.watched().into_iter().chain(files).collect(),
            listed,
        );
    }

    /// For the sources of a program: files with code, translations or fonts, `mosaic.toml`, and whatever is named itself.
    pub fn for_sources(places: Vec<PathBuf>) -> Self {
        Self::new(places, |place| {
            let folder = place.parent().and_then(Path::file_name);
            let is_translation = folder.is_some_and(|name| name == LANGUAGES);
            // Those that are there are watched as every file of a program is, and this is for new ones.
            let is_font = folder.is_some_and(|name| name == "fonts") || mosaic_font::is_font(place);
            is_code_at(place)
                || is_font
                || is_translation && place.extension().is_some_and(|e| e == "toml")
        })
    }

    /// Looks at other files from now on. What has changed in those that were there before is still noticed.
    fn look_at(&mut self, mut places: Vec<PathBuf>, listed: Vec<Seen>) {
        places.sort();
        places.dedup();
        if (&places, &listed) == (&self.places, &self.listed) {
            return;
        }
        let now = look(&places, &listed, self.filter, &self.known);
        // What is still there, but isn't looked at any more, would seem to be gone.
        (self.known).retain(|place, _| now.contains_key(place) || !place.exists());
        for (place, state) in now {
            self.known.entry(place).or_insert(state);
        }
        (self.places, self.listed) = (places, listed);
        self.is_listening = false;
    }

    /// Something for other threads that ends the sleep in [`Watcher::wait`], so that it asks `go_on` again.
    pub fn waker(&self) -> Waker {
        self.listener.waker()
    }

    /// What has changed since the last time, without waiting: files that are new, different or gone, sorted.
    pub fn changes(&mut self) -> Vec<PathBuf> {
        let start = Instant::now();
        let now = look(&self.places, &self.listed, self.filter, &self.known);
        let changed = different(&self.known, &now);
        self.known = now;
        self.must_look = false;
        self.looked = Instant::now();
        self.took = start.elapsed();
        changed
    }

    /// The same for these files only, and for everything below those that are folders. They are sorted.
    fn changes_at(&mut self, told: &[PathBuf]) -> Vec<PathBuf> {
        let mut changed = Vec::new();
        let mut last: Option<&PathBuf> = None;
        for there in told {
            // What is below a folder was looked at with it.
            if last.is_some_and(|last| there.starts_with(last)) {
                continue;
            }
            last = Some(there);
            let from = (Bound::Included(there.as_path()), Bound::Unbounded);
            let before = self.known.range::<Path, _>(from);
            let before = before.take_while(|(place, _)| place.starts_with(there));
            let before: BTreeMap<_, _> = before.map(|(p, state)| (p.clone(), *state)).collect();
            let mut now = BTreeMap::new();
            let from = self.places.partition_point(|place| place < there);
            let below = self.places[from..].iter();
            for place in below.take_while(|place| place.starts_with(there)) {
                at(place, self.filter, &before, &mut now);
            }
            for folder in &self.listed {
                if folder.place().starts_with(there) {
                    names(folder, &mut now);
                }
            }
            let is_place = |path: &Path| {
                let found = self.places.binary_search_by(|p| p.as_path().cmp(path));
                found.is_ok()
            };
            if there.ancestors().skip(1).any(is_place)
                && let Ok(data) = fs::symlink_metadata(there)
            {
                inside(
                    there.clone(),
                    data.file_type(),
                    self.filter,
                    &before,
                    &mut now,
                );
            }
            changed.extend(different(&before, &now));
            for place in before.keys() {
                self.known.remove(place);
            }
            self.known.extend(now);
        }
        for folder in &self.listed {
            let place = folder.place();
            // Where the folder itself was told, it was looked at above.
            if told.iter().any(|at| at != place && at.starts_with(place)) {
                let before = self.known.remove_entry(place).into_iter().collect();
                let mut now = BTreeMap::new();
                names(folder, &mut now);
                changed.extend(different(&before, &now));
                self.known.extend(now);
            }
        }
        changed
    }

    /// Waits until something changes, and then until nothing changes any more. Gives nothing if that takes longer than
    /// `limit`, or if `go_on` says no. That is asked each time before this sleeps, so whoever changes its answer wakes this
    /// with a [`Waker`].
    pub fn wait(&mut self, limit: Option<Duration>, go_on: &dyn Fn() -> bool) -> Vec<PathBuf> {
        let start = Instant::now();
        let mut changed = Vec::new();
        if self.is_listening && self.hears_all() {
            // What was told since the last time.
            changed = self.next(Some(Duration::ZERO), PAUSE);
        }
        if changed.is_empty() {
            self.listen();
            // For what has happened before that. It is done each time, so that a missing message would only mean that a change is noticed later.
            changed = self.changes();
        }
        while changed.is_empty() {
            let rest = limit.map(|limit| limit.saturating_sub(start.elapsed()));
            if rest == Some(Duration::ZERO) || !go_on() {
                return changed;
            }
            changed = self.next(rest, PAUSE.max(self.took * 50));
        }
        self.complete(&mut changed);
        changed
    }

    /// Adds what else changes, until nothing does any more. Sorts it.
    fn complete(&mut self, changed: &mut Vec<PathBuf>) {
        let start = Instant::now();
        let mut last = start;
        loop {
            let is_empty = |file: &PathBuf| self.known.get(file).is_some_and(|now| now.size == 0);
            let is_open = |file: &PathBuf| self.listener.is_open(file);
            let is_begun = changed.iter().any(is_empty)
                || start.elapsed() < PATIENCE && changed.iter().any(is_open);
            let enough = if is_begun { BETWEEN } else { QUIET };
            let rest = enough.saturating_sub(last.elapsed());
            let more = if rest.is_zero() {
                changed.sort();
                changed.dedup();
                // Some systems only tell of a file again when it is closed, so it can have grown without a word.
                self.changes_at(changed)
            } else {
                self.next(Some(rest), QUIET)
            };
            if !more.is_empty() {
                changed.extend(more);
                last = Instant::now();
            } else if rest.is_zero() {
                return;
            }
        }
    }

    /// Lets the listener follow the places, if it doesn't yet.
    fn listen(&mut self) {
        if !self.is_listening {
            let place = |path: &PathBuf| Place {
                path: path.clone(),
                counts: self.filter,
            };
            let listed = self.listed.iter().map(|folder| Place {
                path: folder.place().to_owned(),
                counts: |_| true,
            });
            let places = self.places.iter().map(place).chain(listed).collect();
            self.listener.follow(places);
            self.is_listening = true;
        }
    }

    /// Whether every change is told.
    fn hears_all(&self) -> bool {
        let is_shared = |file: &State| file.is_shared;
        !self.is_deaf && self.listener.hears_all() && !self.known.values().any(is_shared)
    }

    /// How long after a look at all files the next one is due. `usual` is what it is where not everything is told.
    fn pause(&self, usual: Duration) -> Duration {
        if self.must_look {
            // This can go on, such as when something is mounted again and again.
            usual.min(PAUSE.max(self.took * 10))
        } else if self.hears_all() {
            // Of a large program, half as often as where nothing is told.
            RARELY.max(self.took * 100)
        } else {
            usual
        }
    }

    /// Sleeps until something was told, or as long as this, and gives what is different then. It also looks at all files when that is due, which
    /// is after the `usual` pause where not everything is told.
    fn next(&mut self, limit: Option<Duration>, usual: Duration) -> Vec<PathBuf> {
        let heard_all = self.hears_all();
        let rest = self.pause(usual).saturating_sub(self.looked.elapsed());
        let rest = limit.map_or(rest, |limit| limit.min(rest));
        let told = match self.listener.wait(Some(rest)) {
            Heard::Nothing => Vec::new(),
            Heard::At(places) => places,
            Heard::Anywhere => {
                self.must_look = true;
                self.untold.clear();
                Vec::new()
            }
        };
        // Sorted, a folder stands before what is in it.
        let is_told = |file: &PathBuf| {
            // For a folder of which the names count, something in it is told.
            let next = told.partition_point(|at| at < file);
            told.get(next).is_some_and(|at| at.starts_with(file))
                || (file.ancestors())
                    .any(|at| told.binary_search_by(|p| p.as_path().cmp(at)).is_ok())
        };
        self.untold.retain(|file| !is_told(file));
        // What happened before, where nobody heard it, isn't told now either.
        self.must_look |= !heard_all && self.hears_all();
        if self.looked.elapsed() < self.pause(usual) {
            return self.changes_at(&told);
        }
        let is_rare = !self.must_look && self.hears_all();
        let changed = self.changes();
        if is_rare {
            self.is_deaf = !self.untold.is_empty();
            self.untold = changed
                .iter()
                .filter(|file| !is_told(file))
                .cloned()
                .collect();
        } else if !self.is_deaf && !changed.is_empty() && !self.hears_all() {
            // A disk or a folder may be there now that wasn't before, so the listener tries it anew the next time.
            self.is_listening = false;
        }
        changed
    }
}

impl State {
    /// Whether a file isn't what it was.
    fn differs(&self, now: &Self) -> bool {
        if (self.size, self.changed) != (now.size, now.changed) {
            // Something may have written the same text again, which is no change.
            return self.size != now.size
                || self.content.is_none()
                || now.content.is_none()
                || self.content != now.content;
        }
        self.content.is_some() && now.content.is_some() && self.content != now.content
    }
}

/// Files that are new, different or gone, sorted.
fn different(before: &BTreeMap<PathBuf, State>, now: &BTreeMap<PathBuf, State>) -> Vec<PathBuf> {
    let is_other = |(place, state): &(&PathBuf, &State)| match before.get(*place) {
        Some(before) => before.differs(state),
        None => true,
    };
    let mut changed: Vec<PathBuf> = now
        .iter()
        .filter(is_other)
        .map(|(p, _)| p.clone())
        .collect();
    let gone = before.keys().filter(|place| !now.contains_key(*place));
    changed.extend(gone.cloned());
    changed.sort();
    changed
}

/// The state of every file.
fn look(
    places: &[PathBuf],
    listed: &[Seen],
    filter: fn(&Path) -> bool,
    known: &BTreeMap<PathBuf, State>,
) -> BTreeMap<PathBuf, State> {
    let mut found = BTreeMap::new();
    for place in places {
        at(place, filter, known, &mut found);
    }
    for folder in listed {
        names(folder, &mut found);
    }
    found
}

fn hash(value: impl Hash) -> u64 {
    BuildHasherDefault::<DefaultHasher>::default().hash_one(value)
}

/// Looks which names are in a folder.
fn names(folder: &Seen, found: &mut BTreeMap<PathBuf, State>) {
    if let Some(names) = folder.names() {
        let state = State {
            changed: None,
            size: names.len() as u64,
            content: Some(hash(&names)),
            is_shared: false,
        };
        found.insert(folder.place().to_owned(), state);
    }
}

/// Looks at a file, or at everything in a folder.
fn at(
    place: &Path,
    filter: fn(&Path) -> bool,
    known: &BTreeMap<PathBuf, State>,
    found: &mut BTreeMap<PathBuf, State>,
) {
    match fs::metadata(place) {
        Ok(data) if data.is_dir() => below(place, filter, known, found),
        Ok(data) => {
            let state = state(place, &data, known.get(place));
            found.insert(place.to_owned(), state);
        }
        Err(_) => {}
    }
}

fn below(
    folder: &Path,
    filter: fn(&Path) -> bool,
    known: &BTreeMap<PathBuf, State>,
    found: &mut BTreeMap<PathBuf, State>,
) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if let Ok(kind) = entry.file_type() {
            inside(entry.path(), kind, filter, known, found);
        }
    }
}

/// Looks at something that is in a folder.
fn inside(
    place: PathBuf,
    kind: FileType,
    filter: fn(&Path) -> bool,
    known: &BTreeMap<PathBuf, State>,
    found: &mut BTreeMap<PathBuf, State>,
) {
    if kind.is_dir() {
        below(&place, filter, known, found);
    } else if filter(&place)
        // For a link, what it leads to counts.
        && let Ok(data) = fs::metadata(&place)
        && data.is_file()
    {
        let state = state(&place, &data, known.get(&place));
        found.insert(place, state);
    }
}

fn state(place: &Path, data: &Metadata, before: Option<&State>) -> State {
    let changed = data.modified().ok();
    let size = data.len();
    // A time in the future is one of another clock, and says nothing.
    let is_recent = changed.is_none_or(|time| time.elapsed().map_or(true, |age| age < RECENT));
    let content = if is_recent {
        fs::read(place).ok().map(hash)
    } else {
        // Nothing has changed since it was read.
        let same = before.filter(|b| (b.changed, b.size) == (changed, size));
        same.and_then(|before| before.content)
    };
    State {
        changed,
        size,
        content,
        is_shared: mosaic_watch::has_other_names(place, data),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    use super::*;
    use crate::testing::TestFolder;

    fn names(folder: &TestFolder, changed: &[PathBuf]) -> Vec<String> {
        let inside = changed
            .iter()
            .map(|p| p.strip_prefix(folder.path()).unwrap());
        inside
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .collect()
    }

    #[test]
    fn everything_that_changes() {
        let folder = TestFolder::new(&[
            ("mosaic.toml", "x"),
            ("src/a.mos", "one"),
            ("src/deep/b.mos", "one"),
            ("src/note.txt", "one"),
        ]);
        let mut watcher =
            Watcher::for_sources(vec![folder.join("mosaic.toml"), folder.join("src")]);
        assert_eq!(watcher.changes(), Vec::<PathBuf>::new());
        // The same size, within the same moment.
        folder.write("src/a.mos", "two");
        folder.write("src/note.txt", "two");
        assert_eq!(names(&folder, &watcher.changes()), ["src/a.mos"]);
        assert_eq!(watcher.changes(), Vec::<PathBuf>::new());
        // The same text again.
        folder.write("src/a.mos", "two");
        assert_eq!(watcher.changes(), Vec::<PathBuf>::new());
        folder.write("src/new/c.mosaic", "");
        folder.write("mosaic.toml", "y");
        fs::remove_file(folder.join("src/deep/b.mos")).unwrap();
        assert_eq!(
            names(&folder, &watcher.changes()),
            ["mosaic.toml", "src/deep/b.mos", "src/new/c.mosaic"]
        );
        // As some editors do it: write another file and give it the name.
        folder.write("src/.a.tmp", "xxx");
        assert_eq!(watcher.changes(), Vec::<PathBuf>::new());
        fs::rename(folder.join("src/.a.tmp"), folder.join("src/a.mos")).unwrap();
        assert_eq!(names(&folder, &watcher.changes()), ["src/a.mos"]);
        // Hidden folders don't count.
        folder.write("src/.git/x.mos", "");
        assert_eq!(watcher.changes(), Vec::<PathBuf>::new());
    }

    #[test]
    fn a_new_font_is_seen_in_any_folder() {
        let folder = TestFolder::new(&[("fonts/OFL.txt", "SIL")]);
        let mut watcher = Watcher::for_sources(vec![folder.join("fonts")]);
        folder.write("fonts/inter/static/Inter.ttf", "x");
        folder.write("fonts/inter/readme.html", "x");
        folder.write("fonts/mono.woff2", "x");
        assert_eq!(
            names(&folder, &watcher.changes()),
            ["fonts/inter/static/Inter.ttf", "fonts/mono.woff2"]
        );
    }

    #[test]
    fn old_files_are_not_read() {
        let folder = TestFolder::new(&[("a.mos", "one")]);
        let old = SystemTime::now() - Duration::from_secs(60);
        let set = |text: &str, time| {
            folder.write("a.mos", text);
            let file = fs::File::options()
                .append(true)
                .open(folder.join("a.mos"))
                .unwrap();
            file.set_modified(time).unwrap();
        };
        set("one", old);
        let mut watcher = Watcher::for_sources(vec![folder.path().to_owned()]);
        assert_eq!(watcher.known[&folder.join("a.mos")].content, None);
        // A backup with an older time is a change, too.
        set("two", old - Duration::from_secs(60));
        assert_eq!(names(&folder, &watcher.changes()), ["a.mos"]);
    }

    #[test]
    fn an_empty_file_waits_for_its_text() {
        let folder = TestFolder::new(&[("a.mos", "one")]);
        let mut watcher = Watcher::for_sources(vec![folder.path().to_owned()]);
        // On a busy machine the text can come too late, and then this shows nothing.
        let is_shown = (0..50).any(|_| {
            let begun = Instant::now();
            folder.write("a.mos", "");
            let place = folder.join("a.mos");
            let writer = thread::spawn(move || {
                thread::sleep(Duration::from_millis(100));
                fs::write(place, "two").unwrap();
                begun.elapsed() < BETWEEN
            });
            let changed = watcher.wait(None, &|| true);
            let found = fs::read(folder.join("a.mos")).unwrap();
            let is_in_time = writer.join().unwrap();
            assert_eq!(names(&folder, &changed), ["a.mos"]);
            assert!(!is_in_time || found == b"two");
            // What came too late is another change.
            thread::sleep(PAUSE);
            watcher.changes();
            is_in_time
        });
        assert!(is_shown);
        // One that stays empty is a change as well.
        folder.write("a.mos", "");
        assert_eq!(names(&folder, &watcher.wait(None, &|| true)), ["a.mos"]);
    }

    #[test]
    fn waiting() {
        let folder = TestFolder::new(&[("a.mos", "one")]);
        let mut watcher = Watcher::for_sources(vec![folder.path().to_owned()]);
        let limit = Some(Duration::from_millis(50));
        assert_eq!(watcher.wait(limit, &|| true), Vec::<PathBuf>::new());
        assert_eq!(watcher.wait(None, &|| false), Vec::<PathBuf>::new());
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(100));
                folder.write("a.mos", "two");
                folder.write("b.mos", "two");
            });
            let changed = watcher.wait(Some(Duration::from_secs(20)), &|| true);
            assert_eq!(names(&folder, &changed), ["a.mos", "b.mos"]);
        });
    }

    /// Whoever looks only where something was told knows as much as somebody who looks at everything.
    #[test]
    fn what_is_told_while_it_waits() {
        const PATIENCE: Duration = Duration::from_secs(20);
        let folder = TestFolder::new(&[
            ("mosaic.toml", "one"),
            ("src/a.mos", "one"),
            ("src/deep/b.mos", "one"),
            ("src/deep/er/c.mos", "one"),
            ("src/note.txt", "one"),
            ("else/d.mos", "one"),
            ("else/logo.png", "one"),
        ]);
        let places = ["mosaic.toml", "src", "languages", "else/logo.png"];
        let places = places.iter().map(|place| folder.join(place)).collect();
        let mut watcher = Watcher::for_sources(places);
        let mut after = |change: &(dyn Fn() + Sync), expected: &[&str]| {
            let mut found = Vec::new();
            thread::scope(|scope| {
                scope.spawn(|| {
                    // It sleeps by then.
                    thread::sleep(Duration::from_millis(50));
                    change();
                });
                let start = Instant::now();
                // Some systems tell it in several parts.
                while found.len() < expected.len() && start.elapsed() < PATIENCE {
                    found.extend(names(&folder, &watcher.wait(Some(PATIENCE), &|| true)));
                    found.sort();
                    found.dedup();
                }
            });
            assert_eq!(found, expected);
            assert_eq!(watcher.changes(), Vec::<PathBuf>::new());
        };
        let rename = |from: &str, to: &str| {
            fs::rename(folder.join(from), folder.join(to)).unwrap();
        };
        after(&|| folder.write("src/a.mos", "two"), &["src/a.mos"]);
        after(&|| folder.write("mosaic.toml", "two"), &["mosaic.toml"]);
        after(&|| folder.write("else/logo.png", "two"), &["else/logo.png"]);
        let replace = || {
            folder.write("src/.new", "three");
            rename("src/.new", "src/a.mos");
        };
        after(&replace, &["src/a.mos"]);
        after(
            &|| fs::remove_file(folder.join("src/a.mos")).unwrap(),
            &["src/a.mos"],
        );
        after(&|| folder.write("src/new/a.mos", "one"), &["src/new/a.mos"]);
        after(
            &|| folder.write("languages/de.toml", "one"),
            &["languages/de.toml"],
        );
        after(
            &|| rename("src/deep", "src/other"),
            &[
                "src/deep/b.mos",
                "src/deep/er/c.mos",
                "src/other/b.mos",
                "src/other/er/c.mos",
            ],
        );
        after(
            &|| folder.write("src/other/er/c.mos", "two"),
            &["src/other/er/c.mos"],
        );
        // A file where a folder was, with the ending of code.
        let other_kind = || {
            fs::remove_dir_all(folder.join("src/other")).unwrap();
            folder.write("src/other.mos/x.mos", "one");
        };
        after(
            &other_kind,
            &[
                "src/other.mos/x.mos",
                "src/other/b.mos",
                "src/other/er/c.mos",
            ],
        );
        let other_kind = || {
            fs::remove_dir_all(folder.join("src/other.mos")).unwrap();
            folder.write("src/other.mos", "one");
        };
        after(&other_kind, &["src/other.mos", "src/other.mos/x.mos"]);
        // Both a place itself and a folder with it.
        after(&|| rename("else", "gone"), &["else/logo.png"]);
        after(&|| rename("gone", "else"), &["else/logo.png"]);
        let many: Vec<String> = (0..300)
            .map(|i| format!("src/many/{:02}/{i:03}.mos", i / 10))
            .collect();
        let write = || many.iter().for_each(|name| folder.write(name, "one"));
        after(&write, &many.iter().map(String::as_str).collect::<Vec<_>>());
    }

    /// What a change is made of can come in steps, and whoever sees it half done compiles something that never was.
    #[test]
    fn a_change_is_told_when_it_is_complete() {
        let folder = TestFolder::new(&[("a.mos", "0"), ("b.mos", "0"), ("c.mos", "0")]);
        let mut watcher = Watcher::for_sources(vec![folder.path().to_owned()]);
        let append = |text: &str| {
            let file = fs::File::options().append(true).open(folder.join("a.mos"));
            file.unwrap().write_all(text.as_bytes()).unwrap();
        };
        let replace = |file: &str, text: &str| {
            folder.write(".new", text.repeat(2));
            fs::rename(folder.join(".new"), folder.join(file)).unwrap();
        };
        type Step<'a> = &'a (dyn Fn(&str) + Sync);
        // One file in two steps, which is closed in between, and three files one after the other.
        let changes: [(&[&str], &[Step]); 2] = [
            (&["a.mos"], &[&|text| folder.write("a.mos", text), &append]),
            (
                &["a.mos", "b.mos", "c.mos"],
                &[
                    &|text| replace("a.mos", text),
                    &|text| replace("b.mos", text),
                    &|text| replace("c.mos", text),
                ],
            ),
        ];
        for (kind, (files, steps)) in changes.iter().enumerate() {
            // On a busy machine there can be more time between two steps, and then this shows nothing.
            let is_shown = (0..50).any(|turn| {
                let text = format!("{kind} {turn} ");
                let is_in_time = thread::scope(|scope| {
                    let writer = scope.spawn(|| {
                        thread::sleep(Duration::from_millis(50));
                        let mut last = Instant::now();
                        let mut longest = Duration::ZERO;
                        for step in *steps {
                            step(&text);
                            longest = longest.max(last.elapsed());
                            last = Instant::now();
                            thread::sleep(Duration::from_millis(10));
                        }
                        longest < QUIET
                    });
                    watcher.wait(None, &|| true);
                    let mut texts = files.iter().map(|file| folder.read(file));
                    let is_whole = texts.all(|found| found == text.repeat(2));
                    let is_in_time = writer.join().unwrap();
                    assert!(!is_in_time || is_whole);
                    is_in_time
                });
                // What came too late is another change.
                thread::sleep(PAUSE);
                watcher.changes();
                is_in_time
            });
            assert!(is_shown);
        }
    }

    /// Only Linux and macOS say that somebody has it open. macOS puts what has happened to a file into one message, also what was some time
    /// before. So one that was closed not long ago and is open again seems to be closed there, and this takes a new one each time.
    #[test]
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn a_file_is_told_when_it_is_closed() {
        let folder = TestFolder::new(&[("a.mos", "0")]);
        let mut watcher = Watcher::for_sources(vec![folder.path().to_owned()]);
        let is_shown = (0..50).any(|n| {
            let name = match cfg!(target_os = "macos") {
                true => format!("b{n}.mos"),
                false => "a.mos".to_owned(),
            };
            let place = folder.join(&name);
            let writer = |begun: Instant| {
                let mut file = fs::File::create(&place).unwrap();
                file.write_all(b"one").unwrap();
                thread::sleep(Duration::from_millis(100));
                file.write_all(b"two").unwrap();
                begun.elapsed() < BETWEEN
            };
            thread::scope(|scope| {
                let writer = scope.spawn(|| {
                    thread::sleep(Duration::from_millis(50));
                    writer(Instant::now())
                });
                let changed = watcher.wait(None, &|| true);
                let found = fs::read(&place).unwrap();
                let is_in_time = writer.join().unwrap();
                assert_eq!(names(&folder, &changed), [name.as_str()]);
                assert!(!is_in_time || found == b"onetwo");
                thread::sleep(PAUSE);
                watcher.changes();
                folder.write(&name, "0");
                watcher.changes();
                is_in_time
            })
        });
        assert!(is_shown);
    }

    /// Some programs write a file and only close it when they end.
    #[test]
    fn a_file_that_is_never_closed() {
        let folder = TestFolder::new(&[("a.mos", "one")]);
        let mut watcher = Watcher::for_sources(vec![folder.path().to_owned()]);
        watcher.wait(Some(PAUSE), &|| true);
        let file = fs::File::options().append(true).open(folder.join("a.mos"));
        let mut file = file.unwrap();
        for _ in 0..3 {
            thread::scope(|scope| {
                let file = &mut file;
                scope.spawn(move || {
                    thread::sleep(Duration::from_millis(50));
                    file.write_all(b"two").unwrap();
                });
                let changed = watcher.wait(Some(Duration::from_secs(60)), &|| true);
                assert_eq!(names(&folder, &changed), ["a.mos"]);
            });
        }
    }

    /// Somebody writes the same again and again, and another file changes.
    #[test]
    fn others_do_not_hold_it_up() {
        const BUSY: Duration = Duration::from_secs(4);
        let folder = TestFolder::new(&[("src/a.mos", "one"), ("src/b.mos", "one")]);
        let mut watcher = Watcher::for_sources(vec![folder.join("src")]);
        let is_over = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                let start = Instant::now();
                while !is_over.load(Ordering::Acquire) && start.elapsed() < BUSY {
                    let _ = fs::create_dir(folder.join("src/folder"));
                    let _ = fs::remove_dir(folder.join("src/folder"));
                    thread::sleep(Duration::from_millis(5));
                }
                is_over.store(true, Ordering::Release);
            });
            thread::sleep(Duration::from_millis(100));
            folder.write("src/a.mos", "two");
            let changed = watcher.wait(None, &|| true);
            assert_eq!(names(&folder, &changed), ["src/a.mos"]);
            assert!(!is_over.swap(true, Ordering::AcqRel));
        });
    }

    #[test]
    fn nothing_is_done_while_nothing_changes() {
        let folder = TestFolder::new(&[("src/a.mos", "one"), ("src/note.txt", "one")]);
        let mut watcher = Watcher::for_sources(vec![folder.join("src")]);
        // Systems can still tell of what was just before it began.
        watcher.wait(Some(Duration::from_millis(500)), &|| true);
        assert!(watcher.hears_all());
        let limit = Duration::from_millis(400);
        let sleeps = Cell::new(0);
        let count = || {
            sleeps.set(sleeps.get() + 1);
            true
        };
        // Reading is nothing that matters, nor are files that don't count.
        let reads = || {
            thread::sleep(Duration::from_millis(100));
            fs::read(folder.join("src/a.mos")).unwrap();
            folder.write("src/note.txt", "two");
        };
        let changed = thread::scope(|scope| {
            scope.spawn(reads);
            watcher.wait(Some(limit), &count)
        });
        assert_eq!(changed, Vec::<PathBuf>::new());
        assert_eq!(sleeps.get(), 1);
        // It has looked once, before it slept.
        assert!(watcher.looked.elapsed() >= limit);
    }

    /// Nobody tells of a file that is written by another name, so this looks again and again.
    #[test]
    fn a_file_with_two_names() {
        let folder = TestFolder::new(&[("src/a.mos", "one"), ("else/b.mos", "one")]);
        fs::hard_link(folder.join("else/b.mos"), folder.join("src/b.mos")).unwrap();
        let mut watcher = Watcher::for_sources(vec![folder.join("src")]);
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(100));
                folder.write("else/b.mos", "two");
            });
            let changed = watcher.wait(Some(Duration::from_secs(20)), &|| true);
            assert_eq!(names(&folder, &changed), ["src/b.mos"]);
        });
        assert!(!watcher.hears_all());
    }

    /// The same if it gets its second name later. Nobody tells that either.
    #[test]
    fn a_file_that_gets_two_names() {
        let folder = TestFolder::new(&[("src/a.mos", "one"), ("else/note.txt", "one")]);
        let mut watcher = Watcher::for_sources(vec![folder.join("src")]);
        for text in ["two", "three"] {
            thread::scope(|scope| {
                scope.spawn(|| {
                    thread::sleep(Duration::from_millis(100));
                    let other = folder.join("else/b.mos");
                    let _ = fs::hard_link(folder.join("src/a.mos"), &other);
                    fs::write(other, text).unwrap();
                });
                let changed = watcher.wait(Some(Duration::from_secs(60)), &|| true);
                assert_eq!(names(&folder, &changed), ["src/a.mos"]);
            });
        }
        assert!(!watcher.hears_all());
    }

    /// A listener that says it hears everything, and doesn't.
    #[test]
    fn it_does_not_rely_on_messages() {
        let folder = TestFolder::new(&[("a.mos", "one")]);
        let mut watcher = Watcher::for_sources(vec![folder.path().to_owned()]);
        watcher.wait(Some(PAUSE), &|| true);
        for text in ["two", "three", "four"] {
            watcher.listener.follow(Vec::new());
            assert!(watcher.listener.hears_all());
            thread::scope(|scope| {
                scope.spawn(|| {
                    thread::sleep(Duration::from_millis(100));
                    folder.write("a.mos", text);
                });
                let changed = watcher.wait(Some(Duration::from_secs(60)), &|| true);
                assert_eq!(names(&folder, &changed), ["a.mos"]);
            });
        }
        // The first time it could have been told a moment later.
        assert!(!watcher.hears_all());
    }

    #[test]
    fn others_wake_it() {
        let folder = TestFolder::new(&[("a.mos", "one")]);
        let mut watcher = Watcher::for_sources(vec![folder.path().to_owned()]);
        let waker = watcher.waker();
        let is_over = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(100));
                is_over.store(true, Ordering::Release);
                waker.wake();
            });
            let go_on = || !is_over.load(Ordering::Acquire);
            assert_eq!(watcher.wait(None, &go_on), Vec::<PathBuf>::new());
        });
    }

    #[test]
    fn other_places() {
        let folder = TestFolder::new(&[("a/x.mos", "one"), ("b/y.mos", "one")]);
        let mut watcher = Watcher::for_sources(vec![folder.join("a")]);
        folder.write("a/x.mos", "two");
        watcher.look_at(vec![folder.join("a"), folder.join("b")], Vec::new());
        assert_eq!(names(&folder, &watcher.changes()), ["a/x.mos"]);
        folder.write("b/y.mos", "two");
        assert_eq!(names(&folder, &watcher.changes()), ["b/y.mos"]);
        // The same while it listens, for a folder that isn't there yet.
        let moment = Some(Duration::from_millis(50));
        assert_eq!(watcher.wait(moment, &|| true), Vec::<PathBuf>::new());
        let places = ["a", "b", "c"].map(|name| folder.join(name));
        watcher.look_at(places.to_vec(), Vec::new());
        for (place, text) in [("c/z.mos", "one"), ("b/y.mos", "three")] {
            thread::scope(|scope| {
                scope.spawn(|| {
                    thread::sleep(Duration::from_millis(100));
                    folder.write(place, text);
                });
                let changed = watcher.wait(Some(Duration::from_secs(20)), &|| true);
                assert_eq!(names(&folder, &changed), [place]);
            });
        }
        // To stop looking at a file is no change.
        watcher.look_at(vec![folder.join("a")], Vec::new());
        assert_eq!(watcher.changes(), Vec::<PathBuf>::new());
    }

    /// Of some folders only the names of the files count, and that is told while it waits, too.
    #[test]
    fn names_in_a_folder() {
        let folder = TestFolder::package("export const all = asset.names(\"chapters\")\n");
        folder.write("chapters/a.md", "one");
        let workspace = Workspace::open(folder.path()).unwrap();
        let mut watcher = Watcher::for_workspace(&workspace);
        let mut after = |change: &(dyn Fn() + Sync), limit: Duration| {
            thread::scope(|scope| {
                scope.spawn(|| {
                    thread::sleep(Duration::from_millis(50));
                    change();
                });
                names(&folder, &watcher.wait(Some(limit), &|| true))
            })
        };
        let long = Duration::from_secs(20);
        let write = |path: &str, text: &str| folder.write(path, text);
        assert_eq!(after(&|| write("chapters/b.md", "one"), long), ["chapters"]);
        assert_eq!(
            after(&|| write("chapters/more/c.md", "one"), long),
            ["chapters"]
        );
        let nothing: [&str; 0] = [];
        let short = Duration::from_millis(400);
        assert_eq!(after(&|| write("chapters/a.md", "three"), short), nothing);
        let rename = |from: &str, to: &str| {
            fs::rename(folder.join(from), folder.join(to)).unwrap();
        };
        assert_eq!(after(&|| rename("chapters", "gone"), long), ["chapters"]);
        assert_eq!(after(&|| rename("gone", "chapters"), long), ["chapters"]);
    }
}
