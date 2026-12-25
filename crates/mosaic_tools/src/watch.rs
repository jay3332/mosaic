//! Waiting for changes to files.
//!
//! The system tells when something happens to a file, and then this looks at it. What was told is only a reason to look: what counts is what is
//! found. So a change is noticed a few milliseconds after a file was saved, however many there are, and nothing is done while nothing happens.
//!
//! Not everything is told everywhere, such as on network disks. There this also looks at all files again and again. A look at a thousand files
//! takes a few milliseconds, and the pause between two grows with the time that one takes, so that waiting needs about two percent of a
//! processor at most.

use std::collections::BTreeMap;
use std::fs::{self, FileType, Metadata};
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
use std::ops::Bound;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use mosaic_base::source::is_code_at;
use mosaic_check::package::LANGUAGES;
pub use mosaic_watch::Waker;
use mosaic_watch::{Heard, Listener, Place};

/// The shortest pause between two looks at all files.
const PAUSE: Duration = Duration::from_millis(60);

/// How long nothing must change before a change counts as complete: editors and version control write many files at once.
const QUIET: Duration = Duration::from_millis(30);

/// The same while one of the changed files is empty. Many programs empty a file before they write it, and an empty file has no mistakes.
const BETWEEN: Duration = Duration::from_millis(250);

/// Some systems only remember to the second or two when a file was changed. So a file that was changed a moment ago is
/// also compared by what is in it.
const RECENT: Duration = Duration::from_millis(2500);

/// Notices when files change.
#[derive(Debug)]
pub struct Watcher {
    /// Files and folders to look at, sorted. A program can have thousands of them, and for each message this looks for the few that it is about.
    places: Vec<PathBuf>,
    /// Which files in folders count.
    filter: fn(&Path) -> bool,
    known: BTreeMap<PathBuf, State>,
    /// Hears from the system what happens to the files.
    listener: Listener,
    /// The listener has these places by now. It has nothing before somebody waits.
    is_listening: bool,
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
        let known = look(&places, filter, &BTreeMap::new());
        Self {
            places,
            filter,
            known,
            listener: Listener::new(),
            is_listening: false,
            looked: Instant::now(),
            took: start.elapsed(),
        }
    }

    /// For the sources of a program: files with code or translations, `mosaic.toml`, and whatever is named itself.
    pub fn for_sources(places: Vec<PathBuf>) -> Self {
        Self::new(places, |place| {
            let folder = place.parent().and_then(Path::file_name);
            let is_translation = folder.is_some_and(|name| name == LANGUAGES);
            is_code_at(place) || is_translation && place.extension().is_some_and(|e| e == "toml")
        })
    }

    /// Looks at other files from now on. What has changed in those that were there before is still noticed.
    pub fn set_places(&mut self, mut places: Vec<PathBuf>) {
        places.sort();
        if places == self.places {
            return;
        }
        let now = look(&places, self.filter, &self.known);
        for (place, state) in now {
            self.known.entry(place).or_insert(state);
        }
        self.places = places;
        self.is_listening = false;
    }

    /// Something for other threads that ends the sleep in [`Watcher::wait`], so that it asks `go_on` again.
    pub fn waker(&self) -> Waker {
        self.listener.waker()
    }

    /// What has changed since the last time, without waiting: files that are new, different or gone, sorted.
    pub fn changes(&mut self) -> Vec<PathBuf> {
        let start = Instant::now();
        let now = look(&self.places, self.filter, &self.known);
        let changed = different(&self.known, &now);
        self.known = now;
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
        changed
    }

    /// Waits until something changes, and then until nothing changes any more. Gives nothing if that takes longer than
    /// `limit`, or if `go_on` says no. That is asked each time before this sleeps, so whoever changes its answer wakes this
    /// with a [`Waker`].
    pub fn wait(&mut self, limit: Option<Duration>, go_on: &dyn Fn() -> bool) -> Vec<PathBuf> {
        let start = Instant::now();
        let mut changed = Vec::new();
        // How long nothing must happen after that. When it was told, the listener has waited for this already.
        let mut quiet = Duration::ZERO;
        if self.is_listening && self.hears_all() {
            // What was told since the last time.
            changed = self.next(Some(Duration::ZERO), PAUSE);
        }
        if changed.is_empty() {
            self.listen();
            // For what has happened before that. It is done each time, so that a missing message would only mean that a change is noticed later.
            changed = self.changes();
            quiet = QUIET;
        }
        while changed.is_empty() {
            let rest = limit.map(|limit| limit.saturating_sub(start.elapsed()));
            if rest == Some(Duration::ZERO) || !go_on() {
                return changed;
            }
            changed = self.next(rest, PAUSE.max(self.took * 50));
            quiet = if self.hears_all() {
                Duration::ZERO
            } else {
                QUIET
            };
        }
        let mut last = Instant::now();
        loop {
            let is_empty = |place| self.known.get(place).is_some_and(|now| now.size == 0);
            let enough = if changed.iter().any(is_empty) {
                BETWEEN
            } else {
                quiet
            };
            let rest = enough.saturating_sub(last.elapsed());
            if rest.is_zero() {
                break;
            }
            let more = self.next(Some(rest), QUIET);
            if !more.is_empty() {
                changed.extend(more);
                last = Instant::now();
            }
        }
        changed.sort();
        changed.dedup();
        changed
    }

    /// Lets the listener follow the places, if it doesn't yet.
    fn listen(&mut self) {
        if !self.is_listening {
            let place = |path: &PathBuf| Place {
                path: path.clone(),
                counts: self.filter,
            };
            let places = self.places.iter().map(place).collect();
            self.listener.follow(places);
            self.is_listening = true;
        }
    }

    /// Whether every change is told.
    fn hears_all(&self) -> bool {
        self.listener.hears_all() && !self.known.values().any(|state| state.is_shared)
    }

    /// Sleeps until something was told, or as long as this, and gives what is different then. If not everything is told, it looks at all files
    /// when the last such look is this `pause` ago.
    fn next(&mut self, limit: Option<Duration>, pause: Duration) -> Vec<PathBuf> {
        let rest = if self.hears_all() {
            limit
        } else {
            let pause = pause.saturating_sub(self.looked.elapsed());
            Some(limit.map_or(pause, |limit| limit.min(pause)))
        };
        let heard = self.listener.wait(rest);
        let is_enough = self.hears_all() || self.looked.elapsed() < pause;
        match heard {
            Heard::At(places) if is_enough => self.changes_at(&places),
            Heard::Nothing if self.hears_all() => Vec::new(),
            _ => self.changes(),
        }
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
    filter: fn(&Path) -> bool,
    known: &BTreeMap<PathBuf, State>,
) -> BTreeMap<PathBuf, State> {
    let mut found = BTreeMap::new();
    for place in places {
        at(place, filter, known, &mut found);
    }
    found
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
        fs::read(place)
            .ok()
            .map(|bytes| BuildHasherDefault::<DefaultHasher>::default().hash_one(bytes))
    } else {
        // Nothing has changed since it was read.
        let same = before.filter(|b| (b.changed, b.size) == (changed, size));
        same.and_then(|before| before.content)
    };
    State {
        changed,
        size,
        content,
        is_shared: is_shared(data),
    }
}

#[cfg(unix)]
fn is_shared(data: &Metadata) -> bool {
    std::os::unix::fs::MetadataExt::nlink(data) > 1
}

/// Rust doesn't say it for other systems yet.
#[cfg(not(unix))]
fn is_shared(_: &Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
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
        folder.write("a.mos", "");
        let place = folder.join("a.mos");
        let writer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            fs::write(place, "two").unwrap();
        });
        assert_eq!(names(&folder, &watcher.wait(None, &|| true)), ["a.mos"]);
        assert_eq!(fs::read(folder.join("a.mos")).unwrap(), b"two");
        writer.join().unwrap();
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
    #[cfg(unix)]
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
        watcher.set_places(vec![folder.join("a"), folder.join("b")]);
        assert_eq!(names(&folder, &watcher.changes()), ["a/x.mos"]);
        folder.write("b/y.mos", "two");
        assert_eq!(names(&folder, &watcher.changes()), ["b/y.mos"]);
        // The same while it listens, for a folder that isn't there yet.
        let moment = Some(Duration::from_millis(50));
        assert_eq!(watcher.wait(moment, &|| true), Vec::<PathBuf>::new());
        watcher.set_places(vec![folder.join("a"), folder.join("b"), folder.join("c")]);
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
    }
}
