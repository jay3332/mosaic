//! Slow and simple ways to find what rays meet, where things are in a picture, and what can be seen: they look at every
//! triangle, with twice as many digits, and put matrices together by themselves. The fast ways have to say the same, in scenes
//! that nobody would make.
//!
//! Where a ray goes so close to an edge that rounding decides, both answers are right. So everything here says what is true
//! for sure, and what may be true.

use super::*;
use crate::paint::Painter;
use crate::view::{Background, Camera, Lens};

#[path = "../../tests/random/mod.rs"]
mod random;

type V = [f64; 3];

fn wide(v: Vec3) -> V {
    v.array().map(f64::from)
}

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: V) -> f64 {
    dot(a, a).sqrt()
}

/// A matrix with 64 bits: three axes and a place.
#[derive(Clone, Copy)]
struct Wide([V; 4]);

impl Wide {
    fn of(m: &Matrix) -> Self {
        Self([m.x, m.y, m.z, m.at].map(wide))
    }

    fn vector(&self, v: V) -> V {
        let [x, y, z, _] = self.0;
        std::array::from_fn(|i| x[i] * v[0] + y[i] * v[1] + z[i] * v[2])
    }

    fn point(&self, v: V) -> V {
        let p = self.vector(v);
        std::array::from_fn(|i| p[i] + self.0[3][i])
    }

    fn times(&self, o: &Self) -> Self {
        let [x, y, z, at] = o.0;
        Self([
            self.vector(x),
            self.vector(y),
            self.vector(z),
            self.point(at),
        ])
    }

    /// Whether what was the outer side is the inner one. Nothing if it is flat, so that rounding decides that.
    fn is_mirrored(&self) -> Option<bool> {
        let [x, y, z, _] = self.0;
        let volume = dot(cross(x, y), z);
        (volume.abs() > 1e-4 * length(x) * length(y) * length(z)).then_some(volume < 0.0)
    }
}

/// One copy of a mesh.
struct One<'a> {
    item: &'a Item,
    copy: usize,
    corners: Vec<[V; 3]>,
    mirrored: bool,
}

impl Scene {
    fn ids(&self) -> Vec<Id> {
        let all = self.slots.iter().zip(0..);
        all.filter(|(slot, _)| slot.object.is_some())
            .map(|(slot, index)| Id {
                index,
                round: slot.round,
            })
            .collect()
    }

    fn parent(&self, id: Id) -> Option<Id> {
        let index = self.get(id)?.parent?;
        let round = self.slots[index as usize].round;
        Some(Id { index, round })
    }

    fn is_within(&self, id: Id, other: Id) -> bool {
        id == other || self.parent(id).is_some_and(|p| self.is_within(p, other))
    }

    /// Everything that isn't hidden and `counts`, with its corners in the world. Those that face the viewer face this way.
    fn all_of(&self, toward: Turn, counts: &dyn Fn(Id) -> bool) -> Vec<One<'_>> {
        let mut out = Vec::new();
        for id in self.ids() {
            let object = self.get(id).unwrap();
            // From the thing up to the whole scene.
            let mut world = Wide::of(&object.own_place.matrix());
            let (mut next, mut there) = (Some(id), true);
            while let Some(id) = next {
                let object = self.get(id).unwrap();
                there &= object.visible && counts(id);
                world = Wide::of(&object.place.matrix()).times(&world);
                next = self.parent(id);
            }
            if !there {
                continue;
            }
            for item in &object.items {
                let world = world.times(&Wide::of(&item.own));
                for copy in 0..item.stamps.as_ref().map_or(1, |s| s.len()) {
                    let own = match &item.stamps {
                        None => world,
                        // Their turn is only known with fewer digits.
                        Some(_) if item.facing => Wide::of(&item.matrix(copy, toward)),
                        Some(stamps) => world.times(&Wide::of(&stamps[copy].0)),
                    };
                    let vertices = item.vertices();
                    let (triangles, _) = item.mesh.indices().as_chunks::<3>();
                    out.push(One {
                        item,
                        copy,
                        corners: triangles
                            .iter()
                            .map(|t| t.map(|i| own.point(wide(vertices[i as usize].at))))
                            .collect(),
                        // Painters decide it like this.
                        mirrored: own
                            .is_mirrored()
                            .unwrap_or_else(|| item.matrix(copy, toward).determinant() < 0.0),
                    });
                }
            }
        }
        out
    }
}

/// Where a ray crosses a triangle.
struct Crossing {
    /// How far along the ray, and how exact that is.
    at: f64,
    slack: f64,
    shares: [f64; 3],
    /// Whether the outer side is seen.
    front: bool,
    /// Whether it does so for sure. It may do so otherwise.
    sure: bool,
}

/// How a ray crosses a triangle, if places aren't more exact than `off`.
fn crossing(from: V, to: V, [a, b, c]: [V; 3], mirrored: bool, off: f64) -> Option<Crossing> {
    let n = cross(sub(b, a), sub(c, a));
    let area = length(n);
    let speed = length(to);
    let steep = dot(n, to) / (area * speed);
    if !steep.is_finite() || steep.abs() < 1e-7 {
        return None;
    }
    let at = dot(sub(a, from), n) / dot(to, n);
    let p: V = std::array::from_fn(|i| from[i] + to[i] * at);
    // The share of each corner is twice the area of the triangle that the point makes with the others.
    let share = |q: V, r: V| dot(cross(sub(q, p), sub(r, p)), n) / (area * area);
    let shares = [share(b, c), share(c, a), share(a, b)];
    // How far inside of each edge that is, compared with how exact it is along the surface.
    let aside = off / steep.abs();
    let edges = [length(sub(c, b)), length(sub(a, c)), length(sub(b, a))];
    let inside = |i: usize| shares[i] * area / edges[i].max(1e-300);
    let least = (0..3).map(inside).fold(f64::INFINITY, f64::min);
    let slack = aside / speed;
    (least > -aside && at > -slack).then_some(Crossing {
        at,
        slack,
        shares,
        front: (steep < 0.0) != mirrored,
        sure: least > aside && at > slack,
    })
}

impl One<'_> {
    /// Whether a place of a triangle isn't in a hole: for sure, and maybe.
    fn is_there(&self, triangle: usize, shares: [f64; 3]) -> (bool, bool) {
        let Cover::Cut(least) = self.item.material.cover else {
            return (true, true);
        };
        let vertices = self.item.vertices();
        let corners: [_; 3] =
            std::array::from_fn(|k| &vertices[self.item.mesh.indices()[triangle * 3 + k] as usize]);
        let stamp = self.item.stamps.as_ref().map_or(1.0, |s| s[self.copy].1[3]);
        let near = [
            [0.0, 0.0],
            [2e-3, 0.0],
            [-2e-3, 0.0],
            [0.0, 2e-3],
            [0.0, -2e-3],
        ];
        let there = near.map(|[x, y]| {
            let s = [shares[0] - x - y, shares[1] + x, shares[2] + y].map(|v| v as f32);
            let opacity = stamp * self.item.material.opacity(corners, s, 0.0);
            (opacity >= least + 0.01, opacity >= least - 0.01)
        });
        (there.iter().all(|t| t.0), there.iter().any(|t| t.1))
    }
}

/// How far away the farthest numbers are, for how exact they can be.
fn largest(all: &[One], from: Vec3) -> f64 {
    let corners = all.iter().flat_map(|o| o.corners.as_flattened());
    corners.fold(length(wide(from)), |m, &c| m.max(length(c)))
}

/// What isn't as it should be.
#[derive(Default)]
struct Wrong(Vec<String>);

impl Wrong {
    fn add<T: Default>(&mut self, seed: u64, result: Result<T, String>) -> T {
        result.unwrap_or_else(|what| {
            self.0.push(format!("{seed}: {what}"));
            T::default()
        })
    }
}

impl Drop for Wrong {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let some = &self.0[..self.0.len().min(12)];
            assert!(some.is_empty(), "{} are wrong: {some:#?}", self.0.len());
        }
    }
}

/// Compares a hit with every triangle. Says whether something is met for sure.
fn check_hit(scene: &mut Scene, ray: &Ray, out: Option<Id>) -> Result<bool, String> {
    let counts = |id: Id| Some(id) != out;
    let hit = scene.hit_where(ray, &counts);
    let to = ray.to.normalized();
    let all = scene.all_of(Turn::looking(to, Vec3::Y), &counts);
    let off = largest(&all, ray.from) * 2e-6;
    // The farthest that the first one can be, and the nearest.
    let (mut sure, mut maybe) = (f64::INFINITY, f64::INFINITY);
    let (mut is_right, mut first) = (false, None);
    for one in all.iter().filter(|one| !one.item.is_passed()) {
        for (t, &corners) in one.corners.iter().enumerate() {
            let found = crossing(wide(ray.from), wide(to), corners, one.mirrored, off);
            let Some(c) = found else { continue };
            if !c.front && !one.item.material.both_sides {
                continue;
            }
            let there = one.is_there(t, c.shares);
            if c.sure && there.0 && c.at + c.slack < sure {
                sure = c.at + c.slack;
                first = Some((one, t));
            }
            if there.1 {
                maybe = maybe.min(c.at - c.slack);
                is_right |= hit.is_some_and(|h| {
                    let part = if one.item.stamps.is_some() {
                        one.copy as u32
                    } else {
                        one.item.part
                    };
                    let near = (f64::from(h.distance) - c.at).abs() <= 2.0 * c.slack;
                    near && h.object == one.item.object && h.part == part
                });
            }
        }
    }
    let what = |what: &str| {
        let first = first.map(|(one, t)| (one.item.object, one.copy, t, one.item.material.cover));
        format!("{what}: {hit:?} for {ray:?}, but it is from {maybe} to {sure}, {first:?}")
    };
    let slack = off + hit.map_or(0.0, |h| f64::from(h.distance)) * 1e-6;
    let wrong = match hit {
        None if sure < f64::INFINITY => "nothing",
        Some(_) if !is_right => "not there",
        Some(h) if f64::from(h.distance) < maybe - slack => "too near",
        Some(h) if f64::from(h.distance) > sure + slack => "too far",
        Some(h) if (h.normal.length() - 1.0).abs() > 1e-4 => "not a normal",
        Some(h) if (h.at - ray.from - to * h.distance).length() > off as f32 => "elsewhere",
        _ => return Ok(sure < f64::INFINITY),
    };
    Err(what(wrong))
}

#[test]
fn hits_are_what_every_triangle_says() {
    let (mut met, mut missed, mut wrong) = (0, 0, Wrong::default());
    for seed in 0..300 {
        let (mut scene, view) = random::scene(seed);
        let ids = scene.ids();
        let mut number = seed as u32;
        // Fewer rays than that wouldn't look at the tree over everything.
        for i in 0..60 {
            let mut next = |size: f32| {
                number = number.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (number >> 8) as f32 / (1 << 24) as f32 * size
            };
            let ray = view.ray(next(view.width as f32), next(view.height as f32));
            let out = (i % 3 == 0).then(|| ids[next(ids.len() as f32) as usize]);
            let is_met = wrong.add(seed, check_hit(&mut scene, &ray, out));
            (met, missed) = (met + u32::from(is_met), missed + u32::from(!is_met));
        }
    }
    println!("{met} rays met something, {missed} didn't");
    assert!(met > 4000 && missed > 2000, "{met} {missed}");
}

/// The tree of a mesh that is bent is made from that of the straight one.
#[test]
fn hits_of_what_moves() {
    let view = View::new(40, 30, Camera::looking(vec3(0.5, 1.5, 5.0), Vec3::ZERO));
    let (mut met, mut wrong) = (0, Wrong::default());
    for seed in 0..20 {
        let model = random::cloth(seed);
        let mut scene = Scene::new();
        let turned = Place::at(0.3, -0.2, 0.1).turned(Turn::y(40.0));
        let group = scene.add(Thing::Group, turned);
        let id = scene
            .add_to(group, model.clone(), Place::ORIGIN.scaled(1.3))
            .unwrap();
        for step in 0..8 {
            let playing = vec![Playing::new(0, step as f32 * 0.25)];
            scene.set_thing(id, Thing::Model(model.clone(), playing));
            for i in 0..20 * 15 {
                let (x, y) = ((i % 20) as f32 + 0.5, (i / 20) as f32 + 0.5);
                let ray = view.ray(x * 2.0, y * 2.0);
                met += u32::from(wrong.add(seed, check_hit(&mut scene, &ray, None)));
            }
            wrong.add(seed, check_boxes(&mut scene, &view));
        }
    }
    println!("{met} rays met something");
    assert!(met > 4000, "{met}");
}

/// The box around what can be seen of a triangle in a picture, in pixels.
fn shown(view: &View, corners: [V; 3]) -> Option<[f64; 4]> {
    let axis = |v: Vec3| wide(view.camera.place.turn.normalized().apply(v));
    let (right, up, ahead) = (axis(Vec3::X), axis(Vec3::Y), axis(-Vec3::Z));
    let zoom = f64::from(view.zoom());
    let middle = view.content.map_or(
        [f64::from(view.width) * 0.5, f64::from(view.height) * 0.5],
        |r| [r.center().x, r.center().y].map(f64::from),
    );
    let eye = wide(view.camera.place.at);
    // Columns and rows times the last number, which is also how far ahead it is if far things look smaller.
    let mut shape: Vec<[f64; 4]> = corners
        .iter()
        .map(|&c| {
            let c = sub(c, eye);
            let depth = dot(c, ahead);
            let one = if view.is_wide() { depth } else { 1.0 };
            let x = middle[0] * one + zoom * dot(c, right);
            let y = middle[1] * one - zoom * dot(c, up);
            [x, y, one, depth]
        })
        .collect();
    let (w, h) = (f64::from(view.width), f64::from(view.height));
    // Above 0 for what is ahead, and on the inner side of each edge.
    let inside = |[x, y, one, depth]: [f64; 4]| [depth, x, y, one * w - x, one * h - y];
    for k in 0..5 {
        let side = |p: &[f64; 4]| inside(*p)[k];
        let mut cut = Vec::new();
        for (i, p) in shape.iter().enumerate() {
            let q = &shape[(i + 1) % shape.len()];
            let (a, b) = (side(p), side(q));
            if a >= 0.0 {
                cut.push(*p);
            }
            if (a >= 0.0) != (b >= 0.0) {
                cut.push(std::array::from_fn(|k| {
                    p[k] + (q[k] - p[k]) * (a / (a - b))
                }));
            }
        }
        shape = cut;
    }
    let places = shape.iter().filter(|p| p[2] > 0.0);
    let mut places = places.map(|p| [p[0] / p[2], p[1] / p[2]]);
    let first = places.next()?;
    let one = [first[0], first[1], first[0], first[1]];
    Some(places.fold(one, |b, [x, y]| {
        [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
    }))
}

fn both(a: Option<[f64; 4]>, b: Option<[f64; 4]>) -> Option<[f64; 4]> {
    match (a, b) {
        (Some(a), Some(b)) => Some([
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]),
        (a, b) => a.or(b),
    }
}

/// Compares the box around each thing in the world, and in the picture, with all corners. Says how many are in the picture.
fn check_boxes(scene: &mut Scene, view: &View) -> Result<u32, String> {
    let mut seen = 0;
    let toward = view.camera.place.turn.normalized();
    let ids = scene.ids();
    for &id in &ids {
        let (bounds, area) = (scene.bounds_of(id), scene.area_in(id, view));
        let all = scene.all_of(toward, &|_| true);
        let off = largest(&all, view.camera.place.at) * 2e-6;
        let (mut sure, mut maybe) = (None, None);
        for one in &all {
            let within = scene.is_within(one.item.object, id);
            if !within || one.item.material.cover == Cover::Shadow {
                continue;
            }
            for &corners in &one.corners {
                for c in corners {
                    let least = wide(bounds.min).map(|v| v - off);
                    let most = wide(bounds.max).map(|v| v + off);
                    let inside = (0..3).all(|i| c[i] >= least[i] && c[i] <= most[i]);
                    if !inside {
                        return Err(format!("{c:?} isn't in {bounds:?} of {id:?}"));
                    }
                }
                // Towards the viewer, from the first corner.
                let to = if view.is_wide() {
                    sub(wide(view.camera.place.at), corners[0])
                } else {
                    wide(toward.apply(Vec3::Z))
                };
                let n = cross(sub(corners[1], corners[0]), sub(corners[2], corners[0]));
                let front = dot(n, to) / (length(n) * length(to)).max(1e-300);
                let front = if one.mirrored { -front } else { front };
                let shown = shown(view, corners);
                if one.item.material.both_sides || front > 1e-3 {
                    sure = both(sure, shown);
                }
                if one.item.material.both_sides || front > -0.05 {
                    maybe = both(maybe, shown);
                }
            }
        }
        // How many pixels numbers may be off, for things as large as these random ones are.
        let off = 0.02 + off * 1e2 / f64::from(scene.bounds().size().largest().max(1e-30));
        let area = area.map(|r: Rect| [r.left, r.top, r.right, r.bottom].map(f64::from));
        // Whether the first box is around the second one, or nearly.
        let holds = |a: [f64; 4], b: [f64; 4]| {
            a[0] <= b[0] + off && a[1] <= b[1] + off && a[2] >= b[2] - off && a[3] >= b[3] - off
        };
        if sure.is_some_and(|s| !area.is_some_and(|a| holds(a, s))) {
            return Err(format!("too small: {area:?} of {id:?}, but {sure:?}"));
        }
        if area.is_some_and(|a| !maybe.is_some_and(|m| holds(m, a))) {
            return Err(format!("too large: {area:?} of {id:?}, but {maybe:?}"));
        }
        seen += u32::from(sure.is_some());
    }
    Ok(seen)
}

#[test]
fn boxes_are_what_every_corner_says() {
    let (mut seen, mut wrong) = (0, Wrong::default());
    for seed in 0..400 {
        let (mut scene, view) = random::scene(seed);
        seen += wrong.add(seed, check_boxes(&mut scene, &view));
    }
    println!("{seen} things were in a picture");
    assert!(seen > 1000, "{seen}");
}

/// No pixel of a thing is beside its box.
#[test]
fn boxes_hold_every_pixel() {
    let (mut painter, mut count) = (Painter::new(), 0);
    for seed in 0..150 {
        let (scene, mut view) = random::scene(seed);
        view.background = Background::Clear;
        view.quality.shadows = 0;
        for id in scene.ids() {
            let mut alone = scene.clone();
            for other in scene.ids() {
                let related = scene.is_within(other, id) || scene.is_within(id, other);
                if !related {
                    alone.set_visible(other, false);
                }
            }
            let picture = painter.paint_with(&mut alone, &view, 2);
            let area = alone.area_in(id, &view);
            // It may be in something that is there itself, but nothing else is.
            if scene
                .parent(id)
                .is_some_and(|p| !scene.get(p).unwrap().items.is_empty())
            {
                continue;
            }
            for (i, pixel) in picture.pixels().iter().enumerate() {
                if *pixel == 0 {
                    continue;
                }
                let (x, y) = (i as u32 % view.width, i as u32 / view.width);
                let (x, y) = (x as f32, y as f32);
                let off = 1.0 / 128.0;
                let holds = area.is_some_and(|a| {
                    a.left <= x + 1.0 + off
                        && a.right >= x - off
                        && a.top <= y + 1.0 + off
                        && a.bottom >= y - off
                });
                assert!(holds, "{seed}: {x} {y} isn't in {area:?}");
                count += 1;
            }
        }
    }
    assert!(count > 100_000, "{count}");
}

/// Whether a place can be seen, if that is sure.
fn is_seen(scene: &Scene, at: Vec3, view: &View) -> Option<bool> {
    let camera = view.camera.place;
    let back = camera.turn.normalized().apply(Vec3::Z);
    let depth = dot(sub(wide(camera.at), wide(at)), wide(back));
    if depth <= 0.0 {
        return Some(false);
    }
    // From the viewer to the place, which is at 1.
    let to = if view.is_wide() {
        sub(wide(at), wide(camera.at))
    } else {
        wide(back).map(|v| -v * depth)
    };
    let from: V = std::array::from_fn(|i| wide(at)[i] - to[i]);
    // Those that face the viewer do so from the place.
    let toward = if view.is_wide() { camera.at - at } else { back };
    let all = scene.all_of(Turn::looking(toward, Vec3::Y), &|_| true);
    let off = largest(&all, camera.at) * 2e-6;
    let mut is_sure = true;
    for one in &all {
        let m = &one.item.material;
        let covers = matches!(m.cover, Cover::Whole | Cover::Cut(_));
        if one.item.is_passed() || !covers || scene.get(one.item.object).unwrap().fade.part < 1.0 {
            continue;
        }
        let mut before = Vec::new();
        for (t, &corners) in one.corners.iter().enumerate() {
            let found = crossing(from, to, corners, one.mirrored, off);
            let Some(c) = found.filter(|c| c.front || m.both_sides) else {
                continue;
            };
            let there = one.is_there(t, c.shares);
            if !there.1 || c.at > 0.99 + c.slack + 1e-5 {
                continue;
            }
            let sure = c.sure && there.0 && c.at < 0.99 - c.slack - 1e-5;
            before.push(sure);
        }
        if before.is_empty() {
            continue;
        }
        let closed = one.item.mesh.is_closed() && m.cover == Cover::Whole;
        // Whether the place is in it, and as far from its surface as something has to be before it: 1 % nearer to the viewer it
        // is in it too, and 1 % farther. For each of both, rays in different directions have to say the same.
        let is_in = |place: f64| {
            let from: V = std::array::from_fn(|i| wide(at)[i] + to[i] * place);
            let mut inside = Vec::new();
            for to in [[0.31, 0.52, 0.81], [-0.7, 0.11, 0.33], [0.05, -0.9, -0.4]] {
                let (mut sum, mut clear) = (0, true);
                for &corners in one.corners.iter().filter(|_| closed) {
                    if let Some(c) = crossing(from, to, corners, one.mirrored, off) {
                        clear &= c.sure;
                        sum += if c.front { -1 } else { 1 };
                    }
                }
                if clear {
                    inside.push(sum > 0);
                }
            }
            let first = *inside.first()?;
            inside.iter().all(|&i| i == first).then_some(first)
        };
        match (is_in(-0.01), is_in(0.01)) {
            (Some(true), Some(true)) => {}
            (Some(false), _) | (_, Some(false)) if before.contains(&true) => return Some(false),
            _ => is_sure = false,
        }
    }
    is_sure.then_some(true)
}

#[test]
fn seen_places_are_what_every_triangle_says() {
    let (mut seen, mut hidden, mut unsure) = (0, 0, 0);
    let mut wrong = Wrong::default();
    for seed in 0..300 {
        let (mut scene, view) = random::scene(seed);
        scene.update();
        let bounds = scene.bounds();
        let mut number = seed as u32;
        let mut next = || {
            number = number.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (number >> 8) as f32 / (1 << 24) as f32
        };
        for i in 0..40 {
            let any = vec3(next(), next(), next());
            let mut at = bounds.min + bounds.size() * any;
            if i % 2 == 0 {
                // On something, or just behind that, or in it.
                let ray = view.ray(any.x * view.width as f32, any.y * view.height as f32);
                let Some(hit) = scene.hit(&ray) else { continue };
                at = ray.at(hit.distance * [1.0, 1.002, 1.05][i / 2 % 3]);
            }
            let Some(right) = is_seen(&scene, at, &view) else {
                unsure += 1;
                continue;
            };
            if scene.is_seen(at, &view) != right {
                wrong.add(
                    seed,
                    Err::<(), _>(format!("{at:?} is seen: {right}, for {i}")),
                );
            }
            if right { seen += 1 } else { hidden += 1 }
        }
    }
    println!("{seen} places were seen, {hidden} hidden, and {unsure} not sure");
    assert!(seen > 2000 && hidden > 1000 && unsure < 3000);
}

/// What the numbers mean where everybody knows what is right.
#[test]
fn pins_on_a_ball() {
    let mut scene = Scene::new();
    let ball = (
        Arc::new(Mesh::sphere(1.0)),
        Arc::new(Material::new(0xff_ffff)),
    );
    let id = scene.add(ball.clone(), Place::ORIGIN);
    for lens in [Lens::Angle(40.0), Lens::Parallel(3.0)] {
        let camera = Camera::looking(vec3(0.0, 0.0, 6.0), Vec3::ZERO);
        let view = View::new(100, 100, Camera { lens, ..camera });
        // On its front, on its back, in it, before it, and behind the viewer.
        assert!(scene.is_seen(vec3(0.0, 0.0, 1.0), &view));
        assert!(!scene.is_seen(vec3(0.0, 0.0, -1.0), &view));
        assert!(scene.is_seen(Vec3::ZERO, &view));
        assert!(scene.is_seen(vec3(0.0, 0.0, 3.0), &view));
        assert!(!scene.is_seen(vec3(0.0, 0.0, -3.0), &view));
        assert!(!scene.is_seen(vec3(0.0, 0.0, 7.0), &view));
        // What is only partly there hides nothing.
        scene.set_opacity(id, 0.9);
        assert!(scene.is_seen(vec3(0.0, 0.0, -1.0), &view));
        scene.set_opacity(id, 1.0);
        // Another one before it does.
        let other = scene.add(ball.clone(), Place::at(0.0, 0.0, 3.0).scaled(0.5));
        assert!(!scene.is_seen(Vec3::ZERO, &view));
        scene.remove(other);
    }
}
