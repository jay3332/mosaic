//! What a font file says about itself, read without loading the rest of it.

use read_fonts::{
    FontData, FontRead,
    tables::{
        cmap::{Cmap, CmapSubtable},
        fvar::Fvar,
        head::{Head, MacStyle},
        name::{Name, NameRecord},
        os2::{Os2, SelectionFlags},
        post::Post,
    },
    types::Tag,
};
use std::io::{self, Read, Seek, SeekFrom};

/// What a file says about one font in it.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceInfo {
    /// Position in a collection, otherwise 0.
    pub index: u32,
    /// Every family name it goes by, in all languages. The first is the typographic English one if there is one.
    pub families: Vec<Box<str>>,
    /// Lightest and heaviest weight it can take.
    pub weight: (u16, u16),
    /// Its design is slanted.
    pub italic: bool,
    /// Has an axis that slants it.
    pub can_slant: bool,
    /// 100 is normal, 75 condensed.
    pub width: u16,
    /// Smallest and largest optical size in half px. Both 0 when it has only one.
    pub optical: (u16, u16),
    /// Has glyphs with their own colors.
    pub color: bool,
    /// The name that says which one of its family it is. Empty if there is none.
    pub postscript: Box<str>,
}

impl FaceInfo {
    /// PingFang has fonts for small (false) and for large text (true) that share the name of the family.
    pub(crate) fn display(&self) -> Option<bool> {
        if self.postscript.contains("UIDisplay") {
            Some(true)
        } else {
            self.postscript.contains("UIText").then_some(false)
        }
    }
}

/// What a font file says about one of the fonts in it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FontFace {
    /// The name that programs find it by.
    pub family: String,
    /// The lightest and the heaviest weight that it has.
    pub weight: (u16, u16),
    /// Whether its letters are slanted.
    pub is_italic: bool,
}

impl FontFace {
    /// All fonts in a file. Empty if it isn't one that can be read.
    pub fn all_in(mut file: &[u8]) -> Vec<Self> {
        let found = faces(&mut file).unwrap_or_default();
        let all = found.into_iter().filter_map(|info| {
            Some(Self {
                family: info.families.first()?.to_string(),
                weight: info.weight,
                is_italic: info.italic,
            })
        });
        all.collect()
    }
}

/// Bytes that tables can be taken from: a buffer, or a file of which only the needed parts are read.
pub(crate) trait Bytes {
    /// Returns exactly the given part.
    fn part(&mut self, offset: u64, len: usize) -> io::Result<Vec<u8>>;
}

impl Bytes for &[u8] {
    fn part(&mut self, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        usize::try_from(offset)
            .ok()
            .and_then(|start| self.get(start..start.checked_add(len)?))
            .map(<[u8]>::to_vec)
            .ok_or_else(|| io::ErrorKind::UnexpectedEof.into())
    }
}

impl Bytes for std::fs::File {
    fn part(&mut self, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        // Sizes come from the file, so don't trust them with memory before the data has shown up.
        let mut out = Vec::with_capacity(len.min(1 << 16));
        self.seek(SeekFrom::Start(offset))?;
        self.by_ref().take(len as u64).read_to_end(&mut out)?;
        if out.len() == len {
            Ok(out)
        } else {
            Err(io::ErrorKind::UnexpectedEof.into())
        }
    }
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    data.get(at..at + 4)
        .map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// Where the fonts of a file start. Empty when it isn't a font file we can use.
fn offsets(file: &mut impl Bytes) -> io::Result<Vec<u32>> {
    let head = file.part(0, 12)?;
    match &head[..4] {
        b"\0\x01\0\0" | b"OTTO" | b"true" => Ok(vec![0]),
        b"ttcf" => {
            let count = u32_at(&head, 8).min(256) as usize;
            let list = file.part(12, count * 4)?;
            Ok((0..count).map(|i| u32_at(&list, i * 4)).collect())
        }
        _ => Ok(Vec::new()),
    }
}

/// The table directory of one font.
struct Directory(Vec<u8>);

impl Directory {
    fn read(file: &mut impl Bytes, offset: u32) -> io::Result<Self> {
        let head = file.part(u64::from(offset), 12)?;
        let count = usize::from(u16::from_be_bytes([head[4], head[5]]));
        file.part(u64::from(offset) + 12, count * 16).map(Self)
    }

    fn has(&self, tag: &[u8; 4]) -> bool {
        self.0.as_chunks::<16>().0.iter().any(|r| &r[..4] == tag)
    }

    fn find(&self, tag: &[u8; 4]) -> Option<(u64, u32)> {
        let record = self.0.as_chunks::<16>().0.iter().find(|r| &r[..4] == tag)?;
        Some((u64::from(u32_at(record, 8)), u32_at(record, 12)))
    }

    /// Reads a table, unless it is missing or larger than makes sense.
    fn table(&self, file: &mut impl Bytes, tag: &[u8; 4], limit: u32) -> Option<Vec<u8>> {
        let (offset, len) = self.find(tag)?;
        if len > limit {
            return None;
        }
        file.part(offset, len as usize).ok()
    }

    /// Reads the first bytes of a table.
    fn start(&self, file: &mut impl Bytes, tag: &[u8; 4], len: u32) -> Option<Vec<u8>> {
        let (offset, all) = self.find(tag)?;
        file.part(offset, all.min(len) as usize).ok()
    }
}

/// Where the table is that has the shapes of the glyphs of a font, if they are only in the format of Apple's.
pub(crate) fn hvgl(mut file: &[u8], index: u32) -> Option<std::ops::Range<usize>> {
    let offset = *offsets(&mut file).ok()?.get(index as usize)?;
    let (start, len) = Directory::read(&mut file, offset).ok()?.find(b"hvgl")?;
    let start = start as usize;
    Some(start..start.checked_add(len as usize)?)
}

/// Reads the description of every font in a file.
pub(crate) fn faces(file: &mut impl Bytes) -> io::Result<Vec<FaceInfo>> {
    let mut out = Vec::new();
    for (index, offset) in offsets(file)?.into_iter().enumerate() {
        let Ok(directory) = Directory::read(file, offset) else {
            continue;
        };
        if let Some(info) = face(file, &directory, index as u32) {
            out.push(info);
        }
    }
    Ok(out)
}

fn face(file: &mut impl Bytes, directory: &Directory, index: u32) -> Option<FaceInfo> {
    let name = directory.table(file, b"name", 1 << 22)?;
    let mut info = FaceInfo {
        index,
        families: families(&name),
        weight: (400, 400),
        italic: false,
        can_slant: false,
        width: 100,
        optical: (0, 0),
        color: [b"COLR", b"CBDT", b"sbix"]
            .into_iter()
            .any(|t| directory.has(t)),
        postscript: postscript(&name),
    };
    if info.families.is_empty() {
        return None;
    }
    if let Some(os2) = directory.table(file, b"OS/2", 4096)
        && let Ok(os2) = Os2::read(FontData::new(&os2))
    {
        // A few old fonts count weights from 1 to 9.
        let weight = match os2.us_weight_class() {
            0 => 400,
            w @ 1..=9 => w * 100,
            w => w.min(1000),
        };
        info.weight = (weight, weight);
        let style = os2.fs_selection();
        info.italic = style.intersects(SelectionFlags::ITALIC | SelectionFlags::OBLIQUE);
        // The bold one of a pair doesn't always have another weight.
        if style.contains(SelectionFlags::BOLD) && weight < 600 {
            info.weight = (700, 700);
        }
        info.width = match os2.us_width_class() {
            1 => 50,
            2 => 62,
            3 => 75,
            4 => 87,
            6 => 112,
            7 => 125,
            8 => 150,
            9 => 200,
            _ => 100,
        };
    } else if let Some(head) = directory.table(file, b"head", 4096)
        && let Ok(head) = Head::read(FontData::new(&head))
    {
        if head.mac_style().contains(MacStyle::BOLD) {
            info.weight = (700, 700);
        }
        info.italic = head.mac_style().contains(MacStyle::ITALIC);
    }
    // San Francisco Mono and others have an italic that calls itself regular. Only the angle or the name tells. The rest
    // of the table can be long, and isn't needed.
    info.italic |= directory.start(file, b"post", 32).is_some_and(|post| {
        Post::read(FontData::new(&post)).is_ok_and(|p| p.italic_angle().to_f64() != 0.0)
    });
    info.italic |= info.postscript.ends_with("Italic");
    if let Some(fvar) = directory.table(file, b"fvar", 1 << 16)
        && let Ok(fvar) = Fvar::read(FontData::new(&fvar))
        && let Ok(axes) = fvar.axes()
    {
        for axis in axes {
            let (low, high) = (axis.min_value().to_f64(), axis.max_value().to_f64());
            let tag = axis.axis_tag();
            if tag == Tag::new(b"wght") && low <= high {
                info.weight = (
                    low.clamp(1.0, 1000.0) as u16,
                    high.clamp(1.0, 1000.0) as u16,
                );
            } else if tag == Tag::new(b"slnt") && low < 0.0
                || tag == Tag::new(b"ital") && high > 0.0
            {
                info.can_slant = true;
            } else if tag == Tag::new(b"wdth") && low <= 100.0 && high >= 100.0 {
                info.width = 100;
            } else if tag == Tag::new(b"opsz") && low < high {
                let half = |v: f64| (v * 2.0).round().clamp(1.0, 2000.0) as u16;
                info.optical = (half(low), half(high));
            }
        }
    }
    Some(info)
}

/// Most names of a family that are read, and the longest one in bytes. Fonts have one or two for each of some languages.
/// All of them may be the same 64 kB of the file, so a small one could fill any memory otherwise.
const MOST_NAMES: usize = 1024;
const LONGEST_NAME: u16 = 1024;

fn families(table: &[u8]) -> Vec<Box<str>> {
    let Ok(name) = Name::read(FontData::new(table)) else {
        return Vec::new();
    };
    // Typographic family, then the family of the four classic styles. English first, because it is what people write.
    let mut found: Vec<(u8, Box<str>)> = Vec::new();
    for record in name.name_record() {
        let rank = match record.name_id().to_u16() {
            16 => 0,
            1 => 2,
            _ => continue,
        };
        if found.len() == MOST_NAMES || record.length() > LONGEST_NAME {
            continue;
        }
        let english = match record.platform_id() {
            3 => record.language_id() == 0x409,
            1 => record.language_id() == 0,
            _ => false,
        };
        let Ok(text) = record.string(name.string_data()) else {
            continue;
        };
        let text: String = text.chars().collect();
        let text = text.trim();
        if !text.is_empty() {
            found.push((rank + u8::from(!english), text.into()));
        }
    }
    found.sort_by_key(|f| f.0);
    let mut out: Vec<Box<str>> = Vec::new();
    for (_, text) in found {
        if !out.contains(&text) {
            out.push(text);
        }
    }
    out
}

fn postscript(table: &[u8]) -> Box<str> {
    let read = || {
        let name = Name::read(FontData::new(table)).ok()?;
        let named = |r: &&NameRecord| r.name_id().to_u16() == 6 && r.length() <= LONGEST_NAME;
        let record = name.name_record().iter().find(named)?;
        let text = record.string(name.string_data()).ok()?;
        Some(text.chars().collect::<String>().into())
    };
    read().unwrap_or_default()
}

/// The characters a font has, as ranges in ascending order.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Coverage(Box<[(u32, u32)]>);

impl Coverage {
    pub fn has(&self, c: char) -> bool {
        let c = c as u32;
        let next = self.0.partition_point(|(first, _)| *first <= c);
        next > 0 && c <= self.0[next - 1].1
    }
}

/// Reads which characters the font at `index` has.
pub(crate) fn coverage(file: &mut impl Bytes, index: u32) -> Option<Coverage> {
    let table = cmap(file, index)?;
    let cmap = Cmap::read(FontData::new(&table)).ok()?;
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    let mut add = |first: u32, last: u32| match ranges.last_mut() {
        Some(before) if before.1 + 1 == first => before.1 = last,
        // Only damaged fonts have them in another order.
        Some(before) if before.1 >= first => {}
        _ => ranges.push((first, last)),
    };
    match cmap.best_subtable()?.2 {
        CmapSubtable::Format12(t) => {
            for group in t.groups() {
                let (first, last) = (group.start_char_code(), group.end_char_code());
                // The first glyph is the one for characters that are missing.
                let first = first.saturating_add(u32::from(group.start_glyph_id() == 0));
                if first <= last && last <= 0x10_FFFF {
                    add(first, last);
                }
            }
        }
        // It has the same glyph for many characters: a picture that says that the font for it is missing.
        CmapSubtable::Format13(_) => {}
        t => {
            // Numbers past the last character would run over in a damaged font.
            for (c, glyph) in t.iter().take_while(|(c, _)| *c <= 0x10_FFFF) {
                if glyph.to_u32() != 0 {
                    add(c, c);
                }
            }
        }
    }
    Some(Coverage(ranges.into()))
}

fn cmap(file: &mut impl Bytes, index: u32) -> Option<Vec<u8>> {
    let offset = *offsets(file).ok()?.get(index as usize)?;
    Directory::read(file, offset)
        .ok()?
        .table(file, b"cmap", 1 << 24)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets;

    #[test]
    fn reads_bundled_fonts() {
        let inter = faces(&mut { assets::INTER }).unwrap();
        assert_eq!(inter.len(), 1);
        assert_eq!(&*inter[0].families[0], "Inter");
        assert_eq!(inter[0].weight, (100, 900));
        assert!(!inter[0].italic && !inter[0].can_slant && !inter[0].color);
        assert_eq!(inter[0].optical, (28, 64));
        let mono = faces(&mut { assets::JETBRAINS_MONO_ITALIC }).unwrap();
        assert_eq!(&*mono[0].families[0], "JetBrains Mono");
        assert_eq!(mono[0].weight, (100, 800));
        assert!(mono[0].italic);
    }

    #[test]
    fn coverage() {
        assert_eq!(super::coverage(&mut { assets::INTER }, 1), None);
        let font = read_fonts::model::Font::new(assets::INTER, 0).unwrap();
        let coverage = super::coverage(&mut { assets::INTER }, 0).unwrap();
        for c in '\0'..=char::MAX {
            let glyph = font.charmap().map_unicode(c);
            let has = glyph.is_some_and(|g| g.to_u32() != 0);
            assert_eq!(coverage.has(c), has, "{c:?}");
        }
    }

    #[test]
    fn damaged_files_are_refused_without_panicking() {
        assert!(faces(&mut &b"not a font"[..]).is_err());
        assert!(
            faces(&mut &b"wOF2 is not supported"[..])
                .unwrap()
                .is_empty()
        );
        let mut random = crate::testing::Random::new(7);
        for _ in 0..300 {
            let mut data = assets::JETBRAINS_MONO[..40_000].to_vec();
            for _ in 0..20 {
                // Most of what matters is near the start.
                let reach = random.pick(&[400, data.len()]);
                let at = random.below(reach);
                data[at] = random.below(256) as u8;
            }
            data.truncate(random.below(data.len()));
            if let Ok(found) = faces(&mut &data[..]) {
                for face in found {
                    super::coverage(&mut &data[..], face.index);
                }
            }
        }
    }
}
