//! SquashFS 4.0, a compressed file system that is only read. An AppImage is one behind a program that mounts it.

use crate::tree::{Node, Tree};
use crate::zip::zlib;
use std::collections::BTreeMap;

const BLOCK: usize = 128 * 1024;
const META: usize = 8192;
const NONE: u64 = u64::MAX;

/// A table in compressed pieces. Places in it are the start of a piece in the file and an offset in its content.
#[derive(Default)]
struct Meta {
    out: Vec<u8>,
    piece: Vec<u8>,
}

impl Meta {
    fn place(&self) -> (u32, u16) {
        (self.out.len() as u32, self.piece.len() as u16)
    }

    fn write(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            let n = data.len().min(META - self.piece.len());
            self.piece.extend(&data[..n]);
            data = &data[n..];
            if self.piece.len() == META {
                self.flush();
            }
        }
    }

    fn flush(&mut self) {
        if self.piece.is_empty() {
            return;
        }
        let packed = zlib(&self.piece);
        let (size, data) = match packed.len() < self.piece.len() {
            true => (packed.len() as u16, &packed),
            false => (self.piece.len() as u16 | 0x8000, &self.piece),
        };
        self.out.extend(size.to_le_bytes());
        self.out.extend(data);
        self.piece.clear();
    }

    fn finish(mut self) -> Vec<u8> {
        self.flush();
        self.out
    }
}

/// What a folder knows of something in it.
struct Child {
    name: String,
    /// 1 for a folder, 2 for a file, 3 for a link.
    kind: u16,
    number: u32,
    place: (u32, u16),
}

struct Writer {
    time: u32,
    inodes: Meta,
    folders: Meta,
}

impl Writer {
    fn inode(&mut self, kind: u16, mode: u16, number: u32, rest: &[u8]) -> (u32, u16) {
        let place = self.inodes.place();
        // The owner and the group are the first in the list of owners.
        for v in [kind, mode, 0, 0] {
            self.inodes.write(&v.to_le_bytes());
        }
        self.inodes.write(&self.time.to_le_bytes());
        self.inodes.write(&number.to_le_bytes());
        self.inodes.write(rest);
        place
    }

    fn folder(&mut self, mut children: Vec<Child>, number: u32, parent: u32) -> (u32, u16) {
        children.sort_by(|a, b| a.name.cmp(&b.name));
        let start = self.folders.place();
        let mut size = 0;
        let mut rest = &children[..];
        while let Some(first) = rest.first() {
            // Entries behind one header are in the same piece of the table of inodes, and their numbers aren't far from each other.
            let fits = |c: &&Child| {
                c.place.0 == first.place.0
                    && i16::try_from(i64::from(c.number) - i64::from(first.number)).is_ok()
            };
            let count = rest.iter().take(256).take_while(fits).count();
            for v in [count as u32 - 1, first.place.0, first.number] {
                self.folders.write(&v.to_le_bytes());
            }
            size += 12;
            for c in &rest[..count] {
                let distance = (i64::from(c.number) - i64::from(first.number)) as i16;
                for v in [c.place.1, distance as u16, c.kind, c.name.len() as u16 - 1] {
                    self.folders.write(&v.to_le_bytes());
                }
                self.folders.write(c.name.as_bytes());
                size += 8 + c.name.len();
            }
            rest = &rest[count..];
        }
        let links = 2 + children.iter().filter(|c| c.kind == 1).count() as u32;
        let mut inode = Vec::new();
        // Three more, for the entries `.` and `..` that aren't there.
        let size = size as u32 + 3;
        if let Ok(size) = u16::try_from(size) {
            inode.extend(start.0.to_le_bytes());
            inode.extend(links.to_le_bytes());
            inode.extend(size.to_le_bytes());
            inode.extend(start.1.to_le_bytes());
            inode.extend(parent.to_le_bytes());
            return self.inode(1, 0o755, number, &inode);
        }
        // The other form, for large ones, without an index and without further attributes.
        for v in [
            links,
            size,
            start.0,
            parent,
            u32::from(start.1) << 16,
            NONE as u32,
        ] {
            inode.extend(v.to_le_bytes());
        }
        self.inode(8, 0o755, number, &inode)
    }
}

/// The file system with everything in the tree. `None` when that is too much for it.
pub(crate) fn image(tree: &Tree, time: u32) -> Option<Vec<u8>> {
    let mut out = vec![0; 96];
    let mut writer = Writer {
        time,
        inodes: Meta::default(),
        folders: Meta::default(),
    };
    let split = |path: &str| -> (String, String) {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        (folder.to_owned(), name.to_owned())
    };
    let folders = tree.folders();
    let mut children: BTreeMap<String, Vec<Child>> = BTreeMap::new();
    let mut number = 0;
    for (path, node) in &tree.0 {
        number += 1;
        let (kind, place) = match node {
            Node::File { data, is_program } => {
                let start = u32::try_from(out.len()).ok()?;
                let mut sizes = Vec::new();
                for block in data.chunks(BLOCK) {
                    let packed = zlib(block);
                    if packed.len() < block.len() {
                        sizes.extend((packed.len() as u32).to_le_bytes());
                        out.extend(packed);
                    } else {
                        sizes.extend((block.len() as u32 | 1 << 24).to_le_bytes());
                        out.extend(block);
                    }
                }
                let mut inode = Vec::new();
                // The end isn't in a block that several files share.
                for v in [start, u32::MAX, 0, u32::try_from(data.len()).ok()?] {
                    inode.extend(v.to_le_bytes());
                }
                inode.extend(sizes);
                let mode = if *is_program { 0o755 } else { 0o644 };
                (2, writer.inode(2, mode, number, &inode))
            }
            Node::Link(to) => {
                let mut inode = 1u32.to_le_bytes().to_vec();
                inode.extend((to.len() as u32).to_le_bytes());
                inode.extend(to.as_bytes());
                (3, writer.inode(3, 0o777, number, &inode))
            }
        };
        let (folder, name) = split(path);
        children.entry(folder).or_default().push(Child {
            name,
            kind,
            number,
            place,
        });
    }
    // What is in a folder comes before it. The root is the last, and folders have to know the number of the one that they are in.
    let last = number + folders.len() as u32 + 1;
    let numbers: BTreeMap<&str, u32> = folders
        .iter()
        .rev()
        .enumerate()
        .map(|(i, f)| (f.as_str(), number + 1 + i as u32))
        .chain([("", last)])
        .collect();
    for path in folders.iter().rev() {
        let (parent, name) = split(path);
        let number = numbers[path.as_str()];
        let inside = children.remove(path).unwrap_or_default();
        let place = writer.folder(inside, number, numbers[parent.as_str()]);
        children.entry(parent).or_default().push(Child {
            name,
            kind: 1,
            number,
            place,
        });
    }
    let root = writer.folder(children.remove("").unwrap_or_default(), last, last + 1);

    let inodes = out.len() as u64;
    out.extend(writer.inodes.finish());
    let directories = out.len() as u64;
    out.extend(writer.folders.finish());
    // One owner: root. The table of owners is found through a list of its pieces.
    let owners = out.len() as u64;
    let mut table = Meta::default();
    table.write(&0u32.to_le_bytes());
    out.extend(table.finish());
    let list = out.len() as u64;
    out.extend(owners.to_le_bytes());

    let size = out.len() as u64;
    let mut head = b"hsqs".to_vec();
    for v in [last, time, BLOCK as u32, 0] {
        head.extend(v.to_le_bytes());
    }
    // zlib, blocks of 2^17, neither shared ends nor further attributes, one owner, version 4.0.
    for v in [1u16, 17, 0x0210, 1, 4, 0] {
        head.extend(v.to_le_bytes());
    }
    let root = u64::from(root.0) << 16 | u64::from(root.1);
    for v in [root, size, list, NONE, inodes, directories, NONE, NONE] {
        head.extend(v.to_le_bytes());
    }
    out[..96].copy_from_slice(&head);
    out.resize(out.len().next_multiple_of(4096), 0);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_folders_have_another_form() {
        let kind = |size: usize| {
            let mut writer = Writer {
                time: 0,
                inodes: Meta::default(),
                folders: Meta::default(),
            };
            // Each entry takes 8 bytes and its name, and there is a header of 12 for every 256.
            let letters = size - 3 - 2 * 12 - 400 * 8;
            let child = |i: usize| Child {
                name: format!("{i:0$}", letters / 400 + usize::from(i < letters % 400)),
                kind: 2,
                number: i as u32,
                place: (0, 0),
            };
            writer.folder((0..400).map(child).collect(), 1, 2);
            let inode = writer.inodes.piece;
            (inode[0], inode.len())
        };
        assert_eq!(kind(65_535), (1, 32));
        assert_eq!(kind(65_536), (8, 40));
    }
}
