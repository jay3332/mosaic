//! The fonts an app can use: its own, and those of the machine.

use super::{
    Font, FontData, FontId, Generic, GlyphFormat, Half, Ink, Setup, SignPainter,
    cascade::{self, Signs},
    info::{self, Coverage, FaceInfo},
    system::{self, Candidate},
};
use crate::{
    assets,
    hash::Map,
    paragraph::Scratch,
    shape::{Cells, Shaper},
    style::TextStyle,
    unicode::{Props, Script},
};
use read_fonts::model;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// A family name known to a [`FontDb`]. Get one from [`FontDb::family`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Family(pub(crate) u16);

impl Family {
    /// `system`
    pub const SYSTEM: Self = Self(0);
    /// `system_mono`
    pub const MONO: Self = Self(1);
    /// `system_serif`
    pub const SERIF: Self = Self(2);
    /// `system_rounded`
    pub const ROUNDED: Self = Self(3);
}

impl From<Generic> for Family {
    fn from(generic: Generic) -> Self {
        Self(generic as u16)
    }
}

/// Reads a font file. The default reads all of it into memory; a shell can map it instead, which matters for
/// Chinese, Japanese, Korean and emoji fonts of tens of megabytes.
pub type Loader = fn(&Path) -> Option<FontData>;

/// A number that no database had before.
fn next_generation() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn read_file(path: &Path) -> Option<FontData> {
    std::fs::read(path).ok().map(FontData::from)
}

/// Data that isn't a font Mosaic can use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FontError {
    /// Not a TrueType or OpenType font. Web fonts (WOFF, WOFF2) have to be unpacked first.
    Format,
    /// Damaged: a table that every font needs is missing or broken.
    Damaged,
}

impl std::fmt::Display for FontError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Format => "not a TrueType or OpenType font",
            Self::Damaged => "the font is damaged",
        })
    }
}

impl std::error::Error for FontError {}

/// Describes the fonts in a file, for tools. Those that [`FontDb::register`] refuses are refused here too.
pub fn faces(data: &FontData) -> Result<Vec<FaceInfo>, FontError> {
    open(data).map(|(found, _)| found)
}

/// The fonts in a file, described and ready.
fn open(data: &FontData) -> Result<(Vec<FaceInfo>, Vec<model::Font>), FontError> {
    if !READS_FILES {
        return Err(FontError::Format);
    }
    let found = info::faces(&mut data.0.as_ref()).map_err(|_| FontError::Format)?;
    if found.is_empty() {
        return Err(FontError::Format);
    }
    let bases = found.iter().map(|info| {
        let base = model::Font::new(data.0.clone(), info.index);
        base.ok_or(FontError::Damaged)
    });
    let bases = bases.collect::<Result<_, _>>()?;
    Ok((found, bases))
}

/// Where a font's data comes from.
struct File {
    /// None for registered data.
    path: Option<PathBuf>,
    data: Option<FontData>,
    scanned: bool,
}

struct Face {
    info: FaceInfo,
    file: u32,
    /// The file has others too.
    in_collection: bool,
    /// The font at its default location, once it is used.
    base: Option<model::Font>,
    /// It couldn't be loaded.
    broken: bool,
    /// Read when looking for a character.
    coverage: Option<Coverage>,
}

struct FamilyEntry {
    name: Box<str>,
    /// Its faces, once someone has looked.
    faces: Option<Vec<u32>>,
}

/// Everything about a style that decides which font it uses.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Look {
    weight: u16,
    optical: u16,
    italic: bool,
}

impl Look {
    fn of(style: &TextStyle) -> Self {
        Self {
            weight: style.weight.clamp(1, 1000),
            optical: (style.size * 2.0).round().clamp(1.0, 2000.0) as u16,
            italic: style.italic,
        }
    }
}

/// A character that the font of the text doesn't have, in text of some look.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Missing {
    c: char,
    /// A colored picture is wanted.
    emoji: bool,
    /// What the text is written in. Fonts for others can go better with one of them.
    design: u8,
    look: Look,
}

const REGULAR: Look = Look {
    weight: 400,
    optical: 32,
    italic: false,
};

/// Without the feature, no font file is ever read, and what does that isn't part of the program.
const READS_FILES: bool = cfg!(any(feature = "fonts", test));

/// Finds fonts, and keeps the ones in use.
///
/// Fonts of the machine are looked for the first time they are needed, by file name where possible, so starting an
/// app reads one or two files. Every request gets a font: another weight, another family, or in the worst case one
/// that only draws boxes.
pub struct FontDb {
    use_system: bool,
    listed: bool,
    scanned_all: bool,
    loader: Loader,
    /// Of the user, separated by commas.
    languages: Box<str>,
    generics: [Option<Box<str>>; 4],
    directories: Vec<PathBuf>,
    files: Vec<File>,
    /// Those that come with Mosaic.
    bundled: Range<u32>,
    faces: Vec<Face>,
    families: Vec<FamilyEntry>,
    fonts: Vec<Font>,
    instances: Map<(u32, Setup), FontId>,
    found: Map<(Family, Look), FontId>,
    fallbacks: Map<Missing, Option<FontId>>,
    /// The faces of the families that a platform has for others.
    candidates: Map<&'static str, Box<[u32]>>,
    /// What [`Font::half`] returned for the signs that were in a text.
    halves: Map<(FontId, u32), (Ink, Option<Half>)>,
    generation: u32,
    /// Set when this stands for the one font of a terminal.
    cells: Option<Cells>,
    /// Stands for emoji that no font has.
    painted: Option<FontId>,
    pub(crate) shaper: Shaper,
    pub(crate) scratch: Scratch,
}

impl Default for FontDb {
    fn default() -> Self {
        Self::system()
    }
}

impl FontDb {
    /// Without any fonts, until some are registered.
    pub fn new() -> Self {
        Self {
            use_system: false,
            listed: false,
            scanned_all: false,
            loader: read_file,
            languages: "".into(),
            generics: [const { None }; 4],
            directories: Vec::new(),
            files: Vec::new(),
            bundled: 0..0,
            faces: Vec::new(),
            families: Generic::ALL
                .iter()
                .map(|g| FamilyEntry {
                    name: g.name().into(),
                    faces: None,
                })
                .collect(),
            fonts: vec![Font::none()],
            instances: Map::default(),
            found: Map::default(),
            fallbacks: Map::default(),
            candidates: Map::default(),
            halves: Map::default(),
            generation: next_generation(),
            cells: None,
            painted: None,
            shaper: Shaper::default(),
            scratch: Scratch::default(),
        }
    }

    /// With the fonts of the machine.
    pub fn system() -> Self {
        Self {
            use_system: true,
            ..Self::new()
        }
    }

    /// With only the fonts that come with Mosaic, so text looks the same on every machine.
    pub fn bundled() -> Self {
        let mut db = Self::new();
        db.add_bundled();
        db
    }

    /// Without fonts, for a terminal: every line is one cell high, every character one or two cells wide whatever its
    /// style is, and the glyphs of a paragraph are the characters themselves. The number of a
    /// [`PlacedGlyph`](crate::PlacedGlyph) is the code of a character, and those that share a cell have the same
    /// position. Arabic letters are replaced by the characters for their connected forms, which terminals don't do.
    pub fn cells(cells: Cells) -> Self {
        Self {
            cells: Some(cells),
            fonts: vec![Font::terminal()],
            ..Self::new()
        }
    }

    /// Changes how a terminal shows text, once it is known better. Does nothing for other databases.
    pub fn set_cells(&mut self, cells: Cells) {
        if self.cells.is_some_and(|before| before != cells) {
            self.cells = Some(cells);
            self.changed();
        }
    }

    /// How the terminal shows text, if this is for one.
    pub fn as_cells(&self) -> Option<&Cells> {
        self.cells.as_ref()
    }

    /// Registers the fonts that come with Mosaic, and makes `system` and `system_mono` stand for them.
    pub fn add_bundled(&mut self) {
        let start = self.files.len() as u32;
        for data in [
            assets::INTER,
            assets::INTER_ITALIC,
            assets::JETBRAINS_MONO,
            assets::JETBRAINS_MONO_ITALIC,
        ] {
            // They are tested to load.
            let _ = self.register(FontData::from_static(data));
        }
        self.bundled = start..self.files.len() as u32;
        for generic in Generic::ALL {
            let family = if generic == Generic::Mono {
                "JetBrains Mono"
            } else {
                "Inter"
            };
            self.set_generic(generic, family);
        }
    }

    /// Adds the fonts in a file. They are used before those of the machine. Returns the name of the first family.
    ///
    /// Of fonts that fit equally well, the one that was added first is used, and those of [`add_bundled`](Self::add_bundled) last: a program can
    /// bring its own Inter.
    pub fn register(&mut self, data: impl Into<FontData>) -> Result<Family, FontError> {
        let data = data.into();
        let (mut found, bases) = open(&data)?;
        let family = self.family(&found[0].families[0].clone());
        let file = self.files.len() as u32;
        self.files.push(File {
            path: None,
            data: Some(data),
            scanned: true,
        });
        for (info, base) in found.drain(..).zip(bases) {
            self.faces.push(Face {
                info,
                file,
                in_collection: false,
                base: Some(base),
                broken: false,
                coverage: None,
            });
        }
        self.changed();
        Ok(family)
    }

    /// Adds a directory whose fonts are treated like those of the machine.
    pub fn add_directory(&mut self, path: impl Into<PathBuf>) {
        self.directories.push(path.into());
        self.listed = false;
        self.scanned_all = false;
        self.changed();
    }

    /// Decides what a generic family stands for: family names separated by commas, best first. A shell uses it for
    /// the font of the desktop's settings.
    pub fn set_generic(&mut self, generic: Generic, families: &str) {
        self.generics[generic as usize] = Some(families.into());
        self.changed();
    }

    /// Sets the language of the user, such as `zh-Hant-TW`, or several separated by commas, best first. They decide
    /// which regional forms of Chinese characters are used: with `en,ja` they are the Japanese ones. The first is
    /// passed to the font's own language rules.
    pub fn set_locale(&mut self, languages: &str) {
        if *self.languages != *languages {
            self.languages = languages.into();
            self.changed();
        }
    }

    /// The first language set by [`set_locale`](Self::set_locale).
    pub fn locale(&self) -> &str {
        self.languages.split(',').next().unwrap_or("").trim()
    }

    /// Replaces how font files are read.
    pub fn set_loader(&mut self, loader: Loader) {
        self.loader = loader;
    }

    /// Lets something else paint the emoji that no font has in color. Only needed where the fonts of the system can't be read, as in a page.
    pub fn set_painter(&mut self, painter: SignPainter) {
        if self.cells.is_some() || self.fonts.len() > usize::from(u16::MAX) {
            return;
        }
        self.painted = Some(FontId(self.fonts.len() as u16));
        self.fonts.push(Font::painted(painter));
        self.changed();
    }

    /// Limits the memory for what was shaped before, in bytes, and empties it: the glyphs of letters, the kerning of
    /// pairs, and whole words where a font has rules that need more than that. Laying out text that only has known ones
    /// is more than ten times as fast. The default is 256 kB, and it is only taken as text is shaped. 32 kB are enough
    /// for an app with a few styles and a Latin script. Without the feature `shaping` there is no such memory.
    pub fn set_word_cache(&mut self, bytes: usize) {
        #[cfg(feature = "shaping")]
        self.shaper.set_limit(bytes);
        #[cfg(not(feature = "shaping"))]
        let _ = bytes;
    }

    /// Changes whenever text could look different than before, because a font was added for example. Paragraphs check
    /// it by themselves; caches of whole layouts should too. Fonts that were handed out stay valid. Two databases never
    /// have the same number, so a paragraph can go from one to another.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    fn changed(&mut self) {
        self.generation = next_generation();
        for family in &mut self.families {
            family.faces = None;
        }
        self.found.clear();
        self.fallbacks.clear();
        self.candidates.clear();
    }

    /// A short name for a family. Names may be separated by commas; the first that exists is used, and `system` when
    /// none does. Case doesn't matter.
    pub fn family(&mut self, name: &str) -> Family {
        let name = name.trim();
        let at = self
            .families
            .iter()
            .position(|f| f.name.eq_ignore_ascii_case(name))
            // Out of numbers. No real app gets here.
            .or((self.families.len() > usize::from(u16::MAX)).then_some(0))
            .unwrap_or_else(|| {
                self.families.push(FamilyEntry {
                    name: name.into(),
                    faces: None,
                });
                self.families.len() - 1
            });
        Family(at as u16)
    }

    /// The name of a family.
    pub fn family_name(&self, family: Family) -> &str {
        self.families
            .get(usize::from(family.0))
            .map_or("system", |f| &f.name)
    }

    /// True when one of the names of the family belongs to an installed or registered font, rather than being
    /// replaced by the system's.
    pub fn exists(&mut self, family: Family) -> bool {
        let name = self.family_name(family).to_owned();
        Generic::from_name(&name).is_some() || !self.any_named(&name).is_empty()
    }

    /// The font for a style.
    pub fn find(&mut self, style: &TextStyle) -> FontId {
        if self.cells.is_some() {
            return FontId(0);
        }
        let key = (style.family, Look::of(style));
        if let Some(id) = self.found.get(&key) {
            return *id;
        }
        let faces = self.family_faces(style.family);
        let id = self.best(&faces, key.1, None).unwrap_or(FontId(0));
        self.found.insert(key, id);
        id
    }

    /// The font with an id.
    pub fn font(&self, id: FontId) -> &Font {
        self.fonts.get(id.index()).unwrap_or(&self.fonts[0])
    }

    /// The file that a font is from, and its place there, which is 0 unless the file is a collection. None for fonts
    /// that were registered.
    pub fn source(&self, id: FontId) -> Option<(&Path, u32)> {
        let ((f, _), _) = self.instances.iter().find(|(_, other)| **other == id)?;
        let face = &self.faces[*f as usize];
        let path = self.files[face.file as usize].path.as_ref()?;
        Some((path, face.info.index))
    }

    /// Another font for a character that the font of the style doesn't have. `emoji` asks for a colored picture.
    pub(crate) fn fallback(&mut self, style: &TextStyle, c: char, emoji: bool) -> Option<FontId> {
        let design = Generic::ALL.get(usize::from(style.family.0));
        let design = *design.unwrap_or(&Generic::System);
        let mut look = Look::of(style);
        if cfg!(target_vendor = "apple") {
            look.weight = system::weight(look.weight, design);
            // The signs that the font leaves to the one for Arabic have its default size, whatever that of the text is.
            let signs = Signs::of(&self.languages, design == Generic::Rounded);
            if signs == Signs::Arabic && signs.have(c) {
                look.optical = 28 * 2;
            }
        }
        let missing = Missing {
            c,
            emoji,
            design: design as u8,
            look,
        };
        if let Some(id) = self.fallbacks.get(&missing) {
            return *id;
        }
        let id = self.search(missing).and_then(|face| {
            // The same family may have a face closer to the style.
            let name = self.faces[face as usize].info.families[0].clone();
            let mut faces = self.known(&name);
            faces.retain(|f| {
                let (one, other) = (&self.faces[face as usize], &self.faces[*f as usize]);
                one.info.families[0] == other.info.families[0]
                    && self.files[one.file as usize].path.is_some()
                        == self.files[other.file as usize].path.is_some()
            });
            self.best(&faces, look, Some(c))
                .or_else(|| self.instance(face, look, true))
        });
        let has_color = |id: &FontId| {
            let font = self.font(*id);
            (font.glyph(c)).is_some_and(|g| font.format(g) != GlyphFormat::Outline)
        };
        let id = match self.painted {
            Some(painted) if emoji => id.filter(has_color).or(Some(painted)),
            _ => id,
        };
        self.fallbacks.insert(missing, id);
        id
    }

    /// True if a font that was chosen for a character can go on with a later one. Apple does that even if another font
    /// comes first for it: a Chinese character in a Korean word is from the Korean font.
    pub(crate) fn goes_on(&self, before: FontId, c: char) -> bool {
        let font = self.font(before);
        cfg!(target_vendor = "apple")
            && font.has(c)
            && (font.glyph(c)).is_some_and(|g| font.format(g) == GlyphFormat::Outline)
    }

    /// The font with an id, if something else paints its signs.
    pub(crate) fn painted(&mut self, id: FontId) -> Option<&mut Font> {
        (self.painted == Some(id)).then(|| &mut self.fonts[id.index()])
    }

    /// What shaping with a font needs.
    pub(crate) fn shaping(&mut self, id: FontId) -> (&mut Shaper, &Font, &str) {
        (
            &mut self.shaper,
            self.fonts.get(id.index()).unwrap_or(&self.fonts[0]),
            self.languages.split(',').next().unwrap_or("").trim(),
        )
    }

    /// Where the ink of a glyph is, and how it gets half as wide; see [`Font::half`].
    pub(crate) fn half(&mut self, id: FontId, glyph: u32) -> (Ink, Option<Half>) {
        if let Some(known) = self.halves.get(&(id, glyph)) {
            return *known;
        }
        let half = self.font(id).half(glyph);
        self.halves.insert((id, glyph), half);
        half
    }

    // Choosing a face.

    /// The faces of a family; those of `system` if it doesn't exist.
    fn family_faces(&mut self, family: Family) -> Vec<u32> {
        let index = usize::from(family.0);
        let Some(entry) = self.families.get(index) else {
            return self.family_faces(Family::SYSTEM);
        };
        if let Some(faces) = &entry.faces {
            return faces.clone();
        }
        let name = entry.name.clone();
        let faces = match Generic::from_name(&name) {
            Some(generic) => self.generic_faces(generic),
            None => {
                let faces = self.any_named(&name);
                if faces.is_empty() {
                    self.family_faces(Family::SYSTEM)
                } else {
                    faces
                }
            }
        };
        self.families[index].faces = Some(faces.clone());
        faces
    }

    fn generic_faces(&mut self, generic: Generic) -> Vec<u32> {
        if let Some(names) = self.generics[generic as usize].clone() {
            let faces = self.any_named(&names);
            if !faces.is_empty() {
                return faces;
            }
        }
        if self.use_system {
            for candidate in system::generic(generic) {
                let faces = self.candidate(candidate);
                if !faces.is_empty() {
                    return faces;
                }
            }
        }
        if generic != Generic::System {
            return self.family_faces(Family::SYSTEM);
        }
        // Anything that can write.
        self.scan_all();
        let first = self
            .search_all('a')
            .map(|f| self.faces[f as usize].info.families[0].clone());
        first.map_or(Vec::new(), |name| self.known(&name))
    }

    /// The faces of the first of several names that exists.
    fn any_named(&mut self, names: &str) -> Vec<u32> {
        for name in names.split(',') {
            let name = name.trim();
            if name.is_empty() {
                continue;
            }
            let mut faces = self.known(name);
            // Registered fonts replace installed ones with the same name.
            if faces.iter().any(|f| self.is_registered(*f)) {
                faces.retain(|f| self.is_registered(*f));
                return faces;
            }
            if let Some(hint) = system::hint(name) {
                faces = self.candidate(hint);
            } else if !cfg!(windows) {
                // On Windows, file names say little.
                let wanted = system::squash(name);
                self.scan(|path| system::file_matches(path, &wanted));
                faces = self.known(name);
            }
            if faces.is_empty() {
                self.scan_all();
                faces = self.known(name);
            }
            if !faces.is_empty() {
                return faces;
            }
        }
        Vec::new()
    }

    /// The faces of an installed family, looking only at files that are likely to have them.
    fn candidate(&mut self, candidate: &Candidate) -> Vec<u32> {
        if candidate.files.is_empty() {
            let wanted = system::squash(candidate.family);
            self.scan(|path| system::file_matches(path, &wanted));
        } else {
            self.scan(|path| system::file_starts(path, candidate.files));
        }
        self.known(candidate.family)
    }

    fn is_registered(&self, face: u32) -> bool {
        self.files[self.faces[face as usize].file as usize]
            .path
            .is_none()
    }

    /// Faces with a name, among those read so far.
    fn known(&self, name: &str) -> Vec<u32> {
        (0..self.faces.len() as u32)
            .filter(|f| {
                let face = &self.faces[*f as usize];
                !face.broken
                    && face
                        .info
                        .families
                        .iter()
                        .any(|n| n.eq_ignore_ascii_case(name))
            })
            .collect()
    }

    /// Sets up the face that is closest to a look, as CSS does: width, then slant, then weight. With `must_have`,
    /// only faces with that character count.
    fn best(&mut self, faces: &[u32], look: Look, must_have: Option<char>) -> Option<FontId> {
        let stands_in = must_have.is_some();
        let mut order: Vec<(u32, bool, u32)> = faces
            .iter()
            .map(|f| {
                let face = &self.faces[*f as usize];
                let path = self.files[face.file as usize].path.as_ref();
                let apple = path.is_some_and(|p| system::is_apple(p));
                let is_bundled = self.bundled.contains(&face.file);
                (
                    mismatch(&face.info, look, apple && stands_in),
                    is_bundled,
                    *f,
                )
            })
            .collect();
        order.sort_unstable();
        for (.., f) in order {
            if must_have.is_some_and(|c| !self.covers(f, c)) {
                continue;
            }
            if let Some(id) = self.instance(f, look, stands_in) {
                return Some(id);
            }
        }
        None
    }

    /// `stands_in` says that it is for characters that the font of the text doesn't have.
    fn instance(&mut self, f: u32, look: Look, stands_in: bool) -> Option<FontId> {
        if !READS_FILES {
            return None;
        }
        self.load(f)?;
        let face = &self.faces[f as usize];
        let info = &face.info;
        let path = self.files[face.file as usize].path.as_ref();
        let apple = path.is_some_and(|p| system::is_apple(p));
        // Pictures don't get slanted or bolder, and Apple leaves the other fonts of a text as they are too.
        let change = !info.color && !(apple && stands_in);
        let slant = look.italic && !info.italic;
        let (low, high) = info.weight;
        // In collections, which are the fonts for Indic scripts and Chinese signs, Core Text neither goes by the names for
        // the heaviest weight, nor sets the optical size of the others.
        let collection = apple && face.in_collection && low < high;
        let heaviest = collection && look.weight >= 900;
        // It leaves those of Noto as they are.
        let fixed = apple && stands_in && info.postscript.starts_with("NotoSans");
        let weight = if fixed { 400 } else { look.weight };
        let setup = Setup {
            weight: if heaviest {
                810
            } else if low < high {
                weight.clamp(low, high)
            } else {
                0
            },
            named: apple && low < high && !heaviest,
            optical: if info.optical.1 > 0 && (heaviest || !collection) {
                look.optical.clamp(info.optical.0, info.optical.1)
            } else {
                0
            },
            slant_axis: slant && info.can_slant,
            slanted: slant && !info.can_slant && change,
            emboldened: look.weight >= 600 && high < 600 && change,
            signs: if apple
                && [".SFNS", ".SFUI"]
                    .iter()
                    .any(|n| info.postscript.starts_with(n))
                && !info.families[0].contains("Mono")
            {
                Signs::of(&self.languages, info.families[0].contains("Rounded"))
            } else {
                Signs::Plain
            },
        };
        if let Some(id) = self.instances.get(&(f, setup)) {
            return Some(*id);
        }
        // Ids have run out. Anything that already exists for the face is better than nothing.
        if self.fonts.len() > usize::from(u16::MAX) {
            return self
                .instances
                .iter()
                .find(|(key, _)| key.0 == f)
                .map(|(_, id)| *id);
        }
        let mut font = Font::new(face.base.as_ref()?, setup);
        if let Some(data) = &self.files[face.file as usize].data
            && let Some(table) = info::hvgl(data.0.as_ref(), info.index)
        {
            font.set_hvgl(data.clone(), table);
        }
        let id = FontId(self.fonts.len() as u16);
        self.fonts.push(font);
        self.instances.insert((f, setup), id);
        Some(id)
    }

    /// Loads a face, once.
    fn load(&mut self, f: u32) -> Option<()> {
        let face = &mut self.faces[f as usize];
        if face.base.is_some() {
            return Some(());
        }
        if face.broken {
            return None;
        }
        let file = &mut self.files[face.file as usize];
        if file.data.is_none()
            && let Some(path) = &file.path
        {
            file.data = (self.loader)(path);
        }
        face.base = file
            .data
            .as_ref()
            .and_then(|data| model::Font::new(data.0.clone(), face.info.index));
        face.broken = face.base.is_none();
        (!face.broken).then_some(())
    }

    // Looking for a character.

    fn covers(&mut self, f: u32, c: char) -> bool {
        if !READS_FILES {
            return false;
        }
        let face = &mut self.faces[f as usize];
        if face.broken {
            return false;
        }
        if face.coverage.is_none() {
            let file = &self.files[face.file as usize];
            face.coverage = match (&file.data, &file.path) {
                (Some(data), _) => info::coverage(&mut data.0.as_ref(), face.info.index),
                (None, Some(path)) => std::fs::File::open(path)
                    .ok()
                    .and_then(|mut f| info::coverage(&mut f, face.info.index)),
                (None, None) => None,
            };
            // Without a character map it is of no use.
            face.broken = face.coverage.is_none();
        }
        face.coverage.as_ref().is_some_and(|all| all.has(c))
    }

    fn search(&mut self, missing: Missing) -> Option<u32> {
        let Missing {
            c,
            emoji,
            design,
            look,
        } = missing;
        if !READS_FILES {
            return None;
        }
        let registered = |db: &mut Self, color: bool| {
            (0..db.faces.len() as u32).find(|f| {
                db.is_registered(*f)
                    && db.faces[*f as usize].info.color == color
                    && db.covers(*f, c)
            })
        };
        let first = registered(self, emoji);
        if first.is_some() {
            return first;
        }
        let script = Props::of(c).script();
        if self.use_system && !is_private(c) && script != Script::UNKNOWN {
            let design = Generic::ALL[usize::from(design)];
            let emoji: &[_] = if emoji { system::EMOJI } else { &[] };
            let signs = Signs::of(&self.languages, design == Generic::Rounded);
            // New York leaves none to others.
            let own: &[_] = if signs.have(c) && design != Generic::Serif {
                signs.fonts(&self.languages)
            } else {
                &[]
            };
            // San Francisco has fewer signs in its italic than upright.
            if look.italic && design == Generic::System && emoji.is_empty() && own.is_empty() {
                let own = self.family_faces(Family::SYSTEM);
                let upright = |f: &u32| !self.faces[*f as usize].info.italic;
                let upright: Vec<u32> = own.into_iter().filter(upright).collect();
                let found = upright.into_iter().find(|f| self.covers(*f, c));
                if found.is_some() {
                    return found;
                }
            }
            let candidates = (own.iter().chain(emoji))
                .chain(system::for_character(c, design, &self.languages))
                .chain(system::generic(Generic::System));
            for candidate in candidates {
                let found = self.covering(candidate, look, c);
                if found.is_some() {
                    return found;
                }
            }
            self.scan_all();
            let found = self.search_all(c);
            if found.is_some() {
                return found;
            }
        }
        registered(self, !emoji)
    }

    /// The face of a family that has a character.
    fn covering(&mut self, candidate: &'static Candidate, look: Look, c: char) -> Option<u32> {
        if !self.candidates.contains_key(candidate.family) {
            let faces = self.candidate(candidate);
            self.candidates.insert(candidate.family, faces.into());
        }
        let count = self.candidates[candidate.family].len();
        if !cfg!(target_vendor = "apple") {
            return (0..count).find_map(|n| {
                let f = self.candidates[candidate.family][n];
                self.covers(f, c).then_some(f)
            });
        }
        if !cascade::has_weight(candidate.family, look.weight) {
            return None;
        }
        // Core Text only asks the one that is closest to the look, even if others of the family have the character.
        let faces = self.candidates[candidate.family].iter();
        let best = *faces.min_by_key(|f| mismatch(&self.faces[**f as usize].info, look, true))?;
        self.covers(best, c).then_some(best)
    }

    /// The most ordinary face that has a character, among all of them.
    fn search_all(&mut self, c: char) -> Option<u32> {
        let mut found = Vec::new();
        for f in 0..self.faces.len() as u32 {
            if self.covers(f, c) {
                let face = &self.faces[f as usize];
                let path = self.files[face.file as usize].path.as_ref();
                // What people have installed says little about what they want to see here.
                let added = !path.is_some_and(|p| system::is_apple(p));
                found.push((added, oddness(&face.info), f));
            }
        }
        found.into_iter().min().map(|(.., f)| f)
    }

    // Reading the fonts of the machine.

    fn list(&mut self) {
        if self.listed {
            return;
        }
        self.listed = true;
        let mut directories = self.directories.clone();
        if self.use_system {
            directories.extend(system::directories());
        }
        let mut paths = system::font_files(&directories);
        // This happens again when a directory is added.
        let known = self.files.iter().filter_map(|f| f.path.as_deref());
        let known: Map<_, _> = known.map(|path| (path, ())).collect();
        paths.retain(|path| !known.contains_key(path.as_path()));
        self.files.extend(paths.into_iter().map(|path| File {
            path: Some(path),
            data: None,
            scanned: false,
        }));
    }

    /// Reads what the chosen files say about themselves.
    fn scan(&mut self, choose: impl Fn(&Path) -> bool) {
        if !READS_FILES {
            return;
        }
        self.list();
        for (index, file) in self.files.iter_mut().enumerate() {
            let Some(path) = file.path.as_ref().filter(|p| !file.scanned && choose(p)) else {
                continue;
            };
            file.scanned = true;
            // A file that can't be read is as good as missing.
            let faces = std::fs::File::open(path).and_then(|mut f| info::faces(&mut f));
            let faces = faces.unwrap_or_default();
            let named = system::is_apple(path);
            let collection = faces.len() > 1;
            for mut info in faces {
                if named {
                    if info.weight.0 < info.weight.1 {
                        info.weight = (1, 1000);
                    } else {
                        let weight = system::weight_by_name(&info.postscript, info.weight.0);
                        info.weight = (weight, weight);
                    }
                }
                self.faces.push(Face {
                    info,
                    file: index as u32,
                    in_collection: collection,
                    base: None,
                    broken: false,
                    coverage: None,
                });
            }
        }
    }

    fn scan_all(&mut self) {
        if !self.scanned_all {
            self.scan(|_| true);
            self.scanned_all = true;
        }
    }
}

const fn is_private(c: char) -> bool {
    matches!(c as u32, 0xE000..=0xF8FF | 0xF_0000..)
}

/// How far a face is from a look. Lower is better. `along` says that it is for text among that of another font of
/// Apple's.
fn mismatch(info: &FaceInfo, look: Look, along: bool) -> u32 {
    let width = u32::from(info.width.abs_diff(100));
    let slant = match (look.italic, info.italic, info.can_slant) {
        (true, false, false) | (false, true, _) => 2,
        (true, false, true) => 1,
        _ => 0,
    };
    let (low, high, want) = (
        u32::from(info.weight.0),
        u32::from(info.weight.1),
        u32::from(look.weight),
    );
    let size = u32::from((info.display()).is_some_and(|d| d != (look.optical >= system::DISPLAY)));
    if along {
        // Core Text takes the nearest one, by numbers of its own.
        let near = look.weight.clamp(info.weight.0, info.weight.1);
        let weight = system::stroke(look.weight).abs_diff(system::stroke(near));
        return size << 15 | slant << 13 | (u32::from(weight) + width * 8).min(0x1FFF);
    }
    let weight = if want < low {
        // Text of normal weight rather gets a little heavier; light text rather gets even lighter.
        match want {
            400..=500 if low <= 500 => low - want,
            400..=500 => 2000 + low - want,
            0..=399 => 1000 + low - want,
            _ => low - want,
        }
    } else if want > high {
        if want <= 500 {
            want - high + if want < 400 { 0 } else { 200 }
        } else {
            1000 + want - high
        }
    } else {
        0
    };
    width << 16 | size << 15 | slant << 13 | weight
}

/// How unusual a face is, to choose between all that have a character. Lower is better.
fn oddness(info: &FaceInfo) -> u32 {
    let name = info.families[0].to_ascii_lowercase();
    let has = |part: &str| u32::from(name.contains(part));
    // The last resort font has a picture of a box for everything.
    has("lastresort") * 100_000
        + has("bitmap") * 20_000
        + (has("mono") + has("serif") + has("condensed")) * 5_000
        + u32::from(!name.contains("sans")) * 2_000
        + mismatch(info, REGULAR, false).min(1 << 20)
}
