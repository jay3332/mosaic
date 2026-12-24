//! Paints some scenes into PNG files, into the folder given as the first argument.

use std::time::Instant;

use mosaic_3d::{Painter, Quality};

#[path = "../tests/scenes/mod.rs"]
mod scenes;

fn main() {
    let folder = std::env::args().nth(1).expect("a folder");
    let mut painter = Painter::new();
    for (name, scene) in scenes::ALL {
        let (mut scene, mut view) = scene();
        view.quality = Quality::HIGH;
        let start = Instant::now();
        let picture = painter.paint(&mut scene, &view);
        let first = start.elapsed();
        let start = Instant::now();
        painter.paint(&mut scene, &view);
        println!("{name}: {first:.1?}, again {:.1?}", start.elapsed());
        let file = mosaic_image::encode_png(&mosaic_image::Pixels {
            width: picture.width(),
            height: picture.height(),
            data: picture.bytes().to_vec(),
        })
        .unwrap();
        std::fs::write(format!("{folder}/{name}.png"), file).unwrap();
    }
}
