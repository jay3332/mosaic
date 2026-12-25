//! What is read while compiling: `asset.text("notes.md")` and `asset.names("chapters")`. The rest is noticed when it changes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use mosaic_base::{Diagnostic, Symbol};

use super::{Wanted, Written, is_below, kind};

/// The longest text that a program can be made with, in bytes.
const LONGEST: u64 = 1_000_000;

/// A file or folder that the program depends on besides its modules, as it was when the program was checked. It is also there
/// for something that is missing, since the program is another one once it is there.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Seen {
    place: PathBuf,
    /// Only the names of its files count.
    is_folder: bool,
    state: State,
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum State {
    Missing,
    File {
        changed: Option<SystemTime>,
        size: u64,
    },
    Folder(Vec<String>),
}

impl Seen {
    fn new(place: PathBuf, is_folder: bool) -> Self {
        let state = Self::state(&place, is_folder);
        Self {
            place,
            is_folder,
            state,
        }
    }

    fn state(place: &Path, is_folder: bool) -> State {
        if is_folder {
            return names_in(place).map_or(State::Missing, State::Folder);
        }
        fs::metadata(place).map_or(State::Missing, |data| State::File {
            changed: data.modified().ok(),
            size: data.len(),
        })
    }

    /// Where it is, or would be.
    pub fn place(&self) -> &Path {
        &self.place
    }

    /// Whether it is a folder of which only the names of the files count.
    pub fn is_folder(&self) -> bool {
        self.is_folder
    }

    /// Whether checking the program again could give something else because of this.
    pub fn has_changed(&self) -> bool {
        Self::state(&self.place, self.is_folder) != self.state
    }
}

/// The names of the files in a folder, sorted. Files in folders below it and hidden ones don't count.
fn names_in(folder: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if !entry.path().is_file() {
            continue;
        }
        let name = entry.file_name().into_string().map_err(|name| {
            let name = name.to_string_lossy();
            io::Error::other(format!("the name of `{name}` isn't Unicode"))
        })?;
        if !name.starts_with('.') {
            names.push(name);
        }
    }
    names.sort_unstable();
    Ok(names)
}

/// Why a text can't be part of the program.
pub(super) enum Unreadable {
    /// The number of bytes.
    Long(u64),
    /// The first byte that isn't UTF-8.
    Binary(usize),
    Failed(io::Error),
}

impl Written<'_> {
    /// The state of the file or folder, to be asked for before it is read. Nothing for packages that are in no folder, and for
    /// paths that can't be right.
    pub fn see(self) -> Option<Seen> {
        let folder = self.project.packages[self.package].place.as_ref()?;
        let is_right = self.wrong_path().is_none();
        is_right.then(|| Seen::new(folder.join(self.path), self.wanted == Wanted::Names))
    }

    /// The text of the file, which is there.
    pub(super) fn text(self) -> Result<String, Unreadable> {
        let package = &self.project.packages[self.package];
        let bytes = match &package.place {
            None => {
                let mut assets = package.assets.iter();
                let known = assets.find(|(path, _)| path == self.path);
                let (_, content) =
                    known.ok_or_else(|| Unreadable::Failed(io::ErrorKind::NotFound.into()))?;
                content.to_vec()
            }
            Some(folder) => {
                let place = folder.join(self.path);
                let size = fs::metadata(&place).map_err(Unreadable::Failed)?.len();
                if size > LONGEST {
                    return Err(Unreadable::Long(size));
                }
                fs::read(place).map_err(Unreadable::Failed)?
            }
        };
        if bytes.len() as u64 > LONGEST {
            return Err(Unreadable::Long(bytes.len() as u64));
        }
        let text = String::from_utf8(bytes)
            .map_err(|error| Unreadable::Binary(error.utf8_error().valid_up_to()))?;
        // As in a module, a mark for the order of bytes isn't part of the text.
        Ok(match text.strip_prefix('\u{feff}') {
            Some(rest) => rest.to_owned(),
            None => text,
        })
    }

    /// The text of the file, or what is wrong.
    pub fn read_text(self) -> Result<Symbol, Box<Diagnostic>> {
        if let Some(problem) = self.problem() {
            return Err(Box::new(problem));
        }
        let path = self.path;
        let error = |message| Diagnostic::error("asset.unreadable", self.literal, message);
        let why = match self.text() {
            Ok(text) => return Ok(Symbol::new(&text)),
            Err(why) => why,
        };
        Err(Box::new(match why {
            Unreadable::Long(size) => error(format!(
                "`{path}` has {:.1} MB, and a text in a program has at most 1 MB",
                (size as f64 / 1e5).ceil() / 10.0
            ))
            .note("the text is part of the program, so a long one is better loaded while the program runs"),
            Unreadable::Binary(at) => {
                let diagnostic = error(format!("`{path}` isn't text in UTF-8: byte {at} can't be read"));
                match kind(path) {
                    Some(_) => diagnostic.note(format!("`asset({path:?})` is the picture")),
                    None => diagnostic.note("editors can save a text in UTF-8"),
                }
            }
            Unreadable::Failed(why) => error(format!("`{path}` can't be read: {why}")),
        }))
    }

    /// The names of the files in the folder, or what is wrong.
    pub fn read_names(self) -> Result<Vec<Symbol>, Box<Diagnostic>> {
        if let Some(problem) = self.problem() {
            return Err(Box::new(problem));
        }
        let package = &self.project.packages[self.package];
        let names = match &package.place {
            Some(folder) => names_in(&folder.join(self.path)),
            None => Ok(names_among(&package.assets, self.path)),
        };
        let path = self.path;
        let error = |message| Diagnostic::error("asset.unreadable", self.literal, message);
        let names =
            names.map_err(|why| Box::new(error(format!("`{path}` can't be read: {why}"))))?;
        Ok(names.iter().map(|name| Symbol::new(name)).collect())
    }
}

/// The same as [`names_in`] for a package that is in no folder.
fn names_among(assets: &[(String, std::sync::Arc<[u8]>)], folder: &str) -> Vec<String> {
    let below = assets.iter().filter(|(path, _)| is_below(path, folder));
    let names = below.map(|(path, _)| path[folder.len()..].trim_start_matches('/'));
    let mut names: Vec<String> = names
        .filter(|name| !name.contains('/') && !name.starts_with('.'))
        .map(str::to_owned)
        .collect();
    names.sort_unstable();
    names
}
