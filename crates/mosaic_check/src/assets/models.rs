//! What is in a model that comes with the program: its names, and how large it is.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;
use std::{fs, io};

use mosaic_3d::{About, Error, Model};
use mosaic_base::Diagnostic;

use super::reading::Unreadable;
use super::{Written, shipped};
use crate::hash::Map;

/// The largest model that a program can come with, in bytes.
pub(super) const LARGEST: u64 = 256_000_000;

/// So many files are remembered.
const MOST_KNOWN: usize = 256;

/// A file as it was: where it is, when it was changed, and how long it is.
type Version = (PathBuf, Option<SystemTime>, u64);

type Read = Result<About, Error>;

/// Reading a model takes much longer than anything else in a file of a program, and an editor asks again after each letter.
static KNOWN: Mutex<Option<Map<Version, Arc<Read>>>> = Mutex::new(None);

/// Reads all of it, so that nothing is wrong with it while the program runs.
fn read(bytes: &[u8]) -> Read {
    let most = LARGEST as usize;
    let about = About::of(bytes, most)?;
    Model::from_glb(bytes, most)?;
    Ok(about)
}

impl Written<'_> {
    /// What the model in this file has, and the name under which the program finds the file. Or what is wrong.
    pub fn read_model(self) -> Result<Arc<Read>, Box<Diagnostic>> {
        if let Some(problem) = self.problem() {
            return Err(Box::new(problem));
        }
        let found = match self.version() {
            None => self.bytes().map(|bytes| Arc::new(read(&bytes))),
            Some(Err(why)) => Err(Unreadable::Failed(why)),
            Some(Ok(version)) => self.known(version),
        };
        let found = found.map_err(|why| self.unreadable(why))?;
        match &*found {
            Ok(_) => Ok(found),
            Err(why) => Err(Box::new(self.no_model(why))),
        }
    }

    /// Nothing for a file that is only in memory.
    fn version(self) -> Option<io::Result<Version>> {
        let place = self.project.around(self.package, self.path)?.place();
        Some(fs::metadata(&place).map(|data| (place, data.modified().ok(), data.len())))
    }

    fn known(self, version: Version) -> Result<Arc<Read>, Unreadable> {
        let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = known().get_or_insert_default().get(&version) {
            return Ok(found.clone());
        }
        let found = Arc::new(read(&self.bytes()?));
        let mut known = known();
        let known = known.get_or_insert_default();
        if known.len() >= MOST_KNOWN {
            known.clear();
        }
        known.insert(version, found.clone());
        Ok(found)
    }

    fn no_model(self, why: &Error) -> Diagnostic {
        let path = self.path;
        let (message, note) = match why {
            Error::Damaged(what) => (
                format!("`{path}` is damaged: {what}"),
                "export it again from where it was made, as glTF Binary",
            ),
            Error::TooLarge(what) => (
                format!("`{path}` is too large: {what}"),
                "make it with fewer triangles and smaller pictures",
            ),
            other => (
                format!("`{path}` can't be shown: {other}"),
                "export it as glTF Binary without extensions that it needs",
            ),
        };
        Diagnostic::error("asset.model", self.literal, message).note(note)
    }

    /// Lets the file come with the program, and gives its name there.
    pub fn ship(self, assets: &mut Vec<super::Asset>) -> mosaic_base::Symbol {
        shipped(self.project, self.package, self.path, assets)
    }
}
