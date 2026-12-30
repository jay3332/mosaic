//! What is read while compiling: `asset.text("notes.md")`, `asset.bytes("form.pdf")` and `asset.names("chapters")`. The rest is noticed when it
//! changes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use mosaic_base::{Diagnostic, FileId, Symbol};

use super::{Around, Wanted, Written, kind};

/// The longest text or file that a program can be made with, in bytes.
const LONGEST: u64 = 1_000_000;

/// What systems put into folders by themselves, besides names that begin with `._`.
const OF_SYSTEMS: [&str; 3] = [".DS_Store", "Thumbs.db", "desktop.ini"];

/// A file or folder that the program depends on besides its modules, as it was when the program was checked. It is also there
/// for something that is missing, since the program is another one once it is there.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Seen {
    /// The folder of the package, or the one that `mosaic.toml` has a name for.
    package: PathBuf,
    place: PathBuf,
    /// Only the names of its files count.
    is_folder: bool,
    state: State,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum State {
    Missing,
    File {
        changed: Option<SystemTime>,
        size: u64,
    },
    Folder(Vec<String>),
}

impl Seen {
    fn new(around: &Around<'_>, is_folder: bool) -> Self {
        let mut seen = Self {
            package: around.folder.to_owned(),
            place: around.place(),
            is_folder,
            state: State::Missing,
        };
        seen.state = seen.now();
        seen
    }

    fn now(&self) -> State {
        if self.is_folder {
            return self.names().map_or(State::Missing, State::Folder);
        }
        fs::metadata(&self.place).map_or(State::Missing, |data| State::File {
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

    /// For a folder, what `asset.names` gives by now. Nothing if that is a mistake.
    pub fn names(&self) -> Option<Vec<String>> {
        names_in(&self.package, &self.place).ok()
    }

    /// Whether checking the program again could give something else because of this.
    pub fn has_changed(&self) -> bool {
        self.now() != self.state
    }
}

/// Why nobody can say which files are in a folder.
pub(super) enum Unlisted {
    /// This is a link that leads out of the package.
    Outside(String),
    /// This is a link to a folder that it is in.
    Circle(String),
    Failed(io::Error),
}

impl From<io::Error> for Unlisted {
    fn from(error: io::Error) -> Self {
        Self::Failed(error)
    }
}

/// The files in a folder of a package and in those below it, as paths from this folder, sorted.
fn names_in(package: &Path, folder: &Path) -> Result<Vec<String>, Unlisted> {
    let mut listing = Listing {
        package: fs::canonicalize(package)?,
        around: Vec::new(),
        names: Vec::new(),
    };
    listing.add(folder, "")?;
    listing.names.sort_unstable();
    Ok(listing.names)
}

struct Listing {
    package: PathBuf,
    /// The folders that are being listed, without links.
    around: Vec<PathBuf>,
    names: Vec<String>,
}

impl Listing {
    /// Adds the files of a folder. `before` is its own path with a `/`, or nothing for the first one.
    fn add(&mut self, folder: &Path, before: &str) -> Result<(), Unlisted> {
        let real = fs::canonicalize(folder)?;
        let path = || before.trim_end_matches('/').to_owned();
        if !real.starts_with(&self.package) {
            return Err(Unlisted::Outside(path()));
        }
        if self.around.contains(&real) {
            return Err(Unlisted::Circle(path()));
        }
        self.around.push(real);
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let name = entry.file_name().into_string().map_err(|name| {
                let name = name.to_string_lossy();
                io::Error::other(format!("the name of `{before}{name}` isn't Unicode"))
            })?;
            if is_of_a_system(&name) {
                continue;
            }
            let (path, place) = (format!("{before}{name}"), entry.path());
            if place.is_dir() {
                self.add(&place, &format!("{path}/"))?;
            } else if place.is_file() {
                if entry.file_type()?.is_symlink()
                    && !fs::canonicalize(&place)?.starts_with(&self.package)
                {
                    return Err(Unlisted::Outside(path));
                }
                self.names.push(path);
            }
        }
        self.around.pop();
        Ok(())
    }
}

/// Whether a file is there without anybody having put it there.
fn is_of_a_system(name: &str) -> bool {
    OF_SYSTEMS.contains(&name) || name.starts_with("._")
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
        let around = self.project.around(self.package, self.path)?;
        let is_right = self.wrong_path().is_none();
        is_right.then(|| Seen::new(&around, self.wanted.is_folder()))
    }

    /// The bytes of the file, which is there.
    pub(super) fn bytes(self) -> Result<Vec<u8>, Unreadable> {
        let bytes = match self.project.around(self.package, self.path) {
            None => {
                let mut assets = self.project.packages[self.package].assets.iter();
                let known = assets.find(|(path, _)| path == self.path);
                let (_, content) =
                    known.ok_or_else(|| Unreadable::Failed(io::ErrorKind::NotFound.into()))?;
                content.to_vec()
            }
            Some(around) => {
                let place = around.place();
                let size = fs::metadata(&place).map_err(Unreadable::Failed)?.len();
                let most = match self.wanted {
                    Wanted::Model => super::models::LARGEST,
                    _ => LONGEST,
                };
                if size > most {
                    return Err(Unreadable::Long(size));
                }
                fs::read(place).map_err(Unreadable::Failed)?
            }
        };
        match bytes.len() as u64 {
            size if size > LONGEST && self.wanted != Wanted::Model => Err(Unreadable::Long(size)),
            _ => Ok(bytes),
        }
    }

    /// The text of the file, which is there.
    pub(super) fn text(self) -> Result<String, Unreadable> {
        let text = String::from_utf8(self.bytes()?)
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
        let text = self.text().map_err(|why| self.unreadable(why))?;
        Ok(Symbol::new(&text))
    }

    /// The bytes of the file, or what is wrong.
    pub fn read_bytes(self) -> Result<Vec<u8>, Box<Diagnostic>> {
        if let Some(problem) = self.problem() {
            return Err(Box::new(problem));
        }
        self.bytes().map_err(|why| self.unreadable(why))
    }

    /// The file with data, among the sources so that messages can point into it, or what is wrong. Its ending is known.
    pub fn read_data(self) -> Result<FileId, Box<Diagnostic>> {
        if let Some(problem) = self.problem() {
            return Err(Box::new(problem));
        }
        // With a mark for the order of bytes, which counts for the places.
        let text = self.bytes().and_then(|bytes| {
            String::from_utf8(bytes)
                .map_err(|error| Unreadable::Binary(error.utf8_error().valid_up_to()))
        });
        let text = text.map_err(|why| self.unreadable(why))?;
        let around = self.project.around(self.package, self.path);
        let shown = match &around {
            Some(around) => format!("{}{}", around.shown, around.path),
            None => self.path.to_owned(),
        };
        let place = around.map(|around| around.place());
        let sources = &self.project.sources;
        Ok(sources.add_found(&shown, &text, place.as_deref()))
    }

    pub(super) fn unreadable(self, why: Unreadable) -> Box<Diagnostic> {
        let path = self.path;
        let error = |message| Diagnostic::error("asset.unreadable", self.literal, message);
        let what = if self.wanted == Wanted::Text {
            "text"
        } else {
            "file"
        };
        Box::new(match why {
            Unreadable::Long(size) if self.wanted == Wanted::Model => error(format!(
                "`{path}` has {} MB, and a model has at most 256 MB",
                size.div_ceil(1_000_000)
            )),
            Unreadable::Long(size) => error(format!(
                "`{path}` has {:.1} MB, and a {what} in a program has at most 1 MB",
                (size as f64 / 1e5).ceil() / 10.0
            ))
            .note(format!(
                "the {what} is part of the program, so a long one is better loaded while the program runs"
            )),
            Unreadable::Binary(at) => {
                let diagnostic = error(format!("`{path}` isn't text in UTF-8: byte {at} can't be read"));
                match kind(path) {
                    Some("image") => diagnostic.note(format!("`asset({path:?})` is the picture")),
                    Some("Media") => diagnostic.note(format!("`asset({path:?})` is the recording")),
                    Some(_) => diagnostic.note(format!("`asset({path:?})` is the model")),
                    None => diagnostic
                        .note("editors can save a text in UTF-8")
                        .note(format!("`asset.bytes({path:?})` are the bytes of a file")),
                }
            }
            Unreadable::Failed(why) => error(format!("`{path}` can't be read: {why}")),
        })
    }

    /// The names of the files in the folder, or what is wrong.
    pub fn read_names(self) -> Result<Vec<Symbol>, Box<Diagnostic>> {
        if let Some(problem) = self.problem() {
            return Err(Box::new(problem));
        }
        let names = match self.project.around(self.package, self.path) {
            Some(around) => names_in(around.folder, &around.place()),
            None => {
                let assets = &self.project.packages[self.package].assets;
                Ok(names_among(assets, self.path))
            }
        };
        let names = names.map_err(|why| Box::new(self.unlisted(why)))?;
        Ok(names.iter().map(|name| Symbol::new(name)).collect())
    }

    fn unlisted(self, why: Unlisted) -> Diagnostic {
        let folder = self.path;
        let error = |message| Diagnostic::error("asset.unreadable", self.literal, message);
        match why {
            Unlisted::Outside(path) => self.outside(&format!("{folder}/{path}")),
            Unlisted::Circle(path) => error(format!(
                "`{folder}/{path}` is a link to a folder that it is in"
            ))
            .note("so the names of the files would never end"),
            Unlisted::Failed(why) => error(format!("`{folder}` can't be read: {why}")),
        }
    }
}

/// The same as [`names_in`] for a package that is in no folder.
fn names_among(assets: &[(String, std::sync::Arc<[u8]>)], folder: &str) -> Vec<String> {
    let paths = assets.iter().map(|(path, _)| path.as_str());
    let names = paths.filter_map(|path| path.strip_prefix(folder)?.strip_prefix('/'));
    let mut names: Vec<String> = names
        .filter(|name| !name.split('/').any(is_of_a_system))
        .map(str::to_owned)
        .collect();
    names.sort_unstable();
    names
}
