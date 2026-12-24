//! Both ways to paint a scene give the same picture.
#![cfg(feature = "gpu")]

mod scenes;

use mosaic_3d::{GpuPainter, Painter, Quality, Scene, View};
use mosaic_gpu::Gpu;
use mosaic_gpu::device::{Format, TextureInfo};
use mosaic_gpu::{Device, Target};
use mosaic_paint::{IRect, Pixmap};

/// Paints with the device, and reads the picture.
fn paint(painter: &mut GpuPainter, d: &mut dyn Device, scene: &mut Scene, view: &View) -> Pixmap {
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
    assert_eq!(d.check(), None);
    Pixmap::from_pixels(view.width, view.height, pixels).unwrap()
}

fn save(name: &str, picture: &Pixmap) {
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
fn compare(a: &Pixmap, b: &Pixmap) -> (f64, f64) {
    let (mut sum, mut far) = (0_u64, 0_u64);
    for (a, b) in a.bytes().chunks(4).zip(b.bytes().chunks(4)) {
        let off = a.iter().zip(b).map(|(a, b)| u64::from(a.abs_diff(*b)));
        sum += off.clone().sum::<u64>();
        far += u64::from(off.max().unwrap_or(0) > 8);
    }
    let pixels = f64::from(a.width() * a.height());
    (sum as f64 / pixels / 4.0, far as f64 / pixels)
}

#[test]
fn pictures_are_the_same() {
    let gpu = match Gpu::offscreen() {
        Ok(gpu) => gpu,
        Err(reason) => return eprintln!("skipped: {reason}"),
    };
    let mut wrong = Vec::new();
    for (name, scene) in scenes::ALL {
        let (mut scene, mut view) = scene();
        (view.width, view.height) = (view.width / 2, view.height / 2);
        view.quality = Quality::MEDIUM;
        let right = Painter::new().paint(&mut scene, &view);
        let is = gpu
            .with_renderer(|r| paint(&mut GpuPainter::new(), r.device(), &mut scene, &view))
            .unwrap();
        let (mean, far) = compare(&right, &is);
        println!(
            "{name}: {mean:.3} of 255 on average, {:.2} % differ",
            far * 100.0
        );
        save(name, &right);
        save(&format!("{name}-gpu"), &is);
        if mean > 0.6 || far > 0.01 {
            wrong.push(name);
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
