//! The fonts an app can use: its own, and those of the machine.

use super::{
    Font, FontData, FontId, Generic, Setup,
    info::{self, FaceInfo, Pages},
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
use std::path::{Path, PathBuf};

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
    /// The font at its default location, once it is used.
    base: Option<model::Font>,
    /// It couldn't be loaded.
    broken: bool,
    /// Read when looking through all fonts.
    pages: Option<Pages>,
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

const NONE: u32 = u32::MAX;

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
    locale: Box<str>,
    generics: [Option<Box<str>>; 4],
    directories: Vec<PathBuf>,
    files: Vec<File>,
    faces: Vec<Face>,
    families: Vec<FamilyEntry>,
    fonts: Vec<Font>,
    instances: Map<(u32, Setup), FontId>,
    found: Map<(Family, Look), FontId>,
    /// The face to use for a character that the chosen font doesn't have. The top bit says it is an emoji.
    covering: Map<u32, u32>,
    fallbacks: Map<(u32, Look), Option<FontId>>,
    generation: u32,
    /// Set when this stands for the one font of a terminal.
    cells: Option<Cells>,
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
            locale: "".into(),
            generics: [const { None }; 4],
            directories: Vec::new(),
            files: Vec::new(),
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
            covering: Map::default(),
            fallbacks: Map::default(),
            generation: 0,
            cells: None,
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
        for data in [
            assets::INTER,
            assets::INTER_ITALIC,
            assets::JETBRAINS_MONO,
            assets::JETBRAINS_MONO_ITALIC,
        ] {
            // They are tested to load.
            let _ = self.register(FontData::from_static(data));
        }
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
    pub fn register(&mut self, data: impl Into<FontData>) -> Result<Family, FontError> {
        let data = data.into();
        if !READS_FILES {
            return Err(FontError::Format);
        }
        let mut found = info::faces(&mut data.0.as_ref()).map_err(|_| FontError::Format)?;
        if found.is_empty() {
            return Err(FontError::Format);
        }
        let mut bases = Vec::new();
        for info in &found {
            bases.push(model::Font::new(data.0.clone(), info.index).ok_or(FontError::Damaged)?);
        }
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
                base: Some(base),
                broken: false,
                pages: None,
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

    /// Sets the language of the user, such as `zh-Hant-TW`. It decides which regional forms of Chinese characters
    /// are used, and is passed to the font's own language rules.
    pub fn set_locale(&mut self, locale: &str) {
        if *self.locale != *locale {
            self.locale = locale.into();
            self.changed();
        }
    }

    /// The language set by [`set_locale`](Self::set_locale).
    pub fn locale(&self) -> &str {
        &self.locale
    }

    /// Replaces how font files are read.
    pub fn set_loader(&mut self, loader: Loader) {
        self.loader = loader;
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
    /// it by themselves; caches of whole layouts should too. Fonts that were handed out stay valid.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    fn changed(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        for family in &mut self.families {
            family.faces = None;
        }
        self.found.clear();
        self.covering.clear();
        self.fallbacks.clear();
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
        let code = c as u32 | u32::from(emoji) << 31;
        let key = (code, Look::of(style));
        if let Some(id) = self.fallbacks.get(&key) {
            return *id;
        }
        let face = match self.covering.get(&code) {
            Some(face) => *face,
            None => {
                let face = self.search(c, emoji).unwrap_or(NONE);
                self.covering.insert(code, face);
                face
            }
        };
        let id = if face == NONE {
            None
        } else {
            // The same family may have a face closer to the style.
            let name = self.faces[face as usize].info.families[0].clone();
            let mut faces = self.known(&name);
            faces.retain(|f| {
                let (one, other) = (&self.faces[face as usize], &self.faces[*f as usize]);
                one.info.families[0] == other.info.families[0]
                    && self.files[one.file as usize].path.is_some()
                        == self.files[other.file as usize].path.is_some()
            });
            self.best(&faces, key.1, Some(c))
                .or_else(|| self.best(&[face], key.1, None))
        };
        self.fallbacks.insert(key, id);
        id
    }

    /// What shaping with a font needs.
    pub(crate) fn shaping(&mut self, id: FontId) -> (&mut Shaper, &Font, &str) {
        (
            &mut self.shaper,
            self.fonts.get(id.index()).unwrap_or(&self.fonts[0]),
            &self.locale,
        )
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
        let mut order: Vec<(u32, u32)> = faces
            .iter()
            .map(|f| (mismatch(&self.faces[*f as usize].info, look), *f))
            .collect();
        order.sort_unstable();
        for (_, f) in order {
            if must_have.is_some_and(|c| !self.covers(f, c)) {
                continue;
            }
            if let Some(id) = self.instance(f, look) {
                return Some(id);
            }
        }
        None
    }

    fn instance(&mut self, f: u32, look: Look) -> Option<FontId> {
        if !READS_FILES {
            return None;
        }
        self.load(f)?;
        let face = &self.faces[f as usize];
        let info = &face.info;
        let slant = look.italic && !info.italic;
        let (low, high) = info.weight;
        let setup = Setup {
            weight: if low < high {
                look.weight.clamp(low, high)
            } else {
                0
            },
            optical: if info.optical.1 > 0 {
                look.optical.clamp(info.optical.0, info.optical.1)
            } else {
                0
            },
            slant_axis: slant && info.can_slant,
            // Pictures don't get slanted or bolder.
            slanted: slant && !info.can_slant && !info.color,
            emboldened: look.weight >= 600 && high < 600 && !info.color,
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
        let font = Font::new(face.base.as_ref()?, setup);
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

    fn covers(&self, f: u32, c: char) -> bool {
        if !READS_FILES {
            return false;
        }
        let face = &self.faces[f as usize];
        if face.broken || face.pages.as_ref().is_some_and(|p| !p.may_have(c)) {
            return false;
        }
        if let Some(base) = &face.base {
            return base
                .charmap()
                .map_unicode(c)
                .is_some_and(|g| g.to_u32() != 0);
        }
        self.files[face.file as usize]
            .path
            .as_ref()
            .and_then(|path| std::fs::File::open(path).ok())
            .is_some_and(|mut file| info::covers(&mut file, face.info.index, c))
    }

    fn search(&mut self, c: char, emoji: bool) -> Option<u32> {
        if !READS_FILES {
            return None;
        }
        let registered = |db: &Self, color: bool| {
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
            let locale = self.locale.clone();
            let emoji: &[_] = if emoji { system::EMOJI } else { &[] };
            let candidates = emoji
                .iter()
                .chain(system::for_script(script, &locale))
                .chain(system::generic(Generic::System));
            for candidate in candidates {
                let faces = self.candidate(candidate);
                if let Some(f) = faces.into_iter().find(|f| self.covers(*f, c)) {
                    return Some(f);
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

    /// The most ordinary face that has a character, among all of them.
    fn search_all(&mut self, c: char) -> Option<u32> {
        for face in &mut self.faces {
            if face.pages.is_none() && !face.broken {
                let file = &self.files[face.file as usize];
                face.pages = match (&file.data, &file.path) {
                    (Some(data), _) => info::pages(&mut data.0.as_ref(), face.info.index),
                    (None, Some(path)) => std::fs::File::open(path)
                        .ok()
                        .and_then(|mut f| info::pages(&mut f, face.info.index)),
                    (None, None) => None,
                };
                // Without a character map it is of no use.
                face.broken = face.pages.is_none();
            }
        }
        let mut order: Vec<(u32, u32)> = self
            .faces
            .iter()
            .zip(0..)
            .filter(|(face, _)| face.pages.as_ref().is_some_and(|p| p.may_have(c)))
            .map(|(face, f)| (oddness(&face.info), f))
            .collect();
        order.sort_unstable();
        order
            .into_iter()
            .map(|(_, f)| f)
            .find(|f| self.covers(*f, c))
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
        for path in system::font_files(&directories) {
            // Directories may contain each other.
            if !self.files.iter().any(|f| f.path.as_ref() == Some(&path)) {
                self.files.push(File {
                    path: Some(path),
                    data: None,
                    scanned: false,
                });
            }
        }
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
            for info in faces.unwrap_or_default() {
                self.faces.push(Face {
                    info,
                    file: index as u32,
                    base: None,
                    broken: false,
                    pages: None,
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

/// How far a face is from a look. Lower is better.
fn mismatch(info: &FaceInfo, look: Look) -> u32 {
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
    width << 16 | slant << 13 | weight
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
        + mismatch(
            info,
            Look {
                weight: 400,
                optical: 32,
                italic: false,
            },
        )
        .min(1 << 20)
}
