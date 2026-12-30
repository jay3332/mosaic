//! Which thing is at a point of the window, where a thing is in it, and what a thing hears of the pointer.
//!
//! All of it is about the picture that is shown, and not about the one that is being painted.

use mosaic_abi::{Met, Spot};
use mosaic_layout::Rect;
use mosaic_paint::{IRect, Point as PxPoint};

use super::things::Kept;
use crate::geometry::{Geometry, When};
use crate::node::Content;
use crate::place::to_px;
use crate::{Drag, EventData, NodeId, Point, Pointer, Scene, SpaceDrag, SpaceHit};

/// How many points each way of the box around a thing are tried for a press without a pointer.
const TRIES: u16 = 16;

/// Where the surface of something in a scene was met.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Meeting {
    /// The scene.
    scene: NodeId,
    /// The place in it, and the direction in which the surface looks there.
    at: [f32; 3],
    normal: [f32; 3],
}

/// A thing that was taken by a press, to be dragged.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Taken {
    /// Its `at`, and the place where it was taken, as they count in what it is in.
    began: [f32; 3],
    taken: [f32; 3],
    /// Where its `at` was seen, in the window.
    seen: Option<Point>,
}

/// From px in the box of a scene to pixels of its picture.
pub(super) struct ToPicture {
    left: f32,
    top: f32,
    x: f32,
    y: f32,
}

impl ToPicture {
    pub fn of(geometry: &Geometry<'_>, ix: u32) -> Option<Self> {
        let node = &geometry.nodes[ix];
        let Content::Space(space) = &node.content else {
            return None;
        };
        let shot = space.shot()?;
        let [top, right, bottom, left] = geometry.borders(node).map(|v| v / geometry.scale);
        let rect = geometry.rect(ix, When::Now);
        let (width, height) = (rect.width - left - right, rect.height - top - bottom);
        (width > 0.0 && height > 0.0).then_some(Self {
            left,
            top,
            x: shot.width as f32 / width,
            y: shot.height as f32 / height,
        })
    }

    fn picture(&self, p: Point) -> [f32; 2] {
        [(p.x - self.left) * self.x, (p.y - self.top) * self.y]
    }

    pub fn box_point(&self, [x, y]: [f32; 2]) -> Point {
        Point::new(x / self.x + self.left, y / self.y + self.top)
    }
}

/// The scene that a thing is in.
pub(super) fn scene_of(geometry: &Geometry<'_>, ix: u32) -> Option<u32> {
    let mut at = ix;
    while geometry.nodes[at].is_thing() {
        at = geometry.nodes.parent(at)?;
    }
    matches!(geometry.nodes[at].content, Content::Space(_)).then_some(at)
}

/// The box in the window around what is seen of a thing, cut at the box of the scene. That is it if nothing can be seen of the thing.
pub(crate) fn box_of_thing(geometry: &Geometry<'_>, ix: u32, when: When) -> Rect {
    let Some(scene) = scene_of(geometry, ix) else {
        return Rect::default();
    };
    let area = || {
        let number = geometry.nodes[ix].number()?;
        let to = ToPicture::of(geometry, scene)?;
        let area = geometry.spaces?.keeper().area(number)?;
        let [left, top, right, bottom] = area;
        Some((to.box_point([left, top]), to.box_point([right, bottom])))
    };
    let Some((from, to)) = area() else {
        return geometry.window_rect(scene, when);
    };
    let m = geometry.window_of(scene, when);
    let around = m.bounds(&mosaic_paint::Rect::new(
        from.x,
        from.y,
        to.x - from.x,
        to.y - from.y,
    ));
    Rect::new(around.left, around.top, around.width(), around.height())
}

impl Scene {
    /// What of a scene is at a point, both in the pixels that the box of the scene has them in.
    pub(crate) fn meet(&self, ix: u32, edges: IRect, point: PxPoint) -> Option<(u32, Meeting)> {
        let geometry = self.geometry();
        let to = ToPicture::of(&geometry, ix)?;
        let corner = to_px(edges);
        let scale = geometry.scale;
        let point = Point::new(
            (point.x - corner.left) / scale,
            (point.y - corner.top) / scale,
        );
        self.meet_where(ix, to.picture(point), &|_| true)
    }

    /// The same for a point of the picture, among those things that count.
    fn meet_where(
        &self,
        ix: u32,
        point: [f32; 2],
        counts: &dyn Fn(u32) -> bool,
    ) -> Option<(u32, Meeting)> {
        let spaces = self.spaces.as_ref()?;
        let number = self.nodes[ix].number()?;
        let counts = |number| {
            let thing = self.thing_with(spaces, number);
            thing.is_some_and(|ix| !self.nodes[ix].is_inert() && counts(ix))
        };
        let Met { number, at, normal } = spaces.keeper().meet(number, point, &counts)?;
        let scene = self.nodes.id(ix);
        let met = Meeting { scene, at, normal };
        Some((self.thing_with(spaces, number)?, met))
    }

    fn thing_with(&self, spaces: &Kept, number: u32) -> Option<u32> {
        self.nodes.find(spaces.node(number)?)
    }

    /// Where something without a pointer presses a thing: in the window, and on it. That is the point nearest to the middle of its picture
    /// where a pointer would hit it.
    pub(crate) fn press_point(&self, ix: u32) -> Option<(Point, Meeting)> {
        let geometry = self.geometry();
        let scene = scene_of(&geometry, ix)?;
        let to = ToPicture::of(&geometry, scene)?;
        let number = self.nodes[ix].number()?;
        let in_window = |point: Point| {
            let m = geometry.window_of(scene, When::Now);
            let p = m.apply(PxPoint::new(point.x, point.y));
            Point::new(p.x, p.y)
        };
        let area = self.spaces.as_ref()?.keeper().area(number);
        if let Some([left, top, right, bottom]) = area {
            let part = |at: u16| (f32::from(at) + 0.5) / f32::from(TRIES);
            let far = |at: u16| (part(at) - 0.5).powi(2);
            let mut all: Vec<(u16, u16)> = (0..TRIES * TRIES)
                .map(|at| (at % TRIES, at / TRIES))
                .collect();
            let size = (right - left, bottom - top);
            let distance = |&(x, y): &(u16, u16)| far(x) * size.0.powi(2) + far(y) * size.1.powi(2);
            all.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
            for (x, y) in all {
                let point = [left + part(x) * size.0, top + part(y) * size.1];
                let Some((at, met)) = self.meet_where(scene, point, &|_| true) else {
                    continue;
                };
                if self.nodes.is_in(at, ix) {
                    return Some((in_window(to.box_point(point)), met));
                }
            }
        }
        let spot = self.spaces.as_ref()?.keeper().spot(number)?;
        let met = self.meeting_at(scene, &spot);
        let point = match spot.seen {
            Some([x, y, _]) => in_window(to.box_point([x, y])),
            None => self.middle_of(scene),
        };
        Some((point, met))
    }

    /// Where a view in a pin was hit: at the place of the pin.
    pub(crate) fn meet_pin(&self, scene: u32, pin: u32) -> Option<Meeting> {
        let spot = self.nodes[pin].pin()?.spot?;
        Some(self.meeting_at(scene, &spot))
    }

    fn meeting_at(&self, scene: u32, spot: &Spot) -> Meeting {
        Meeting {
            scene: self.nodes.id(scene),
            at: spot.place,
            normal: spot.toward,
        }
    }

    /// What a view hears of a press: a thing hears where it was hit.
    pub(crate) fn heard(&self, ix: u32, pointer: Pointer, met: Option<Meeting>) -> EventData {
        if !self.nodes[ix].is_boxless() {
            return EventData::Pointer(pointer);
        }
        let hit = met.and_then(|met| self.hit_within(ix, met, pointer));
        EventData::Hit(Box::new(hit.unwrap_or(SpaceHit {
            at: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            scene_at: [0.0; 3],
            pointer,
        })))
    }

    /// A hit as it counts in a thing or in a scene.
    fn hit_within(&self, ix: u32, met: Meeting, pointer: Pointer) -> Option<SpaceHit> {
        let number = self.nodes[ix].number()?;
        let keeper = self.spaces.as_ref()?.keeper();
        let (at, normal) = { keeper }.within(number, met.at, met.normal)?;
        Some(SpaceHit {
            at,
            normal,
            scene_at: met.at,
            pointer,
        })
    }

    /// Notes how a thing is taken by a press.
    pub(crate) fn take_thing(&self, ix: u32, met: Option<Meeting>) -> Option<Taken> {
        let met = met?;
        let number = self.nodes[ix].number()?;
        let around = self.nodes[self.nodes.parent(ix)?].number()?;
        let mut keeper = self.spaces.as_ref()?.keeper();
        let spot = keeper.spot(number)?;
        let (began, _) = keeper.within(around, spot.place, spot.toward)?;
        let (taken, _) = keeper.within(around, met.at, met.normal)?;
        drop(keeper);
        let geometry = self.geometry();
        let scene = self.nodes.find(met.scene)?;
        let to = ToPicture::of(&geometry, scene)?;
        let seen = spot.seen.map(|[x, y, _]| {
            let p = to.box_point([x, y]);
            let m = geometry.window_of(scene, When::Now);
            let p = m.apply(PxPoint::new(p.x, p.y));
            Point::new(p.x, p.y)
        });
        Some(Taken { began, taken, seen })
    }

    /// What a thing hears while it is dragged. `moved` is how far the pointer went in the window, and `now` where it is.
    pub(crate) fn dragged_thing(
        &self,
        ix: u32,
        taken: &Taken,
        drag: Drag,
        (now, moved): (Point, Point),
        pointer: Pointer,
    ) -> Option<EventData> {
        let geometry = self.geometry();
        let scene = scene_of(&geometry, ix)?;
        let around = self.nodes.parent(ix)?;
        let to = ToPicture::of(&geometry, scene)?;
        let back = geometry.window_of(scene, When::Now).invert()?;
        let picture = |p: Point| {
            let p = back.apply(PxPoint::new(p.x, p.y));
            to.picture(Point::new(p.x, p.y))
        };
        let keeper = self.spaces.as_ref()?.keeper();
        let (number, within) = (self.nodes[scene].number()?, self.nodes[around].number()?);
        let (eye, way) = { keeper }.ray(number, picture(now), within)?;
        let over = taken.seen.and_then(|seen| {
            let point = picture(Point::new(seen.x + moved.x, seen.y + moved.y));
            // What is in the thing goes with it.
            let (_, met) = self.meet_where(scene, point, &|other| other != ix)?;
            self.hit_within(around, met, pointer)
        });
        Some(EventData::SpaceDrag(Box::new(SpaceDrag {
            pointer: drag,
            over,
            began: taken.began,
            taken: taken.taken,
            eye,
            way,
        })))
    }
}
