//! Scenes for pictures and tests.

use std::sync::Arc;

use mosaic_3d::math::sin_cos;
use mosaic_3d::*;

fn mesh(mesh: Mesh, material: Material) -> Thing {
    Thing::Mesh(Arc::new(mesh), Arc::new(material))
}

/// Balls from smooth to rough: metal behind, others in front.
pub fn balls() -> (Scene, View) {
    let mut scene = Scene::new();
    scene.set_environment(Some(Environment::studio()), 0.7, 0.0);
    scene.add(
        mesh(Mesh::disc(9.0, 0.0), Material::new(0xb0_b0b4)),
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
pub fn lights() -> (Scene, View) {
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
pub fn covers() -> (Scene, View) {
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
                cover: Cover::Glass,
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
        vec3(0.0, 0.76, 0.0),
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
    // Two panes, one behind the other, so that their colors mix.
    for (color, x, z) in [(0xe0_3048, -0.75, 1.9), (0x30_90f0, -0.35, 1.5)] {
        let pane = Material {
            cover: Cover::Glass,
            both_sides: true,
            roughness: 0.05,
            color: Material::srgb(color, 0.1),
            ..Material::default()
        };
        scene.add(
            mesh(Mesh::cuboid(0.9, 1.1, 0.04), pane),
            Place::at(x, 0.56, z).turned(Turn::y(12.0)),
        );
    }
    let mut sun = Light::sun(vec3(-0.5, -0.7, -0.4), 3.0);
    sun.shape = Shape::Sun { size: 1.5 };
    scene.add(sun, Place::ORIGIN);
    let camera = Camera::looking(vec3(1.0, 2.6, 6.0), vec3(0.0, 0.6, 0.0));
    let mut view = View::new(960, 600, camera);
    view.background = Background::Environment(0.0);
    (scene, view)
}

/// What moves: an arm of two bones, and particles of three kinds.
pub fn moving() -> (Scene, View) {
    let mut scene = Scene::new();
    scene.set_environment(Some(Environment::studio()), 0.6, 0.0);
    scene.add(
        mesh(Mesh::plane(9.0, 9.0), Material::new(0x3c_4450)),
        Place::ORIGIN,
    );
    // A tube whose upper half hangs on a second bone, with many rings, so that it bends.
    let rings = 16;
    let around = 24;
    let mut parts = Parts::default();
    for i in 0..=rings {
        for j in 0..around {
            let (sin, cos) = sin_cos(f64::from(j) * 360.0 / f64::from(around));
            let y = f64::from(i) / f64::from(rings) * 2.4;
            let (x, z) = (sin as f32 * 0.35, cos as f32 * 0.35);
            parts.positions.push(vec3(x, y as f32, z));
            let share = ((y as f32 - 0.9) / 0.6).clamp(0.0, 1.0);
            parts.bones.push(Bones {
                bones: [0, 1, 0, 0],
                shares: [1.0 - share, share, 0.0, 0.0],
            });
            if i < rings {
                let at = |i: i32, j: i32| (i * around + j % around) as u32;
                let (a, b) = (at(i, j), at(i, j + 1));
                let (c, d) = (at(i + 1, j), at(i + 1, j + 1));
                parts.indices.extend([a, b, d, a, d, c]);
            }
        }
    }
    parts.smooth();
    let mut paint = Material::new(0xe8_a030);
    paint.both_sides = true;
    let part = (Arc::new(Mesh::new(parts).unwrap()), Arc::new(paint));
    let bone = |parent, y| Node {
        parent,
        place: Place::at(0.0, y, 0.0),
        ..Node::default()
    };
    let nodes = vec![
        Node {
            parts: vec![part],
            skin: Some(0),
            ..Node::default()
        },
        bone(None, 0.0),
        bone(Some(1), 1.2),
    ];
    let back = [0.0, -1.2].map(|y| Place::at(0.0, y, 0.0).matrix());
    let skin = Skin {
        bones: vec![1, 2],
        back: back.to_vec(),
        root: Some(1),
    };
    let nod = Channel {
        node: 2,
        change: Change::Turn,
        between: Between::Straight,
        times: vec![0.0, 1.0],
        values: [Turn::NONE.0, Turn::z(-80.0).0].concat(),
    };
    let clip = Clip {
        name: "nod".into(),
        channels: vec![nod],
    };
    let arm = Model::new(nodes, vec![skin], vec![clip]).unwrap();
    let thing = Thing::Model(Arc::new(arm), vec![Playing::new(0, 0.8)].into());
    scene.add(thing, Place::ORIGIN);

    let spot = Picture::spot(32);
    let spot = Pictures {
        color: Some(&spot),
        ..Pictures::default()
    };
    let spot = Textures::pack(&spot, false, Look::default()).unwrap();
    let soft = |color: u32, cover: Cover| {
        Arc::new(Material {
            cover,
            plain: cover == Cover::Add,
            casts_shadow: false,
            textures: spot.clone(),
            ..Material::new(color)
        })
    };
    let fire = Particles {
        rate: 160.0,
        life: [0.5, 1.1],
        source: Source::Disc(0.3),
        spread: 12.0,
        speed: [0.8, 1.6],
        pull: vec3(0.0, 1.2, 0.0),
        sizes: vec![0.35, 0.6, 0.15],
        uneven: 0.4,
        colors: vec![
            [1.0, 0.55, 0.15, 0.0],
            [1.0, 0.35, 0.06, 0.35],
            [0.8, 0.08, 0.01, 0.0],
        ],
        ..Particles::new(Arc::new(Mesh::panel(1.0, 1.0)), soft(0xff_ffff, Cover::Add))
    };
    scene.add(Thing::Particles(Arc::new(fire), 5.0), vec3(-2.0, 0.1, 0.0));
    let smoke = Particles {
        rate: 24.0,
        life: [2.0, 3.0],
        spread: 25.0,
        speed: [0.6, 1.2],
        pull: vec3(0.6, 0.3, 0.0),
        drag: 0.6,
        spin: [-40.0, 40.0],
        sizes: vec![0.3, 1.0],
        colors: vec![[1.0, 1.0, 1.0, 0.5], [1.0, 1.0, 1.0, 0.0]],
        ..Particles::new(
            Arc::new(Mesh::panel(1.0, 1.0)),
            soft(0x90_949c, Cover::Partly),
        )
    };
    scene.add(Thing::Particles(Arc::new(smoke), 9.0), vec3(-2.0, 1.0, 0.0));
    let paper = Material {
        both_sides: true,
        ..Material::new(0xff_ffff)
    };
    let confetti = Particles {
        rate: 4000.0,
        during: 0.05,
        life: [4.0, 5.0],
        spread: 35.0,
        speed: [5.0, 9.0],
        pull: vec3(0.0, -5.0, 0.0),
        drag: 1.6,
        bearing: Bearing::Any,
        spin: [-500.0, 500.0],
        colors: Vec::new(),
        tints: [0xf0_4060, 0x30_90f0, 0xf8_c030, 0x40_c080]
            .map(|c| Material::srgb(c, 1.0))
            .to_vec(),
        ..Particles::new(Arc::new(Mesh::panel(0.1, 0.06)), Arc::new(paper))
    };
    scene.add(
        Thing::Particles(Arc::new(confetti), 0.9),
        vec3(1.9, 0.0, 0.0),
    );
    scene.add(Light::sun(vec3(-0.5, -1.0, -0.6), 2.5), Place::ORIGIN);
    let camera = Camera::looking(vec3(0.0, 2.4, 7.0), vec3(0.0, 1.5, 0.0));
    let mut view = View::new(960, 600, camera);
    view.background = Background::Color([0.10, 0.12, 0.16, 1.0]);
    (scene, view)
}

/// A function that makes a scene.
pub type Make = fn() -> (Scene, View);

/// All of them, with their names.
pub const ALL: [(&str, Make); 4] = [
    ("balls", balls),
    ("lights", lights),
    ("covers", covers),
    ("moving", moving),
];
