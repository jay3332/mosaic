//! Writes a picture as a PNG file. Not compressed, because that needs a few hundred bytes of code and this is only for tests.

use mosaic_paint::Pixmap;

fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |mut crc: u32, byte| {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = crc >> 1 ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
        crc
    })
}

fn adler(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for byte in bytes {
        a = (a + u32::from(*byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    b << 16 | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend(kind);
    out.extend(data);
    let sum = crc(&out[start..]);
    out.extend(sum.to_be_bytes());
}

/// The file.
pub(super) fn encode(pixmap: &Pixmap) -> Vec<u8> {
    let (width, height) = (pixmap.width() as usize, pixmap.height() as usize);
    let mut rows = Vec::with_capacity((width * 4 + 1) * height);
    for row in pixmap.pixels().chunks(width.max(1)) {
        rows.push(0); // no filter
        for color in row {
            let [r, g, b, a] = color.to_le_bytes();
            // Files have colors that aren't multiplied with their opacity.
            let whole = |part: u8| match a {
                0 => 0,
                a => ((u32::from(part) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8,
            };
            rows.extend([whole(r), whole(g), whole(b), a]);
        }
    }
    let mut head = Vec::new();
    head.extend((width as u32).to_be_bytes());
    head.extend((height as u32).to_be_bytes());
    head.extend([8, 6, 0, 0, 0]); // 8 bits, RGBA
    let mut data = vec![0x78, 0x01];
    let mut blocks = rows.chunks(0xffff).peekable();
    while let Some(block) = blocks.next() {
        data.push(blocks.peek().is_none().into());
        data.extend((block.len() as u16).to_le_bytes());
        data.extend((!(block.len() as u16)).to_le_bytes());
        data.extend(block);
    }
    data.extend(adler(&rows).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &data);
    chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn others_can_read_it() {
        let pixels: Vec<u32> = (0..200 * 101)
            .map(|n: u32| {
                let part = |shift: u32| (n >> shift) & 0x7f;
                0x80 << 24 | part(2) << 16 | part(4) << 8 | part(0)
            })
            .collect();
        let pixmap = Pixmap::from_pixels(200, 101, pixels).unwrap();
        let file = encode(&pixmap);
        let read = mosaic_paint::png::decode(&file).unwrap();
        assert!(read == pixmap);
    }
}
