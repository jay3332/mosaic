//! `mosaic.toml` and `mosaic.lock` on the disk.

use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use std::{fs, io, thread};

/// The most bytes in a `mosaic.toml`. One that somebody writes has a few thousand.
pub(crate) const MOST_MANIFEST: u64 = 256 << 10;
/// The most bytes in a `mosaic.lock`: enough for some ten thousand packages.
pub(crate) const MOST_LOCK: u64 = 16 << 20;

/// What is in a file, or why it can't be read. Nothing if there is none, which is something else: a lock that can't be read
/// must not count as one that isn't there.
pub(crate) fn read(place: &Path, most: u64) -> Result<Option<Vec<u8>>, String> {
    let read = || -> io::Result<Vec<u8>> {
        // A link in the project of a stranger can lead to anything. Some devices never end, and a pipe waits for somebody.
        if !fs::metadata(place)?.is_file() {
            return Err(io::Error::other("it isn't a file"));
        }
        let mut bytes = Vec::new();
        let file = fs::File::open(place)?;
        file.take(most + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > most {
            let message = format!("it has more than {} kB", most >> 10);
            return Err(io::Error::other(message));
        }
        Ok(bytes)
    };
    match read() {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// Writes a file so that others see either all of it or what was there before.
pub(crate) fn replace(place: &Path, content: &[u8]) -> io::Result<()> {
    replace_if(place, content, || true).map(drop)
}

/// The same for a file that others change, too: only if `old` is still in it. Otherwise nothing happens, and this gives
/// `false`.
pub(crate) fn change(place: &Path, old: Option<&str>, new: &str) -> io::Result<bool> {
    // Editors don't tell anybody what they do, so this looks as late as possible.
    replace_if(place, new.as_bytes(), || match fs::read(place) {
        Ok(now) => old.is_some_and(|old| old.as_bytes() == now),
        Err(error) => old.is_none() && error.kind() == io::ErrorKind::NotFound,
    })
}

/// Writes a new file, and moves it to its place if that is still wanted then.
fn replace_if(place: &Path, content: &[u8], is_wanted: impl Fn() -> bool) -> io::Result<bool> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut name = place.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}-{next}.new", std::process::id()));
    let new = place.with_file_name(name);
    let written = fs::write(&new, content).and_then(|()| {
        let is_wanted = is_wanted();
        if is_wanted {
            patiently(|| fs::rename(&new, place))?;
        }
        Ok(is_wanted)
    });
    if !matches!(written, Ok(true)) {
        let _ = fs::remove_file(&new);
    }
    written
}

/// On Windows, programs that look for viruses open new files for a moment, and then they can't be moved.
pub(crate) fn patiently(mut action: impl FnMut() -> io::Result<()>) -> io::Result<()> {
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
