//! ZIP files, with what Android wants from them, and compression for the other formats.

use crate::hash::crc32;
use miniz_oxide::deflate::{compress_to_vec, compress_to_vec_zlib};
use std::collections::HashSet;

/// The best compression that the library has below the one that tries everything.
const LEVEL: u8 = 9;

pub(crate) fn deflate(data: &[u8]) -> Vec<u8> {
    compress_to_vec(data, LEVEL)
}

/// Packs bytes as zlib does.
pub fn zlib(data: &[u8]) -> Vec<u8> {
    compress_to_vec_zlib(data, LEVEL)
}

pub(crate) fn gzip(data: &[u8]) -> Vec<u8> {
    // No name and no time.
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 2, 255];
    out.extend(deflate(data));
    out.extend(crc32(data).to_le_bytes());
    out.extend((data.len() as u32).to_le_bytes());
    out
}

/// How a file is put into a ZIP file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Pack {
    /// Smaller, if that helps. If not, it begins at a multiple of 4, as Android wants it for everything that isn't packed.
    Small,
    /// As it is, beginning at a multiple of this, so that it can be used without unpacking.
    Aligned(u16),
}

/// The three parts of a finished ZIP file. A signature for Android goes between the first two.
pub(crate) struct Zip {
    pub files: Vec<u8>,
    pub directory: Vec<u8>,
    names: HashSet<String>,
    /// How many files are in it.
    count: usize,
}

impl Zip {
    pub fn new() -> Zip {
        Zip {
            files: Vec::new(),
            directory: Vec::new(),
            names: HashSet::new(),
            count: 0,
        }
    }

    pub fn add(&mut self, name: &str, data: &[u8], pack: Pack) {
        let packed = match pack {
            Pack::Small => Some(deflate(data)).filter(|p| p.len() < data.len()),
            Pack::Aligned(_) => None,
        };
        let method = if packed.is_some() { 8u16 } else { 0 };
        let content = packed.as_deref().unwrap_or(data);
        let start = self.files.len();
        // The field that Android's own tools use for this: its size, the alignment, and zeros.
        let align = match pack {
            Pack::Aligned(to) => Some(to),
            Pack::Small => packed.is_none().then_some(4),
        };
        let extra = match align {
            Some(to) => {
                let end = start + 30 + name.len() + 6;
                let fill = end.next_multiple_of(to.into()) - end;
                let mut extra = 0xd935u16.to_le_bytes().to_vec();
                extra.extend((fill as u16 + 2).to_le_bytes());
                extra.extend(to.to_le_bytes());
                extra.resize(6 + fill, 0);
                extra
            }
            None => Vec::new(),
        };
        let mut common = Vec::with_capacity(26);
        // Version 2.0, names in UTF-8, the first day of 1980, which is the earliest that there is.
        for v in [20, 0x800, method, 0, 0x21] {
            common.extend(v.to_le_bytes());
        }
        common.extend(crc32(data).to_le_bytes());
        common.extend((content.len() as u32).to_le_bytes());
        common.extend((data.len() as u32).to_le_bytes());
        common.extend((name.len() as u16).to_le_bytes());

        self.files.extend(b"PK\x03\x04");
        self.files.extend(&common);
        self.files.extend((extra.len() as u16).to_le_bytes());
        self.files.extend(name.as_bytes());
        self.files.extend(extra);
        self.files.extend(content);

        self.directory.extend(b"PK\x01\x02\x14\x00");
        self.directory.extend(common);
        // No field, no comment, disk 0, no attributes.
        self.directory.extend([0; 12]);
        self.directory.extend((start as u32).to_le_bytes());
        self.directory.extend(name.as_bytes());
        self.names.insert(name.to_owned());
        self.count += 1;
    }

    /// The record at the end, for a directory that begins at `start`.
    pub fn end(&self, start: usize) -> Vec<u8> {
        let mut end = b"PK\x05\x06\0\0\0\0".to_vec();
        end.extend((self.count as u16).to_le_bytes());
        end.extend((self.count as u16).to_le_bytes());
        end.extend((self.directory.len() as u32).to_le_bytes());
        end.extend((start as u32).to_le_bytes());
        end.extend([0, 0]);
        end
    }

    /// Whether the format allows so many files, without its newer form for more, and each has a name of its own.
    pub fn is_good(&self) -> bool {
        self.count < 0xffff && self.names.len() == self.count
    }

    /// `None` when it isn't good, or is larger than the format allows.
    pub fn finish(self) -> Option<Vec<u8>> {
        if !self.is_good() {
            return None;
        }
        let end = self.end(self.files.len());
        let mut out = self.files;
        out.extend(self.directory);
        out.extend(end);
        (out.len() < u32::MAX as usize).then_some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use miniz_oxide::inflate::decompress_to_vec;

    #[test]
    fn too_many_files_and_repeated_names_are_noticed() {
        let mut zip = Zip::new();
        for i in 0..65_534 {
            zip.add(&i.to_string(), b"", Pack::Small);
        }
        assert!(zip.is_good());
        zip.add("one more", b"", Pack::Small);
        assert!(!zip.is_good() && zip.finish().is_none());
        let mut zip = Zip::new();
        zip.add("a", b"", Pack::Small);
        zip.add("a", b"", Pack::Small);
        assert!(zip.finish().is_none());
    }

    #[test]
    fn files_begin_where_they_should() {
        let mut zip = Zip::new();
        let long = vec![7u8; 5000];
        zip.add("a.txt", &long, Pack::Small);
        zip.add("lib/x.so", &long, Pack::Aligned(16384));
        zip.add("resources.arsc", b"abc", Pack::Aligned(4));
        // Neither gets smaller.
        zip.add("odd", b"xyz", Pack::Small);
        zip.add("empty", b"", Pack::Small);
        let starts: Vec<usize> = zip
            .files
            .windows(4)
            .enumerate()
            .filter(|(_, w)| *w == b"PK\x03\x04")
            .map(|(i, _)| i)
            .collect();
        assert_eq!(starts.len(), 5);
        let content = |i: usize| {
            let half =
                |at: usize| usize::from(zip.files[at]) + usize::from(zip.files[at + 1]) * 256;
            starts[i] + 30 + half(starts[i] + 26) + half(starts[i] + 28)
        };
        assert_eq!(content(1), 16384);
        for i in [2, 3, 4] {
            assert_eq!(content(i) % 4, 0);
        }
        assert_eq!(&zip.files[content(2)..][..3], b"abc");
        assert_eq!(&zip.files[content(3)..][..3], b"xyz");
        assert_eq!(content(0), starts[0] + 30 + "a.txt".len());
        let packed = &zip.files[content(0)..starts[1]];
        assert_eq!(decompress_to_vec(packed).unwrap(), long);
        let file = zip.finish().unwrap();
        assert_eq!(&file[file.len() - 22..][..4], b"PK\x05\x06");
    }
}
