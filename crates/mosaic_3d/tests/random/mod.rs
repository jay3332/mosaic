//! Scenes that nobody would make, each from a number: all covers, lights, lenses and qualities, textures of any size, normals
//! that don't fit, things that are flat, mirrored, tiny or huge, cloth that moves, and groups in groups that are only partly
//! there.

use std::sync::Arc;

use mosaic_3d::math::sin_cos;
use mosaic_3d::*;
use mosaic_paint::Rect;

/// SplitMix64 by Steele and others, "Fast splittable pseudorandom number generators", 2014.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ z >> 31
    }

    fn between(&mut self, least: f32, most: f32) -> f32 {
        least + (most - least) * ((self.next() >> 40) as f32 / (1 << 24) as f32)
    }

    fn is(&mut self, chance: f32) -> bool {
        self.between(0.0, 1.0) < chance
    }

    fn of<T: Copy>(&mut self, list: &[T]) -> T {
        list[(self.next() >> 33) as usize % list.len()]
    }

    fn vector(&mut self, size: f32) -> Vec3 {
        let mut side = || self.between(-size, size);
        vec3(side(), side(), side())
    }

    fn direction(&mut self) -> Vec3 {
        self.vector(1.0).normalized_or(Vec3::Y)
    }

    fn turn(&mut self) -> Turn {
        // Many things in the world are at right angles, where numbers are exactly 0.
        let degrees = self.of(&[0.0, 90.0, 180.0, 33.0, 77.0, 141.0, 200.0, 305.0]);
        Turn::around(self.direction(), degrees)
    }

    fn color(&mut self) -> Vec3 {
        if self.is(0.2) {
            return Vec3::ONE;
        }
        vec3(
            self.between(0.0, 1.0),
            self.between(0.0, 1.0),
            self.between(0.0, 1.0),
        )
    }

    /// Something from 0 to 1, often one of both.
    fn share(&mut self) -> f32 {
        self.between(-0.3, 1.3).clamp(0.0, 1.0)
    }

    /// Soft waves, because light on a hard edge of a relief says more about how a texture is filtered than about anything
    /// else. Only opacity has holes.
    fn picture(&mut self) -> Picture {
        let mut side = || self.of(&[1, 2, 3, 7, 16, 33, 64]);
        let (width, height) = (side(), side());
        let waves = [(); 4].map(|()| self.vector(1.5));
        let holes = self.between(-0.2, 0.8);
        let at = |i: u32, size: u32| (i as f32 + 0.5) / size as f32 * 2.0 - 1.0;
        let pixels = (0..width * height)
            .map(|i| {
                let p = vec3(at(i % width, width), at(i / width, height), 0.5);
                let [a, b, c, d] =
                    waves.map(|w| 0.5 + 0.5 * sin_cos(f64::from(w.dot(p)) * 360.0).0 as f32);
                [a, b, c, if d < holes { 0.2 } else { 1.0 }].map(|v| (v * 255.0) as u8)
            })
            .collect();
        Picture {
            width,
            height,
            pixels,
        }
    }

    fn textures(&mut self) -> Textures {
        let pictures: [_; 5] = std::array::from_fn(|_| self.is(0.35).then(|| self.picture()));
        let [color, normal, rough_metal, occlusion, glow] = &pictures;
        let pictures = Pictures {
            color: color.as_ref(),
            normal: normal.as_ref(),
            rough_metal: rough_metal.as_ref(),
            occlusion: occlusion.as_ref(),
            glow: glow.as_ref(),
        };
        let edges = [Edge::Hold, Edge::Repeat, Edge::Mirror];
        let look = Look {
            edges: [self.of(&edges), self.of(&edges)],
            sharp: self.is(0.2),
        };
        let mut textures = Textures::pack(&pictures, self.is(0.5), look).unwrap();
        let repeat = [self.between(-3.0, 3.0), self.between(-3.0, 3.0)];
        let degrees = self.of(&[0.0, 90.0, 27.0]);
        textures.lay(repeat, degrees, [self.between(-2.0, 2.0), 0.0]);
        textures
    }

    fn material(&mut self) -> Material {
        let cover = match self.next() >> 60 {
            0..=7 => Cover::Whole,
            8..=9 => Cover::Cut(self.between(0.1, 0.9)),
            10..=11 => Cover::Partly,
            12..=14 => Cover::Glass,
            _ => Cover::Add,
        };
        Material {
            color: self.color().with(self.share()),
            roughness: self.share(),
            metal: self.of(&[0.0, 0.0, 1.0, 0.6]),
            reflection: self.of(&[0.04, 0.04, 0.0, 0.17, 1.0]),
            coat: self.of(&[0.0, 0.0, 0.5, 1.0]),
            coat_roughness: self.share(),
            glow: self.color() * self.of(&[0.0, 0.0, 0.0, 0.3, 4.0]),
            relief: self.of(&[1.0, 1.0, 0.0, 2.5, -1.0]),
            occlusion: self.share(),
            cover,
            both_sides: self.is(0.4),
            plain: self.is(0.1),
            casts_shadow: self.is(0.8),
            textures: self.textures(),
        }
    }

    fn mesh(&mut self, material: &Material) -> Mesh {
        let (a, b, c) = (
            self.between(0.2, 1.0),
            self.between(0.2, 1.0),
            self.between(0.2, 1.0),
        );
        // Devices give the color of glass to everything behind a mesh first. If parts of the same side of it are behind each
        // other, the light of the farther one doesn't get the color of the nearer one.
        let kinds = if material.cover == Cover::Glass {
            10
        } else {
            12
        };
        match self.next() % kinds {
            0 => Mesh::sphere(a),
            1 => Mesh::cuboid(a, b, c),
            2 => Mesh::rounded(a, b, c, 0.1),
            3 => Mesh::cylinder(a * 0.5, b),
            4 => Mesh::cone(0.0, a * 0.5, b),
            5 => Mesh::capsule(a * 0.4, 1.2),
            // A ring is behind itself.
            6 if material.cover == Cover::Glass => Mesh::sphere(a),
            6 => Mesh::torus(a * 0.7, 0.2),
            7 => Mesh::disc(a, if c < 0.6 { 0.0 } else { a * b * 0.9 }),
            8 => Mesh::plane(a * 2.0, b * 2.0),
            9 => Mesh::panel(a * 2.0, b * 2.0),
            _ => self.crumbs(),
        }
    }

    /// As many as this, or none at all.
    fn list<T>(&mut self, count: usize, mut one: impl FnMut(&mut Self) -> T) -> Vec<T> {
        let count = if self.is(0.6) { count } else { 0 };
        (0..count).map(|_| one(self)).collect()
    }

    /// Triangles that have nothing to do with each other, and whose lists don't fit them, as in files of programs that are
    /// wrong.
    fn crumbs(&mut self) -> Mesh {
        let count = self.of(&[3, 12, 60]);
        let mut parts = Parts::default();
        while parts.positions.len() < count {
            let at = self.vector(0.8);
            let corners = [(); 3].map(|()| at + self.vector(0.5));
            parts.positions.extend(corners);
        }
        parts.normals = self.list(
            count,
            |r| {
                if r.is(0.1) { Vec3::ZERO } else { r.direction() }
            },
        );
        parts.tangents = self.list(count, |r| r.direction().with(r.of(&[1.0, -1.0, 0.0])));
        parts.uvs = self.list(count, |r| [r.between(-2.0, 2.0), r.between(-2.0, 2.0)]);
        parts.more_uvs = self.list(count, |r| [r.between(-2.0, 2.0), r.between(-2.0, 2.0)]);
        parts.colors = self.list(count, |r| r.color().with(r.share()));
        if self.is(0.3) {
            parts.smooth();
        }
        Mesh::new(parts).unwrap()
    }

    /// A piece of cloth on two bones, which wave and change its form, and a ball that one of them holds.
    fn cloth(&mut self) -> Model {
        const SIDE: u32 = 10;
        let mut parts = Parts::default();
        for i in 0..(SIDE + 1) * (SIDE + 1) {
            let [x, y] = [i % (SIDE + 1), i / (SIDE + 1)].map(|v| v as f32 / SIDE as f32);
            parts.positions.push(vec3(x * 2.0 - 1.0, y - 0.5, 0.0));
            parts.uvs.push([x, y]);
            parts.bones.push(Bones {
                bones: [0, 1, 0, 0],
                shares: [1.0 - x, x, 0.0, 0.0],
            });
        }
        for i in 0..SIDE * SIDE {
            let a = i / SIDE * (SIDE + 1) + i % SIDE;
            let b = a + SIDE + 1;
            parts.indices.extend([a, a + 1, b + 1, a, b + 1, b]);
        }
        parts.smooth();
        let bulge = |p: &Vec3| vec3(0.0, 0.0, p.x * p.x * 0.6);
        parts.forms = vec![Form {
            positions: parts.positions.iter().map(bulge).collect(),
            ..Form::default()
        }];
        let mut material = self.material();
        if material.cover == Cover::Glass {
            // Parts of it can be behind each other, see `mesh`.
            material.cover = Cover::Whole;
        }
        let ball = (Arc::new(Mesh::sphere(0.25)), Arc::new(self.material()));
        let bone = |x: f32, parent| Node {
            parent,
            place: Place::at(x, 0.0, 0.0),
            ..Node::default()
        };
        let nodes = vec![
            Node {
                place: Place {
                    turn: self.turn(),
                    scale: vec3(self.of(&[1.0, 1.0, -1.0]), 1.0, self.between(0.5, 1.5)),
                    ..Place::ORIGIN
                },
                ..Node::default()
            },
            bone(-1.0, Some(0)),
            bone(2.0, Some(1)),
            Node {
                parts: vec![(Arc::new(Mesh::new(parts).unwrap()), Arc::new(material))],
                skin: Some(0),
                forms: vec![0.0],
                ..Node::default()
            },
            Node {
                parts: vec![ball],
                ..bone(0.2, Some(2))
            },
        ];
        let skin = Skin {
            bones: vec![1, 2],
            back: [1.0, -1.0]
                .map(|x| Place::at(x, 0.0, 0.0).matrix())
                .to_vec(),
            root: Some(0),
        };
        let waves = [0.0, 100.0, -70.0].map(|v| Turn::y(v).0);
        let channel = |node, change, times: &[f32], values| Channel {
            node,
            change,
            between: Between::Straight,
            times: times.to_vec(),
            values,
        };
        let clip = Clip {
            name: "Wave".into(),
            channels: vec![
                channel(2, Change::Turn, &[0.0, 1.0, 2.0], waves.concat()),
                channel(3, Change::Forms, &[0.0, 2.0], vec![0.0, 1.0]),
            ],
        };
        Model::new(nodes, vec![skin], vec![clip]).unwrap()
    }

    /// How much of something is there.
    fn opacity(&mut self) -> f32 {
        self.of(&[0.0, 0.2, 0.5, 0.5, 0.8, 0.97])
    }

    fn light(&mut self, size: f32) -> (Light, Place) {
        let at = self.vector(3.0);
        let to = if self.is(0.3) {
            self.of(&[Vec3::X, -Vec3::Y, Vec3::Z, -Vec3::Z])
        } else {
            (self.vector(0.8) - at).normalized_or(-Vec3::Y)
        };
        let radius = self.of(&[0.0, 0.1, 0.6]) * size;
        let strength = self.between(0.5, 12.0);
        let shape = match self.next() % 5 {
            0 | 1 => Shape::Sun {
                size: self.of(&[0.0, 0.5, 8.0]),
            },
            2 => Shape::Point { radius },
            3 => {
                let outer = self.between(5.0, 80.0);
                let inner = outer * self.share();
                Shape::Spot {
                    radius,
                    inner,
                    outer,
                }
            }
            _ => Shape::Rectangle {
                width: self.between(0.1, 3.0) * size,
                height: self.between(0.1, 3.0) * size,
            },
        };
        let strength = match shape {
            Shape::Sun { .. } => strength * 0.3,
            Shape::Rectangle { .. } => strength,
            _ => strength * size * size,
        };
        let light = Light {
            shape,
            color: self.color(),
            strength,
            reach: self.of(&[0.0, 0.0, 2.0, 5.0]) * size,
            shadows: self.is(0.8),
            ..Light::sun(to, 1.0)
        };
        (light, Place::from(at * size))
    }
}

/// A model that moves for two seconds.
pub fn cloth(seed: u64) -> Arc<Model> {
    Arc::new(Random(seed).cloth())
}

/// Which scenes a test looks at: as many as `SCENES` says, beginning with that of `SEED`.
pub fn numbers(usually: u64) -> std::ops::Range<u64> {
    let number = |name, other| std::env::var(name).map_or(other, |v| v.parse().unwrap());
    let first = number("SEED", 0);
    first..first + number("SCENES", usually)
}

/// The scene with this number.
pub fn scene(seed: u64) -> (Scene, View) {
    let r = &mut Random(seed);
    // What came later has numbers of its own, so that it doesn't change what those of the others say.
    let q = &mut Random(!seed);
    let mut scene = Scene::new();
    // Everything is as large as this, and there.
    let size = r.of(&[1.0, 1.0, 1.0, 1e-3, 1e3, 1e-9, 1e9]);
    let middle = r.of(&[Vec3::ZERO, Vec3::ZERO, vec3(-300.0, 20.0, 4000.0)]) * size;
    let place = |at: Vec3, turn: Turn, scale: Vec3| Place {
        at: middle + at * size,
        turn,
        scale: scale * size,
    };
    let around = match r.next() % 4 {
        0 => None,
        1 => Some(Environment::studio()),
        2 => Some(Environment::sky(r.direction())),
        _ => Some(Environment::even(r.color())),
    };
    scene.set_environment(around, r.between(0.1, 1.5), r.between(0.0, 360.0));
    if r.is(0.6) {
        let mut floor = r.material();
        if q.is(0.3) {
            floor.cover = Cover::Shadow;
            floor.color[3] = 1.0;
        }
        let floor = (Arc::new(Mesh::plane(8.0, 8.0)), Arc::new(floor));
        scene.add(floor, place(vec3(0.0, -1.1, 0.0), Turn::NONE, Vec3::ONE));
    }
    let mut groups: Vec<Id> = Vec::new();
    for _ in 0..q.of(&[0, 1, 2, 4]) {
        // They turn around the middle of everything.
        let turn = q.turn();
        let at = middle - turn.apply(middle) + q.vector(0.2) * size;
        let at = Place { turn, ..at.into() };
        let around = groups.iter().copied().find(|_| q.is(0.5));
        let group = match around {
            Some(id) => scene.add_to(id, Thing::Group, at).unwrap(),
            None => scene.add(Thing::Group, at),
        };
        if q.is(0.7) {
            scene.set_opacity(group, q.opacity());
        }
        groups.push(group);
    }
    for _ in 0..r.of(&[1, 2, 4, 7]) {
        let one = r.between(0.5, 1.5);
        let scale = match r.next() % 8 {
            // Mirrored, stretched, and without any thickness.
            0 => vec3(one, -one, one),
            1 => vec3(one * 2.0, one * 0.3, -one),
            2 => vec3(one, 0.0, one),
            _ => Vec3::splat(one),
        };
        let mut material = r.material();
        let mesh = Arc::new(r.mesh(&material));
        if q.is(0.05) {
            material.cover = Cover::Shadow;
        }
        let material = Arc::new(material);
        let thing = if r.is(0.1) {
            let count = r.of(&[3, 40]);
            let color = |r: &mut Random| r.color().with(r.share());
            Thing::Many(Arc::new(Many {
                mesh,
                material,
                places: (0..count)
                    .map(|_| {
                        let place = Place::from(r.vector(1.5)).turned(r.turn()).scaled(0.4);
                        (place, color(r))
                    })
                    .collect(),
                facing: r.is(0.3),
            }))
        } else {
            Thing::Mesh(mesh, material)
        };
        let at = place(r.vector(1.0), r.turn(), scale);
        let around = groups.iter().copied().find(|_| q.is(0.4));
        let id = match around {
            Some(group) => scene.add_to(group, thing, at).unwrap(),
            None => scene.add(thing, at),
        };
        if q.is(0.15) {
            scene.set_opacity(id, q.opacity());
        }
        if q.is(0.2) {
            let own = Place {
                scale: vec3(q.between(0.3, 1.3), q.between(0.3, 1.3), 1.0),
                ..Place::from(q.vector(0.3)).turned(q.turn())
            };
            scene.set_own_place(id, own);
        }
    }
    for _ in 0..r.of(&[0, 1, 1, 2, 5]) {
        let (mut light, at) = r.light(size);
        if matches!(light.shape, Shape::Point { .. } | Shape::Spot { .. }) && q.is(0.3) {
            light.fades = false;
            light.strength /= size * size * 4.0;
        }
        scene.add(
            light,
            Place {
                at: middle + at.at,
                ..at
            },
        );
    }
    let any = r.direction() * 4.0;
    let from = r.of(&[vec3(0.0, 0.0, 4.5), vec3(2.0, 2.2, 3.5), any]);
    let mut camera = Camera::looking(middle + from * size, middle);
    camera.lens = match r.next() % 4 {
        0 => Lens::Parallel(3.5 * size),
        1 => Lens::Angle(100.0),
        _ => Lens::Angle(45.0),
    };
    let mut view = View::new(r.of(&[240, 160]), r.of(&[160, 200]), camera);
    view.background = match r.next() % 4 {
        0 => Background::Clear,
        1 => Background::Color(r.color().with(r.share())),
        _ => Background::Environment(r.share()),
    };
    view.exposure = r.of(&[1.0, 1.0, 0.4, 2.5]);
    view.quality = r.of(&[Quality::LOW, Quality::MEDIUM, Quality::HIGH]);
    if r.is(0.1) {
        view.quality.samples = 1;
    }
    if q.is(0.3) {
        let (w, h) = (view.width as f32, view.height as f32);
        let (left, top) = (q.between(-0.2, 0.5) * w, q.between(-0.2, 0.5) * h);
        let (wide, high) = (q.between(0.3, 0.9) * w, q.between(0.3, 0.9) * h);
        view.content = Some(Rect::new(left, top, wide, high));
    }
    if q.is(0.4) {
        let playing = vec![Playing::new(0, q.between(0.0, 2.0))];
        let thing = Thing::Model(cloth(q.next()), playing.into());
        let at = place(q.vector(1.0), q.turn(), Vec3::ONE);
        match groups.last() {
            Some(&group) => _ = scene.add_to(group, thing, at),
            None => _ = scene.add(thing, at),
        }
    }
    (scene, view)
}
