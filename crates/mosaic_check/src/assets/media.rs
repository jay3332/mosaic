//! How long a sound or a video is that comes with the program.

use std::fs::File;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use mosaic_base::Diagnostic;
use mosaic_media::{About, Error};

use super::reading::Unreadable;
use super::{Written, kind};
use crate::hash::Map;

/// So many files are remembered.
const MOST_KNOWN: usize = 1024;

/// A file as it was: where it is, when it was changed, and how long it is.
type Version = (PathBuf, Option<SystemTime>, u64);

/// An editor asks again after each letter.
static KNOWN: Mutex<Option<Map<Version, About>>> = Mutex::new(None);

impl Written<'_> {
    /// What the recording in this file says about itself, or what is wrong.
    pub fn read_media(self) -> Result<About, Box<Diagnostic>> {
        if let Some(problem) = self.problem() {
            return Err(Box::new(problem));
        }
        debug_assert_eq!(kind(self.path), Some("Media"));
        let failed = |why: Error| match why {
            Error::Input(why) => self.unreadable(Unreadable::Failed(why)),
            why => Box::new(self.no_media(&why)),
        };
        let Some(around) = self.project.around(self.package, self.path) else {
            let bytes: Arc<[u8]> = self.bytes().map_err(|why| self.unreadable(why))?.into();
            return About::of(bytes).map_err(failed);
        };
        let place = around.place();
        // It can be a long video, so only a few parts of it are read.
        let open = || -> io::Result<_> {
            let file = File::open(&place)?;
            let data = file.metadata()?;
            Ok((file, (place, data.modified().ok(), data.len())))
        };
        let (file, version) = open().map_err(|why| self.unreadable(Unreadable::Failed(why)))?;
        let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = known().get_or_insert_default().get(&version) {
            return Ok(*found);
        }
        let about = About::of(file).map_err(failed)?;
        let mut known = known();
        let known = known.get_or_insert_default();
        if known.len() >= MOST_KNOWN {
            known.clear();
        }
        known.insert(version, about);
        Ok(about)
    }

    fn no_media(self, why: &Error) -> Diagnostic {
        let path = self.path;
        let message = match why {
            Error::Damaged(what) => format!("`{path}` is damaged: {what}"),
            _ => format!("`{path}` isn't a recording, whatever its ending says"),
        };
        Diagnostic::error("asset.media", self.literal, message)
            .note("save it again with the program that it was made with")
    }
}
