//! Both ways to paint a scene give the same picture.
#![cfg(feature = "gpu")]

mod random;
mod scenes;

use mosaic_3d::{GpuPainter, Painter, Quality, Scene, View};
use mosaic_gpu::Gpu;
use mosaic_gpu::device::{Format, TextureInfo};
use mosaic_gpu::{Device, Target};
use mosaic_paint::{IRect, Pixmap};

/// Paints with the device, reads the picture, and gives everything back: a painter that is dropped leaves it on the device,
/// and many scenes would fill that.
fn paint(d: &mut dyn Device, scene: &mut Scene, view: &View) -> Pixmap {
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

/// Paints a scene in both ways. Gives the name if the pictures differ too much, or in more than this part of the pixels.
fn check(gpu: &Gpu, name: &str, scene: &mut Scene, view: &View, most: f64) -> Option<String> {
    let right = Painter::new().paint(scene, view);
    let is = gpu
        .with_renderer(|r| paint(r.device(), scene, view))
        .unwrap();
    let (mean, far) = compare(&right, &is);
    println!(
        "{name}: {mean:.3} of 255 on average, {:.2} % differ",
        far * 100.0
    );
    save(name, &right);
    save(&format!("{name}-gpu"), &is);
    (mean > 0.6 || far > most).then(|| name.to_owned())
}

fn gpu() -> Option<Gpu> {
    Gpu::offscreen()
        .map_err(|reason| eprintln!("skipped: {reason}"))
        .ok()
}

#[test]
fn pictures_are_the_same() {
    let Some(gpu) = gpu() else { return };
    let mut wrong = Vec::new();
    for (name, scene) in scenes::ALL {
        let (mut scene, mut view) = scene();
        (view.width, view.height) = (view.width / 2, view.height / 2);
        for quality in [Quality::LOW, Quality::MEDIUM] {
            view.quality = quality;
            wrong.extend(check(&gpu, name, &mut scene, &view, 0.01));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// Scenes from numbers: as many as `SCENES` says, beginning with `SEED`.
#[test]
fn random_scenes_are_the_same() {
    let number = |name, other| std::env::var(name).map_or(other, |v| v.parse().unwrap());
    let (first, count) = (number("SEED", 0), number("SCENES", 40));
    let Some(gpu) = gpu() else { return };
    let mut wrong = Vec::new();
    for seed in first..first + count {
        let (mut scene, view) = random::scene(seed);
        wrong.extend(check(
            &gpu,
            &format!("random {seed}"),
            &mut scene,
            &view,
            0.03,
        ));
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// Every model in the folder that `MODELS` names, such as that of Khronos: github.com/KhronosGroup/glTF-Sample-Assets.
#[test]
#[cfg(feature = "gltf")]
fn models_are_the_same() {
    use mosaic_3d::{Background, Camera, Environment, Light, Model, Place, Playing, Thing, vec3};
    use std::sync::Arc;

    let Ok(folder) = std::env::var("MODELS") else {
        return;
    };
    let Some(gpu) = gpu() else { return };
    let mut open = vec![std::path::PathBuf::from(folder)];
    let mut wrong = Vec::new();
    while let Some(path) = open.pop() {
        if path.is_dir() {
            open.extend(std::fs::read_dir(path).unwrap().map(|e| e.unwrap().path()));
            continue;
        }
        if !path.extension().is_some_and(|e| e == "glb" || e == "gltf") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let folder = path.parent().unwrap();
        let name = path.file_stem().unwrap().to_string_lossy();
        let model = match Model::from_gltf(&bytes, |n| std::fs::read(folder.join(n)).ok()) {
            Ok(model) => Arc::new(model),
            Err(reason) => {
                println!("{name}: {reason}");
                continue;
            }
        };
        let playing = model
            .clips()
            .first()
            .map(|c| Playing::new(0, c.length() * 0.4));
        let mut scene = Scene::new();
        let playing = playing.into_iter().collect();
        scene.add(Thing::Model(model, playing), Place::ORIGIN);
        scene.set_environment(Some(Environment::studio()), 0.7, 0.0);
        scene.add(Light::sun(vec3(-0.4, -1.0, -0.6), 1.0), Place::ORIGIN);
        let camera = Camera::showing(&scene.bounds(), vec3(-0.4, -0.35, -1.0), 35.0);
        let mut view = View::new(480, 360, camera);
        view.background = Background::Environment(0.3);
        view.quality = Quality::MEDIUM;
        // Fine reliefs in very bright light turn small differences into large ones.
        wrong.extend(check(&gpu, &name, &mut scene, &view, 0.03));
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
