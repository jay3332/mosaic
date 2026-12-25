//! Borders whose sides look different, against the rule: a corner is divided along the line from the outer to the inner corner.

mod random_numbers {
    /// Xorshift.
    pub struct Random(pub u64);

    impl Random {
        pub fn below(&mut self, n: u32) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            let next = (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 32) as u32;
            ((u64::from(next) * u64::from(n)) >> 32) as u32
        }

        pub fn range(&mut self, low: f32, high: f32) -> f32 {
            low + (high - low) * self.below(1 << 16) as f32 / 65536.0
        }

        /// Often a whole number.
        pub fn number(&mut self, low: f32, high: f32) -> f32 {
            let v = self.range(low, high);
            if self.below(2) == 0 { v.round() } else { v }
        }
    }
}

use mosaic_paint::{
    Affine, Border, Color, LineStyle, Painter, Pixmap, Point, RRect, Rect, Renderer, Side,
};
use random_numbers::Random;

const W: usize = 64;
const H: usize = 48;
/// Points looked at in each direction of a pixel.
const FINE: usize = 12;

fn draw(r: &mut Renderer, m: &Affine, shape: &RRect, sides: &[Side; 4]) -> Vec<[f32; 4]> {
    let mut pixmap = Pixmap::new(W as u32, H as u32);
    let area = pixmap.bounds();
    let mut canvas = r.paint(&mut pixmap, area);
    canvas.transform(m);
    canvas.border_sides(shape, sides);
    drop(canvas);
    parts_of(&pixmap)
}

/// Red, green, blue and alpha of each pixel, premultiplied.
fn parts_of(pixmap: &Pixmap) -> Vec<[f32; 4]> {
    let pixels = pixmap.pixels().iter();
    pixels
        .map(|c| c.to_le_bytes().map(|v| f32::from(v) / 255.0))
        .collect()
}

fn is_inside(shape: &RRect, p: Point) -> bool {
    let r = &shape.rect;
    let corners = [
        (p.x - r.left, p.y - r.top),
        (r.right - p.x, p.y - r.top),
        (r.right - p.x, r.bottom - p.y),
        (p.x - r.left, r.bottom - p.y),
    ];
    corners.iter().zip(shape.radii).all(|(&(x, y), radii)| {
        let is_in_corner = x < radii.x && y < radii.y;
        let (dx, dy) = (1.0 - x / radii.x, 1.0 - y / radii.y);
        x >= 0.0 && y >= 0.0 && !(is_in_corner && dx * dx + dy * dy > 1.0)
    })
}

/// Whether a point of the border belongs to a side: at both ends it is nearer to it than the line through the corner.
fn belongs(shape: &RRect, widths: [f32; 4], side: usize, p: Point) -> bool {
    let r = &shape.rect;
    let deep = [p.y - r.top, r.right - p.x, r.bottom - p.y, p.x - r.left];
    let (before, after) = ((side + 3) % 4, (side + 1) % 4);
    // The corners before and after a side have its number and the next one.
    let corner = shape.radii[if deep[before] < deep[after] {
        side
    } else {
        after
    }];
    let curve = if side.is_multiple_of(2) {
        corner.y
    } else {
        corner.x
    };
    deep[side] <= curve.max(widths[side])
        && [before, after]
            .iter()
            .all(|&other| deep[side] * widths[other] <= deep[other] * widths[side])
}

/// The part of each pixel that a side covers. `None` if the rule doesn't say what belongs to which side.
fn parts(m: &Affine, shape: &RRect, widths: [f32; 4]) -> Option<Vec<[f32; 4]>> {
    let [top, right, bottom, left] = widths;
    let inner = shape.inset(top, right, bottom, left);
    let back = m.invert()?;
    let mut all = vec![[0.0; 4]; W * H];
    for (i, sums) in all.iter_mut().enumerate() {
        for n in 0..FINE * FINE {
            let at = |n: usize| (n as f32 + 0.5) / FINE as f32;
            let p = back.apply(Point::new(
                (i % W) as f32 + at(n % FINE),
                (i / W) as f32 + at(n / FINE),
            ));
            if !is_inside(shape, p) || is_inside(&inner, p) {
                continue;
            }
            let mut of = (0..4).filter(|&s| widths[s] > 0.0 && belongs(shape, widths, s, p));
            sums[of.next()?] += 1.0 / (FINE * FINE) as f32;
            if of.next().is_some_and(|_| widths.iter().all(|w| *w > 0.5)) {
                return None;
            }
        }
    }
    Some(all)
}

#[test]
fn each_side_ends_at_the_lines_through_its_corners() {
    let mut random = Random(5);
    let mut r = Renderer::new();
    let mut compared = 0;
    for round in 0..300 {
        let (w, h) = (random.number(12.0, 56.0), random.number(12.0, 40.0));
        let rect = Rect::new(random.number(2.0, 6.0), random.number(2.0, 6.0), w, h);
        let most = w.min(h) * 0.5;
        let shape = match random.below(3) {
            0 => rect.into(),
            1 => RRect::uniform(rect, random.number(1.0, most)),
            _ => RRect::new(rect, std::array::from_fn(|_| random.number(0.0, most))),
        };
        let widths: [f32; 4] = std::array::from_fn(|_| match random.below(4) {
            0 => 0.0,
            1 => 1.0,
            _ => random.number(1.0, most * 0.7),
        });
        let m = match random.below(3) {
            0 => Affine::rotate(random.range(-180.0, 180.0)).around(rect.center()),
            _ => Affine::IDENTITY,
        };
        let Some(mut expected) = parts(&m, &shape, widths) else {
            continue;
        };
        // How much of a pixel the whole border covers isn't the question here, only how that is divided.
        let one_color = widths.map(|width| Side {
            width,
            style: LineStyle::Solid,
            color: Color::WHITE,
        });
        let whole = draw(&mut r, &m, &shape, &one_color);
        for (parts, whole) in expected.iter_mut().zip(&whole) {
            let sum: f32 = parts.iter().sum();
            *parts = parts.map(|v| if sum > 0.0 { v / sum * whole[3] } else { 0.0 });
        }
        compared += 1;
        let what = || format!("round {round}: {shape:?} {widths:?} {m:?}");
        // One side alone. The others are there, but can't be seen.
        for side in 0..4 {
            let sides = std::array::from_fn(|i| Side {
                width: widths[i],
                style: LineStyle::Solid,
                color: if i == side {
                    Color::WHITE
                } else {
                    Color::CLEAR
                },
            });
            let is = draw(&mut r, &m, &shape, &sides);
            let mut off = 0;
            for (i, (is, expected)) in is.iter().zip(&expected).enumerate() {
                let by = (is[3] - expected[side]).abs();
                off += u32::from(by > 0.26);
                let at = (i % W, i / W);
                assert!(by < 0.45, "{by} at {at:?}, side {side}, {}", what());
            }
            // Where the line through a corner meets an edge, the parts of a pixel are multiplied, which is wrong by a quarter at most.
            assert!(off <= 6, "{off} pixels, side {side}, {}", what());
        }
        // All of them in colors that hide each other: no gaps between them, and each has its color.
        let colors = [0xff00_00ff, 0x00ff_00ff, 0x0000_ffff, 0xff00_00ff].map(Color::hex);
        let sides = std::array::from_fn(|i| Side {
            width: widths[i],
            style: LineStyle::Solid,
            color: colors[i],
        });
        let mut thin = 0;
        for (i, (is, expected)) in draw(&mut r, &m, &shape, &sides)
            .iter()
            .zip(&expected)
            .enumerate()
        {
            let [top, right, bottom, left] = *expected;
            let sum: f32 = expected.iter().sum();
            let at = (i % W, i / W);
            if sum > 0.999 {
                // Only at an inner corner, one side can't know that the other covers the rest of a pixel.
                thin += u32::from(is[3] < 0.98);
                assert!(is[3] > 0.7, "{} at {at:?}, {}", is[3], what());
            }
            for (is, expected) in is.iter().zip([top + left, right, bottom]) {
                assert!(
                    (is - expected).abs() < 0.45,
                    "{is} and {expected} at {at:?}, {}",
                    what()
                );
            }
        }
        assert!(thin <= 8, "{thin} pixels, {}", what());
    }
    assert!(compared > 200, "only {compared}");
}

#[test]
fn sides_that_look_alike_are_one_border() {
    let mut r = Renderer::new();
    let shape = RRect::uniform(Rect::new(3.0, 3.0, 50.0, 40.0), 9.0);
    let widths = [2.0, 0.0, 6.0, 3.0];
    let color = Color::hex(0x3366_9980);
    for style in [LineStyle::Solid, LineStyle::Dashed, LineStyle::Dotted] {
        let mut sides = widths.map(|width| Side {
            width,
            style,
            color,
        });
        // What isn't there has no say.
        sides[1].color = Color::BLACK;
        let is = draw(&mut r, &Affine::IDENTITY, &shape, &sides);
        let mut pixmap = Pixmap::new(W as u32, H as u32);
        let area = pixmap.bounds();
        let mut canvas = r.paint(&mut pixmap, area);
        canvas.border(&shape, &Border { widths, style }, &color.into());
        drop(canvas);
        assert!(is == parts_of(&pixmap), "{style:?}");
    }
}

#[test]
fn dashes_belong_to_their_side() {
    // A dashed side meets a continuous one: nothing of it is on the other side of the line, and the corner has no hole.
    let mut r = Renderer::new();
    let shape = RRect::from(Rect::new(4.0, 4.0, 48.0, 36.0));
    let side = |style, color| Side {
        width: 8.0,
        style,
        color,
    };
    let (red, green) = (Color::hex(0xff00_00ff), Color::hex(0x00ff_00ff));
    let sides = [
        side(LineStyle::Dashed, red),
        side(LineStyle::Solid, green),
        side(LineStyle::Solid, green),
        side(LineStyle::Solid, green),
    ];
    let is = draw(&mut r, &Affine::IDENTITY, &shape, &sides);
    let at = |x: usize, y: usize| is[y * W + x];
    assert_eq!(at(7, 4), [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(at(4, 7), [0.0, 1.0, 0.0, 1.0]);
    assert_eq!(at(48, 4), [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(at(51, 8), [0.0, 1.0, 0.0, 1.0]);
    let gaps = (12..44).filter(|&x| at(x, 8)[3] == 0.0).count();
    assert!((8..24).contains(&gaps), "{gaps}");
}

/// A border that is moved by whole pixels, for example in a list that scrolls, keeps its dashes. Some of them end exactly between two pixels,
/// also in long borders and in views with a `scale`.
#[test]
fn dashes_move_with_their_border() {
    let mut r = Renderer::new();
    let mut top = |x: u16, scale: f32, style, width: u16, length: u16| {
        let [x, width, length] = [x, width, length].map(f32::from);
        // Larger ones need some at their sides.
        let room = match scale == 1.0 {
            true => 1.0,
            false => (length * 0.1).ceil() + 1.0,
        };
        let mut pixmap = Pixmap::new((length + 2.0 * room) as u32 + 64, 4);
        let area = pixmap.bounds();
        let shape = RRect::from(Rect::new(room + x, 2.0, length, 24.0));
        let mut canvas = r.paint(&mut pixmap, area);
        canvas.transform(&Affine::scale(scale, scale).around(shape.rect.center()));
        let widths = [width; 4];
        canvas.border(&shape, &Border { widths, style }, &Color::BLACK.into());
        drop(canvas);
        let across = pixmap.width() as usize;
        let rows = pixmap.pixels().chunks_exact(across);
        let moved = rows.flat_map(|row| &row[x as usize..across - 64 + x as usize]);
        moved.map(|c| c.to_le_bytes()[3]).collect::<Vec<u8>>()
    };
    // Its own ends can be between two pixels, where the smallest difference may be another shade.
    let is_same = |a: &[u8], b: &[u8]| a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= 4);
    let mut wrong = Vec::new();
    for (scale, lengths) in [
        (1.0, 10..400),
        (1.0, 2_190..2_210),
        (0.9, 20..120),
        (1.1, 20..120),
        (1.2, 20..120),
    ] {
        for style in [LineStyle::Dashed, LineStyle::Dotted] {
            for width in 1..=4 {
                for length in lengths.clone() {
                    let right = top(0, scale, style, width, length);
                    let mut others = [1, 10, 37, 64]
                        .map(|x| top(x, scale, style, width, length))
                        .into_iter();
                    if others.any(|is| !is_same(&is, &right)) {
                        wrong.push((scale, style, width, length));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} change: {wrong:?}", wrong.len());
}

/// However far down they are, dots of a side go up to its end: the ends of the line that they are on are rounded there.
#[test]
fn no_dot_is_lost_far_away() {
    let mut r = Renderer::new();
    // The ink of one border in each row of pixels, with this much above it.
    let mut rows = |above: u16, width: u16, height: u16| {
        let [top, width, high] = [above, width, height].map(f32::from);
        let mut pixmap = Pixmap::new(64, u32::from(above) + u32::from(height));
        let area = pixmap.bounds();
        let shape = RRect::from(Rect::new(0.0, top, 64.0, high));
        let border = Border {
            widths: [width; 4],
            style: LineStyle::Dotted,
        };
        let mut canvas = r.paint(&mut pixmap, area);
        canvas.border(&shape, &border, &Color::BLACK.into());
        drop(canvas);
        let (rows, _) = pixmap.pixels().as_chunks::<64>();
        let rows = rows.iter().skip(usize::from(above));
        let ink =
            |row: &[u32; 64]| -> u32 { row.iter().map(|c| u32::from(c.to_le_bytes()[3])).sum() };
        rows.map(ink).collect::<Vec<u32>>()
    };
    let mut lost = Vec::new();
    for width in 4..=8 {
        for height in 20..90 {
            let near = rows(0, width, height);
            for above in [1_043, 4_099, 16_387] {
                // A dot is about 200 of 255 in each of its rows, and moved by rounding only a little.
                let far = rows(above, width, height);
                if near.iter().zip(&far).any(|(a, b)| a.abs_diff(*b) > 255) {
                    lost.push((width, height, above));
                }
            }
        }
    }
    assert!(lost.is_empty(), "{} lose dots: {lost:?}", lost.len());
}
