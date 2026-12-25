//! `mosaic.toml` and `mosaic.lock` on the disk.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};
use std::{fs, io, thread};

/// The most bytes in a `mosaic.toml`. One that somebody writes has a few thousand.
pub(crate) const MOST_MANIFEST: u64 = 256 << 10;
/// The most bytes in a `mosaic.lock`: enough for some ten thousand packages.
pub(crate) const MOST_LOCK: u64 = 16 << 20;

/// How long something stays that isn't needed any more. Somebody may still use it.
pub(crate) const REST: Duration = Duration::from_secs(24 * 60 * 60);

/// What is in a file, or why it can't be read. Nothing if there is none, which is something else: a lock that can't be read
/// must not count as one that isn't there.
pub(crate) fn read(place: &Path, most: u64) -> Result<Option<Vec<u8>>, String> {
    let read = || -> io::Result<Vec<u8>> {
        // A link in the project of a stranger can lead to anything. Some devices never end, and a pipe waits for somebody.
        let about = fs::metadata(place)?;
        if !about.is_file() {
            return Err(io::Error::other("it isn't a file"));
        }
        let mut bytes = Vec::with_capacity(about.len().min(most) as usize + 1);
        let file = fs::File::open(place)?;
        file.take(most + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > most {
            let message = format!("it has more than {} kB", most >> 10);
            return Err(io::Error::other(message));
        }
        Ok(bytes)
    };
    let mut found = patiently(read);
    // The same moment can look like this, too, and a lock that is taken for none lets every tag name something else. Where many
    // replace the file one after the other, it is there again only for a moment.
    if cfg!(windows) {
        for _ in 0..40 {
            if !matches!(&found, Err(error) if error.kind() == io::ErrorKind::NotFound) {
                break;
            }
            let is_replaced = unfinished_beside(place).next().is_some();
            thread::sleep(Duration::from_millis(5));
            found = patiently(read);
            if !is_replaced {
                break;
            }
        }
    }
    match found {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// Writes a file so that others see either all of it or what was there before.
pub(crate) fn replace(place: &Path, content: &[u8]) -> io::Result<()> {
    let new = Unfinished::beside(place);
    fs::write(&new.0, content)?;
    new.finish(place)
}

/// The same for a file of the user, which others change, too: only if `old` is still in it. Otherwise nothing happens, and
/// this gives `false`. Who may read and write it stays the same.
pub(crate) fn change(place: &Path, old: Option<&str>, text: &str) -> io::Result<bool> {
    remove_unfinished(place);
    // Whoever can write in the folder could replace a file that isn't for them.
    let before = match fs::File::options().write(true).open(place) {
        Ok(file) => Some(file.metadata()?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    if before
        .as_ref()
        .is_some_and(|about| about.permissions().readonly())
    {
        return Err(io::Error::other("it is only for reading"));
    }
    let new = Unfinished::beside(place);
    let mut options = fs::File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if before.is_some() {
        // Until it has the rights of the old one.
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    let mut file = options.open(&new.0)?;
    file.write_all(text.as_bytes())?;
    if let Some(before) = before {
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, fchown};
            // Mostly they are the same already. If not, only some may do this, and it is no reason to give up.
            let _ = fchown(&file, None, Some(before.gid()));
            let _ = fchown(&file, Some(before.uid()), None);
        }
        file.set_permissions(before.permissions())?;
    }
    // Somebody has written this, so not even a power cut may lose it.
    file.sync_all()?;
    drop(file);
    // Editors don't tell anybody what they do, so this looks as late as possible.
    let is_same = match fs::read(place) {
        Ok(now) => old.is_some_and(|old| old.as_bytes() == now),
        Err(error) => old.is_none() && error.kind() == io::ErrorKind::NotFound,
    };
    if is_same {
        new.finish(place)?;
    }
    Ok(is_same)
}

/// A file or folder on its way to its place, which is removed if it doesn't get there.
struct Unfinished(PathBuf);

impl Unfinished {
    fn beside(place: &Path) -> Self {
        let mut name = place.file_name().unwrap_or_default().to_owned();
        name.push(format!(".{}{NEW}", own_name()));
        Self(place.with_file_name(name))
    }

    fn finish(self, place: &Path) -> io::Result<()> {
        patiently(|| fs::rename(&self.0, place))
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// The ending of files that aren't at their place yet.
const NEW: &str = ".new";

/// A name that nobody else uses: the number of the process, a count, and the time. The number alone isn't enough, because it
/// can come from another computer or another container.
pub(crate) fn own_name() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let time = time.map_or(0, |time| time.as_nanos());
    format!("{}-{next}-{time:x}", std::process::id())
}

/// Whether a name is one from [`own_name`]. They stand in folders where people keep other things, so nothing else is ever
/// removed.
pub(crate) fn is_own_name(name: &str) -> bool {
    let parts: Vec<&str> = name.split('-').collect();
    let is_number = |text: &str, base| u128::from_str_radix(text, base).is_ok();
    matches!(parts[..], [process, next, time]
        if is_number(process, 10) && is_number(next, 10) && is_number(time, 16))
}

/// Removes what somebody has left beside a file who was stopped while writing it.
fn remove_unfinished(place: &Path) {
    for left in unfinished_beside(place).filter(|left| is_older(left, REST)) {
        let _ = fs::remove_file(left);
    }
}

/// The unfinished files that are to take the place of this one.
fn unfinished_beside(place: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    let entries = place.parent().and_then(|folder| fs::read_dir(folder).ok());
    let entries = entries.into_iter().flatten().flatten();
    let is_of_this =
        |other: &str| unfinished(other).is_some_and(|of| place.file_name() == Some(of.as_ref()));
    entries
        .filter(move |entry| entry.file_name().to_str().is_some_and(is_of_this))
        .map(|entry| entry.path())
}

/// The name of the file whose place an unfinished one should have taken.
pub(crate) fn unfinished(name: &str) -> Option<&str> {
    let (of, own) = name.strip_suffix(NEW)?.rsplit_once('.')?;
    is_own_name(own).then_some(of)
}

/// How long ago something was written. Nothing if it isn't there, or if a clock was wrong and the time is still to come.
pub(crate) fn age(place: &Path) -> Option<Duration> {
    let changed = fs::symlink_metadata(place).and_then(|about| about.modified());
    changed.ok()?.elapsed().ok()
}

pub(crate) fn is_older(place: &Path, than: Duration) -> bool {
    age(place).is_some_and(|age| age > than)
}

/// On Windows, programs that look for viruses open new files for a moment, and then they can't be moved. And a file can't be
/// read in the moment when another one takes its place.
pub(crate) fn patiently<T>(mut action: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut wait = Duration::from_millis(5);
    loop {
        match action() {
            Err(error)
                if cfg!(windows)
                    && error.kind() == io::ErrorKind::PermissionDenied
                    && wait < Duration::from_secs(1) =>
            {
                thread::sleep(wait);
                wait *= 2;
            }
            result => return result,
        }
    }
}
