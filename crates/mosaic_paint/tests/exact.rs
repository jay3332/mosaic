//! Compares random shapes with a slow renderer that computes exact areas and integrals.
//!
//! What is allowed here is what README.md promises. `MOSAIC_RANDOM=10000` takes that many of everything, and
//! `--nocapture` shows how far they are off.

mod reference;

use mosaic_paint::{
    Affine, Border, Cap, Color, FillRule, Gradient, GradientShape, Image, Join, LineStyle, Painter,
    Path, Pixmap, Point, RRect, Rect, Renderer, Shadow, Stop, Stroke,
};
use reference::area::areas;
use reference::blurred::{blurred, gaussian};
use reference::shapes::{Figure, Segment, rrect};
use reference::stroke::{same_way, stroke};
use reference::{Outline, transform};

const WIDTH: u32 = 64;
const HEIGHT: u32 = 48;
const W: usize = WIDTH as usize;
const H: usize = HEIGHT as usize;
const CENTER: Point = Point::new(32.0, 24.0);

/// Xorshift.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 32) as u32
    }

    fn below(&mut self, n: u32) -> u32 {
        ((u64::from(self.next()) * u64::from(n)) >> 32) as u32
    }

    fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len() as u32) as usize]
    }

    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * (self.next() >> 8) as f32 / 16_777_216.0
    }

    /// Often a whole number, or a quarter of one.
    fn number(&mut self, low: f32, high: f32) -> f32 {
        let v = self.range(low, high);
        match self.below(4) {
            0 => v.round(),
            1 => (v * 4.0).round() * 0.25,
            _ => v,
        }
    }

    fn point(&mut self) -> Point {
        Point::new(self.number(-10.0, 74.0), self.number(-10.0, 58.0))
    }

    fn radius(&mut self, size: f32) -> f32 {
        match self.below(5) {
            0 => 0.0,
            1 => self.range(0.0, 1.5),
            2 => self.number(0.0, 6.0),
            3 => self.range(0.0, size),
            _ => size * 0.5,
        }
    }

    fn rect(&mut self) -> Rect {
        let (w, h) = match self.below(4) {
            0 => (self.range(0.05, 4.0), self.range(0.05, 4.0)),
            1 => (self.number(0.5, 80.0), self.range(0.1, 5.0)),
            _ => (self.number(1.0, 80.0), self.number(1.0, 60.0)),
        };
        Rect::new(self.number(-10.0, 50.0), self.number(-10.0, 40.0), w, h)
    }

    fn rrect(&mut self) -> RRect {
        let rect = self.rect();
        let (w, h) = (rect.width(), rect.height());
        match self.below(6) {
            0 => rect.into(),
            1 | 2 => RRect::uniform(rect, self.radius(w.min(h))),
            3 => RRect::new(rect, std::array::from_fn(|_| self.radius(w.max(h)))),
            4 => RRect::with_radii(rect, self.radii(w, h)),
            // Usually without enough room for all corners.
            _ => RRect {
                rect,
                radii: self.radii(w, h),
            },
        }
    }

    fn radii(&mut self, w: f32, h: f32) -> [Point; 4] {
        std::array::from_fn(|_| Point::new(self.radius(w), self.radius(h)))
    }

    fn transform(&mut self) -> Affine {
        match self.below(8) {
            0..=2 => Affine::IDENTITY,
            3 => Affine::translate(self.range(-3.0, 3.0), self.range(-3.0, 3.0)),
            4 => Affine::scale(self.range(0.2, 3.0), self.range(0.2, 3.0)).around(CENTER),
            5 => Affine::rotate(self.range(-180.0, 180.0)).around(CENTER),
            6 => Affine::rotate(self.below(8) as f32 * 45.0).around(CENTER),
            _ => {
                let [a, b, c, d] = std::array::from_fn(|_| self.range(-1.5, 1.5));
                Affine::new(a, b, c, d, 0.0, 0.0).around(CENTER)
            }
        }
    }

    fn figure(&mut self, curves: bool) -> Figure {
        let start = self.point();
        let segments = (0..1 + self.below(5))
            .map(|_| match self.below(3) {
                1 if curves => Segment::Quad(self.point(), self.point()),
                2 if curves => Segment::Cubic(self.point(), self.point(), self.point()),
                _ => Segment::Line(self.point()),
            })
            .collect();
        Figure {
            start,
            segments,
            closed: self.below(2) == 0,
        }
    }

    fn color(&mut self) -> Color {
        let a = if self.below(2) == 0 {
            255
        } else {
            self.next() as u8
        };
        Color::rgba(self.next() as u8, self.next() as u8, self.next() as u8, a)
    }
}

/// The largest difference from what is right, in levels of 255.
struct Differences {
    name: &'static str,
    /// The most that is allowed.
    limit: f64,
    worst: f64,
    /// How many pixels are more than half a level off, and more than five.
    off: [u32; 2],
}

impl Differences {
    fn new(name: &'static str, limit: f64) -> Self {
        Self {
            name,
            limit,
            worst: 0.0,
            off: [0; 2],
        }
    }

    /// Compares values up to 255 with parts of 1, of which there are both the smallest and the largest that is right.
    fn between(&mut self, is: &[f64], low: &[f64], high: &[f64], what: impl Fn() -> String) {
        for i in 0..is.len() {
            let off = (low[i] * 255.0 - is[i]).max(is[i] - high[i] * 255.0);
            self.off[0] += u32::from(off > 0.501);
            self.off[1] += u32::from(off > 5.0);
            self.worst = self.worst.max(off);
            if off > self.limit {
                self.fail(i, is, [low, high], &what());
            }
        }
    }

    /// Shows what is around a pixel that isn't right.
    fn fail(&self, i: usize, is: &[f64], ranges: [&[f64]; 2], what: &str) -> ! {
        let (x, y) = (i % W, i / W);
        let mut out = String::new();
        for y in y.saturating_sub(3)..y + 4 {
            for x in x.saturating_sub(3)..(x + 4).min(W) {
                let i = y * W + x;
                if let (Some(is), Some(low), Some(high)) =
                    (is.get(i), ranges[0].get(i), ranges[1].get(i))
                {
                    out += &format!("{is:5} /{:6.1} -{:6.1}", low * 255.0, high * 255.0);
                }
            }
            out += "\n";
        }
        panic!("{} at {x} {y}: {what}\n{out}", self.name);
    }

    fn add(&mut self, is: &[f64], right: &[f64], what: impl Fn() -> String) {
        self.between(is, right, right, what);
    }
}

impl Drop for Differences {
    fn drop(&mut self) {
        let [some, many] = self.off;
        println!(
            "{}: at most {:.2}; {some} pixels aren't rounded, {many} are off by more than 5",
            self.name, self.worst
        );
    }
}

/// The coverage of something, in levels of 255.
fn alpha(renderer: &mut Renderer, draw: impl FnOnce(&mut dyn Painter)) -> Vec<f64> {
    let mut pixmap = Pixmap::new(WIDTH, HEIGHT);
    let all = pixmap.bounds();
    draw(&mut renderer.paint(&mut pixmap, all));
    pixmap.pixels().iter().map(|p| f64::from(p >> 24)).collect()
}

fn count(usual: u32) -> u32 {
    std::env::var("MOSAIC_RANDOM").map_or(usual, |n| n.parse().expect("a number"))
}

fn inside(m: &Affine, outlines: &[Outline], rule: FillRule) -> Vec<f64> {
    areas(&transform(m, outlines), rule, W, H).inside
}

fn area_of(m: &Affine, shape: &RRect) -> Vec<f64> {
    inside(m, &[rrect(shape, 200)], FillRule::NonZero)
}

#[test]
fn rectangles() {
    let mut random = Random(76);
    let mut r = Renderer::new();
    let mut all = Differences::new("rectangles", 2.6);
    for _ in 0..count(1500) {
        let (shape, m) = (random.rect().into(), random.transform());
        let is = alpha(&mut r, |p| {
            p.transform(&m);
            p.fill_rrect(&shape, &Color::WHITE.into());
        });
        all.add(&is, &area_of(&m, &shape), || format!("{shape:?} {m:?}"));
    }
}

#[test]
fn rounded_rectangles() {
    let mut random = Random(77);
    let mut r = Renderer::new();
    let mut all = Differences::new("rounded rectangles", 4.0);
    for _ in 0..count(1500) {
        let (shape, m) = (random.rrect(), random.transform());
        let is = alpha(&mut r, |p| {
            p.transform(&m);
            p.fill_rrect(&shape, &Color::WHITE.into());
        });
        all.add(&is, &area_of(&m, &shape), || format!("{shape:?} {m:?}"));
        // The same as a path.
        let mut path = Path::new();
        path.rrect(&shape);
        let is = alpha(&mut r, |p| {
            p.transform(&m);
            p.fill_path(&path, FillRule::NonZero, &Color::WHITE.into());
        });
        all.add(&is, &area_of(&m, &shape), || {
            format!("path {shape:?} {m:?}")
        });
    }
}

#[test]
fn borders() {
    let mut random = Random(78);
    let mut r = Renderer::new();
    let mut all = Differences::new("borders", 4.0);
    for _ in 0..count(1500) {
        let (mut shape, m) = (random.rrect(), random.transform());
        if !shape.fits() {
            shape = RRect::with_radii(shape.rect, shape.radii);
        }
        let most = shape.rect.width().max(shape.rect.height()).min(12.0);
        let widths = match random.below(2) {
            0 => [random.radius(most); 4],
            _ => std::array::from_fn(|_| random.radius(most)),
        };
        let border = |style| Border { widths, style };
        let mut draw = |style| {
            alpha(&mut r, |p| {
                p.transform(&m);
                p.border(&shape, &border(style), &Color::WHITE.into());
            })
        };
        let solid = draw(LineStyle::Solid);
        // As in CSS: corners get smaller by the widths next to them, and by nothing else.
        let [top, right, bottom, left] = widths;
        let [tl, tr, br, bl] = shape.radii;
        let less = |p: Point, x: f32, y: f32| Point::new((p.x - x).max(0.0), (p.y - y).max(0.0));
        let inner = RRect {
            rect: Rect {
                left: shape.rect.left + left,
                top: shape.rect.top + top,
                right: shape.rect.right - right,
                bottom: shape.rect.bottom - bottom,
            },
            radii: [
                less(tl, left, top),
                less(tr, right, top),
                less(br, right, bottom),
                less(bl, left, bottom),
            ],
        };
        let ring: Vec<f64> = if widths == [0.0; 4] {
            vec![0.0; W * H]
        } else {
            let (outer, inner) = (area_of(&m, &shape), area_of(&m, &inner));
            outer.iter().zip(&inner).map(|(a, b)| a - b).collect()
        };
        let what = || format!("{shape:?} {widths:?} {m:?}");
        all.add(&solid, &ring, what);
        // Dashes and dots are parts of it.
        for style in [LineStyle::Dashed, LineStyle::Dotted] {
            let is = draw(style);
            let outer = area_of(&m, &shape);
            all.between(&is, &vec![0.0; W * H], &outer, || {
                format!("{style:?} {}", what())
            });
        }
    }
}

#[test]
fn paths() {
    let mut random = Random(79);
    let mut r = Renderer::new();
    let mut all = Differences::new("paths", 5.0);
    for _ in 0..count(1000) {
        let figures: Vec<Figure> = (0..1 + random.below(3))
            .map(|_| {
                let curves = random.below(3) > 0;
                random.figure(curves)
            })
            .collect();
        let m = random.transform();
        let rule = random.one_of(&[FillRule::NonZero, FillRule::EvenOdd]);
        let mut path = Path::new();
        figures.iter().for_each(|f| f.add_to(&mut path));
        let is = alpha(&mut r, |p| {
            p.transform(&m);
            p.fill_path(&path, rule, &Color::WHITE.into());
        });
        let outlines: Vec<Outline> = figures.iter().map(|f| f.outline(200)).collect();
        let around = areas(&transform(&m, &outlines), rule, W, H).around;
        // Where outlines overlap or cross within a pixel, the rule applies to the average number of turns.
        let right: Vec<f64> = around
            .iter()
            .map(|turns| match rule {
                FillRule::NonZero => turns.abs().min(1.0),
                FillRule::EvenOdd => {
                    let v = turns.rem_euclid(2.0);
                    v.min(2.0 - v)
                }
            })
            .collect();
        all.add(&is, &right, || format!("{figures:?} {rule:?} {m:?}"));
    }
}

/// Coverage of a line that is right: at least the area of its pieces together, and at most their sum.
fn line_areas(
    m: &Affine,
    figure: &Figure,
    steps: usize,
    pen: &Stroke,
    shifts: &[f64],
) -> (Vec<f64>, Vec<f64>) {
    let scale = f64::from(m.max_scale());
    let (mut low, mut high) = (vec![f64::INFINITY; W * H], vec![0.0_f64; W * H]);
    let points = figure.points(steps);
    for by in shifts {
        let pen = Stroke {
            dash_offset: pen.dash_offset + (by / scale) as f32,
            ..*pen
        };
        let pieces = same_way(transform(m, &stroke(&points, figure.closed, &pen)));
        let areas = areas(&pieces, FillRule::NonZero, W, H);
        for (low, v) in low.iter_mut().zip(areas.inside) {
            *low = low.min(v);
        }
        for (high, v) in high.iter_mut().zip(areas.around) {
            *high = high.max(v.abs().min(1.0));
        }
    }
    high.iter_mut()
        .zip(&low)
        .for_each(|(high, low)| *high = high.max(*low));
    (low, high)
}

fn pen<'a>(random: &mut Random, dash: &'a [f32]) -> Stroke<'a> {
    Stroke {
        width: match random.below(2) {
            0 => random.range(0.1, 2.0),
            _ => random.number(1.0, 20.0),
        },
        cap: random.one_of(&[Cap::Butt, Cap::Round, Cap::Square]),
        join: random.one_of(&[Join::Miter, Join::Round, Join::Bevel]),
        miter_limit: random.range(1.0, 6.0),
        dash,
        dash_offset: random.number(-20.0, 20.0),
    }
}

fn draw_line(r: &mut Renderer, m: &Affine, figure: &Figure, pen: &Stroke) -> Vec<f64> {
    let mut path = Path::new();
    figure.add_to(&mut path);
    alpha(r, |p| {
        p.transform(m);
        p.stroke_path(&path, pen, &Color::WHITE.into());
    })
}

#[test]
fn strokes() {
    let mut random = Random(80);
    let mut r = Renderer::new();
    let mut lines = Differences::new("strokes of lines", 4.0);
    let mut curves = Differences::new("strokes of curves", 12.0);
    let n = count(240);
    for i in 0..n {
        let has_curves = i % 3 == 0;
        let (figure, m) = (random.figure(has_curves), random.transform());
        let pen = pen(&mut random, &[]);
        let is = draw_line(&mut r, &m, &figure, &pen);
        let (low, high) = line_areas(&m, &figure, 100, &pen, &[0.0]);
        let all = if has_curves { &mut curves } else { &mut lines };
        all.between(&is, &low, &high, || format!("{figure:?} {pen:?} {m:?}"));
    }
    // A wide line around a tight turn covers itself, which may make single pixels at its edge darker.
    let [some, many] = curves.off;
    assert!(many * 200 < some.max(400), "{many} of {some}");
}

#[test]
fn dashes() {
    let mut random = Random(82);
    let mut r = Renderer::new();
    let mut lines = Differences::new("dashes", 5.0);
    let mut waves = Differences::new("dashes along curves", 12.0);
    for i in 0..count(400) {
        let dash: Vec<f32> = (0..1 + random.below(4))
            .map(|_| random.number(0.0, 12.0))
            .collect();
        if dash.iter().sum::<f32>() < 0.5 {
            continue;
        }
        let m = random.transform();
        let mut pen = pen(&mut random, &dash);
        let figure = if i % 4 > 0 {
            random.figure(false)
        } else {
            // Part of a wave whose turns are wider than the line.
            let start = Point::new(random.range(0.0, 10.0), random.range(10.0, 30.0));
            let by = |x: f32, y: f32| start + Point::new(x, y);
            pen.width = pen.width.min(6.0);
            Figure {
                start,
                segments: vec![
                    Segment::Quad(by(12.0, -16.0), by(24.0, 0.0)),
                    Segment::Quad(by(36.0, 16.0), by(48.0, 0.0)),
                ],
                closed: false,
            }
        };
        let all = if i % 4 > 0 { &mut lines } else { &mut waves };
        let is = draw_line(&mut r, &m, &figure, &pen);
        // Dashes may start and end a little earlier or later, as lengths aren't quite exact.
        let (low, high) = line_areas(&m, &figure, 200, &pen, &[-0.03, 0.0, 0.03]);
        all.between(&is, &low, &high, || format!("{figure:?} {pen:?} {m:?}"));
    }
}

#[test]
fn shadows() {
    let mut random = Random(81);
    let mut r = Renderer::new();
    let mut all = Differences::new("shadows", 3.0);
    for i in 0..count(250) {
        let mut shape = random.rrect();
        if !shape.fits() {
            shape = RRect::with_radii(shape.rect, shape.radii);
        }
        let sigma = match i % 5 {
            0 => random.range(0.051, 0.3),
            1 => random.range(0.3, 0.7),
            2 => random.range(0.7, 1.5),
            3 => random.range(1.5, 4.0),
            _ => random.range(4.0, 14.0),
        };
        let mut shadow = Shadow {
            offset: Point::new(random.number(-9.0, 9.0), random.number(-9.0, 9.0)),
            blur: sigma * 2.0,
            spread: 0.0,
            color: Color::WHITE,
            inset: false,
            covered: false,
        };
        let what = |shadow: &Shadow| format!("{shape:?} {shadow:?}");
        let caster = blurred(&shape.translate(shadow.offset), f64::from(sigma), W, H);
        let own = area_of(&Affine::IDENTITY, &shape);
        for inset in [false, true] {
            shadow.inset = inset;
            let is = alpha(&mut r, |p| p.shadow(&shape, &shadow));
            let right: Vec<f64> = caster
                .iter()
                .zip(&own)
                .map(|(caster, own)| match inset {
                    false => caster * (1.0 - own),
                    true => (1.0 - caster) * own,
                })
                .collect();
            all.add(&is, &right, || what(&shadow));
        }
    }
}

/// Shadows of shapes that aren't upright, or without room for their corners.
#[test]
fn shadows_as_pictures() {
    let mut random = Random(83);
    let mut r = Renderer::new();
    let mut all = Differences::new("shadows of turned shapes", 4.0);
    // Room for what is blurred into the picture.
    const ROOM: usize = 24;
    let (w, h) = (W + 2 * ROOM, H + 2 * ROOM);
    for _ in 0..count(150) {
        let shape = random.rrect();
        let turned = Affine::rotate(random.range(-180.0, 180.0)).around(CENTER);
        let m = if shape.fits() {
            turned
        } else {
            random.one_of(&[turned, Affine::IDENTITY])
        };
        let sigma = random.range(0.6, 5.9);
        let shadow = Shadow {
            offset: Point::new(random.number(-9.0, 9.0), random.number(-9.0, 9.0)),
            blur: sigma * 2.0,
            color: Color::WHITE,
            ..Shadow::default()
        };
        let is = alpha(&mut r, |p| {
            p.transform(&m);
            p.shadow(&shape, &shadow);
        });
        let moved = Affine::translate(ROOM as f32, ROOM as f32).then_inner(&m);
        let caster = transform(&moved, &[rrect(&shape.translate(shadow.offset), 200)]);
        let caster = areas(&caster, FillRule::NonZero, w, h).inside;
        let caster = gaussian(&caster, w, f64::from(sigma), false);
        let own = area_of(&m, &shape);
        let right: Vec<f64> = own
            .iter()
            .enumerate()
            .map(|(i, own)| caster[(i / W + ROOM) * w + i % W + ROOM] * (1.0 - own))
            .collect();
        all.add(&is, &right, || format!("{shape:?} {shadow:?} {m:?}"));
    }
}

/// A rectangle that covers the picture after a transform.
fn everything(m: &Affine) -> Rect {
    let r = m.invert().expect("a sensible transform");
    let r = r.bounds(&Rect::new(-8.0, -8.0, 80.0, 64.0));
    // More than enough also after rounding.
    let by = (r.width() + r.height()) * 0.1;
    r.inset(-by, -by, -by, -by)
}

fn is_sensible(m: &Affine) -> bool {
    (m.a * m.d - m.b * m.c).abs() > 0.05
}

#[test]
fn clips_in_clips() {
    let mut random = Random(84);
    let mut r = Renderer::new();
    let mut all = Differences::new("clips", 5.0);
    for _ in 0..count(400) {
        let m = random.transform();
        if !is_sensible(&m) {
            continue;
        }
        let clips: Vec<(RRect, Option<Affine>)> = (0..1 + random.below(4))
            .map(|_| {
                let shape = random.rrect();
                let own = random.transform();
                (shape, (random.below(2) == 0).then_some(own))
            })
            .collect();
        // Each clip lets a part of what others leave through.
        let mut right = vec![1.0; W * H];
        for (shape, own) in &clips {
            let m = own.map_or(m, |own| m.then_inner(&own));
            let area = area_of(&m, shape);
            right.iter_mut().zip(area).for_each(|(v, a)| *v *= a);
        }
        let is = alpha(&mut r, |p| {
            p.transform(&m);
            for (shape, own) in &clips {
                match own {
                    None => p.clip_rrect(shape),
                    Some(own) => {
                        let mut path = Path::new();
                        path.rrect(shape);
                        path.transform(own);
                        p.clip_path(&path, FillRule::NonZero);
                    }
                }
            }
            p.fill_rect(everything(&m), Color::WHITE);
        });
        all.add(&is, &right, || format!("{clips:?} {m:?}"));
    }
}

/// All four channels of a picture, one after the other.
fn channels(pixmap: &Pixmap) -> Vec<f64> {
    (0..4)
        .flat_map(|c| {
            pixmap
                .pixels()
                .iter()
                .map(move |p| f64::from(p.to_le_bytes()[c]))
        })
        .collect()
}

/// Positions in the coordinates before a transform for the centers of all pixels.
fn centers(m: &Affine) -> Vec<[f64; 2]> {
    let [a, b, c, d, e, f] = [m.a, m.b, m.c, m.d, m.e, m.f].map(f64::from);
    let k = 1.0 / (a * d - b * c);
    (0..W * H)
        .map(|i| {
            let x = (i % W) as f64 + 0.5 - e;
            let y = (i / W) as f64 + 0.5 - f;
            [(x * d - y * c) * k, (y * a - x * b) * k]
        })
        .collect()
}

#[test]
fn gradients() {
    let mut random = Random(85);
    let mut r = Renderer::new();
    let mut all = Differences::new("gradients", 0.75);
    for _ in 0..count(250) {
        let m = random.transform();
        if !is_sensible(&m) {
            continue;
        }
        let center = random.point();
        let shape = match random.below(3) {
            0 => GradientShape::Linear {
                start: center,
                end: center + Point::new(random.range(1.0, 60.0), random.number(-40.0, 40.0)),
            },
            1 => GradientShape::Radial {
                center,
                radius: Point::new(random.range(1.0, 60.0), random.range(1.0, 60.0)),
            },
            _ => GradientShape::Conic {
                center,
                angle: random.number(-400.0, 400.0),
            },
        };
        let mut at = random.range(-0.2, 0.5);
        let stops: Vec<Stop> = (0..1 + random.below(5))
            .map(|_| {
                let stop = Stop::new(at, random.color());
                at += random.range(0.05, 0.5);
                stop
            })
            .collect();
        let position = |[x, y]: [f64; 2]| match shape {
            GradientShape::Linear { start, end } => {
                let [sx, sy, ex, ey] = [start.x, start.y, end.x, end.y].map(f64::from);
                let (dx, dy) = (ex - sx, ey - sy);
                ((x - sx) * dx + (y - sy) * dy) / (dx * dx + dy * dy)
            }
            GradientShape::Radial { center, radius } => {
                let x = (x - f64::from(center.x)) / f64::from(radius.x);
                x.hypot((y - f64::from(center.y)) / f64::from(radius.y))
            }
            GradientShape::Conic { center, angle } => {
                // 0 is up, and it goes on clockwise.
                let (x, y) = (x - f64::from(center.x), y - f64::from(center.y));
                let degrees = x.atan2(-y).to_degrees() - f64::from(angle);
                degrees.rem_euclid(360.0) / 360.0
            }
        };
        let color = |stop: &Stop, c: usize| {
            let alpha = f64::from(stop.color.a) / 255.0;
            let [r, g, b] =
                [stop.color.r, stop.color.g, stop.color.b].map(|v| f64::from(v) / 255.0);
            [r, g, b, 1.0][c] * alpha
        };
        let positions: Vec<f64> = centers(&m).into_iter().map(position).collect();
        let mut near_jump = vec![false; W * H];
        let mut right = Vec::new();
        for c in 0..4 {
            for (i, &t) in positions.iter().enumerate() {
                // Angles jump from 1 to 0, where rounding decides.
                near_jump[i] |= matches!(shape, GradientShape::Conic { .. })
                    && !(1e-5..1.0 - 1e-5).contains(&t);
                let after = stops.partition_point(|s| f64::from(s.at) <= t);
                right.push(
                    match (after.checked_sub(1).map(|i| &stops[i]), stops.get(after)) {
                        (Some(a), Some(b)) => {
                            let part = (t - f64::from(a.at)) / (f64::from(b.at) - f64::from(a.at));
                            color(a, c) + (color(b, c) - color(a, c)) * part
                        }
                        (Some(a), None) => color(a, c),
                        (None, b) => b.map_or(0.0, |b| color(b, c)),
                    },
                );
            }
        }
        let gradient = Gradient { shape, stops };
        let mut pixmap = Pixmap::new(WIDTH, HEIGHT);
        let area = pixmap.bounds();
        {
            let mut p = r.paint(&mut pixmap, area);
            p.transform(&m);
            p.fill_rrect(&everything(&m).into(), &(&gradient).into());
        }
        let mut is = channels(&pixmap);
        for (i, is) in is.iter_mut().enumerate() {
            if near_jump[i % (W * H)] {
                *is = right[i] * 255.0;
            }
        }
        all.add(&is, &right, || format!("{gradient:?} {m:?}"));
    }
}

#[test]
fn images() {
    let mut random = Random(86);
    let mut r = Renderer::new();
    let mut all = Differences::new("images", 2.0);
    for _ in 0..count(400) {
        let m = random.transform();
        if !is_sensible(&m) {
            continue;
        }
        let (width, height) = (1 + random.below(9), 1 + random.below(9));
        let pixels: Vec<u32> = (0..width * height)
            .map(|_| random.color().premultiplied())
            .collect();
        let image = Image::new(Pixmap::from_pixels(width, height, pixels.clone()).expect("size"));
        // At least half as large in the picture, so that no smaller version is used.
        let k = 1.0 / m.mean_scale();
        let size = |random: &mut Random, n: u32| n as f32 * k * random.range(0.8, 9.0);
        let (w, h) = (size(&mut random, width), size(&mut random, height));
        let at = random.point();
        let rect = Rect::new(at.x, at.y, w, h);
        let own = area_of(&m, &rect.into());
        // Only where the picture covers whole pixels.
        let texel = |x: i32, y: i32, c: usize| {
            let x = x.clamp(0, width as i32 - 1) as u32;
            let y = y.clamp(0, height as i32 - 1) as u32;
            f64::from(pixels[(y * width + x) as usize].to_le_bytes()[c]) / 255.0
        };
        let positions = centers(&m);
        let mut pixmap = Pixmap::new(WIDTH, HEIGHT);
        let area = pixmap.bounds();
        {
            let mut p = r.paint(&mut pixmap, area);
            p.transform(&m);
            p.image(&image, rect, 1.0);
        }
        let is = channels(&pixmap);
        let right: Vec<f64> = (0..4 * W * H)
            .map(|i| {
                let (c, i) = (i / (W * H), i % (W * H));
                if own[i] < 1.0 - 1e-9 {
                    return is[c * W * H + i] / 255.0;
                }
                let along = |v: f64, from: f32, to: f32, n: u32| {
                    let (from, to) = (f64::from(from), f64::from(to));
                    (v - from) / (to - from) * f64::from(n) - 0.5
                };
                let u = along(positions[i][0], rect.left, rect.right, width);
                let v = along(positions[i][1], rect.top, rect.bottom, height);
                let (x, y) = (u.floor() as i32, v.floor() as i32);
                let (fx, fy) = (u - u.floor(), v - v.floor());
                let row = |y: i32| texel(x, y, c) * (1.0 - fx) + texel(x + 1, y, c) * fx;
                row(y) * (1.0 - fy) + row(y + 1) * fy
            })
            .collect();
        all.add(&is, &right, || format!("{width} {height} {rect:?} {m:?}"));
    }
}

#[test]
fn blurred_backdrops() {
    let mut random = Random(87);
    let mut r = Renderer::new();
    let mut sharp = Differences::new("blurred backdrops", 2.5);
    let mut soft = Differences::new("strongly blurred backdrops", 4.0);
    for i in 0..count(400) {
        let (shape, m) = (random.rrect(), random.transform());
        let sigma = match i % 2 {
            0 => random.range(0.3, 5.9),
            _ => random.range(6.0, 20.0),
        } / m.mean_scale();
        // Something with edges, partly transparent.
        let boxes: Vec<(Rect, Color)> = (0..6).map(|_| (random.rect(), random.color())).collect();
        let mut pixmap = Pixmap::new(WIDTH, HEIGHT);
        let area = pixmap.bounds();
        {
            let mut p = r.paint(&mut pixmap, area);
            boxes.iter().for_each(|(r, color)| p.fill_rect(*r, *color));
        }
        let before = channels(&pixmap);
        {
            let mut p = r.paint(&mut pixmap, area);
            p.transform(&m);
            p.backdrop_blur(&shape, sigma);
        }
        let is = channels(&pixmap);
        // The pixels of the shape's bounds are blurred, mirrored at their edges.
        let bounds = m.pixels(&shape.rect).intersect(&area);
        let own = area_of(&m, &shape);
        let mut right: Vec<f64> = before.iter().map(|v| v / 255.0).collect();
        if !bounds.is_empty() {
            for channel in right.as_chunks_mut::<{ W * H }>().0 {
                let mut part = Vec::new();
                for y in bounds.top..bounds.bottom {
                    let row = &channel[y as usize * W..][..W];
                    part.extend_from_slice(&row[bounds.left as usize..bounds.right as usize]);
                }
                let sigma = f64::from(sigma) * f64::from(m.mean_scale());
                let part = gaussian(&part, bounds.width(), sigma, true);
                for (i, v) in part.iter().enumerate() {
                    let x = bounds.left as usize + i % bounds.width();
                    let at = (bounds.top as usize + i / bounds.width()) * W + x;
                    channel[at] += (v - channel[at]) * own[at];
                }
            }
        }
        let all = if i % 2 == 0 { &mut sharp } else { &mut soft };
        all.add(&is, &right, || format!("{shape:?} {sigma} {m:?} {boxes:?}"));
    }
}

/// Lines that are very long, of which a straight edge or a corner can be seen. They must not be turned.
#[test]
fn far_outlines() {
    let mut random = Random(88);
    let mut r = Renderer::new();
    let mut all = Differences::new("far outlines", 4.5);
    let lengths = [1e5, 1e6, 4e6, 1e7, 1e9, 1e15, 1e30, 3e38];
    // Everything that far away looks the same.
    let near = |v: f32| v.clamp(-1e4, 1e4);
    let near_rect = |r: Rect| Rect {
        left: near(r.left),
        top: near(r.top),
        right: near(r.right),
        bottom: near(r.bottom),
    };
    for _ in 0..count(1500) {
        let far = random.one_of(&lengths);
        let degrees = random.range(-180.0, 180.0);
        let turned = Affine::rotate(degrees);
        let at = random.point();
        let m = Affine::translate(at.x, at.y).then_inner(&turned);
        let what = || format!("{far} {degrees} {at:?}");
        // A corner of a rectangle, or an edge.
        let mut side = |other: f32| match random.below(3) {
            0 => (other, far),
            1 => (-far, other),
            _ => (-far, far),
        };
        let ((left, right), (top, bottom)) = (side(0.25), side(-3.5));
        let rect = Rect {
            left,
            top,
            right,
            bottom,
        };
        let radius = random.one_of(&[0.0, 5.0]);
        let shape = RRect::uniform(rect, radius);
        let near_shape = RRect::uniform(near_rect(rect), radius);
        let right = area_of(&m, &near_shape);
        let is = alpha(&mut r, |p| {
            p.transform(&m);
            p.fill_rrect(&shape, &Color::WHITE.into());
        });
        all.add(&is, &right, || format!("{} {shape:?}", what()));
        // Clipping, and a border whose other sides are far away.
        let is = alpha(&mut r, |p| {
            p.save();
            p.transform(&m);
            p.clip_rrect(&shape);
            p.fill_rrect(&shape, &Color::WHITE.into());
            p.restore();
        });
        let twice: Vec<f64> = right.iter().map(|v| v * v).collect();
        all.add(&is, &twice, || format!("clip {} {shape:?}", what()));
        let width = random.range(0.5, 9.0);
        let inner = area_of(&m, &near_shape.inset(width, width, width, width));
        let ring: Vec<f64> = right.iter().zip(&inner).map(|(a, b)| a - b).collect();
        let is = alpha(&mut r, |p| {
            p.transform(&m);
            p.border(&shape, &Border::solid(width), &Color::WHITE.into());
        });
        all.add(&is, &ring, || {
            format!("border {width} {} {shape:?}", what())
        });

        // Without a transform that turns it: a line through one point, with ends very far from it.
        let (sin, cos) = degrees.to_radians().sin_cos();
        let end = |far: f32| Point::new(cos * far, sin * far);
        let (from, to, side) = (end(-far), end(far), Point::new(-sin * far, cos * far));
        let scaled = |p: Point| [f64::from(p.x / far) * 1e4, f64::from(p.y / far) * 1e4];
        let mut path = Path::new();
        path.move_to(from);
        path.line_to(to);
        path.line_to(side);
        path.close();
        let moved = Affine::translate(at.x, at.y);
        let right = inside(
            &moved,
            &[vec![scaled(from), scaled(to), scaled(side)]],
            FillRule::NonZero,
        );
        let is = alpha(&mut r, |p| {
            p.transform(&moved);
            p.fill_path(&path, FillRule::NonZero, &Color::WHITE.into());
        });
        all.add(&is, &right, || format!("path {}", what()));
        // As a line with a width.
        let mut path = Path::new();
        path.move_to(from);
        path.line_to(to);
        let half = f64::from(width) * 0.5;
        let (sin, cos) = {
            let ([x, y], length) = (scaled(to), scaled(to)[0].hypot(scaled(to)[1]));
            (y / length * half, x / length * half)
        };
        let ([ax, ay], [bx, by]) = (scaled(from), scaled(to));
        let sides = vec![
            [ax - sin, ay + cos],
            [bx - sin, by + cos],
            [bx + sin, by - cos],
            [ax + sin, ay - cos],
        ];
        let right = inside(&moved, &[sides], FillRule::NonZero);
        let is = alpha(&mut r, |p| {
            p.transform(&moved);
            p.stroke_path(&path, &Stroke::new(width), &Color::WHITE.into());
        });
        all.add(&is, &right, || format!("stroke {width} {}", what()));
    }
}

/// Parts of very large circles.
#[test]
fn far_circles() {
    let mut random = Random(89);
    let mut r = Renderer::new();
    let mut all = Differences::new("far circles", 6.5);
    for _ in 0..count(250) {
        // Whole numbers, so that nothing is rounded before it gets here.
        let radius = random.one_of(&[1e3_f32, 65_536.0, 1e6, 3_145_728.0, 8_388_608.0]);
        let turned = Affine::rotate(random.range(-180.0, 180.0));
        let at = random.point();
        let m = Affine::translate(at.x, at.y).then_inner(&turned);
        // The highest point of the circle is the origin.
        let shape = RRect::circle(Point::new(0.0, radius), radius);
        let arc = |radius: f64, down: f64| {
            let mut out: Outline = (-200..=200)
                .map(|x| {
                    let x = f64::from(x) * 0.5;
                    [
                        x,
                        x * x / (radius + (radius * radius - x * x).sqrt()) + down,
                    ]
                })
                .collect();
            out.extend([[100.0, 1000.0], [-100.0, 1000.0]]);
            out
        };
        let radius = f64::from(radius);
        let outer = inside(&m, &[arc(radius, 0.0)], FillRule::NonZero);
        let is = alpha(&mut r, |p| {
            p.transform(&m);
            p.fill_rrect(&shape, &Color::WHITE.into());
        });
        all.add(&is, &outer, || format!("{shape:?} {m:?}"));
        let inner = inside(&m, &[arc(radius - 4.0, 4.0)], FillRule::NonZero);
        let ring: Vec<f64> = outer.iter().zip(&inner).map(|(a, b)| a - b).collect();
        let is = alpha(&mut r, |p| {
            p.transform(&m);
            p.border(&shape, &Border::solid(4.0), &Color::WHITE.into());
        });
        all.add(&is, &ring, || format!("border {shape:?} {m:?}"));
    }
}
