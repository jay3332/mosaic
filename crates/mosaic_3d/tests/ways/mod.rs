//! Both ways to paint a scene, for tests.
#![allow(dead_code)]

#[path = "../../../../ci/left_out.rs"]
mod left_out;

use mosaic_3d::{GpuPainter, Painter, Scene, Stats, View};
use mosaic_gpu::device::{Format, TextureInfo};
use mosaic_gpu::{Device, Gpu, Target};
use mosaic_paint::{IRect, Pixmap};

/// The driver to test, if there is one. `tests/vulkan.rs` has all of `same.rs` in it, with another one.
pub fn gpu() -> Option<Gpu> {
    #[cfg(not(any(target_arch = "wasm32", target_vendor = "apple")))]
    let made = if env!("CARGO_CRATE_NAME") == "vulkan" {
        Gpu::vulkan_through(|device| device)
    } else {
        Gpu::offscreen()
    };
    #[cfg(any(target_arch = "wasm32", target_vendor = "apple"))]
    let made = Gpu::offscreen();
    made.map_err(|reason| left_out::left_out(reason)).ok()
}

/// Paints with the device, reads the picture, and gives everything back: a painter that is dropped leaves it on the device,
/// and many scenes would fill that. Also says what it took.
fn paint(d: &mut dyn Device, scene: &mut Scene, view: &View) -> (Pixmap, Stats) {
    let mut painter = GpuPainter::new();
    let target = d.texture(&TextureInfo::new(view.width, view.height, Format::Rgba8));
    painter.begin_frame(d);
    painter.paint(d, scene, view, target).unwrap();
    let area = IRect {
        left: 0,
        top: 0,
        right: view.width as i32,
        bottom: view.height as i32,
    };
    let pixels = d.read(Target::Texture(target), area);
    d.free_texture(target);
    painter.trim(d);
    assert_eq!(d.check(), None);
    let picture = Pixmap::from_pixels(view.width, view.height, pixels).unwrap();
    (picture, painter.stats())
}

/// A picture that the card paints.
pub fn on_card(gpu: &Gpu, scene: &mut Scene, view: &View) -> Pixmap {
    with_stats(gpu, scene, view).0
}

/// The same, and what it took.
pub fn with_stats(gpu: &Gpu, scene: &mut Scene, view: &View) -> (Pixmap, Stats) {
    gpu.with_renderer(|r| paint(r.device(), scene, view))
        .unwrap()
}

/// The same picture in every way that there is here: that of the processor, and that of the card.
pub fn all(gpu: Option<&Gpu>, scene: &mut Scene, view: &View) -> Vec<Pixmap> {
    let mut out = vec![Painter::new().paint(scene, view)];
    out.extend(gpu.map(|gpu| on_card(gpu, scene, view)));
    out
}

/// Puts a picture into the folder that `PICTURES` names, if it does.
pub fn save(name: &str, picture: &Pixmap) {
    let Ok(folder) = std::env::var("PICTURES") else {
        return;
    };
    let file = mosaic_image::encode_png(&mosaic_image::Pixels {
        width: picture.width(),
        height: picture.height(),
        data: picture.bytes().to_vec(),
    });
    std::fs::write(format!("{folder}/{name}.png"), file.unwrap()).unwrap();
}

/// The mean difference of all numbers, and the share of pixels that differ by more than 8.
pub fn compare(a: &Pixmap, b: &Pixmap) -> (f64, f64) {
    let (mut sum, mut far) = (0_u64, 0_u64);
    for (a, b) in a.bytes().chunks(4).zip(b.bytes().chunks(4)) {
        let off = a.iter().zip(b).map(|(a, b)| u64::from(a.abs_diff(*b)));
        sum += off.clone().sum::<u64>();
        far += u64::from(off.max().unwrap_or(0) > 8);
    }
    let pixels = f64::from(a.width() * a.height());
    (sum as f64 / pixels / 4.0, far as f64 / pixels)
}
