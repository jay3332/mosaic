//! The container of old Office files and of installers: a small file system in a file.

const SECTOR: usize = 512;
const SMALL: usize = 64;
/// Streams below this size share sectors.
const CUTOFF: usize = 4096;
const FREE: u32 = 0xffff_ffff;
const END: u32 = 0xffff_fffe;
const TABLE: u32 = 0xffff_fffd;
const TABLE_OF_TABLES: u32 = 0xffff_fffc;

struct Entry {
    name: Vec<u16>,
    kind: u8,
    is_red: bool,
    left: u32,
    right: u32,
    child: u32,
    start: u32,
    size: usize,
}

/// The number of the chain's first sector, after the chain is added to the table.
fn chain(table: &mut Vec<u32>, count: usize) -> u32 {
    if count == 0 {
        return END;
    }
    let start = table.len() as u32;
    table.extend((1..count as u32).map(|i| start + i));
    table.push(END);
    start
}

/// All streams, which lie in the root. `class` says what the file is.
pub(crate) fn compound(mut streams: Vec<(Vec<u16>, Vec<u8>)>, class: [u8; 16]) -> Vec<u8> {
    // Shorter names come first. The names here have no letters whose case would matter.
    streams.sort_by(|a, b| a.0.len().cmp(&b.0.len()).then_with(|| a.0.cmp(&b.0)));
    let mut table = Vec::new();
    let mut body = Vec::new();
    let (mut small_table, mut small) = (Vec::new(), Vec::new());
    let mut entries = vec![Entry {
        name: "Root Entry".encode_utf16().collect(),
        kind: 5,
        is_red: false,
        left: FREE,
        right: FREE,
        child: FREE,
        start: END,
        size: 0,
    }];
    let pad = |body: &mut Vec<u8>| body.resize(body.len().next_multiple_of(SECTOR), 0);
    for (name, data) in &streams {
        let start = if data.len() < CUTOFF {
            let start = chain(&mut small_table, data.len().div_ceil(SMALL));
            small.extend(data);
            small.resize(small.len().next_multiple_of(SMALL), 0);
            start
        } else {
            let start = chain(&mut table, data.len().div_ceil(SECTOR));
            body.extend(data);
            pad(&mut body);
            start
        };
        entries.push(Entry {
            name: name.clone(),
            kind: 2,
            is_red: false,
            left: FREE,
            right: FREE,
            child: FREE,
            start,
            size: data.len(),
        });
    }
    entries[0].start = chain(&mut table, small.len().div_ceil(SECTOR));
    entries[0].size = small.len();
    body.extend(&small);
    pad(&mut body);
    // The names form a search tree with a color for each node. All ways down pass the same number of black ones when only the last level
    // is red and all others are full.
    let levels = usize::BITS - streams.len().leading_zeros();
    let is_full = (streams.len() + 1).is_power_of_two();
    let red = if is_full { u32::MAX } else { levels };
    entries[0].child = arrange(&mut entries, 1, streams.len(), 1, red);

    let small_sectors = small_table.len().div_ceil(SECTOR / 4);
    let small_start = chain(&mut table, small_sectors);
    small_table
        .iter()
        .for_each(|v| body.extend(v.to_le_bytes()));
    body.resize(body.len().next_multiple_of(SECTOR), 0xff);

    let directory_start = chain(&mut table, entries.len().div_ceil(SECTOR / 128));
    for (i, entry) in entries.iter().enumerate() {
        let mut name: Vec<u8> = entry.name.iter().flat_map(|u| u.to_le_bytes()).collect();
        let length = name.len() as u16 + 2;
        name.resize(64, 0);
        body.extend(name);
        body.extend(length.to_le_bytes());
        body.extend([entry.kind, u8::from(!entry.is_red)]);
        for v in [entry.left, entry.right, entry.child] {
            body.extend(v.to_le_bytes());
        }
        body.extend(if i == 0 { class } else { [0; 16] });
        body.extend([0; 20]);
        body.extend(entry.start.to_le_bytes());
        body.extend((entry.size as u64).to_le_bytes());
    }
    while !body.len().is_multiple_of(SECTOR) {
        let mut empty = vec![0; 128];
        empty[68..80].fill(0xff);
        body.extend(empty);
    }

    // The table also has entries for the sectors that it takes itself, and for those that list them when the header is full.
    let (mut own, mut lists) = (0, 0);
    loop {
        let needed = (table.len() + own + lists).div_ceil(SECTOR / 4);
        let needed_lists = needed.saturating_sub(109).div_ceil(127);
        if (needed, needed_lists) == (own, lists) {
            break;
        }
        (own, lists) = (needed, needed_lists);
    }
    let first = table.len() as u32;
    table.extend(std::iter::repeat_n(TABLE, own));
    table.extend(std::iter::repeat_n(TABLE_OF_TABLES, lists));
    table.resize(own * SECTOR / 4, FREE);
    table.iter().for_each(|v| body.extend(v.to_le_bytes()));
    let place = |i: usize| if i < own { first + i as u32 } else { FREE };
    let lists_start = first + own as u32;
    for list in 0..lists {
        for i in 0..127 {
            body.extend(place(109 + list * 127 + i).to_le_bytes());
        }
        let next = if list + 1 < lists {
            lists_start + list as u32 + 1
        } else {
            END
        };
        body.extend(next.to_le_bytes());
    }

    let mut out = vec![0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
    out.extend([0; 16]);
    // Version 3.62, little endian, sectors of 2^9 and 2^6 bytes.
    for v in [0x3eu16, 3, 0xfffe, 9, 6] {
        out.extend(v.to_le_bytes());
    }
    out.extend([0; 10]);
    let small_start = if small_sectors == 0 { END } else { small_start };
    for v in [
        own as u32,
        directory_start,
        0,
        CUTOFF as u32,
        small_start,
        small_sectors as u32,
        if lists == 0 { END } else { lists_start },
        lists as u32,
    ] {
        out.extend(v.to_le_bytes());
    }
    (0..109).for_each(|i| out.extend(place(i).to_le_bytes()));
    debug_assert_eq!(out.len(), SECTOR);
    out.extend(body);
    out
}

/// Makes a balanced tree of `count` entries in order, and gives its root.
fn arrange(entries: &mut [Entry], first: usize, count: usize, level: u32, red: u32) -> u32 {
    if count == 0 {
        return FREE;
    }
    // All levels but the last are full, and the last is filled from the left.
    let height = usize::BITS - count.leading_zeros();
    let above = (1 << (height - 1)) - 1;
    let half = (1 << (height - 1)) / 2;
    let left = if height == 1 {
        0
    } else {
        (above - 1) / 2 + (count - above).min(half)
    };
    let middle = first + left;
    entries[middle].left = arrange(entries, first, left, level + 1, red);
    entries[middle].right = arrange(entries, middle + 1, count - left - 1, level + 1, red);
    entries[middle].is_red = level == red;
    middle as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::u32_at;

    fn follow(file: &[u8], table: &[u32], mut at: u32) -> Vec<u8> {
        let mut out = Vec::new();
        while at != END {
            out.extend(&file[SECTOR * (at as usize + 1)..][..SECTOR]);
            at = table[at as usize];
        }
        out
    }

    #[test]
    fn streams_can_be_found_again() {
        // The second size needs a list of tables beyond the header.
        for large in [10_000, 9_000_000] {
            let streams: Vec<(Vec<u16>, Vec<u8>)> = (0..23)
                .map(|i| {
                    let size = [0, 5, 64, 4095, 4096, large][i % 6];
                    let name = format!("{}{i}", "x".repeat(i % 5));
                    (name.encode_utf16().collect(), vec![i as u8 + 1; size])
                })
                .collect();
            let file = compound(streams.clone(), [7; 16]);
            let word = |at| u32_at(&file, at).unwrap();
            let mut places: Vec<u32> = (0..109).map(|i| word(76 + i * 4)).collect();
            let mut list = word(68);
            while list != END {
                let at = SECTOR * (list as usize + 1);
                places.extend((0..127).map(|i| word(at + i * 4)));
                list = word(at + 508);
            }
            let words = |bytes: &[u8]| -> Vec<u32> {
                bytes
                    .as_chunks()
                    .0
                    .iter()
                    .map(|w| u32::from_le_bytes(*w))
                    .collect()
            };
            let table: Vec<u32> = places
                .iter()
                .filter(|p| **p != FREE)
                .flat_map(|p| words(&file[SECTOR * (*p as usize + 1)..][..SECTOR]))
                .collect();
            let directory = follow(&file, &table, word(48));
            let small_table = words(&follow(&file, &table, word(60)));
            let small = follow(&file, &table, u32_at(&directory, 116).unwrap());
            // Follows the tree, which has to have the names in order and as many black ones on every way.
            let mut found = Vec::new();
            fn walk(directory: &[u8], at: u32, red_above: bool, found: &mut Vec<usize>) -> u32 {
                if at == FREE {
                    return 0;
                }
                let start = at as usize * 128;
                let is_red = directory[start + 67] == 0;
                assert!(!(is_red && red_above));
                let left = walk(
                    directory,
                    u32_at(directory, start + 68).unwrap(),
                    is_red,
                    found,
                );
                found.push(start);
                let right = walk(
                    directory,
                    u32_at(directory, start + 72).unwrap(),
                    is_red,
                    found,
                );
                assert_eq!(left, right);
                left + u32::from(!is_red)
            }
            walk(
                &directory,
                u32_at(&directory, 76).unwrap(),
                false,
                &mut found,
            );
            assert_eq!(found.len(), streams.len());
            let mut keys = Vec::new();
            for start in found {
                let length = usize::from(directory[start + 64]) / 2 - 1;
                let name: Vec<u16> = directory[start..start + length * 2]
                    .as_chunks()
                    .0
                    .iter()
                    .map(|u| u16::from_le_bytes(*u))
                    .collect();
                let size = u32_at(&directory, start + 120).unwrap() as usize;
                let mut at = u32_at(&directory, start + 116).unwrap();
                let mut data = Vec::new();
                if size >= CUTOFF {
                    data = follow(&file, &table, at);
                } else {
                    while at != END {
                        data.extend(&small[at as usize * SMALL..][..SMALL]);
                        at = small_table[at as usize];
                    }
                }
                data.truncate(size);
                let wanted = streams.iter().find(|s| s.0 == name).unwrap();
                assert!(wanted.1 == data);
                keys.push((name.len(), name));
            }
            assert!(keys.is_sorted());
        }
    }
}
