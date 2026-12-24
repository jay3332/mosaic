//! `mosaic.toml` and `mosaic.lock` on the disk.

use std::io::Read;
use std::path::Path;
use std::{fs, io};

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
