//! Counts what frames take: `cargo run --release -p mosaic_gpu --example bench`.
//!
//! The window is the one of `mosaic_paint`'s benchmark. Times are those of the processor. Without a driver, which is what
//! this crate itself needs, a device takes all calls and does nothing. With one, they include the driver, and with one that
//! is only software, painting too, as far as it doesn't happen in other threads. With a part of a name as an argument, only
//! frames that are called so are painted a thousand times without a driver, for programs that look at where time goes.

use std::num::NonZeroU32;
use std::time::Instant;

use mosaic_gpu::device::{
    Buffer, BufferKind, Draw, Pass, Pipeline, PipelineInfo, Texture, TextureInfo,
};
use mosaic_gpu::{Canvas, Device, Gpu, Info, Load, Renderer, Stats, Target};
use mosaic_paint::{
    Affine, Border, Color, FillRule, GlyphMask, GlyphRasterizer, IRect, Layer, Painter, Path,
    PlacedGlyph, Point, RRect, Rect, Shadow,
};

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;

const LETTERS: [&str; 6] = [
    "M20 0L280 700H400L660 0H535L470 185H205L142 0ZM238 285H437L340 575Z",
    "M80 0V700H190V0Z",
    "M560 380V0H450V70C415 20 360-10 290-10C150-10 50 95 50 245C50 395 150 500 290 500C360 500 415 470 450 415V490H560ZM305 85C390 85 455 150 455 245C455 340 390 405 305 405C220 405 160 340 160 245C160 150 220 85 305 85Z",
    "M80 0V500H190V430C225 480 280 510 350 510C460 510 530 430 530 310V0H420V290C420 370 385 415 320 415C240 415 190 355 190 260V0Z",
    "M250 0C130 0 100 60 100 150V400H20V500H100V650H210V500H330V400H210V160C210 115 225 100 270 100H330V0Z",
    "M50 250C50 100 150-10 300-10C450-10 550 100 550 250C550 400 450 510 300 510C150 510 50 400 50 250ZM160 250C160 345 215 410 300 410C385 410 440 345 440 250C440 155 385 90 300 90C215 90 160 155 160 250Z",
];

/// Takes everything and does nothing.
struct Nothing {
    info: Info,
    names: u32,
}

impl Nothing {
    fn name(&mut self) -> NonZeroU32 {
        self.names += 1;
        NonZeroU32::new(self.names).expect("not that many")
    }
}

impl Device for Nothing {
    fn info(&self) -> &Info {
        &self.info
    }
    fn is_lost(&mut self) -> bool {
        false
    }
    fn check(&mut self) -> Option<String> {
        None
    }
    fn buffer(&mut self, _: BufferKind, _: u32) -> Buffer {
        Buffer(self.name())
    }
    fn write_buffer(&mut self, _: Buffer, _: u32, _: &[u8]) {}
    fn free_buffer(&mut self, _: Buffer) {}
    fn texture(&mut self, _: &TextureInfo) -> Texture {
        Texture(self.name())
    }
    fn size(&mut self, _: Texture) -> Option<(u32, u32)> {
        None
    }
    fn write_texture(&mut self, _: Texture, _: u32, _: IRect, _: &[u8]) {}
    fn make_mipmaps(&mut self, _: Texture) {}
    fn free_texture(&mut self, _: Texture) {}
    fn pipeline(&mut self, _: &PipelineInfo) -> Result<Pipeline, String> {
        Ok(Pipeline(self.name()))
    }
    fn free_pipeline(&mut self, _: Pipeline) {}
    fn begin(&mut self, _: &Pass) {}
    fn draw(&mut self, _: &Draw) {}
    fn end(&mut self) {}
    fn copy(&mut self, _: Target, _: IRect, _: Target, _: (i32, i32)) {}
    fn read(&mut self, _: Target, _: IRect) -> Vec<u32> {
        Vec::new()
    }
    fn submit(&mut self) {}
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

    /// A window with a bar, a list on the left, 60 cards with shadows and borders, and 400 pieces of text. The list has moved
    /// by `scroll`.
    fn frame(&self, p: &mut dyn Painter, scroll: i32) {
        p.fill_rect(
            Rect::new(0.0, 0.0, 1920.0, 1080.0),
            Color::rgb(243, 244, 246),
        );
        p.fill_rect(Rect::new(0.0, 0.0, 1920.0, 56.0), Color::WHITE);
        p.fill_rect(Rect::new(0.0, 55.0, 1920.0, 1.0), Color::rgb(229, 231, 235));
        p.fill_rect(Rect::new(0.0, 56.0, 240.0, 1024.0), Color::rgb(17, 24, 39));
        let (light, dark) = (Color::rgb(209, 213, 219), Color::rgb(31, 41, 55));
        for i in 0..40 {
            self.run(p, 24, 90 + 24 * i - scroll, 18, false, light);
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

type Frame<'a> = (&'a str, IRect, &'a dyn Fn(&mut dyn Painter, i32));

/// Paints a frame that differs from the one before if `draw` does something with the number.
fn paint(
    r: &mut Renderer,
    target: Target,
    part: IRect,
    draw: &mut dyn FnMut(&mut Canvas),
) -> Stats {
    let mut parts = vec![part];
    r.record(WIDTH, HEIGHT, &mut parts, draw);
    r.finish(target, &parts, Load::Clear([0.0; 4]))
}

/// The least time of a frame in milliseconds, and what the last one took.
fn measure(r: &mut Renderer, target: Target, frame: &Frame) -> (f64, Stats) {
    let mut best = f64::MAX;
    let begin = Instant::now();
    let mut i = 0;
    while i < 20 || begin.elapsed().as_millis() < 300 {
        let start = Instant::now();
        paint(r, target, frame.1, &mut |p| (frame.2)(p, i));
        best = best.min(start.elapsed().as_secs_f64() * 1000.0);
        r.device().submit();
        if i % 4 == 0 {
            // Otherwise a driver that is only software would have to wait at some time.
            r.device().read(target, IRect::new(0, 0, 1, 1));
        }
        i += 1;
    }
    r.count_pixels(true);
    let stats = paint(r, target, frame.1, &mut |p| (frame.2)(p, i));
    r.count_pixels(false);
    (best, stats)
}

fn main() -> Result<(), String> {
    let app = App::new();
    let all = IRect::new(0, 0, WIDTH as i32, HEIGHT as i32);
    let whole = Rect::new(0.0, 0.0, 1920.0, 1080.0);
    let frames: [Frame; 8] = [
        ("the same again", all, &|p, _| app.frame(p, 0)),
        ("a list scrolls", IRect::new(0, 56, 240, 1024), &|p, i| {
            app.frame(p, i % 24);
        }),
        ("one card", IRect::new(538, 180, 258, 84), &|p, _| {
            app.frame(p, 0);
        }),
        ("a box moves", IRect::new(264, 500, 400, 100), &|p, i| {
            app.frame(p, 0);
            let at = Rect::new(264.0 + (i % 300) as f32, 500.0, 100.0, 100.0);
            p.fill_rrect(&RRect::uniform(at, 12.0), &Color::rgb(239, 68, 68).into());
        }),
        ("all at half opacity", all, &|p, _| {
            p.push_layer(&Layer {
                opacity: 0.5,
                ..Layer::new(whole)
            });
            app.frame(p, 0);
            p.pop_layer();
        }),
        ("all blurred, sigma 6", all, &|p, _| {
            app.frame(p, 0);
            p.backdrop_blur(&whole.into(), 6.0);
        }),
        ("all blurred, sigma 30", all, &|p, _| {
            app.frame(p, 0);
            p.backdrop_blur(&whole.into(), 30.0);
        }),
        ("a blurred bar", all, &|p, _| {
            app.frame(p, 0);
            p.backdrop_blur(&Rect::new(0.0, 0.0, 1920.0, 56.0).into(), 20.0);
        }),
    ];

    let info = Info {
        max_texture: 16384,
        ..Info::default()
    };
    let mut nothing = Renderer::new(Box::new(Nothing { info, names: 0 }))?;
    let texture = TextureInfo::new(WIDTH, HEIGHT, Default::default());
    let nowhere = Target::Texture(nothing.device().texture(&texture));
    let start = Instant::now();
    let first = paint(&mut nothing, nowhere, all, &mut |p| app.frame(p, 0));
    let time = start.elapsed().as_secs_f64() * 1000.0;
    if let Some(name) = std::env::args().nth(1) {
        for frame in frames.iter().filter(|f| f.0.contains(&name)) {
            for i in 0..1000 {
                paint(&mut nothing, nowhere, frame.1, &mut |p| (frame.2)(p, i));
            }
        }
        return Ok(());
    }
    println!(
        "The first frame takes {time:.3} ms without a driver, and {} bytes are sent",
        first.bytes
    );

    // Windows have no picture to read, so it is painted on a texture.
    let gpu = Gpu::offscreen();
    match &gpu {
        Ok(gpu) => println!("The driver is {} ({})", gpu.info().name, gpu.info().driver),
        Err(reason) => println!("There is no driver: {reason}"),
    }
    let driver = |name: &str, frame: &Frame, best: f64, stats: Stats| {
        let area = (frame.1.width() * frame.1.height()) as f64;
        let with = gpu.as_ref().map(|gpu| {
            gpu.with_renderer(|r| {
                let target = Target::Texture(r.device().texture(&texture));
                paint(r, target, all, &mut |p| app.frame(p, 0));
                let (time, _) = measure(r, target, frame);
                if let Target::Texture(texture) = target {
                    r.device().free_texture(texture);
                }
                format!("{time:8.3}")
            })
        });
        println!(
            "{name:<22} {:>5} {:>6} {:>6} {:>9} {:>9.2} {:>9.2} {best:>9.3} {:>9}",
            stats.draws,
            stats.passes,
            stats.quads,
            stats.bytes,
            stats.pixels as f64 / area,
            stats.blurred as f64 / area,
            with.map_or_else(|_| String::new(), |t| t.unwrap_or_default()),
        );
    };
    println!(
        "\n{:<22} {:>5} {:>6} {:>6} {:>9} {:>9} {:>9} {:>9} {:>9}",
        "", "draws", "passes", "quads", "bytes", "overdraw", "blurring", "ms", "driver ms"
    );
    for frame in &frames {
        let (best, stats) = measure(&mut nothing, nowhere, frame);
        driver(frame.0, frame, best, stats);
    }
    Ok(())
}
