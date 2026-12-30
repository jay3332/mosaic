//! Frames that follow each other: painting parts, sending only what has changed, and using memory again.

mod common;
#[allow(dead_code)]
#[path = "../../mosaic_paint/tests/random/mod.rs"]
mod random;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use common::compare;
use mosaic_gpu::device::{Format, TextureInfo};
use mosaic_gpu::{Canvas, Gpu, Load, Lost, Stats, Target};
use mosaic_paint::{
    Affine, Blend, Border, Color, FillRule, GlyphMask, GlyphRasterizer, Gradient, IRect, Image,
    Layer, Paint, Painter, Path, Pixmap, PlacedGlyph, Point, RRect, Rect, Renderer, Shadow, Stop,
    Stroke,
};
use random::Random;

struct Counting;

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
    /// What this thread has now. Other tests run at the same time, so the memory of the process says little.
    static BYTES: Cell<isize> = const { Cell::new(0) };
}

fn count(more: usize, less: usize) {
    BYTES.with(|n| n.set(n.get() + more as isize - less as isize));
}

// SAFETY: the system's allocator does the work.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.with(|n| n.set(n.get() + 1));
        count(layout.size(), 0);
        // SAFETY: the caller promises the same.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        count(0, layout.size());
        // SAFETY: the caller promises the same.
        unsafe { System.dealloc(p, layout) }
    }

    unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATIONS.with(|n| n.set(n.get() + 1));
        count(size, layout.size());
        // SAFETY: the caller promises the same.
        unsafe { System.realloc(p, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

/// Something of everything.
struct Things {
    letter: Path,
    glyphs: Vec<GlyphMask>,
    image: Image,
    small: Image,
    gradient: Gradient,
}

impl Things {
    fn new() -> Self {
        let mut letter = Path::new();
        letter.move_to(Point::new(0.0, 0.0));
        letter.cubic_to(
            Point::new(30.0, -40.0),
            Point::new(60.0, 40.0),
            Point::new(90.0, 0.0),
        );
        letter.line_to(Point::new(45.0, 60.0));
        letter.close();
        let mut rasterizer = GlyphRasterizer::new();
        let glyphs = [0.1, 0.12, 0.14, 0.16]
            .map(|s| rasterizer.mask(&letter, &Affine::scale(s, s), FillRule::NonZero));
        let picture = |n: u32| {
            let color = |i: u32| 0xff00_0000 | (i * 7 % 256) << 8 | (i / n * 255 / n);
            Image::new(Pixmap::from_pixels(n, n, (0..n * n).map(color).collect()).unwrap())
        };
        Self {
            letter,
            glyphs: glyphs.into(),
            image: picture(700),
            small: picture(24),
            gradient: Gradient::linear(
                Rect::new(20.0, 20.0, 180.0, 90.0),
                115.0,
                vec![
                    Stop::new(0.0, Color::hex(0x6366f1ff)),
                    Stop::new(0.4, Color::hex(0xec4899ff)),
                    Stop::new(1.0, Color::hex(0xf59e0bff)),
                ],
            ),
        }
    }

    /// Only one thing depends on the time.
    fn draw(&self, p: &mut dyn Painter, time: f32) {
        let all = Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32);
        p.fill_rect(all, Color::hex(0xf3f4f6ff));
        let card = RRect::uniform(Rect::new(20.0, 20.0, 180.0, 90.0), 12.0);
        p.shadow(
            &card,
            &Shadow {
                offset: Point::new(0.0, 4.0),
                blur: 12.0,
                color: Color::hex(0x00000060),
                ..Shadow::default()
            },
        );
        p.fill_rrect(&card, &Paint::Gradient(&self.gradient));
        p.border(&card, &Border::solid(2.0), &Color::hex(0x111827ff).into());
        p.image(&self.image, Rect::new(210.0, 20.0, 90.0, 90.0), 0.9);
        p.image(&self.small, Rect::new(30.0, 30.0, 24.0, 24.0), 1.0);
        let glyphs: [PlacedGlyph; 12] = std::array::from_fn(|i| PlacedGlyph {
            mask: &self.glyphs[i % 4],
            x: 60 + 11 * i as i32,
            y: 50,
        });
        p.glyphs(&glyphs, &Color::WHITE.into());
        p.save();
        p.transform(&Affine::translate(30.0, 160.0));
        p.fill_path(
            &self.letter,
            FillRule::NonZero,
            &Color::hex(0x10b981ff).into(),
        );
        p.stroke_path(&self.letter, &Stroke::new(3.0), &Color::BLACK.into());
        p.restore();
        p.push_layer(&Layer {
            opacity: 0.6,
            blend: Blend::Multiply,
            ..Layer::new(Rect::new(120.0, 80.0, 100.0, 100.0))
        });
        p.fill_rrect(
            &RRect::circle(Point::new(170.0, 130.0), 40.0),
            &Color::hex(0xef4444ff).into(),
        );
        p.pop_layer();
        let bar = RRect::uniform(Rect::new(180.0, 150.0, 120.0, 70.0), 16.0);
        p.backdrop_blur(&bar, 6.0);
        p.fill_rrect(&bar, &Color::hex(0xffffff80).into());
        p.push_layer(&Layer {
            blur: 3.0,
            ..Layer::new(Rect::new(20.0, 200.0, 60.0, 30.0))
        });
        p.fill_rect(Rect::new(25.0, 205.0, 40.0, 20.0), Color::hex(0x3b82f6ff));
        p.pop_layer();
        // Behind the bar for some time.
        let dot = Point::new(100.0 + time * 10.0, 140.0 + time * 2.0);
        p.fill_rrect(&RRect::circle(dot, 9.0), &Color::hex(0x7c3aedff).into());
    }
}

/// Paints as windows do, but keeps the picture where it can be read.
fn paint(
    gpu: &Gpu,
    target: Target,
    parts: &mut Vec<IRect>,
    draw: &mut dyn FnMut(&mut Canvas),
) -> Stats {
    gpu.with_renderer(|r| {
        r.record(WIDTH, HEIGHT, parts, draw);
        r.finish(target, parts, Load::Clear([0.0; 4]))
    })
    .unwrap()
}

fn target(gpu: &Gpu) -> Target {
    let info = TextureInfo::new(WIDTH, HEIGHT, Format::Rgba8);
    Target::Texture(gpu.with_renderer(|r| r.device().texture(&info)).unwrap())
}

fn read(gpu: &Gpu, target: Target) -> Pixmap {
    let all = IRect::new(0, 0, WIDTH as i32, HEIGHT as i32);
    let pixels = gpu.with_renderer(|r| r.device().read(target, all)).unwrap();
    Pixmap::from_pixels(WIDTH, HEIGHT, pixels).unwrap()
}

#[test]
fn parts_are_like_the_whole() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    gpu.with_renderer(|r| r.count_pixels(true)).unwrap();
    let things = Things::new();
    let target = target(&gpu);
    let all = IRect::new(0, 0, WIDTH as i32, HEIGHT as i32);
    let mut random = Random(7);
    let old = gpu.picture(WIDTH, HEIGHT, |p| things.draw(p, 0.0)).unwrap();
    let new = gpu.picture(WIDTH, HEIGHT, |p| things.draw(p, 7.0)).unwrap();
    for i in 0..60 {
        paint(&gpu, target, &mut vec![all], &mut |p| things.draw(p, 0.0));
        let mut parts: Vec<IRect> = (0..1 + random.below(5))
            .map(|_| {
                let (x, y) = (random.below(320) as i32 - 10, random.below(240) as i32 - 10);
                IRect::new(
                    x,
                    y,
                    1 + random.below(90) as i32,
                    1 + random.below(60) as i32,
                )
            })
            .collect();
        let wanted = parts.clone();
        let stats = paint(&gpu, target, &mut parts, &mut |p| things.draw(p, 7.0));
        let shown = read(&gpu, target);
        let is_in = |rects: &[IRect], x: i32, y: i32| {
            rects
                .iter()
                .any(|r| (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y))
        };
        for y in 0..HEIGHT as i32 {
            for x in 0..WIDTH as i32 {
                let right = if is_in(&parts, x, y) { &new } else { &old };
                assert!(is_in(&parts, x, y) || !is_in(&wanted, x, y));
                let (a, b) = (shown.get(x, y), right.get(x, y));
                let far = a.to_le_bytes().into_iter().zip(b.to_le_bytes());
                let far = far.map(|(a, b)| a.abs_diff(b)).max();
                // Blurs begin at other pixels of their coarser copies.
                assert!(
                    far <= Some(2),
                    "{i}: {a:08x} {b:08x} at {x}, {y}: {parts:?}"
                );
            }
        }
        // The rest must not cost anything.
        let area: usize = parts.iter().map(|r| r.width() * r.height()).sum();
        assert!(stats.pixels <= 9 * area as u64, "{stats:?} for {area}");
    }
}

#[test]
fn nothing_is_sent_or_allocated_twice() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let things = Things::new();
    let target = target(&gpu);
    let all = IRect::new(0, 0, WIDTH as i32, HEIGHT as i32);
    let mut parts = vec![all];
    let mut frame = |time: f32| {
        let before = ALLOCATIONS.with(Cell::get);
        let stats = paint(&gpu, target, &mut parts, &mut |p| things.draw(p, time));
        // Mesa's own aren't counted, because C calls the system's allocator itself. But without optimization, `objc2`
        // looks up the types of all methods.
        let looks_up = cfg!(all(target_vendor = "apple", debug_assertions));
        let allocations = ALLOCATIONS.with(Cell::get) - before;
        (stats, if looks_up { 0 } else { allocations })
    };
    let (first, _) = frame(0.0);
    assert!(first.bytes > 100_000, "{first:?}");
    for _ in 0..4 {
        frame(0.0);
    }
    for _ in 0..3 {
        let (stats, allocations) = frame(0.0);
        assert_eq!((stats.bytes, allocations), (0, 0), "{stats:?}");
        assert!(stats.draws <= 20, "{stats:?}");
    }
    // Something moves. Everything else is there already.
    for i in 0..4 {
        frame(i as f32);
    }
    for i in 0..10 {
        let (stats, allocations) = frame(i as f32 * 0.7);
        assert_eq!(allocations, 0);
        assert!(stats.bytes < 6000, "{stats:?}");
    }
    let software = {
        let mut right = Pixmap::new(WIDTH, HEIGHT);
        let area = right.bounds();
        things.draw(&mut Renderer::new().paint(&mut right, area), 0.9 * 7.0);
        right
    };
    let d = compare(&software, &read(&gpu, target));
    assert!(d.mean < 0.3 && d.flat <= 4, "{d:?}");
}

/// The pictures of a video are written where the one before was, also if they are small enough for the place of icons.
#[test]
fn a_video_keeps_its_place() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let target = target(&gpu);
    let mut parts = vec![IRect::new(0, 0, WIDTH as i32, HEIGHT as i32)];
    let color = |i: u32, number: u64| 0xff00_0000 | (i * 6) << 8 | number as u32 * 100;
    let sizes = [(1, 200, 120), (2, 24, 24)];
    for i in 0..40 {
        let images = sizes.map(|(number, width, height)| {
            let pixels = vec![color(i, number); (width * height) as usize];
            Image::live(number, Pixmap::from_pixels(width, height, pixels).unwrap())
        });
        let before = ALLOCATIONS.with(Cell::get);
        let stats = paint(&gpu, target, &mut parts, &mut |p| {
            for (image, x) in images.iter().zip([0.0, 100.0]) {
                p.image(image, Rect::new(x, 0.0, 100.0, 60.0), 1.0);
            }
        });
        let allocations = ALLOCATIONS.with(Cell::get) - before;
        if i > 4 {
            // The large one is shown at half its size, so that is what is sent.
            let all = (100 * 60 + 24 * 24) * 4;
            assert!((all..all + 6000).contains(&stats.bytes), "{stats:?}");
            assert!(allocations == 0 || cfg!(target_vendor = "apple"));
        }
        let picture = read(&gpu, target);
        for (number, x) in [(1, 50), (2, 150)] {
            let seen = picture.pixels()[(30 * WIDTH + x) as usize];
            assert_eq!(seen, color(i, number), "{i} {number}");
        }
    }
}

#[test]
fn memory_is_freed_and_comes_back() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let things = Things::new();
    let before = gpu.picture(WIDTH, HEIGHT, |p| things.draw(p, 1.0)).unwrap();
    gpu.trim();
    let after = gpu.picture(WIDTH, HEIGHT, |p| things.draw(p, 1.0)).unwrap();
    assert!(before.pixels() == after.pixels());
}

#[test]
fn many_pictures_fit_into_little_memory() {
    // Masks and pictures that weren't used for some time make room for others.
    let Some(gpu) = common::gpu() else {
        return;
    };
    let mut software = Renderer::new();
    for i in 0..60_u32 {
        let draw = |p: &mut dyn Painter| {
            for j in 0..30_u32 {
                let color = 0xff00_0000 | (i * 4) << 16 | (j * 8) << 8;
                let pixels = vec![color; 60 * 60];
                let image = Image::new(Pixmap::from_pixels(60, 60, pixels).unwrap());
                let (x, y) = ((j % 6 * 50) as f32, (j / 6 * 45) as f32);
                p.image(&image, Rect::new(x, y, 60.0, 60.0), 1.0);
                let mut path = Path::new();
                path.move_to(Point::new(x, y));
                path.line_to(Point::new(x + 40.0 + i as f32 * 0.1, y + 5.0));
                path.line_to(Point::new(x + 10.0, y + 45.0));
                p.fill_path(&path, FillRule::NonZero, &Color::WHITE.into());
            }
        };
        let picture = gpu.picture(WIDTH, HEIGHT, |p| draw(p)).unwrap();
        if i % 10 == 9 {
            let mut right = Pixmap::new(WIDTH, HEIGHT);
            let area = right.bounds();
            draw(&mut software.paint(&mut right, area));
            let d = compare(&right, &picture);
            assert!(d.mean < 0.1 && d.flat <= 2, "{i}: {d:?}");
        }
    }
    let error = gpu.with_renderer(|r| r.device().check()).unwrap();
    assert_eq!(error, None);
}

/// Small ones don't need what a large one did.
#[test]
fn memory_for_a_large_mask_goes_away() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let little = || {
        let rect = Rect::new(5.0, 5.0, 20.0, 20.0);
        gpu.picture(60, 40, |p| p.fill_rect(rect, Color::WHITE))
            .unwrap();
    };
    little();
    let usual = BYTES.get();
    let mut path = Path::new();
    path.move_to(Point::new(0.0, 0.0));
    path.line_to(Point::new(3000.0, 900.0));
    path.line_to(Point::new(500.0, 2000.0));
    path.close();
    gpu.picture(3000, 2000, |p| {
        p.fill_path(&path, FillRule::NonZero, &Color::WHITE.into());
    })
    .unwrap();
    (0..2).for_each(|_| little());
    let more = BYTES.get() - usual;
    assert!(more < 2 << 20, "{more}");
}

#[test]
fn a_lost_context_says_so() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let things = Things::new();
    gpu.lose();
    let result = gpu.picture(WIDTH, HEIGHT, |p| things.draw(p, 1.0));
    assert_eq!(result.err(), Some(Lost));
    assert_eq!(gpu.with_renderer(|_| ()), Err(Lost));
    let again = common::gpu().unwrap();
    assert!(again.picture(9, 9, |p| things.draw(p, 1.0)).is_ok());
}

/// Whoever stops in the middle of each picture doesn't collect what was meant for the graphics processor.
#[test]
fn pictures_that_are_never_finished_leave_nothing() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let mut things = Things::new();
    let all = IRect::new(0, 0, WIDTH as i32, HEIGHT as i32);
    let mut marks = Vec::new();
    for i in 0..450 {
        // Something new in each of them.
        let mut letter = Path::new();
        letter.move_to(Point::new(0.0, 0.0));
        letter.line_to(Point::new(90.0, i as f32 * 0.2));
        letter.line_to(Point::new(45.0, 60.0));
        letter.close();
        things.letter = letter;
        gpu.with_renderer(|r| things.draw(&mut r.paint(WIDTH, HEIGHT, all), 1.0))
            .unwrap();
        if i % 150 == 149 {
            marks.push(BYTES.get() >> 10);
        }
    }
    println!("kilobytes of this thread: {marks:?}");
    assert!(marks[2] < marks[0] + 200, "{marks:?}");
}
