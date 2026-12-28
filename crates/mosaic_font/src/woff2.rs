//! WOFF2: fonts as browsers load them. The tables are ordered better, and compressed with Brotli.
//!
//! <https://www.w3.org/TR/WOFF2/>

use std::io::Read as _;

use crate::bytes::{Reader, Tag, u16_at};
use crate::glyf::{from_streams, short, to_streams};
use crate::sfnt::{self, COLLECTION, TRUETYPE, Tables};
use crate::{MOST, Wrong};

/// The start of a file.
pub(crate) const START: &[u8; 4] = b"wOF2";

/// Tables that have a number instead of a name.
const KNOWN: [&Tag; 63] = [
    b"cmap", b"head", b"hhea", b"hmtx", b"maxp", b"name", b"OS/2", b"post", b"cvt ", b"fpgm",
    b"glyf", b"loca", b"prep", b"CFF ", b"VORG", b"EBDT", b"EBLC", b"gasp", b"hdmx", b"kern",
    b"LTSH", b"PCLT", b"VDMX", b"vhea", b"vmtx", b"BASE", b"GDEF", b"GPOS", b"GSUB", b"EBSC",
    b"JSTF", b"MATH", b"CBDT", b"CBLC", b"COLR", b"CPAL", b"SVG ", b"sbix", b"acnt", b"avar",
    b"bdat", b"bloc", b"bsln", b"cvar", b"fdsc", b"feat", b"fmtx", b"fvar", b"gvar", b"hsty",
    b"just", b"lcar", b"mort", b"morx", b"opbd", b"prop", b"trak", b"Zapf", b"Silf", b"Glat",
    b"Gloc", b"Feat", b"Sill",
];

/// `head.flags`: something was done to the font that changes nothing that can be seen.
const LOSSLESS: u8 = 8;

/// Places in `head` and `hhea`.
const FLAGS: usize = 16;
const PLACES_ARE_LONG: usize = 50;
const WIDTHS: usize = 34;

/// Most fonts in a file, and most tables that all of them have.
const MOST_FONTS: usize = 256;
const MOST_TABLES: usize = 4096;

struct Entry {
    tag: Tag,
    /// It isn't as in the font.
    is_changed: bool,
    /// How many bytes it has here.
    len: usize,
}

/// A number with seven bits in each byte.
fn long(from: &mut Reader<'_>) -> Option<usize> {
    let mut number = 0_u32;
    for at in 0..5 {
        let byte = from.u8()?;
        // Neither zeros at the start, nor more than fits.
        if at == 0 && byte == 0x80 || number >> 25 != 0 {
            return None;
        }
        number = number << 7 | u32::from(byte & 0x7F);
        if byte & 0x80 == 0 {
            return Some(number as usize);
        }
    }
    None
}

fn put_long(number: usize, out: &mut Vec<u8>) {
    let parts = (0..5).rev().map(|part| number >> (7 * part));
    for (part, left) in parts.enumerate() {
        if left != 0 || part == 4 {
            let more = if part < 4 { 0x80 } else { 0 };
            out.push((left & 0x7F) as u8 | more);
        }
    }
}

/// Makes a font as systems have it from a WOFF2 file.
pub(crate) fn unpack(file: &[u8]) -> Result<Vec<u8>, Wrong> {
    let mut from = Reader(file);
    let (flavor, entries, fonts, size) = lists(&mut from).ok_or(Wrong::Damaged)?;
    let wanted: usize = entries.iter().map(|entry| entry.len).sum();
    if wanted > MOST {
        return Err(Wrong::TooLarge);
    }
    let packed = from.take(size).ok_or(Wrong::Damaged)?;
    let mut all = Vec::new();
    let mut stream = brotli::Decompressor::new(packed, 1 << 14).take(wanted as u64 + 1);
    if stream.read_to_end(&mut all).is_err() || all.len() != wanted {
        return Err(Wrong::Damaged);
    }
    let mut rest = Reader(&all);
    let mut tables: Vec<Option<Vec<u8>>> = Vec::new();
    for entry in &entries {
        let data = rest.take(entry.len).ok_or(Wrong::Damaged)?;
        tables.push((!entry.is_changed).then(|| data.to_vec()));
    }
    // Where each begins that has to be made.
    let start = |at: usize| {
        let before = entries[..at].iter().map(|entry| entry.len).sum::<usize>();
        &all[before..before + entries[at].len]
    };
    let mut made = Vec::new();
    for (_, own) in &fonts {
        restore(&entries, own, &mut tables, &mut made, start).ok_or(Wrong::Damaged)?;
        if tables.iter().flatten().map(Vec::len).sum::<usize>() > MOST {
            return Err(Wrong::TooLarge);
        }
    }
    // One that no font has is nothing.
    let tables: Vec<(Tag, &[u8])> = entries
        .iter()
        .zip(&tables)
        .map(|(entry, data)| (entry.tag, data.as_deref().unwrap_or_default()))
        .collect();
    if flavor != COLLECTION {
        let list = tables.iter().map(|(tag, data)| (*tag, (*data).into()));
        let list = list.collect();
        return Ok(Tables { flavor, list }.write());
    }
    Ok(sfnt::write(&fonts, &tables))
}

/// The kind of the file, its tables, its fonts, and how many bytes are compressed.
type Lists = (u32, Vec<Entry>, Vec<(u32, Vec<usize>)>, usize);

fn lists(from: &mut Reader<'_>) -> Option<Lists> {
    if from.tag()? != *START {
        return None;
    }
    let flavor = from.u32()?;
    from.u32()?;
    let count = usize::from(from.u16()?);
    if count == 0 || count > MOST_TABLES {
        return None;
    }
    from.take(6)?;
    let size = from.size()?;
    from.take(24)?;
    let mut entries = Vec::new();
    for _ in 0..count {
        let flags = from.u8()?;
        let tag = match KNOWN.get(usize::from(flags & 63)) {
            Some(tag) => **tag,
            None => from.tag()?,
        };
        let len = long(from)?;
        // For outlines, 3 means that they are as in the font, and 0 for all others.
        let is_changed = match (&tag, flags >> 6) {
            (b"glyf" | b"loca", 0) => true,
            (b"glyf" | b"loca", 3) => false,
            (b"hmtx", 1) => true,
            (_, 0) => false,
            _ => return None,
        };
        let len = if is_changed { long(from)? } else { len };
        entries.push(Entry {
            tag,
            is_changed,
            len,
        });
    }
    let mut fonts = Vec::new();
    if flavor == COLLECTION {
        from.u32()?;
        for _ in 0..usize::from(short(from)?).min(MOST_FONTS) {
            let count = short(from)?;
            let flavor = from.u32()?;
            let own = (0..count).map(|_| Some(usize::from(short(from)?)));
            let mut own = own.collect::<Option<Vec<usize>>>()?;
            own.sort_unstable();
            own.dedup();
            if own.last().is_none_or(|last| *last >= entries.len()) {
                return None;
            }
            fonts.push((flavor, own));
        }
        // A file with one font isn't written as a collection.
        if fonts.len() < 2 {
            return None;
        }
    } else {
        fonts.push((flavor, (0..count).collect()));
    }
    Some((flavor, entries, fonts, size))
}

/// Outlines that several fonts of a file can have.
struct Made {
    /// The number of their table.
    glyf: usize,
    is_long: bool,
    left: Vec<i16>,
}

/// Makes the tables of a font that are written in another way.
fn restore<'a>(
    entries: &[Entry],
    own: &[usize],
    tables: &mut [Option<Vec<u8>>],
    made: &mut Vec<Made>,
    packed: impl Fn(usize) -> &'a [u8],
) -> Option<()> {
    let find = |tag: &Tag| own.iter().copied().find(|at| entries[*at].tag == *tag);
    let changed = |tag: &Tag| find(tag).filter(|at| entries[*at].is_changed);
    let (glyf, loca) = (changed(b"glyf"), changed(b"loca"));
    let widths = changed(b"hmtx").filter(|at| tables[*at].is_none());
    // Both or none.
    if glyf.is_some() != loca.is_some() {
        return None;
    }
    let Some((glyf, loca)) = glyf.zip(loca) else {
        // The left ends come from the outlines, and would have to be looked for in the plain ones.
        return widths.is_none().then_some(());
    };
    let known = made.iter().position(|made| made.glyf == glyf);
    let known = match known {
        Some(known) => known,
        None => {
            let new = from_streams(packed(glyf))?;
            tables[glyf] = Some(new.glyf);
            tables[loca] = Some(new.loca);
            made.push(Made {
                glyf,
                is_long: new.is_long,
                left: new.left,
            });
            made.len() - 1
        }
    };
    let made = &made[known];
    if let Some(at) = widths {
        let metrics = tables[find(b"hhea")?].as_deref()?;
        let count = u16_at(metrics, WIDTHS)?.into();
        tables[at] = Some(full_widths(packed(at), count, &made.left)?);
    }
    let head = tables[find(b"head")?].as_mut()?;
    head.get_mut(PLACES_ARE_LONG..PLACES_ARE_LONG + 2)?
        .copy_from_slice(&u16::from(made.is_long).to_be_bytes());
    Some(())
}

/// `hmtx` without the left ends of glyphs that are the same as in the outlines.
fn full_widths(data: &[u8], wide: usize, left: &[i16]) -> Option<Vec<u8>> {
    let mut from = Reader(data);
    let flags = from.u8()?;
    if !(1..4).contains(&flags) || wide > left.len() || wide == 0 {
        return None;
    }
    let mut widths = Reader(from.take(wide * 2)?);
    let mut out = Vec::with_capacity(left.len() * 4);
    for (glyph, left) in left.iter().enumerate() {
        let is_wide = glyph < wide;
        if is_wide {
            out.extend(widths.take(2)?);
        }
        let is_left_out = flags & if is_wide { 1 } else { 2 } != 0;
        let left = if is_left_out { *left } else { from.i16()? };
        out.extend(left.to_be_bytes());
    }
    Some(out)
}

/// `hmtx` without what the outlines say. `None` if they say something else.
fn short_widths(data: &[u8], wide: usize, left: &[i16]) -> Option<Vec<u8>> {
    if wide == 0 || wide > left.len() {
        return None;
    }
    let (first, second) = data.split_at_checked(wide * 4)?;
    let second = second.get(..(left.len() - wide) * 2)?;
    let mut widths = Vec::with_capacity(1 + wide * 2);
    widths.push(3);
    let mut is_same = [true; 2];
    for (pair, left) in first.as_chunks::<4>().0.iter().zip(left) {
        widths.extend(&pair[..2]);
        is_same[0] &= pair[2..] == left.to_be_bytes();
    }
    for (own, left) in second.as_chunks::<2>().0.iter().zip(&left[wide..]) {
        is_same[1] &= *own == left.to_be_bytes();
    }
    if !is_same[0] {
        widths[0] &= !1;
        let own = first.as_chunks::<4>().0.iter().map(|pair| &pair[2..]);
        own.for_each(|own| widths.extend(own));
    }
    if !is_same[1] {
        widths[0] &= !2;
        widths.extend(second);
    }
    (widths[0] != 0).then_some(widths)
}

/// Makes a WOFF2 file from the first font of a file as systems have it.
pub(crate) fn pack(font: &[u8]) -> Result<Vec<u8>, Wrong> {
    let mut tables = Tables::read(font, 0).ok_or(Wrong::Damaged)?;
    // It says who has made the file, and that isn't true any more.
    tables.list.retain(|(tag, _)| tag != b"DSIG");
    // Browsers don't know the old name of Apple's.
    if tables.flavor == u32::from_be_bytes(*b"true") {
        tables.flavor = TRUETYPE;
    }
    if let Some(head) = tables.get(b"head") {
        let mut head = head.to_vec();
        if let Some(flags) = head.get_mut(FLAGS) {
            *flags |= LOSSLESS;
        }
        if let Some(sum) = head.get_mut(8..12) {
            sum.fill(0);
        }
        tables.set(b"head", head);
    }
    // The sum in `head` is one of the plain file.
    let plain = tables.write();
    let mut tables = Tables::read(&plain, 0).ok_or(Wrong::Damaged)?;
    let outlines = streams_of(&tables);
    // The places come right after the outlines.
    tables
        .list
        .sort_by_key(|(tag, _)| if tag == b"loca" { *b"glyf" } else { *tag });
    let mut list = Vec::new();
    let mut all = Vec::new();
    for (tag, data) in &tables.list {
        let changed: Option<&[u8]> = match (tag, &outlines) {
            (b"glyf", Some((glyf, _))) => Some(glyf),
            (b"loca", Some(_)) => Some(&[]),
            (b"hmtx", Some((_, widths))) => widths.as_deref(),
            _ => None,
        };
        let number = KNOWN.iter().position(|known| *known == tag);
        let way = match (tag, changed) {
            (b"glyf" | b"loca", None) => 3,
            (b"hmtx", Some(_)) => 1,
            _ => 0,
        };
        list.push(number.unwrap_or(63) as u8 | way << 6);
        if number.is_none() {
            list.extend(tag);
        }
        put_long(data.len(), &mut list);
        if let Some(changed) = changed {
            put_long(changed.len(), &mut list);
        }
        all.extend_from_slice(changed.unwrap_or(data));
    }
    let packed = squeeze(&all);
    let len = (48 + list.len() + packed.len()).next_multiple_of(4);
    let mut out = Vec::with_capacity(len);
    out.extend(START);
    out.extend(tables.flavor.to_be_bytes());
    out.extend((len as u32).to_be_bytes());
    out.extend((tables.list.len() as u16).to_be_bytes());
    out.extend([0; 2]);
    out.extend((plain.len() as u32).to_be_bytes());
    out.extend((packed.len() as u32).to_be_bytes());
    // The version of the font, which nobody asks for, and no other data.
    out.extend([0; 24]);
    out.extend(list);
    out.extend(packed);
    out.resize(len, 0);
    Ok(out)
}

/// The outlines and the widths of a font as WOFF2 has them, if there are any and if they are right.
fn streams_of(tables: &Tables<'_>) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
    let is_long = u16_at(tables.get(b"head")?, PLACES_ARE_LONG)? != 0;
    let count = sfnt::glyphs(tables)?;
    let (glyf, loca) = (tables.get(b"glyf")?, tables.get(b"loca")?);
    let (glyf, left) = to_streams(glyf, loca, is_long, count)?;
    let widths = || {
        let count = u16_at(tables.get(b"hhea")?, WIDTHS)?;
        short_widths(tables.get(b"hmtx")?, count.into(), &left)
    };
    Some((glyf, widths()))
}

fn squeeze(data: &[u8]) -> Vec<u8> {
    let how = brotli::enc::BrotliEncoderParams {
        quality: 11,
        lgwin: 22,
        mode: brotli::enc::backward_references::BrotliEncoderMode::BROTLI_MODE_FONT,
        size_hint: data.len(),
        ..Default::default()
    };
    let mut out = Vec::new();
    // Neither reading from memory nor writing into it goes wrong.
    _ = brotli::BrotliCompress(&mut &data[..], &mut out, &how);
    out
}

#[cfg(test)]
mod tests {
    use mosaic_text::assets::{INTER, JETBRAINS_MONO};

    use super::*;

    /// A file with two fonts that share all tables but the names, as those with several languages do.
    fn collection() -> (Vec<u8>, Tables<'static>, Vec<u8>) {
        let font = Tables::read(JETBRAINS_MONO, 0).unwrap();
        let mut names = font.get(b"name").unwrap().to_vec();
        let at = names
            .windows(2)
            .rposition(|pair| pair == [0, b'M'])
            .unwrap();
        names[at + 1] = b'N';
        let (glyf, widths) = streams_of(&font).unwrap();
        let widths = widths.expect("the left ends are those of the outlines");
        let mut list = Vec::new();
        let mut all = Vec::new();
        let mut put = |tag: &Tag, data: &[u8], changed: Option<&[u8]>| {
            let is_outline = matches!(tag, b"glyf" | b"loca");
            list.push(63 | u8::from(!is_outline && changed.is_some()) << 6);
            list.extend(tag);
            put_long(data.len(), &mut list);
            if let Some(changed) = changed {
                put_long(changed.len(), &mut list);
            }
            all.extend_from_slice(changed.unwrap_or(data));
        };
        for (tag, data) in &font.list {
            let changed: Option<&[u8]> = match tag {
                b"glyf" => Some(&glyf),
                b"loca" => Some(&[]),
                b"hmtx" => Some(&widths),
                _ => None,
            };
            put(tag, data, changed);
        }
        put(b"name", &names, None);
        let count = font.list.len();
        let name = font
            .list
            .iter()
            .position(|(tag, _)| tag == b"name")
            .unwrap();
        list.extend([0, 1, 0, 0, 2]);
        for other in [name, count] {
            list.push(count as u8);
            list.extend(TRUETYPE.to_be_bytes());
            list.extend((0..count).map(|at| if at == name { other } else { at } as u8));
        }
        let packed = squeeze(&all);
        let mut out = START.to_vec();
        out.extend(COLLECTION.to_be_bytes());
        out.extend([0; 4]);
        out.extend((count as u16 + 1).to_be_bytes());
        out.extend([0; 6]);
        out.extend((packed.len() as u32).to_be_bytes());
        out.extend([0; 24]);
        out.extend(list);
        out.extend(packed);
        (out, font, names)
    }

    #[test]
    fn files_with_several_fonts() {
        let (file, font, names) = collection();
        let plain = unpack(&file).unwrap();
        assert!(plain.len() < JETBRAINS_MONO.len() + 10_000);
        for (index, name) in [(0, font.get(b"name").unwrap()), (1, &names)] {
            let one = Tables::read(&plain, index).unwrap();
            assert_eq!(one.get(b"name"), Some(name));
            assert_eq!(one.get(b"hmtx"), font.get(b"hmtx"));
            assert_eq!(streams_of(&one), streams_of(&font));
        }
        let data = mosaic_text::FontData::from(plain);
        assert_eq!(mosaic_text::faces(&data).unwrap().len(), 2);
    }

    #[test]
    fn long_numbers() {
        for number in [0, 1, 127, 128, 16_383, 16_384, u32::MAX as usize] {
            let mut out = Vec::new();
            put_long(number, &mut out);
            assert_eq!(long(&mut Reader(&out)), Some(number));
        }
        assert_eq!(long(&mut Reader(&[0x80, 1])), None);
        assert_eq!(long(&mut Reader(&[0xFF; 5])), None);
        assert_eq!(long(&mut Reader(&[0x90, 0x80, 0x80, 0x80, 0])), None);
    }

    /// What is compressed can't be damaged from outside, so this goes around the compression.
    #[test]
    fn damaged_outlines() {
        let mut state = 1_u64;
        let mut below = |limit: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % limit as u64) as usize
        };
        let font = Tables::read(JETBRAINS_MONO, 0).unwrap();
        let (streams, widths) = streams_of(&font).unwrap();
        let widths = widths.unwrap();
        for _ in 0..400 {
            let mut data = streams.clone();
            for _ in 0..1 + below(8) {
                let reach = [40, 3_000, data.len()][below(3)];
                data[below(reach)] = below(256) as u8;
            }
            data.truncate(data.len() - below(3) * below(data.len()) / 2);
            if let Some(made) = from_streams(&data) {
                let mut widths = widths.clone();
                widths[0] = below(4) as u8;
                full_widths(&widths, below(1_000), &made.left);
                let count = made.left.len();
                assert!(to_streams(&made.glyf, &made.loca, made.is_long, count).is_some());
            }
        }
    }

    #[test]
    fn little_that_says_that_it_is_much() {
        let packed = squeeze(&vec![0; 30 << 20]);
        assert!(packed.len() < 1_000);
        let mut file = START.to_vec();
        file.extend(TRUETYPE.to_be_bytes());
        file.extend([0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        file.extend((packed.len() as u32).to_be_bytes());
        file.extend([0; 24]);
        file.push(0);
        let with = |len: usize| {
            let mut file = file.clone();
            put_long(len, &mut file);
            file.extend(&packed);
            unpack(&file)
        };
        assert!(with(30 << 20).is_ok());
        assert!(matches!(with(1_000), Err(Wrong::Damaged)));
        assert!(matches!(with(100 << 20), Err(Wrong::Damaged)));
        assert!(matches!(with(3 << 30), Err(Wrong::TooLarge)));
    }

    #[test]
    fn a_file_from_elsewhere() {
        let file = include_bytes!("../../../assets/fonts/Inter.woff2");
        let ours = unpack(file).unwrap();
        let (ours, font) = (
            Tables::read(&ours, 0).unwrap(),
            Tables::read(INTER, 0).unwrap(),
        );
        assert_eq!(streams_of(&ours), streams_of(&font));
        assert_eq!(ours.get(b"hmtx"), font.get(b"hmtx"));
    }
}
