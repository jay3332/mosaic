//! Says whether a picture by the device is right, although it can't be the same as that of the software renderer.

use mosaic_gpu::Gpu;
use mosaic_paint::{Affine, Color, Pixmap, Rect, Renderer};

use super::calls::{self, Call, Manner, Random, play};
use super::common::{Difference, compare};

pub fn background(width: u32, height: u32) -> Call {
    let all = Rect::new(0.0, 0.0, width as f32, height as f32);
    Call::FillRect(all, Color::from_premultiplied(0xff30_60a0))
}

/// Paints with the software renderer, everything but the first call a little differently.
pub fn nudged(
    renderer: &mut Renderer,
    calls: &[Call],
    (m, grow): (&Affine, f32),
    size: (u32, u32),
) -> Pixmap {
    let mut out = Pixmap::new(size.0, size.1);
    let all = out.bounds();
    let mut canvas = renderer.paint(&mut out, all);
    calls[0].play(&mut canvas);
    calls::nudged(&calls[1..], m, grow, &mut canvas);
    drop(canvas);
    out
}

pub fn software(renderer: &mut Renderer, calls: &[Call], size: (u32, u32)) -> Pixmap {
    nudged(renderer, calls, (&Affine::IDENTITY, 0.0), size)
}

/// The largest distance of a pixel away from edges to what the software renderer paints if everything is moved or
/// enlarged by a few thousandths of a pixel, and how many values are more than `little` away. Where that changes much, no
/// result is more right than another.
pub fn beyond(
    renderer: &mut Renderer,
    calls: &[Call],
    right: &Pixmap,
    other: &Pixmap,
    little: u32,
) -> (u32, usize) {
    let size = (right.width(), right.height());
    let bytes = |p: &Pixmap| p.bytes().to_vec();
    let (mut low, mut high) = (bytes(right), bytes(right));
    let e = 1.0 / 256.0;
    let grow = [0.0, 1.0, -1.0, 2.0, -2.0, 0.0].into_iter().cycle();
    for ((dx, dy, k), grow) in [
        (e, 0.0, 1.0),
        (-e, 0.0, 1.0),
        (0.0, e, 1.0),
        (0.0, -e, 1.0),
        (e, e, 1.0),
        (-e, -e, 1.0),
        (e, -e, 1.0),
        (-e, e, 1.0),
        (0.0, 0.0, 1.0 + 1e-5),
        (0.0, 0.0, 1.0 - 1e-5),
        (0.2 * e, 0.3 * e, 1.0),
        (-0.3 * e, 0.2 * e, 1.0),
    ]
    .into_iter()
    .zip(grow)
    {
        let m = Affine::new(k, 0.0, 0.0, k, dx, dy);
        let near = nudged(renderer, calls, (&m, grow), size);
        for (i, v) in near.bytes().iter().enumerate() {
            low[i] = low[i].min(*v);
            high[i] = high[i].max(*v);
        }
    }
    let far = |(i, v): (usize, &u8)| {
        u32::from(low[i].saturating_sub(*v)).max(u32::from(v.saturating_sub(high[i])))
    };
    let worst = other.bytes().iter().enumerate().map(far).max();
    let many = other
        .bytes()
        .iter()
        .enumerate()
        .filter(|p| far(*p) > little)
        .count();
    (worst.unwrap_or(0), many)
}

pub fn is_wrong(d: &Difference) -> bool {
    d.mean > 0.75 || d.flat > 5
}

/// Paints calls with both, and says whether there is a difference that rounding doesn't explain.
pub fn differs(
    gpu: &Gpu,
    renderer: &mut Renderer,
    calls: &[Call],
    size: (u32, u32),
) -> Option<String> {
    let right = software(renderer, calls, size);
    let other = gpu.picture(size.0, size.1, |p| play(calls, p)).unwrap();
    let d = compare(&right, &other);
    if !is_wrong(&d) {
        return None;
    }
    // Strong blurs of what is behind something are computed with few pixels, the software renderer's with different ones.
    let strong = |than: f32| {
        let is = |c: &Call| matches!(c, Call::Backdrop(_, sigma) if *sigma > than);
        calls.iter().any(is)
    };
    let (little, most) = match () {
        () if strong(12.0) => (48, 72),
        () if strong(3.0) => (16, 40),
        () => (8, 40),
    };
    let (worst, many) = beyond(renderer, calls, &right, &other, little);
    (worst > most || many > 24).then(|| format!("{d:?}, beyond by {worst} in {many}"))
}

/// Size and calls of a random picture.
pub fn random_picture(seed: u64) -> ((u32, u32), Vec<Call>, bool) {
    let r = &mut Random::seed(seed);
    let size = match r.below(24) {
        0 => (1 + r.below(6) as u32, 1 + r.below(6) as u32),
        1 => (1, 1 + r.below(300) as u32),
        2 => (200 + r.below(200) as u32, 100 + r.below(200) as u32),
        3 => (700, 40),
        _ => (40 + r.below(60) as u32, 40 + r.below(50) as u32),
    };
    let wild = r.below(4) == 0;
    let most = [6, 20, 60][r.below(3)];
    let manner = Manner {
        size: size.0.max(size.1) as f32,
        wild,
        whole: r.below(3) == 0,
        calls: 1 + r.below(most),
    };
    let mut calls = vec![background(size.0, size.1)];
    if r.below(9) == 0 {
        // On nothing.
        calls[0] = Call::Transform(Affine::IDENTITY);
    }
    calls.extend(r.calls(&manner));
    (size, calls, wild)
}
