//! Counts what frames take: `cargo run --release -p mosaic_gpu --example bench`.
//!
//! The window is the one of `mosaic_paint`'s benchmark, and at 3840 by 2160 there are four of them side by side.
//!
//! - Without an argument, it first shows what this crate itself needs: a device takes all calls and does nothing. Then it paints whole frames with the
//!   driver, in turns with `mosaic_paint`. The card says itself how long it worked, where it can.
//! - `start` begins ten times from nothing, without and with the shaders that the driver has kept, and shows the memory.
//! - With a part of a name, only frames that are called so are painted a thousand times without a driver, for programs that look at where time goes.

use std::num::NonZeroU32;
use std::path::Path as File;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use mosaic_gpu::device::{
    Buffer, BufferKind, Draw, Pass, Pipeline, PipelineInfo, Texture, TextureInfo,
};
use mosaic_gpu::{Canvas, Device, Gpu, Info, Load, Lost, Prepared, Renderer, Stats, Target};
use mosaic_paint::{
    Affine, Border, Color, FillRule, GlyphMask, GlyphRasterizer, IRect, Layer, Painter,
    ParallelRenderer, Path, Pixmap, PlacedGlyph, Point, RRect, Rect, Shadow,
};

mod measure;

use measure::{Samples, Timer, Watch, since};

/// What there is to paint on, in windows of 1920 by 1080.
#[derive(Clone, Copy)]
struct Screen {
    columns: i32,
    rows: i32,
}

const ONE: Screen = Screen {
    columns: 1,
    rows: 1,
};
const FOUR: Screen = Screen {
    columns: 2,
    rows: 2,
};

impl Screen {
    fn all(self) -> IRect {
        IRect::new(0, 0, self.columns * 1920, self.rows * 1080)
    }

    fn size(self) -> (u32, u32) {
        (self.columns as u32 * 1920, self.rows as u32 * 1080)
    }

    fn name(self) -> String {
        let (width, height) = self.size();
        format!("{width} x {height}")
    }
}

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

    /// All windows. The list of the first one has moved by `scroll`.
    fn frame(&self, p: &mut dyn Painter, screen: Screen, scroll: i32) {
        for i in 0..screen.columns * screen.rows {
            let at = (i % screen.columns * 1920, i / screen.columns * 1080);
            self.window(p, at, if i == 0 { scroll } else { 0 });
        }
    }

    /// A window with a bar, a list on the left, 60 cards with shadows and borders, and 400 pieces of text. The list has moved
    /// by `scroll`.
    fn window(&self, p: &mut dyn Painter, (left, top): (i32, i32), scroll: i32) {
        let part = |x: i32, y: i32, width: f32, height: f32| {
            Rect::new((left + x) as f32, (top + y) as f32, width, height)
        };
        p.fill_rect(part(0, 0, 1920.0, 1080.0), Color::rgb(243, 244, 246));
        p.fill_rect(part(0, 0, 1920.0, 56.0), Color::WHITE);
        p.fill_rect(part(0, 55, 1920.0, 1.0), Color::rgb(229, 231, 235));
        p.fill_rect(part(0, 56, 240.0, 1024.0), Color::rgb(17, 24, 39));
        let (light, dark) = (Color::rgb(209, 213, 219), Color::rgb(31, 41, 55));
        for i in 0..40 {
            self.run(p, left + 24, top + 90 + 24 * i - scroll, 18, false, light);
        }
        let border = Color::rgb(229, 231, 235);
        for i in 0..60 {
            let (x, y) = (left + 264 + i % 6 * 274, top + 80 + i / 6 * 100);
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

/// Its name, what changes, and how it is painted for the so manieth time.
type Frame<'a> = (
    &'static str,
    IRect,
    Box<dyn Fn(&mut dyn Painter, i32) + Sync + 'a>,
);

fn frames(app: &App, screen: Screen) -> Vec<Frame<'_>> {
    let all = screen.all();
    let whole = Rect::new(0.0, 0.0, all.right as f32, all.bottom as f32);
    let blurred = move |sigma: f32, height: f32| {
        move |p: &mut dyn Painter, _: i32| {
            app.frame(p, screen, 0);
            let part = Rect::new(0.0, 0.0, whole.right, height);
            p.backdrop_blur(&part.into(), sigma);
        }
    };
    vec![
        (
            "the same again",
            all,
            Box::new(move |p, _| app.frame(p, screen, 0)),
        ),
        (
            "a list scrolls",
            IRect::new(0, 56, 240, 1024),
            Box::new(move |p, i| app.frame(p, screen, i % 24)),
        ),
        (
            "one card",
            IRect::new(538, 180, 258, 84),
            Box::new(move |p, _| app.frame(p, screen, 0)),
        ),
        (
            "a box moves",
            IRect::new(264, 500, 400, 100),
            Box::new(move |p, i| {
                app.frame(p, screen, 0);
                let at = Rect::new(264.0 + (i % 300) as f32, 500.0, 100.0, 100.0);
                p.fill_rrect(&RRect::uniform(at, 12.0), &Color::rgb(239, 68, 68).into());
            }),
        ),
        (
            "all at half opacity",
            all,
            Box::new(move |p, _| {
                p.push_layer(&Layer {
                    opacity: 0.5,
                    ..Layer::new(whole)
                });
                app.frame(p, screen, 0);
                p.pop_layer();
            }),
        ),
        (
            "all blurred, sigma 6",
            all,
            Box::new(blurred(6.0, whole.bottom)),
        ),
        (
            "all blurred, sigma 30",
            all,
            Box::new(blurred(30.0, whole.bottom)),
        ),
        ("a blurred bar", all, Box::new(blurred(20.0, 56.0))),
    ]
}

/// Paints a frame that differs from the one before if `draw` does something with the number.
fn paint(
    r: &mut Renderer,
    target: Target,
    screen: Screen,
    part: IRect,
    draw: &mut dyn FnMut(&mut Canvas),
) -> Stats {
    let mut parts = vec![part];
    let (width, height) = screen.size();
    r.record(width, height, &mut parts, draw);
    r.finish(target, &parts, Load::Clear([0.0; 4]))
}

/// A picture to paint on: windows have none that somebody could look at.
fn target(r: &mut Renderer, screen: Screen) -> Target {
    let (width, height) = screen.size();
    let format = r.info().window;
    Target::Texture(r.device().texture(&TextureInfo::new(width, height, format)))
}

/// Waits until everything before it is painted.
fn finish(r: &mut Renderer, target: Target) {
    r.device().read(target, IRect::new(0, 0, 1, 1));
}

/// What this crate itself needs for frames.
fn alone(app: &App) -> Result<(), String> {
    let info = Info {
        max_texture: 16384,
        ..Info::default()
    };
    let mut nothing = Renderer::new(Box::new(Nothing { info, names: 0 }))?;
    let nowhere = target(&mut nothing, ONE);
    let start = Instant::now();
    let first = paint(&mut nothing, nowhere, ONE, ONE.all(), &mut |p| {
        app.frame(p, ONE, 0);
    });
    println!(
        "The first frame takes {:.3} ms without a driver, and {} bytes are sent\n",
        since(start),
        first.bytes
    );
    println!(
        "{:<22} {:>5} {:>6} {:>6} {:>9} {:>9} {:>9}  ms",
        "", "draws", "passes", "quads", "bytes", "overdraw", "blurring"
    );
    for (name, part, draw) in &frames(app, ONE) {
        let mut times = Samples::default();
        for i in 0..200 {
            let start = Instant::now();
            paint(&mut nothing, nowhere, ONE, *part, &mut |p| draw(p, i));
            // The first ones send what the next ones find.
            if i >= 20 {
                times.add(since(start));
            }
        }
        nothing.count_pixels(true);
        let stats = paint(&mut nothing, nowhere, ONE, *part, &mut |p| draw(p, 200));
        nothing.count_pixels(false);
        let area = (part.width() * part.height()) as f64;
        println!(
            "{name:<22} {:>5} {:>6} {:>6} {:>9} {:>9.2} {:>9.2}  {times}",
            stats.draws,
            stats.passes,
            stats.quads,
            stats.bytes,
            stats.pixels as f64 / area,
            stats.blurred as f64 / area,
        );
    }
    Ok(())
}

/// What frames took, in milliseconds.
#[derive(Default)]
struct Times {
    /// Until all commands are given to the driver.
    commands: Samples,
    /// By the clock of the card.
    card: Samples,
    /// Until the picture is there.
    whole: Samples,
    /// With `mosaic_paint`, on one thread and on four.
    one: Samples,
    four: Samples,
}

/// How many frames of a row don't count, because they send or compute what the next ones find.
const FIRST: i32 = 8;

/// Paints the same with the driver and with `mosaic_paint`.
struct Painters<'a> {
    gpu: &'a Gpu,
    timer: Option<Timer>,
    target: Target,
    screen: Screen,
    pixels: Pixmap,
    one: mosaic_paint::Renderer,
    four: ParallelRenderer,
}

impl<'a> Painters<'a> {
    fn new(gpu: &'a Gpu, screen: Screen) -> Result<Self, Lost> {
        let (width, height) = screen.size();
        Ok(Self {
            gpu,
            timer: Timer::new(gpu),
            target: gpu.with_renderer(|r| target(r, screen))?,
            screen,
            pixels: Pixmap::new(width, height),
            one: mosaic_paint::Renderer::new(),
            four: ParallelRenderer::new(4),
        })
    }

    /// So many frames with the driver, each after the one before is done, and at the earliest after `pace`.
    fn card(
        &self,
        (_, part, draw): &Frame,
        count: i32,
        pace: Duration,
        times: &mut Times,
    ) -> Result<(), Lost> {
        self.gpu.with_renderer(|r| {
            let mut next = Instant::now();
            for i in 0..count + FIRST {
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
                next = Instant::now() + pace;
                let start = Instant::now();
                if let Some(timer) = &self.timer {
                    timer.start();
                }
                paint(r, self.target, self.screen, *part, &mut |p| draw(p, i));
                if let Some(timer) = &self.timer {
                    timer.stop();
                }
                r.device().submit();
                let commands = since(start);
                let card = match &self.timer {
                    Some(timer) => timer.wait(),
                    None => {
                        finish(r, self.target);
                        None
                    }
                };
                if i >= FIRST {
                    times.commands.add(commands);
                    times.whole.add(since(start));
                    if let Some(card) = card {
                        times.card.add(card);
                    }
                }
            }
        })
    }

    /// So many frames with `mosaic_paint`.
    fn processor(
        &mut self,
        (_, part, draw): &Frame,
        count: i32,
        pace: Duration,
        times: &mut Times,
    ) {
        let mut next = Instant::now();
        for i in 0..=count {
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
            next = Instant::now() + pace;
            let start = Instant::now();
            draw(&mut self.one.paint(&mut self.pixels, *part), i);
            let one = since(start);
            let start = Instant::now();
            // With a pace, nobody is interested in it, and it would keep the processor awake for the other one.
            if pace.is_zero() {
                self.four.paint(&mut self.pixels, *part, &|p| draw(p, i));
            }
            // The first one computes masks.
            if i > 0 {
                times.one.add(one);
                if pace.is_zero() {
                    times.four.add(since(start));
                }
            }
        }
    }
}

/// Whole frames with the driver, in turns with `mosaic_paint`.
fn with_driver(app: &App) -> Result<(), String> {
    let gpu = Gpu::offscreen()?;
    let info = gpu.info();
    println!("\nThe driver is {} ({})", info.name, info.driver);
    if Timer::new(&gpu).is_none() {
        println!("It doesn't say how long the card works.");
    }
    let watch = Watch::new();
    // First as a display asks for them.
    for (what, pace) in [
        ("60 in a second", Duration::from_micros(16_667)),
        ("one after the other", Duration::ZERO),
    ] {
        for screen in [ONE, FOUR] {
            let frames = frames(app, screen);
            let mut all: Vec<Times> = frames.iter().map(|_| Times::default()).collect();
            let lost = |lost: Lost| lost.to_string();
            let mut painters = Painters::new(&gpu, screen).map_err(lost)?;
            let start = Instant::now();
            for _ in 0..5 {
                for (frame, times) in frames.iter().zip(&mut all) {
                    painters.card(frame, 12, pace, times).map_err(lost)?;
                    painters.processor(frame, 3, pace, times);
                }
            }
            let title = format!("{}, {what}", screen.name());
            println!(
                "\n{title:<36} {:<23} {:<23} {:<23} {:<23} its four threads",
                "commands", "the card", "until it is done", "mosaic_paint"
            );
            for (frame, times) in frames.iter().zip(&all) {
                println!(
                    "{:<36} {:<23} {:<23} {:<23} {:<23} {}",
                    frame.0, times.commands, times.card, times.whole, times.one, times.four
                );
            }
            println!("nvidia-smi: {}", watch.since(start));
            gpu.with_renderer(|r| free(r, painters.target))
                .map_err(lost)?;
        }
    }
    Ok(())
}

fn free(r: &mut Renderer, target: Target) {
    if let Target::Texture(texture) = target {
        r.device().free_texture(texture);
    }
}

/// The steps of a program that begins, in milliseconds, and its memory after the second one and at the end, in megabytes: its share, its own, and that on
/// the card.
fn once(how: &str, screen: Screen) -> Result<(), String> {
    let app = App::new();
    let mut steps = Vec::new();
    let mut memory = Vec::new();
    let mut look = || {
        let (share, own) = measure::memory().unwrap_or((f64::NAN, f64::NAN));
        memory.extend([share, own, measure::memory_on_card().unwrap_or(f64::NAN)]);
    };
    // Everything, everything again, and then something for which other shaders are needed.
    let frames = frames(&app, screen);
    let order = [&frames[0], &frames[0], &frames[6]];
    if how == "paint" {
        let start = Instant::now();
        let mut renderer = mosaic_paint::Renderer::new();
        let (width, height) = screen.size();
        let mut pixels = Pixmap::new(width, height);
        // There is nothing to prepare.
        steps.extend([0.0, since(start)]);
        look();
        for frame in order {
            let start = Instant::now();
            (frame.2)(&mut renderer.paint(&mut pixels, frame.1), 0);
            steps.push(since(start));
        }
        look();
    } else {
        // What another thread does, and then what the thread that paints does.
        let start = Instant::now();
        let prepared = (how == "prepared").then(|| {
            let work = || Prepared::new(None, true, &AtomicBool::new(false));
            std::thread::scope(|s| s.spawn(work).join())
        });
        steps.push(since(start));
        let start = Instant::now();
        let gpu = match prepared {
            Some(prepared) => Gpu::offscreen_prepared(prepared.map_err(|_| "it has panicked")??)?,
            None => Gpu::offscreen()?,
        };
        steps.push(since(start));
        look();
        gpu.with_renderer(|r| {
            let target = target(r, screen);
            for frame in order {
                let start = Instant::now();
                paint(r, target, screen, frame.1, &mut |p| (frame.2)(p, 0));
                finish(r, target);
                steps.push(since(start));
            }
            // As many as may be on their way at once have memory of their own.
            for i in 0..8 {
                paint(r, target, screen, frames[6].1, &mut |p| (frames[6].2)(p, i));
                finish(r, target);
            }
        })
        .map_err(|lost| lost.to_string())?;
        look();
    }
    steps.extend(memory);
    let words: Vec<_> = steps.iter().map(f64::to_string).collect();
    println!("{}", words.join(" "));
    Ok(())
}

/// Runs this program again and again, each time from nothing.
fn starts() -> Result<(), String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let folder = std::env::temp_dir().join(format!("mosaic-bench-{}", std::process::id()));
    let begin = |how: &str, screen: Screen, cache: &File| {
        let columns = screen.columns.to_string();
        let done = Command::new(&program)
            .args(["once", how, &columns])
            // Where the drivers of NVIDIA and Mesa keep shaders.
            .env("__GL_SHADER_DISK_CACHE", "1")
            .env("__GL_SHADER_DISK_CACHE_PATH", cache)
            .env("MESA_SHADER_CACHE_DIR", cache)
            .output()
            .map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&done.stdout);
        let numbers: Vec<f64> = text.split_whitespace().flat_map(str::parse).collect();
        if numbers.len() == 11 {
            Ok(numbers)
        } else {
            Err(String::from_utf8_lossy(&done.stderr).into_owned())
        }
    };
    let rows = [
        ("the card, nothing is kept", "card", true),
        ("the card, the driver has kept shaders", "card", false),
        ("prepared by a thread, nothing is kept", "prepared", true),
        ("prepared, the driver has kept shaders", "prepared", false),
        ("mosaic_paint", "paint", false),
    ];
    for screen in [ONE, FOUR] {
        let mut all = vec![vec![Samples::default(); 11]; rows.len()];
        for i in 0..10 {
            for (k, (_, how, is_new)) in rows.iter().enumerate() {
                let cache = folder.join(format!("{}-{i}-{how}", screen.columns));
                if *is_new {
                    std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
                }
                let numbers = begin(how, screen, &cache)?;
                for (samples, number) in all[k].iter_mut().zip(numbers) {
                    samples.add(number);
                }
            }
        }
        println!(
            "\n{:<38} {:<18} {:<18} {:<18} {:<18} {:<18} MB, own MB and on the card: at first, at the end",
            screen.name(),
            "another thread",
            "connecting",
            "the first frame",
            "the second",
            "the first blur",
        );
        for ((name, ..), samples) in rows.iter().zip(&all) {
            print!("{name:<38}");
            for step in &samples[..5] {
                print!(" {step:<18}");
            }
            for memory in &samples[5..] {
                print!(" {:>5.0}", memory.middle());
            }
            println!();
        }
    }
    // Whatever is left is in the folder for such things.
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("start") => return starts(),
        Some("once") => {
            let how = args.next().unwrap_or_default();
            let is_one = args.next().as_deref() == Some("1");
            return once(&how, if is_one { ONE } else { FOUR });
        }
        Some(name) => {
            let app = App::new();
            let info = Info {
                max_texture: 16384,
                ..Info::default()
            };
            let mut nothing = Renderer::new(Box::new(Nothing { info, names: 0 }))?;
            let nowhere = target(&mut nothing, ONE);
            for (_, part, draw) in frames(&app, ONE).iter().filter(|f| f.0.contains(name)) {
                for i in 0..1000 {
                    paint(&mut nothing, nowhere, ONE, *part, &mut |p| draw(p, i));
                }
            }
            return Ok(());
        }
        None => {}
    }
    let app = App::new();
    alone(&app)?;
    if let Err(reason) = with_driver(&app) {
        println!("There is no driver: {reason}");
    }
    Ok(())
}
