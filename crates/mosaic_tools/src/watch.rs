//! Waiting for changes to files.
//!
//! This looks at all files again and again, which works everywhere: in containers, on network disks, and for editors that
//! replace files instead of writing them. A look at a thousand files takes a few milliseconds, and the pause between two
//! grows with the time that one takes, so that waiting needs about two percent of a processor at most.

use std::collections::BTreeMap;
use std::fs::{self, Metadata};
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher, Hash};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use mosaic_base::source::is_code_at;
use mosaic_check::Seen;
use mosaic_check::package::LANGUAGES;

use crate::Workspace;

/// The shortest pause between two looks.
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
    /// Files and folders to look at.
    places: Vec<PathBuf>,
    /// Folders in which only the names of the files count.
    listed: Vec<Seen>,
    /// Which files in the other folders count.
    filter: fn(&Path) -> bool,
    known: BTreeMap<PathBuf, State>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct State {
    changed: Option<SystemTime>,
    size: u64,
    /// Of what is in the file, if it was changed a moment ago.
    content: Option<u64>,
}

impl Watcher {
    /// Remembers how the files are now. `filter` says which files in folders count; hidden ones never do.
    pub fn new(places: Vec<PathBuf>, filter: fn(&Path) -> bool) -> Self {
        let known = look(&places, &[], filter, &BTreeMap::new());
        Self {
            places,
            listed: Vec::new(),
            filter,
            known,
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
    fn look_at(&mut self, places: Vec<PathBuf>, listed: Vec<Seen>) {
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
    }

    /// What has changed since the last time, without waiting: files that are new, different or gone, sorted.
    pub fn changes(&mut self) -> Vec<PathBuf> {
        let now = look(&self.places, &self.listed, self.filter, &self.known);
        let is_other = |(place, state): &(&PathBuf, &State)| match self.known.get(*place) {
            Some(before) => before.differs(state),
            None => true,
        };
        let mut changed: Vec<PathBuf> = now
            .iter()
            .filter(is_other)
            .map(|(p, _)| p.clone())
            .collect();
        let gone = self.known.keys().filter(|place| !now.contains_key(*place));
        changed.extend(gone.cloned());
        changed.sort();
        self.known = now;
        changed
    }

    /// Waits until something changes, and then until nothing changes any more. Gives nothing if that takes longer than
    /// `limit`, or if `go_on`, which is asked between two looks, says no.
    pub fn wait(&mut self, limit: Option<Duration>, go_on: &dyn Fn() -> bool) -> Vec<PathBuf> {
        let start = Instant::now();
        loop {
            let look = Instant::now();
            let mut changed = self.changes();
            if !changed.is_empty() {
                let mut last = Instant::now();
                loop {
                    thread::sleep(QUIET);
                    let more = self.changes();
                    if !more.is_empty() {
                        changed.extend(more);
                        last = Instant::now();
                        continue;
                    }
                    let is_empty = |place| self.known.get(place).is_some_and(|now| now.size == 0);
                    if last.elapsed() >= BETWEEN || !changed.iter().any(is_empty) {
                        break;
                    }
                }
                changed.sort();
                changed.dedup();
                return changed;
            }
            if limit.is_some_and(|limit| start.elapsed() >= limit) || !go_on() {
                return Vec::new();
            }
            thread::sleep(PAUSE.max(look.elapsed() * 50));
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

/// The state of every file.
fn look(
    places: &[PathBuf],
    listed: &[Seen],
    filter: fn(&Path) -> bool,
    known: &BTreeMap<PathBuf, State>,
) -> BTreeMap<PathBuf, State> {
    let mut found = BTreeMap::new();
    for place in places {
        match fs::metadata(place) {
            Ok(data) if data.is_dir() => below(place, filter, known, &mut found),
            Ok(data) => {
                let state = state(place, &data, known.get(place));
                found.insert(place.clone(), state);
            }
            Err(_) => {}
        }
    }
    for folder in listed {
        if let Some(names) = folder.names() {
            let state = State {
                changed: None,
                size: names.len() as u64,
                content: Some(hash(&names)),
            };
            found.insert(folder.place().to_owned(), state);
        }
    }
    found
}

fn hash(value: impl Hash) -> u64 {
    BuildHasherDefault::<DefaultHasher>::default().hash_one(value)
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
        let place = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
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
    }
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn other_places() {
        let folder = TestFolder::new(&[("a/x.mos", "one"), ("b/y.mos", "one")]);
        let mut watcher = Watcher::for_sources(vec![folder.join("a")]);
        folder.write("a/x.mos", "two");
        watcher.look_at(vec![folder.join("a"), folder.join("b")], Vec::new());
        assert_eq!(names(&folder, &watcher.changes()), ["a/x.mos"]);
        folder.write("b/y.mos", "two");
        assert_eq!(names(&folder, &watcher.changes()), ["b/y.mos"]);
        // To stop looking at a file is no change.
        watcher.look_at(vec![folder.join("a")], Vec::new());
        assert_eq!(watcher.changes(), Vec::<PathBuf>::new());
    }
}
