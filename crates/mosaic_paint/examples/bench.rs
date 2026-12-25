//! Measures how fast the renderer is: `cargo run --release --example bench [KERNELS]`.
//!
//! Every number is the best of many runs on one thread, except where it says otherwise.

use std::hint::black_box;
use std::time::Instant;

use mosaic_paint::kernels::Kernels;
use mosaic_paint::{
    Affine, Border, Color, FillRule, GlyphMask, GlyphRasterizer, Gradient, IRect, Image, Layer,
    Order, Painter, ParallelRenderer, Path, Pixmap, PlacedGlyph, Point, RRect, Rect, Renderer,
    Shadow, Stop, Stroke, Target,
};

const LETTERS: [&str; 6] = [
    "M20 0L280 700H400L660 0H535L470 185H205L142 0ZM238 285H437L340 575Z",
    "M80 0V700H190V0Z",
    "M560 380V0H450V70C415 20 360-10 290-10C150-10 50 95 50 245C50 395 150 500 290 500C360 500 415 470 450 415V490H560ZM305 85C390 85 455 150 455 245C455 340 390 405 305 405C220 405 160 340 160 245C160 150 220 85 305 85Z",
    "M80 0V500H190V430C225 480 280 510 350 510C460 510 530 430 530 310V0H420V290C420 370 385 415 320 415C240 415 190 355 190 260V0Z",
    "M250 0C130 0 100 60 100 150V400H20V500H100V650H210V500H330V400H210V160C210 115 225 100 270 100H330V0Z",
    "M50 250C50 100 150-10 300-10C450-10 550 100 550 250C550 400 450 510 300 510C150 510 50 400 50 250ZM160 250C160 345 215 410 300 410C385 410 440 345 440 250C440 155 385 90 300 90C215 90 160 155 160 250Z",
];

/// The best time of a call, in milliseconds.
fn best(mut f: impl FnMut()) -> f64 {
    let mut best = f64::MAX;
    let begin = Instant::now();
    let mut runs = 0;
    while runs < 10 || begin.elapsed().as_millis() < 400 {
        let start = Instant::now();
        f();
        best = best.min(start.elapsed().as_secs_f64() * 1000.0);
        runs += 1;
    }
    best
}

struct App {
    glyphs: Vec<GlyphMask>,
}

impl App {
    fn new() -> Self {
        let mut rasterizer = GlyphRasterizer::new();
        let mut glyphs = Vec::new();
        for size in [14.0, 20.0] {
            for letter in LETTERS {
                let path = Path::from_svg(letter).expect("valid path");
                let m = Affine::scale(size / 1000.0, -size / 1000.0);
                glyphs.push(rasterizer.mask(&path, &m, FillRule::NonZero));
            }
        }
        Self { glyphs }
    }

    fn run(&self, p: &mut dyn Painter, x: i32, y: i32, letters: usize, large: bool, color: Color) {
        let set = if large {
            &self.glyphs[6..]
        } else {
            &self.glyphs[..6]
        };
        let advance = if large { 12 } else { 8 };
        let placed: [PlacedGlyph; 32] = std::array::from_fn(|i| PlacedGlyph {
            mask: &set[(i * 5 + x as usize) % set.len()],
            x: x + i as i32 * advance,
            y,
        });
        p.glyphs(&placed[..letters.min(32)], &color.into());
    }

    /// A window with a bar, a list on the left, 60 cards with shadows and borders, and 400 pieces of text.
    fn frame(&self, p: &mut dyn Painter) {
        p.fill_rect(
            Rect::new(0.0, 0.0, 1920.0, 1080.0),
            Color::rgb(243, 244, 246),
        );
        p.fill_rect(Rect::new(0.0, 0.0, 1920.0, 56.0), Color::WHITE);
        p.fill_rect(Rect::new(0.0, 55.0, 1920.0, 1.0), Color::rgb(229, 231, 235));
        p.fill_rect(Rect::new(0.0, 56.0, 240.0, 1024.0), Color::rgb(17, 24, 39));
        let (light, dark) = (Color::rgb(209, 213, 219), Color::rgb(31, 41, 55));
        for i in 0..40 {
            self.run(p, 24, 90 + 24 * i, 18, false, light);
        }
        let border = Color::rgb(229, 231, 235);
        for i in 0..60 {
            let (x, y) = (264 + i % 6 * 274, 80 + i / 6 * 100);
            let card = RRect::uniform(Rect::new(x as f32, y as f32, 258.0, 84.0), 10.0);
            let shadow = Shadow {
                offset: Point::new(0.0, 2.0),
                blur: 8.0,
                color: Color::rgba(0, 0, 0, 30),
                covered: true,
                ..Shadow::default()
            };
            p.shadow(&card, &shadow);
            p.fill_rrect(&card.inset(0.5, 0.5, 0.5, 0.5), &Color::WHITE.into());
            p.border(&card, &Border::solid(1.0), &border.into());
            let dot = RRect::uniform(
                Rect::new(x as f32 + 14.0, y as f32 + 14.0, 32.0, 32.0),
                16.0,
            );
            p.fill_rrect(&dot, &Color::rgb(99, 102, 241).into());
            self.run(p, x + 58, y + 34, 12, true, dark);
            for line in 0..5 {
                let (column, row) = (line % 2, line / 2);
                self.run(p, x + 58 + column * 100, y + 52 + row * 12, 11, false, dark);
            }
        }
    }
}

fn main() {
    let name = std::env::args().nth(1);
    let k = match &name {
        None => Kernels::best(),
        Some(name) => {
            let found = Kernels::available().find(|k| k.name() == name.as_str());
            let Some(k) = found else {
                eprintln!("these kernels are not available: {name}");
                std::process::exit(1);
            };
            k
        }
    };
    println!("kernels: {}", k.name());
    let mut renderer = Renderer::with_kernels(k);
    let mut pixmap = Pixmap::new(1920, 1080);
    let area = pixmap.bounds();
    let app = App::new();

    // The first frame computes everything that is kept.
    let start = Instant::now();
    app.frame(&mut renderer.paint(&mut pixmap, area));
    let first = start.elapsed().as_secs_f64() * 1000.0;
    println!("app frame, the first:            {first:8.3} ms");
    let time = best(|| app.frame(&mut renderer.paint(&mut pixmap, area)));
    println!("app frame, 1920x1080:            {time:8.3} ms");
    // The memory of a window: blue first, and rows that are longer than the picture is wide.
    let mut memory = vec![0; 1984 * 1080];
    let mut window = Target::new(&mut memory, 1920, 1080, 1984, Order::Bgra).expect("size");
    let time = best(|| app.frame(&mut renderer.paint(window.reborrow(), area)));
    println!("app frame, blue first:           {time:8.3} ms");
    if std::env::args().nth(2).is_some() {
        // Only this, over and over, for profilers.
        (0..1000).for_each(|_| app.frame(&mut renderer.paint(&mut pixmap, area)));
        return;
    }
    let part = IRect::new(538, 180, 258, 84);
    let time = best(|| app.frame(&mut renderer.paint(&mut pixmap, part)));
    println!("app frame, one card of it:       {time:8.3} ms");
    for threads in [2, 4] {
        let mut parallel = ParallelRenderer::with_kernels(threads, k);
        let time = best(|| parallel.paint(&mut pixmap, area, &|p| app.frame(p)));
        println!("app frame, {threads} threads:            {time:8.3} ms");
    }

    let gigapixels = |time: f64| f64::from(1920 * 1080) / time / 1e6;
    let all = Rect::new(0.0, 0.0, 1920.0, 1080.0);
    let mut fill = |name: &str, draw: &dyn Fn(&mut dyn Painter)| {
        let time = best(|| draw(&mut renderer.paint(&mut pixmap, area)));
        println!("{name:<32} {time:8.3} ms {:6.2} Gpx/s", gigapixels(time));
    };
    fill("opaque color:", &|p| p.fill_rect(all, Color::WHITE));
    fill("translucent color:", &|p| {
        p.fill_rect(all, Color::rgba(9, 99, 200, 100))
    });
    let stops = || {
        let stop = |at, color| Stop { at, color };
        vec![
            stop(0.0, Color::rgb(244, 63, 94)),
            stop(1.0, Color::rgb(59, 130, 246)),
        ]
    };
    let gradients = [
        ("vertical gradient:", Gradient::linear(all, 180.0, stops())),
        ("diagonal gradient:", Gradient::linear(all, 30.0, stops())),
        (
            "radial gradient:",
            Gradient::radial(all.center(), 900.0, stops()),
        ),
        (
            "conic gradient:",
            Gradient::conic(all.center(), 0.0, stops()),
        ),
    ];
    for (name, gradient) in &gradients {
        fill(name, &|p| p.fill_rrect(&all.into(), &gradient.into()));
    }
    let photo = (0..960 * 540).map(|i: u32| i.wrapping_mul(0x9e37_79b9) | 0xff00_0000);
    let photo = Pixmap::from_pixels(960, 540, photo.collect()).expect("size");
    let photo = Image::new(photo);
    fill("image, twice as large:", &|p| p.image(&photo, all, 1.0));
    let time = best(|| {
        let mut canvas = renderer.paint(window.reborrow(), area);
        canvas.image(&photo, all, 1.0);
    });
    let name = "the same, blue first:";
    println!("{name:<32} {time:8.3} ms {:6.2} Gpx/s", gigapixels(time));
    let mut fill = |name: &str, draw: &dyn Fn(&mut dyn Painter)| {
        let time = best(|| draw(&mut renderer.paint(&mut pixmap, area)));
        println!("{name:<32} {time:8.3} ms {:6.2} Gpx/s", gigapixels(time));
    };
    fill("layer with opacity:", &|p| {
        p.push_layer(&Layer {
            opacity: 0.5,
            ..Layer::new(all)
        });
        p.fill_rect(all, Color::BLACK);
        p.pop_layer();
    });
    for sigma in [2.0, 6.0, 30.0] {
        fill(&format!("backdrop blur of {sigma}:"), &|p| {
            p.backdrop_blur(&all.into(), sigma)
        });
    }

    let mut each = |name: &str, n: i32, draw: &dyn Fn(&mut dyn Painter)| {
        let time = best(|| {
            let mut canvas = renderer.paint(&mut pixmap, area);
            for _ in 0..n {
                draw(&mut canvas);
            }
        });
        println!("{name:<32} {:8.3} us", time * 1000.0 / f64::from(n));
    };
    let shape = RRect::uniform(Rect::new(100.0, 100.0, 258.0, 84.0), 10.0);
    each("rounded rectangle 258x84:", 100, &|p| {
        p.fill_rrect(&shape, &Color::WHITE.into())
    });
    each("its border:", 100, &|p| {
        p.border(&shape, &Border::solid(1.0), &Color::BLACK.into())
    });
    for blur in [8.0, 40.0, 100.0] {
        let shadow = Shadow {
            blur,
            color: Color::rgba(0, 0, 0, 40),
            ..Shadow::default()
        };
        each(&format!("its shadow, blur {blur}:"), 20, &|p| {
            p.shadow(&shape, &shadow)
        });
    }
    let heart =
        "M12 21C12 21 3 14.5 3 8.5A4.5 4.5 0 0 1 12 6.5A4.5 4.5 0 0 1 21 8.5C21 14.5 12 21 12 21Z";
    let heart = Path::from_svg(heart).expect("valid path");
    each("icon of 24 pixels:", 100, &|p| {
        p.fill_path(&heart, FillRule::NonZero, &Color::BLACK.into());
    });
    each("its outline:", 100, &|p| {
        p.stroke_path(&heart, &Stroke::new(2.0), &Color::BLACK.into());
    });
    let time = best(|| {
        let mut canvas = renderer.paint(&mut pixmap, area);
        for i in 0..1000 {
            app.run(&mut canvas, 10 + i % 7, 20 + i, 32, false, Color::BLACK);
        }
    });
    println!(
        "glyphs of 14 pixels:             {:8.1} million/s",
        32_000.0 / time / 1000.0
    );
    let mut rasterizer = GlyphRasterizer::new();
    let paths: Vec<Path> = LETTERS.iter().filter_map(|l| Path::from_svg(l)).collect();
    let time = best(|| {
        for path in &paths {
            let m = Affine::scale(0.014, -0.014);
            black_box(rasterizer.mask(path, &m, FillRule::NonZero));
        }
    });
    println!(
        "rasterizing one of them:         {:8.3} us",
        time * 1000.0 / paths.len() as f64
    );
}
