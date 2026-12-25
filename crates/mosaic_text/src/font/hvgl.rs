//! Shapes of glyphs from the table `hvgl`. Since macOS 26 the font for Chinese has no other ones.
//!
//! A glyph is a tree of parts: strokes, and characters made of them. Every part has axes of its own, and a part that is
//! made of others says where they are, how far they are turned and what their axes are set to, for all of the tree below
//! it. The description is in Apple's TrueType Reference Manual.

use super::FontData;
use read_fonts::model::glyph::outline::PathSink;
use std::ops::Range;

/// The table in the data of a font file, and where the font is on its axes, each from -1 to 1.
pub(super) struct Hvgl {
    pub data: FontData,
    pub table: Range<usize>,
    pub coords: Box<[f32]>,
}

/// Parts that a glyph can have. Real ones have less than a hundred; damaged ones could refer to each other forever.
const MOST: u32 = 4096;
/// Numbers that are read for the outlines of all parts together. Real glyphs need some thousands.
const MOST_NUMBERS: usize = 1 << 22;
const DEEPEST: u32 = 32;

/// Little-endian, unlike the rest of the file.
#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn get<const N: usize>(self, at: usize) -> Option<[u8; N]> {
        self.0.get(at..)?.first_chunk().copied()
    }
    fn from(self, at: usize) -> Option<Self> {
        self.0.get(at..).map(Self)
    }
    fn u16(self, n: usize) -> Option<usize> {
        self.get(n * 2).map(u16::from_le_bytes).map(usize::from)
    }
    fn u32(self, n: usize) -> Option<u32> {
        self.get(n * 4).map(u32::from_le_bytes)
    }
    fn f32(self, n: usize) -> Option<f32> {
        self.get(n * 4).map(f32::from_le_bytes)
    }
    fn f64(self, n: usize) -> Option<f64> {
        self.get(n * 8).map(f64::from_le_bytes)
    }
}

/// How a part is placed in the one around it: turned first, then moved.
#[derive(Clone, Copy, Default)]
struct Pose {
    turn: f32,
    x: f32,
    y: f32,
}

impl Pose {
    /// Turns and then moves what is already placed.
    fn then(&mut self, turn: f32, x: f32, y: f32) {
        if turn != 0.0 {
            let (s, c) = turn.sin_cos();
            (self.x, self.y) = (c * self.x - s * self.y, s * self.x + c * self.y);
            self.turn += turn;
        }
        self.x += x;
        self.y += y;
    }
}

/// Places a part in the glyph: `x' = c*x - s*y + dx`, `y' = s*x + c*y + dy`.
#[derive(Clone, Copy)]
struct Place {
    c: f32,
    s: f32,
    dx: f32,
    dy: f32,
}

impl Place {
    fn at(self, x: f32, y: f32) -> (f32, f32) {
        (
            self.c * x - self.s * y + self.dx,
            self.s * x + self.c * y + self.dy,
        )
    }
    fn then(self, inner: Pose) -> Self {
        let (s, c) = inner.turn.sin_cos();
        let (dx, dy) = self.at(inner.x, inner.y);
        Self {
            c: self.c * c - self.s * s,
            s: self.s * c + self.c * s,
            dx,
            dy,
        }
    }
}

impl Hvgl {
    /// Draws a glyph in font units, with y going up. Stops at damage.
    pub fn draw(&self, glyph: u32, sink: &mut impl PathSink) -> Option<()> {
        let table = Bytes(self.data.0.as_ref().get(self.table.clone())?);
        if table.u16(0)? != 3 || glyph >= table.u32(4)? {
            return None;
        }
        let index = table.from(table.u32(3)? as usize)?;
        let mut tree = Tree {
            index,
            count: table.u32(2)?,
            left: MOST,
            numbers: MOST_NUMBERS,
            sink,
        };
        let part = tree.part(glyph)?;
        let (axes, parts) = match part.u16(0)? & 1 {
            0 => (part.u16(1)?, 0),
            _ => (part.u16(4)?, part.u16(3)?),
        };
        let mut axes = vec![0.0; axes];
        for (axis, coord) in axes.iter_mut().zip(&self.coords) {
            *axis = *coord;
        }
        let place = Place {
            c: 1.0,
            s: 0.0,
            dx: 0.0,
            dy: 0.0,
        };
        tree.draw(part, &mut axes, &mut vec![Pose::default(); parts], place, 0)
    }
}

struct Tree<'a, S> {
    index: Bytes<'a>,
    /// Number of parts in the table.
    count: u32,
    left: u32,
    numbers: usize,
    sink: &'a mut S,
}

/// The columns of a matrix that count, and how much: there are two for each axis, for values below and above 0.
fn columns(axes: &[f32]) -> impl Iterator<Item = (usize, f32)> {
    (axes.iter().enumerate())
        .filter(|(_, value)| **value != 0.0)
        .map(|(n, value)| (n * 2 + usize::from(*value > 0.0), value.abs().min(1.0)))
}

impl<'a, S: PathSink> Tree<'a, S> {
    fn part(&mut self, n: u32) -> Option<Bytes<'a>> {
        self.left = self.left.checked_sub(1)?;
        if n >= self.count {
            return None;
        }
        self.index.from(self.index.u32(n as usize)? as usize)
    }

    /// `axes` and `poses` are those of the part and of all below it, except that a part has no pose of its own here.
    fn draw(
        &mut self,
        part: Bytes<'_>,
        axes: &mut [f32],
        poses: &mut [Pose],
        place: Place,
        depth: u32,
    ) -> Option<()> {
        let own = part.u16(1)?;
        let (own, axes) = axes.split_at_mut_checked(own)?;
        if part.u16(0)? & 1 == 0 {
            return self.shape(part, own, place);
        }
        if depth > DEEPEST {
            return None;
        }
        adjust(part, own, axes, poses)?;
        let children = part.from(part.u16(12)? * 4)?;
        for n in 0..part.u16(2)? {
            let child = children.from(n * 8)?;
            let (number, pose, first) = (child.u32(0)?, child.u16(2)?, child.u16(3)?);
            let place = place.then(*poses.get(pose)?);
            let (axes, poses) = (axes.get_mut(first..)?, poses.get_mut(pose + 1..)?);
            let part = self.part(number)?;
            self.draw(part, axes, poses, place, depth + 1)?;
        }
        Some(())
    }

    fn shape(&mut self, part: Bytes<'_>, axes: &[f32], place: Place) -> Option<()> {
        let (paths, segments) = (part.u16(2)?, part.u16(3)?);
        let sizes = part.from(8)?;
        let kinds = sizes.from(paths * 2)?;
        let numbers = part.from((8 + paths * 2 + segments).next_multiple_of(8))?;
        let columns: Vec<(usize, f32)> = columns(axes).collect();
        let count = segments * 4 * (1 + columns.len());
        self.numbers = self.numbers.checked_sub(count)?;
        // The point on the curve and the one after it that is not, for each segment.
        let mut points: Vec<[f32; 4]> = Vec::with_capacity(segments);
        for n in 0..segments {
            let mut point = [0.0; 4];
            for (k, value) in point.iter_mut().enumerate() {
                let row = n * 4 + k;
                *value = numbers.f64(row)? as f32;
                for (column, scale) in &columns {
                    let delta = numbers.f64((1 + column) * segments * 4 + row)?;
                    *value += delta as f32 * scale;
                }
            }
            points.push(point);
        }
        let mut first = 0;
        for n in 0..paths {
            let size = sizes.u16(n)?;
            let path = points.get_mut(first..first + size)?;
            let kinds = kinds.0.get(first..first + size)?;
            first += size;
            if size >= 3 {
                resolve(path, kinds);
                self.path(path, place);
            }
        }
        Some(())
    }

    fn path(&mut self, path: &[[f32; 4]], place: Place) {
        let (x, y) = place.at(path[0][0], path[0][1]);
        self.sink.move_to(x, y);
        for (n, segment) in path.iter().enumerate() {
            let next = path[(n + 1) % path.len()];
            let (cx, cy) = place.at(segment[2], segment[3]);
            let (x, y) = place.at(next[0], next[1]);
            self.sink.quad_to(cx, cy, x, y);
        }
        self.sink.close();
    }
}

/// Finds the points on the curve that follow from those around them.
fn resolve(path: &mut [[f32; 4]], kinds: &[u8]) {
    let count = path.len();
    for (n, kind) in kinds.iter().enumerate() {
        let before = path[(n + count - 1) % count];
        let (from, to) = ((before[2], before[3]), (path[n][2], path[n][3]));
        match kind {
            // The first number says how far along the line between the control points it is.
            0 => {
                let t = path[n][0].clamp(0.0, 1.0);
                path[n][0] = from.0 + (to.0 - from.0) * t;
                path[n][1] = from.1 + (to.1 - from.1) * t;
            }
            2 => project(&mut path[n], from, to),
            3 => {
                let next = (n + 1) % count;
                let to = (path[next][2], path[next][3]);
                project(&mut path[n], from, to);
                project(&mut path[next], from, to);
            }
            // A corner, or a point that the one before it has dealt with.
            _ => {}
        }
    }
}

/// Moves a point to the nearest place on the line between two others.
fn project(point: &mut [f32; 4], from: (f32, f32), to: (f32, f32)) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx * dx + dy * dy;
    if length > 0.0 {
        let t = ((point[0] - from.0) * dx + (point[1] - from.1) * dy) / length;
        let t = t.clamp(0.0, 1.0);
        (point[0], point[1]) = (from.0 + dx * t, from.1 + dy * t);
    }
}

/// How far something has moved that is part of the way through a turn and a move. The two together are a turn around
/// some point, so it goes there along a circle.
fn part_way(turn: f32, x: f32, y: f32, scale: f32) -> (f32, f32) {
    let cot = (turn / 2.0).tan().recip();
    if turn == 0.0 || (x, y) == (0.0, 0.0) || !cot.is_finite() {
        return (x * scale, y * scale);
    }
    let (center_x, center_y) = ((x - y * cot) / 2.0, (y + x * cot) / 2.0);
    let (s, c) = (turn * scale).sin_cos();
    (
        center_x - (c * center_x - s * center_y),
        center_y - (s * center_x + c * center_y),
    )
}

/// Adds what a part says about those below it.
fn adjust(part: Bytes<'_>, own: &[f32], axes: &mut [f32], poses: &mut [Pose]) -> Option<()> {
    let [masters, extremes] = [part.u16(6)?, part.u16(7)?];
    let section = |n: usize| part.from(part.u16(n)? * 4);

    let starts = section(13)?;
    let rows = starts.from((own.len() * 2 + 1) * 2)?;
    let (master, extreme) = (section(14)?, section(15)?);
    for n in 0..masters {
        *axes.get_mut(rows.u16(n)?)? += master.f32(n)?;
    }
    for (column, scale) in columns(own) {
        for n in starts.u16(column)?..starts.u16(column + 1)?.min(extremes) {
            *axes.get_mut(rows.u16(masters + n)?)? += extreme.f32(n)? * scale;
        }
    }

    // The manual doesn't say in which order moves and turns come. This one is that of Core Text: first what parts further
    // up have said, then what the axes add, the last one first, and then what is always there.
    let moves = section(16)?;
    let [always, by_axis] = [part.u16(8)?, part.u16(10)?];
    let move_cells = moves.from((always + by_axis) * 8)?;
    let move_rows = move_cells.from(by_axis * 4)?;
    let mut n_moves = by_axis;
    let turns = section(17)?;
    let [turned, turned_by_axis] = [part.u16(9)?, part.u16(11)?];
    let turn_cells = turns.from((turned + turned_by_axis) * 4)?;
    let turn_rows = turn_cells.from(turned_by_axis * 4)?;
    let mut n_turns = turned_by_axis;

    // Both are sorted by row and column.
    let last = |cells: Bytes<'_>, n: usize| {
        let n = n.checked_sub(1)?;
        Some((cells.u16(n * 2)?, cells.u16(n * 2 + 1)?))
    };
    loop {
        let (a, b) = (last(move_cells, n_moves), last(turn_cells, n_turns));
        let Some(cell) = a.max(b) else { break };
        let (mut x, mut y, mut turn) = (0.0, 0.0, 0.0);
        if a == Some(cell) {
            n_moves -= 1;
            let n = (always + n_moves) * 2;
            (x, y) = (moves.f32(n)?, moves.f32(n + 1)?);
        }
        if b == Some(cell) {
            n_turns -= 1;
            turn = turns.f32(turned + n_turns)?;
        }
        let (row, column) = cell;
        let value = own.get(column / 2).copied().unwrap_or(0.0);
        if value == 0.0 || (value > 0.0) != (column % 2 == 1) {
            continue;
        }
        let scale = value.abs().min(1.0);
        let (x, y) = part_way(turn, x, y, scale);
        poses.get_mut(row)?.then(turn * scale, x, y);
    }
    for n in 0..turned {
        poses
            .get_mut(turn_rows.u16(n)?)?
            .then(turns.f32(n)?, 0.0, 0.0);
    }
    for n in 0..always {
        let (x, y) = (moves.f32(n * 2)?, moves.f32(n * 2 + 1)?);
        poses.get_mut(move_rows.u16(n)?)?.then(0.0, x, y);
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square of 100 units that an axis makes up to 50 wider, and a glyph of two of them: one with that axis at its
    /// end, and one that is moved by 300 and turned by a quarter.
    fn table() -> Vec<u8> {
        let shorts = |all: &[u16]| {
            all.iter()
                .flat_map(|n| n.to_le_bytes())
                .collect::<Vec<u8>>()
        };
        let floats = |all: &[f32]| {
            all.iter()
                .flat_map(|n| n.to_le_bytes())
                .collect::<Vec<u8>>()
        };

        // Four corners in one path. The other points are halfway between them, so all lines are straight.
        let mut square = shorts(&[0, 1, 1, 4, 4]);
        square.extend([1; 4]);
        square.resize(16, 0);
        let corners = [
            [0.0, 0.0, 50.0, 0.0],
            [100.0, 0.0, 100.0, 50.0],
            [100.0, 100.0, 50.0, 100.0],
            [0.0, 100.0, 0.0, 50.0],
        ];
        let wider = [
            [0.0, 0.0, 25.0, 0.0],
            [50.0, 0.0, 50.0, 0.0],
            [50.0, 0.0, 25.0, 0.0],
            [0.0, 0.0, 0.0, 0.0],
        ];
        for matrix in [corners, [[0.0; 4]; 4], wider] {
            square.extend(matrix.iter().flatten().flat_map(|n: &f64| n.to_le_bytes()));
        }

        // Where its sections are, in units of 4 bytes.
        let mut pair = shorts(&[1, 0, 2, 2, 2, 0, 1, 0, 1, 1, 0, 0, 9, 13, 14, 15, 15, 18]);
        // The glyph with the number 0, its place, and its first axis.
        pair.extend(shorts(&[0, 0, 0, 0, 0, 0, 1, 1]));
        pair.extend(shorts(&[0, 0]));
        pair.extend(floats(&[1.0]));
        pair.extend(floats(&[300.0, 0.0]));
        pair.extend(shorts(&[1, 0]));
        pair.extend(floats(&[std::f32::consts::FRAC_PI_2]));
        pair.extend(shorts(&[1, 0]));

        let mut out = shorts(&[3, 1, 0, 0]);
        // The offsets of the two glyphs, at 24, count from there.
        for n in [2, 24, 2, 0, 8, 8 + square.len() as u32] {
            out.extend(n.to_le_bytes());
        }
        out.extend(square);
        out.extend(pair);
        out
    }

    #[derive(Default)]
    struct Points(Vec<(f32, f32)>);

    impl PathSink for Points {
        fn move_to(&mut self, x: f32, y: f32) {
            self.0.push((x.round(), y.round()));
        }
        fn line_to(&mut self, _: f32, _: f32) {}
        fn quad_to(&mut self, _: f32, _: f32, x: f32, y: f32) {
            self.0.push((x.round(), y.round()));
        }
        fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
        fn close(&mut self) {}
    }

    fn draw(data: Vec<u8>, glyph: u32, coords: &[f32]) -> Vec<(f32, f32)> {
        let table = 0..data.len();
        let font = Hvgl {
            data: FontData::from(data),
            table,
            coords: coords.into(),
        };
        let mut out = Points::default();
        font.draw(glyph, &mut out);
        out.0
    }

    #[test]
    fn parts() {
        let square = |w: f32| [(0.0, 0.0), (w, 0.0), (w, 100.0), (0.0, 100.0), (0.0, 0.0)];
        assert_eq!(draw(table(), 0, &[0.0]), square(100.0));
        assert_eq!(draw(table(), 0, &[0.5]), square(125.0));
        // Nothing is said about values below 0.
        assert_eq!(draw(table(), 0, &[-1.0]), square(100.0));
        let mut both = square(150.0).to_vec();
        both.extend(square(100.0).map(|(x, y)| (300.0 - y, x)));
        assert_eq!(draw(table(), 1, &[]), both);
        assert_eq!(draw(table(), 2, &[]), []);
    }

    #[test]
    fn moves_and_turns() {
        // What axes add is turned like everything else that is already there.
        let mut pose = Pose::default();
        pose.then(0.0, 10.0, 0.0);
        pose.then(std::f32::consts::PI, 0.0, 0.0);
        pose.then(0.0, 100.0, 5.0);
        assert!((pose.x - 90.0).abs() < 0.001 && (pose.y - 5.0).abs() < 0.001);

        // Half a turn that ends 20 to the right goes around the point 10 to the right, so it is above or below of it
        // when it is halfway there.
        let half = std::f32::consts::PI;
        let (x, y) = part_way(half, 20.0, 0.0, 1.0);
        assert!((x - 20.0).abs() < 0.001 && y.abs() < 0.001);
        let (x, y) = part_way(half, 20.0, 0.0, 0.5);
        assert!((x - 10.0).abs() < 0.001 && (y + 10.0).abs() < 0.001);
        assert_eq!(part_way(0.0, 20.0, 6.0, 0.5), (10.0, 3.0));

        // A point never leaves the line that it is moved to.
        let mut point = [12.0, 3.0, 0.0, 0.0];
        project(&mut point, (0.0, 0.0), (10.0, 0.0));
        assert_eq!(point[..2], [10.0, 0.0]);
    }

    #[test]
    fn damage() {
        let whole = table();
        for glyph in 0..2 {
            for len in 0..whole.len() {
                draw(whole[..len].to_vec(), glyph, &[1.0]);
            }
            for at in 0..whole.len() {
                for value in [0, 1, 2, 0x7F, 0xFF] {
                    let mut data = whole.clone();
                    data[at] = value;
                    draw(data, glyph, &[1.0]);
                }
            }
        }
    }
}
