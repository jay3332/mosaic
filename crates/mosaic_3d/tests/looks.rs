//! What pictures show, in both ways to paint them.
#![cfg(feature = "gpu")]

mod ways;

use std::sync::Arc;

use mosaic_3d::*;
use mosaic_paint::{Pixmap, Rect};

type Part = (Arc<Mesh>, Arc<Material>);

fn part(mesh: Mesh, material: Material) -> Part {
    (Arc::new(mesh), Arc::new(material))
}

fn with_opacity(mut material: Material, opacity: f32) -> Material {
    material.color[3] = opacity;
    material
}

fn view(from: Vec3) -> View {
    View {
        background: Background::Color([0.9, 0.95, 1.0, 1.0]),
        ..View::new(160, 120, Camera::looking(from, Vec3::ZERO))
    }
}

fn pixel(p: &Pixmap, x: f32, y: f32) -> [u8; 4] {
    let at = (y as u32 * p.width() + x as u32) as usize;
    p.pixels()[at].to_le_bytes()
}

/// Each pixel of something that isn't there completely is a mixture of the picture with it and the one without it. So nothing
/// of its inside shows through.
#[test]
fn opacity_mixes_pictures() {
    let color = Material::new;
    let two_sides = |c| Material {
        both_sides: true,
        ..Material::new(c)
    };
    let holes = Material {
        cover: Cover::Cut(0.5),
        textures: Textures::pack(
            &Pictures {
                color: Some(&Picture {
                    width: 4,
                    height: 4,
                    pixels: (0..16)
                        .map(|i| [200, 40, 90, if i % 3 == 0 { 0 } else { 255 }])
                        .collect(),
                }),
                ..Pictures::default()
            },
            false,
            Look {
                sharp: true,
                ..Look::default()
            },
        )
        .unwrap(),
        ..two_sides(0xff_ffff)
    };
    let open = |mesh: Mesh| {
        // Without what it knows about itself.
        let v = mesh.vertices();
        let parts = Parts {
            positions: v.iter().map(|v| v.at).collect(),
            normals: v.iter().map(|v| v.normal).collect(),
            indices: mesh.indices().to_vec(),
            ..Parts::default()
        };
        Mesh::new(parts).unwrap()
    };
    // Things in things: a ball around boxes and a ring, with a rod through all of them.
    let group = vec![
        (part(Mesh::sphere(1.0), color(0xd0_5030)), Vec3::ZERO),
        (
            part(Mesh::cuboid(0.7, 0.7, 0.7), color(0x30_60d0)),
            vec3(0.3, 0.1, 0.0),
        ),
        (
            part(Mesh::torus(1.1, 0.15), color(0x40_a050)),
            vec3(0.0, 0.2, 0.1),
        ),
        (
            part(Mesh::cylinder(0.1, 3.0), color(0x20_2020)),
            vec3(-0.2, 0.0, 0.4),
        ),
        (
            part(Mesh::panel(1.4, 1.0), two_sides(0xe0_d040)),
            vec3(0.4, -0.3, 0.9),
        ),
    ];
    let alone = |mesh, material| vec![(part(mesh, material), Vec3::ZERO)];
    let all = [
        ("group", group),
        ("ball", alone(Mesh::sphere(1.0), color(0xd0_5030))),
        ("ball without a recipe", {
            alone(open(Mesh::sphere(1.0)), color(0xd0_5030))
        }),
        ("ring", alone(Mesh::torus(0.9, 0.3), color(0x40_a050))),
        ("open", alone(Mesh::disc(1.0, 0.4), two_sides(0x40_a050))),
        ("holes", alone(Mesh::cuboid(1.2, 1.2, 1.2), holes)),
        (
            "two sides",
            alone(Mesh::cuboid(1.2, 1.2, 1.2), two_sides(0x40_80f0)),
        ),
    ];
    let gpu = ways::gpu();
    for (name, things) in all {
        let mut scene = Scene::new();
        scene.set_environment(Some(Environment::studio()), 0.6, 0.0);
        scene.add(Light::sun(vec3(-1.0, -1.5, -0.6), 2.0), Place::ORIGIN);
        let behind = part(Mesh::cuboid(1.0, 1.0, 1.0), color(0x90_9060));
        scene.add(behind, vec3(0.7, 0.5, -2.0));
        // One thing in it is in something of its own.
        let group = scene.add(Thing::Group, Place::ORIGIN.turned(Turn::y(25.0)));
        let inner = scene
            .add_to(group, Thing::Group, vec3(0.0, 0.1, 0.0))
            .unwrap();
        for (i, (thing, at)) in things.into_iter().enumerate() {
            scene.add_to([group, inner][i % 2], thing, at).unwrap();
        }
        let mut view = view(vec3(1.0, 1.8, 4.0));
        // Shadows of something that is half there are made of dots.
        view.quality.shadows = 0;
        let whole = ways::all(gpu.as_ref(), &mut scene, &view);
        scene.set_visible(group, false);
        let without = ways::all(gpu.as_ref(), &mut scene, &view);
        scene.set_visible(group, true);
        for opacity in [0.0, 0.2, 0.5, 0.9] {
            scene.set_opacity(group, opacity);
            let half = ways::all(gpu.as_ref(), &mut scene, &view);
            for (way, picture) in half.iter().enumerate() {
                ways::save(&format!("{name} {opacity} {way}"), picture);
                let both = whole[way].bytes().iter().zip(without[way].bytes());
                let mut off = 0;
                for ((&a, &b), &is) in both.zip(picture.bytes()) {
                    let right = f32::from(a) * opacity + f32::from(b) * (1.0 - opacity);
                    // Every sample is rounded, and then their mean.
                    off += u32::from((f32::from(is) - right).abs() > 2.0);
                }
                // Where two surfaces cross, a sample may get both.
                assert!(
                    off < 20,
                    "{name}, {opacity}, {way}: {off} numbers are wrong"
                );
            }
        }
    }
}

/// What can be seen through, and groups in groups, get less by all that they are in.
#[test]
fn opacity_of_what_is_clear() {
    let gpu = ways::gpu();
    let glass = |opacity: f32, cover| Material {
        cover,
        plain: true,
        ..with_opacity(Material::new(0x20_40c0), opacity)
    };
    let mut scene = Scene::new();
    let outer = scene.add(Thing::Group, Place::ORIGIN);
    let inner = scene.add_to(outer, Thing::Group, Place::ORIGIN).unwrap();
    let id = scene
        .add_to(
            inner,
            part(Mesh::panel(9.0, 9.0), glass(0.5, Cover::Partly)),
            Place::ORIGIN,
        )
        .unwrap();
    let view = view(vec3(0.0, 0.0, 3.0));
    let look = |scene: &mut Scene| {
        let all = ways::all(gpu.as_ref(), scene, &view);
        let middle = all.iter().map(|p| pixel(p, 80.0, 60.0));
        middle.collect::<Vec<_>>()
    };
    let mix = |opacity: f32| -> [f32; 4] {
        let (below, above) = ([0.9, 0.95, 1.0, 1.0], [32.0, 64.0, 192.0, 255.0]);
        std::array::from_fn(|i| below[i] * 255.0 * (1.0 - opacity) + above[i] * opacity)
    };
    let near = |all: Vec<[u8; 4]>, right: [f32; 4]| {
        for is in all {
            let off = is.iter().zip(right).map(|(&a, b)| (f32::from(a) - b).abs());
            assert!(off.fold(0.0, f32::max) <= 1.5, "{is:?}, not {right:?}");
        }
    };
    near(look(&mut scene), mix(0.5));
    scene.set_opacity(outer, 0.8);
    near(look(&mut scene), mix(0.4));
    scene.set_opacity(inner, 0.5);
    near(look(&mut scene), mix(0.2));
    scene.set_opacity(id, 0.5);
    near(look(&mut scene), mix(0.1));
    // Glass that isn't there tints nothing.
    let glass = part(Mesh::panel(9.0, 9.0), glass(1.0, Cover::Glass));
    scene.set_thing(id, glass);
    near(look(&mut scene), mix(0.2));
    // Not a number is nothing.
    scene.set_opacity(outer, f32::NAN);
    near(look(&mut scene), mix(0.0));
}

/// Shadows without anything that they fall on: as dark as on white paper, and nothing where there is light.
#[test]
fn only_shadows() {
    let gpu = ways::gpu();
    let mut scene = Scene::new();
    let floor = |opacity: f32, plain| {
        let material = Material {
            cover: Cover::Shadow,
            plain,
            ..with_opacity(Material::new(0xff_0000), opacity)
        };
        part(Mesh::plane(6.0, 6.0), material)
    };
    let id = scene.add(floor(1.0, false), vec3(0.0, -0.5, 0.0));
    scene.add(
        part(Mesh::cuboid(1.0, 1.0, 1.0), Material::new(0xff_ffff)),
        Place::ORIGIN,
    );
    scene.add(Light::sun(vec3(-1.0, -1.0, 0.0), 3.0), Place::ORIGIN);
    // Between the sun and the place that stays bright. It casts no shadow itself.
    let mut ball = floor(1.0, false);
    ball.0 = Arc::new(Mesh::sphere(0.4));
    scene.add(ball, vec3(2.0, 0.5, 1.0));
    scene.set_environment(Some(Environment::even(Vec3::splat(0.3))), 1.0, 0.0);
    let mut view = view(vec3(-0.6, 4.0, 3.0));
    view.background = Background::Clear;
    // In the middle of the shadow, and beside it.
    let dark = view.point(vec3(-1.0, -0.5, 0.0)).unwrap();
    let lit = view.point(vec3(1.0, -0.5, 1.0)).unwrap();
    let look = |scene: &mut Scene| -> Vec<[[u8; 4]; 2]> {
        let all = ways::all(gpu.as_ref(), scene, &view);
        for (way, p) in all.iter().enumerate() {
            ways::save(&format!("only shadows {way}"), p);
        }
        all.iter()
            .map(|p| [dark, lit].map(|at| pixel(p, at.x, at.y)))
            .collect()
    };
    // White paper gets 0.3 from all around, and the sun's light by the cosine of its angle.
    let sun = 3.0 / std::f32::consts::PI * 0.5_f32.sqrt();
    let part_of = 0.3 / (0.3 + sun);
    let right = 1.0 - math::to_srgb(part_of);
    for (opacity, by_group) in [(1.0, 1.0), (0.5, 1.0), (1.0, 0.4)] {
        scene.set_thing(id, floor(opacity, false));
        scene.set_opacity(id, by_group);
        for [dark, lit] in look(&mut scene) {
            let alpha = f32::from(dark[3]) / 255.0;
            assert_eq!(dark[..3], [0; 3]);
            let right = right * opacity * by_group;
            assert!((alpha - right).abs() < 0.02, "{alpha}, not {right}");
            assert_eq!(lit, [0; 4]);
        }
    }
    // Without light there are no shadows.
    scene.set_opacity(id, 1.0);
    scene.set_thing(id, floor(1.0, true));
    assert!(look(&mut scene).iter().all(|l| *l == [[0; 4]; 2]));
    // Nobody can touch it, and it makes nothing larger.
    assert_eq!(
        scene.hit_in(&view, lit.x, lit.y).map(|h| h.object),
        None::<Id>
    );
    assert_eq!(scene.bounds_of(id), Bounds::EMPTY);
    assert_eq!(scene.area_in(id, &view), None);
    assert!(scene.bounds().size().largest() < 1.01);
}

/// A thing that is only partly there takes only a part of the light.
#[test]
fn shadows_of_what_fades() {
    let gpu = ways::gpu();
    let mut scene = Scene::new();
    let white = Material::new(0xff_ffff);
    scene.add(part(Mesh::plane(9.0, 9.0), white.clone()), Place::ORIGIN);
    let group = scene.add(Thing::Group, Place::ORIGIN);
    // Two of them, one below the other, are no darker than one.
    for y in [1.0, 1.5] {
        let ball = part(Mesh::sphere(0.8), white.clone());
        scene.add_to(group, ball, vec3(0.0, y, 0.0)).unwrap();
    }
    scene.add(
        Light {
            shape: Shape::Sun { size: 0.0 },
            ..Light::sun(vec3(-1.0, -1.0, 0.0), 2.0)
        },
        Place::ORIGIN,
    );
    let view = view(vec3(-0.5, 5.0, 4.0));
    let at = view.point(vec3(-1.2, 0.0, 0.0)).unwrap();
    let mut light = |opacity: f32| -> Vec<f32> {
        scene.set_opacity(group, opacity);
        let all = ways::all(gpu.as_ref(), &mut scene, &view);
        // The mean over some pixels, because it is made of dots.
        let mean = |p: &Pixmap| {
            let near = (0..81).map(|i| {
                let (x, y) = ((i % 9) as f32 - 4.0, (i / 9) as f32 - 4.0);
                let [r, ..] = pixel(p, at.x + x, at.y + y);
                math::to_linear(f32::from(r) / 255.0)
            });
            near.sum::<f32>() / 81.0
        };
        all.iter().map(mean).collect()
    };
    let (none, whole) = (light(0.0), light(1.0));
    for opacity in [0.25, 0.5, 0.75] {
        for (way, is) in light(opacity).into_iter().enumerate() {
            let right = none[way] * (1.0 - opacity) + whole[way] * opacity;
            assert!((is - right).abs() < 0.04, "{way}: {is}, not {right}");
        }
    }
}

/// The part of a picture that the lens is for looks like a picture of that size.
#[test]
fn a_box_in_a_larger_picture() {
    let gpu = ways::gpu();
    let mut scene = Scene::new();
    scene.set_environment(Some(Environment::studio()), 0.8, 30.0);
    scene.add(Light::point(9.0), vec3(1.0, 3.0, 2.0));
    scene.add(
        part(Mesh::plane(5.0, 5.0), Material::new(0xb0_c0b0)),
        Place::ORIGIN,
    );
    scene.add(
        part(Mesh::torus(0.7, 0.3), Material::new(0xd0_5030)),
        vec3(0.0, 0.6, 0.0),
    );
    let camera = Camera::looking(vec3(1.0, 2.0, 4.0), vec3(0.0, 0.3, 0.0));
    for lens in [Lens::Angle(50.0), Lens::Parallel(4.0)] {
        let mut small = View::new(120, 90, Camera { lens, ..camera });
        small.background = Background::Environment(0.4);
        let mut large = View {
            content: Some(Rect::new(60.0, 40.0, 120.0, 90.0)),
            ..small
        };
        (large.width, large.height) = (200, 170);
        let small = ways::all(gpu.as_ref(), &mut scene, &small);
        let large = ways::all(gpu.as_ref(), &mut scene, &large);
        for (way, (small, large)) in small.iter().zip(&large).enumerate() {
            ways::save(&format!("box in larger {way}"), large);
            let cut = (0..90).flat_map(|y| {
                let row = (y + 40) * 200 + 60;
                &large.pixels()[row..row + 120]
            });
            let cut = Pixmap::from_pixels(120, 90, cut.copied().collect()).unwrap();
            let (mean, far) = ways::compare(small, &cut);
            // Shadows have other texels, because more can be seen.
            assert!(mean < 0.3 && far < 0.02, "{lens:?} {way}: {mean} {far}");
        }
    }
}

/// Round things that are small have fewer corners. What that changes is less than if everything moved by the quarter of a pixel
/// that is allowed for it.
#[test]
fn small_round_things() {
    let gpu = ways::gpu();
    let exact = |mesh: &Mesh| {
        let v = mesh.vertices();
        let parts = Parts {
            positions: v.iter().map(|v| v.at).collect(),
            normals: v.iter().map(|v| v.normal).collect(),
            indices: mesh.indices().to_vec(),
            ..Parts::default()
        };
        Arc::new(Mesh::new(parts).unwrap())
    };
    let meshes = [
        Mesh::sphere(1.0),
        Mesh::cylinder(1.0, 1.0),
        Mesh::capsule(0.5, 2.0),
        Mesh::torus(0.7, 0.3),
        Mesh::rounded(1.0, 1.0, 1.0, 0.2),
        Mesh::cone(0.2, 1.0, 1.5),
        Mesh::disc(1.0, 0.3),
    ];
    let meshes: Vec<_> = meshes.map(Arc::new).to_vec();
    let picture = |meshes: &[Arc<Mesh>], moved: f32| {
        let mut scene = Scene::new();
        scene.set_environment(Some(Environment::studio()), 0.6, 0.0);
        scene.add(Light::sun(vec3(-1.0, -2.0, -0.7), 2.0), Place::ORIGIN);
        scene.add(Light::point(20.0), vec3(0.0, 3.0, 0.0));
        let floor = part(Mesh::plane(20.0, 20.0), Material::new(0xc0_c0c0));
        scene.add(floor, vec3(0.0, -0.6, 0.0));
        for i in 0..140 {
            let mesh = meshes[i % meshes.len()].clone();
            let material = Arc::new(Material::new(0xd0_7040));
            // Some are near, and some far away.
            let (row, column) = ((i / 14) as f32, (i % 14) as f32);
            let at = vec3((column - 6.5) * 0.9, 0.0, 2.0 - row * 1.4);
            let place = Place::from(at)
                .turned(Turn::x(i as f32 * 20.0))
                .scaled(0.35);
            scene.add((mesh, material), place);
        }
        let mut view = view(vec3(0.5, 2.0, 5.0));
        (view.width, view.height) = (320, 240);
        view.content = Some(Rect::new(moved, moved, 320.0, 240.0));
        ways::all(gpu.as_ref(), &mut scene, &view)
    };
    let few = picture(&meshes, 0.0);
    let exact: Vec<_> = meshes.iter().map(|m| exact(m)).collect();
    let many = picture(&exact, 0.0);
    let moved = picture(&exact, 0.25 * 0.5_f32.sqrt());
    for (way, (few, many)) in few.iter().zip(&many).enumerate() {
        ways::save(&format!("few corners {way}"), few);
        ways::save(&format!("many corners {way}"), many);
        let (mean, far) = ways::compare(few, many);
        let (most, share) = ways::compare(&moved[way], many);
        println!("{way}: {mean} on average, {far} of the pixels; if it moves {most}, {share}");
        assert!(mean < most && far < share, "{way}: {mean} {far}");
        assert_ne!(few.bytes(), many.bytes(), "all of them have all corners");
    }
}

/// A molecule or a chart has thousands of balls or boxes with sizes of their own. All of them are painted at once.
#[test]
fn many_sizes_of_one_mesh() {
    let Some(gpu) = ways::gpu() else { return };
    let ball = Arc::new(Mesh::sphere(1.0));
    let colors = [0xe0_e0e8, 0xd0_4040, 0x40_60d0].map(|c| Arc::new(Material::new(c)));
    let mut scene = Scene::new();
    let mut own = Vec::new();
    for i in 0..1728 {
        let at = [i % 12, i / 12 % 12, i / 144];
        let kind = at.iter().sum::<usize>() % 3;
        let place = Vec3::from(at.map(|v| v as f32));
        let id = scene.add((ball.clone(), colors[kind].clone()), place);
        scene.set_own_place(id, Place::ORIGIN.scaled([0.2, 0.3, 0.4][kind]));
        // What is in it keeps its size.
        let inner = (ball.clone(), colors[0].clone());
        own.push(scene.add_to(id, inner, Place::ORIGIN.scaled(0.1)).unwrap());
    }
    scene.add(Light::sun(vec3(-1.0, -2.0, -0.7), 2.0), Place::ORIGIN);
    let camera = Camera::showing(&scene.bounds(), vec3(-0.5, -0.4, -1.0), 40.0);
    let view = View::new(960, 540, camera);
    let (_, stats) = ways::with_stats(&gpu, &mut scene, &view);
    let all = 2 * 1728 * ball.triangles() as u64;
    println!("{stats:?}, and {all} triangles with all corners");
    // One for each number of corners.
    assert!(stats.calls <= 4 && stats.shadow_calls <= 4, "{stats:?}");
    // The picture and the shadows together.
    assert!(stats.triangles * 3 < all * 2, "{stats:?}");
    let r = scene.bounds_of(own[0]).size() * 0.5;
    assert!((r - Vec3::splat(0.1)).length() < 1e-3, "{r:?}");
}
