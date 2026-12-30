//! Makes shapes, materials and light from numbers.
//!
//! The names of the cases have the order that they have in `std/ui/scene3d.mos`.

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use mosaic_3d::{
    Background, Cover, Edge, Environment, Light, Line, Look, Material, Mesh, Parts, Picture,
    Pictures, Place, Shape, Textures, Vec3, vec3,
};

use mosaic_abi::{Between, NodeKind, Pixels, PropId};

use crate::numbers::Numbers;

const SHAPES: [&str; 12] = [
    "box",
    "sphere",
    "cylinder",
    "cone",
    "capsule",
    "rod",
    "plane",
    "panel",
    "disc",
    "ring",
    "triangles",
    "heights",
];
const COVERS: [&str; 3] = ["auto", "glass", "shadow"];
const LIGHTS: [&str; 3] = ["sun", "point", "spot"];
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
        let key = numbers.iter().map(|v| v.to_bits()).collect();
        self.by_key(key, || make(Numbers(numbers)))
    }

    /// What was made under a key, if something still has it.
    pub fn known(&self, key: &[u32]) -> Option<Arc<T>> {
        self.all.get(key).and_then(Weak::upgrade)
    }

    pub fn by_key(&mut self, key: Box<[u32]>, make: impl FnOnce() -> Arc<T>) -> Arc<T> {
        if let Some(found) = self.all.get(&key).and_then(Weak::upgrade) {
            return found;
        }
        if self.all.len() >= self.full {
            self.all.retain(|_, one| one.strong_count() > 0);
            self.full = 2 * self.all.len().max(32);
        }
        let new = make();
        self.all.insert(key, Arc::downgrade(&new));
        new
    }
}

/// What a thing with a shape is for the renderer.
#[derive(Clone)]
pub(crate) struct Form {
    pub mesh: Arc<Mesh>,
    /// Where the mesh is in the thing, and how large. Many things of different sizes share one this way, and are painted at once.
    pub own: Place,
    /// Its places count from where the thing is, and not from its middle.
    pub is_placed: bool,
}

/// Makes a shape, or takes one that is there.
pub(crate) fn form(numbers: Numbers, kept: &mut Kept<Mesh>) -> Form {
    let mut n = numbers;
    let name = n.case(&SHAPES);
    if name == "rod" {
        let (from, to) = (n.place(), n.place());
        let own = Place::rod(from, to, n.length());
        let unit = [case(&SHAPES, "cylinder"), 1.0, 1.0];
        return Form {
            mesh: kept.get(&unit, |n| Arc::new(shape(n))),
            own,
            is_placed: true,
        };
    }
    let (a, b, c, radius) = (n.length(), n.length(), n.length(), n.length());
    // What has no thickness has no directions at right angles to it that could be scaled.
    let scale = match name {
        "box" if radius == 0.0 => vec3(a, b, c),
        "sphere" => Vec3::splat(a),
        "cylinder" => vec3(a, b, a),
        _ => Vec3::ZERO,
    };
    let is_shared = scale.is_finite() && scale.smallest() > 0.0;
    let unit = [case(&SHAPES, name), 1.0, 1.0, 1.0, 0.0];
    let own = Place {
        scale: if is_shared { scale } else { Vec3::ONE },
        ..Place::ORIGIN
    };
    let of = if is_shared { &unit[..] } else { numbers.0 };
    Form {
        mesh: kept.get(of, |n| Arc::new(shape(n))),
        own,
        is_placed: matches!(name, "triangles" | "heights"),
    }
}

/// The number of a case.
fn case(all: &[&str], name: &str) -> f32 {
    let found = all.iter().position(|one| *one == name);
    found.unwrap_or(all.len()) as f32
}

/// The triangles between places, without those that name a place that isn't there.
fn triangles(mut n: Numbers) -> Mesh {
    let count = n.count();
    let positions: Vec<Vec3> = (0..count).map(|_| n.place()).collect();
    let count = n.count();
    let corners: Vec<f32> = (0..count).map(|_| n.next()).collect();
    let is_there = |i: &f32| *i >= 0.0 && (*i as usize) < positions.len();
    let (whole, _) = corners.as_chunks::<3>();
    let whole = whole.iter().filter(|t| t.iter().all(is_there));
    let indices: Vec<u32> = whole.flatten().map(|i| *i as u32).collect();
    let is_empty = indices.is_empty();
    let parts = Parts {
        positions,
        indices,
        ..Parts::default()
    };
    let mesh = (!is_empty).then(|| Mesh::new(parts).ok()).flatten();
    mesh.unwrap_or_else(|| Mesh::plane(0.0, 0.0))
}

/// Land from rows of heights, with the first row at the back. Without two rows of two it is empty.
fn heights(mut n: Numbers) -> Mesh {
    let count = n.count();
    let values: Vec<f32> = (0..count).map(|_| n.next()).collect();
    let across = n.next().clamp(0.0, count as f32) as usize;
    let (width, depth) = (n.length(), n.length());
    let rows = count.checked_div(across).unwrap_or(0);
    if across < 2 || rows < 2 {
        return Mesh::plane(0.0, 0.0);
    }
    let part = |i: usize, of: usize| i as f32 / (of - 1) as f32;
    let all = (0..rows).flat_map(|row| (0..across).map(move |column| (row, column)));
    let of = |(row, column): (usize, usize)| {
        let (u, v) = (part(column, across), part(row, rows));
        let y = values[row * across + column];
        let at = vec3(width * (u - 0.5), y, depth * (v - 0.5));
        (at, [u, v])
    };
    let (positions, uvs): (Vec<Vec3>, Vec<[f32; 2]>) = all.map(of).unzip();
    let mut indices = Vec::with_capacity((rows - 1) * (across - 1) * 6);
    for row in 0..rows - 1 {
        for column in 0..across - 1 {
            let back = (row * across + column) as u32;
            let front = back + across as u32;
            // The way across that is less steep makes ridges and valleys straighter.
            let rise = |a: u32, b: u32| (values[a as usize] - values[b as usize]).abs();
            indices.extend(if rise(back, front + 1) < rise(back + 1, front) {
                [back, front, front + 1, back, front + 1, back + 1]
            } else {
                [back, front, back + 1, back + 1, front, front + 1]
            });
        }
    }
    let mut parts = Parts {
        positions,
        uvs,
        indices,
        ..Parts::default()
    };
    parts.smooth();
    Mesh::new(parts).unwrap_or_else(|_| Mesh::plane(0.0, 0.0))
}

fn shape(mut n: Numbers) -> Mesh {
    let name = n.case(&SHAPES);
    match name {
        "triangles" => return triangles(n),
        "heights" => return heights(n),
        _ => {}
    }
    let (a, b) = (n.length(), n.length());
    match name {
        "box" => Mesh::rounded(a, b, n.length(), n.length()),
        "sphere" => Mesh::sphere(a),
        "cylinder" => Mesh::cylinder(a, b),
        "cone" => Mesh::cone(0.0, a, b),
        "capsule" => Mesh::capsule(a, b),
        "panel" => Mesh::panel(a, b),
        "disc" => Mesh::disc(a, b.min(a)),
        "ring" => Mesh::torus(a, b * 0.5),
        _ => Mesh::plane(a, b),
    }
}

/// A picture that can lie on things.
#[derive(Default)]
pub(crate) struct Film {
    textures: Textures,
    is_opaque: bool,
}

/// What a picture is for the renderer. Nothing if it can't be one.
pub(crate) fn film(from: &Pixels) -> Option<Film> {
    let plain = |pixel: &u32| {
        let [r, g, b, a] = pixel.to_le_bytes();
        let own = |v: u8| match a {
            0 => 0,
            _ => ((u32::from(v) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8,
        };
        [own(r), own(g), own(b), a]
    };
    let picture = Picture {
        width: from.width,
        height: from.height,
        pixels: from.pixels.iter().map(plain).collect(),
    };
    let is_opaque = picture.pixels.iter().all(|[.., a]| *a == 255);
    let look = Look {
        edges: [Edge::Hold; 2],
        sharp: false,
    };
    let pictures = Pictures {
        color: Some(&picture),
        ..Pictures::default()
    };
    let textures = Textures::pack(&pictures, is_opaque, look).ok()?;
    Some(Film {
        textures,
        is_opaque,
    })
}

/// A material with something on it. Where that can be seen through, so can the whole.
pub(crate) fn covered(material: &Material, with: &Film) -> Material {
    let cover = match material.cover {
        Cover::Whole if !with.is_opaque => Cover::Partly,
        cover => cover,
    };
    Material {
        cover,
        textures: with.textures.clone(),
        ..material.clone()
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
        "shadow" => (color.with(opacity), Cover::Shadow),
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
        casts_shadow: lit && cover != Cover::Shadow,
        ..Material::default()
    }
}

/// The strength of a light in which something white is white.
const WHOLE: f32 = std::f32::consts::PI;

/// The light of a lamp of a color that shines this way.
pub(crate) fn light(mut n: Numbers, mut color: Numbers, way: Vec3) -> Light {
    let light = match n.case(&LIGHTS) {
        "point" => {
            let reach = n.length();
            let light = Light::point(WHOLE);
            if n.flag() {
                Light {
                    strength: WHOLE * reach * reach,
                    ..light
                }
            } else {
                light.without_fading()
            }
        }
        "spot" => {
            let (angle, reach) = (n.length(), n.length());
            Light::spot(Vec3::ZERO, (angle * 0.5).min(89.0), WHOLE * reach * reach)
        }
        _ => Light {
            shape: Shape::Sun { size: 1.5 },
            ..Light::sun(Vec3::ZERO, WHOLE)
        },
    };
    let (color, opacity) = color.color();
    Light {
        direction: way.normalized_or(-Vec3::Y),
        shadows: n.flag(),
        ..light.colored(color * opacity)
    }
}

/// What a line looks like, whose color is that of its material.
pub(crate) fn line(mut n: Numbers, mut color: Numbers) -> Line {
    let width = n.length();
    let count = n.next().max(0.0) as usize;
    let (color, opacity) = color.color();
    Line {
        // A place whose numbers aren't all there isn't one.
        points: (n.0.as_chunks::<3>().0.iter().take(count))
            .map(|&place| Vec3::from(place))
            .collect(),
        color: [color.x, color.y, color.z, opacity],
        width,
    }
}

/// See [`mosaic_abi::Space::between`]. Nothing if all of them are the same.
pub(crate) fn between(kind: NodeKind, prop: PropId, from: &[f32], to: &[f32]) -> Vec<Between> {
    use mosaic_abi::Kept as K;
    let mut found = Vec::new();
    let mut add = |at: usize, kept: K, from: f32, to: f32| {
        let at = at as u32;
        found.push(Between { at, kept, from, to });
    };
    let same_length = from.len() == to.len();
    let same_case = same_length && from.first() == to.first();
    match prop {
        // The camera goes the shorter way around.
        PropId::Turn if kind == NodeKind::SceneView => {
            if let (&[from], &[to]) = (from, to) {
                add(
                    0,
                    K::Plain,
                    from + ((to - from) / 360.0).round() * 360.0,
                    to,
                );
            }
        }
        PropId::At | PropId::Turn | PropId::Tilt | PropId::Roll | PropId::Middle if same_length => {
            for (at, (from, to)) in from.iter().zip(to).enumerate() {
                add(at, K::Plain, *from, *to);
            }
        }
        PropId::Distance => {
            if let (&[from], &[to]) = (from, to)
                && from > 0.0
                && to > 0.0
            {
                add(0, K::Logarithm, from.ln(), to.ln());
            }
        }
        PropId::Shape if same_case => {
            for at in sizes(from, to) {
                add(at, K::Plain, from[at], to[at]);
            }
        }
        PropId::Beam if same_case => {
            let count = match Numbers(to).case(&LIGHTS) {
                "point" => 1,
                "spot" => 2,
                _ => 0,
            };
            for at in 1..=count {
                add(at, K::Plain, from[at], to[at]);
            }
        }
        // All but the number of places, which is the same.
        PropId::Path if same_length => {
            for at in (0..to.len()).filter(|at| *at != 1) {
                add(at, K::Plain, from[at], to[at]);
            }
        }
        PropId::Material if same_length && to.len() == WHITE.len() => {
            surface(from, to, &mut add);
        }
        // How much there is of a clip. Another one begins with nothing, and what was there before goes away meanwhile.
        PropId::Playing => {
            if let (Some(before), Some(after)) = (from.first(), to.first()) {
                let is_same = from[1..] == to[1..];
                add(0, K::Plain, if is_same { *before } else { 0.0 }, *after);
            }
        }
        PropId::Poses if same_length => named(from, to, 1, &mut |at| {
            add(at, K::Plain, from[at], to[at]);
        }),
        PropId::Tints if same_length => named(from, to, 4, &mut |at| {
            tint(from, to, at, &mut add);
        }),
        PropId::Materials if same_length => named(from, to, WHITE.len(), &mut |at| {
            let end = at + WHITE.len();
            let (a, b) = (&from[at..end], &to[at..end]);
            surface(a, b, &mut |i, kept, from, to| add(at + i, kept, from, to));
        }),
        // Its strength and its lamp stand before the last number.
        PropId::Environment if from.len() > 3 && to.len() > 3 => {
            for back in [3, 2] {
                let of = |n: &[f32]| n[n.len() - back];
                add(to.len() - back, K::Plain, of(from), of(to));
            }
        }
        _ => {}
    }
    if found.iter().all(|one| one.from == one.to) {
        found.clear();
    }
    found
}

/// What a number that moves is added with: its place, how it is kept, and from where to where it goes.
type Add<'a> = dyn FnMut(usize, mosaic_abi::Kept, f32, f32) + 'a;

/// A color that begins at a place, with its opacity.
fn tint(from: &[f32], to: &[f32], first: usize, add: &mut Add<'_>) {
    use mosaic_abi::Kept as K;
    let whole = first + 3;
    for part in 0..3 {
        let of = |n: &[f32]| n[first + part] * n[whole];
        add(first + part, K::Tint(3 - part as u8), of(from), of(to));
    }
    add(whole, K::Opacity, from[whole], to[whole]);
}

/// All of a material.
fn surface(from: &[f32], to: &[f32], add: &mut Add<'_>) {
    for first in [COLOR, GLOW] {
        tint(from, to, first, add);
    }
    for at in PLAIN {
        add(at, mosaic_abi::Kept::Plain, from[at], to[at]);
    }
}

/// Calls `each` for the places at which the values of a list begin that has a name before each one, with so many numbers. Nothing if the names
/// aren't the same.
fn named(from: &[f32], to: &[f32], count: usize, each: &mut dyn FnMut(usize)) {
    let mut found = Vec::new();
    let all = to.first().map_or(0, |all| *all as usize);
    let mut at = 1;
    for _ in 0..all {
        let first = at + 1 + to.get(at).map_or(0, |letters| *letters as usize);
        if first + count > to.len() || from[at..first] != to[at..first] {
            return;
        }
        found.push(first);
        at = first + count;
    }
    if from.first() == to.first() {
        found.into_iter().for_each(each);
    }
}

/// Where the numbers of a material stand that move: the first ones of its two colors, and the others.
const COLOR: usize = 0;
const GLOW: usize = 7;
const PLAIN: [usize; 3] = [4, 5, 6];

/// Which numbers of a shape say how large it is, or where its points are, if there is something between it and the other one.
fn sizes(from: &[f32], to: &[f32]) -> std::ops::Range<usize> {
    let nothing = 0..0;
    let name = Numbers(to).case(&SHAPES);
    if !matches!(name, "triangles" | "heights") {
        return 1..to.len();
    }
    if to.get(1) != from.get(1) {
        return nothing;
    }
    let count = to.get(1).map_or(0, |count| *count as usize);
    let each = if name == "triangles" { 3 } else { 1 };
    let end = (2 + count * each).min(to.len());
    // The corners of triangles have to be the same, and the length of a row.
    let fixed = if name == "triangles" {
        to.len()
    } else {
        (end + 1).min(to.len())
    };
    if to[end..fixed] == from[end..fixed] {
        2..end
    } else {
        nothing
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
        assert_eq!(cases("LightKind"), LIGHTS);
    }

    #[test]
    fn shapes_are_as_large_as_they_say() {
        let mut kept = Kept::default();
        let mut size = |numbers: &[f32]| {
            let form = form(Numbers(numbers), &mut kept);
            let bounds = form.mesh.bounds().transformed(&form.own.matrix());
            bounds.size().array()
        };
        let mut same = |numbers: &[f32], wanted: [f32; 3]| {
            let got = size(numbers);
            let far = (0..3).map(|i| (got[i] - wanted[i]).abs());
            assert!(far.fold(0.0, f32::max) < 1e-5, "{numbers:?}: {got:?}");
        };
        same(&[0.0, 1.0, 2.0, 3.0, 0.25], [1.0, 2.0, 3.0]);
        same(&[1.0, 2.0], [4.0, 4.0, 4.0]);
        same(&[2.0, 1.0, 3.0], [2.0, 3.0, 2.0]);
        same(&[3.0, 1.0, 3.0], [2.0, 3.0, 2.0]);
        same(&[4.0, 1.0, 3.0], [2.0, 3.0, 2.0]);
        same(&[5.0, 1.0, 1.0, 0.0, 1.0, 5.0, 0.0, 0.5], [1.0, 4.0, 1.0]);
        same(&[6.0, 2.0, 3.0], [2.0, 0.0, 3.0]);
        same(&[7.0, 2.0, 3.0], [2.0, 3.0, 0.0]);
        same(&[8.0, 2.0, 0.0], [4.0, 0.0, 4.0]);
        same(&[8.0, 2.0, 1.0], [4.0, 0.0, 4.0]);
        // The tube is 0.5 thick, half of it outside of the radius.
        same(&[9.0, 2.0, 0.5], [4.5, 0.5, 4.5]);
        // Something can have no height, but not less than that.
        same(&[0.0, 1.0, -2.0, 1.0, 0.0], [1.0, 0.0, 1.0]);
        // Three points, a triangle of them, and one with a point that isn't there.
        let points = [0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0, 0.0];
        let corners = [6.0, 0.0, 1.0, 2.0, 0.0, 1.0, 3.0];
        let all = [&[10.0, 3.0][..], &points, &corners].concat();
        same(&all, [2.0, 3.0, 0.0]);
        same(&[10.0, 9.0, 1.0], [0.0; 3]);
        // Two rows of three heights, and too few for rows.
        let land = [11.0, 6.0, 0.0, 1.0, 0.0, 0.0, 2.0, 0.0, 3.0, 4.0, 5.0];
        same(&land, [4.0, 2.0, 5.0]);
        same(&[11.0, 2.0, 0.0, 1.0, 2.0, 4.0, 5.0], [0.0; 3]);
        same(&[11.0, 2.0, 0.0, 1.0, 0.0, 4.0, 5.0], [0.0; 3]);
        for senseless in [f32::NAN, f32::INFINITY, 1e30] {
            let mesh = form(Numbers(&[0.0, senseless, 1.0, 1.0]), &mut Kept::default()).mesh;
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
        let floor = numbers(&|n| n[13] = 2.0);
        assert!(floor.cover == Cover::Shadow && !floor.casts_shadow);
        let lamp = numbers(&|n| (n[7], n[10]) = (1.0, 0.5));
        assert_eq!(lamp.glow, vec3(0.5, 0.0, 0.0));
    }

    #[test]
    fn lights() {
        let down = vec3(0.0, -5.0, 0.0);
        let light = |kind: &[f32], way: Vec3| {
            let beam = [kind, &[1.0]].concat();
            super::light(Numbers(&beam), Numbers(&WHITE), way)
        };
        let sun = light(&[0.0], down);
        assert_eq!((sun.direction, sun.strength), (-Vec3::Y, WHOLE));
        // Nowhere is down.
        assert_eq!(light(&[0.0], Vec3::ZERO).direction, -Vec3::Y);
        let near = light(&[1.0, 2.0, 1.0], down);
        assert!(near.fades && near.shadows && near.strength == 4.0 * WHOLE);
        let even = light(&[1.0, 2.0, 0.0], down);
        assert!(!even.fades && even.strength == WHOLE);
        let spot = light(&[2.0, 40.0, 1.0], vec3(5.0, 0.0, 0.0));
        assert!(matches!(spot.shape, Shape::Spot { outer: 20.0, .. }));
        assert_eq!(spot.direction, Vec3::X);
        // Half of a color is half of its light.
        let mut half = WHITE;
        half[3] = 0.5;
        let half = super::light(Numbers(&[0.0, 1.0]), Numbers(&half), down);
        assert_eq!(half.color, Vec3::splat(0.5));
    }

    #[test]
    fn lines() {
        let line = |numbers: &[f32]| line(Numbers(numbers), Numbers(&WHITE));
        let two = line(&[3.0, 2.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!((two.width, two.color), (3.0, [1.0; 4]));
        assert_eq!(two.points, [vec3(1.0, 2.0, 3.0), vec3(4.0, 5.0, 6.0)]);
        // Half of a place, more of them than there are, and fewer than nothing.
        assert_eq!(line(&[3.0, 2.0, 1.0, 2.0, 3.0, 4.0]).points.len(), 1);
        assert_eq!(line(&[3.0, 1e30, 1.0, 2.0, 3.0]).points.len(), 1);
        assert_eq!(line(&[3.0, -1.0, 1.0, 2.0, 3.0]).points, []);
        assert_eq!(line(&[]).points, []);
    }

    #[test]
    fn what_moves() {
        use mosaic_abi::Kept as K;
        let of = |kind, prop, from: &[f32], to: &[f32]| -> Vec<(u32, K, f32, f32)> {
            let all = between(kind, prop, from, to).into_iter();
            all.map(|b| (b.at, b.kept, b.from, b.to)).collect()
        };
        let mesh = |prop, from: &[f32], to: &[f32]| of(NodeKind::Mesh, prop, from, to);
        let scene = |prop, from: &[f32], to: &[f32]| of(NodeKind::SceneView, prop, from, to);
        let plain = |at, from, to| (at, K::Plain, from, to);
        assert_eq!(
            mesh(PropId::Turn, &[350.0], &[10.0]),
            [plain(0, 350.0, 10.0)]
        );
        assert_eq!(
            scene(PropId::Turn, &[350.0], &[10.0]),
            [plain(0, -10.0, 10.0)]
        );
        assert_eq!(
            scene(PropId::Turn, &[0.0], &[1000.0]),
            [plain(0, 1080.0, 1000.0)]
        );
        // A whole turn is nothing for a camera.
        assert_eq!(scene(PropId::Turn, &[0.0], &[360.0]), []);
        let far = scene(PropId::Distance, &[1.0], &[4.0]);
        assert_eq!(far, [(0, K::Logarithm, 0.0, 4f32.ln())]);
        assert_eq!(scene(PropId::Distance, &[0.0], &[4.0]), []);
        // A ball grows, but nothing is between a ball and a box.
        assert_eq!(
            mesh(PropId::Shape, &[1.0, 2.0], &[1.0, 3.0]),
            [plain(1, 2.0, 3.0)]
        );
        assert_eq!(mesh(PropId::Shape, &[7.0, 2.0, 1.0], &[8.0, 2.0, 0.0]), []);
        // One point and one triangle of it.
        let from = [10.0, 1.0, 0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0];
        let mut to = from;
        to[3] = 5.0;
        assert_eq!(mesh(PropId::Shape, &from, &to)[1], plain(3, 0.0, 5.0));
        to[8] = 1.0;
        assert_eq!(mesh(PropId::Shape, &from, &to), []);
        let land = [11.0, 2.0, 0.0, 0.0, 1.0, 2.0, 2.0];
        let mut higher = land;
        higher[2] = 1.0;
        assert_eq!(mesh(PropId::Shape, &land, &higher).len(), 2);
        higher[4] = 2.0;
        assert_eq!(mesh(PropId::Shape, &land, &higher), []);
        // Each number of a line but how many places it has. If that changes, nothing is between them.
        let route = [2.0, 1.0, 0.0, 0.0, 0.0];
        let all = of(
            NodeKind::Stroke,
            PropId::Path,
            &route,
            &[4.0, 1.0, 0.0, 5.0, 0.0],
        );
        assert_eq!((all.len(), all[0]), (4, plain(0, 2.0, 4.0)));
        assert_eq!(all[2], plain(3, 0.0, 5.0));
        assert_eq!(of(NodeKind::Stroke, PropId::Path, &route, &[2.0, 0.0]), []);
        // Something red that fades keeps its red. How it is covered changes at once.
        let mut red = WHITE;
        (red[1], red[2]) = (0.0, 0.0);
        let mut clear = red;
        (clear[3], clear[13]) = (0.5, 1.0);
        let all = mesh(PropId::Material, &red, &clear);
        assert_eq!(all[0], (0, K::Tint(3), 1.0, 0.5));
        assert_eq!(all[3], (3, K::Opacity, 1.0, 0.5));
        assert!(all.iter().all(|one| one.0 < 11));
        // From a sky to an even light: only the strength and the lamp have something in common.
        let sky = [1.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0];
        let even = [2.0, 1.0, 1.0, 1.0, 1.0, 0.5, 0.0, 1.0];
        let all = scene(PropId::Environment, &sky, &even);
        assert_eq!(all, [plain(5, 1.0, 0.5), plain(6, 1.0, 0.0)]);
        assert_eq!(mesh(PropId::Origin, &[1.0], &[2.0]), []);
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
