//! Pictures in the ways in which terminals take them.

use mosaic_paint::{IRect, Pixmap};

use super::Screen;
use crate::caps::Graphics;
use crate::color::OWN;
use crate::grid::{Cell, text};
use crate::input::encode;

/// The most that Kitty takes in one part.
pub(crate) const PART: usize = 4096;

/// Stands for a part of a picture in a cell.
const PLACE: char = '\u{10EEEE}';

/// Accents that count rows and columns.
#[rustfmt::skip]
static ACCENTS: &[(u32, u32)] = &[
    (0x0305, 1), (0x030D, 2), (0x0310, 1), (0x0312, 1), (0x033D, 3), (0x0346, 1), (0x034A, 3), (0x0350, 3),
    (0x0357, 1), (0x035B, 1), (0x0363, 13), (0x0483, 5), (0x0592, 4), (0x0597, 3), (0x059C, 6), (0x05A8, 2),
    (0x05AB, 2), (0x05AF, 1), (0x05C4, 1), (0x0610, 8), (0x0657, 5), (0x065D, 2), (0x06D6, 7), (0x06DF, 4),
    (0x06E4, 1), (0x06E7, 2), (0x06EB, 2), (0x0730, 1), (0x0732, 2), (0x0735, 2), (0x073A, 1), (0x073D, 1),
    (0x073F, 3), (0x0743, 1), (0x0745, 1), (0x0747, 1), (0x0749, 2), (0x07EB, 7), (0x07F3, 1), (0x0816, 4),
    (0x081B, 9), (0x0825, 3), (0x0829, 5), (0x0951, 1), (0x0953, 2), (0x0F82, 2), (0x0F86, 2), (0x135D, 3),
    (0x17DD, 1), (0x193A, 1), (0x1A17, 1), (0x1A75, 8), (0x1B6B, 1), (0x1B6D, 7), (0x1CD0, 3), (0x1CDA, 2),
    (0x1CE0, 1), (0x1DC0, 2), (0x1DC3, 7), (0x1DCB, 2), (0x1DD1, 22), (0x1DFE, 1), (0x20D0, 2), (0x20D4, 4),
    (0x20DB, 2), (0x20E1, 1), (0x20E7, 1), (0x20E9, 1), (0x20F0, 1), (0x2CEF, 3), (0x2DE0, 32), (0xA66F, 1),
    (0xA67C, 2), (0xA6F0, 2), (0xA8E0, 18), (0xAAB0, 1), (0xAAB2, 2), (0xAAB7, 2), (0xAABE, 2), (0xAAC1, 1),
    (0xFE20, 7), (0x10A0F, 1), (0x10A38, 1), (0x1D185, 5), (0x1D1AA, 4), (0x1D242, 3),
];

fn accent(mut number: u32) -> char {
    for (first, count) in ACCENTS {
        if number < *count {
            return char::from_u32(first + number).unwrap_or(' ');
        }
        number -= count;
    }
    '\u{0305}'
}

impl Screen {
    /// Sends the pictures that the terminal needs before the cells that refer to them.
    pub(super) fn send_pictures(&mut self) {
        for number in std::mem::take(&mut self.pictures.changed) {
            // Cells that look the same are different now.
            let width = self.front.width;
            for (n, cell) in self.front.cells.iter_mut().enumerate() {
                if text::is_picture(cell.text) && text::picture_parts(cell.text).0 == number {
                    *cell = Cell::blank(OWN);
                    let (x, y) = (n as i32 % width, n as i32 / width);
                    let dirty = &mut self.dirty[y as usize];
                    *dirty = (dirty.0.min(x), dirty.1.max(x + 1));
                }
            }
        }
        if self.pictures.kind != Graphics::Kitty {
            return;
        }
        let out = &mut self.out;
        for (number, picture) in (1..).zip(&mut self.pictures.shown) {
            if std::mem::replace(&mut picture.sent, true) {
                continue;
            }
            let pixels = &picture.pixels;
            let mut data = Vec::with_capacity(pixels.pixels().len() * 4);
            for pixel in pixels.pixels() {
                data.extend_from_slice(&straight(*pixel));
            }
            let mut coded = Vec::new();
            encode(&data, &mut coded);
            let mut parts = coded.chunks(PART).peekable();
            let mut is_first = true;
            while let Some(part) = parts.next() {
                out.text("\x1b_G");
                if std::mem::take(&mut is_first) {
                    out.text("a=t,f=32,q=2,i=");
                    out.number(number);
                    out.text(",s=");
                    out.number(pixels.width());
                    out.text(",v=");
                    out.number(pixels.height());
                    out.text(",");
                }
                out.text(if parts.peek().is_some() {
                    "m=1;"
                } else {
                    "m=0;"
                });
                out.bytes.extend_from_slice(part);
                out.text("\x1b\\");
            }
            out.text("\x1b_Ga=p,U=1,q=2,i=");
            out.number(number);
            out.text(",c=");
            out.number(picture.columns as u32);
            out.text(",r=");
            out.number(picture.rows as u32);
            out.text("\x1b\\");
        }
    }

    /// Lets the terminal forget all pictures.
    pub(super) fn drop_pictures(&mut self) {
        for (number, picture) in (1..).zip(&mut self.pictures.shown) {
            if std::mem::take(&mut picture.sent) {
                self.out.text("\x1b_Ga=d,d=I,q=2,i=");
                self.out.number(number);
                self.out.text("\x1b\\");
            }
        }
    }

    /// Sends a cell with a part of a picture, or notes it for [`place_pictures`](Self::place_pictures).
    pub(super) fn send_part(&mut self, x: i32, y: i32, cell: &Cell, parts: &mut Vec<(u8, IRect)>) {
        let (number, row, column) = text::picture_parts(cell.text);
        if self.pictures.kind == Graphics::Kitty {
            self.out.picture_color(number + 1, cell.bg);
            self.out.text(PLACE.encode_utf8(&mut [0; 4]));
            for n in [row, column] {
                self.out.text(accent(n).encode_utf8(&mut [0; 4]));
            }
            // Terminals that know what it stands for give it one cell.
            self.out.at = (x + 1 < self.back.width).then_some((x + 1, y));
            if self.out.is_relative && self.out.at.is_none() {
                self.out.bytes.push(b'\r');
                self.out.at = Some((0, y));
            }
            return;
        }
        // What was there has to go.
        let blank = Cell::blank(cell.bg);
        self.out.look(&blank, |_| String::new());
        self.out.bytes.push(b' ');
        self.out.at = (x + 1 < self.back.width).then_some((x + 1, y));
        match parts.last_mut() {
            Some((n, r)) if *n == number && r.bottom == y + 1 && r.right == x => r.right += 1,
            _ => parts.push((
                number,
                IRect {
                    left: x,
                    top: y,
                    right: x + 1,
                    bottom: y + 1,
                },
            )),
        }
    }

    /// Sends the parts of pictures that belong into cells which have been cleared for them.
    pub(super) fn place_pictures(&mut self, parts: &[(u8, IRect)]) {
        let mut whole: Vec<(u8, IRect)> = Vec::new();
        for (number, row) in parts {
            let above = whole.iter_mut().find(|(n, r)| {
                n == number && r.bottom == row.top && (r.left, r.right) == (row.left, row.right)
            });
            match above {
                Some((_, r)) => r.bottom = row.bottom,
                None => whole.push((*number, *row)),
            }
        }
        for (number, mut area) in whole {
            let Some(&first) = self.back.get(area.left, area.top) else {
                continue;
            };
            if self.pictures.kind == Graphics::Sixel {
                // At the end of the screen, everything would move up.
                area.bottom = area.bottom.min(self.back.height - 1);
            }
            let Some(picture) = self.pictures.shown.get(usize::from(number)) else {
                continue;
            };
            let (_, row, column) = text::picture_parts(first.text);
            let (width, height) = self.pictures.cell;
            let at = (column as i32 * width, row as i32 * height);
            let size = (
                (area.right - area.left) * width,
                (area.bottom - area.top) * height,
            );
            if size.1 <= 0 {
                continue;
            }
            let behind = if first.bg == OWN {
                self.capabilities.background
            } else {
                first.bg
            };
            let pixels = part_of(&picture.pixels, at, size, behind);
            self.out.go(area.left, area.top);
            if self.pictures.kind == Graphics::Iterm {
                self.out
                    .text("\x1b]1337;File=inline=1;preserveAspectRatio=0;doNotMoveCursor=1;width=");
                self.out.number((area.right - area.left) as u32);
                self.out.text(";height=");
                self.out.number((area.bottom - area.top) as u32);
                self.out.text(":");
                let mut png = Vec::new();
                encode_png(&pixels, size, &mut png);
                encode(&png, &mut self.out.bytes);
                self.out.text("\x07");
            } else {
                encode_sixel(&pixels, size, &mut self.out.bytes);
            }
            self.out.at = None;
        }
    }
}

/// R, G, B, A of a premultiplied pixel, not premultiplied.
fn straight(pixel: u32) -> [u8; 4] {
    let [r, g, b, a] = pixel.to_le_bytes();
    if a == 0 {
        return [0; 4];
    }
    let whole = |c: u8| (u32::from(c) * 255 / u32::from(a)).min(255) as u8;
    [whole(r), whole(g), whole(b), a]
}

/// A part of a picture in front of a color, as R, G, B.
pub(crate) fn part_of(
    pixels: &Pixmap,
    at: (i32, i32),
    size: (i32, i32),
    behind: u32,
) -> Vec<[u8; 3]> {
    let [r, g, b, _] = behind.to_be_bytes();
    let mut out = Vec::with_capacity((size.0 * size.1) as usize);
    for y in 0..size.1 {
        for x in 0..size.0 {
            let p = pixels.get(at.0 + x, at.1 + y).to_le_bytes();
            let rest = 255 - u32::from(p[3]);
            let over =
                |c: u8, below: u8| (u32::from(c) + u32::from(below) * rest / 255).min(255) as u8;
            out.push([over(p[0], r), over(p[1], g), over(p[2], b)]);
        }
    }
    out
}

/// A PNG file that isn't compressed: it only goes to a program next to this one, or through a connection that
/// compresses.
fn encode_png(pixels: &[[u8; 3]], (width, height): (i32, i32), out: &mut Vec<u8>) {
    let mut chunk = |name: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(data);
        let sum = !data.iter().fold(name.iter().fold(!0, crc), crc);
        out.extend_from_slice(&sum.to_be_bytes());
    };
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut raw = Vec::with_capacity(pixels.len() * 3 + height as usize);
    for row in pixels.chunks(width.max(1) as usize) {
        raw.push(0);
        raw.extend(row.iter().flatten());
    }
    let mut data = vec![0x78, 0x01];
    let mut blocks = raw.chunks(0xffff).peekable();
    while let Some(block) = blocks.next() {
        data.push(u8::from(blocks.peek().is_none()));
        let len = block.len() as u16;
        data.extend_from_slice(&len.to_le_bytes());
        data.extend_from_slice(&(!len).to_le_bytes());
        data.extend_from_slice(block);
    }
    let (a, b) = raw.iter().fold((1, 0), |(a, b), byte| {
        let a = (a + u32::from(*byte)) % 65521;
        (a, (b + a) % 65521)
    });
    data.extend_from_slice(&(b << 16 | a).to_be_bytes());
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &data);
    chunk(b"IEND", b"");
    out.splice(0..0, *b"\x89PNG\r\n\x1a\n");
}

fn crc(sum: u32, byte: &u8) -> u32 {
    (0..8).fold(sum ^ u32::from(*byte), |s, _| {
        if s & 1 != 0 {
            s >> 1 ^ 0xedb8_8320
        } else {
            s >> 1
        }
    })
}

/// Steps of red, green and blue: 252 colors in all.
const STEPS: [i32; 3] = [6, 7, 6];

/// Sixel: 252 colors, the rest is made of patterns. Six rows at a time, each color on its own.
pub(crate) fn encode_sixel(pixels: &[[u8; 3]], (width, height): (i32, i32), out: &mut Vec<u8>) {
    let (width, height) = (width as usize, height as usize);
    let mut numbers = vec![0_u8; width * height];
    // What was rounded away goes to the neighbors that come later, in this row and the next one.
    let mut errors = vec![[0_i32; 3]; (width + 2) * 2];
    let mut used = [false; 256];
    for y in 0..height {
        let (now, next) = errors.split_at_mut(width + 2);
        now.copy_from_slice(next);
        next.fill([0; 3]);
        for x in 0..width {
            let mut number = 0;
            for channel in 0..3 {
                let steps = STEPS[channel] - 1;
                let wanted = (i32::from(pixels[y * width + x][channel]) + now[x + 1][channel] / 16)
                    .clamp(0, 255);
                let step = (wanted * steps + 127) / 255;
                let rest = wanted - step * 255 / steps;
                now[x + 2][channel] += rest * 7;
                next[x][channel] += rest * 3;
                next[x + 1][channel] += rest * 5;
                next[x + 2][channel] += rest;
                number = number * STEPS[channel] + step;
            }
            numbers[y * width + x] = number as u8;
            used[number as usize] = true;
        }
    }
    let push = |out: &mut Vec<u8>, n: usize| out.extend_from_slice(n.to_string().as_bytes());
    // Pixels are square, and what isn't painted stays.
    out.extend_from_slice(b"\x1bP0;1q\"1;1;");
    push(out, width);
    out.push(b';');
    push(out, height);
    for (n, _) in used.iter().enumerate().filter(|(_, used)| **used) {
        out.push(b'#');
        push(out, n);
        out.extend_from_slice(b";2");
        let parts = [n / 42, n / 6 % 7, n % 6];
        for (part, steps) in parts.into_iter().zip(STEPS) {
            out.push(b';');
            push(out, part * 100 / (steps as usize - 1));
        }
    }
    for band in numbers.chunks(width * 6) {
        let mut here = [false; 256];
        band.iter().for_each(|n| here[usize::from(*n)] = true);
        for (n, _) in here.iter().enumerate().filter(|(_, here)| **here) {
            out.push(b'#');
            push(out, n);
            let (mut last, mut count) = (0, 0);
            let mut send = |bits: u8, count: usize| match count {
                0 => {}
                1..=3 => out.extend(std::iter::repeat_n(bits + b'?', count)),
                _ => {
                    out.push(b'!');
                    push(out, count);
                    out.push(bits + b'?');
                }
            };
            for x in 0..width {
                let rows = band.chunks(width).enumerate();
                let bits = rows.fold(0, |bits, (y, row)| {
                    bits | u8::from(usize::from(row[x]) == n) << y
                });
                if bits == last {
                    count += 1;
                } else {
                    send(last, count);
                    (last, count) = (bits, 1);
                }
            }
            if last != 0 {
                send(last, count);
            }
            out.push(b'$');
        }
        out.push(b'-');
    }
    out.extend_from_slice(b"\x1b\\");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents() {
        let count: u32 = ACCENTS.iter().map(|a| a.1).sum();
        assert_eq!(count, 297);
        assert!(ACCENTS.is_sorted_by(|a, b| a.0 + a.1 <= b.0));
        assert_eq!(accent(0), '\u{0305}');
        assert_eq!(accent(1), '\u{030D}');
        assert_eq!(accent(2), '\u{030E}');
        assert_eq!(accent(296), '\u{1D244}');
    }

    #[test]
    fn png_is_right() {
        let mut out = Vec::new();
        encode_png(&[[1, 2, 3], [4, 5, 6]], (2, 1), &mut out);
        // Taken from another encoder, apart from the way in which it stores the data.
        assert_eq!(&out[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(
            &out[8..33],
            b"\0\0\0\rIHDR\0\0\0\x02\0\0\0\x01\x08\x02\0\0\0\x7b\x40\xe8\xdd"
        );
        assert!(out.ends_with(b"\0\0\0\0IEND\xae\x42\x60\x82"));
    }

    #[test]
    fn sixel_rows() {
        let mut out = Vec::new();
        let (white, black) = ([255; 3], [0; 3]);
        // Seven rows of white, but the second is black.
        let rows = [white, black, white, white, white, white, white];
        let pixels: Vec<_> = rows.iter().flat_map(|c| [*c; 5]).collect();
        encode_sixel(&pixels, (5, 7), &mut out);
        let text = String::from_utf8(out).unwrap();
        assert_eq!(
            text,
            "\x1bP0;1q\"1;1;5;7#0;2;0;0;0#251;2;100;100;100#0!5A$#251!5|$-#251!5@$-\x1b\\"
        );
    }
}
