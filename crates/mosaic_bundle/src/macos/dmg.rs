//! Disk images: a volume in compressed pieces, followed by a description of them.

use crate::hash::crc32;
use crate::xml::{Dict, Plist};
use crate::zip::zlib;

const SECTOR: usize = 512;
const PIECE: usize = 512 * SECTOR;

fn checksum(crc: u32, out: &mut Vec<u8>) {
    // CRC-32, with 32 bits.
    for v in [2, 32, crc] {
        out.extend(v.to_be_bytes());
    }
    out.extend([0; 124]);
}

pub(crate) fn image(volume: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut pieces = Vec::new();
    let mut count = 0u32;
    let sectors = (volume.len() / SECTOR) as u64;
    let mut piece = |kind: u32, first: u64, sectors: u64, start: usize, size: usize| {
        pieces.extend(kind.to_be_bytes());
        pieces.extend([0; 4]);
        for v in [first, sectors, start as u64, size as u64] {
            pieces.extend(v.to_be_bytes());
        }
        count += 1;
    };
    for (i, data) in volume.chunks(PIECE).enumerate() {
        let (first, sectors) = ((i * PIECE / SECTOR) as u64, (data.len() / SECTOR) as u64);
        let packed = zlib(data);
        if packed.len() < data.len() {
            piece(0x8000_0005, first, sectors, out.len(), packed.len());
            out.extend(packed);
        } else {
            piece(1, first, sectors, out.len(), data.len());
            out.extend(data);
        }
    }
    piece(0xffff_ffff, sectors, 0, out.len(), 0);

    let crc = crc32(volume);
    let mut table = b"mish\0\0\0\x01".to_vec();
    for v in [0, sectors, 0] {
        table.extend(v.to_be_bytes());
    }
    // How much a reader has to hold, in sectors.
    table.extend((PIECE as u32 / SECTOR as u32 + 8).to_be_bytes());
    table.extend([0; 28]);
    checksum(crc, &mut table);
    table.extend(count.to_be_bytes());
    table.extend(pieces);
    let entry = Dict::new()
        .with("Attributes", "0x0050")
        .with("CFName", "whole disk (Apple_HFSX : 0)")
        .with("Data", Plist::Data(table))
        .with("ID", "0")
        .with("Name", "whole disk (Apple_HFSX : 0)");
    let resources = Dict::new().with("blkx", vec![Plist::from(entry)]);
    let list = Plist::from(Dict::new().with("resource-fork", resources)).file();

    let end = out.len() as u64;
    let data_crc = crc32(&out);
    out.extend(&list);
    let mut tail = b"koly".to_vec();
    for v in [4u32, 512, 1] {
        tail.extend(v.to_be_bytes());
    }
    // The data, and the resource fork that images once had.
    for v in [0, 0, end, 0, 0] {
        tail.extend(v.to_be_bytes());
    }
    for v in [1u32, 1] {
        tail.extend(v.to_be_bytes());
    }
    tail.extend(&crate::hash::sha256(&crc.to_be_bytes())[..16]);
    checksum(data_crc, &mut tail);
    tail.extend(end.to_be_bytes());
    tail.extend((list.len() as u64).to_be_bytes());
    tail.extend([0; 120]);
    // Of the checksums of all parts, of which there is one.
    checksum(crc32(&crc.to_be_bytes()), &mut tail);
    // One volume without a table of partitions.
    tail.extend(2u32.to_be_bytes());
    tail.extend(sectors.to_be_bytes());
    tail.extend([0; 12]);
    debug_assert_eq!(tail.len(), 512);
    out.extend(tail);
    out
}
