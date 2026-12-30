//! The files of a version as one file, `charts/2.1.0.tar.gz`, as a list that is served over `https` has them.
//!
//! The same files always give the same bytes: they come in the order of their paths, without folders, times and owners. Reading takes
//! nothing else than that. An archive can come from anybody, and links, paths that lead elsewhere and everything that other programs put
//! into one are of no use for a version.

use std::ops::Range;
use std::path::Path;
use std::{fs, io, str};

use miniz_oxide::deflate::compress_to_vec;
use miniz_oxide::inflate::{TINFLStatus, decompress_to_vec_with_limit};

use super::Problem;
use super::git::{HashList, Writer};
use super::store::files_in;
use super::tree::{LONGEST_PATH, MOST_BYTES, MOST_FILES, Tree};

const BLOCK: usize = 512;
/// The most bytes of one, packed or not: a file needs two blocks more for a long path, one for its head, and a part of one at its end.
pub(crate) const MOST: u64 = MOST_BYTES + (MOST_FILES as u64 * 4 + 2) * BLOCK as u64;
/// What says that it is packed with `gzip`, without a name or anything else that could be there.
const START: [u8; 4] = [0x1f, 0x8b, 8, 0];
/// The checksum and the size behind the packed data.
const END: usize = 8;
/// The best compression below the one that tries everything.
const LEVEL: u8 = 9;

/// Packs all files of a folder.
pub(crate) fn pack(folder: &Path) -> io::Result<Vec<u8>> {
    let mut tar = Vec::new();
    for (path, place) in files_in(folder)? {
        add(&mut tar, &path, b'0', &fs::read(place)?);
    }
    Ok(finish(tar))
}

/// Ends an archive and packs it.
pub(crate) fn finish(mut tar: Vec<u8>) -> Vec<u8> {
    tar.resize(tar.len() + 2 * BLOCK, 0);
    gzip(&tar)
}

pub(crate) fn gzip(data: &[u8]) -> Vec<u8> {
    // No time, the best compression, and no system.
    let mut out = [&START[..], &[0, 0, 0, 0, 2, 255]].concat();
    out.extend(compress_to_vec(data, LEVEL));
    out.extend(crc32(data).to_le_bytes());
    out.extend((data.len() as u32).to_le_bytes());
    out
}

/// Adds a file, in the form of POSIX with GNU's way to write a long path.
pub(crate) fn add(tar: &mut Vec<u8>, path: &str, kind: u8, content: &[u8]) {
    if path.len() >= 100 {
        add(
            tar,
            "././@LongLink",
            b'L',
            &[path.as_bytes(), &[0]].concat(),
        );
    }
    let mut head = [0u8; BLOCK];
    let mut put = |at: usize, text: &[u8]| head[at..at + text.len()].copy_from_slice(text);
    put(0, &path.as_bytes()[..path.len().min(99)]);
    put(100, b"0000644\0");
    put(108, b"0000000\0");
    put(116, b"0000000\0");
    put(124, format!("{:011o}\0", content.len()).as_bytes());
    put(136, b"00000000000\0");
    put(156, &[kind]);
    put(257, b"ustar  \0");
    let sum = format!("{:06o}\0 ", checksum(&head));
    head[148..156].copy_from_slice(sum.as_bytes());
    tar.extend(head);
    tar.extend(content);
    tar.resize(tar.len().next_multiple_of(BLOCK), 0);
}

/// The sum of the bytes of a head, with spaces in the place of the sum.
fn checksum(head: &[u8]) -> u32 {
    let bytes = head.iter().enumerate();
    bytes
        .map(|(at, byte)| match at {
            148..156 => 32,
            _ => u32::from(*byte),
        })
        .sum()
}

/// What is in an archive. All of it can be a version.
pub(crate) struct Archive {
    tar: Vec<u8>,
    files: Vec<(String, Range<usize>)>,
    /// See [`Tree::size`].
    pub size: u64,
}

impl Archive {
    /// Unpacks an archive, or says why it can't be used.
    pub fn read(packed: &[u8]) -> Result<Self, String> {
        Self::within(packed, MOST)
    }

    /// The same with a limit for what is unpacked.
    pub(crate) fn within(packed: &[u8], most: u64) -> Result<Self, String> {
        let damaged = || "its archive is damaged".to_owned();
        let is_ours = packed.starts_with(&START) && packed.len() > 10 + END;
        if !is_ours {
            return Err("its archive isn't a `.tar.gz`, or only the start of one".into());
        }
        let (packed, end) = packed.split_at(packed.len() - END);
        // A few bytes can stand for billions.
        let tar = decompress_to_vec_with_limit(&packed[10..], most as usize);
        let tar = tar.map_err(|error| match error.status {
            TINFLStatus::HasMoreOutput => {
                format!("its files have more than {} MB", MOST_BYTES >> 20)
            }
            _ => damaged(),
        })?;
        let sums = [crc32(&tar).to_le_bytes(), (tar.len() as u32).to_le_bytes()].concat();
        if sums != end {
            return Err(damaged());
        }
        let (files, size) = files(&tar)?;
        Ok(Self { tar, files, size })
    }

    /// Writes the files into a new folder, and gives the hash of all of them.
    pub fn write(&self, folder: &Path) -> Result<String, Problem> {
        let mut writer = Writer::new(folder)?;
        for (path, content) in &self.files {
            writer.add(path, &self.tar[content.clone()])?;
        }
        Ok(writer.hash())
    }

    /// The hash of the files, without writing them.
    pub fn hash(&self) -> String {
        let mut list = HashList::default();
        for (path, content) in &self.files {
            list.add(path, &self.tar[content.clone()]);
        }
        list.hash()
    }
}

/// The files of an archive by their paths, each with the place of its content.
type Places = Vec<(String, Range<usize>)>;

/// Finds the files with their contents, and what they need on a disk.
fn files(tar: &[u8]) -> Result<(Places, u64), String> {
    let damaged = || "its archive is damaged".to_owned();
    let (mut files, mut tree) = (Vec::new(), Tree::default());
    let mut long = None;
    let mut at = 0;
    loop {
        let head = tar.get(at..at + BLOCK).ok_or_else(damaged)?;
        at += BLOCK;
        if head.iter().all(|byte| *byte == 0) {
            break;
        }
        // Behind the names of owners, other programs put the start of a long path.
        let is_good = number(&head[148..156]) == Some(checksum(head) as usize)
            && head[345..].iter().all(|byte| *byte == 0);
        let size = number(&head[124..136]).filter(|size| is_good && *size <= tar.len());
        let size = size.ok_or_else(damaged)?;
        let content = at..at + size;
        let bytes = tar.get(content.clone()).ok_or_else(damaged)?;
        at = content.end.next_multiple_of(BLOCK);
        match head[156] {
            b'0' => {
                let path = match long.take() {
                    Some(path) => path,
                    None => text(&head[..100])?,
                };
                tree.add_packed(&path, size as u64)?;
                if files.last().is_some_and(|(last, _)| *last >= path) {
                    return Err(
                        "the files in its archive aren't in the order of their paths".into(),
                    );
                }
                files.push((path, content));
            }
            b'L' if long.is_none() && size <= LONGEST_PATH + 1 => long = Some(text(bytes)?),
            b'L' => return Err(damaged()),
            b'1' | b'2' => return Err("its archive has a link".into()),
            _ => return Err("its archive has something that isn't a file".into()),
        }
    }
    let is_over = tar[at..].iter().all(|byte| *byte == 0);
    if long.is_some() || !is_over {
        return Err(damaged());
    }
    Ok((files, tree.size()))
}

/// A number with octal digits.
fn number(field: &[u8]) -> Option<usize> {
    let text = str::from_utf8(field).ok()?;
    usize::from_str_radix(text.trim_matches(['\0', ' ']), 8).ok()
}

/// A path, which has zeros behind it.
fn text(field: &[u8]) -> Result<String, String> {
    let end = field.iter().position(|byte| *byte == 0);
    let text = str::from_utf8(&field[..end.unwrap_or(field.len())]);
    let text = text.map_err(|_| "the name of a file in its archive isn't Unicode")?;
    Ok(text.to_owned())
}

/// The checksum of `gzip`.
fn crc32(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut at = 0;
        while at < 256 {
            let (mut value, mut bit) = (at as u32, 0);
            while bit < 8 {
                value = (value >> 1) ^ (0xedb8_8320 * (value & 1));
                bit += 1;
            }
            table[at] = value;
            at += 1;
        }
        table
    };
    let step = |crc: u32, byte: &u8| TABLE[usize::from(crc as u8 ^ byte)] ^ crc >> 8;
    !data.iter().fold(!0, step)
}
