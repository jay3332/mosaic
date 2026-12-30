//! What one picture of a scene needs: what can be seen in it, in which order, in which lights, and with which shadows.
//! Everything here is the same for all ways to paint it.
//!
//! All positions are relative to the viewer, so that numbers stay exact far away from the origin.

use std::hash::{DefaultHasher, Hasher};

use crate::environment::Environment;
use crate::material::{Cover, Material};
use crate::math::{Bounds, Matrix, Projection, Vec3, exp2, log2, most, order, sin_cos, vec3};
use crate::mesh::Mesh;
use crate::model::Pose;
use crate::scene::{Item, Scene, facing};
use crate::shade::{Lamp, RECTANGLE, SUN};
use crate::view::View;

/// The most lights that one picture has.
pub(crate) const LAMPS: usize = 32;
/// The most things that all shadows of a picture are cast by, counted once for each shadow that they are on. A light for which
/// too few are left casts none, and later ones that need less still do.
const CASTERS: usize = 1 << 22;
/// The largest part of a tile that a soft shadow is blurred with.
const WIDEST: f32 = 0.15;

/// A mesh in one place.
#[derive(Clone, Copy)]
pub(crate) struct Draw<'a> {
    pub mesh: &'a Mesh,
    pub pose: Option<&'a Pose>,
    pub material: &'a Material,
    pub world: Matrix,
    /// What the color of the material is multiplied with.
    pub color: [f32; 4],
    pub bounds: Bounds,
    /// Which lights reach it, one bit for each.
    pub lamps: u32,
    /// How much of it is there.
    pub fade: f32,
    /// If it isn't 0, only the nearest surface of everything with the same number is painted, because it belongs to something
    /// that isn't there completely.
    pub layer: u32,
    /// How far away its middle is.
    pub far: f32,
}

impl Draw<'_> {
    pub fn is_mirrored(&self) -> bool {
        self.world.determinant() < 0.0
    }

    /// Whether some texels of its shadow are left out.
    pub fn casts_holes(&self) -> bool {
        self.material.cover != Cover::Whole || self.fade < 1.0
    }

    /// Which side of its triangles has to be seen by a light to keep it away, as for [`Screen::add`](crate::raster::Screen::add).
    pub fn casting(&self) -> i32 {
        let holes = matches!(self.material.cover, Cover::Cut(_));
        let side = if self.mesh.is_closed() && !holes {
            // Of something closed only the sides away from the light are needed. Then sides towards it can't get its own
            // shadow, whatever numbers are rounded.
            -1
        } else if self.material.both_sides {
            0
        } else {
            // What can't be seen from behind keeps no light away there either.
            1
        };
        if self.is_mirrored() { -side } else { side }
    }

    /// Whether nothing of its inside shows through itself, however little of it is there.
    fn hides_itself(&self) -> bool {
        self.material.cover == Cover::Whole
            && !self.material.both_sides
            && self.mesh.bulges
            && self.pose.is_none()
    }

    /// Whether its front is seen through its back or the other way around, so that one has to be painted after the other.
    pub fn is_seen_through_itself(&self) -> bool {
        let is_flat = self.pose.is_none() && self.mesh.is_flat();
        self.material.both_sides && self.material.is_transparent() && !is_flat
    }
}

/// What a light sees, on one square of the texture that all shadows share.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shadow {
    /// Directions as seen from the light, each with minus the light's own position along it.
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub ahead: [f32; 4],
    /// How much of the tile's half something takes that is one unit wide (and one unit away, unless rays are parallel); then
    /// `a` and `b`, so that the depth in the texture is `a + b * m`, where `m` is the distance if rays are parallel, and one
    /// divided by it if not; and how far off distances can be because numbers are rounded, which is negative if rays aren't
    /// parallel.
    pub scale: [f32; 4],
    /// Its first column and row, its size, all in texels, and the part of it that blurring may need beyond its edge.
    pub tile: [f32; 4],
}

impl Shadow {
    pub fn projection(&self) -> Projection {
        let [k, a, b, off] = self.scale;
        let depth = if off < 0.0 {
            let mut row = self.ahead.map(|v| v * a);
            row[3] += b;
            row
        } else {
            let mut row = self.ahead.map(|v| v * b);
            row[3] += a;
            row
        };
        let w = if off < 0.0 {
            self.ahead
        } else {
            [0.0, 0.0, 0.0, 1.0]
        };
        Projection([self.right.map(|v| v * k), self.up.map(|v| v * k), depth, w])
    }

    /// Whether nothing is on it, so that there is light everywhere.
    pub fn is_empty(&self) -> bool {
        self.tile[2] == 0.0
    }

    /// How many texels something in a box takes at most that is one unit wide.
    fn texels(&self, b: &Bounds) -> f32 {
        let [k, far, near, off] = self.scale;
        let size = k * self.tile[2] * 0.5;
        if off >= 0.0 {
            return size;
        }
        let [x, y, z, own] = self.ahead;
        // Nothing is on it that is nearer than its own first distance.
        size / (along(b, vec3(x, y, z)).0 + own).max(-near / far)
    }
}

/// Everything that is needed for a picture.
pub(crate) struct Frame<'a> {
    pub view: View,
    pub to_screen: Projection,
    /// 0 if rays are parallel, and 1 otherwise, together with the direction in which the viewer looks.
    pub ahead: [f32; 4],
    /// What covers everything behind it.
    pub solid: Vec<Draw<'a>>,
    /// What doesn't, from the back to the front. What has the same layer is together.
    pub clear: Vec<Draw<'a>>,
    pub lamps: Vec<Lamp>,
    pub shadows: Vec<Shadow>,
    /// Everything, also what can't be seen.
    pub all: Vec<Draw<'a>>,
    /// What casts shadows on each of them, by its place in `all`. Everything could be in the light of every lamp.
    pub casters: Vec<Vec<u32>>,
    /// Texels to a side of the texture with all shadows.
    pub shadow_size: u32,
    /// The light from all around, its strength, and the sine and cosine of its turn.
    pub around: Option<(&'a Environment, f32, (f32, f32))>,
}

/// The planes around what can be seen: everything is on the side where they are positive.
fn planes(p: &Projection) -> [[f32; 4]; 6] {
    let [x, y, z, w] = p.0;
    let add = |a: [f32; 4], b: [f32; 4], k: f32| std::array::from_fn(|i| a[i] + b[i] * k);
    [
        add(w, x, 1.0),
        add(w, x, -1.0),
        add(w, y, 1.0),
        add(w, y, -1.0),
        z,
        add(w, z, -1.0),
    ]
}

/// Whether a part of a box may be on the right side of all planes.
fn meets(planes: &[[f32; 4]], b: &Bounds) -> bool {
    !b.is_empty() && planes.iter().all(|p| most(*p, b.min, b.max) >= 0.0)
}

/// The smallest and the largest distance along a direction.
fn along(b: &Bounds, d: Vec3) -> (f32, f32) {
    let (c, h) = (b.center().dot(d), (b.size() * 0.5).dot(d.abs()));
    (c - h, c + h)
}

/// The distance from a point to the nearest one of a box, and to the farthest one.
fn distances(b: &Bounds, p: Vec3) -> (f32, f32) {
    let near = (b.min - p).max(p - b.max).max(Vec3::ZERO).length();
    let far = (b.min - p).abs().max((b.max - p).abs()).length();
    (near, far)
}

impl Item {
    /// Its copies in the space around the viewer, facing them if they do. So much of it is there.
    fn draws<'a>(
        &'a self,
        fade: f32,
        origin: Vec3,
        toward: &Matrix,
        mut add: impl FnMut(Draw<'a>),
    ) {
        let shifted = |m: Matrix| Matrix {
            at: m.at - origin,
            ..m
        };
        let mut draw = |world: Matrix, color: [f32; 4], bounds: Bounds| {
            add(Draw {
                mesh: &self.mesh,
                pose: self.pose.as_deref(),
                material: &self.material,
                world,
                color,
                bounds,
                lamps: 0,
                fade,
                layer: 0,
                far: 0.0,
            });
        };
        let Some(stamps) = &self.stamps else {
            let bounds = Bounds {
                min: self.bounds.min - origin,
                max: self.bounds.max - origin,
            };
            return draw(shifted(self.world), [1.0; 4], bounds);
        };
        for (matrix, color) in stamps.iter() {
            let mut world = shifted(self.world * *matrix);
            if self.facing {
                world = facing(&world, matrix, toward.x, toward.y);
            }
            let bounds = self.own_bounds().transformed(&world);
            draw(world, *color, bounds);
        }
    }
}

/// Counts numbers as parts of what a hash is made of.
fn count(h: &mut DefaultHasher, numbers: &[f32]) {
    for v in numbers {
        h.write_u32(v.to_bits());
    }
}

impl<'a> Frame<'a> {
    /// A number that stays the same as long as all shadows do, so that they needn't be painted again.
    pub fn shadows_id(&self) -> u64 {
        let mut h = DefaultHasher::new();
        h.write_u32(self.shadow_size);
        // Most things are on several shadows.
        let mut known: Vec<Option<u64>> = vec![None; self.all.len()];
        for (s, casters) in self.shadows.iter().zip(&self.casters) {
            for row in [s.right, s.up, s.ahead, s.scale, s.tile] {
                count(&mut h, &row);
            }
            h.write_usize(casters.len());
            for &i in casters {
                let own = known[i as usize].get_or_insert_with(|| self.all[i as usize].caster_id());
                h.write_u64(*own);
            }
        }
        h.finish()
    }

    /// Something that is on a shadow, by its place in `all`, with as many corners as it needs there.
    pub fn caster(&self, shadow: &Shadow, index: u32) -> Draw<'a> {
        let draw = self.all[index as usize];
        draw.sized(shadow.texels(&draw.bounds))
    }

    /// For a scene that is up to date.
    pub fn new(scene: &'a Scene, view: &View) -> Self {
        let view = View {
            width: view.width.max(1),
            height: view.height.max(1),
            quality: view.quality.checked(),
            ..*view
        };
        let camera = view.camera;
        let origin = camera.place.at;
        let axis = |v: Vec3| camera.place.turn.normalized().apply(v);
        let toward = Matrix {
            x: axis(Vec3::X),
            y: axis(Vec3::Y),
            z: axis(Vec3::Z),
            at: Vec3::ZERO,
        };
        let ahead = -toward.z;
        let (wide, zoom) = (view.is_wide(), view.zoom());
        // How far away the middle of a box is.
        let middle = |b: &Bounds| {
            let c = b.center();
            if wide { c.length() } else { c.dot(ahead) }
        };

        // What is behind the viewer, or beside the picture, can only be known without distances.
        let sides: Vec<[f32; 4]> = planes(&view.projection(1.0, 2.0))[..4].to_vec();
        let (mut all, mut near, mut far) = (Vec::new(), f32::INFINITY, 0.0_f32);
        let mut visible = Vec::new();
        // What ignores light has no shadows on it either.
        let shows = |m: &Material| m.cover != Cover::Shadow || !m.plain;
        let items = scene.items();
        for (item, fade) in items.filter(|(i, fade)| fade.part > 0.0 && shows(&i.material)) {
            item.draws(fade.part, origin, &toward, |draw| {
                if !draw.bounds.min.is_finite() || !draw.bounds.max.is_finite() {
                    return;
                }
                all.push(draw);
                let (from, to) = along(&draw.bounds, ahead);
                if to > 0.0 && meets(&sides, &draw.bounds) {
                    (near, far) = (near.min(from), far.max(to));
                    // Something that begins behind the viewer can be as large as it wants.
                    let size = zoom / if wide { from.max(0.0) } else { 1.0 };
                    visible.push(Draw {
                        layer: fade.layer,
                        far: if draw.material.cover == Cover::Shadow {
                            // They are below everything else that can be seen through.
                            f32::INFINITY
                        } else {
                            middle(&draw.bounds)
                        },
                        ..draw.sized(size)
                    });
                }
            });
        }
        if visible.is_empty() {
            (near, far) = (0.1, 1.0);
        }
        // A bit more, because of rounding.
        let far = far * 1.0001 + 1e-6;
        let near = if wide {
            (near * 0.9999).max(far * 2e-4)
        } else {
            near.max(0.0) * 0.9999
        };
        let to_screen = view.projection(near, far);

        let mut lamps = lamps(scene, origin, &visible);
        for draw in &mut visible {
            draw.lamps = lamps.iter().enumerate().fold(0, |mask, (i, (lamp, _))| {
                mask | u32::from(reaches(lamp, &draw.bounds)) << i
            });
        }
        let seen = Seen {
            window: view.window(),
            ahead,
            near,
            far,
            wide,
            origin,
        };
        let (shadows, casters) = if view.quality.shadows > 0 {
            seen.shadows(&mut lamps, &visible, &all, view.quality.shadows)
        } else {
            (Vec::new(), Vec::new())
        };

        let (solid, clear) = in_order(&visible, scene.layers(), middle);
        Self {
            view,
            to_screen,
            ahead: ahead.with(if wide { 1.0 } else { 0.0 }),
            solid,
            clear,
            all,
            lamps: lamps.into_iter().map(|(lamp, _)| lamp).collect(),
            shadows,
            casters,
            shadow_size: view.quality.shadows,
            around: scene.environment().map(|(e, strength, turn)| {
                let (sin, cos) = sin_cos(f64::from(turn));
                (e, strength, (sin as f32, cos as f32))
            }),
        }
    }
}

impl Draw<'_> {
    /// A number that stays the same as long as its shadows do, if the light does.
    fn caster_id(&self) -> u64 {
        let mut h = DefaultHasher::new();
        h.write_u64(self.mesh.id());
        h.write_u64(self.pose.map_or(0, |p| p.id));
        for row in self.world.rows() {
            count(&mut h, &row);
        }
        let m = self.material;
        h.write_i32(self.casting());
        if self.casts_holes() {
            let least = match m.cover {
                Cover::Whole => 0.0,
                Cover::Cut(least) => least,
                _ => -1.0,
            };
            count(&mut h, &[least, m.color[3] * self.color[3], self.fade]);
            if let Some(t) = &m.textures.color {
                h.write_u64(t.texture.id());
                count(&mut h, t.rows.as_flattened());
                let has = [t.second, m.textures.color_has_occlusion];
                h.write(&has.map(u8::from));
            }
        }
        h.finish()
    }

    /// The same with only as many corners as it needs where a unit takes so many pixels.
    fn sized(self, size: f32) -> Self {
        let mesh = if self.pose.is_some() {
            self.mesh
        } else {
            self.mesh.sized(&self.world, size)
        };
        Self { mesh, ..self }
    }
}

/// What is directly in something that isn't there completely, or in the whole scene.
struct Inside {
    bounds: Bounds,
    /// What covers everything behind it, from the front to the back.
    solid: Vec<usize>,
    /// What doesn't, also from the front to the back. Those of these that have an inside themselves have numbers that come
    /// after all others.
    rest: Vec<usize>,
}

/// Everything in the order in which it is painted: first what covers everything behind it, and then the rest. `layers` is that
/// of the scene, and `middle` says how far away the middle of a box is.
///
/// Something that isn't there completely is like one thing that can be seen through: first the nearest surfaces of what is
/// solid in it, and then what can be seen through in it.
fn in_order<'a>(
    visible: &[Draw<'a>],
    layers: &[u32],
    middle: impl Fn(&Bounds) -> f32,
) -> (Vec<Draw<'a>>, Vec<Draw<'a>>) {
    let count = visible.len();
    let mut all: Vec<Inside> = Vec::with_capacity(layers.len());
    all.resize_with(layers.len(), || Inside {
        bounds: Bounds::EMPTY,
        solid: Vec::new(),
        rest: Vec::new(),
    });
    let mut far: Vec<f32> = visible.iter().map(|d| d.far).collect();
    for i in order(far.iter().copied()) {
        let draw = &visible[i];
        let own = &mut all[draw.layer as usize];
        if draw.layer != 0 {
            own.bounds = own.bounds.union(draw.bounds);
        }
        if draw.material.is_transparent() {
            own.rest.push(i);
        } else {
            own.solid.push(i);
        }
    }
    far.resize(count + layers.len(), 0.0);
    // Inner ones have larger numbers, so everything is in them when it is their turn.
    for i in (0..layers.len()).rev() {
        let list = &mut all[i].rest;
        if list.iter().any(|&one| one >= count) {
            let sorted = order(list.iter().map(|&one| far[one]));
            *list = sorted.into_iter().map(|k| list[k]).collect();
        }
        let bounds = all[i].bounds;
        if i > 0 && !bounds.is_empty() {
            far[count + i] = middle(&bounds);
            let around = &mut all[layers[i] as usize];
            around.bounds = around.bounds.union(bounds);
            around.rest.push(count + i);
        }
    }
    let solid = all[0].solid.iter().map(|&i| visible[i]).collect();
    let mut clear = Vec::with_capacity(all[0].rest.len());
    // Which of them are open, and how much is left in each.
    let mut open = vec![(0, all[0].rest.len())];
    while let Some((i, left)) = open.last_mut() {
        if *left == 0 {
            open.pop();
            continue;
        }
        *left -= 1;
        let one = all[*i].rest[*left];
        if let Some(&draw) = visible.get(one) {
            clear.push(Draw { layer: 0, ..draw });
            continue;
        }
        let i = one - count;
        let own = &all[i];
        clear.extend(own.solid.iter().map(|&k| {
            let draw = visible[k];
            let alone = own.solid.len() == 1 && draw.hides_itself();
            Draw {
                layer: if alone { 0 } else { i as u32 },
                ..draw
            }
        }));
        open.push((i, own.rest.len()));
    }
    (solid, clear)
}

/// The lights that matter most, and whether they cast shadows.
fn lamps(scene: &Scene, origin: Vec3, visible: &[Draw]) -> Vec<(Lamp, bool)> {
    let bounds = visible.iter().fold(Bounds::EMPTY, |b, d| b.union(d.bounds));
    if bounds.is_empty() {
        return Vec::new();
    }
    let (mut out, mut strengths) = (Vec::new(), Vec::new());
    for (light, matrix) in scene.lights() {
        let matrix = Matrix {
            at: matrix.at - origin,
            ..matrix
        };
        let Some(lamp) = light.lamp(&matrix) else {
            continue;
        };
        if !reaches(&lamp, &bounds) {
            continue;
        }
        // How bright it is at the nearest place.
        let [x, y, z, _] = lamp.light;
        let (near, _) = distances(&bounds, matrix.at);
        let area = lamp.kind[3] * lamp.kind[3];
        let falls = match lamp.kind[0] {
            SUN => 1.0,
            RECTANGLE => 4.0 * area / (near * near + area),
            // One that doesn't fade.
            _ if lamp.right[0] != 0.0 => 1.0,
            _ => 1.0 / (near * near).max(area).max(1e-3),
        };
        out.push((lamp, light.shadows));
        strengths.push(vec3(x, y, z).largest() * falls);
    }
    if out.len() > LAMPS {
        // Of those that are equally bright, the ones that are nearest to the viewer.
        let nearest = order(out.iter().map(|(lamp, _)| {
            let [x, y, z, _] = lamp.at;
            if lamp.kind[0] == SUN {
                0.0
            } else {
                vec3(x, y, z).length()
            }
        }));
        let strongest = order(nearest.iter().map(|&i| -strengths[i]));
        let chosen = strongest[..LAMPS].iter();
        out = chosen.map(|&i| out[nearest[i]]).collect();
    }
    out
}

/// Whether a light can make a difference for something in a box.
fn reaches(lamp: &Lamp, b: &Bounds) -> bool {
    let at = vec3(lamp.at[0], lamp.at[1], lamp.at[2]);
    if lamp.kind[0] == SUN {
        return true;
    }
    let (near, _) = distances(b, at);
    if near * near * lamp.at[3] >= 1.0 {
        return false;
    }
    let to = vec3(lamp.to[0], lamp.to[1], lamp.to[2]);
    // Behind a rectangle, or a spot, there is nothing.
    let one_side = lamp.kind[0] == RECTANGLE || lamp.light[3] != 0.0;
    !one_side || along(b, to).1 > at.dot(to)
}

/// What can be seen, for shadows.
struct Seen {
    /// See [`View::window`].
    window: [Vec3; 3],
    ahead: Vec3,
    near: f32,
    far: f32,
    wide: bool,
    origin: Vec3,
}

/// How far a lamp's shadows have to be blurred, as a part of the tile, if things are as far away from each other as they
/// can be.
fn margin(k: f32, softness: f32, b: f32) -> f32 {
    (k * softness / b.abs()).min(WIDEST)
}

impl Seen {
    /// Where the pictures of the shadows are, and what is on them.
    fn shadows(
        &self,
        lamps: &mut [(Lamp, bool)],
        visible: &[Draw],
        all: &[Draw],
        size: u32,
    ) -> (Vec<Shadow>, Vec<Vec<u32>>) {
        let receivers: Vec<Bounds> = visible
            .iter()
            .filter(|d| !d.material.plain)
            .map(|d| d.bounds)
            .collect();
        let casters: Vec<(u32, Bounds)> = all
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                d.material.casts_shadow && !matches!(d.material.cover, Cover::Add | Cover::Shadow)
            })
            .map(|(i, d)| (i as u32, d.bounds))
            .collect();
        let (mut shadows, mut on) = (Vec::new(), Vec::new());
        // How large each of them should be, as how often the whole size is halved.
        let mut halved: Vec<u32> = Vec::new();
        let mut left = CASTERS;
        for (lamp, _) in lamps.iter_mut().filter(|(_, casts)| *casts) {
            let first = shadows.len();
            let of_lamp = if lamp.kind[0] == SUN {
                self.sun(lamp, &receivers, &casters, size)
            } else {
                around(lamp, &receivers, &casters)
            };
            let count: usize = of_lamp.iter().map(|(_, on)| on.len()).sum();
            if count == 0 || count > left {
                continue;
            }
            left -= count;
            lamp.kind[1] = first as f32;
            lamp.kind[2] = of_lamp.len() as f32;
            let large = match of_lamp.iter().filter(|(_, on)| !on.is_empty()).count() {
                1 => 0,
                2..=4 => 1,
                _ => 2,
            };
            for (shadow, casters) in of_lamp {
                shadows.push(shadow);
                on.push(casters);
                halved.push(large);
            }
        }
        // Halves the largest until all of them fit.
        let used = |halved: &[u32], on: &[Vec<u32>]| -> f64 {
            let sizes = halved.iter().zip(on).filter(|(_, on)| !on.is_empty());
            sizes.map(|(&h, _)| 1.0 / f64::from(1 << (2 * h))).sum()
        };
        while used(&halved, &on) > 1.0 {
            let largest = halved.iter().copied().min().unwrap_or(0);
            for h in &mut halved {
                *h = (*h).max(largest + 1);
            }
        }
        // Squares whose sizes are powers of two leave no gaps on a curve that goes through all quarters in turn, if the
        // large ones come first.
        let mut next = 0_u32;
        const FINEST: u32 = 12;
        for i in order(halved.iter().map(|&h| h as f32)) {
            if on[i].is_empty() {
                continue;
            }
            let h = halved[i].min(FINEST);
            let even = |v: u32| (0..16).fold(0, |out, bit| out | (v >> (2 * bit) & 1) << bit);
            let place = |v: u32| (even(v) * size) >> FINEST;
            let own = size >> h;
            shadows[i].tile = [
                place(next) as f32,
                place(next >> 1) as f32,
                own as f32,
                shadows[i].tile[3],
            ];
            next += 1 << (2 * (FINEST - h));
        }
        (shadows, on)
    }

    /// The corners of what can be seen between two distances.
    fn slice(&self, from: f32, to: f32) -> [Vec3; 8] {
        let [middle, right, up] = self.window;
        std::array::from_fn(|i| {
            let d = if i & 4 == 0 { from } else { to };
            let side = |bit: usize| if i & bit == 0 { -1.0 } else { 1.0 };
            let one_ahead = middle + right * side(1) + up * side(2);
            if self.wide {
                one_ahead * d
            } else {
                one_ahead + self.ahead * (d - 1.0)
            }
        })
    }

    fn sun(
        &self,
        lamp: &Lamp,
        receivers: &[Bounds],
        casters: &[(u32, Bounds)],
        size: u32,
    ) -> Vec<(Shadow, Vec<u32>)> {
        let ahead = -vec3(lamp.at[0], lamp.at[1], lamp.at[2]);
        // Seen from the light, up is on the left of right as always.
        let (right, up) = (-ahead).across();
        // What is far away gets less, because it looks smaller.
        let count = if self.wide {
            (log2(self.far / self.near) * 0.6).ceil().clamp(1.0, 4.0)
        } else {
            1.0
        };
        let border = |i: f32| {
            let even = self.near * exp2(log2(self.far / self.near) * (i / count));
            let linear = self.near + (self.far - self.near) * (i / count);
            even * 0.8 + linear * 0.2
        };
        let count = count as usize;
        let mut out = Vec::new();
        for i in 0..count {
            let (from, to) = if count == 1 {
                (self.near, self.far)
            } else {
                (border(i as f32), border((i + 1) as f32))
            };
            let slice = self.slice(from, to);
            let seen = |p: Vec3| vec3(p.dot(right), p.dot(up), p.dot(ahead));
            let slice_box = Bounds::of(slice.map(seen));
            let to_light = Matrix {
                x: vec3(right.x, up.x, ahead.x),
                y: vec3(right.y, up.y, ahead.y),
                z: vec3(right.z, up.z, ahead.z),
                at: Vec3::ZERO,
            };
            let there = receivers.iter().filter(|b| {
                let (a, b) = along(b, self.ahead);
                b >= from && a <= to
            });
            let there = there.fold(Bounds::EMPTY, |all, b| all.union(b.transformed(&to_light)));
            let b = Bounds {
                min: there.min.max(slice_box.min),
                max: there.max.min(slice_box.max),
            };
            if b.is_empty() {
                continue;
            }
            // What can be between them and the sun.
            let mut near = b.min.z;
            let mut off = rounding(&there);
            let mut between = Vec::new();
            let half = b.size() * 0.5;
            let half = half.x.max(half.y).max(1e-6);
            // Sizes and places in steps, so that edges of shadows don't flicker when the viewer moves.
            let half = exp2((log2(half) * 4.0).ceil() * 0.25);
            let limit = {
                // The largest distance isn't known yet, so this is for all of it.
                let casters = casters
                    .iter()
                    .fold(b.min.z, |m, (_, c)| m.min(along(c, ahead).0));
                let depth = (b.max.z - casters).max(1e-6);
                margin(1.0 / half, lamp.kind[3], 1.0 / depth)
            };
            let limit = limit + 4.0 / (size >> 2).max(64) as f32;
            let half = half / (1.0 - limit);
            // Tiles have at least a quarter of the size. Larger ones have texels that are half as large, and so on.
            let step = f64::from(half) * 2.0 / f64::from((size >> 4).max(1));
            let snap = |c: f32, axis: Vec3| {
                let own = f64::from(self.origin.x) * f64::from(axis.x)
                    + f64::from(self.origin.y) * f64::from(axis.y)
                    + f64::from(self.origin.z) * f64::from(axis.z);
                (((f64::from(c) + own) / step).round() * step - own) as f32
            };
            let half = half * (1.0 + 1.0 / (size >> 4).max(1) as f32);
            let center = b.center();
            let (x, y) = (snap(center.x, right), snap(center.y, up));
            for (i, c) in casters {
                let (l, r) = along(c, right);
                let (d, u) = along(c, up);
                let (front, _) = along(c, ahead);
                if r >= x - half
                    && l <= x + half
                    && u >= y - half
                    && d <= y + half
                    && front < b.max.z
                {
                    near = near.min(front);
                    off = off.max(rounding(c));
                    between.push(*i);
                }
            }
            let depth = (b.max.z - near).max(half * 1e-3);
            let (near, depth) = (near - depth * 0.001, depth * 1.002);
            out.push((
                Shadow {
                    right: right.with(-x),
                    up: up.with(-y),
                    ahead: ahead.with(0.0),
                    scale: [1.0 / half, -near / depth, 1.0 / depth, off],
                    tile: [0.0, 0.0, 0.0, limit],
                },
                between,
            ));
        }
        out
    }
}

/// How far off a distance can be that is computed from places in this box. They are relative to the viewer, and rounded to 24
/// bits several times: when a thing is put in its place, between the corners of a triangle, and along the light.
fn rounding(b: &Bounds) -> f32 {
    b.min.abs().max(b.max.abs()).length() * 4e-7 + 1e-30
}

/// The shadows of a light that is in one place: one for a narrow spot, and six in the order X, -X, Y, -Y, Z, -Z for others.
fn around(lamp: &Lamp, receivers: &[Bounds], casters: &[(u32, Bounds)]) -> Vec<(Shadow, Vec<u32>)> {
    let at = vec3(lamp.at[0], lamp.at[1], lamp.at[2]);
    let to = vec3(lamp.to[0], lamp.to[1], lamp.to[2]);
    let receivers: Vec<&Bounds> = receivers.iter().filter(|b| reaches(lamp, b)).collect();
    // The cosine of the angle at which a spot ends.
    let outer = if lamp.light[3] != 0.0 {
        -lamp.to[3] / lamp.light[3]
    } else {
        -1.0
    };
    let faces: Vec<(Vec3, f32)> = if outer > 0.5 {
        vec![(to, (1.0 / (outer * outer) - 1.0).max(1e-6).sqrt())]
    } else {
        [Vec3::X, Vec3::Y, Vec3::Z]
            .into_iter()
            .flat_map(|d| [(d, 1.0), (-d, 1.0)])
            .collect()
    };
    let own_place = Bounds { min: at, max: at };
    let off = receivers
        .iter()
        .fold(rounding(&own_place), |off, b| off.max(rounding(b)));
    let mut out = Vec::new();
    for (ahead, wide) in faces {
        // Seen from the light, up is on the left of right as always.
        let (right, up) = (-ahead).across();
        let place = |v: Vec3| v.with(-v.dot(at));
        let shadow = |limit: f32, near: f32, far: f32, off: f32| Shadow {
            right: place(right),
            up: place(up),
            ahead: place(ahead),
            scale: [
                (1.0 - limit) / wide,
                far / (far - near),
                -near * far / (far - near),
                -off,
            ],
            tile: [0.0, 0.0, 0.0, limit],
        };
        // What may be on a shadow that is blurred this much.
        let on = |limit: f32| {
            let sides = planes(&shadow(limit, 1.0, 2.0, off).projection());
            move |b: &Bounds| meets(&sides[..4], b) && along(b, ahead).1 > at.dot(ahead)
        };
        let is_on = on(0.0);
        let far = receivers
            .iter()
            .filter(|b| is_on(b))
            .fold(0.0_f32, |far, b| far.max(along(b, ahead).1 - at.dot(ahead)));
        let mut own: Vec<u32> = Vec::new();
        let mut near = far;
        let mut off = off;
        if far > 0.0 {
            let is_on = on(WIDEST);
            for (i, c) in casters.iter().filter(|(_, c)| is_on(c)) {
                let front = along(c, ahead).0 - at.dot(ahead);
                if front < far {
                    near = near.min(front);
                    off = off.max(rounding(c));
                    own.push(*i);
                }
            }
        }
        // Not nearer than the light itself is large, because a light doesn't shadow itself.
        let near = (near * 0.999).max(far * 5e-4).max(lamp.kind[3] * 0.1);
        let far = (far * 1.001).max(near * 1.01).max(1e-6);
        if own.is_empty() || near >= far {
            own.clear();
        }
        let b = near * far / (far - near);
        // For a light of this size, everything between `near` and `far` can throw a shadow.
        let limit = margin((1.0 - WIDEST) / wide, lamp.kind[3], b) + 4.0 / 256.0;
        out.push((shadow(limit, near, far, off), own));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::light::Light;
    use crate::math::Place;
    use crate::scene::Thing;
    use crate::view::{Camera, Quality};
    use std::sync::Arc;

    fn thing(mesh: Mesh) -> Thing {
        Thing::Mesh(Arc::new(mesh), Arc::new(Material::new(0xff_ffff)))
    }

    fn scene() -> Scene {
        let mut scene = Scene::new();
        scene.add(thing(Mesh::plane(20.0, 20.0)), Place::ORIGIN);
        for i in 0..5 {
            scene.add(
                thing(Mesh::sphere(0.5)),
                vec3(i as f32 * 2.0 - 4.0, 0.5, 0.0),
            );
        }
        scene
    }

    #[test]
    fn only_what_can_be_seen() {
        let mut scene = scene();
        scene.update();
        let camera = Camera::looking(vec3(0.0, 0.5, 3.0), vec3(0.0, 0.5, 0.0));
        let frame = Frame::new(&scene, &View::new(100, 100, camera));
        assert_eq!(frame.solid.len(), 2);
        // The nearest first.
        assert!(frame.solid[0].bounds.size().x < 2.0);
        let away = Camera::looking(vec3(0.0, 0.5, 3.0), vec3(0.0, 0.5, 6.0));
        let frame = Frame::new(&scene, &View::new(100, 100, away));
        assert_eq!(frame.solid.len(), 1);
    }

    #[test]
    fn shadows_see_what_is_seen() {
        let mut scene = scene();
        scene.add(Light::sun(vec3(-1.0, -2.0, -0.5), 3.0), Place::ORIGIN);
        scene.add(Light::point(10.0), vec3(0.5, 3.0, 1.0));
        scene.add(Light::spot(-Vec3::Y, 30.0, 10.0), vec3(-2.0, 4.0, 0.0));
        scene.add(
            Light::rectangle(-Vec3::Y, 1.0, 1.0, 3.0),
            vec3(2.0, 2.0, 0.0),
        );
        scene.update();
        let camera = Camera::looking(vec3(3.0, 4.0, 9.0), vec3(0.0, 0.5, 0.0));
        let mut view = View::new(160, 100, camera);
        view.quality = Quality::HIGH;
        let frame = Frame::new(&scene, &view);
        assert_eq!(frame.lamps.len(), 4);
        // Tiles don't overlap, and are within the texture.
        let tiles: Vec<[u32; 3]> = frame
            .shadows
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| [0, 1, 2].map(|i| s.tile[i] as u32))
            .collect();
        for (i, a) in tiles.iter().enumerate() {
            assert!(
                a[0] + a[2] <= 4096 && a[1] + a[2] <= 4096 && a[2] >= 256,
                "{a:?}"
            );
            for b in &tiles[i + 1..] {
                let apart = |k: usize| a[k] + a[2] <= b[k] || b[k] + b[2] <= a[k];
                assert!(apart(0) || apart(1), "{a:?} {b:?}");
            }
        }
        // Every visible point is on a tile of every light.
        for x in 0..16 {
            for y in 0..10 {
                let ray = view.ray(x as f32 * 10.0 + 5.0, y as f32 * 10.0 + 5.0);
                let Some(hit) = scene_hit(&scene, &ray) else {
                    continue;
                };
                let p = hit - view.camera.place.at;
                for lamp in &frame.lamps {
                    let first = lamp.kind[1] as usize;
                    let own = &frame.shadows[first..first + lamp.kind[2] as usize];
                    let on = own.iter().any(|s| {
                        let [x, y, z, w] = s.projection().apply(p);
                        let within = 1.0 + 1e-4 - s.tile[3];
                        w > 0.0
                            && x.abs() <= within * w
                            && y.abs() <= within * w
                            && z >= 0.0
                            && z <= w
                    });
                    let spot = lamp.light[3] != 0.0;
                    let behind = lamp.kind[0] == RECTANGLE;
                    assert!(on || spot || behind, "{lamp:?} {p:?}");
                }
            }
        }
    }

    /// A list for each side of each light, with everything in it, would be larger than the scene many times over.
    #[test]
    fn many_things_around_many_lights() {
        let mut scene = Scene::new();
        let many = crate::Many {
            mesh: Arc::new(Mesh::cuboid(9.0, 9.0, 9.0)),
            material: Arc::new(Material::new(0xff_ffff)),
            places: vec![(crate::Place::ORIGIN, [1.0; 4]); 30_000],
            facing: false,
        };
        scene.add(crate::Thing::Many(Arc::new(many)), Vec3::ZERO);
        for _ in 0..LAMPS {
            scene.add(Light::point(1.0), Vec3::ZERO);
        }
        scene.update();
        let camera = Camera::looking(vec3(0.0, 0.0, 30.0), Vec3::ZERO);
        let mut view = View::new(16, 16, camera);
        view.quality = Quality::LOW;
        let frame = Frame::new(&scene, &view);
        let on: usize = frame.casters.iter().map(Vec::len).sum();
        assert!(on <= CASTERS && on > CASTERS / 2, "{on}");
        assert_eq!(frame.lamps.len(), LAMPS);
        assert!(frame.lamps[0].kind[1] >= 0.0 && frame.lamps[LAMPS - 1].kind[1] < 0.0);
    }

    fn scene_hit(scene: &Scene, ray: &crate::hit::Ray) -> Option<Vec3> {
        // On the floor.
        let t = -ray.from.y / ray.to.y;
        let p = ray.at(t);
        let _ = scene;
        (t > 0.0 && p.x.abs() < 10.0 && p.z.abs() < 10.0).then_some(p)
    }
}
