//! Throws random and senseless calls at the renderer. Nothing may panic, and all ways to paint must agree.

use mosaic_paint::kernels::Kernels;
use mosaic_paint::{
    Affine, Blend, Border, Cap, Color, FillRule, GlyphMask, Gradient, GradientShape, IRect, Image,
    ImagePaint, Join, Layer, LineStyle, Paint, Painter, Path, Pixmap, PlacedGlyph, Point, RRect,
    Rect, Renderer, Shadow, Stop, Stroke,
};

/// Xorshift.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11
    }

    fn below(&mut self, n: usize) -> usize {
        self.next() as usize % n
    }

    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * (self.next() % 4096) as f32 / 4096.0
    }

    /// Usually a sensible number, often a whole one, and sometimes nonsense.
    fn number(&mut self, wild: bool) -> f32 {
        const NONSENSE: [f32; 12] = [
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
            3e9,
            -1.0,
        ];
        match self.below(8) {
            0 if wild => NONSENSE[self.below(NONSENSE.len())],
            1..=4 => self.range(-20.0, 90.0).floor(),
            _ => self.range(-20.0, 90.0),
        }
    }

    fn point(&mut self, wild: bool) -> Point {
        Point::new(self.number(wild), self.number(wild))
    }

    fn rect(&mut self, wild: bool) -> Rect {
        let (w, h) = (self.number(wild), self.number(wild));
        Rect::new(self.number(wild), self.number(wild), w, h)
    }

    fn rrect(&mut self, wild: bool) -> RRect {
        let rect = self.rect(wild);
        match self.below(4) {
            0 => rect.into(),
            1 => RRect::uniform(rect, self.number(wild)),
            2 => RRect::with_radii(rect, std::array::from_fn(|_| self.point(wild))),
            // Radii that don't fit.
            _ => RRect {
                rect,
                radii: std::array::from_fn(|_| self.point(wild)),
            },
        }
    }

    fn color(&mut self) -> Color {
        let color = self.next() as u32;
        Color::hex(if self.below(3) == 0 {
            color | 255
        } else {
            color
        })
    }

    fn transform(&mut self, wild: bool) -> Affine {
        match self.below(5) {
            0 | 1 => Affine::translate(self.number(wild) * 0.3, self.number(wild) * 0.3),
            2 => Affine::scale(self.range(-1.5, 2.0), self.range(0.3, 2.0)),
            3 => Affine::rotate(self.range(-200.0, 200.0)).around(self.point(wild)),
            _ => {
                let [a, b, c, d] = std::array::from_fn(|_| self.range(-1.5, 1.5));
                Affine::new(a, b, c, d, self.number(wild), self.number(wild))
            }
        }
    }

    fn path(&mut self, wild: bool) -> Path {
        let mut path = Path::new();
        for _ in 0..self.below(9) {
            let [a, b, c] = std::array::from_fn(|_| self.point(wild));
            match self.below(8) {
                0 => path.move_to(a),
                1 | 2 => path.line_to(a),
                3 => path.quad_to(a, b),
                4 => path.cubic_to(a, b, c),
                5 => path.arc_to(a, b.x, b.y > 0.0, c.x > 30.0, c),
                6 => path.rrect(&self.rrect(wild)),
                _ => path.close(),
            }
        }
        path
    }
}

struct Things {
    image: Image,
    glyph: GlyphMask,
}

fn things() -> Things {
    let mut random = Random(9);
    let pixels = (0..13 * 7)
        .flat_map(|_| random.color_bytes())
        .collect::<Vec<u8>>();
    let alpha: Vec<u8> = (0..11 * 9).map(|_| random.next() as u8).collect();
    Things {
        image: Image::new(Pixmap::from_straight(13, 7, &pixels).unwrap()),
        glyph: GlyphMask::new(1, -8, 11, 9, &alpha).unwrap(),
    }
}

impl Random {
    fn color_bytes(&mut self) -> [u8; 4] {
        let c = self.color();
        [c.r, c.g, c.b, c.a]
    }
}

/// Makes random calls that only depend on `seed`.
fn draw(p: &mut dyn Painter, seed: u64, wild: bool, backdrop: bool, things: &Things) {
    let r = &mut Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    for _ in 0..4 + r.below(12) {
        let stops = (0..r.below(5))
            .map(|_| Stop {
                at: if r.below(9) == 0 {
                    r.number(wild)
                } else {
                    r.range(-0.2, 1.2)
                },
                color: r.color(),
            })
            .collect::<Vec<_>>();
        let shape = match r.below(4) {
            0 => GradientShape::Linear {
                start: r.point(wild),
                end: r.point(wild),
            },
            1 => GradientShape::Radial {
                center: r.point(wild),
                radius: r.point(wild),
            },
            2 => GradientShape::Conic {
                center: r.point(wild),
                angle: r.number(wild) * 5.0,
            },
            _ => Gradient::linear(r.rect(wild), r.number(wild) * 5.0, vec![]).shape,
        };
        let gradient = Gradient { shape, stops };
        let image = ImagePaint {
            image: &things.image,
            rect: r.rect(wild),
            opacity: r.range(-0.5, 1.5),
        };
        let paint: Paint = match r.below(6) {
            0 | 1 => (&gradient).into(),
            2 => image.into(),
            _ => r.color().into(),
        };
        let widths = std::array::from_fn(|_| (r.number(wild) * 0.2).floor());
        let style = [LineStyle::Solid, LineStyle::Dashed, LineStyle::Dotted][r.below(3)];
        let dash: Vec<f32> = (0..r.below(4)).map(|_| r.number(wild) * 0.3).collect();
        match r.below(18) {
            0 => p.save(),
            1 => p.restore(),
            2 => p.transform(&r.transform(wild)),
            3 => p.clip_rrect(&r.rrect(wild)),
            4 => p.clip_path(&r.path(wild), FillRule::EvenOdd),
            5 | 6 => p.fill_rrect(&r.rrect(wild), &paint),
            7 | 8 => {
                let widths = if r.below(2) == 0 {
                    widths
                } else {
                    [widths[0]; 4]
                };
                p.border(&r.rrect(wild), &Border { widths, style }, &paint);
            }
            9 | 10 => {
                let shadow = Shadow {
                    offset: r.point(wild) * 0.2,
                    blur: r.number(wild) * 0.4,
                    spread: r.number(wild) * 0.2,
                    color: r.color(),
                    inset: r.below(2) == 0,
                    covered: r.below(2) == 0,
                };
                p.shadow(&r.rrect(wild), &shadow);
            }
            11 => p.fill_path(&r.path(wild), FillRule::NonZero, &paint),
            12 | 13 => {
                let stroke = Stroke {
                    width: r.number(wild) * 0.2,
                    cap: [Cap::Butt, Cap::Round, Cap::Square][r.below(3)],
                    join: [Join::Miter, Join::Round, Join::Bevel][r.below(3)],
                    miter_limit: r.number(wild) * 0.2,
                    dash: &dash,
                    dash_offset: r.number(wild),
                };
                p.stroke_path(&r.path(wild), &stroke, &paint);
            }
            14 => {
                let run: [PlacedGlyph; 5] = std::array::from_fn(|_| PlacedGlyph {
                    mask: &things.glyph,
                    x: r.number(wild) as i32,
                    y: r.number(wild) as i32,
                });
                p.glyphs(&run, &paint);
            }
            15 if backdrop => p.backdrop_blur(&r.rrect(wild), r.number(wild) * 0.2),
            15 | 16 => p.push_layer(&Layer {
                bounds: r.rect(wild),
                opacity: r.range(-0.2, 1.4),
                blend: Blend::ALL[r.below(Blend::ALL.len())],
                blur: (r.number(wild) * 0.2 - 4.0).max(0.0),
            }),
            _ => p.pop_layer(),
        }
    }
}

const AREA: IRect = IRect::new(0, 0, 80, 64);

fn paint(renderer: &mut Renderer, area: IRect, draw: &dyn Fn(&mut dyn Painter)) -> Pixmap {
    let mut pixmap = Pixmap::new(AREA.width() as u32, AREA.height() as u32);
    pixmap.pixels_mut().fill(0xff30_60a0);
    draw(&mut renderer.paint(&mut pixmap, area));
    pixmap
}

#[test]
fn all_kernels_agree_and_nothing_panics() {
    let things = things();
    let mut renderers: Vec<Renderer> = Kernels::available().map(Renderer::with_kernels).collect();
    for seed in 0..4000 {
        let mut expected: Option<Pixmap> = None;
        for renderer in &mut renderers {
            let draw = |p: &mut dyn Painter| draw(p, seed, seed % 2 == 0, true, &things);
            let start = std::time::Instant::now();
            let pixmap = paint(renderer, AREA, &draw);
            if start.elapsed().as_millis() > 20 {
                eprintln!("SLOW {seed} {:?}", start.elapsed());
            }
            for p in pixmap.pixels() {
                let [r, g, b, a] = p.to_le_bytes();
                assert!(
                    r <= a && g <= a && b <= a,
                    "{seed}: {p:08x} is not premultiplied"
                );
            }
            match &expected {
                None => expected = Some(pixmap),
                Some(e) => assert!(e.pixels() == pixmap.pixels(), "{seed}"),
            }
        }
    }
}

#[test]
fn parts_equal_the_whole() {
    let things = things();
    let (mut a, mut b) = (Renderer::new(), Renderer::new());
    for seed in 0..3000 {
        let draw = |p: &mut dyn Painter| draw(p, seed, seed % 4 == 0, false, &things);
        let whole = paint(&mut a, AREA, &draw);
        let mut parts = Pixmap::new(AREA.width() as u32, AREA.height() as u32);
        parts.pixels_mut().fill(0xff30_60a0);
        let mut random = Random(seed + 1);
        let (x, y) = (random.below(80) as i32, random.below(64) as i32);
        for part in [
            IRect::new(0, 0, x, y),
            IRect::new(x, 0, 80 - x, y),
            IRect::new(0, y, x, 64 - y),
            IRect::new(x, y, 80 - x, 64 - y),
        ] {
            draw(&mut b.paint(&mut parts, part));
        }
        if parts.pixels() != whole.pixels() {
            let mut pairs = parts.pixels().iter().zip(whole.pixels());
            let i = pairs.position(|(a, b)| a != b).unwrap();
            let (a, b) = (parts.pixels()[i], whole.pixels()[i]);
            panic!(
                "{seed}, split at {x} {y}: {} {}: {a:08x} {b:08x}",
                i % 80,
                i / 80
            );
        }
    }
}

#[test]
fn opaque_pictures_stay_opaque() {
    let things = things();
    let mut renderer = Renderer::new();
    for seed in 0..1000 {
        let draw = |p: &mut dyn Painter| draw(p, seed, false, true, &things);
        let pixmap = paint(&mut renderer, AREA, &draw);
        assert!(pixmap.pixels().iter().all(|p| p >> 24 == 255), "{seed}");
    }
}
