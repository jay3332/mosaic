//! What few scenes have: shadows with hardly any texels, labels far from the middle of the picture, flat groups, mirrored
//! labels, viewers that look straight down, very narrow and wide lenses, more lights than a picture has, and wide pictures.

use std::sync::Arc;

use mosaic_3d::math::exp2;
use mosaic_3d::{
    Bounds, Camera, Lens, Light, Many, Material, Mesh, Painter, Parts, Place, Quality, Ray, Scene,
    Shape, Thing, Turn, Vec3, View, vec3,
};

const NO_SHADOWS: Quality = Quality {
    samples: 1,
    shadows: 0,
    shadow_samples: 0,
};

fn view(width: u32, height: u32, from: Vec3, at: Vec3) -> View {
    let mut view = View::new(width, height, Camera::looking(from, at));
    view.quality = NO_SHADOWS;
    view
}

/// With many lights a tile has so few texels that the widest edge that a shadow may have is less than one of them.
#[test]
fn shadows_with_few_texels() {
    let gray = Arc::new(Material::new(0xc0_c0c0));
    let few = Quality {
        samples: 4,
        shadows: 256,
        shadow_samples: 16,
    };
    for (quality, lamps) in [(few, 1), (Quality::MEDIUM, 14)] {
        let paint = |shadows: bool| {
            let mut scene = Scene::new();
            let floor = Arc::new(Mesh::plane(50.0, 10.0));
            scene.add((floor, gray.clone()), Place::ORIGIN);
            let cube = Arc::new(Mesh::cuboid(1.0, 1.0, 1.0));
            scene.add((cube, gray.clone()), vec3(0.0, 1.0, 0.0));
            let mut add = |light: Light, at: Vec3| {
                scene.add(Light { shadows, ..light }, at);
            };
            for i in 0..lamps {
                let point = Light {
                    shape: Shape::Point { radius: 0.02 },
                    ..Light::point(20.0 / lamps as f32)
                };
                add(point, vec3(i as f32 * 0.02, 3.0, 0.0));
            }
            if lamps > 1 {
                let sun = Light {
                    shape: Shape::Sun { size: 0.1 },
                    ..Light::sun(vec3(0.0, -1.0, -0.3), 1.0)
                };
                add(sun, Vec3::ZERO);
            }
            let mut view = view(80, 60, vec3(3.0, 4.0, 5.0), Vec3::ZERO);
            view.quality = quality;
            Painter::new().paint(&mut scene, &view)
        };
        let (with, without) = (paint(true), paint(false));
        let pairs = with.bytes().chunks(4).zip(without.bytes().chunks(4));
        let darker = pairs
            .filter(|(a, b)| a[1] < b[1].saturating_sub(20))
            .count();
        // The floor around the box, but not all of it.
        assert!((100..2000).contains(&darker), "{lamps} lights: {darker}");
    }
}

/// What always shows its front to the viewer is met by a ray exactly where it is painted, also at the sides of the picture.
#[test]
fn labels_are_met_where_they_are() {
    let places = (0..81).map(|i| {
        let at = vec3((i % 9) as f32 - 4.0, 0.0, (i / 9) as f32 - 4.0);
        (Place::from(at), [1.0; 4])
    });
    let mut scene = Scene::new();
    let labels = Many {
        mesh: Arc::new(Mesh::panel(0.7, 0.25)),
        material: Arc::new(Material::plain(0xff_ffff)),
        places: places.collect(),
        facing: true,
    };
    scene.add(Thing::Many(Arc::new(labels)), Place::ORIGIN);
    let (width, height) = (200, 150);
    let view = view(width, height, vec3(0.0, 9.0, 9.0), Vec3::ZERO);
    let picture = Painter::new().paint(&mut scene, &view);
    let (mut painted, mut wrong) = (0, 0);
    for (i, pixel) in picture.bytes().chunks(4).enumerate() {
        let (x, y) = (i as u32 % width, i as u32 / width);
        let hit = scene.hit_in(&view, x as f32 + 0.5, y as f32 + 0.5);
        painted += u32::from(pixel[3] > 0);
        wrong += u32::from(hit.is_some() != (pixel[3] > 0));
    }
    // Numbers are rounded differently, so one pixel at an edge may differ.
    assert!(painted > 1000 && wrong < 50, "{wrong} of {painted}");
}

/// A thing that is turned in a group without any thickness is nearly as flat as the group, but not quite, because numbers are
/// rounded.
#[test]
fn things_in_flat_groups_are_met() {
    let ball = (
        Arc::new(Mesh::sphere(1.0)),
        Arc::new(Material::new(0xff_ffff)),
    );
    let mut missed = 0;
    for i in 0..100 {
        let mut scene = Scene::new();
        let turn = |a: f32, b: f32| Turn::x(i as f32 * a) * Turn::y(i as f32 * b);
        let flat = Place {
            turn: turn(5.0, 3.0),
            scale: vec3(1.0, 1.0, 0.0),
            ..Place::ORIGIN
        };
        let group = scene.add(Thing::Group, flat);
        scene.add_to(group, ball.clone(), Place::ORIGIN.turned(turn(7.0, 13.0)));
        // Straight onto it.
        let ray = Ray {
            from: flat.turn.apply(vec3(0.3, 0.2, 5.0)),
            to: flat.turn.apply(-Vec3::Z),
        };
        let hit = scene.hit(&ray);
        missed += u32::from(hit.is_none_or(|h| (h.distance - 5.0).abs() > 1e-3));
    }
    assert_eq!(missed, 0);
}

/// Whoever bends forward until they look straight down still has the same things on the right.
#[test]
fn looking_straight_down_and_up() {
    for y in [5.0, -5.0] {
        let [nearly, straight] =
            [0.001, 0.0].map(|z| Camera::looking(vec3(0.0, y, z), Vec3::ZERO).place.turn);
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let (a, b) = (nearly.apply(axis), straight.apply(axis));
            assert!((a - b).length() < 1e-2, "{y}: {a:?} {b:?}");
        }
    }
}

/// Of a long row of equal lights, a picture needs those that are near the viewer.
#[test]
fn the_nearest_of_equal_lights() {
    let mut scene = Scene::new();
    let street = Arc::new(Mesh::plane(200.0, 10.0));
    scene.add((street, Arc::new(Material::new(0xff_ffff))), Place::ORIGIN);
    let end = 97.5;
    for i in 0..40 {
        let lamp = Light::point(20.0).without_shadows();
        scene.add(lamp, vec3(i as f32 * 5.0 - end, 4.0, 0.0));
    }
    for x in [-end, 0.0, end] {
        let view = view(20, 20, vec3(x, 6.0, 8.0), vec3(x, 0.0, 0.0));
        let picture = Painter::new().paint(&mut scene, &view);
        let middle = picture.bytes()[4 * (10 * 20 + 10)];
        assert!(middle > 150, "{x}: {middle}");
    }
}

/// The largest numbers that a processor can compute edges with exactly are more than such a picture needs.
#[test]
fn very_wide_pictures() {
    let mut scene = Scene::new();
    let wall = Arc::new(Mesh::panel(1e5, 1e5));
    scene.add((wall, Arc::new(Material::plain(0xff_ffff))), Place::ORIGIN);
    for (width, height) in [(20_000, 4), (4, 40_000)] {
        let mut view = view(width, height, vec3(0.0, 0.0, 5.0), Vec3::ZERO);
        view.camera.lens = Lens::Parallel(1.0);
        let picture = Painter::new().paint(&mut scene, &view);
        let empty = picture.bytes().chunks(4).filter(|p| p[3] == 0).count();
        assert_eq!(empty, 0, "{width} by {height}");
    }
}

/// Seen from the front, what always shows its front looks like what doesn't, also if it is mirrored.
#[test]
fn mirrored_labels() {
    // Another color at each corner.
    let mesh = Mesh::new(Parts {
        positions: [[-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0], [1.0, 1.0]]
            .map(|[x, y]| vec3(x, y * 0.5, 0.0))
            .to_vec(),
        colors: vec![
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0, 1.0],
            [1.0; 4],
        ],
        normals: vec![Vec3::Z; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Parts::default()
    });
    let mesh = Arc::new(mesh.unwrap());
    let material = Arc::new(Material {
        both_sides: true,
        ..Material::plain(0xff_ffff)
    });
    for scale in [
        vec3(1.0, 1.0, 1.0),
        vec3(-1.0, -1.0, 1.0),
        vec3(-1.0, 1.0, 1.0),
        vec3(1.0, -1.0, 1.0),
        vec3(1.0, 1.0, -1.0),
        vec3(-1.0, 1.0, 0.0),
    ] {
        for turn in [0.0, 30.0, 200.0] {
            let place = Place {
                turn: Turn::z(turn),
                scale,
                ..Place::ORIGIN
            };
            let [is, right] = [true, false].map(|facing| {
                let one = Many {
                    mesh: mesh.clone(),
                    material: material.clone(),
                    places: vec![(place, [1.0; 4])],
                    facing,
                };
                let mut scene = Scene::new();
                scene.add(Thing::Many(Arc::new(one)), Place::ORIGIN);
                let view = view(60, 60, vec3(0.0, 0.0, 5.0), Vec3::ZERO);
                Painter::new().paint(&mut scene, &view)
            });
            let pairs = is.bytes().iter().zip(right.bytes());
            let off = pairs.filter(|(a, b)| a.abs_diff(**b) > 8).count();
            assert!(off < 60, "{scale:?} {turn}: {off} numbers differ");
        }
    }
}

/// What is asked for fits into the picture, and fills it, with every lens that there is.
#[test]
fn showing_a_box_with_any_lens() {
    let b = Bounds::of([vec3(-1.0, 0.0, 2.0), vec3(3.0, 1.0, 3.0)]);
    for degrees in [0.2, 1.0, 35.0, 170.0, 178.0] {
        let place = Camera::showing(&b, vec3(1.0, -0.5, 0.3), degrees).place;
        let axis = |v: Vec3| place.turn.apply(v);
        let half = (f64::from(degrees) * 0.5).to_radians().tan();
        let largest = b.corners().iter().fold(0.0_f64, |most, &c| {
            let c = c - place.at;
            let far = -c.dot(axis(Vec3::Z));
            assert!(far > 0.0, "{degrees}");
            let aside = c.dot(axis(Vec3::X)).abs().max(c.dot(axis(Vec3::Y)).abs());
            most.max(f64::from(aside / far) / half)
        });
        assert!((largest - 1.0).abs() < 1e-2, "{degrees}: {largest}");
    }
}

#[test]
fn powers_of_two_are_numbers() {
    let mut last = 0.0;
    // 2 to the power of 128 is no number any more.
    for i in 0..1000 {
        let x = 127.0 + i as f32 * 1e-3;
        let (is, right) = (f64::from(exp2(x)), f64::from(x).exp2());
        assert!(is > last && is.is_finite(), "{x}: {is}");
        assert!((is / right - 1.0).abs() < 1e-3, "{x}: {is} {right}");
        last = is;
    }
}
