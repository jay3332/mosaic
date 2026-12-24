//! x
mod random;
use mosaic_paint::*;
use random::{draw, things};
fn rss() -> usize { std::fs::read_to_string("/proc/self/statm").unwrap().split(' ').nth(1).unwrap().parse::<usize>().unwrap() / 256 }
#[test]
fn zz() {
    let things = things();
    let mut r = Renderer::new();
    let mut last = rss();
    for seed in 0..4000 {
        let mut pixmap = Pixmap::new(80, 64);
        let area = pixmap.bounds();
        draw(&mut r.paint(&mut pixmap, area), seed, seed % 2 == 0, true, &things);
        let now = rss();
        if now > last + 3 { eprintln!("{seed}: {last} -> {now} MB"); }
        last = last.max(now);
    }
}
