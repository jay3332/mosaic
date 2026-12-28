//! Which view is at a point, and where a point is in a view.

use mosaic_abi::NodeKind;
use mosaic_paint::{Affine, IRect, Point as PxPoint, RRect};

use super::{Moment, minus};
use crate::geometry::When;
use crate::node::{Content, Flags};
use crate::place::{Place, to_px};
use crate::{Button, NodeId, Point, Pointer, PointerKind, Scene, Size};

/// What was hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hit {
    pub ix: u32,
    /// It is a modal layer, and the point is somewhere beside it.
    pub beside: bool,
}

/// What was hit and everything around it, from the inside out.
#[derive(Clone, Debug, Default)]
pub(super) struct Path {
    /// Up to the root of the window, also around layers.
    pub all: Vec<NodeId>,
    /// How many of them are the chain: up to the first layer.
    pub chain: usize,
    beside: bool,
}

impl Path {
    pub fn chain(&self) -> &[NodeId] {
        &self.all[..self.chain]
    }

    /// Whether what was hit is in a view.
    pub fn is_in(&self, view: NodeId) -> bool {
        self.all.contains(&view)
    }

    /// The same for a layer, for which the scrim beside its content isn't in it.
    pub fn is_in_layer(&self, layer: NodeId) -> bool {
        match self.all.first() {
            Some(first) if self.beside && *first == layer => false,
            _ => self.is_in(layer),
        }
    }
}

impl Scene {
    /// The frontmost node at a point of the window, in px.
    pub(crate) fn hit(&self, point: Point) -> Option<u32> {
        self.find_hit(point).map(|hit| hit.ix)
    }

    /// Whether nothing can be seen of a view in the window as of the last frame, because it is outside, or because others lie in
    /// front of it. It is looked for at 25 points, so a small rest at an edge doesn't count.
    pub fn is_covered(&self, view: NodeId) -> bool {
        let (Some(ix), Some((corner, size))) = (self.there(view), self.rect_of_letters(view))
        else {
            return true;
        };
        let is_in = |at: Option<u32>| at.is_some_and(|at| self.around(at).any(|one| one == ix));
        let part = |at: u8| (f32::from(at) + 0.5) / 5.0;
        !(0..5).any(|y| {
            (0..5).any(|x| {
                let x = corner.x + size.width * part(x);
                let y = corner.y + size.height * part(y);
                let is_inside = (0.0..self.window.size.width).contains(&x)
                    && (0.0..self.window.size.height).contains(&y);
                is_inside && is_in(self.hit(Point::new(x, y)))
            })
        })
    }

    pub(super) fn find_hit(&self, point: Point) -> Option<Hit> {
        for ix in self.layers_in_order().rev() {
            let Some(layer) = self.nodes[ix].layer().filter(|layer| layer.open) else {
                continue;
            };
            if self.nodes[ix].has(Flags::LEAVING) || self.is_out_of_reach(ix) {
                continue;
            }
            if let Some(ix) = self.hit_in(ix, point) {
                return Some(Hit { ix, beside: false });
            }
            if layer.modal {
                return Some(Hit { ix, beside: true });
            }
        }
        let ix = self.hit_in(self.root, point)?;
        Some(Hit { ix, beside: false })
    }

    pub(super) fn path(&self, hit: Option<Hit>) -> Path {
        let Some(hit) = hit else {
            return Path::default();
        };
        Path {
            all: self.around(hit.ix).map(|ix| self.nodes.id(ix)).collect(),
            chain: self.chain(hit.ix).count(),
            beside: hit.beside,
        }
    }

    /// Whether a layer can't be hit, because it or a view around it is `inert` or has `hover_only`. With that, the
    /// pointer would leave what shows it, it would close, and the pointer would be back.
    pub(super) fn is_only_seen(&self, layer: u32) -> bool {
        self.around(layer).any(|ix| {
            let node = &self.nodes[ix];
            node.is_inert() || node.layer().is_some_and(|layer| layer.hover_only)
        })
    }

    /// The same for what is behind a layer: a modal one that is `inert` itself still keeps everybody from that.
    pub(super) fn is_out_of_reach(&self, layer: u32) -> bool {
        let is_modal = self.nodes[layer].layer().is_some_and(|layer| layer.modal);
        match is_modal && self.nodes[layer].is_inert() {
            true => (self.nodes.parent(layer)).is_some_and(|around| self.is_only_seen(around)),
            false => self.is_only_seen(layer),
        }
    }

    /// Looks at nodes in the order they are painted in. The last one at the point is in front.
    fn hit_in(&self, root: u32, point: Point) -> Option<u32> {
        let geometry = self.geometry();
        let s = geometry.scale;
        let mut found = None;
        let mut work = vec![(
            root,
            Place::corner(self.grid),
            PxPoint::new(point.x * s, point.y * s),
        )];
        let mut inside = Vec::new();
        while let Some((ix, from, point)) = work.pop() {
            let node = &self.nodes[ix];
            if !geometry.is_shown(ix, When::Now) || node.has(Flags::LEAVING) || node.is_inert() {
                continue;
            }
            let pose = geometry.pose(ix, When::Now);
            let (place, edges) = geometry.step(from, node.rect(), pose.offset);
            let point = match geometry.turn(&node.look, node.is_rtl(), &pose, edges) {
                Some(turn) => match turn.invert() {
                    Some(back) => back.apply(point),
                    None => continue,
                },
                None => point,
            };
            let hit = contains(&geometry.shape(&node.look, node.is_rtl(), edges), point);
            if hit {
                found = Some(ix);
            }
            if node.clips() {
                let r = to_px(geometry.inside(node, edges));
                let within = r.left <= point.x
                    && point.x < r.right
                    && r.top <= point.y
                    && point.y < r.bottom;
                if !hit || !within {
                    continue;
                }
            }
            if node.kind == NodeKind::Text {
                found = self.span_at(ix, place, point).or(found);
                continue;
            }
            let inner = geometry.inner(ix, place, When::Now);
            let (x, y) = (point.x.floor() as i32, point.y.floor() as i32);
            let pixel = IRect {
                left: x,
                top: y,
                right: x.saturating_add(1),
                bottom: y.saturating_add(1),
            };
            let (first, last) = geometry.visible(node, inner, &pixel);
            let children = &node.children.as_slice()[first as usize..last as usize];
            inside.extend(children.iter().filter(|&&c| !self.nodes[c].is_apart()));
            if node.has(Flags::HAS_Z) {
                self.nodes.sort_by_z(&mut inside);
            }
            work.extend(inside.drain(..).rev().map(|c| (c, inner, point)));
        }
        found
    }

    /// The `Span` of a text whose letters are at a point in device pixels. A span has no box.
    fn span_at(&self, text: u32, place: Place, point: PxPoint) -> Option<u32> {
        let node = &self.nodes[text];
        let spans = node.children.for_layout();
        let Content::Text(content) = &node.content else {
            return None;
        };
        if spans.is_empty() {
            return None;
        }
        let s = self.window.scale;
        let [top, right, _, left] = self.geometry().insets(node);
        let x = (point.x - place.x as f32 - place.rest_x) / s - left;
        let y = (point.y - place.y as f32 - place.rest_y) / s - top;
        let width = (node.rect().width - left - right).max(0.0);
        content.block.settle(&mut self.fonts.borrow_mut(), width);
        let mut at = content.block.paragraph.borrow().char_at(x, y)?;
        spans.iter().copied().find(|&ix| {
            let Content::Span(span) = &self.nodes[ix].content else {
                return false;
            };
            let count = span.text.chars().count();
            let here = at < count;
            at = at.saturating_sub(count);
            here
        })
    }

    /// The view whose box counts for a view: for a `Span`, that of its text.
    pub(super) fn box_of(&self, ix: u32) -> u32 {
        match self.nodes[ix].kind {
            NodeKind::Span => self.nodes.parent(ix).unwrap_or(ix),
            _ => ix,
        }
    }

    pub(super) fn size_of(&self, ix: u32) -> Size {
        self.nodes[self.box_of(ix)].rect().size().into()
    }

    /// Where a point of the window is in a view, from its top left corner, with everything undone that moves or turns
    /// it.
    pub(super) fn point_in(&self, ix: u32, point: Point) -> Point {
        let m = self.geometry().window_of(self.box_of(ix), When::Now);
        match m.invert() {
            Some(back) => {
                let p = back.apply(PxPoint::new(point.x, point.y));
                super::finite(Point::new(p.x, p.y))
            }
            None => Point::default(),
        }
    }

    /// The same as programs see it: from the top start corner.
    pub(super) fn position_in(&self, ix: u32, point: Point) -> Point {
        let at = self.point_in(ix, point);
        match self.nodes[ix].is_rtl() {
            true => Point::new(self.size_of(ix).width - at.x, at.y),
            false => at,
        }
    }

    /// A movement as a view sees it: `x` goes toward the end.
    pub(super) fn movement(&self, ix: u32, from: Point, to: Point) -> Point {
        let by = minus(to, from);
        match self.nodes[ix].is_rtl() {
            true => Point::new(-by.x, by.y),
            false => by,
        }
    }

    /// The same for what moves with the pointer: undoes how the views around it are turned and scaled, so that a view that
    /// is moved by as much stays under the pointer.
    pub(super) fn movement_around(&self, ix: u32, from: Point, to: Point) -> Point {
        let around = self.nodes.parent(self.box_of(ix));
        let around = around.filter(|_| !self.nodes[ix].is_layer());
        let undone = |by| around.map_or(by, |around| self.turned_back(around, by));
        self.movement(ix, Point::default(), undone(minus(to, from)))
    }

    /// A movement in the window as one in the coordinates of a view.
    pub(super) fn turned_back(&self, ix: u32, by: Point) -> Point {
        let m = self.geometry().window_of(self.box_of(ix), When::Now);
        let turn = Affine {
            e: 0.0,
            f: 0.0,
            ..m
        };
        let back = turn.invert().filter(|back| *back != Affine::IDENTITY);
        back.map_or(by, |back| {
            let p = back.apply(PxPoint::new(by.x, by.y));
            super::finite(Point::new(p.x, p.y))
        })
    }

    /// The middle of a view in the window.
    pub(super) fn middle_of(&self, ix: u32) -> Point {
        let r = self.geometry().window_rect(self.box_of(ix), When::Now);
        Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0)
    }

    /// What a view hears about a pointer.
    pub(super) fn pointer_for(
        &self,
        ix: u32,
        (kind, id): (PointerKind, i32),
        button: Button,
        now: &Moment,
        clicks: i32,
    ) -> Pointer {
        Pointer {
            position: self.position_in(ix, now.position),
            window_position: now.position,
            view_size: self.size_of(ix),
            kind,
            button,
            pressure: now.pressure,
            modifiers: now.modifiers,
            id,
            clicks,
        }
    }

    /// The child of a view that another view is or is in.
    pub(crate) fn child_around(&self, view: u32, inside: NodeId) -> Option<u32> {
        let ix = self.there(inside)?;
        self.around(ix).find(|&at| self.nodes[at].parent == view)
    }
}

/// Whether a point is inside a rounded rectangle.
fn contains(shape: &RRect, p: PxPoint) -> bool {
    let r = &shape.rect;
    if p.x < r.left || p.x >= r.right || p.y < r.top || p.y >= r.bottom {
        return false;
    }
    let corners = [
        (r.left, r.top, 1.0, 1.0),
        (r.right, r.top, -1.0, 1.0),
        (r.right, r.bottom, -1.0, -1.0),
        (r.left, r.bottom, 1.0, -1.0),
    ];
    shape
        .radii
        .iter()
        .zip(corners)
        .all(|(radius, (x, y, dx, dy))| {
            // Distance from the corner toward the middle, as a part of the radius.
            let (x, y) = ((p.x - x) * dx / radius.x, (p.y - y) * dy / radius.y);
            let cut = x < 1.0 && y < 1.0 && radius.x > 0.0 && radius.y > 0.0;
            !cut || (1.0 - x).powi(2) + (1.0 - y).powi(2) <= 1.0
        })
}
