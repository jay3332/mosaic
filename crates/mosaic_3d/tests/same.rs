//! Both ways to paint a scene give the same picture.
#![cfg(feature = "gpu")]

#[path = "../../../ci/left_out.rs"]
mod left_out;
mod random;
mod scenes;

use left_out::left_out;
use std::sync::Arc;

use mosaic_3d::{
    Camera, Cover, Environment, GpuPainter, Lens, Light, Look, Many, Material, Mesh, Painter,
    Parts, Picture, Pictures, Place, Quality, Scene, Textures, Thing, Turn, Vec3, View, vec3,
};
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

/// The driver to test. `tests/vulkan.rs` has all of this in it, with another one.
fn gpu() -> Option<Gpu> {
    #[cfg(not(any(target_arch = "wasm32", target_vendor = "apple")))]
    let made = if env!("CARGO_CRATE_NAME") == "vulkan" {
        Gpu::vulkan_through(|device| device)
    } else {
        Gpu::offscreen()
    };
    #[cfg(any(target_arch = "wasm32", target_vendor = "apple"))]
    let made = Gpu::offscreen();
    made.map_err(|reason| left_out(reason)).ok()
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

/// Something flat gets no shadow of its own, wherever the light is and however far away the viewer. Seen from the light it can
/// have the same depth everywhere, and then nothing but how numbers are rounded says what is in front.
#[test]
fn flat_things_have_no_shadow() {
    let Some(gpu) = gpu() else { return };
    let mut wrong = Vec::new();
    for (size, away) in [(2.0, 3.0), (2.0, 300.0), (200.0, 300.0), (1e6, 3.0)] {
        let height = 0.5 * f32::min(size, away);
        for (tilt, turn) in [
            (0.0, 35.0),
            (1e-4, 0.0),
            (1e-3, 0.0),
            (0.02, 20.0),
            (0.5, 0.0),
        ] {
            let turn = Turn::around(vec3(1.0, 2.0, 3.0), turn);
            let to = turn.apply(vec3(tilt, -1.0, tilt * 0.6));
            let bright = 4.0 * height * height;
            let lights = [
                ("sun", Light::sun(to, 2.0)),
                ("point", Light::point(bright)),
                ("spot", Light::spot(to, 30.0, bright)),
            ];
            for (name, light) in lights {
                let [with, without] = [light, light.without_shadows()].map(|light| {
                    let mut scene = Scene::new();
                    let floor = Thing::Mesh(
                        Arc::new(Mesh::plane(size, size)),
                        Arc::new(Material::new(0x80_8080)),
                    );
                    let at = vec3(0.3, 0.7, 0.1);
                    let place = Place {
                        at,
                        turn,
                        ..Place::ORIGIN
                    };
                    scene.add(floor, place);
                    scene.add(light, at - to * height);
                    let mut camera = Camera::looking(at + vec3(0.4, 0.7, 0.6) * away, at);
                    if away > size * 2.0 {
                        camera.lens = Lens::Parallel(size * 1.2);
                    }
                    let view = View::new(100, 80, camera);
                    let on_card = gpu
                        .with_renderer(|r| paint(r.device(), &mut scene, &view))
                        .unwrap();
                    [Painter::new().paint(&mut scene, &view), on_card]
                });
                for (i, painter) in ["processor", "card"].iter().enumerate() {
                    let (mean, far) = compare(&with[i], &without[i]);
                    // Stripes make at least ten times as much. One pixel at a corner may be off by 1 or 2.
                    if mean > 0.001 {
                        let far = far * 100.0;
                        wrong.push(format!(
                            "{name}, {size} from {away}, {tilt}, {painter}: {far:.1} %"
                        ));
                    }
                }
            }
        }
    }
    assert_eq!(wrong, [""; 0]);
}

/// Things without any thickness are lit from the side that is seen, whatever sign the 0 has that is their determinant.
#[test]
fn flat_things() {
    let Some(gpu) = gpu() else { return };
    let mut scene = Scene::new();
    let ball = Arc::new(Mesh::sphere(0.45));
    let gray = Arc::new(Material::new(0x90_9090));
    for i in 0..12 {
        let place = Place {
            at: vec3((i % 4) as f32 - 1.5, (i / 4) as f32 - 1.0, 0.0),
            turn: Turn::y(40.0) * Turn::x(-40.0) * Turn::z(i as f32 * 30.0),
            scale: vec3(-1.0, 1.0, 0.0),
        };
        scene.add((ball.clone(), gray.clone()), place);
    }
    scene.add(Light::sun(vec3(-0.3, -0.5, -1.0), 2.0), Place::ORIGIN);
    let camera = Camera::looking(vec3(0.0, 0.0, 5.0), Vec3::ZERO);
    let view = View::new(240, 180, camera);
    assert_eq!(check(&gpu, "flat", &mut scene, &view, 0.01), None);
}

/// Triangles that are a few pixels large: what depends on the next pixel is right where they meet, too.
#[test]
fn small_triangles() {
    const SIDE: u32 = 41;
    let Some(gpu) = gpu() else { return };
    let grid = |bend: f32| {
        let corners = (0..=SIDE).flat_map(|y| (0..=SIDE).map(move |x| [x, y]));
        let positions = corners.map(|p| {
            let [x, y] = p.map(|v| v as f32 / SIDE as f32 * 1.8 - 0.9);
            vec3(x, y, 0.0)
        });
        let positions: Vec<Vec3> = positions.collect();
        let square = |i: u32| {
            let a = i / SIDE * (SIDE + 1) + i % SIDE;
            let b = a + SIDE + 1;
            [a, a + 1, b + 1, a, b + 1, b]
        };
        let mesh = Mesh::new(Parts {
            normals: positions.iter().map(|&p| p * bend + Vec3::Z).collect(),
            // A bit more than two pixels of the texture for one of the picture.
            uvs: positions.iter().map(|p| [p.x * 105.0, 0.0]).collect(),
            indices: (0..SIDE * SIDE).flat_map(square).collect(),
            positions,
            ..Parts::default()
        });
        mesh.unwrap()
    };
    // Its smaller version, which is the right one here, is gray everywhere.
    let lines = Picture {
        width: 2,
        height: 1,
        pixels: vec![[0, 0, 0, 255], [255; 4]],
    };
    let pictures = Pictures {
        color: Some(&lines),
        ..Pictures::default()
    };
    let fine = Material {
        plain: true,
        textures: Textures::pack(&pictures, true, Look::default()).unwrap(),
        ..Material::default()
    };
    let shiny = Material {
        roughness: 0.0,
        metal: 1.0,
        ..Material::default()
    };
    let mut wrong = Vec::new();
    for (name, mesh, material) in [("fine", grid(0.0), fine), ("shiny", grid(0.5), shiny)] {
        let mut scene = Scene::new();
        scene.add(
            (Arc::new(mesh), Arc::new(material)),
            Place::ORIGIN.turned(Turn::z(10.0)),
        );
        scene.add(Light::sun(-Vec3::Z, 0.01), Place::ORIGIN);
        let mut camera = Camera::looking(vec3(0.0, 0.0, 5.0), Vec3::ZERO);
        camera.lens = Lens::Parallel(2.0);
        let view = View::new(200, 200, camera);
        wrong.extend(check(&gpu, name, &mut scene, &view, 0.001));
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// As many vertices as 16 bits can count, and the last of them in the first triangles: whatever goes wrong there is wrong in
/// all others.
#[test]
fn as_many_vertices_as_16_bits_count() {
    let Some(gpu) = gpu() else { return };
    let corners = (0..256).flat_map(|y| (0..256).map(move |x| [x, y]));
    let positions = corners.map(|p| {
        let [x, y] = p.map(|v| v as f32 / 255.0 * 1.6 - 0.8);
        vec3(x, y, 0.0)
    });
    let positions: Vec<Vec3> = positions.collect();
    let square = |i: u32| {
        let a = i / 255 * 256 + i % 255;
        [a, a + 1, a + 257, a, a + 257, a + 256]
    };
    let mesh = Mesh::new(Parts {
        normals: vec![Vec3::Z; positions.len()],
        indices: (0..255 * 255).rev().flat_map(square).collect(),
        positions,
        ..Parts::default()
    });
    let mesh = mesh.unwrap();
    assert_eq!((mesh.vertices().len(), mesh.indices()[2]), (65536, 65535));
    let mut scene = Scene::new();
    let gray = Material::new(0x90_9090);
    scene.add((Arc::new(mesh), Arc::new(gray)), Place::ORIGIN);
    scene.add(Light::sun(-Vec3::Z, 2.0), Place::ORIGIN);
    let camera = Camera::looking(vec3(0.0, 0.0, 3.0), Vec3::ZERO);
    let view = View::new(200, 200, camera);
    let wrong = check(&gpu, "many vertices", &mut scene, &view, 0.01);
    assert_eq!(wrong, None);
}

/// Copies of a mesh that are seen through each other, and each of them through itself.
#[test]
fn clear_things_in_a_row() {
    let Some(gpu) = gpu() else { return };
    let half = Material {
        cover: Cover::Partly,
        both_sides: true,
        color: [1.0, 1.0, 1.0, 0.5],
        roughness: 0.5,
        ..Material::default()
    };
    let glass = Material {
        cover: Cover::Glass,
        color: [0.2, 0.2, 0.2, 0.0],
        ..half.clone()
    };
    let rose = Material {
        color: [0.25, 0.2, 0.2, 0.0],
        ..glass.clone()
    };
    let white = [[1.0; 4]; 3];
    let colors = [
        [1.0, 0.1, 0.1, 1.0],
        [0.1, 1.0, 0.1, 1.0],
        [0.1, 0.1, 1.0, 1.0],
    ];
    let mut wrong = Vec::new();
    for (name, mesh, material, colors, tilt) in [
        ("balls", Mesh::sphere(0.7), &half, colors, 0.0),
        // Every other one is seen from behind.
        ("panels", Mesh::panel(1.4, 1.4), &half, colors, 0.0),
        // A part of the front of a ring is behind another part of it.
        ("rings", Mesh::torus(0.7, 0.2), &glass, white, 15.0),
        ("rose rings", Mesh::torus(0.7, 0.2), &rose, white, 15.0),
    ] {
        let mut scene = Scene::new();
        scene.set_environment(Some(Environment::studio()), 0.7, 0.0);
        scene.add(Light::sun(vec3(-0.4, -1.0, -0.6), 1.0), Place::ORIGIN);
        let places = (0..9).map(|i| {
            let at = i as f32 - 4.0;
            let turn = Turn::y(at * 5.0 + 180.0 * (i % 2) as f32) * Turn::x(tilt);
            let place = Place::at(at * 0.3, at * 0.1, at * 0.4).turned(turn);
            (place, colors[i as usize % 3])
        });
        let many = Many {
            mesh: Arc::new(mesh),
            material: Arc::new(material.clone()),
            places: places.collect(),
            facing: false,
        };
        scene.add(Thing::Many(Arc::new(many)), Place::ORIGIN);
        let camera = Camera::looking(vec3(0.0, 0.0, 7.0), Vec3::ZERO);
        let view = View::new(240, 160, camera);
        wrong.extend(check(&gpu, name, &mut scene, &view, 0.01));
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// Scenes from numbers: as many as `SCENES` says, beginning with `SEED`. Without these, there are two more, of very large and very small things, whose
/// normals need `direction` in `scene.vert` and `unit` in `shade.glsl`.
#[test]
fn random_scenes_are_the_same() {
    let number = |name| std::env::var(name).ok().map(|v| v.parse().unwrap());
    let (seed, scenes): (Option<u64>, Option<u64>) = (number("SEED"), number("SCENES"));
    let more: &[u64] = match (seed, scenes) {
        (None, None) => &[148, 645],
        _ => &[],
    };
    let first = seed.unwrap_or(0);
    let Some(gpu) = gpu() else { return };
    let mut wrong = Vec::new();
    for seed in (first..first + scenes.unwrap_or(40)).chain(more.iter().copied()) {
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
    use mosaic_3d::{Background, Model, Playing};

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
