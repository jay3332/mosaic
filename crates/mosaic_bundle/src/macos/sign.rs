//! Signatures without an identity ("ad hoc"), without which programs don't start on Apple's own processors.

use crate::Arch;
use crate::hash::{sha1, sha256};
use crate::program::{u32_at, u64_at};
use crate::tree::{Node, Tree};
use crate::xml::{Dict, Plist};

const SEGMENT: u32 = 0x19;
const SIGNATURE: u32 = 0x1d;
/// The size of the pieces that have a hash each. Not the size of a page of memory.
const PAGE: usize = 4096;

/// The list of all files in `Contents` with their hashes, as Apple's `codesign` writes it. The program and `Info.plist` aren't in it: the
/// signature in the program covers them.
pub(crate) fn resources(tree: &Tree) -> Vec<u8> {
    let (mut old, mut new) = (Dict::new(), Dict::new());
    for (path, node) in &tree.0 {
        if let (Some(path), Node::File { data, .. }) = (path.strip_prefix("Contents/"), node) {
            old.set(path, Plist::Data(sha1(data).to_vec()));
            let hash = Plist::Data(sha256(data).to_vec());
            new.set(path, Dict::new().with("hash2", hash));
        }
    }
    let omit = |weight: i64| Dict::new().with("omit", true).with("weight", weight);
    let optional = |weight: i64| Dict::new().with("optional", true).with("weight", weight);
    let weight = |weight: i64| Dict::new().with("weight", weight);
    let nested = || Dict::new().with("nested", true).with("weight", 10);
    let rules = Dict::new()
        .with("^Resources/", true)
        .with("^Resources/.*\\.lproj/", optional(1000))
        .with("^Resources/.*\\.lproj/locversion.plist$", omit(1100))
        .with("^Resources/Base\\.lproj/", weight(1010))
        .with("^version.plist$", true);
    let rules2 = Dict::new()
        .with(".*\\.dSYM($|/)", weight(11))
        .with("^(.*/)?\\.DS_Store$", omit(2000))
        .with(
            "^(Frameworks|SharedFrameworks|PlugIns|Plug-ins|XPCServices|Helpers|MacOS|Library/(Automator|Spotlight|LoginItems))/",
            nested(),
        )
        .with("^.*", true)
        .with("^Info\\.plist$", omit(20))
        .with("^PkgInfo$", omit(20))
        .with("^Resources/", weight(20))
        .with("^Resources/.*\\.lproj/", optional(1000))
        .with("^Resources/.*\\.lproj/locversion.plist$", omit(1100))
        .with("^Resources/Base\\.lproj/", weight(1010))
        .with("^[^/]+$", nested())
        .with("^embedded\\.provisionprofile$", weight(20))
        .with("^version\\.plist$", weight(20));
    let all = Dict::new()
        .with("files", old)
        .with("files2", new)
        .with("rules", rules)
        .with("rules2", rules2);
    Plist::from(all).file()
}

fn put32(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put64(data: &mut [u8], at: usize, value: u64) {
    data[at..at + 8].copy_from_slice(&value.to_le_bytes());
}

/// Where the header has the line about the signature.
fn signature(program: &[u8]) -> Option<usize> {
    let mut at = 32;
    for _ in 0..u32_at(program, 16)? {
        if u32_at(program, at)? == SIGNATURE {
            return Some(at);
        }
        at = at.checked_add(u32_at(program, at + 4)? as usize)?;
    }
    None
}

/// Whether the signature says who has made the program. Linkers write one without that into programs for Apple's processors.
fn has_identity(signature: &[u8]) -> bool {
    let word = |at: usize| u32_at(signature, at).map(u32::swap_bytes);
    let flags = || {
        let entries = 0..word(8)?.min(16) as usize;
        let entry = entries
            .map(|i| 12 + i * 8)
            .find(|at| word(*at) == Some(0))?;
        word(word(entry + 4)? as usize + 12)
    };
    flags().is_some_and(|flags| flags & 2 == 0)
}

/// The program with a signature that also covers its `Info.plist` and the list of files. One without an identity that is there is replaced,
/// and one with an identity only when `is_signed_later`.
pub(crate) fn program(
    data: &[u8],
    id: &str,
    info: &[u8],
    resources: &[u8],
    is_signed_later: bool,
) -> Result<Vec<u8>, &'static str> {
    let place =
        signature(data).and_then(|at| Some((u32_at(data, at + 8)?, u32_at(data, at + 12)?)));
    if let Some((start, size)) = place {
        // It has to be the last thing in the file, and everything from there on is replaced.
        let old = data.get(start as usize..).unwrap_or_default();
        if old.len() > size as usize {
            return Err("has data behind its signature, which would be lost");
        }
        if has_identity(old) && !is_signed_later {
            return Err(
                "is signed by somebody, and in a package it needs another signature. Name the certificate in MOSAIC_MACOS_IDENTITY, or `-` for \
             none",
            );
        }
    }
    signed(data, id, info, resources)
        .ok_or("has no room for a signature. Link it with `-headerpad 0x100`")
}

/// `None` when there is no room in the header for a line about the signature, or the program is damaged.
fn signed(data: &[u8], id: &str, info: &[u8], resources: &[u8]) -> Option<Vec<u8>> {
    let mut data = data.to_vec();
    let commands = u32_at(&data, 16)?;
    let end = 32 + u32_at(&data, 20)? as usize;
    let (mut at, mut link, mut signature) = (32, None, None);
    let mut code = (0, 0);
    let mut first = data.len();
    for _ in 0..commands {
        match u32_at(&data, at)? {
            SEGMENT => {
                let name = data.get(at + 8..at + 24)?;
                if name.starts_with(b"__LINKEDIT\0") {
                    link = Some(at);
                } else if name.starts_with(b"__TEXT\0") {
                    code = (u64_at(&data, at + 40)?, u64_at(&data, at + 48)?);
                }
                for section in 0..u32_at(&data, at + 64)? as usize {
                    let start = u32_at(&data, at + 72 + section * 80 + 48)? as usize;
                    if start > 0 {
                        first = first.min(start);
                    }
                }
            }
            SIGNATURE => signature = Some(at),
            _ => {}
        }
        at = at.checked_add(u32_at(&data, at + 4)? as usize)?;
    }
    let link = link?;
    let command = match signature {
        Some(at) => {
            data.truncate(u32_at(&data, at + 8)? as usize);
            at
        }
        None => {
            if end + 16 > first {
                return None;
            }
            put32(&mut data, 16, commands + 1);
            put32(&mut data, 20, (end - 32 + 16) as u32);
            put32(&mut data, end, SIGNATURE);
            put32(&mut data, end + 4, 16);
            end
        }
    };
    data.resize(data.len().next_multiple_of(16), 0);
    let start = data.len();

    // Everything has a fixed size once the number of pages is known, so the header can be finished before it is hashed.
    let pages = start.div_ceil(PAGE);
    let hashes = 88 + id.len() + 1 + 3 * 32;
    let directory = hashes + pages * 32;
    // Three entries, the requirements, and the place where the signature of an identity would be.
    let size = 12 + 3 * 8 + directory + 12 + 8;
    let room = size.next_multiple_of(16);
    put32(&mut data, command + 8, start as u32);
    put32(&mut data, command + 12, room as u32);
    let link_size = ((start + room) as u64).checked_sub(u64_at(&data, link + 40)?)?;
    put64(&mut data, link + 48, link_size);
    put64(&mut data, link + 32, link_size.next_multiple_of(0x4000));

    let mut requirements = Vec::new();
    for v in [0xfade_0c01u32, 12, 0] {
        requirements.extend(v.to_be_bytes());
    }
    let mut out = Vec::with_capacity(room);
    let mut word = |v: u32| out.extend(v.to_be_bytes());
    word(0xfade_0cc0);
    word(size as u32);
    word(3);
    let first = 12 + 3 * 8;
    for (kind, offset) in [
        (0, first),
        (2, first + directory),
        (0x10000, first + directory + 12),
    ] {
        word(kind);
        word(offset as u32);
    }
    word(0xfade_0c02);
    word(directory as u32);
    // The version of the format, and the flag for "ad hoc".
    word(0x20400);
    word(2);
    word(hashes as u32);
    word(88);
    word(3);
    word(pages as u32);
    word(start as u32);
    // Hashes have 32 bytes, are SHA-256, and are of 2^12 bytes each.
    out.extend([32, 2, 0, 12]);
    out.extend([0; 24]);
    out.extend(code.0.to_be_bytes());
    out.extend(code.1.to_be_bytes());
    // This is a main program.
    out.extend(1u64.to_be_bytes());
    out.extend(id.as_bytes());
    out.push(0);
    for special in [resources, &requirements, info] {
        out.extend(sha256(special));
    }
    data.chunks(PAGE).for_each(|page| out.extend(sha256(page)));
    out.extend(requirements);
    out.extend(0xfade_0b01u32.to_be_bytes());
    out.extend(8u32.to_be_bytes());
    debug_assert_eq!(out.len(), size);
    out.resize(room, 0);
    data.extend(out);
    Some(data)
}

/// Programs for several processors in one file.
pub(crate) fn universal(mut programs: Vec<(Arch, Vec<u8>)>) -> Vec<u8> {
    if programs.len() == 1 {
        return programs.remove(0).1;
    }
    let mut out = Vec::new();
    let mut word = |v: u32| out.extend(v.to_be_bytes());
    word(0xcafe_babe);
    word(programs.len() as u32);
    let mut at = 0x4000;
    for (arch, data) in &programs {
        let (kind, variant) = match arch {
            Arch::Arm64 => (0x0100_000c, 0),
            _ => (0x0100_0007, 3),
        };
        [kind, variant, at as u32, data.len() as u32, 14]
            .into_iter()
            .for_each(&mut word);
        at = (at + data.len()).next_multiple_of(0x4000);
    }
    for (_, data) in programs {
        out.resize(out.len().next_multiple_of(0x4000), 0);
        out.extend(data);
    }
    out
}
