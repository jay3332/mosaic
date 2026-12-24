//! Calls of a painter as data, which can be random, repeated, and left out one by one until only those remain that make a
//! difference.

use std::sync::LazyLock;

use mosaic_paint::{
    Affine, Blend, Border, Cap, Color, FillRule, GlyphMask, GlyphRasterizer, Gradient,
    GradientShape, Image, ImagePaint, Join, Layer, LineStyle, Paint, Painter, Path, Pixmap,
    PlacedGlyph, Point, RRect, Rect, Shadow, Stop, Stroke,
};

/// Pictures and letters that calls refer to by number.
pub struct Things {
    pub images: Vec<Image>,
    pub glyphs: Vec<GlyphMask>,
}

pub static THINGS: LazyLock<Things> = LazyLock::new(|| {
    let mut random = Random(77);
    let sizes = [
        (13, 7),
        (1, 1),
        (64, 64),
        (128, 128),
        (129, 60),
        (300, 201),
        (1, 200),
        (500, 2),
        (31, 128),
    ];
    let images = sizes.into_iter().enumerate().map(|(i, (width, height))| {
        let pixels = (0..width * height)
            .map(|at| {
                let (x, y) = (at % width, at / width);
                let color = match i % 3 {
                    // Noise, something smooth, and a pattern.
                    0 => random.color(),
                    1 => Color::rgba((x * 2) as u8, (y * 3) as u8, 90, 255),
                    _ => Color::rgba(
                        200,
                        30,
                        (x / 8 * 40) as u8,
                        if y % 9 < 5 { 255 } else { 90 },
                    ),
                };
                color.premultiplied()
            })
            .collect();
        Image::new(Pixmap::from_pixels(width, height, pixels).unwrap())
    });
    let images = images.collect();
    let mut glyphs = Vec::new();
    for size in [0.12, 0.2, 0.9] {
        let mut path = Path::new();
        path.circle(Point::new(40.0, -40.0), 40.0);
        path.circle(Point::new(45.0, -45.0), 20.0);
        let m = Affine::scale(size, size * 1.3);
        glyphs.push(GlyphRasterizer::new().mask(&path, &m, FillRule::EvenOdd));
    }
    let noise: Vec<u8> = (0..11 * 9).map(|_| random.next() as u8).collect();
    glyphs.push(GlyphMask::new(1, -8, 11, 9, &noise).unwrap());
    glyphs.push(GlyphMask::default());
    glyphs.push(GlyphMask::new(0, 0, 1, 1, &[255]).unwrap());
    Things { images, glyphs }
});

/// A paint that owns what it needs.
#[derive(Clone, Debug)]
pub enum Ink {
    Color(Color),
    Gradient(Gradient),
    Image(usize, Rect, f32),
}

impl Ink {
    fn paint(&self) -> Paint<'_> {
        match self {
            Self::Color(color) => (*color).into(),
            Self::Gradient(gradient) => gradient.into(),
            &Self::Image(i, rect, opacity) => Paint::Image(ImagePaint {
                image: &THINGS.images[i],
                rect,
                opacity,
            }),
        }
    }
}

/// One call.
#[derive(Clone, Debug)]
pub enum Call {
    Save,
    Restore,
    Transform(Affine),
    ClipRRect(RRect),
    ClipPath(Path, FillRule),
    FillRRect(RRect, Ink),
    FillRect(Rect, Color),
    Image(usize, Rect, f32),
    Border(RRect, Border, Ink),
    Shadow(RRect, Shadow),
    FillPath(Path, FillRule, Ink),
    /// With the dashes last, and nothing in the stroke's own.
    Stroke(Path, Stroke<'static>, Ink, Vec<f32>),
    Glyphs(Vec<(usize, i32, i32)>, Ink),
    Backdrop(RRect, f32),
    Push(Layer),
    Pop,
}

impl Call {
    pub fn play(&self, p: &mut dyn Painter) {
        match self {
            Self::Save => p.save(),
            Self::Restore => p.restore(),
            Self::Transform(m) => p.transform(m),
            Self::ClipRRect(shape) => p.clip_rrect(shape),
            Self::ClipPath(path, rule) => p.clip_path(path, *rule),
            Self::FillRRect(shape, ink) => p.fill_rrect(shape, &ink.paint()),
            Self::FillRect(rect, color) => p.fill_rect(*rect, *color),
            Self::Image(i, rect, opacity) => p.image(&THINGS.images[*i], *rect, *opacity),
            Self::Border(shape, border, ink) => p.border(shape, border, &ink.paint()),
            Self::Shadow(shape, shadow) => p.shadow(shape, shadow),
            Self::FillPath(path, rule, ink) => p.fill_path(path, *rule, &ink.paint()),
            Self::Stroke(path, stroke, ink, dash) => {
                p.stroke_path(path, &Stroke { dash, ..*stroke }, &ink.paint());
            }
            Self::Glyphs(glyphs, ink) => {
                let glyphs: Vec<PlacedGlyph> = glyphs
                    .iter()
                    .map(|&(i, x, y)| PlacedGlyph {
                        mask: &THINGS.glyphs[i],
                        x,
                        y,
                    })
                    .collect();
                p.glyphs(&glyphs, &ink.paint());
            }
            Self::Backdrop(shape, sigma) => p.backdrop_blur(shape, *sigma),
            Self::Push(layer) => p.push_layer(layer),
            Self::Pop => p.pop_layer(),
        }
    }
}

/// Makes all calls.
pub fn play(calls: &[Call], p: &mut dyn Painter) {
    calls.iter().for_each(|c| c.play(p));
}

/// Leaves out calls, but not the first, as long as `fails` stays true.
pub fn shrink(calls: &[Call], fails: &mut dyn FnMut(&[Call]) -> bool) -> Vec<Call> {
    let mut calls = calls.to_vec();
    let mut size = calls.len() / 2;
    loop {
        let mut i = 1;
        let mut found = false;
        while i < calls.len() {
            let mut fewer = calls.clone();
            fewer.drain(i..(i + size.max(1)).min(calls.len()));
            if fails(&fewer) {
                (calls, found) = (fewer, true);
            } else {
                i += size.max(1);
            }
        }
        if size <= 1 && !found {
            return calls;
        }
        size /= 2;
    }
}

/// Whether inner corners of a border had to be made smaller because they don't fit. Then they aren't inside of the outer
/// ones any more, and the software renderer paints what is between them, too.
fn sticks_out(shape: &RRect, [top, right, bottom, left]: [f32; 4]) -> bool {
    let inner = shape.inset(top, right, bottom, left);
    let less = [(left, top), (right, top), (right, bottom), (left, bottom)];
    let corners = shape.radii.iter().zip(less).zip(inner.radii);
    corners.into_iter().any(|((r, (x, y)), inner)| {
        r.x > x && r.y > y && (inner.x < r.x - x - 0.01 || inner.y < r.y - y - 0.01)
    })
}

/// Xorshift.
pub struct Random(pub u64);

/// Numbers that make no sense, or nearly none.
const NONSENSE: [f32; 16] = [
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
    0.0,
    -0.0,
    1e30,
    -1e30,
    1e-30,
    f32::MAX,
    f32::MIN_POSITIVE,
    1e-42,
    3e9,
    -1.0,
    32768.0,
    -70_000.5,
    1e6,
];

/// What random calls are like.
#[derive(Clone, Copy, Debug)]
pub struct Manner {
    /// Where most numbers are.
    pub size: f32,
    /// Whether some numbers are nonsense.
    pub wild: bool,
    /// Whether most positions are whole pixels.
    pub whole: bool,
    pub calls: usize,
}

impl Random {
    pub fn seed(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x1234_5678_9abc_def1)
    }

    pub fn next(&mut self) -> u64 {
        if self.0 == 0 {
            self.0 = 1;
        }
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11
    }

    pub fn below(&mut self, n: usize) -> usize {
        self.next() as usize % n
    }

    pub fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * (self.next() % 65536) as f32 / 65536.0
    }

    pub fn color(&mut self) -> Color {
        let color = self.next() as u32;
        Color::hex(if self.below(2) == 0 {
            color | 255
        } else {
            color
        })
    }

    fn number(&mut self, m: &Manner) -> f32 {
        if m.wild && self.below(9) == 0 {
            return NONSENSE[self.below(NONSENSE.len())];
        }
        let v = self.range(-0.25, 1.15) * m.size;
        match self.below(8) {
            0..=4 if m.whole => v.floor(),
            0..=2 => v.floor(),
            3 => (v * 2.0).floor() * 0.5,
            _ => v,
        }
    }

    /// A width, a radius or something like it.
    fn small(&mut self, m: &Manner) -> f32 {
        if m.wild && self.below(9) == 0 {
            return NONSENSE[self.below(NONSENSE.len())];
        }
        match self.below(6) {
            0 => 0.0,
            1 => 1.0,
            2 => self.below(12) as f32,
            3 => self.range(0.0, 0.5) * m.size,
            _ => self.range(0.0, 9.0),
        }
    }

    fn point(&mut self, m: &Manner) -> Point {
        Point::new(self.number(m), self.number(m))
    }

    fn rect(&mut self, m: &Manner) -> Rect {
        let (a, b) = (self.point(m), self.point(m));
        if self.below(12) == 0 {
            // Possibly empty or the wrong way round.
            return Rect {
                left: a.x,
                top: a.y,
                right: b.x,
                bottom: b.y,
            };
        }
        Rect {
            left: a.x.min(b.x),
            top: a.y.min(b.y),
            right: a.x.max(b.x),
            bottom: a.y.max(b.y),
        }
    }

    fn rrect(&mut self, m: &Manner) -> RRect {
        let rect = self.rect(m);
        match self.below(8) {
            0..=2 => rect.into(),
            3..=5 => RRect::uniform(rect, self.small(m)),
            6 => RRect::circle(rect.center(), self.small(m) * 2.0),
            _ => RRect::with_radii(
                rect,
                std::array::from_fn(|_| Point::new(self.small(m), self.small(m))),
            ),
        }
    }

    fn transform(&mut self, m: &Manner) -> Affine {
        match self.below(9) {
            0 | 1 => Affine::translate(self.number(m) * 0.3, self.number(m) * 0.3),
            2 => Affine::translate(self.below(30) as f32, self.below(30) as f32),
            3 => {
                let s = self.range(0.3, 2.5);
                Affine::scale(s, s)
            }
            4 => Affine::scale(self.range(-1.5, 2.0), self.range(0.3, 2.0)),
            5 => {
                // Quarter turns and mirrors keep rectangles upright.
                let (a, b) = [(0.0, 1.0), (-1.0, 0.0), (0.0, -1.0), (1.0, 0.0)][self.below(4)];
                let k = if self.below(2) == 0 { 1.0 } else { -1.0 };
                Affine::new(a, b, -b * k, a * k, 0.0, 0.0).around(self.point(m))
            }
            6 | 7 => Affine::rotate(self.range(-200.0, 200.0)).around(self.point(m)),
            _ => {
                let [a, b, c, d] = std::array::from_fn(|_| self.range(-1.5, 1.5));
                Affine::new(a, b, c, d, self.number(m), self.number(m))
            }
        }
    }

    fn path(&mut self, m: &Manner) -> Path {
        let mut path = Path::new();
        for _ in 0..1 + self.below(8) {
            let [a, b, c] = std::array::from_fn(|_| self.point(m));
            match self.below(8) {
                0 => path.move_to(a),
                1 | 2 => path.line_to(a),
                3 => path.quad_to(a, b),
                4 => path.cubic_to(a, b, c),
                5 => path.arc_to(a, b.x, b.y > 0.0, c.x > 30.0, c),
                6 => path.rrect(&self.rrect(m)),
                _ => path.close(),
            }
        }
        path
    }

    fn rule(&mut self) -> FillRule {
        [FillRule::NonZero, FillRule::EvenOdd][self.below(2)]
    }

    fn ink(&mut self, m: &Manner) -> Ink {
        match self.below(7) {
            0 => {
                let i = self.below(THINGS.images.len());
                Ink::Image(i, self.rect(m), self.range(-0.1, 1.2))
            }
            1 | 2 => {
                let stops = (0..self.below(6))
                    .map(|_| Stop {
                        at: if m.wild && self.below(5) == 0 {
                            self.number(m)
                        } else {
                            self.range(-0.2, 1.2)
                        },
                        color: self.color(),
                    })
                    .collect::<Vec<_>>();
                let shape = match self.below(4) {
                    0 => GradientShape::Linear {
                        start: self.point(m),
                        end: self.point(m),
                    },
                    1 => GradientShape::Radial {
                        center: self.point(m),
                        radius: Point::new(self.small(m) * 4.0, self.small(m) * 4.0),
                    },
                    2 => GradientShape::Conic {
                        center: self.point(m),
                        angle: self.number(m) * 5.0,
                    },
                    _ => Gradient::linear(self.rect(m), self.number(m) * 5.0, vec![]).shape,
                };
                Ink::Gradient(Gradient { shape, stops })
            }
            _ => Ink::Color(self.color()),
        }
    }

    /// A random call.
    pub fn call(&mut self, m: &Manner) -> Call {
        match self.below(26) {
            0 | 1 => Call::Save,
            2 | 3 => Call::Restore,
            4 | 5 => Call::Transform(self.transform(m)),
            6 | 7 => Call::ClipRRect(self.rrect(m)),
            8 => Call::ClipPath(self.path(m), self.rule()),
            9 | 10 => Call::FillRRect(self.rrect(m), self.ink(m)),
            11 => Call::FillRect(self.rect(m), self.color()),
            12 => {
                let i = self.below(THINGS.images.len());
                Call::Image(i, self.rect(m), self.range(-0.1, 1.2))
            }
            13 | 14 => {
                let mut widths = [self.small(m); 4];
                if self.below(3) == 0 {
                    widths = std::array::from_fn(|_| self.small(m));
                }
                let style = [LineStyle::Solid, LineStyle::Dashed, LineStyle::Dotted][self.below(3)];
                let shape = self.rrect(m);
                if style != LineStyle::Solid && !m.wild {
                    // Boxes are never smaller than their borders. Dashes that are too wide are cut somewhere.
                    let most = shape.rect.width().min(shape.rect.height()) * 0.5;
                    widths = widths.map(|w| w.min(most.max(0.0)));
                }
                if !m.wild && sticks_out(&shape, widths) {
                    widths = [widths[0].min(widths[1]).min(widths[2]).min(widths[3]); 4];
                }
                Call::Border(shape, Border { widths, style }, self.ink(m))
            }
            15 | 16 => {
                let shadow = Shadow {
                    offset: Point::new(self.small(m) - 4.0, self.small(m) - 4.0),
                    blur: self.small(m) * 2.0,
                    spread: self.small(m) - 3.0,
                    color: self.color(),
                    inset: self.below(3) == 0,
                    covered: self.below(2) == 0,
                };
                Call::Shadow(self.rrect(m), shadow)
            }
            17 => Call::FillPath(self.path(m), self.rule(), self.ink(m)),
            18 => {
                let stroke = Stroke {
                    width: self.small(m),
                    cap: [Cap::Butt, Cap::Round, Cap::Square][self.below(3)],
                    join: [Join::Miter, Join::Round, Join::Bevel][self.below(3)],
                    miter_limit: self.small(m),
                    dash: &[],
                    dash_offset: self.number(m),
                };
                let dash = (0..self.below(4)).map(|_| self.small(m)).collect();
                Call::Stroke(self.path(m), stroke, self.ink(m), dash)
            }
            19 | 20 => {
                let glyphs = (0..self.below(9))
                    .map(|_| {
                        let i = self.below(THINGS.glyphs.len());
                        (i, self.number(m) as i32, self.number(m) as i32)
                    })
                    .collect();
                Call::Glyphs(glyphs, self.ink(m))
            }
            21 => Call::Backdrop(self.rrect(m), self.small(m)),
            22 | 23 => Call::Push(Layer {
                bounds: self.rect(m),
                opacity: [1.0, self.range(-0.2, 1.4)][self.below(2)],
                blend: if self.below(2) == 0 {
                    Blend::Normal
                } else {
                    Blend::ALL[self.below(Blend::ALL.len())]
                },
                blur: if self.below(3) == 0 {
                    self.small(m)
                } else {
                    0.0
                },
            }),
            _ => Call::Pop,
        }
    }

    pub fn calls(&mut self, m: &Manner) -> Vec<Call> {
        (0..m.calls).map(|_| self.call(m)).collect()
    }
}

/// Makes calls after a small transform. What strongly blurs its backdrop also gets larger, because that blur is computed
/// with fewer pixels, and some of those may or may not be mirrored.
pub fn nudged(calls: &[Call], m: &Affine, grow: f32, p: &mut dyn Painter) {
    p.transform(m);
    for call in calls {
        match call {
            Call::Backdrop(shape, sigma) if *sigma > 3.0 => {
                p.backdrop_blur(&shape.inset(-grow, -grow, -grow, -grow), *sigma);
            }
            _ => call.play(p),
        }
    }
}
