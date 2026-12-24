//! From the samples of lossy WebP to colors.

use crate::sink::Sink;

/// The last two rows of macroblocks. Filtering a row still changes the end of the one above.
pub(super) struct Band {
    /// Size of the picture.
    width: usize,
    height: usize,
    /// Bytes per row of `y`; half as many for the others.
    pub stride: usize,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
    /// The next row of the picture to send on.
    next: usize,
    /// Two rows of color samples as wide as the picture, and a row of pixels.
    wide: [Vec<u8>; 2],
    pixels: Vec<u8>,
}

impl Band {
    pub fn new(width: usize, height: usize) -> Band {
        let stride = width.next_multiple_of(16);
        Band {
            width,
            height,
            stride,
            y: vec![0; stride * 32],
            u: vec![0; stride / 2 * 16],
            v: vec![0; stride / 2 * 16],
            next: 0,
            wide: [vec![0; stride], vec![0; stride]],
            pixels: vec![0; width * 4],
        }
    }

    /// Sends on what will not change any more after row `row` of macroblocks is finished, and makes room for the next.
    pub fn finish_row(&mut self, row: usize, alpha: Option<&[u8]>, sink: &mut Sink) {
        // Numbers of rows here are 16 higher, as the first half of the band is empty for the first row.
        let start = row * 16;
        // Three rows of color samples can change, and each is needed for the pixels around.
        let end = if start + 16 >= self.height {
            self.height
        } else {
            start + 9
        };
        let last_color = self.height.div_ceil(2) - 1;
        for y in self.next..end {
            let near = y / 2;
            let far = if y % 2 == 1 {
                (near + 1).min(last_color)
            } else {
                near.saturating_sub(1)
            };
            let half = self.stride / 2;
            let row = |n: usize| (n + 8 - start / 2) * half..(n + 9 - start / 2) * half;
            for (plane, wide) in [&self.u, &self.v].into_iter().zip(&mut self.wide) {
                widen(&plane[row(near)], &plane[row(far)], self.width, wide);
            }
            let luma = &self.y[(y + 16 - start) * self.stride..][..self.width];
            to_colors(luma, &self.wide[0], &self.wide[1], &mut self.pixels);
            if let Some(alpha) = alpha {
                let alpha = &alpha[y * self.width..][..self.width];
                for (p, a) in self.pixels.as_chunks_mut::<4>().0.iter_mut().zip(alpha) {
                    p[3] = *a;
                }
            }
            sink.row(&mut self.pixels);
        }
        self.next = end;
        for plane in [&mut self.y, &mut self.u, &mut self.v] {
            let half = plane.len() / 2;
            plane.copy_within(half.., 0);
        }
    }
}

/// Doubles a row of color samples. A pixel gets 9/16 of the nearest sample, 3/16 of its neighbors, and 1/16 of the one
/// across, rounded like the common decoder does.
fn widen(near: &[u8], far: &[u8], width: usize, out: &mut [u8]) {
    let edge = |n: u8, f: u8| ((3 * u16::from(n) + u16::from(f) + 2) >> 2) as u8;
    out[0] = edge(near[0], far[0]);
    let samples = width.div_ceil(2);
    if width.is_multiple_of(2) {
        out[width - 1] = edge(near[samples - 1], far[samples - 1]);
    }
    let pairs = out[1..].as_chunks_mut::<2>().0;
    let (near, far) = (&near[..samples], &far[..samples]);
    for (((out, n0), n1), (f0, f1)) in pairs
        .iter_mut()
        .zip(near)
        .zip(&near[1..])
        .zip(far.iter().zip(&far[1..]))
    {
        let [n0, n1, f0, f1] = [*n0, *n1, *f0, *f1].map(u16::from);
        let sum = n0 + n1 + f0 + f1 + 8;
        out[0] = ((((sum + 2 * (n1 + f0)) >> 3) + n0) >> 1) as u8;
        out[1] = ((((sum + 2 * (n0 + f1)) >> 3) + n1) >> 1) as u8;
    }
}

fn to_colors(y: &[u8], u: &[u8], v: &[u8], out: &mut [u8]) {
    let part = |v: u8, factor: u32| (((u32::from(v) << 8) * factor) >> 16) as u16;
    let color = |v: u16| (v >> 6).min(255) as u8;
    for (((p, y), u), v) in out.as_chunks_mut::<4>().0.iter_mut().zip(y).zip(u).zip(v) {
        let y = part(*y, 19077);
        let red = (y + part(*v, 26149)).saturating_sub(14234);
        let green = (y + 8708).saturating_sub(part(*u, 6419) + part(*v, 13320));
        let blue = (y + part(*u, 33050)).saturating_sub(17685);
        *p = [color(red), color(green), color(blue), 255];
    }
}
