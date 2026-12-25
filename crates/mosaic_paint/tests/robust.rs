//! Throws random and senseless calls at the renderer. Nothing may panic, and all ways to paint must agree.

mod orders;
mod random;

use mosaic_paint::kernels::Kernels;
use mosaic_paint::{IRect, Painter, Pixmap, Renderer};
use random::{Random, draw, things};

const AREA: IRect = IRect::new(0, 0, 80, 64);
/// Renderers keep memory, and some of these pictures need a lot. After this many, new ones are made.
const PICTURES: u64 = 400;

fn paint(renderer: &mut Renderer, area: IRect, draw: &dyn Fn(&mut dyn Painter)) -> Pixmap {
    let mut pixmap = Pixmap::new(AREA.width() as u32, AREA.height() as u32);
    pixmap.pixels_mut().fill(0xff30_60a0);
    orders::paint(renderer, &mut pixmap, area, draw);
    pixmap
}

#[test]
fn all_kernels_agree_and_nothing_panics() {
    let things = things();
    let mut renderers = Vec::new();
    for seed in 0..4000 {
        if seed % PICTURES == 0 {
            renderers = Kernels::available().map(Renderer::with_kernels).collect();
        }
        let mut expected: Option<Pixmap> = None;
        for renderer in &mut renderers {
            let draw = |p: &mut dyn Painter| draw(p, seed, seed % 2 == 0, true, &things);
            let pixmap = paint(renderer, AREA, &draw);
            for p in pixmap.pixels() {
                let [r, g, b, a] = p.to_le_bytes();
                assert!(
                    r <= a && g <= a && b <= a,
                    "{seed}: {p:08x} is not premultiplied"
                );
            }
            match &expected {
                None => expected = Some(pixmap),
                Some(e) => assert!(e.pixels() == pixmap.pixels(), "{seed}"),
            }
        }
    }
}

#[test]
fn parts_equal_the_whole() {
    let things = things();
    let (mut a, mut b) = (Renderer::new(), Renderer::new());
    for seed in 0..3000 {
        if seed % PICTURES == 0 {
            (a, b) = (Renderer::new(), Renderer::new());
        }
        let draw = |p: &mut dyn Painter| draw(p, seed, seed % 4 == 0, false, &things);
        let whole = paint(&mut a, AREA, &draw);
        let mut parts = Pixmap::new(AREA.width() as u32, AREA.height() as u32);
        parts.pixels_mut().fill(0xff30_60a0);
        let mut random = Random(seed + 1);
        let (x, y) = (random.below(80) as i32, random.below(64) as i32);
        for part in [
            IRect::new(0, 0, x, y),
            IRect::new(x, 0, 80 - x, y),
            IRect::new(0, y, x, 64 - y),
            IRect::new(x, y, 80 - x, 64 - y),
        ] {
            orders::paint(&mut b, &mut parts, part, draw);
        }
        if parts.pixels() != whole.pixels() {
            let mut pairs = parts.pixels().iter().zip(whole.pixels());
            let i = pairs.position(|(a, b)| a != b).unwrap();
            let (a, b) = (parts.pixels()[i], whole.pixels()[i]);
            panic!(
                "{seed}, split at {x} {y}: {} {}: {a:08x} {b:08x}",
                i % 80,
                i / 80
            );
        }
    }
}

#[test]
fn opaque_pictures_stay_opaque() {
    let things = things();
    let mut renderer = Renderer::new();
    for seed in 0..1000 {
        let draw = |p: &mut dyn Painter| draw(p, seed, false, true, &things);
        let pixmap = paint(&mut renderer, AREA, &draw);
        assert!(pixmap.pixels().iter().all(|p| p >> 24 == 255), "{seed}");
    }
}
