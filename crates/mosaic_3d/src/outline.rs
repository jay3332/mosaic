//! The smallest rectangle around what a picture shows of a thing.

use mosaic_paint::Rect;

use crate::hit::{Search, Tree};
use crate::math::{Matrix, Projection, Vec3, most};
use crate::view::View;

/// Four numbers that say how something changes evenly with a place: with X, Y and Z, and what it is at the origin.
type Row = [f32; 4];

fn at(r: Row, p: Vec3) -> f32 {
    r[0] * p.x + r[1] * p.y + r[2] * p.z + r[3]
}

fn plus(a: Row, b: Row, k: f32) -> Row {
    std::array::from_fn(|i| a[i] + b[i] * k)
}

/// The rectangle around everything that was added so far.
pub(crate) struct Outline {
    /// Columns and rows of the picture.
    size: [f32; 2],
    /// Where the viewer is.
    origin: Vec3,
    /// For places around the viewer: columns and rows from the upper left corner times the last one, and how far ahead.
    rows: [Row; 4],
    /// The left, upper, right and lower edge. With nothing in it, it is inside out, so that everything makes it larger.
    edges: [f32; 4],
}

/// A mesh that is being added.
struct Adding<'a, F> {
    outline: &'a mut Outline,
    /// As those of the outline, but for places in the mesh.
    rows: [Row; 4],
    /// These are above 0 for what is in the picture: ahead, and on the inner side of each edge.
    inside: [Row; 5],
    /// Which edge is looked for.
    edge: usize,
    /// 1 if only the outer side can be seen, -1 if the mesh is mirrored too, and 0 if both sides can be seen.
    side: f32,
    corners: F,
}

impl Outline {
    pub fn new(view: &View) -> Self {
        let (w, h) = (view.width.max(1) as f32, view.height.max(1) as f32);
        // With these distances, the third row is how far ahead something is.
        let Projection([x, y, ahead, one]) = view.projection(0.0, 1.0);
        Self {
            size: [w, h],
            origin: view.camera.place.at,
            rows: [
                plus(one, x, 1.0).map(|v| v * w * 0.5),
                plus(one, y, -1.0).map(|v| v * h * 0.5),
                ahead,
                one,
            ],
            edges: [w, h, 0.0, 0.0],
        }
    }

    /// What is around everything, if anything was in the picture.
    pub fn rect(&self) -> Option<Rect> {
        let [left, top, right, bottom] = self.edges;
        let rect = Rect {
            left,
            top,
            right,
            bottom,
        };
        (left <= right && top <= bottom).then_some(rect)
    }

    /// Makes it large enough for a mesh with this matrix. `corners` gives those of a triangle of the tree.
    pub fn add(
        &mut self,
        tree: &Tree,
        world: &Matrix,
        both_sides: bool,
        corners: impl Fn(u32) -> [Vec3; 3],
    ) {
        let own = Matrix {
            at: world.at - self.origin,
            ..*world
        };
        let rows = self.rows.map(|r| {
            let way = |v: Vec3| r[0] * v.x + r[1] * v.y + r[2] * v.z;
            [way(own.x), way(own.y), way(own.z), at(r, own.at)]
        });
        let [x, y, ahead, one] = rows;
        let [w, h] = self.size;
        let inside = [
            ahead,
            x,
            y,
            plus(one.map(|v| v * w), x, -1.0),
            plus(one.map(|v| v * h), y, -1.0),
        ];
        let side = match (both_sides, own.determinant() < 0.0) {
            (true, _) => 0.0,
            (false, false) => 1.0,
            (false, true) => -1.0,
        };
        let mut adding = Adding {
            outline: self,
            rows,
            inside,
            edge: 0,
            side,
            corners,
        };
        // Each edge is found quickly by itself. What was found for one of them often is enough for the others.
        for edge in 0..4 {
            adding.edge = edge;
            tree.search(&mut adding);
        }
    }
}

impl<F: Fn(u32) -> [Vec3; 3]> Search for Adding<'_, F> {
    /// How far a box may reach beyond the edge.
    fn wants(&self, min: Vec3, max: Vec3) -> Option<f32> {
        let [x, y, _, one] = self.rows;
        let edge = self.outline.edges[self.edge];
        let beyond = match self.edge {
            0 => plus(one.map(|v| v * edge), x, -1.0),
            1 => plus(one.map(|v| v * edge), y, -1.0),
            2 => plus(x, one, -edge),
            _ => plus(y, one, -edge),
        };
        let far = most(beyond, min, max);
        let is_inside = |r: &Row| most(*r, min, max) >= 0.0;
        (far > 0.0 && self.inside.iter().all(is_inside)).then_some(far)
    }

    fn look(&mut self, triangle: u32) {
        let corners = (self.corners)(triangle);
        let points = corners.map(|p| self.rows.map(|r| at(r, p)));
        if self.side != 0.0 && !self.shows_front(&points) {
            return;
        }
        let outline = &mut *self.outline;
        let mut add = |[x, y, _, one]: [f32; 4]| {
            // Only what is at the eye itself has 0 here.
            if one > 0.0 {
                let (x, y) = (x / one, y / one);
                let [left, top, right, bottom] = outline.edges;
                let [w, h] = outline.size;
                outline.edges = [
                    left.min(x).max(0.0),
                    top.min(y).max(0.0),
                    right.max(x).min(w),
                    bottom.max(y).min(h),
                ];
            }
        };
        let inside = |p: &Vec3| self.inside.iter().all(|&r| at(r, *p) >= 0.0);
        if corners.iter().all(inside) {
            points.into_iter().for_each(add);
            return;
        }
        // Cuts off what isn't in the picture.
        let mut shape = corners.to_vec();
        for r in self.inside {
            let mut cut = Vec::with_capacity(shape.len() + 1);
            for (i, &p) in shape.iter().enumerate() {
                let q = shape[(i + 1) % shape.len()];
                let (a, b) = (at(r, p), at(r, q));
                if a >= 0.0 {
                    cut.push(p);
                }
                if (a >= 0.0) != (b >= 0.0) {
                    cut.push(p + (q - p) * (a / (a - b)));
                }
            }
            shape = cut;
        }
        for p in shape {
            add(self.rows.map(|r| at(r, p)));
        }
    }
}

impl<F> Adding<'_, F> {
    /// Whether the outer side of a triangle can be seen. In doubt it can, because painters round corners to 256ths of a pixel.
    fn shows_front(&self, points: &[[f32; 4]; 3]) -> bool {
        let points = points.map(|[x, y, _, one]| [x, y, one].map(f64::from));
        let [a, b, c] = points;
        // The volume that it has with the eye, whose sign is right for what is partly behind that too.
        let volume = a[0] * (b[1] * c[2] - b[2] * c[1])
            + a[1] * (b[2] * c[0] - b[0] * c[2])
            + a[2] * (b[0] * c[1] - b[1] * c[0]);
        let mut doubt = 0.0;
        if points.iter().all(|p| p[2] > 0.0) {
            let [a, b, c] = points.map(|[x, y, one]| [x / one, y / one]);
            let length = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).abs() + (p[1] - q[1]).abs();
            doubt = (length(a, b) + length(b, c) + length(c, a)) / 256.0;
        }
        volume * f64::from(self.side) < doubt * (a[2] * b[2] * c[2])
    }
}
