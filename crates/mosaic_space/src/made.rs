//! Makes shapes, materials and light from numbers.
//!
//! The names of the cases have the order that they have in `std/ui/scene3d.mos`.

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use mosaic_3d::{Background, Cover, Environment, Light, Material, Mesh, Shape, Vec3, vec3};

use crate::numbers::Numbers;

const SHAPES: [&str; 9] = [
    "box", "sphere", "cylinder", "cone", "capsule", "plane", "panel", "disc", "ring",
];
const COVERS: [&str; 2] = ["auto", "glass"];
const SURROUNDINGS: [&str; 3] = ["studio", "sky", "even"];

/// What a mesh is made of when nothing says so: `Material()` in the library.
pub(crate) const WHITE: [f32; 14] = [
    1.0, 1.0, 1.0, 1.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0,
];

/// What was made from some numbers, as long as something has it. Equal things share it, which saves memory, and time when
/// it is painted.
pub(crate) struct Kept<T> {
    all: HashMap<Box<[u32]>, Weak<T>>,
    /// At this length, it is time to look for what nobody has any more.
    full: usize,
}

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Self {
            all: HashMap::new(),
            full: 64,
        }
    }
}

impl<T> Kept<T> {
    pub fn get(&mut self, numbers: &[f32], make: impl FnOnce(Numbers) -> Arc<T>) -> Arc<T> {
        let key: Box<[u32]> = numbers.iter().map(|v| v.to_bits()).collect();
        if let Some(found) = self.all.get(&key).and_then(Weak::upgrade) {
            return found;
        }
        if self.all.len() >= self.full {
            self.all.retain(|_, one| one.strong_count() > 0);
            self.full = 2 * self.all.len().max(32);
        }
        let new = make(Numbers(numbers));
        self.all.insert(key, Arc::downgrade(&new));
        new
    }
}

pub(crate) fn shape(mut n: Numbers) -> Mesh {
    let name = n.case(&SHAPES);
    let (a, b) = (n.length(), n.length());
    match name {
        "box" => Mesh::rounded(a, b, n.length(), n.length()),
        "sphere" => Mesh::sphere(a),
        "cylinder" => Mesh::cylinder(a, b),
        "cone" => Mesh::cone(0.0, a, b),
        "capsule" => Mesh::capsule(a, b),
        "panel" => Mesh::panel(a, b),
        "disc" => Mesh::disc(a, 0.0),
        "ring" => Mesh::torus(a, b * 0.5),
        _ => Mesh::plane(a, b),
    }
}

pub(crate) fn material(mut n: Numbers) -> Material {
    let (color, opacity) = n.color();
    let (roughness, metal, coat) = (n.next(), n.next(), n.next());
    let (glow, bright) = n.color();
    let (lit, both_sides, cover) = (n.flag(), n.flag(), n.case(&COVERS));
    let share = |v: f32| v.clamp(0.0, 1.0);
    let (color, cover) = match cover {
        // All light goes through it, and takes as much of the color as there is.
        "glass" => (Vec3::ONE.mix(color, opacity).with(0.0), Cover::Glass),
        _ if opacity < 1.0 => (color.with(opacity), Cover::Partly),
        _ => (color.with(1.0), Cover::Whole),
    };
    Material {
        color,
        roughness: share(roughness),
        metal: share(metal),
        coat: share(coat),
        glow: glow * bright,
        cover,
        both_sides,
        plain: !lit,
        casts_shadow: lit,
        ..Material::default()
    }
}

/// The light from all around a scene.
pub(crate) struct Surroundings {
    pub light: Arc<Environment>,
    pub strength: f32,
    /// The lamp that belongs to it.
    pub lamp: Light,
    pub background: Background,
}

impl Surroundings {
    pub fn new(mut n: Numbers, kept: &mut Kept<Environment>) -> Self {
        let all = n;
        let kind = n.case(&SURROUNDINGS);
        // Where the lamp is, how strong it is, and how large it looks in degrees. The one of the studio is where the
        // largest lamp of the renderer's studio is, so shadows and reflections fit together.
        let above = (vec3(-0.55, 0.85, 0.6), 1.5, 6.0);
        let (light, (place, strength, size)) = match kind {
            "sky" => {
                let sun = n.place();
                (Environment::sky(sun), (sun, 3.0, 1.5))
            }
            "even" => {
                let (color, share) = n.color();
                (Environment::even(color * share), above)
            }
            _ => (Environment::studio(), above),
        };
        // Computing one takes longer than a picture, so equal ones are the same.
        let its_own = all.0.len() - n.0.len();
        let light = kept.get(&all.0[..its_own], |_| light);
        let (all_around, lamp) = (n.length(), n.length());
        let color = if kind == "sky" {
            vec3(1.0, 0.95, 0.86)
        } else {
            Vec3::ONE
        };
        Self {
            light,
            strength: all_around,
            lamp: Light {
                shape: Shape::Sun { size },
                ..Light::sun(-place, strength * lamp).colored(color)
            },
            background: if n.flag() {
                Background::Environment(0.0)
            } else {
                Background::Clear
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of the cases of an enum of the library.
    fn cases(name: &str) -> Vec<String> {
        let library = include_str!("../../../std/ui/scene3d.mos");
        let from = library.find(&format!("enum {name} {{")).unwrap();
        let (body, _) = library[from..].split_once("\n}").unwrap();
        let words = body.lines().flat_map(|line| {
            let code = line.split("//").next().unwrap_or("");
            code.split("case ").skip(1).map(str::to_owned)
        });
        let end = |c: char| !c.is_alphanumeric() && c != '_';
        words
            .map(|w| w.split(end).next().unwrap_or("").to_owned())
            .collect()
    }

    #[test]
    fn cases_have_the_order_of_the_library() {
        assert_eq!(cases("Shape"), SHAPES);
        assert_eq!(cases("Cover"), COVERS);
        assert_eq!(cases("Surroundings"), SURROUNDINGS);
    }

    #[test]
    fn shapes_are_as_large_as_they_say() {
        let size = |numbers: &[f32]| shape(Numbers(numbers)).bounds().size().array();
        let same = |numbers: &[f32], wanted: [f32; 3]| {
            let got = size(numbers);
            let far = (0..3).map(|i| (got[i] - wanted[i]).abs());
            assert!(far.fold(0.0, f32::max) < 1e-5, "{numbers:?}: {got:?}");
        };
        same(&[0.0, 1.0, 2.0, 3.0, 0.25], [1.0, 2.0, 3.0]);
        same(&[1.0, 2.0], [4.0, 4.0, 4.0]);
        same(&[2.0, 1.0, 3.0], [2.0, 3.0, 2.0]);
        same(&[3.0, 1.0, 3.0], [2.0, 3.0, 2.0]);
        same(&[4.0, 1.0, 3.0], [2.0, 3.0, 2.0]);
        same(&[5.0, 2.0, 3.0], [2.0, 0.0, 3.0]);
        same(&[6.0, 2.0, 3.0], [2.0, 3.0, 0.0]);
        same(&[7.0, 2.0], [4.0, 0.0, 4.0]);
        // The tube is 0.5 thick, half of it outside of the radius.
        same(&[8.0, 2.0, 0.5], [4.5, 0.5, 4.5]);
        // Something can have no height, but not less than that.
        same(&[0.0, 1.0, -2.0, 1.0, 0.0], [1.0, 0.0, 1.0]);
        for senseless in [f32::NAN, f32::INFINITY, 1e30] {
            let mesh = shape(Numbers(&[0.0, senseless, 1.0, 1.0]));
            assert!(mesh.vertices().iter().all(|v| v.at.is_finite()));
        }
        assert_eq!(shape(Numbers(&[])).bounds().size(), Vec3::ZERO);
    }

    #[test]
    fn materials() {
        let numbers = |change: &dyn Fn(&mut [f32])| {
            let mut all = WHITE;
            change(&mut all);
            material(Numbers(&all))
        };
        let chalk = numbers(&|_| {});
        assert_eq!((chalk.color, chalk.cover), ([1.0; 4], Cover::Whole));
        assert_eq!((chalk.roughness, chalk.glow), (0.5, Vec3::ZERO));
        assert!(!chalk.plain && chalk.casts_shadow && !chalk.both_sides);
        let half = numbers(&|n| n[3] = 0.5);
        assert_eq!((half.color[3], half.cover), (0.5, Cover::Partly));
        let red_glass = numbers(&|n| (n[1], n[2], n[13]) = (0.0, 0.0, 1.0));
        assert_eq!(red_glass.color, [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(red_glass.cover, Cover::Glass);
        let data = numbers(&|n| n[11] = 0.0);
        assert!(data.plain && !data.casts_shadow);
        let lamp = numbers(&|n| (n[7], n[10]) = (1.0, 0.5));
        assert_eq!(lamp.glow, vec3(0.5, 0.0, 0.0));
    }

    #[test]
    fn equal_numbers_are_made_once_while_something_has_them() {
        let mut kept: Kept<Mesh> = Kept::default();
        let mut made = 0;
        let mut get = |kept: &mut Kept<Mesh>, high: f32| {
            kept.get(&[0.0, 1.0, high, 1.0], |n| {
                made += 1;
                Arc::new(shape(n))
            })
        };
        let first = get(&mut kept, 1.0);
        assert!(Arc::ptr_eq(&first, &get(&mut kept, 1.0)));
        for high in 0..1000 {
            get(&mut kept, high as f32);
        }
        assert!(kept.all.len() <= 64);
        assert!(Arc::ptr_eq(&first, &get(&mut kept, 1.0)));
        assert_eq!(made, 1000);
    }
}
