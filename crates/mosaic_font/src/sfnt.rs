//! Files of fonts as systems have them: a list of tables, and the tables.

use std::borrow::Cow;

use crate::bytes::{Reader, Tag, u16_at, u32_at};

/// The start of a font with outlines of TrueType.
pub(crate) const TRUETYPE: u32 = 0x0001_0000;

/// The start of a file with several fonts.
pub(crate) const COLLECTION: u32 = u32::from_be_bytes(*b"ttcf");

/// Most fonts in a file that count.
const MOST_FONTS: usize = 256;

/// Most tables of a font. There are about 60 kinds.
const MOST_TABLES: u16 = 255;

/// The tables of one font.
#[derive(Clone)]
pub(crate) struct Tables<'a> {
    pub flavor: u32,
    pub list: Vec<(Tag, Cow<'a, [u8]>)>,
}

impl<'a> Tables<'a> {
    /// Of the font that is at `index` of a file.
    pub fn read(file: &'a [u8], index: u32) -> Option<Self> {
        let start = *starts(file)?.get(index as usize)?;
        let mut head = Reader(file.get(start..)?);
        let flavor = head.u32()?;
        let count = head.u16().filter(|count| *count <= MOST_TABLES)?;
        head.take(6)?;
        let mut list: Vec<(Tag, Cow<'a, [u8]>)> = Vec::new();
        for _ in 0..count {
            let tag = head.tag()?;
            head.u32()?;
            let (at, len) = (head.size()?, head.size()?);
            let data = file.get(at..at.checked_add(len)?)?;
            // The first of a name is the one that counts.
            if !list.iter().any(|(known, _)| *known == tag) {
                list.push((tag, data.into()));
            }
        }
        (!list.is_empty()).then_some(Self { flavor, list })
    }

    pub fn get(&self, tag: &Tag) -> Option<&[u8]> {
        let (_, data) = self.list.iter().find(|(known, _)| known == tag)?;
        Some(data)
    }

    pub fn set(&mut self, tag: &Tag, data: Vec<u8>) {
        match self.list.iter_mut().find(|(known, _)| known == tag) {
            Some((_, old)) => *old = data.into(),
            None => self.list.push((*tag, data.into())),
        }
    }

    /// A file with this font.
    pub fn write(&self) -> Vec<u8> {
        let tables: Vec<(Tag, &[u8])> = self.list.iter().map(|(t, d)| (*t, &**d)).collect();
        let mut out = write(&[(self.flavor, (0..tables.len()).collect())], &tables);
        // The sum of everything is a number that every font has.
        let (records, _) = out[12..].as_chunks::<16>();
        let mut records = records.iter().take(tables.len());
        let head = records.find(|record| &record[..4] == b"head");
        let head = head
            .and_then(|record| u32_at(record, 8))
            .map(|at| at as usize);
        if let Some(at) = head
            && out.get(at..at + 12).is_some()
        {
            let sum = 0xB1B0_AFBA_u32.wrapping_sub(checksum(&out));
            out[at + 8..at + 12].copy_from_slice(&sum.to_be_bytes());
        }
        out
    }
}

/// Where the fonts of a file start. `None` if it is no font.
pub(crate) fn starts(file: &[u8]) -> Option<Vec<usize>> {
    let mut head = Reader(file);
    let kind = head.u32()?;
    if kind == COLLECTION {
        head.u32()?;
        let count = head.size()?.min(MOST_FONTS);
        return (0..count).map(|_| head.size()).collect();
    }
    let is_font = matches!(&kind.to_be_bytes(), b"\0\x01\0\0" | b"OTTO" | b"true");
    is_font.then(|| vec![0])
}

/// Sums up all numbers, with zeros after the end.
fn checksum(data: &[u8]) -> u32 {
    let (whole, rest) = data.as_chunks::<4>();
    let mut last = [0; 4];
    last[..rest.len()].copy_from_slice(rest);
    let sum = |sum: u32, part: &[u8; 4]| sum.wrapping_add(u32::from_be_bytes(*part));
    sum(whole.iter().fold(0, sum), &last)
}

/// Writes a file with one or more fonts. Each has a kind, and the numbers of its tables. Those that several have are there once.
pub(crate) fn write(fonts: &[(u32, Vec<usize>)], tables: &[(Tag, &[u8])]) -> Vec<u8> {
    let is_collection = fonts.len() > 1;
    let heads = if is_collection {
        12 + 4 * fonts.len()
    } else {
        0
    };
    let lists: usize = fonts.iter().map(|(_, all)| 12 + 16 * all.len()).sum();
    let mut at = heads + lists;
    let mut places = Vec::new();
    for (tag, data) in tables {
        // The sum in `head` counts as zero.
        let own = if tag == b"head" {
            u32_at(data, 8)
        } else {
            None
        };
        places.push((checksum(data).wrapping_sub(own.unwrap_or(0)), at));
        at += data.len().next_multiple_of(4);
    }
    let mut out = Vec::with_capacity(at);
    if is_collection {
        out.extend(COLLECTION.to_be_bytes());
        out.extend(0x0001_0000_u32.to_be_bytes());
        out.extend((fonts.len() as u32).to_be_bytes());
        let mut start = heads;
        for (_, all) in fonts {
            out.extend((start as u32).to_be_bytes());
            start += 12 + 16 * all.len();
        }
    }
    for (flavor, all) in fonts {
        let mut all = all.clone();
        all.sort_by_key(|at| tables[*at].0);
        let count = all.len() as u16;
        let power = count.max(1).ilog2() as u16;
        let range = 16 << power;
        out.extend(flavor.to_be_bytes());
        for number in [count, range, power, count * 16 - range] {
            out.extend(number.to_be_bytes());
        }
        for number in all {
            let (tag, data) = tables[number];
            let (sum, at) = places[number];
            out.extend(tag);
            for number in [sum, at as u32, data.len() as u32] {
                out.extend(number.to_be_bytes());
            }
        }
    }
    for (tag, data) in tables {
        let start = out.len();
        out.extend(*data);
        out.resize(start + data.len().next_multiple_of(4), 0);
        if tag == b"head" && data.len() >= 12 {
            out[start + 8..start + 12].fill(0);
        }
    }
    out
}

/// How many glyphs a font has.
pub(crate) fn glyphs(tables: &Tables<'_>) -> Option<usize> {
    u16_at(tables.get(b"maxp")?, 4).map(usize::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_is_written_as_it_was_read() {
        let data = mosaic_text::assets::JETBRAINS_MONO;
        let tables = Tables::read(data, 0).unwrap();
        let again = tables.write();
        assert_eq!(checksum(&again), 0xB1B0_AFBA);
        let other = Tables::read(&again, 0).unwrap();
        assert_eq!(tables.list.len(), other.list.len());
        for (tag, data) in &tables.list {
            let new = other.get(tag).unwrap();
            if tag == b"head" {
                assert_eq!((&data[..8], &data[12..]), (&new[..8], &new[12..]));
            } else {
                assert_eq!(&**data, new);
            }
        }
    }

    #[test]
    fn what_is_no_font() {
        for data in [
            &b""[..],
            b"wOF2",
            b"<!DOCTYPE html>",
            b"ttcf\0\x01\0\0\0\0\0\x05",
        ] {
            assert!(Tables::read(data, 0).is_none());
        }
    }
}
