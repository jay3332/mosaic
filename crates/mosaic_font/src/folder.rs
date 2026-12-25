//! The folder `fonts` of a package.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use mosaic_text::{FaceInfo, FontData};

use crate::sfnt::{self, Tables};
use crate::{MOST, Problem, Rights, Wrong, woff2};

/// The folder beside `mosaic.toml`.
pub const FOLDER: &str = "fonts";

/// Endings of files with fonts. Capital letters don't matter.
const ENDINGS: [&str; 4] = ["ttf", "otf", "ttc", "woff2"];

/// Endings of files with fonts that nobody has to have any more, and what is better.
const OTHERS: [&str; 6] = ["woff", "otc", "eot", "pfb", "dfont", "ufo"];

/// How deep and how far is looked for fonts: whoever unpacks one from the web gets folders in folders.
const DEEPEST: usize = 4;
const MOST_FILES: usize = 2_000;

/// The longest license, in bytes.
const LONGEST: u64 = 1 << 20;

/// A file with a font, or with several.
#[derive(Clone)]
pub struct FontFile {
    /// Where it is on this computer.
    pub place: PathBuf,
    /// The path below the folder `fonts`, with `/`.
    pub name: String,
    /// What is in it. WOFF2 is unpacked already, so this can be read by the runtime.
    pub data: Arc<Vec<u8>>,
    /// The fonts in it. There is at least one.
    pub faces: Vec<FaceInfo>,
    /// What the font itself says about giving it away.
    pub rights: Rights,
    /// The license that is beside it.
    pub license: Option<Arc<License>>,
}

impl FontFile {
    /// One without a file. The rest comes from [`read_data`].
    pub fn of_data(name: &str, data: Arc<Vec<u8>>, faces: Vec<FaceInfo>) -> Self {
        Self {
            place: name.into(),
            name: name.to_owned(),
            rights: Rights::of(&data),
            data,
            faces,
            license: None,
        }
    }

    /// One of [`Self::faces`] as a file of its own, with nothing of the others.
    pub fn plain(&self, face: &FaceInfo) -> Result<Vec<u8>, Problem> {
        if self.data.get(..4) != Some(b"ttcf") {
            return Ok(self.data.to_vec());
        }
        let tables = Tables::read(&self.data, face.index);
        let tables = tables.ok_or_else(|| Problem::new(&self.place, &Wrong::Damaged))?;
        Ok(tables.write())
    }
}

/// The text beside a font that says what may be done with it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct License {
    /// Where it is on this computer.
    pub place: PathBuf,
    /// All of it.
    pub text: String,
}

/// Whether a file is one with fonts, by its name.
pub fn is_font(place: &Path) -> bool {
    let name = place.file_name().unwrap_or_default().to_string_lossy();
    let ending = ending(&name);
    [&ENDINGS[..], &OTHERS].concat().contains(&ending.as_str())
}

/// The paths of the files with fonts in the folder of a package, which is the one with `mosaic.toml`. None of them is read, and mostly there is no such
/// folder, which costs one question to the system.
pub fn files(package: &Path) -> Vec<PathBuf> {
    look(package).into_iter().map(|found| found.place).collect()
}

struct Found {
    place: PathBuf,
    name: String,
    /// The files that can be licenses, in the folder of the font first and in `fonts` last.
    texts: Vec<Arc<Vec<PathBuf>>>,
}

fn look(package: &Path) -> Vec<Found> {
    let mut found = Vec::new();
    collect(
        &package.join(FOLDER),
        "",
        0,
        &mut Vec::new(),
        &mut 0,
        &mut found,
    );
    found
}

fn collect(
    folder: &Path,
    before: &str,
    depth: usize,
    texts: &mut Vec<Arc<Vec<PathBuf>>>,
    seen: &mut usize,
    found: &mut Vec<Found>,
) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let names = entries.flatten().map(|entry| entry.file_name());
    // Names that aren't Unicode are not for programs that run everywhere.
    let mut names: Vec<String> = names.filter_map(|name| name.into_string().ok()).collect();
    names.retain(|name| !name.starts_with('.'));
    // Systems give them in any order.
    names.sort_unstable();
    let own = names.iter().filter(|name| is_license(name));
    texts.push(Arc::new(own.map(|name| folder.join(name)).collect()));
    for name in names {
        *seen += 1;
        if *seen > MOST_FILES {
            break;
        }
        let place = folder.join(&name);
        if is_font(&place) {
            found.push(Found {
                name: format!("{before}{name}"),
                texts: texts.iter().rev().cloned().collect(),
                place,
            });
        } else if depth < DEEPEST && place.is_dir() {
            let before = format!("{before}{name}/");
            collect(&place, &before, depth + 1, texts, seen, found);
        }
    }
    texts.pop();
}

/// In small letters.
fn ending(name: &str) -> String {
    let ending = name.rsplit_once('.').map(|(_, ending)| ending);
    ending.unwrap_or_default().to_ascii_lowercase()
}

/// Words that the names of licenses have.
const LICENSES: [&str; 6] = ["ofl", "license", "licence", "copying", "ufl", "notice"];

/// The words of a name without its ending, in small letters.
fn words(name: &str) -> Vec<String> {
    let name = match name.rsplit_once('.') {
        Some((before, _)) if !before.is_empty() => before,
        _ => name,
    };
    let is_between = |c: char| !c.is_alphanumeric();
    let words = name.split(is_between).filter(|word| !word.is_empty());
    words.map(str::to_lowercase).collect()
}

fn is_license(name: &str) -> bool {
    let is_text = !name.contains('.')
        || matches!(ending(name).as_str(), "txt" | "md" | "license" | "licence")
        || LICENSES.contains(&ending(name).as_str());
    let has_word = |name: &str| {
        let words = words(name);
        words.iter().any(|word| LICENSES.contains(&word.as_str()))
    };
    is_text && (has_word(name) || matches!(ending(name).as_str(), "license" | "licence"))
}

/// The license of a font: in the nearest folder that has one, the one with the name of the font, or one without a name.
fn license_of<'a>(font: &str, texts: &'a [Arc<Vec<PathBuf>>]) -> Option<&'a PathBuf> {
    let font: String = words(font.rsplit('/').next().unwrap_or(font)).concat();
    texts.iter().find_map(|texts| {
        let fits = |text: &&PathBuf| {
            let name = text.file_name()?.to_str()?;
            // `inter.woff2.license` has two endings, and the font has one.
            let named = words(name).into_iter().filter(|word| {
                !LICENSES.contains(&word.as_str()) && !ENDINGS.contains(&word.as_str())
            });
            let named: String = named.collect();
            font.starts_with(&named).then_some(named.len())
        };
        let fitting = texts.iter().filter(|text| fits(text).is_some());
        // The first of those that say the same much.
        fitting.rev().max_by_key(fits)
    })
}

/// Files that were read before, for tools that go on while somebody works. Only those that are different are read again.
#[derive(Default)]
pub struct Known(HashMap<PathBuf, (State, Opened)>);

/// The size of a file, and when it was changed.
type State = (u64, Option<SystemTime>);

/// The data and the fonts of a file, or what is wrong with it.
pub type Opened = Result<(Arc<Vec<u8>>, Vec<FaceInfo>), Problem>;

impl Known {
    /// The data of a file as [`FontFile::data`] has it, and the fonts in it.
    pub fn read(&mut self, place: &Path) -> Opened {
        let state = fs::metadata(place).map(|data| (data.len(), data.modified().ok()));
        let state = state.unwrap_or_default();
        if let Some((before, opened)) = self.0.get(place)
            && *before == state
        {
            return opened.clone();
        }
        let opened = read_file(place).map_err(|wrong| Problem::new(place, &wrong));
        self.0.insert(place.to_owned(), (state, opened.clone()));
        opened
    }
}

/// Reads the fonts of a package, which is the folder with `mosaic.toml`. What can't be used is told, and the others are there all the same.
pub fn read(package: &Path, known: &mut Known) -> (Vec<FontFile>, Vec<Problem>) {
    let mut fonts = Vec::new();
    let mut problems = Vec::new();
    let mut licenses: Vec<Arc<License>> = Vec::new();
    let all = look(package);
    let folder = package.join(FOLDER);
    known.0.retain(|place, _| {
        !place.starts_with(&folder) || all.iter().any(|found| found.place == *place)
    });
    for found in all {
        match known.read(&found.place) {
            Ok((data, faces)) => {
                let license = license_of(&found.name, &found.texts);
                let license = license.and_then(|place| {
                    let known = licenses.iter().find(|known| known.place == *place);
                    known.cloned().or_else(|| {
                        let new = Arc::new(License {
                            text: read_text(place)?,
                            place: place.clone(),
                        });
                        licenses.push(new.clone());
                        Some(new)
                    })
                });
                fonts.push(FontFile {
                    place: found.place,
                    license,
                    ..FontFile::of_data(&found.name, data, faces)
                });
            }
            Err(problem) => problems.push(problem),
        }
    }
    (fonts, problems)
}

fn read_text(place: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    let file = fs::File::open(place).ok()?;
    file.take(LONGEST).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    (!text.trim().is_empty()).then_some(text)
}

/// The names of the families in a file, all that each goes by. The first is the one that people know.
pub fn families(place: &Path) -> Result<Vec<String>, Problem> {
    let (_, faces) = read_file(place).map_err(|wrong| Problem::new(place, &wrong))?;
    let mut names: Vec<String> = Vec::new();
    for name in faces.iter().flat_map(|face| &face.families) {
        if !names.iter().any(|known| **known == **name) {
            names.push(name.to_string());
        }
    }
    Ok(names)
}

fn read_file(place: &Path) -> Result<(Arc<Vec<u8>>, Vec<FaceInfo>), Wrong> {
    if OTHERS.contains(&ending(&place.to_string_lossy()).as_str()) {
        return Err(Wrong::Kind);
    }
    let mut file = fs::File::open(place).map_err(Wrong::Unreadable)?;
    let size = file.metadata().map_err(Wrong::Unreadable)?.len();
    if size > MOST as u64 {
        return Err(Wrong::TooLarge);
    }
    let mut data = Vec::with_capacity(size as usize);
    // Somebody can write into it meanwhile.
    let limit = MOST as u64 + 1;
    let read = io::Read::by_ref(&mut file)
        .take(limit)
        .read_to_end(&mut data);
    read.map_err(Wrong::Unreadable)?;
    open(data)
}

/// The data and the fonts of a file that is read already, such as one that an editor has. `place` is only for messages.
pub fn read_data(place: &Path, data: Vec<u8>) -> Result<(Arc<Vec<u8>>, Vec<FaceInfo>), Problem> {
    open(data).map_err(|wrong| Problem::new(place, &wrong))
}

/// Reads a file with fonts of any kind that people put into the folder.
fn open(data: Vec<u8>) -> Result<(Arc<Vec<u8>>, Vec<FaceInfo>), Wrong> {
    let data = if data.starts_with(woff2::START) {
        woff2::unpack(&data)?
    } else {
        data
    };
    if sfnt::starts(&data).is_none() {
        return Err(if data.is_empty() {
            Wrong::Empty
        } else {
            Wrong::Kind
        });
    }
    // As a program does it, so that everything that is right here is right there.
    let data = Arc::new(data);
    let faces = mosaic_text::faces(&FontData::from_shared(data.clone()));
    let faces = faces.map_err(|_| Wrong::Damaged)?;
    Ok((data, faces))
}
