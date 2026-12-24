//! How long pictures take: `bench [<name>]`. Each line has the middle of several runs, in milliseconds.

use std::time::Instant;

use mosaic_3d::{Painter, Quality};

#[path = "../tests/scenes/mod.rs"]
mod scenes;

fn middle(runs: usize, mut run: impl FnMut()) -> f64 {
    let mut times: Vec<f64> = (0..runs)
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[runs / 2]
}

fn main() {
    let only = std::env::args().nth(1);
    println!("scene       size  quality  threads  picture  with shadows");
    for (name, scene) in scenes::ALL {
        if only.as_ref().is_some_and(|only| only != name) {
            continue;
        }
        let (mut scene, mut view) = scene();
        for (what, quality) in [
            ("low", Quality::LOW),
            ("medium", Quality::MEDIUM),
            ("high", Quality::HIGH),
        ] {
            view.quality = quality;
            for threads in [1, 4] {
                let mut painter = Painter::new();
                painter.paint_with(&mut scene, &view, threads);
                let again = middle(5, || {
                    painter.paint_with(&mut scene, &view, threads);
                });
                let first = middle(5, || {
                    Painter::new().paint_with(&mut scene, &view, threads);
                });
                println!(
                    "{name:8} {:4}x{:<3}  {what:7} {threads:8} {again:8.1} {first:13.1}",
                    view.width, view.height
                );
            }
        }
    }
}
