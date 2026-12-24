//! The file system on a disk image: HFS+ in the form that tells upper case from lower case, written once and complete.
//!
//! Apple's Technical Note 1150 describes it.

use crate::Error;
use crate::tree::{Node, Tree};
use std::collections::BTreeMap;

/// Of blocks, and of the nodes of both trees.
const BLOCK: usize = 4096;
/// The first number that files and folders of a user can have.
const FIRST: u32 = 16;
const ROOT: u32 = 2;

/// A place on the volume.
#[derive(Clone, Copy, Default)]
struct Extent {
    start: u32,
    blocks: u32,
    size: u64,
}

impl Extent {
    fn write(&self, out: &mut Vec<u8>) {
        out.extend(self.size.to_be_bytes());
        out.extend(0u32.to_be_bytes());
        out.extend(self.blocks.to_be_bytes());
        out.extend(self.start.to_be_bytes());
        out.extend(self.blocks.to_be_bytes());
        // Seven more pieces, which nothing needs here.
        out.extend([0; 56]);
    }
}

/// The volume, whose content is filled from the front.
struct Volume(Vec<u8>);

impl Volume {
    fn add(&mut self, data: &[u8]) -> Extent {
        if data.is_empty() {
            return Extent::default();
        }
        let start = (self.0.len() / BLOCK) as u32;
        self.0.extend(data);
        self.0.resize(self.0.len().next_multiple_of(BLOCK), 0);
        Extent {
            start,
            blocks: data.len().div_ceil(BLOCK) as u32,
            size: data.len() as u64,
        }
    }
}

/// Names consist of the simplest signs: an accent is a sign of its own.
fn units(name: &str) -> Vec<u16> {
    const TABLE: &str = include_str!("decompose.txt");
    fn push(c: char, table: &BTreeMap<u32, &'static str>, out: &mut Vec<u16>) {
        let code = u32::from(c);
        if let Some(parts) = table.get(&code) {
            for part in parts
                .split(' ')
                .filter_map(|p| u32::from_str_radix(p, 16).ok())
            {
                char::from_u32(part)
                    .into_iter()
                    .for_each(|c| push(c, table, out));
            }
        } else if (0xac00..0xd7a4).contains(&code) {
            let i = (code - 0xac00) as u16;
            out.extend([0x1100 + i / 588, 0x1161 + i % 588 / 28]);
            out.extend((!i.is_multiple_of(28)).then_some(0x11a7 + i % 28));
        } else {
            out.extend(c.encode_utf16(&mut [0; 2]).iter());
        }
    }
    if name.is_ascii() {
        return name.encode_utf16().collect();
    }
    let lines = TABLE.lines().filter_map(|l| l.split_once(' '));
    let table = lines
        .filter_map(|(c, parts)| Some((u32::from_str_radix(c, 16).ok()?, parts)))
        .collect();
    let mut out = Vec::new();
    name.chars().for_each(|c| push(c, &table, &mut out));
    out
}

/// Sorted as the tree wants it.
type Key = (u32, Vec<u16>);

fn write_name(name: &[u16], out: &mut Vec<u8>) {
    out.extend((name.len() as u16).to_be_bytes());
    name.iter().for_each(|u| out.extend(u.to_be_bytes()));
}

fn write_key((parent, name): &Key, out: &mut Vec<u8>) {
    out.extend((6 + 2 * name.len() as u16).to_be_bytes());
    out.extend(parent.to_be_bytes());
    write_name(name, out);
}

/// The volume with everything in the tree.
pub(crate) fn volume(name: &str, tree: &Tree, time: u32) -> Result<Vec<u8>, Error> {
    let too_large = || Error::invalid("files", "are too large for a disk image");
    // Seconds since 1904.
    let time = time.saturating_add(2_082_844_800);
    let mut volume = Volume(vec![0; BLOCK]);

    let mut records: BTreeMap<Key, Vec<u8>> = BTreeMap::new();
    let mut next = FIRST;
    let mut numbers = BTreeMap::from([(String::new(), ROOT)]);
    let mut children: BTreeMap<u32, u32> = BTreeMap::new();
    let folders = tree.folders();
    for path in folders.iter().chain(tree.0.keys()) {
        numbers.insert(path.clone(), next);
        next += 1;
    }
    let place = |path: &str| {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        (numbers[folder], units(name))
    };
    for path in folders.iter().chain(tree.0.keys()) {
        let (parent, name) = place(path);
        if name.len() > 255 {
            return Err(Error::invalid(
                "files",
                format!("has a name that is too long: {path}"),
            ));
        }
        *children.entry(parent).or_default() += 1;
    }
    // Its own record, and one that leads from its number to its name.
    let mut insert = |key: Key, number: u32, is_folder: bool, record: Vec<u8>| {
        let mut thread = vec![0, if is_folder { 3 } else { 4 }, 0, 0];
        thread.extend(key.0.to_be_bytes());
        write_name(&key.1, &mut thread);
        records.insert((number, Vec::new()), thread);
        records.insert(key, record);
    };
    // The beginning of both kinds of records, up to what the Finder keeps.
    let start = |kind: u16, flags: u16, count: u32, number: u32, mode: u16| {
        let mut record = Vec::new();
        record.extend(kind.to_be_bytes());
        record.extend(flags.to_be_bytes());
        record.extend(count.to_be_bytes());
        record.extend(number.to_be_bytes());
        for time in [time, time, time, time, 0] {
            record.extend(time.to_be_bytes());
        }
        // Nobody's: who opens the image owns it.
        record.extend(99u32.to_be_bytes());
        record.extend(99u32.to_be_bytes());
        record.extend([0, 0]);
        record.extend(mode.to_be_bytes());
        record.extend(1u32.to_be_bytes());
        record
    };
    let volume_name: Vec<u16> = units(name).into_iter().take(255).collect();
    let named = folders
        .iter()
        .map(|path| (place(path), numbers[path.as_str()]));
    for (key, number) in std::iter::once(((1, volume_name), ROOT)).chain(named) {
        let count = children.get(&number).copied().unwrap_or(0);
        let mut record = start(1, 0, count, number, 0o40755);
        record.resize(88, 0);
        insert(key, number, true, record);
    }
    for (path, node) in &tree.0 {
        let number = numbers[path.as_str()];
        let (mode, kind, data): (_, &[u8], _) = match node {
            Node::File { data, is_program } => (
                if *is_program { 0o100755 } else { 0o100644 },
                &[0; 8],
                &data[..],
            ),
            Node::Link(to) => (0o120755, b"slnkrhap", to.as_bytes()),
        };
        let mut record = start(2, 2, 0, number, mode);
        record.extend(kind);
        record.resize(88, 0);
        volume.add(data).write(&mut record);
        Extent::default().write(&mut record);
        insert(place(path), number, false, record);
    }

    let catalog = volume.add(&btree(&records, true));
    let extents = volume.add(&btree(&BTreeMap::new(), false));
    // The bitmap says which blocks are in use. All are: those before it, its own, and the last with the copy of the header.
    let before = volume.0.len() / BLOCK;
    let own = (before / 8 + 1).div_ceil(BLOCK) + 1;
    let total = u32::try_from(before + own + 1).map_err(|_| too_large())?;
    let mut bitmap = vec![0u8; own * BLOCK];
    (0..total as usize).for_each(|i| bitmap[i / 8] |= 0x80 >> (i % 8));
    let bitmap = volume.add(&bitmap);
    volume.0.resize(total as usize * BLOCK, 0);

    let mut header = b"HX\0\x05".to_vec();
    let mut word = |v: u32| header.extend(v.to_be_bytes());
    // Unmounted as it should be.
    word(0x100);
    word(u32::from_be_bytes(*b"10.0"));
    word(0);
    [time, time, 0, time].into_iter().for_each(&mut word);
    word(tree.0.len() as u32);
    word(folders.len() as u32);
    word(BLOCK as u32);
    word(total);
    // No free blocks, and where to begin to look for one.
    word(0);
    word(0);
    word(BLOCK as u32);
    word(BLOCK as u32);
    word(next);
    word(1);
    header.extend(1u64.to_be_bytes());
    header.extend([0; 32]);
    for file in [
        bitmap,
        extents,
        catalog,
        Extent::default(),
        Extent::default(),
    ] {
        file.write(&mut header);
    }
    debug_assert_eq!(header.len(), 512);
    let end = volume.0.len();
    volume.0[1024..1536].copy_from_slice(&header);
    volume.0[end - 1024..end - 512].copy_from_slice(&header);
    Ok(volume.0)
}

/// A node with its records, and at its end where they begin.
fn node(kind: i8, height: u8, next: u32, previous: u32, records: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::with_capacity(BLOCK);
    out.extend(next.to_be_bytes());
    out.extend(previous.to_be_bytes());
    out.extend([kind as u8, height]);
    out.extend((records.len() as u16).to_be_bytes());
    out.extend([0, 0]);
    let mut starts = vec![out.len() as u16];
    for record in records {
        out.extend(record);
        starts.push(out.len() as u16);
    }
    out.resize(BLOCK - 2 * starts.len(), 0);
    starts
        .iter()
        .rev()
        .for_each(|s| out.extend(s.to_be_bytes()));
    out
}

/// A tree of sorted records: the catalog of files, or the empty list of files in many pieces.
fn btree(records: &BTreeMap<Key, Vec<u8>>, is_catalog: bool) -> Vec<u8> {
    let entry = |key: &Key, data: &[u8]| {
        let mut out = Vec::new();
        write_key(key, &mut out);
        out.extend(data);
        out
    };
    let mut level: Vec<(Key, Vec<u8>)> = records
        .iter()
        .map(|(key, data)| (key.clone(), entry(key, data)))
        .collect();
    let mut nodes = Vec::new();
    let (mut height, mut root, mut last_leaf) = (0u16, 0u32, 0u32);
    while !level.is_empty() {
        height += 1;
        // As many records in each node as fit.
        let mut groups: Vec<Vec<(Key, Vec<u8>)>> = vec![Vec::new()];
        let mut used = 0;
        for (key, record) in level {
            let size = record.len() + 2;
            if 14 + 2 + used + size > BLOCK {
                groups.push(Vec::new());
                used = 0;
            }
            used += size;
            let group = groups.len() - 1;
            groups[group].push((key, record));
        }
        let first = nodes.len() as u32 + 1;
        let count = groups.len() as u32;
        level = Vec::new();
        for (i, group) in groups.into_iter().enumerate() {
            let number = first + i as u32;
            let next = if i as u32 + 1 < count { number + 1 } else { 0 };
            let previous = if i > 0 { number - 1 } else { 0 };
            let key = group[0].0.clone();
            let records: Vec<Vec<u8>> = group.into_iter().map(|r| r.1).collect();
            let kind = if height == 1 { -1 } else { 0 };
            nodes.push(node(kind, height as u8, next, previous, &records));
            let up = entry(&key, &number.to_be_bytes());
            level.push((key, up));
        }
        if height == 1 {
            last_leaf = first + count - 1;
        }
        if count == 1 {
            root = first;
            break;
        }
    }

    // The bits for all nodes that are in use have to fit into the first one, which is enough for 120 MB of names.
    let total = nodes.len() as u32 + 1;
    let mut header = Vec::new();
    header.extend(height.to_be_bytes());
    let first_leaf = u32::from(last_leaf > 0);
    for v in [root, records.len() as u32, first_leaf, last_leaf] {
        header.extend(v.to_be_bytes());
    }
    header.extend((BLOCK as u16).to_be_bytes());
    header.extend((if is_catalog { 516u16 } else { 10 }).to_be_bytes());
    header.extend(total.to_be_bytes());
    header.extend([0; 6]);
    header.extend((BLOCK as u32).to_be_bytes());
    // Names are compared as numbers. Keys have 16 bits for their length, and only as many bytes as they need.
    header.extend([0, if is_catalog { 0xbc } else { 0 }]);
    header.extend((if is_catalog { 6u32 } else { 2 }).to_be_bytes());
    header.resize(106, 0);
    let mut map = vec![0u8; BLOCK - 14 - 106 - 128 - 8];
    (0..total as usize)
        .take(map.len() * 8)
        .for_each(|i| map[i / 8] |= 0x80 >> (i % 8));
    let mut out = node(1, 0, 0, 0, &[header, vec![0; 128], map]);
    nodes.iter().for_each(|n| out.extend(n));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_are_signs_of_their_own() {
        let text = |name| String::from_utf16(&units(name)).unwrap();
        assert_eq!(text("Café"), "Cafe\u{301}");
        assert_eq!(text("ế"), "e\u{302}\u{301}");
        assert_eq!(
            text("한글"),
            "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}"
        );
        assert_eq!(text("予定"), "予定");
    }

    #[test]
    fn a_node_holds_what_fits() {
        let records = (0..1000).map(|i| ((i, vec![0; 20]), vec![1; 88])).collect();
        let tree = btree(&records, true);
        let half = |at: usize| usize::from(tree[at]) * 256 + usize::from(tree[at + 1]);
        assert_eq!(half(14), 2);
        let mut found = 0;
        for node in 0..tree.len() / BLOCK {
            if tree[node * BLOCK + 8] == 255 {
                found += half(node * BLOCK + 10);
            }
        }
        assert_eq!(found, 1000);
    }
}
