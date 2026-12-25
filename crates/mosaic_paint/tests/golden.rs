//! Compares scenes with stored pictures, byte by byte, for every set of kernels, both orders of the colors, and every way
//! to paint.
//!
//! To accept new pictures after looking at them, run this with `MOSAIC_BLESS=1`. A new scene needs an empty file and a
//! place in `GOLDEN` first. `tests/compare.sh` shows how scenes differ from what Chromium paints.

#![cfg(feature = "png")]

mod orders;
mod scenes;

use std::path::PathBuf;

use mosaic_paint::kernels::Kernels;
use mosaic_paint::{IRect, Painter, ParallelRenderer, Pixmap, Renderer, png};
use orders::Window;
use scenes::{HEIGHT, Scene, WIDTH};

macro_rules! golden {
    ($($name:ident)*) => {
        [$((stringify!($name), include_bytes!(concat!("golden/", stringify!($name), ".png")))),*]
    };
}

/// The stored pictures. They are part of the program because it also runs where there are no files.
static GOLDEN: [(&str, &[u8]); 41] = golden! {
    rects fractions rounded four_radii borders border_sides border_colors border_corners dashed_corners dashed dotted shadow_card shadow_large
    shadow_shapes    shadow_inset linear_gradients gradient_stops radial_gradients conic_gradients button fills line_caps line_joins
    curved_lines dashed_lines gradient_line image_same_size image_larger image_smaller glyphs gradient_glyphs
    clip_rounded clips_in_clips layer_opacity layer_blur backdrop_blur blend_modes rotated scaled rotated_details
    list
};

/// Writes new pictures.
fn bless() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden");
    for scene in scenes::all() {
        let file = png::encode(&paint(&scene, &mut Renderer::new()));
        let path = PathBuf::from(dir).join(scene.name).with_extension("png");
        std::fs::write(path, file).unwrap();
    }
}

fn paint(scene: &Scene, renderer: &mut Renderer) -> Pixmap {
    let mut pixmap = Pixmap::new(WIDTH, HEIGHT);
    let area = pixmap.bounds();
    orders::paint(renderer, &mut pixmap, area, |p| scenes::paint(scene, p));
    pixmap
}

/// Says where two pictures differ, if they do.
fn difference(a: &Pixmap, b: &Pixmap) -> Option<String> {
    let mut wrong = (0..)
        .zip(a.pixels().iter().zip(b.pixels()))
        .filter(|(_, (a, b))| a != b);
    let (i, (a, b)) = wrong.next()?;
    let (x, y) = (i % WIDTH, i / WIDTH);
    Some(format!(
        "{} pixels, first {x} {y}: {a:08x} and {b:08x}",
        1 + wrong.count()
    ))
}

#[test]
fn scenes_match_the_stored_pictures() {
    if std::env::var_os("MOSAIC_BLESS").is_some() {
        return bless();
    }
    let mut problems = Vec::new();
    let scenes = scenes::all();
    assert_eq!(scenes.len(), GOLDEN.len());
    for (scene, (name, file)) in scenes.into_iter().zip(GOLDEN) {
        assert_eq!(scene.name, name);
        let expected = png::decode(file).unwrap();
        for k in Kernels::available() {
            // The second time, everything that is kept from one frame to the next is in use.
            let mut renderer = Renderer::with_kernels(k);
            for round in 0..2 {
                if let Some(d) = difference(&paint(&scene, &mut renderer), &expected) {
                    problems.push(format!("{} ({}, {round}): {d}", scene.name, k.name()));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn parts_equal_the_whole() {
    let mut renderer = Renderer::new();
    let mut parallel = ParallelRenderer::new(3);
    for scene in scenes::all() {
        let expected = paint(&scene, &mut renderer);
        let mut banded = Pixmap::new(WIDTH, HEIGHT);
        let bounds = banded.bounds();
        parallel.paint(&mut banded, bounds, &|p| scenes::paint(&scene, p));
        assert_eq!(difference(&banded, &expected), None, "{}", scene.name);
        let mut window = Window::new(&Pixmap::new(WIDTH, HEIGHT));
        parallel.paint(window.target(), bounds, &|p| scenes::paint(&scene, p));
        let banded = window.pixmap();
        assert_eq!(difference(&banded, &expected), None, "{}", scene.name);
        if scene.name == "backdrop_blur" {
            // Needs everything behind the shape.
            continue;
        }
        let mut pixmap = Pixmap::new(WIDTH, HEIGHT);
        for y in (0..HEIGHT as i32).step_by(37) {
            for x in (0..WIDTH as i32).step_by(29) {
                let part = IRect::new(x, y, 29, 37);
                orders::paint(&mut renderer, &mut pixmap, part, |p| {
                    scenes::paint(&scene, p);
                });
            }
        }
        assert_eq!(
            difference(&pixmap, &expected),
            None,
            "{} in parts",
            scene.name
        );
    }
}

#[test]
fn nothing_outside_the_part_changes() {
    let part = IRect::new(40, 30, 71, 53);
    for scene in scenes::all() {
        let mut pixmap = Pixmap::new(WIDTH, HEIGHT);
        pixmap.pixels_mut().fill(0x8012_3456);
        let mut renderer = Renderer::new();
        let mut canvas = renderer.paint(&mut pixmap, part);
        scenes::paint(&scene, &mut canvas);
        assert!(part.contains(&canvas.touched()));
        assert!(part.contains(&canvas.clip_bounds()));
        drop(canvas);
        for (y, row) in (0..).zip(pixmap.pixels().as_chunks::<{ WIDTH as usize }>().0) {
            for (x, &p) in (0..).zip(row) {
                if !part.contains(&IRect::new(x, y, 1, 1)) {
                    assert_eq!(p, 0x8012_3456, "{} {x} {y}", scene.name);
                }
            }
        }
    }
}
