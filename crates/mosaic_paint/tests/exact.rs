//! Compares random shapes with a slow renderer that computes exact areas and integrals.

mod reference;

use mosaic_paint::{
    Affine, Border, Cap, Color, FillRule, IRect, Join, LineStyle, Painter, Path, Pixmap, Point,
    RRect, Rect, Renderer, Shadow, Stroke,
};
use reference::area::areas;
use reference::shapes::{Figure, Segment, rrect};
use reference::stroke::{same_way, stroke};
use reference::{Outline, transform};

const WIDTH: u32 = 64;
const HEIGHT: u32 = 48;
const W: usize = WIDTH as usize;
const H: usize = HEIGHT as usize;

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
    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * (self.next() >> 8) as f32 / 16_777_216.0
    }
    fn chance(&mut self, one_in: u32) -> bool {
        self.below(one_in) == 0
    }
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
    fn rrect(&mut self) -> RRect {
        let (w, h) = match self.below(4) {
            0 => (self.range(0.05, 4.0), self.range(0.05, 4.0)),
            1 => (self.number(0.5, 80.0), self.range(0.1, 5.0)),
            _ => (self.number(1.0, 80.0), self.number(1.0, 60.0)),
        };
        let r = Rect::new(self.number(-10.0, 50.0), self.number(-10.0, 40.0), w, h);
        let size = w.min(h);
        match self.below(5) {
            0 => r.into(),
            1 | 2 => RRect::uniform(r, self.radius(size)),
            3 => RRect::new(r, std::array::from_fn(|_| self.radius(w.max(h)))),
            _ => RRect::with_radii(
                r,
                std::array::from_fn(|_| Point::new(self.radius(w), self.radius(h))),
            ),
        }
    }
    fn transform(&mut self) -> Affine {
        let c = Point::new(32.0, 24.0);
        match self.below(8) {
            0..=2 => Affine::IDENTITY,
            3 => Affine::translate(self.range(-3.0, 3.0), self.range(-3.0, 3.0)),
            4 => Affine::scale(self.range(0.2, 3.0), self.range(0.2, 3.0)).around(c),
            5 => Affine::rotate(self.range(-180.0, 180.0)).around(c),
            6 => Affine::rotate(self.below(8) as f32 * 45.0).around(c),
            _ => {
                let [a, b, cc, d] = std::array::from_fn(|_| self.range(-1.5, 1.5));
                Affine::new(a, b, cc, d, 0.0, 0.0).around(c)
            }
        }
    }
    fn figure(&mut self) -> Figure {
        let start = self.point();
        let n = 1 + self.below(5);
        let curves = !self.chance(3);
        let segments = (0..n)
            .map(|_| match self.below(3) {
                1 if curves => Segment::Quad(self.point(), self.point()),
                2 if curves => Segment::Cubic(self.point(), self.point(), self.point()),
                _ => Segment::Line(self.point()),
            })
            .collect();
        Figure {
            start,
            segments,
            closed: self.chance(2),
        }
    }
}

fn alpha(renderer: &mut Renderer, draw: impl FnOnce(&mut dyn Painter)) -> Vec<f64> {
    let mut pixmap = Pixmap::new(WIDTH, HEIGHT);
    let all = pixmap.bounds();
    draw(&mut renderer.paint(&mut pixmap, all));
    pixmap.pixels().iter().map(|p| f64::from(p >> 24)).collect()
}

struct Survey {
    name: &'static str,
    all: Vec<(f64, String)>,
    pixels: Vec<f64>,
}

impl Survey {
    fn new(name: &'static str) -> Self {
        Self { name, all: vec![], pixels: vec![] }
    }
    fn add(&mut self, is: &[f64], right: &[f64], what: impl FnOnce() -> String) {
        let mut worst = (0.0, 0);
        for (i, (a, b)) in is.iter().zip(right).enumerate() {
            let d = (a - b * 255.0).abs();
            if d > 0.5 { self.pixels.push(d); }
            if d > worst.0 { worst = (d, i); }
        }
        let (d, i) = worst;
        self.all.push((d, format!("{} {}: {} not {:.2}: {}", i % W, i / W, is[i], right[i] * 255.0, what())));
    }
    fn report(mut self) {
        self.all.sort_by(|a, b| b.0.total_cmp(&a.0));
        self.pixels.sort_by(|a, b| b.total_cmp(a));
        let p = |k: f64| self.pixels.get((self.pixels.len() as f64 * k) as usize).copied().unwrap_or(0.0);
        println!("== {}: worst {:.2}, of {} pixels off: 0.1% {:.2} 1% {:.2} 10% {:.2} 50% {:.2}", self.name, self.all[0].0, self.pixels.len(), p(0.001), p(0.01), p(0.1), p(0.5));
        for a in self.all.iter().take(4) { println!("   {:.2} at {}", a.0, a.1); }
    }
}

fn count() -> u32 {
    std::env::var("MOSAIC_RANDOM").map_or(300, |n| n.parse().unwrap())
}

#[test]
fn survey_rrects() {
    let mut random = Random(77);
    let mut r = Renderer::new();
    let mut s = Survey::new("rounded rectangles");
    for _ in 0..count() {
        let (shape, m) = (random.rrect(), random.transform());
        let is = alpha(&mut r, |p| { p.transform(&m); p.fill_rrect(&shape, &Color::WHITE.into()) });
        let right = areas(&transform(&m, &[rrect(&shape, 200)]), FillRule::NonZero, W, H);
        s.add(&is, &right.inside, || format!("{shape:?} {m:?}"));
    }
    s.report();
}

#[test]
fn survey_borders() {
    let mut random = Random(78);
    let mut r = Renderer::new();
    let mut s = Survey::new("borders");
    for _ in 0..count() {
        let (shape, m) = (random.rrect(), random.transform());
        let most = shape.rect.width().max(shape.rect.height());
        let widths = if random.chance(2) { [random.radius(most.min(12.0)); 4] } else { std::array::from_fn(|_| random.radius(most.min(12.0))) };
        let is = alpha(&mut r, |p| { p.transform(&m); p.border(&shape, &Border { widths, style: LineStyle::Solid }, &Color::WHITE.into()) });
        if widths == [0.0; 4] { continue; }
        let [t, ri, b, l] = widths;
        let inner = RRect {
            rect: shape.rect.inset(t, ri, b, l),
            radii: {
                let [a, bb, c, d] = shape.radii;
                let f = |p: Point, x: f32, y: f32| Point::new((p.x - x).max(0.0), (p.y - y).max(0.0));
                [f(a, l, t), f(bb, ri, t), f(c, ri, b), f(d, l, b)]
            },
        };
        let outer = areas(&transform(&m, &[rrect(&shape, 200)]), FillRule::NonZero, W, H);
        let inside = areas(&transform(&m, &[rrect(&inner, 200)]), FillRule::NonZero, W, H);
        let right: Vec<f64> = outer.inside.iter().zip(&inside.inside).map(|(a, b)| a - b).collect();
        s.add(&is, &right, || format!("{shape:?} {widths:?} {m:?}"));
    }
    s.report();
}

#[test]
fn survey_paths() {
    let mut random = Random(79);
    let mut r = Renderer::new();
    let mut s = Survey::new("paths, areas");
    let mut t = Survey::new("paths, turns");
    for _ in 0..count() {
        let figures: Vec<Figure> = (0..1 + random.below(3)).map(|_| random.figure()).collect();
        let m = random.transform();
        let rule = [FillRule::NonZero, FillRule::EvenOdd][random.below(2) as usize];
        let mut path = Path::new();
        figures.iter().for_each(|f| f.add_to(&mut path));
        let is = alpha(&mut r, |p| { p.transform(&m); p.fill_path(&path, rule, &Color::WHITE.into()) });
        let outlines: Vec<Outline> = figures.iter().map(|f| f.outline(200)).collect();
        let right = areas(&transform(&m, &outlines), rule, W, H);
        s.add(&is, &right.inside, || format!("{figures:?} {rule:?} {m:?}"));
        let turns: Vec<f64> = right.around.iter().map(|a| match rule {
            FillRule::NonZero => a.abs().min(1.0),
            FillRule::EvenOdd => { let v = a.rem_euclid(2.0); v.min(2.0 - v) }
        }).collect();
        t.add(&is, &turns, || format!("{figures:?} {rule:?} {m:?}"));
    }
    s.report();
    t.report();
}

#[test]
fn survey_strokes() {
    let mut random = Random(80);
    let mut r = Renderer::new();
    let mut s = Survey::new("strokes");
    let mut s2 = Survey::new("strokes of lines");
    let mut s3 = Survey::new("dashes");
    for _ in 0..count() {
        let figure = random.figure();
        let m = random.transform();
        let dash: Vec<f32> = if random.chance(3) { (0..1 + random.below(4)).map(|_| random.number(0.0, 12.0)).collect() } else { vec![] };
        if !dash.is_empty() && dash.iter().sum::<f32>() < 0.5 { continue; }
        let st = Stroke {
            width: [random.range(0.1, 2.0), random.number(1.0, 20.0)][random.below(2) as usize],
            cap: [Cap::Butt, Cap::Round, Cap::Square][random.below(3) as usize],
            join: [Join::Miter, Join::Round, Join::Bevel][random.below(3) as usize],
            miter_limit: random.range(1.0, 6.0),
            dash: &dash,
            dash_offset: random.number(-20.0, 20.0),
        };
        let mut path = Path::new();
        figure.add_to(&mut path);
        let is = alpha(&mut r, |p| { p.transform(&m); p.stroke_path(&path, &st, &Color::WHITE.into()) });
        let pieces = same_way(transform(&m, &stroke(&figure.points(64), figure.closed, &st)));
        let right = areas(&pieces, FillRule::NonZero, W, H);
        let lines = figure.segments.iter().all(|s| matches!(s, Segment::Line(_)));
        let sides: Vec<f64> = is.iter().zip(right.inside.iter().zip(&right.around)).map(|(is, (low, high))| (is / 255.0).min(high.min(1.0)).max(*low)).collect();
        let right = reference::area::Areas { inside: sides, around: vec![] };
        (if !dash.is_empty() { &mut s3 } else if lines { &mut s2 } else { &mut s }).add(&is, &right.inside, || format!("{figure:?} {st:?} {m:?}"));
    }
    s.report();
    s2.report();
    s3.report();
}

#[test]
fn survey_shadows() {
    let mut random = Random(81);
    let mut r = Renderer::new();
    for sigmas in [(0.051, 0.2), (0.2, 0.5), (0.5, 1.0), (1.0, 3.0), (3.0, 12.0)] {
    let mut s = Survey::new("shadows");
    for _ in 0..count() / 5 {
        let shape = random.rrect();
        let sigma = random.range(sigmas.0, sigmas.1);
        // Seen where the box isn't.
        let far = Rect::new(-500.0, -500.0, 10.0, 10.0);
        let by = Point::new(500.0 + shape.rect.left, 500.0 + shape.rect.top);
        let moved = RRect { rect: Rect::new(0.0, 0.0, shape.rect.width(), shape.rect.height()), radii: shape.radii }.translate(Point::new(-500.0, -500.0));
        let _ = far;
        let is = alpha(&mut r, |p| p.shadow(&moved, &Shadow { offset: by, blur: sigma * 2.0, color: Color::WHITE, ..Shadow::default() }));
        let seen = moved.translate(by);
        let right = reference::blurred::blurred(&seen, f64::from(sigma), W, H);
        s.add(&is, &right, || format!("{seen:?} {sigma}"));
    }
    s.report();
    }
    let _ = IRect::EMPTY;
}
