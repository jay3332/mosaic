//! The fonts that a package brings: files in the folder `fonts` beside its `mosaic.toml`.
//!
//! This is for tools. A program gets plain font data that [`mosaic_text`] reads, and nothing from here.
//!
//! - [`files`] lists them, [`read`] reads them, and [`families`] says which names are in one.
//! - [`FontFile::plain`] is one font as systems have it, and [`woff2`](to_woff2) is one for browsers.
//! - [`smaller`] leaves out what isn't needed for some [`Letters`].
//!
//! Every file can be damaged, or made to do harm. Then there is a [`Problem`] that people can read.

mod bytes;
mod folder;
mod glyf;
mod letters;
mod sfnt;
mod smaller;
mod woff2;

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

pub use folder::{
    FOLDER, FontFile, Known, License, Opened, families, files, is_font, read, read_data,
};
pub use letters::Letters;
pub use mosaic_text::FaceInfo;
pub use smaller::{Keep, smaller};

/// Most bytes of a file, packed and unpacked. The largest fonts with all Chinese characters have about 40 MB, and files with several of them 120.
const MOST: usize = 160 << 20;

/// Why a file can't be used.
#[derive(Debug)]
pub(crate) enum Wrong {
    /// It is something else.
    Kind,
    Empty,
    Damaged,
    TooLarge,
    Unreadable(io::Error),
}

/// Why the file of a font can't be used, and what to do.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Problem {
    /// The file.
    pub place: PathBuf,
    /// A sentence that begins with the name of the file, without a full stop.
    pub message: String,
    /// What to do, in whole sentences.
    pub hint: String,
}

impl Problem {
    fn new(place: &Path, wrong: &Wrong) -> Self {
        // The folder is enough for whoever wrote the program, and where that is on this computer is nobody's business.
        let parts: Vec<_> = place.components().collect();
        let first = parts.iter().rposition(|part| part.as_os_str() == FOLDER);
        let parts = parts[first.unwrap_or(parts.len().saturating_sub(1))..].iter();
        let parts: Vec<_> = parts
            .map(|part| part.as_os_str().to_string_lossy())
            .collect();
        let name = parts.join("/");
        let (what, hint) = match wrong {
            Wrong::Kind => (
                "is no font that Mosaic can read".to_owned(),
                "Fonts are files that end with `.ttf`, `.otf`, `.ttc` or `.woff2`. Whoever made the font has it as one of them.",
            ),
            Wrong::Empty => ("is empty".to_owned(), "Copy the font again."),
            Wrong::Damaged => (
                "is damaged".to_owned(),
                "Load the font again from where it is from, or take it out of the folder.",
            ),
            Wrong::TooLarge => (
                format!("is too large: a font has at most {} MB", MOST >> 20),
                "Take a font with fewer characters, such as the one for a single language.",
            ),
            Wrong::Unreadable(error) => (
                format!("can't be read: {}", error.kind()),
                "Look whether you may read this file.",
            ),
        };
        Self {
            place: place.to_owned(),
            message: format!("`{name}` {what}"),
            hint: hint.to_owned(),
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}. {}", self.message, self.hint)
    }
}

impl std::error::Error for Problem {}

/// What a font says about giving it away with a program. Free fonts allow all of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rights {
    /// It may go along with a program or a page.
    pub embed: bool,
    /// Letters may be left out.
    pub subset: bool,
}

impl Rights {
    fn of(font: &[u8]) -> Self {
        // `fsType` of `OS/2`. The lowest four bits are one after the other, and the most generous counts.
        let tables = sfnt::Tables::read(font, 0);
        let kind = tables.and_then(|tables| bytes::u16_at(tables.get(b"OS/2")?, 8));
        let kind = kind.unwrap_or(0);
        Self {
            embed: kind & 0xE != 2,
            subset: kind & 0x100 == 0,
        }
    }
}

/// Writes a font for browsers. `font` is a file as systems have it, such as [`FontFile::plain`] or [`smaller`] give it. It takes about a second for each MB.
pub fn to_woff2(font: &[u8]) -> Option<Vec<u8>> {
    woff2::pack(font).ok()
}
