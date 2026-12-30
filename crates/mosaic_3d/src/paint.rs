//! Paints scenes without a graphics card, with the same result everywhere.
//!
//! A picture is divided into squares, and every thread takes the next one that nobody has. Within a square, first the
//! nearest triangle of every sample is found, and then every triangle that can be seen in a pixel is shaded once. If there
//! are very many triangles, the squares get them in several goes, and keep what they have found until then.

use std::collections::HashMap;
use std::sync::Mutex;

use mosaic_paint::Pixmap;

use crate::frame::{Draw, Frame};
use crate::material::Cover;
use crate::math::{Projection, Vec3, vec3};
use crate::mesh::{Mesh, Vertex};
use crate::raster::{Area, MIDDLE, SAMPLES, Screen, Shares, TILE, Triangle, corners};
use crate::scene::Scene;
use crate::shadow::Shadows;
use crate::surface::{Spot, Varying, background};
use crate::threads::{Steps, Work, threads};
use crate::view::{Background, View};

/// Paints scenes on the processor.
///
/// It keeps its memory from one picture to the next, and the shadows too, if they are the same.
#[derive(Default)]
pub struct Painter {
    /// The depths of all shadows.
    depths: Vec<f32>,
    /// Which ones that are.
    shadows_id: Option<u64>,
}

/// How many triangles, and numbers of them in the lists of all squares, are kept before they are painted. With many lights,
/// or the same mesh in many places, all of them would take much more memory than the scene.
const MANY: usize = 1 << 22;

/// After so many triangles of a mesh comes a look at how many there are.
const SOME: usize = 1 << 10;

/// Where a triangle comes from.
#[derive(Clone, Copy)]
struct Origin {
    draw: u32,
    /// Which triangle of its mesh.
    index: u32,
}

/// All triangles of a picture, and which of them each part of it needs.
struct Bins {
    triangles: Vec<Triangle>,
    origins: Vec<Origin>,
    /// Parts per row.
    columns: usize,
    size: (usize, usize),
    parts: Vec<Vec<u32>>,
    /// How many numbers all parts have together.
    listed: usize,
}

impl Bins {
    fn new(width: usize, height: usize, size: (usize, usize)) -> Self {
        let columns = width.div_ceil(size.0);
        Self {
            triangles: Vec::new(),
            origins: Vec::new(),
            columns,
            size,
            parts: vec![Vec::new(); columns * height.div_ceil(size.1)],
            listed: 0,
        }
    }

    /// Takes everything out, but keeps the memory.
    fn clear(&mut self) {
        self.triangles.clear();
        self.origins.clear();
        self.parts.iter_mut().for_each(Vec::clear);
        self.listed = 0;
    }

    /// How much is there: triangles, and numbers of them.
    fn len(&self) -> usize {
        self.triangles.len() + self.listed
    }

    /// Puts all triangles from the one with this number on where they belong.
    fn sort(&mut self, from: usize, within: Area) {
        for (i, t) in self.triangles.iter().enumerate().skip(from) {
            let a = t.area().and(within);
            if a.is_empty() {
                continue;
            }
            for y in a.y0 as usize / self.size.1..=(a.y1 as usize - 1) / self.size.1 {
                for x in a.x0 as usize / self.size.0..=(a.x1 as usize - 1) / self.size.0 {
                    self.parts[y * self.columns + x].push(i as u32);
                    self.listed += 1;
                }
            }
        }
    }
}

/// Something that casts a shadow. There can be a million of these.
#[derive(Clone, Copy)]
struct Caster<'a> {
    draw: &'a Draw<'a>,
    /// The one with as many corners as it needs there.
    mesh: &'a Mesh,
    /// On which shadow.
    shadow: u32,
}

impl Draw<'_> {
    /// The corners of one of its triangles.
    fn corners(&self, index: u32) -> [&Vertex; 3] {
        let vertices = self.vertices();
        let i = index as usize * 3;
        std::array::from_fn(|k| &vertices[self.mesh.indices()[i + k] as usize])
    }

    fn vertices(&self) -> &[Vertex] {
        self.pose.map_or(self.mesh.vertices(), |p| &p.vertices)
    }

    /// Where its vertices are for whoever sees it.
    fn points(&self, to_screen: &Projection) -> Vec<[f32; 4]> {
        let vertices = self.vertices().iter();
        vertices
            .map(|v| to_screen.apply(self.world.point(v.at)))
            .collect()
    }
}

impl Painter {
    /// Without anything in memory.
    pub fn new() -> Self {
        Self::default()
    }

    /// A picture of a scene, with as many threads as the processor has, but not more than eight.
    pub fn paint(&mut self, scene: &mut Scene, view: &View) -> Pixmap {
        self.paint_with(scene, view, threads())
    }

    /// The same with a number of threads. The result doesn't depend on it.
    pub fn paint_with(&mut self, scene: &mut Scene, view: &View, threads: usize) -> Pixmap {
        self.paint_until(scene, view, threads, &|| false)
            .expect("nothing stops it")
    }

    /// The same, but all threads ask every few milliseconds whether to stop, for example because a newer picture is wanted, or
    /// because this one takes too long. Then there is no picture, and the next one is as if this one had never begun.
    pub fn paint_until(
        &mut self,
        scene: &mut Scene,
        view: &View,
        threads: usize,
        stop: &(dyn Fn() -> bool + Sync),
    ) -> Option<Pixmap> {
        let work = Work::new(threads, stop);
        scene.prepare(view);
        let frame = Frame::new(scene, view);
        let id = Some(frame.shadows_id());
        if self.shadows_id != id {
            // Until they are finished, they are nobody's.
            self.shadows_id = None;
            self.shadows(&frame, &work, MANY);
            if work.is_stopped() {
                return None;
            }
            self.shadows_id = id;
        }
        let shadows = Shadows {
            shadows: &frame.shadows,
            depths: &self.depths,
            size: frame.shadow_size as usize,
            samples: frame.view.quality.shadow_samples,
        };
        // In large pictures, squares would keep more between goes than so many triangles take.
        let pixels = (view.width as usize).saturating_mul(view.height as usize);
        let most = MANY.max(pixels.saturating_mul(2));
        picture(&frame, &shadows, &work, most)
    }

    /// Paints what all lights see, with so many triangles at once.
    fn shadows(&mut self, frame: &Frame, work: &Work, most: usize) {
        let size = frame.shadow_size as usize;
        if frame.shadows.is_empty() {
            return;
        }
        self.depths.clear();
        self.depths.resize(size * size, 1.0);
        let mut bins = Bins::new(size, size, (size, TILE));
        let mut draws: Vec<Caster> = Vec::new();
        let tiles = frame.shadows.iter().map(|shadow| {
            let [x, y, own, _] = shadow.tile.map(|v| v as i32);
            let area = Area {
                x0: x,
                y0: y,
                x1: x + own,
                y1: y + own,
            };
            (Screen::new(area), shadow.projection())
        });
        let tiles: Vec<(Screen, Projection)> = tiles.collect();
        for (k, casters) in frame.casters.iter().enumerate() {
            let (screen, to_tile) = &tiles[k];
            let mut steps = work.steps();
            for &i in casters {
                let draw = frame.caster(&frame.shadows[k], i);
                let side = draw.casting();
                if !steps.go_on(1 + draw.vertices().len() / 16) {
                    return;
                }
                let points = draw.points(to_tile);
                for index in (0..draw.mesh.triangles()).step_by(SOME) {
                    if bins.len() + draws.len() > most {
                        self.cast(&bins, &draws, &tiles, size, work);
                        bins.clear();
                        draws.clear();
                    }
                    if index == 0 || draws.is_empty() {
                        draws.push(Caster {
                            draw: &frame.all[i as usize],
                            mesh: draw.mesh,
                            shadow: k as u32,
                        });
                    }
                    let origin = Origin {
                        draw: draws.len() as u32 - 1,
                        index: index as u32,
                    };
                    let from = bins.triangles.len();
                    if !add(&mut bins, &draw, origin, &points, screen, side, &mut steps) {
                        return;
                    }
                    bins.sort(from, screen.area);
                }
            }
        }
        self.cast(&bins, &draws, &tiles, size, work);
    }

    /// Paints some of what lights see over what is there already.
    fn cast(
        &mut self,
        bins: &Bins,
        draws: &[Caster],
        tiles: &[(Screen, Projection)],
        size: usize,
        work: &Work,
    ) {
        let bands: Vec<Mutex<&mut [f32]>> = self
            .depths
            .chunks_mut(size * TILE)
            .map(Mutex::new)
            .collect();
        work.share(bands.len(), |i| {
            let mut band = bands[i].lock().unwrap_or_else(|e| e.into_inner());
            let y0 = (i * TILE) as i32;
            let mut steps = work.steps();
            for &t in &bins.parts[i] {
                let (triangle, origin) = (&bins.triangles[t as usize], bins.origins[t as usize]);
                let Caster { draw, mesh, shadow } = draws[origin.draw as usize];
                let (screen, to_tile) = &tiles[shadow as usize];
                let area = screen.area.and(Area {
                    x0: 0,
                    y0,
                    x1: size as i32,
                    y1: y0 + TILE as i32,
                });
                let texels = triangle.area().and(area).pixels();
                if !steps.go_on(1 + texels / if draw.casts_holes() { 4 } else { 64 }) {
                    return;
                }
                let holes = draw.casts_holes().then(|| {
                    let draw = Draw { mesh, ..*draw };
                    let at = draw.corners(origin.index).map(|v| draw.world.point(v.at));
                    (draw, Shares::new(screen, corners(to_tile, at)))
                });
                triangle.rows(&MIDDLE, area, |_, y, from, to| {
                    let is_there = |x: i32| {
                        holes.as_ref().is_none_or(|(draw, shares)| {
                            let shares = shares.at(f64::from(x) + 0.5, f64::from(y) + 0.5);
                            casts(draw, origin.index, shares, x, y)
                        })
                    };
                    let [z, dx, _] = triangle.depth_at(from, y);
                    let start = (y - y0) as usize * size;
                    let row = &mut band[start + from as usize..start + to as usize];
                    for (i, there) in row.iter_mut().enumerate() {
                        let z = z + dx * i as f32;
                        if z < *there && is_there(from + i as i32) {
                            *there = z;
                        }
                    }
                });
            }
        });
    }
}

/// Adds the next triangles of a mesh, whose vertices are at these points: [`SOME`], or all that are left. Says whether to go
/// on. `side` is the one that has to be seen, as for [`Screen::add`].
fn add(
    bins: &mut Bins,
    draw: &Draw,
    first: Origin,
    points: &[[f32; 4]],
    screen: &Screen,
    side: i32,
    steps: &mut Steps,
) -> bool {
    let (triangles, _) = draw.mesh.indices().as_chunks::<3>();
    let triangles = &triangles[first.index as usize..];
    if !steps.go_on(1 + triangles.len().min(SOME) / 16) {
        return false;
    }
    for (index, t) in (first.index..).zip(triangles.iter().take(SOME)) {
        let c = t.map(|i| points[i as usize]);
        if Screen::misses(&c) {
            continue;
        }
        screen.add(c, side, &mut bins.triangles);
        let origin = Origin { index, ..first };
        bins.origins.resize(bins.triangles.len(), origin);
    }
    true
}

/// Whether something with holes, or that isn't there completely, keeps light away at a texel. `gpu/caster.frag` does the same.
fn casts(draw: &Draw, index: u32, shares: [f32; 3], x: i32, y: i32) -> bool {
    let m = draw.material;
    let there = || draw.color[3] * m.opacity(draw.corners(index), shares, 1.0);
    let opacity = match m.cover {
        Cover::Whole => 1.0,
        Cover::Cut(least) if there() < least => return false,
        Cover::Cut(_) => 1.0,
        _ => there(),
    };
    // Leaves out as many texels as light should get through: Bayer, "An optimum method for two-level rendition of
    // continuous-tone pictures", 1973.
    let (x, y) = (x as u32, y as u32);
    let bit = |v: u32, i: u32| v >> i & 1;
    let level = |i: u32| bit(x ^ y, i) << 1 | bit(y, i);
    let step = level(0) << 2 | level(1);
    opacity * draw.fade > (step as f32 + 0.5) / 16.0
}

/// One square of a picture, while it is painted.
struct Tile<'a> {
    frame: &'a Frame<'a>,
    steps: Steps<'a>,
    shadows: &'a Shadows<'a>,
    sheet: &'a [Vec3],
    screen: &'a Screen,
    samples: &'static [[i64; 2]],
    area: Area,
    /// Those of the triangles of earlier goes that are nearest somewhere. They have the first numbers.
    seen: Vec<Origin>,
    /// The nearest triangle of every sample, plus one, and its depth.
    nearest: Vec<u32>,
    depths: Vec<f32>,
    /// The color of every sample.
    colors: Vec<[u8; 4]>,
    /// Whether they are there, because nothing comes any more that covers what is behind it.
    is_shaded: bool,
}

/// The triangle that was shaded last, because the next pixel often has the same.
struct Last {
    id: u32,
    shares: Shares,
    corners: [Varying; 3],
    flat: Vec3,
}

/// `most` is how many triangles, and numbers of them, are there at once.
fn picture(frame: &Frame, shadows: &Shadows, work: &Work, most: usize) -> Option<Pixmap> {
    let (width, height) = (frame.view.width as usize, frame.view.height as usize);
    let all = Area {
        x0: 0,
        y0: 0,
        x1: width as i32,
        y1: height as i32,
    };
    let screen = Screen::new(all);
    let sheet = frame.around.map_or(&[][..], |(e, ..)| e.sheet());
    let mut out = Pixmap::new(frame.view.width, frame.view.height);
    let target = Mutex::new(out.pixels_mut());
    let mut bins = Bins::new(width, height, (TILE, TILE));
    let mut tiles: Vec<Mutex<Option<Tile>>> = Vec::new();
    tiles.resize_with(bins.parts.len(), Mutex::default);
    // Gives the squares some triangles, the first ones of which cover what is behind them.
    let go = |bins: &Bins, solid: usize, is_last: bool| {
        work.share(bins.parts.len(), |i| {
            let list = &bins.parts[i];
            if list.is_empty() && !is_last {
                return;
            }
            let (x0, y0) = (i % bins.columns * TILE, i / bins.columns * TILE);
            let mut kept = tiles[i].lock().unwrap_or_else(|e| e.into_inner());
            let mut tile = kept.take().unwrap_or_else(|| {
                let area = Area {
                    x0: x0 as i32,
                    y0: y0 as i32,
                    x1: (x0 + TILE) as i32,
                    y1: (y0 + TILE) as i32,
                };
                let samples: &'static [[i64; 2]] = if frame.view.quality.samples > 1 {
                    &SAMPLES
                } else {
                    &MIDDLE
                };
                let count = TILE * TILE * samples.len();
                Tile {
                    frame,
                    steps: work.steps(),
                    shadows,
                    sheet,
                    screen: &screen,
                    samples,
                    area: area.and(all),
                    seen: Vec::new(),
                    nearest: vec![0; count],
                    depths: vec![1.0; count],
                    colors: vec![[0; 4]; count],
                    is_shaded: false,
                }
            });
            let (behind, clear) = list.split_at(list.partition_point(|&t| (t as usize) < solid));
            for &t in behind {
                tile.find(bins, t);
            }
            if !tile.is_shaded && (is_last || !clear.is_empty()) {
                tile.shade(bins, tile.area, false);
            }
            let layer = |&t: &u32| frame.draw(bins.origins[t as usize].draw).layer;
            for list in clear.chunk_by(|a, b| layer(a) == layer(b)) {
                if layer(&list[0]) == 0 {
                    for &t in list {
                        tile.blend(bins, t);
                    }
                } else {
                    tile.blend_nearest(bins, list);
                }
            }
            if work.is_stopped() {
                return;
            }
            if !is_last {
                tile.keep(bins);
                *kept = Some(tile);
                return;
            }
            let (area, pixels) = (tile.area, tile.pixels());
            let mut target = target.lock().unwrap_or_else(|e| e.into_inner());
            let columns = (area.x1 - area.x0) as usize;
            for y in 0..(area.y1 - area.y0) as usize {
                let start = (y0 + y) * width + x0;
                target[start..start + columns]
                    .copy_from_slice(&pixels[y * TILE..y * TILE + columns]);
            }
        });
    };
    let (mut solid, mut last_layer, mut steps) = (0, 0, work.steps());
    for (number, draw) in frame.solid.iter().chain(&frame.clear).enumerate() {
        let front = if draw.is_mirrored() { -1 } else { 1 };
        let both = draw.material.both_sides;
        // What is seen through itself needs its back first.
        let sides: &[i32] = match (both, draw.is_seen_through_itself()) {
            (false, _) => &[front],
            (true, false) => &[0],
            (true, true) => &[-front, front],
        };
        if !steps.go_on(1 + draw.vertices().len() / 16) {
            return None;
        }
        let points = draw.points(&frame.to_screen);
        // Of a layer only what is nearest is painted, so all of it has to be there at once.
        let mut may_go = draw.layer == 0 || draw.layer != last_layer;
        for &side in sides {
            for index in (0..draw.mesh.triangles()).step_by(SOME) {
                if may_go && bins.len() > most {
                    go(&bins, solid, false);
                    if work.is_stopped() {
                        return None;
                    }
                    bins.clear();
                    solid = 0;
                }
                may_go = draw.layer == 0;
                let origin = Origin {
                    draw: number as u32,
                    index: index as u32,
                };
                let from = bins.triangles.len();
                if !add(&mut bins, draw, origin, &points, &screen, side, &mut steps) {
                    return None;
                }
                bins.sort(from, all);
                if number < frame.solid.len() {
                    solid = bins.triangles.len();
                }
            }
        }
        last_layer = draw.layer;
    }
    go(&bins, solid, true);
    (!work.is_stopped()).then_some(out)
}

/// A byte for a number from 0 to 1.
fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

impl<'a> Frame<'a> {
    /// What is painted first has the first numbers.
    fn draw(&self, number: u32) -> &Draw<'a> {
        let i = number as usize;
        self.solid
            .get(i)
            .unwrap_or_else(|| &self.clear[i - self.solid.len()])
    }
}

impl Tile<'_> {
    /// The part of the square in which a triangle can be.
    fn around(&self, t: &Triangle) -> Area {
        t.area().and(self.area)
    }

    /// The number that a triangle of this go has here.
    fn number(&self, t: u32) -> u32 {
        self.seen.len() as u32 + t
    }

    /// Where the triangle with a number comes from.
    fn origin(&self, bins: &Bins, number: u32) -> Origin {
        let i = number as usize;
        let own = self.seen.get(i);
        own.copied()
            .unwrap_or_else(|| bins.origins[i - self.seen.len()])
    }

    /// Remembers what was found before the triangles go away.
    fn keep(&mut self, bins: &Bins) {
        if self.is_shaded {
            return;
        }
        let mut seen = Vec::new();
        let mut numbers = HashMap::from([(0, 0)]);
        // Often the same comes several times in a row.
        let mut last = (0, 0);
        let mut nearest = std::mem::take(&mut self.nearest);
        for number in &mut nearest {
            if *number != last.0 {
                let new = *numbers.entry(*number).or_insert_with(|| {
                    seen.push(self.origin(bins, *number - 1));
                    seen.len() as u32
                });
                last = (*number, new);
            }
            *number = last.1;
        }
        self.nearest = nearest;
        self.seen = seen;
    }

    /// The first sample of a pixel.
    fn index(&self, x: i32, y: i32) -> usize {
        ((y - self.area.y0) as usize * TILE + (x - self.area.x0) as usize) * self.samples.len()
    }

    /// The depth of a triangle at the first pixel of a row, and what each further pixel adds.
    fn depth(&self, t: &Triangle, sample: usize, x: i32, y: i32) -> [f32; 2] {
        let [z, dx, dy] = t.depth_at(x, y);
        let [sx, sy] = self.samples[sample].map(|v| (v - 128) as f32 / 256.0);
        [z + dx * sx + dy * sy, dx]
    }

    /// Notes where a triangle that covers everything is the nearest one so far.
    fn find(&mut self, bins: &Bins, t: u32) {
        let (triangle, origin) = (&bins.triangles[t as usize], bins.origins[t as usize]);
        let draw = self.frame.draw(origin.draw);
        let number = self.number(t);
        let has_holes = matches!(draw.material.cover, Cover::Cut(_));
        let pixels = self.around(triangle).pixels();
        if !self
            .steps
            .go_on(1 + pixels / if has_holes { 2 } else { 16 })
        {
            return;
        }
        if has_holes {
            let mut last = None;
            self.pixels_of(triangle, |tile, x, y, mask| {
                let spot = tile.spot(bins, number, x, y, mask, &mut last);
                if spot.is_there(draw.material) {
                    let first = tile.index(x, y);
                    for s in 0..tile.samples.len() {
                        if mask >> s & 1 != 0 {
                            tile.nearest[first + s] = number + 1;
                            tile.depths[first + s] = tile.depth(triangle, s, x, y)[0];
                        }
                    }
                }
            });
            return;
        }
        let n = self.samples.len();
        triangle.rows(self.samples, self.area, |s, y, from, to| {
            let [z, dx] = self.depth(triangle, s, from, y);
            let first = self.index(from, y) + s;
            for i in 0..(to - from) as usize {
                let z = z + dx * i as f32;
                let at = first + i * n;
                if z < self.depths[at] {
                    self.depths[at] = z;
                    self.nearest[at] = number + 1;
                }
            }
        });
    }

    /// Calls something for all pixels in which a triangle is in front of what is there already, with those samples.
    fn pixels_of(&mut self, t: &Triangle, mut each: impl FnMut(&mut Self, i32, i32, u8)) {
        let mut masks = [0_u8; TILE * TILE];
        t.rows(self.samples, self.area, |s, y, from, to| {
            let [z, dx] = self.depth(t, s, from, y);
            let first = self.index(from, y);
            for i in 0..(to - from) as usize {
                let at = first + i * self.samples.len();
                if z + (dx * i as f32) < self.depths[at + s] {
                    masks[at / self.samples.len()] |= 1 << s;
                }
            }
        });
        let own = self.around(t);
        for y in own.y0..own.y1 {
            for x in own.x0..own.x1 {
                let mask = masks[self.index(x, y) / self.samples.len()];
                if mask != 0 {
                    each(self, x, y, mask);
                }
            }
        }
    }

    /// What is needed to shade a pixel of a triangle.
    fn spot(&self, bins: &Bins, t: u32, x: i32, y: i32, mask: u8, last: &mut Option<Last>) -> Spot {
        let origin = self.origin(bins, t);
        let draw = self.frame.draw(origin.draw);
        if last.as_ref().is_none_or(|l| l.id != t) {
            let v = draw.corners(origin.index);
            let own = v.map(|v| Varying::of(v, draw));
            let at = own.map(|v| v.at);
            let mirrored = draw.world.determinant() < 0.0;
            let flat = (at[1] - at[0]).cross(at[2] - at[0]).normalized();
            *last = Some(Last {
                id: t,
                shares: Shares::new(self.screen, corners(&self.frame.to_screen, at)),
                corners: own,
                flat: if mirrored { -flat } else { flat },
            });
        }
        let last = last.as_ref().expect("it was just made");
        // The middle of the pixel, or a sample that is in the triangle if the middle isn't.
        let (mut px, mut py) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
        let mut shares = last.shares.at(px, py);
        if shares.iter().any(|&s| s < 0.0) {
            let [sx, sy] = self.samples[mask.trailing_zeros() as usize];
            (px, py) = (
                f64::from(x) + sx as f64 / 256.0,
                f64::from(y) + sy as f64 / 256.0,
            );
            shares = last.shares.at(px, py);
        }
        let own = Varying::mix(&last.corners, shares);
        let toward = if self.frame.ahead[3] != 0.0 {
            -own.at
        } else {
            let [x, y, z, _] = self.frame.ahead;
            -vec3(x, y, z)
        };
        Spot {
            own,
            right: Varying::mix(&last.corners, last.shares.at(px + 1.0, py)),
            down: Varying::mix(&last.corners, last.shares.at(px, py + 1.0)),
            flat: last.flat,
            front: !draw.material.both_sides || last.flat.dot(toward) >= 0.0,
            pixel: [x as u32, y as u32],
        }
    }

    /// The color of a pixel of a triangle, and how much is left of each part of what is behind it.
    fn color(&self, bins: &Bins, t: u32, spot: &Spot) -> [[f32; 4]; 2] {
        let draw = self.frame.draw(self.origin(bins, t).draw);
        let [color, rest] = spot.shade(
            draw.material,
            draw.lamps,
            self.frame,
            self.sheet,
            self.shadows,
        );
        let k = draw.fade;
        if k >= 1.0 {
            return [color, rest];
        }
        [color.map(|v| v * k), rest.map(|v| 1.0 - k * (1.0 - v))]
    }

    /// Gives all samples in an area the color of what is nearest. If that goes over what is there already, nothing is done where
    /// nothing is. After the first time, only the depths of what covers everything are needed.
    fn shade(&mut self, bins: &Bins, within: Area, over: bool) {
        let mut last = None;
        let n = self.samples.len();
        for y in within.y0..within.y1 {
            if !self.steps.go_on((within.x1 - within.x0) as usize) {
                return;
            }
            for x in within.x0..within.x1 {
                let first = self.index(x, y);
                let mut done = 0_u8;
                for s in 0..n {
                    if done >> s & 1 != 0 {
                        continue;
                    }
                    let t = self.nearest[first + s];
                    let same = (s..n).filter(|&i| self.nearest[first + i] == t);
                    let mask = same.fold(0_u8, |m, i| m | 1 << i);
                    done |= mask;
                    if over {
                        if t != 0 {
                            let spot = self.spot(bins, t - 1, x, y, mask, &mut last);
                            let color = self.color(bins, t - 1, &spot);
                            self.put(first, mask, color);
                        }
                        continue;
                    }
                    let color = if t == 0 {
                        self.background(x, y)
                    } else {
                        let spot = self.spot(bins, t - 1, x, y, mask, &mut last);
                        self.color(bins, t - 1, &spot)[0]
                    };
                    let color = color.map(byte);
                    for i in s..n {
                        if mask >> i & 1 != 0 {
                            self.colors[first + i] = color;
                        }
                    }
                }
            }
        }
        self.is_shaded = true;
        self.seen.clear();
    }

    fn background(&self, x: i32, y: i32) -> [f32; 4] {
        match self.frame.view.background {
            Background::Clear => [0.0; 4],
            Background::Color([r, g, b, a]) => [r * a, g * a, b * a, a],
            Background::Environment(blur) => {
                let ray = self.frame.view.ray(x as f32 + 0.5, y as f32 + 0.5);
                background(self.frame, self.sheet, ray.to, blur.clamp(0.0, 1.0))
            }
        }
    }

    /// Puts a color over what is there already in some samples of a pixel, whose first one is given.
    fn put(&mut self, first: usize, mask: u8, [color, rest]: [[f32; 4]; 2]) {
        for s in 0..self.samples.len() {
            if mask >> s & 1 != 0 {
                let below = &mut self.colors[first + s];
                let part = |i: usize| f32::from(below[i]) / 255.0 * rest[i];
                *below = std::array::from_fn(|i| byte(color[i] + part(i)));
            }
        }
    }

    /// Puts a triangle over what is there already.
    fn blend(&mut self, bins: &Bins, t: u32) {
        let triangle = &bins.triangles[t as usize];
        // For very small ones, most of the work is to begin.
        if !self.steps.go_on(4 + self.around(triangle).pixels()) {
            return;
        }
        let mut last = None;
        self.pixels_of(triangle, |tile, x, y, mask| {
            let spot = tile.spot(bins, t, x, y, mask, &mut last);
            let color = tile.color(bins, t, &spot);
            tile.put(tile.index(x, y), mask, color);
        });
    }

    /// Puts the nearest one of some triangles over what is there already.
    fn blend_nearest(&mut self, bins: &Bins, list: &[u32]) {
        let within = list.iter().fold(Area::NONE, |all, &t| {
            all.or(self.around(&bins.triangles[t as usize]))
        });
        for y in within.y0..within.y1 {
            let row = self.index(within.x0, y)..self.index(within.x1, y);
            self.nearest[row].fill(0);
        }
        for &t in list {
            self.find(bins, t);
        }
        self.shade(bins, within, true);
    }

    /// The averages of all samples.
    fn pixels(&self) -> Vec<u32> {
        let n = self.samples.len() as u32;
        self.colors
            .chunks_exact(n as usize)
            .map(|samples| {
                let sum = |i: usize| samples.iter().map(|c| u32::from(c[i])).sum::<u32>();
                let mean = std::array::from_fn(|i| ((sum(i) + n / 2) / n) as u8);
                u32::from_le_bytes(mean)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use crate::hit::Ray;
    use crate::light::Light;
    use crate::material::Material;
    use crate::math::{Place, Turn};
    use crate::mesh::Mesh;
    use crate::scene::Thing;
    use crate::view::{Camera, Quality};

    fn thing(mesh: Mesh) -> Thing {
        Thing::Mesh(Arc::new(mesh), Arc::new(Material::new(0xff_ffff)))
    }

    /// Things on a floor.
    fn scene() -> Scene {
        let mut scene = Scene::new();
        scene.add(thing(Mesh::plane(9.0, 9.0)), Place::ORIGIN);
        scene.add(
            thing(Mesh::cuboid(1.0, 1.0, 1.0)),
            Place::at(-1.0, 0.5, 0.3).turned(Turn::y(20.0)),
        );
        scene.add(thing(Mesh::sphere(0.6)), vec3(1.0, 0.8, 0.0));
        scene.add(thing(Mesh::torus(0.6, 0.15)), vec3(0.0, 1.6, -1.0));
        // Flat things, which keep light away from those of their sides that can be seen.
        let flat = || Mesh::panel(1.4, 0.9);
        let both_sides = Material {
            both_sides: true,
            ..Material::new(0xff_ffff)
        };
        let two_sides = Thing::Mesh(Arc::new(flat()), Arc::new(both_sides));
        for i in 0..4 {
            let at = Place::at(i as f32 * 1.6 - 2.4, 1.0, -1.8);
            // The second and the third one look away from the lights, and the last one is mirrored and looks away again.
            let turn = if i == 0 { 180.0 } else { 0.0 };
            let thing = if i == 2 {
                two_sides.clone()
            } else {
                thing(flat())
            };
            let mut place = at.turned(Turn::y(turn) * Turn::x(60.0));
            if i == 3 {
                place.scale.x = -1.0;
            }
            scene.add(thing, place);
        }
        scene
    }

    /// A box with a hole in every side, on a floor. Light comes through the holes to its inside.
    fn box_with_holes(both_sides: bool) -> Scene {
        use crate::texture::{Look, Picture, Pictures, Textures};
        let hole = Picture {
            width: 4,
            height: 4,
            pixels: (0..16)
                .map(|i| {
                    let is_hole = [5, 6, 9, 10].contains(&i);
                    [255, 255, 255, if is_hole { 0 } else { 255 }]
                })
                .collect(),
        };
        let pictures = Pictures {
            color: Some(&hole),
            ..Pictures::default()
        };
        let sharp = Look {
            sharp: true,
            ..Look::default()
        };
        let material = Material {
            both_sides,
            cover: Cover::Cut(0.5),
            textures: Textures::pack(&pictures, false, sharp).unwrap(),
            ..Material::new(0xff_ffff)
        };
        let mut scene = Scene::new();
        scene.add(thing(Mesh::plane(9.0, 9.0)), Place::ORIGIN);
        let holes = Thing::Mesh(Arc::new(Mesh::cuboid(4.0, 3.0, 4.0)), Arc::new(material));
        scene.add(holes, Place::at(0.0, 1.6, 0.0).turned(Turn::y(20.0)));
        scene
    }

    /// Compares what the texture with shadows says with rays from the light, to everything that is seen.
    #[test]
    fn shadows_are_where_rays_say() {
        let lights = [
            (Light::sun(vec3(-1.0, -1.5, -0.6), 3.0), Vec3::ZERO),
            (Light::sun(vec3(0.3, -0.4, 1.0), 3.0), Vec3::ZERO),
            (Light::point(9.0), vec3(1.5, 3.0, 2.0)),
            (
                Light::spot(vec3(0.3, -1.0, -0.4), 40.0, 9.0),
                vec3(-1.0, 4.0, 1.0),
            ),
        ];
        let scenes = [scene(), box_with_holes(true), box_with_holes(false)];
        for ((light, at), mut scene) in lights
            .into_iter()
            .flat_map(|l| scenes.iter().map(move |s| (l, s.clone())))
        {
            scene.add(light, at);
            let camera = Camera::looking(vec3(2.0, 4.0, 6.0), vec3(0.0, 0.5, 0.0));
            let mut view = View::new(80, 60, camera);
            view.quality = Quality::MEDIUM;
            let mut painter = Painter::new();
            painter.paint(&mut scene, &view);
            let hits: Vec<_> = (0..80 * 60)
                .map(|i| scene.hit_in(&view, (i % 80) as f32 + 0.5, (i / 80) as f32 + 0.5))
                .collect();
            let rays: Vec<Option<bool>> = hits
                .iter()
                .map(|hit| {
                    let hit = (*hit)?;
                    let to = match light.shape {
                        crate::light::Shape::Sun { .. } => light.direction * 100.0,
                        _ => hit.at - at,
                    };
                    if hit.normal.dot(to.normalized()) > -0.05 {
                        return None;
                    }
                    let ray = Ray {
                        from: hit.at - to,
                        to,
                    };
                    let first = scene.hit(&ray);
                    Some(first.is_none_or(|h| h.distance > to.length() - 2e-3))
                })
                .collect();
            let frame = Frame::new(&scene, &view);
            let shadows = Shadows {
                shadows: &frame.shadows,
                depths: &painter.depths,
                size: frame.shadow_size as usize,
                samples: 16,
            };
            let mut lamp = frame.lamps[0];
            lamp.kind[3] = 0.0;
            let (mut wrong, mut counted) = (0, 0);
            for (hit, lit) in hits.iter().zip(&rays) {
                let (Some(hit), Some(lit)) = (hit, lit) else {
                    continue;
                };
                let s = shadows.light(&lamp, hit.at - camera.place.at, hit.normal, 0.5);
                counted += 1;
                wrong += usize::from((s > 0.5) != *lit);
            }
            println!("{:?}: {wrong} of {counted}", light.shape);
            assert!(counted > 1000 && wrong * 100 < counted, "{:?}", light.shape);
        }
    }

    /// Neither pictures nor shadows depend on how many triangles are there at once.
    #[test]
    fn many_goes() {
        use crate::texture::{Look, Picture, Pictures, Textures};
        let holes = Picture {
            width: 8,
            height: 8,
            pixels: (0..64)
                .map(|i| [255, 200, 90, if (i ^ (i / 8)) & 1 == 0 { 255 } else { 0 }])
                .collect(),
        };
        let pictures = Pictures {
            color: Some(&holes),
            ..Pictures::default()
        };
        let holes = Material {
            cover: Cover::Cut(0.5),
            both_sides: true,
            textures: Textures::pack(&pictures, false, Look::default()).unwrap(),
            ..Material::new(0xff_ffff)
        };
        let clear = |cover| Material {
            cover,
            both_sides: true,
            color: [0.4, 0.9, 0.7, 0.5],
            ..Material::new(0xff_ffff)
        };
        let mut scene = scene();
        scene.add(Light::sun(vec3(-1.0, -1.5, -0.6), 3.0), Vec3::ZERO);
        for (i, material) in [holes, clear(Cover::Partly), clear(Cover::Glass)]
            .into_iter()
            .enumerate()
        {
            let sphere = (Arc::new(Mesh::sphere(0.7)), Arc::new(material));
            scene.add(sphere, vec3(i as f32 - 0.7, 1.0, 1.0 - i as f32 * 0.6));
        }
        // Of what isn't there completely, only the nearest surface is seen.
        let ring = scene.add(thing(Mesh::torus(0.5, 0.2)), vec3(0.2, 0.9, 1.4));
        scene.set_opacity(ring, 0.6);
        let camera = Camera::looking(vec3(2.0, 4.0, 6.0), vec3(0.0, 0.5, 0.0));
        let mut view = View::new(150, 100, camera);
        view.quality = Quality::MEDIUM;
        scene.update();
        let frame = Frame::new(&scene, &view);
        let paint = |threads, most| {
            let work = Work::new(threads, &|| false);
            let mut painter = Painter::new();
            painter.shadows(&frame, &work, most);
            let shadows = Shadows {
                shadows: &frame.shadows,
                depths: &painter.depths,
                size: frame.shadow_size as usize,
                samples: view.quality.shadow_samples,
            };
            let picture = picture(&frame, &shadows, &work, most).unwrap();
            (picture.bytes().to_vec(), painter.depths)
        };
        let right = paint(1, usize::MAX);
        for most in [0, 100, 3000, 20_000] {
            let (picture, depths) = paint(3, most);
            assert!(picture == right.0, "{most}");
            assert!(depths == right.1, "{most}");
        }
    }

    /// Wherever somebody stops it, there is no picture, and the next one is as if it had never begun.
    #[test]
    fn stopping_leaves_nothing_behind() {
        use std::sync::atomic::{AtomicU32, Ordering};
        let mut scene = scene();
        scene.add(Light::sun(vec3(-1.0, -1.5, -0.6), 3.0), Vec3::ZERO);
        let speck = scene.add(thing(Mesh::sphere(0.1)), vec3(0.0, 2.0, 0.0));
        let glass = Material {
            cover: Cover::Partly,
            both_sides: true,
            ..Material::new(0x80_ffff)
        };
        let glass = Thing::Mesh(Arc::new(Mesh::sphere(0.7)), Arc::new(glass));
        scene.add(glass, vec3(0.5, 0.8, 1.0));
        let camera = Camera::looking(vec3(2.0, 4.0, 6.0), vec3(0.0, 0.5, 0.0));
        let mut view = View::new(160, 120, camera);
        view.quality = Quality::LOW;
        let asked = AtomicU32::new(0);
        let mut painter = Painter::new();
        // How often it asks at all.
        let count = |_: &AtomicU32| {
            asked.fetch_add(1, Ordering::Relaxed);
            false
        };
        painter.paint_until(&mut scene, &view, 3, &|| count(&asked));
        let all = asked.load(Ordering::Relaxed);
        assert!(all > 20, "{all}");
        let (mut stopped, mut last) = (0, 0.0);
        for (i, after) in (0..all + 2).step_by((all as usize / 25).max(1)).enumerate() {
            // Shadows are painted again each time.
            let x = (i + 1) as f32 * 0.02;
            scene.set_place(speck, vec3(x, 2.0, 0.0));
            let asked = AtomicU32::new(0);
            let stop = || asked.fetch_add(1, Ordering::Relaxed) >= after;
            let picture = painter.paint_until(&mut scene, &view, 3, &stop);
            stopped += u32::from(picture.is_none());
            if let Some(picture) = picture {
                let right = Painter::new().paint_with(&mut scene, &view, 1);
                assert!(picture.bytes() == right.bytes());
            }
            // The next picture shows the same, or what the last one that was finished has shown.
            if i % 2 == 0 {
                last = x;
            }
            scene.set_place(speck, vec3(last, 2.0, 0.0));
            let next = painter.paint_with(&mut scene, &view, 3);
            let right = Painter::new().paint_with(&mut scene, &view, 1);
            assert!(next.bytes() == right.bytes(), "after {after} of {all}");
        }
        assert!(stopped >= 20, "{stopped}");
    }

    /// Another thread paints a copy while the scene changes.
    #[test]
    fn copies_are_painted_elsewhere() {
        fn can_go<T: Send + Sync>(_: &T) {}
        let mut scene = scene();
        let light = scene.add(Light::sun(vec3(-1.0, -1.5, -0.6), 3.0), Vec3::ZERO);
        can_go(&scene);
        let camera = Camera::looking(vec3(2.0, 4.0, 6.0), vec3(0.0, 0.5, 0.0));
        let mut view = View::new(80, 60, camera);
        view.quality = Quality::LOW;
        let right = Painter::new().paint(&mut scene, &view);
        let mut copy = scene.clone();
        assert_eq!(copy.version(), scene.version());
        let picture = std::thread::spawn(move || Painter::new().paint(&mut copy, &view));
        scene.remove(light);
        assert_eq!(picture.join().unwrap().bytes(), right.bytes());
        assert_ne!(
            Painter::new().paint(&mut scene, &view).bytes(),
            right.bytes()
        );
    }

    /// The same things in the same order give the same picture, also where two surfaces are in the same place.
    #[test]
    fn order_decides_between_equals() {
        let [red, blue] = [0xff_0000, 0x00_00ff].map(|color| {
            let material = Material {
                plain: true,
                ..Material::new(color)
            };
            Thing::Mesh(Arc::new(Mesh::panel(1.0, 1.0)), Arc::new(material))
        });
        let view = View::new(16, 16, Camera::looking(vec3(0.0, 0.0, 3.0), Vec3::ZERO));
        let paint = |scene: &mut Scene| Painter::new().paint(scene, &view).bytes().to_vec();
        let mut scene = Scene::new();
        let first = scene.add(red.clone(), Place::ORIGIN);
        let second = scene.add(blue.clone(), Place::ORIGIN);
        let before = paint(&mut scene);
        scene.set_before(second, Some(first));
        let after = paint(&mut scene);
        assert_ne!(before, after);
        let mut other = Scene::new();
        other.add(blue, Place::ORIGIN);
        other.add(red, Place::ORIGIN);
        assert_eq!(after, paint(&mut other));
    }

    #[test]
    fn shadows_stay() {
        use crate::particles::Particles;
        let mut scene = scene();
        scene.add(Light::sun(vec3(-1.0, -1.5, -0.6), 3.0), Vec3::ZERO);
        let camera = Camera::looking(vec3(2.0, 4.0, 6.0), vec3(0.0, 0.5, 0.0));
        let mut view = View::new(8, 6, camera);
        view.quality = Quality::LOW;
        let mut painter = Painter::new();
        let mut paint = |scene: &mut Scene| {
            painter.paint(scene, &view);
            painter.shadows_id
        };
        // Smoke that casts no shadow doesn't change those of others.
        let smoke = Arc::new(Material {
            casts_shadow: false,
            ..Material::new(0xff_ffff)
        });
        let smoke = Arc::new(Particles::new(Arc::new(Mesh::panel(0.1, 0.1)), smoke));
        let id = scene.add(Thing::Particles(smoke.clone(), 1.0), Place::ORIGIN);
        let first = paint(&mut scene);
        assert!(first.is_some());
        scene.set_thing(id, Thing::Particles(smoke, 1.5));
        assert_eq!(paint(&mut scene), first);
        scene.set_place(id, Place::at(0.0, 0.1, 0.0));
        assert_eq!(paint(&mut scene), first);
        scene.add(thing(Mesh::sphere(0.2)), Place::at(0.5, 0.3, 0.0));
        assert_ne!(paint(&mut scene), first);
    }
}
