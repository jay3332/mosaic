//! Cabinets: the archives inside of installers.

use crate::zip::deflate;

const PIECE: usize = 32768;

/// The checksum of the format. How the last bytes count depends on how many there are.
fn checksum(data: &[u8], seed: u32) -> u32 {
    let (words, rest) = data.as_chunks::<4>();
    let sum = words.iter().fold(seed, |s, w| s ^ u32::from_le_bytes(*w));
    sum ^ rest.iter().fold(0, |s, b| s << 8 | u32::from(*b))
}

/// Files by names in ASCII.
pub(crate) fn cabinet(files: &[(String, &[u8])]) -> Option<Vec<u8>> {
    let mut list = Vec::new();
    let mut all = Vec::new();
    for (name, data) in files {
        list.extend(u32::try_from(data.len()).ok()?.to_le_bytes());
        list.extend(u32::try_from(all.len()).ok()?.to_le_bytes());
        // The first folder, the first day of 1980, and "to be archived".
        for v in [0u16, 0x21, 0, 0x20] {
            list.extend(v.to_le_bytes());
        }
        list.extend(name.as_bytes());
        list.push(0);
        all.extend(*data);
    }
    let mut blocks = Vec::new();
    let mut count = 0u16;
    for piece in all.chunks(PIECE) {
        let mut packed = b"CK".to_vec();
        let small = deflate(piece);
        if small.len() < piece.len() {
            packed.extend(small);
        } else {
            // One block without compression.
            packed.push(1);
            packed.extend((piece.len() as u16).to_le_bytes());
            packed.extend((!piece.len() as u16).to_le_bytes());
            packed.extend(piece);
        }
        let mut sizes = (packed.len() as u16).to_le_bytes().to_vec();
        sizes.extend((piece.len() as u16).to_le_bytes());
        blocks.extend(checksum(&sizes, checksum(&packed, 0)).to_le_bytes());
        blocks.extend(sizes);
        blocks.extend(packed);
        count = count.checked_add(1)?;
    }
    let start = 36 + 8 + list.len();
    let size = u32::try_from(start + blocks.len()).ok()?;
    let mut out = b"MSCF\0\0\0\0".to_vec();
    for v in [size, 0, 36 + 8, 0] {
        out.extend(v.to_le_bytes());
    }
    // Version 1.3, one folder.
    out.extend([3, 1, 1, 0]);
    out.extend(u16::try_from(files.len()).ok()?.to_le_bytes());
    out.extend([0; 6]);
    out.extend((start as u32).to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend([1, 0]);
    out.extend(list);
    out.extend(blocks);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use miniz_oxide::inflate::decompress_to_vec;

    #[test]
    fn blocks_can_be_unpacked() {
        let mut state = 1u32;
        let noise: Vec<u8> = (0..70_000)
            .map(|_| {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
                (state >> 16) as u8
            })
            .collect();
        let zeros = vec![0; 40_000];
        let cab = cabinet(&[("a".into(), &noise), ("b".into(), &zeros)]).unwrap();
        let half = |at: usize| usize::from(cab[at]) + usize::from(cab[at + 1]) * 256;
        let mut at = half(36) + half(38) * 65536;
        let mut all = Vec::new();
        for _ in 0..half(40) {
            let (packed, size) = (half(at + 4), half(at + 6));
            assert!(packed <= 32768 + 12);
            let data = &cab[at + 8..at + 8 + packed];
            let sum = checksum(&cab[at + 4..at + 8], checksum(data, 0));
            assert_eq!(sum.to_le_bytes(), cab[at..at + 4]);
            let piece = decompress_to_vec(&data[2..]).unwrap();
            assert_eq!(piece.len(), size);
            all.extend(piece);
            at += 8 + packed;
        }
        assert_eq!(at, cab.len());
        assert!(all == [noise, zeros].concat());
    }
}
