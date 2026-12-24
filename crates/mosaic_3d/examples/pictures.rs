//! Paints some scenes into PNG files, into the folder given as the first argument.

use std::sync::Arc;
use std::time::Instant;

use mosaic_3d::*;

fn mesh(mesh: Mesh, material: Material) -> Thing {
    Thing::Mesh(Arc::new(mesh), Arc::new(material))
}

/// Balls from smooth to rough: metal behind, others in front.
fn balls() -> (Scene, View) {
    let mut scene = Scene::new();
    scene.set_environment(Some(Environment::studio()), 0.7, 0.0);
    scene.add(
        mesh(Mesh::disc(9.0), Material::new(0xb0_b0b4)),
        Place::ORIGIN,
    );
    let ball = Arc::new(Mesh::sphere(0.45));
    for i in 0..7 {
        let x = i as f32 - 3.0;
        let roughness = i as f32 / 6.0;
        for (z, material) in [
            (-1.2, Material::metal(0xff_c96b, roughness)),
            (
                0.0,
                Material {
                    roughness,
                    ..Material::new(0xc8_1e1e)
                },
            ),
            (
                1.2,
                Material {
                    coat: 1.0,
                    coat_roughness: 0.05,
                    ..Material::metal(0x18_3a8c, 0.2 + 0.6 * roughness)
                },
            ),
        ] {
            scene.add(
                Thing::Mesh(ball.clone(), Arc::new(material)),
                vec3(x, 0.45, z),
            );
        }
    }
    let mut sun = Light::sun(vec3(-1.0, -1.6, -0.9), 1.0);
    sun.shape = Shape::Sun { size: 4.0 };
    scene.add(sun, Place::ORIGIN);
    let camera = Camera::looking(vec3(0.0, 4.2, 7.0), vec3(0.0, 0.2, 0.1)).with_angle(38.0);
    let mut view = View::new(960, 600, camera);
    view.background = Background::Environment(0.4);
    (scene, view)
}

/// Lights of every kind.
fn lights() -> (Scene, View) {
    let mut scene = Scene::new();
    let floor = Material {
        roughness: 0.35,
        ..Material::new(0x90_9090)
    };
    scene.add(mesh(Mesh::plane(14.0, 14.0), floor), Place::ORIGIN);
    let wood = Material {
        roughness: 0.6,
        ..Material::new(0xd8_b080)
    };
    let things = [
        (Mesh::rounded(1.0, 1.0, 1.0, 0.12), 0.5),
        (Mesh::cone(0.0, 0.6, 1.4), 0.7),
        (Mesh::torus(0.5, 0.2), 0.2),
        (Mesh::capsule(0.35, 1.3), 0.65),
    ];
    for (i, (m, y)) in things.into_iter().enumerate() {
        scene.add(
            mesh(m, wood.clone()),
            Place::at(i as f32 * 1.9 - 2.85, y, 0.0).turned(Turn::y(30.0)),
        );
    }
    let mut red = Light::point(7.0).colored(vec3(1.0, 0.25, 0.15));
    red.shape = Shape::Point { radius: 0.15 };
    scene.add(red, vec3(-3.4, 1.6, 2.0));
    scene.add(
        Light::spot(vec3(0.3, -1.0, -0.6), 28.0, 40.0).colored(vec3(0.5, 0.8, 1.0)),
        vec3(-1.0, 4.0, 2.2),
    );
    scene.add(
        Light::rectangle(vec3(0.0, -0.3, 1.0), 2.4, 1.0, 5.0).colored(vec3(1.0, 0.85, 0.6)),
        vec3(1.6, 1.2, -2.2),
    );
    let glow = Material {
        glow: vec3(5.0, 4.25, 3.0),
        both_sides: true,
        ..Material::new(0)
    };
    scene.add(
        mesh(Mesh::cuboid(2.4, 1.0, 0.01), glow),
        Place::at(1.6, 1.2, -2.22).turned(Turn::x(16.7)),
    );
    let camera = Camera::looking(vec3(0.5, 3.2, 6.5), vec3(0.0, 0.5, 0.0));
    let mut view = View::new(960, 600, camera);
    view.background = Background::Color([0.02, 0.02, 0.03, 1.0]);
    (scene, view)
}

/// Glass, holes, particles and relief.
fn covers() -> (Scene, View) {
    let mut scene = Scene::new();
    scene.set_environment(Some(Environment::sky(vec3(0.5, 0.7, 0.4))), 1.0, 0.0);
    let tiles = Picture {
        width: 64,
        height: 64,
        pixels: (0..64 * 64)
            .map(|i| {
                let (x, y) = (i % 64 / 32, i / 64 / 32);
                if (x + y) % 2 == 0 {
                    [235, 232, 225, 255]
                } else {
                    [70, 90, 110, 255]
                }
            })
            .collect(),
    };
    let bumps = Picture {
        width: 64,
        height: 64,
        pixels: (0..64 * 64)
            .map(|i| {
                let at = |v: i32| (v as f32 + 0.5) / 32.0 - 1.0;
                let (x, y) = (at(i % 64), -at(i / 64));
                let r = (x * x + y * y).sqrt();
                let k = if r < 0.8 { 0.7 / 0.8 } else { 0.0 };
                [x * k, y * k, 0.8].map(|v| (v * 127.5 + 127.5) as u8)
            })
            .map(|[r, g, b]| [r, g, b, 255])
            .collect(),
    };
    let holes = Picture {
        width: 32,
        height: 32,
        pixels: (0..32 * 32)
            .map(|i| {
                let (x, y) = (i % 32 - 16, i / 32 - 16);
                [90, 160, 70, if x * x + y * y < 120 { 0 } else { 255 }]
            })
            .collect(),
    };
    let pack = |pictures: Pictures, opaque: bool, times: f32| {
        let mut t = Textures::pack(&pictures, opaque, Look::default()).unwrap();
        t.lay([times, times], 0.0, [0.0, 0.0]);
        t
    };
    scene.add(
        mesh(
            Mesh::plane(12.0, 12.0),
            Material {
                roughness: 0.3,
                textures: pack(
                    Pictures {
                        color: Some(&tiles),
                        ..Pictures::default()
                    },
                    true,
                    8.0,
                ),
                ..Material::default()
            },
        ),
        Place::ORIGIN,
    );
    scene.add(
        mesh(
            Mesh::sphere(0.8),
            Material {
                cover: Cover::Partly,
                roughness: 0.0,
                color: Material::srgb(0xb0_e0ff, 0.25),
                ..Material::default()
            },
        ),
        vec3(-1.8, 0.8, 0.4),
    );
    scene.add(
        mesh(
            Mesh::cylinder(0.6, 1.5),
            Material {
                cover: Cover::Cut(0.5),
                both_sides: true,
                textures: pack(
                    Pictures {
                        color: Some(&holes),
                        ..Pictures::default()
                    },
                    false,
                    6.0,
                ),
                ..Material::default()
            },
        ),
        vec3(0.0, 0.75, 0.0),
    );
    scene.add(
        mesh(
            Mesh::cuboid(1.2, 1.2, 1.2),
            Material {
                roughness: 0.4,
                metal: 1.0,
                textures: pack(
                    Pictures {
                        normal: Some(&bumps),
                        ..Pictures::default()
                    },
                    true,
                    4.0,
                ),
                ..Material::new(0xd0_d4d8)
            },
        ),
        Place::at(1.9, 0.6, 0.2).turned(Turn::y(30.0)),
    );
    let mut sun = Light::sun(vec3(-0.5, -0.7, -0.4), 3.0);
    sun.shape = Shape::Sun { size: 1.5 };
    scene.add(sun, Place::ORIGIN);
    let camera = Camera::looking(vec3(1.0, 2.6, 6.0), vec3(0.0, 0.6, 0.0));
    let mut view = View::new(960, 600, camera);
    view.background = Background::Environment(0.0);
    (scene, view)
}

fn main() {
    let folder = std::env::args().nth(1).expect("a folder");
    let mut painter = Painter::new();
    for (name, scene) in [
        ("balls", balls as fn() -> (Scene, View)),
        ("lights", lights),
        ("covers", covers),
    ] {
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
