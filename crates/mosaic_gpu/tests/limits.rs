//! Too much of everything, sizes that are hard to paint, and losing the context at the worst time.

#[allow(dead_code)]
#[path = "common/calls.rs"]
mod calls;
#[allow(dead_code)]
#[path = "common/checked.rs"]
mod checked;
#[allow(dead_code)]
mod common;

use calls::{Call, Manner, Random, play, shrink};
use checked::checked;
use common::{compare, left_out};
use mosaic_gpu::device::{Format, TextureInfo};
use mosaic_gpu::{Canvas, Gpu, Load, Lost, Stats, Target};
use mosaic_paint::{
    Affine, Blend, Border, Color, FillRule, GlyphMask, Gradient, IRect, Image, ImagePaint, Layer,
    LineStyle, Paint, Painter, Path, Pixmap, PlacedGlyph, Point, RRect, Rect, Renderer, Shadow,
    Stop, Stroke,
};

const WHITE: Color = Color::WHITE;
const RED: Color = Color::rgb(200, 30, 40);
const RECT: Rect = Rect::new(20.0, 10.0, 60.0, 30.0);

fn software(width: u32, height: u32, draw: &dyn Fn(&mut dyn Painter)) -> Pixmap {
    let mut out = Pixmap::new(width, height);
    let all = out.bounds();
    draw(&mut Renderer::new().paint(&mut out, all));
    out
}

/// Compares a picture with that of the software renderer, or its first part if textures can't be that large.
#[track_caller]
fn same(gpu: &Gpu, width: u32, height: u32, draw: &dyn Fn(&mut dyn Painter)) {
    let most = gpu.info().max_texture;
    let (width, height) = (width.min(most), height.min(most));
    let right = software(width, height, draw);
    let is = gpu.picture(width, height, |p| draw(p)).unwrap();
    let d = compare(&right, &is);
    // Hardly any pixels say little together.
    let mean = if width * height < 100 { 4.0 } else { 0.4 };
    if (d.mean >= mean || d.flat > 6)
        && let Ok(folder) = std::env::var("MOSAIC_PICTURES")
    {
        for (name, picture) in [("right", &right), ("is", &is)] {
            let path = format!("{folder}/limits_{name}.png");
            std::fs::write(path, mosaic_paint::png::encode(picture)).unwrap();
        }
    }
    assert!(d.mean < mean && d.flat <= 6, "{width} by {height}: {d:?}");
}

fn target(gpu: &Gpu, width: u32, height: u32) -> Target {
    let info = TextureInfo::new(width, height, Format::Rgba8);
    Target::Texture(gpu.with_renderer(|r| r.device().texture(&info)).unwrap())
}

fn read(gpu: &Gpu, target: Target, width: u32, height: u32) -> Pixmap {
    let all = IRect::new(0, 0, width as i32, height as i32);
    let pixels = gpu.with_renderer(|r| r.device().read(target, all)).unwrap();
    Pixmap::from_pixels(width, height, pixels).unwrap()
}

/// Paints parts of a picture.
fn paint(
    gpu: &Gpu,
    (target, width, height): (Target, u32, u32),
    parts: &mut Vec<IRect>,
    draw: &mut dyn FnMut(&mut Canvas),
) -> Stats {
    gpu.with_renderer(|r| {
        r.record(width, height, parts, draw);
        r.finish(target, parts, Load::Clear([0.0; 4]))
    })
    .unwrap()
}

/// A shape that no other number makes, about as large as `size`.
fn blob(i: usize, size: f32) -> Path {
    let mut path = Path::new();
    path.move_to(Point::new(0.0, 0.0));
    path.cubic_to(
        Point::new(size, i as f32 * 0.07 % size),
        Point::new(size * 0.9, size),
        Point::new(size * 0.5, size * 0.95),
    );
    path.line_to(Point::new(1.0 + i as f32 * 0.013 % 9.0, size * 0.8));
    path.close();
    path
}

#[test]
fn more_masks_than_fit_on_a_page() {
    // In one frame, so that nothing may be thrown away.
    for limit in [1024, 2048, 16384] {
        let Some((gpu, seen)) = checked(limit) else {
            return;
        };
        let draw = |frame: usize, p: &mut dyn Painter| {
            p.fill_rect(Rect::new(0.0, 0.0, 400.0, 400.0), WHITE);
            for i in 0..400 {
                let size = 20.0 + (i * 7 % 150) as f32;
                p.save();
                p.transform(&Affine::translate(
                    (i % 20 * 19) as f32,
                    (i / 20 * 19) as f32,
                ));
                let color = Color::rgb((i % 256) as u8, (i * 3 % 256) as u8, 90);
                p.fill_path(
                    &blob(i + 400 * frame, size),
                    FillRule::NonZero,
                    &color.into(),
                );
                p.restore();
            }
        };
        for frame in 0..4 {
            same(&gpu, 400, 400, &|p| draw(frame, p));
        }
        let most = seen.borrow().most;
        // The masks of a frame are 5 MB.
        assert!(most < 24 << 20, "{limit}: {most}");
    }
}

/// Only pixels along edges take memory, in rows of tiles that are narrower than the window. These would be higher together
/// than a texture can be.
#[test]
fn a_fine_grid_all_over_a_window() {
    let Some((gpu, _)) = checked(1024) else {
        return;
    };
    let mut grid = Path::new();
    for i in 0..=25 {
        let at = 40.0 * i as f32 - 1.0;
        grid.rect(Rect::new(at, 0.0, 2.0, 1024.0));
        grid.rect(Rect::new(0.0, at, 1024.0, 2.0));
    }
    same(&gpu, 1024, 1024, &|p| {
        p.fill_rect(Rect::new(0.0, 0.0, 1024.0, 1024.0), WHITE);
        p.fill_path(&grid, FillRule::NonZero, &RED.into());
    });
}

#[test]
fn masks_that_are_larger_than_pages() {
    let Some((gpu, seen)) = checked(16384) else {
        return;
    };
    let wave = |width: f32, frame: usize| {
        let mut path = Path::new();
        path.move_to(Point::new(0.0, 30.0));
        for i in 0..200 {
            let y = (i * 37 + frame * 11) % 50;
            path.line_to(Point::new(width * i as f32 / 200.0, y as f32));
        }
        path.close();
        path
    };
    let draw = |p: &mut dyn Painter, width: f32, frame: usize| {
        for i in 0..2 {
            p.save();
            p.clip_path(&wave(width, frame + i), FillRule::EvenOdd);
            p.fill_rect(Rect::new(0.0, 0.0, width, 50.0), RED);
            p.restore();
        }
    };
    for frame in 0..30 {
        let width = 9000 + 100 * (frame as u32 / 5);
        same(&gpu, width, 50, &|p| draw(p, width as f32, frame));
    }
    let bytes = seen.borrow().most;
    assert!(bytes < 32 << 20, "{bytes}");
    // Much larger ones go when others come.
    for frame in 0..4 {
        let draw = |p: &mut dyn Painter| {
            p.transform(&Affine::scale(1.0, 60.0 - frame as f32));
            draw(p, 5000.0, frame);
        };
        gpu.picture(5000, 3000, |p| draw(p)).unwrap();
        same(&gpu, 5000, 60, &draw);
    }
    let bytes = seen.borrow().bytes();
    assert!(bytes < 160 << 20, "{bytes}");
}

#[test]
fn things_make_room_in_the_middle_of_a_frame() {
    let Some((gpu, seen)) = checked(1024) else {
        return;
    };
    let image = |i: u32| {
        let color = 0xff00_0000 | (i * 6151 % (1 << 24));
        Image::new(Pixmap::from_pixels(100, 100, vec![color; 10_000]).unwrap())
    };
    let kept: Vec<Image> = (0..30).map(image).collect();
    let mut most = 0;
    for frame in 0..40_usize {
        let new: Vec<Image> = (0..60)
            .map(|i| image(1000 + frame as u32 * 60 + i))
            .collect();
        same(&gpu, 500, 300, &|p| {
            // Old and new things by turns.
            for i in 0..60 {
                let (x, y) = ((i % 10 * 50) as f32, (i / 10 * 50) as f32);
                p.image(&new[i], Rect::new(x, y, 100.0, 100.0), 1.0);
                p.image(
                    &kept[(i + frame) % 30],
                    Rect::new(x + 5.0, y + 5.0, 100.0, 100.0),
                    0.5,
                );
                p.save();
                p.transform(&Affine::translate(x, y));
                p.fill_path(&blob(i, 60.0), FillRule::NonZero, &WHITE.into());
                p.fill_path(&blob(frame * 100 + i, 45.0), FillRule::NonZero, &RED.into());
                p.restore();
            }
        });
        if frame == 9 {
            most = seen.borrow().bytes();
        }
    }
    let end = seen.borrow().bytes();
    assert!(end <= most, "{most} grew to {end}");
}

#[test]
fn thousands_of_clips() {
    let Some((gpu, _)) = checked(16384) else {
        return;
    };
    // One in another. The last ones are much smaller.
    same(&gpu, 300, 300, &|p| {
        p.fill_rect(Rect::new(0.0, 0.0, 300.0, 300.0), RED);
        for i in 0..3000 {
            p.save();
            let by = i as f32 * 0.04;
            p.clip_rrect(&RRect::uniform(
                Rect::new(by, by, 300.0 - 2.0 * by, 299.3 - 2.0 * by),
                30.0,
            ));
            if i % 100 == 0 {
                let color = Color::rgb((i / 12) as u8, 255 - (i / 12) as u8, 80);
                p.fill_rect(Rect::new(0.0, 0.0, 300.0, 300.0), color);
            }
        }
        for _ in 0..3000 {
            p.restore();
        }
        p.fill_rect(Rect::new(0.0, 0.0, 9.0, 9.0), WHITE);
    });
    // Next to each other.
    same(&gpu, 400, 300, &|p| {
        for i in 0..5000 {
            p.save();
            let (x, y) = ((i % 100 * 4) as f32, (i / 100 * 6) as f32);
            p.clip_rrect(&RRect::uniform(Rect::new(x, y, 7.5, 7.5), 3.0));
            p.fill_rect(Rect::new(x, y, 5.0, 9.0), RED);
            p.restore();
        }
    });
    // Only states, some of which are never given back.
    same(&gpu, 50, 50, &|p| {
        for i in 0..100_000 {
            p.save();
            p.transform(&Affine::translate(0.01, 0.0));
            if i % 3 == 0 {
                p.restore();
            }
        }
        p.fill_rect(Rect::new(-600.0, 5.0, 20.0, 20.0), RED);
        for _ in 0..200_000 {
            p.restore();
        }
        p.fill_rect(Rect::new(5.0, 5.0, 20.0, 20.0), RED);
    });
}

#[test]
fn thousands_of_layers() {
    let Some((gpu, _)) = checked(16384) else {
        return;
    };
    let layer = |opacity, blend, blur| Layer {
        bounds: Rect::new(2.0, 2.0, 60.0, 60.0),
        opacity,
        blend,
        blur,
    };
    // One in another, which can't be left out.
    same(&gpu, 64, 64, &|p| {
        p.fill_rect(Rect::new(0.0, 0.0, 64.0, 64.0), WHITE);
        for i in 0..1500 {
            p.push_layer(&layer(0.999, Blend::Normal, 0.0));
            let at = Point::new(10.0 + (i % 40) as f32, 30.0);
            p.fill_rrect(&RRect::circle(at, 6.3), &RED.into());
            p.fill_rect(Rect::new(20.0, 20.0, 9.0, 30.0), Color::rgba(0, 0, 255, 20));
        }
        for _ in 0..1500 {
            p.pop_layer();
        }
    });
    // Those that are painted directly, and those that have nothing in them.
    same(&gpu, 64, 64, &|p| {
        for _ in 0..20_000 {
            p.push_layer(&layer(1.0, Blend::Normal, 0.0));
        }
        p.fill_rect(Rect::new(20.0, 20.0, 9.0, 30.0), RED);
        for _ in 0..10_000 {
            p.pop_layer();
        }
        p.fill_rect(Rect::new(10.0, 10.0, 9.0, 30.0), RED);
        // The others are never popped.
    });
    // Next to each other and one over the other, of all kinds.
    same(&gpu, 200, 200, &|p| {
        p.fill_rect(Rect::new(0.0, 0.0, 200.0, 200.0), WHITE);
        for i in 0..1200_usize {
            p.save();
            p.transform(&Affine::translate((i % 40 * 4) as f32, (i / 40 * 5) as f32));
            let blend = Blend::ALL[i % Blend::ALL.len()];
            let blur = if i % 50 == 0 { 3.0 } else { 0.0 };
            p.push_layer(&layer(0.8, blend, blur));
            p.fill_rrect(&RRect::circle(Point::new(20.0, 20.0), 9.3), &RED.into());
            p.fill_rect(Rect::new(20.0, 20.0, 9.0, 9.0), Color::rgb(0, 90, 200));
            p.pop_layer();
            p.restore();
        }
    });
}

#[test]
fn thousands_of_backdrops() {
    let Some((gpu, _)) = checked(16384) else {
        return;
    };
    same(&gpu, 120, 120, &|p| {
        p.fill_rect(Rect::new(0.0, 0.0, 60.0, 120.0), WHITE);
        p.fill_rect(Rect::new(60.0, 0.0, 60.0, 120.0), RED);
        for i in 0..600 {
            let at = Rect::new((i % 25 * 4) as f32, (i / 25 * 4) as f32, 22.0, 21.0);
            p.backdrop_blur(&RRect::uniform(at, 5.0), 1.0 + (i % 4) as f32 * 0.5);
        }
    });
}

#[test]
fn a_hundred_thousand_letters() {
    let Some((gpu, _)) = checked(16384) else {
        return;
    };
    let mask = GlyphMask::new(
        0,
        0,
        3,
        4,
        &[255, 90, 0, 40, 255, 7, 0, 0, 80, 100, 100, 100],
    );
    let mask = mask.unwrap();
    same(&gpu, 600, 400, &|p| {
        for i in 0..200 {
            let glyphs: Vec<PlacedGlyph> = (0..500)
                .map(|j| PlacedGlyph {
                    mask: &mask,
                    x: j * 11 % 600,
                    y: (i * 7 + j) % 400,
                })
                .collect();
            p.glyphs(&glyphs, &Color::rgba(200, 50, (i % 200) as u8, 150).into());
        }
    });
    // Different ones, more than a small texture has room for.
    let noise = |i: usize| -> Vec<u8> { (0..900).map(|j| (i * 31 + j * j) as u8).collect() };
    let masks: Vec<GlyphMask> = (0..3000)
        .map(|i| GlyphMask::new(0, 0, 30, 30, &noise(i)).unwrap())
        .collect();
    let Some((small, _)) = checked(1024) else {
        return;
    };
    same(&small, 600, 400, &|p| {
        for (i, mask) in masks.iter().enumerate() {
            let glyph = PlacedGlyph {
                mask,
                x: i as i32 * 37 % 600,
                y: i as i32 * 5 % 400,
            };
            p.glyphs(&[glyph], &RED.into());
        }
    });
}

/// Something of everything on the whole picture.
fn everything(width: f32, height: f32, p: &mut dyn Painter) {
    let all = Rect::new(0.0, 0.0, width, height);
    p.fill_rect(all, WHITE);
    let gradient = Gradient::linear(
        all,
        30.0,
        vec![
            Stop::new(0.0, Color::hex(0x6366f1ff)),
            Stop::new(1.0, Color::hex(0xf59e0b80)),
        ],
    );
    let most = width.min(height);
    let card = RRect::uniform(
        all.inset(most * 0.1, most * 0.1, most * 0.1, most * 0.1),
        most * 0.2,
    );
    p.shadow(
        &card,
        &Shadow {
            offset: Point::new(0.0, 2.0),
            blur: 9.0,
            color: Color::BLACK,
            ..Shadow::default()
        },
    );
    p.fill_rrect(&card, &Paint::Gradient(&gradient));
    p.border(&card, &Border::solid(1.5), &RED.into());
    p.push_layer(&Layer {
        opacity: 0.5,
        blend: Blend::Multiply,
        blur: 2.0,
        ..Layer::new(all)
    });
    let mut path = Path::new();
    path.move_to(Point::new(0.0, 0.0));
    path.line_to(Point::new(width, height));
    path.line_to(Point::new(width, height * 0.6));
    path.close();
    p.fill_path(&path, FillRule::NonZero, &RED.into());
    p.pop_layer();
    p.clip_path(&path, FillRule::NonZero);
    p.stroke_path(&path, &Stroke::new(2.5), &Color::BLACK.into());
    p.backdrop_blur(&card, 2.0);
}

#[test]
fn all_sizes() {
    let Some((gpu, _)) = checked(16384) else {
        return;
    };
    for (width, height) in [
        (1, 1),
        (2, 1),
        (1, 3),
        (7, 5),
        (1, 1000),
        (3000, 1),
        (16384, 3),
        (2, 16384),
        (2049, 1025),
    ] {
        same(&gpu, width, height, &|p| {
            everything(width as f32, height as f32, p)
        });
    }
    // What doesn't fit on a texture is empty.
    let Some((small, _)) = checked(1024) else {
        return;
    };
    for (width, height) in [(1030, 3), (3, 1030), (1100, 1100)] {
        let draw = |p: &mut dyn Painter| p.fill_rect(Rect::new(0.0, 0.0, 1024.0, 1024.0), RED);
        let is = small.picture(width, height, |p| {
            p.fill_rect(Rect::new(0.0, 0.0, 5000.0, 5000.0), RED);
        });
        assert_eq!(
            software(width, height, &draw).pixels(),
            is.unwrap().pixels()
        );
    }
    // Nothing at all.
    for (width, height) in [(0, 0), (0, 5), (5, 0)] {
        let empty = gpu
            .picture(width, height, |p| everything(9.0, 9.0, p))
            .unwrap();
        assert!(empty.pixels().is_empty());
    }
}

#[test]
fn textures_that_are_too_small() {
    // The picture just fits, but what is around it for blurs doesn't.
    let Some((gpu, _)) = checked(1024) else {
        return;
    };
    for size in [900, 1023, 1024] {
        same(&gpu, size, size, &|p| {
            everything(size as f32, size as f32, p)
        });
        let layer = |p: &mut dyn Painter, blur: f32| {
            p.fill_rect(Rect::new(0.0, 0.0, 1200.0, 1200.0), WHITE);
            p.push_layer(&Layer {
                blur,
                ..Layer::new(Rect::new(-1000.0, -1000.0, 3000.0, 3000.0))
            });
            p.fill_rect(Rect::new(100.0, 100.0, 300.0, 200.0), RED);
            p.pop_layer();
        };
        same(&gpu, size, size, &|p| layer(p, 3.0));
        same(&gpu, size, size, &|p| layer(p, 9.0));
        // What is missing around this can't be seen well.
        let is = gpu.picture(size, size, |p| layer(p, 90.0)).unwrap();
        let d = compare(&software(size, size, &|p| layer(p, 90.0)), &is);
        assert!(d.mean < 1.5 && d.worst < 12, "{d:?}");
    }
    // Images are taken smaller.
    let pixels = (0..3000 * 700)
        .map(|i| 0xff00_0000 | (i / 3000 / 3 % 256))
        .collect();
    let image = Image::new(Pixmap::from_pixels(3000, 700, pixels).unwrap());
    let draw = |p: &mut dyn Painter| p.image(&image, Rect::new(3.0, 3.0, 490.0, 380.0), 1.0);
    let is = gpu.picture(500, 400, |p| draw(p)).unwrap();
    let d = compare(&software(500, 400, &draw), &is);
    assert!(d.mean < 0.5, "{d:?}");
    // More than the largest texture isn't possible, but no reason to fail.
    let large = |r: &mut mosaic_gpu::Renderer| {
        let info = TextureInfo::new(1024, 1024, Format::Rgba8);
        let target = Target::Texture(r.device().texture(&info));
        let all = IRect::new(0, 0, 3000, 2000);
        everything(3000.0, 2000.0, &mut r.paint(3000, 2000, all));
        r.finish(target, &[all], Load::Clear([0.0; 4]))
    };
    assert!(!gpu.with_renderer(large).unwrap().is_empty());
}

#[test]
fn far_away_and_huge() {
    let Some((gpu, _)) = checked(16384) else {
        return;
    };
    let side = |left: f32, top: f32, right: f32, bottom: f32| Rect {
        left,
        top,
        right,
        bottom,
    };
    let draw = |m: &Affine, size: f32, p: &mut dyn Painter| {
        p.transform(m);
        // Its lower right part, and one that has no end.
        let corner = side(-size, -size, 50.0, 40.0);
        p.fill_rect(corner, RED);
        let inner = corner.inset(3.0, 5.0, 9.0, 8.0);
        p.fill_rrect(&RRect::uniform(inner, 20.0), &WHITE.into());
        let all = side(-size, 55.0, size, 60.5);
        p.fill_rrect(&RRect::uniform(all, 2.0), &RED.into());
        p.clip_rrect(&RRect::uniform(side(60.0, -size, size, size), 3.0));
        p.fill_rect(Rect::new(-9.0, 10.0, 99.0, 9.5), Color::rgb(0, 80, 160));
    };
    for m in [
        Affine::IDENTITY,
        Affine::rotate(30.0),
        Affine::new(1.0, 0.0, 0.3, 1.0, 0.0, 0.0),
    ] {
        // The software renderer turns lines that are longer than a million pixels a little.
        let right = software(90, 80, &|p| draw(&m, 1e5, p));
        for size in [1e3, 2e4, 4e5, 3e6, 1e9, 1e20, 1e30, f32::MAX] {
            let is = gpu.picture(90, 80, |p| draw(&m, size, p)).unwrap();
            let d = compare(&right, &is);
            assert!(d.mean < 0.4 && d.flat <= 5, "{size} {m:?}: {d:?}");
        }
    }
    for size in [1e3_f32, 2e4, 4e5] {
        // Everything moved there and back, in steps that numbers can still tell apart.
        {
            same(&gpu, 64, 64, &|p| {
                p.transform(&Affine::translate(-size, 0.0));
                p.transform(&Affine::scale(1.0, 0.5));
                p.fill_rrect(
                    &RRect::uniform(Rect::new(size + 10.0, 12.0, 30.0, 60.0), 8.0),
                    &RED.into(),
                );
                p.fill_path(
                    &{
                        let mut path = Path::new();
                        path.circle(Point::new(size + 40.0, 60.0), 16.0);
                        path
                    },
                    FillRule::NonZero,
                    &Color::rgba(0, 0, 255, 99).into(),
                );
            });
        }
    }
    // Dots around something of which hardly anything can be seen, in a view that is turned a little.
    let turned = Affine::new(-1.1174469, 0.19010925, -0.036392212, 0.27474976, 62.0, 26.0);
    for m in [Affine::IDENTITY, Affine::rotate(20.0), turned] {
        for size in [1e3, 1e5, 3e6, 1e9, 1e20, 1e30] {
            same(&gpu, 110, 90, &|p| {
                p.transform(&m);
                let shape = RRect::from(side(-10.087585, -size, 28.0, 103.0));
                let border = Border {
                    style: LineStyle::Dotted,
                    ..Border::solid(1.0)
                };
                p.border(&shape, &border, &RED.into());
            });
        }
    }
    // Images and gradients seen from very near and very far.
    let image = &calls::THINGS.images[2];
    for scale in [1e-3_f32, 0.02, 30.0, 4000.0] {
        same(&gpu, 80, 80, &|p| {
            p.transform(&Affine::scale(scale, scale));
            let side = 100.0 / scale;
            let rect = Rect::new(-side * 0.2, -side * 0.3, side, side);
            let paint = ImagePaint::new(image, rect, 1.0);
            p.fill_rrect(&RRect::uniform(rect, side * 0.3), &Paint::Image(paint));
        });
    }
}

/// Small ones from the atlas, and large ones with a texture of their own.
#[test]
fn pictures_flipped_and_tinted_and_with_hard_pixels() {
    let Some((gpu, _)) = checked(16384) else {
        return;
    };
    for image in &calls::THINGS.images {
        for n in 0..8 {
            let is = |bit: i32| n & bit != 0;
            let size = [image.width(), image.height()].map(|v| v as f32 * 3.7);
            let rect = Rect::new(12.0, 9.0, size[0].round(), size[1].round());
            same(&gpu, 400, 300, &|p| {
                p.fill_rect(Rect::new(0.0, 0.0, 400.0, 150.0), RED);
                let paint = ImagePaint {
                    tint: if is(1) {
                        Color::rgba(255, 170, 40, 200)
                    } else {
                        Color::WHITE
                    },
                    flipped: [is(2), is(4)],
                    hard: true,
                    ..ImagePaint::new(image, rect, 0.8)
                };
                p.fill_rrect(&rect.into(), &paint.into());
                // Beside it a smooth one from the same picture.
                let smooth = ImagePaint {
                    hard: false,
                    ..paint
                };
                p.transform(&Affine::translate(150.0, 40.0));
                p.fill_rrect(&rect.into(), &smooth.into());
            });
        }
    }
}

#[test]
fn dots_and_hairlines() {
    let Some((gpu, _)) = checked(16384) else {
        return;
    };
    // Shapes that are hardly larger than a pixel, at all kinds of places.
    let dots = |m: Affine, long: f32, p: &mut dyn Painter| {
        for i in 0..400 {
            let (column, row) = ((i % 20) as f32, (i / 20) as f32);
            p.save();
            p.transform(&Affine::translate(
                column * 10.0 + column * 0.05 + 2.0,
                row * 10.0 + row * 0.05 + 2.0,
            ));
            p.transform(&m);
            let size = 0.6 + (i % 7) as f32 * 0.25;
            let dot = Rect::new(0.0, 0.0, size * long, size);
            p.fill_rrect(&RRect::uniform(dot, size * 0.5), &Color::BLACK.into());
            p.restore();
        }
    };
    for m in [
        Affine::IDENTITY,
        Affine::scale(1.0, 1.3),
        Affine::rotate(20.0),
    ] {
        for long in [1.0, 4.0] {
            let right = software(210, 210, &|p| dots(m, long, p));
            let is = gpu.picture(210, 210, |p| dots(m, long, p)).unwrap();
            let d = compare(&right, &is);
            assert!(d.worst <= 25 && d.mean < 0.1, "{m:?} {long}: {d:?}");
        }
    }
}

#[test]
fn frames_that_are_not_finished() {
    let Some((gpu, _)) = checked(16384) else {
        return;
    };
    let small = target(&gpu, 100, 80);
    let large = target(&gpu, 300, 200);
    let all = |w: i32, h: i32| IRect::new(0, 0, w, h);
    gpu.with_renderer(|r| {
        // The size changes while a picture is painted, so it is never shown, or begun again.
        everything(100.0, 80.0, &mut r.paint(100, 80, all(100, 80)));
        everything(300.0, 200.0, &mut r.paint(300, 200, all(300, 200)));
        r.finish(large, &[all(300, 200)], Load::Clear([0.0; 4]));
        // Only what fits.
        everything(300.0, 200.0, &mut r.paint(300, 200, all(300, 200)));
        everything(100.0, 80.0, &mut r.paint(100, 80, all(300, 200)));
        r.finish(small, &[all(300, 200)], Load::Clear([0.0; 4]));
        // Nothing changes a second time.
        r.finish(small, &[all(100, 80)], Load::Clear([0.0; 4]));
        // Nothing to paint.
        r.finish(small, &[], Load::Clear([0.0; 4]));
        r.finish(small, &[IRect::new(200, 200, 9, 9)], Load::Clear([0.0; 4]));
        // An unbalanced one, and one in which memory is freed.
        r.paint(100, 80, all(100, 80))
            .push_layer(&Layer::new(Rect::new(0.0, 0.0, 9.0, 9.0)));
        r.trim();
    })
    .unwrap();
    for (target, width, height) in [(small, 100, 80), (large, 300, 200)] {
        let right = software(width, height, &|p| {
            everything(width as f32, height as f32, p)
        });
        let d = compare(&right, &read(&gpu, target, width, height));
        assert!(d.mean < 0.4 && d.flat <= 5, "{d:?}");
    }
    // A frame that begins before memory is freed, and ends after that.
    gpu.with_renderer(|r| {
        everything(100.0, 80.0, &mut r.paint(100, 80, all(100, 80)));
        r.trim();
        r.finish(small, &[all(100, 80)], Load::Clear([0.0; 4]));
        everything(100.0, 80.0, &mut r.paint(100, 80, all(100, 80)));
        r.finish(small, &[all(100, 80)], Load::Clear([0.0; 4]));
    })
    .unwrap();
    let right = software(100, 80, &|p| everything(100.0, 80.0, p));
    let d = compare(&right, &read(&gpu, small, 100, 80));
    assert!(d.mean < 0.4 && d.flat <= 5, "{d:?}");
}

/// A picture that isn't finished must not leave anything behind that stays forever, even if none is for a long time.
#[test]
fn many_frames_that_are_not_finished() {
    let Some((gpu, seen)) = checked(16384) else {
        return;
    };
    seen.borrow_mut().gentle = true;
    let small = target(&gpu, 400, 300);
    let all = IRect::new(0, 0, 400, 300);
    let mut marks = Vec::new();
    for round in 0..3 {
        for i in 0..100 {
            let color = 0xff00_0000 | (round * 100 + i) as u32;
            let image = Image::new(Pixmap::from_pixels(500, 500, vec![color; 250_000]).unwrap());
            gpu.with_renderer(|r| {
                let mut p = r.paint(400, 300, all);
                p.image(&image, Rect::new(5.0, 5.0, 500.0, 500.0), 1.0);
                let blob = blob(round * 100 + i, 300.0);
                p.fill_path(&blob, FillRule::NonZero, &RED.into());
                drop(p);
                // Or one of which nothing is wanted.
                if round == 1 {
                    r.finish(small, &[], Load::Keep);
                }
            })
            .unwrap();
        }
        marks.push(seen.borrow().bytes() >> 20);
    }
    println!("megabytes of textures: {marks:?}");
    // 64 for pictures that may come back, and the masks.
    assert!(marks.iter().all(|m| *m < 100), "{marks:?}");
    same(&gpu, 100, 80, &|p| everything(100.0, 80.0, p));
}

/// What is there, what is painted instead, and in which parts.
type Change = (Vec<Call>, Vec<Call>, Vec<IRect>);

/// The size of the pictures in which something changes.
const CHANGING: (u32, u32) = (110, 90);

fn random_change(seed: u64) -> Change {
    let r = &mut Random::seed(seed);
    let manner = Manner {
        size: 110.0,
        wild: r.below(4) == 0,
        whole: r.below(2) == 0,
        calls: 2 + r.below(25),
    };
    let old = r.calls(&manner);
    let mut new = old.clone();
    let at = r.below(new.len());
    new[at] = r.call(&manner);
    let parts = (0..1 + r.below(4))
        .map(|_| {
            let (x, y) = (r.below(120) as i32 - 10, r.below(100) as i32 - 10);
            IRect::new(x, y, 1 + r.below(50) as i32, 1 + r.below(40) as i32)
        })
        .collect();
    (old, new, parts)
}

/// How far a picture of parts is off, and where: from the new picture inside of them, and from the old one elsewhere.
fn far_in_parts(now: &Pixmap, right: &Pixmap, before: &Pixmap, parts: &[IRect]) -> (u8, i32, i32) {
    let mut far = (0, 0, 0);
    for y in 0..now.height() as i32 {
        for x in 0..now.width() as i32 {
            let is_inside = parts.iter().any(|r| r.contains(&IRect::new(x, y, 1, 1)));
            let expected = if is_inside { right } else { before };
            let pairs = now.get(x, y).to_le_bytes().into_iter();
            let pairs = pairs.zip(expected.get(x, y).to_le_bytes());
            let d = pairs.map(|(a, b)| a.abs_diff(b)).max().unwrap_or(0);
            far = far.max((d, x, y));
        }
    }
    far
}

/// Paints a change in its parts, or as many as they need. Returns how far that is off, and the parts.
fn change(gpu: &Gpu, place: Target, (old, new, parts): &Change) -> ((u8, i32, i32), Vec<IRect>) {
    let (width, height) = CHANGING;
    let all = IRect::new(0, 0, width as i32, height as i32);
    let whole = |calls: &[Call]| {
        let draw = &mut |p: &mut Canvas| play(calls, p);
        paint(gpu, (place, width, height), &mut vec![all], draw);
        read(gpu, place, width, height)
    };
    let (right, before) = (whole(new), whole(old));
    let mut parts = parts.clone();
    paint(gpu, (place, width, height), &mut parts, &mut |p| {
        play(new, p)
    });
    let now = read(gpu, place, width, height);
    (far_in_parts(&now, &right, &before, &parts), parts)
}

/// Whether the software renderer paints parts of a picture like the whole. It doesn't if something is so large that its numbers can't tell where
/// a pixel is.
fn has_parts(renderer: &mut Renderer, calls: &[Call], parts: &[IRect]) -> bool {
    let mut whole = Pixmap::new(CHANGING.0, CHANGING.1);
    let mut now = whole.clone();
    let all = whole.bounds();
    play(calls, &mut renderer.paint(&mut whole, all));
    for part in parts {
        play(calls, &mut renderer.paint(&mut now, *part));
    }
    let before = Pixmap::new(CHANGING.0, CHANGING.1);
    far_in_parts(&now, &whole, &before, parts).0 <= 3
}

#[test]
fn random_parts_of_random_pictures() {
    let Some((gpu, _)) = checked(16384) else {
        return;
    };
    let count = std::env::var("MOSAIC_RANDOM").map_or(300, |n| n.parse().unwrap());
    let first: u64 = std::env::var("MOSAIC_FIRST").map_or(0, |n| n.parse().unwrap());
    let place = target(&gpu, CHANGING.0, CHANGING.1);
    let mut renderer = Renderer::new();
    let mut is_wrong = |c: &Change| {
        let (far, parts) = change(&gpu, place, c);
        (far.0 > 3 && has_parts(&mut renderer, &c.1, &parts)).then_some((far, parts))
    };
    let mut problems = Vec::new();
    for seed in first..first + count {
        let (old, new, parts) = random_change(seed);
        if is_wrong(&(old.clone(), new.clone(), parts.clone())).is_none() {
            continue;
        }
        problems.push(seed);
        if problems.len() > 5 {
            continue;
        }
        // The same calls are left out of both pictures.
        let pairs: Vec<(Call, Call)> = old.into_iter().zip(new).collect();
        let fewer = |pairs: &[(Call, Call)]| {
            let (old, new) = pairs.iter().cloned().unzip();
            (old, new, parts.clone())
        };
        let pairs = shrink(&pairs, &mut |pairs| is_wrong(&fewer(pairs)).is_some());
        let c = fewer(&pairs);
        println!("{seed}: {:?} of {parts:?}\n{:?}", is_wrong(&c), c.1);
    }
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn the_context_goes_away_at_any_time() {
    let mut at = 5;
    for round in 0..60 {
        let Some((gpu, seen)) = checked(16384) else {
            return;
        };
        let start = seen.borrow().calls;
        seen.borrow_mut().lost_at = Some(start + at);
        // Until it is noticed.
        let mut frames = 0;
        let end = loop {
            let r = gpu.picture(200, 150, |p| {
                p.transform(&Affine::translate(0.3 * frames as f32, 0.0));
                everything(200.0, 150.0, p);
            });
            if r.is_err() {
                break r;
            }
            // A picture in which something is missing doesn't come out as if it were right.
            assert!(seen.borrow().calls <= start + at, "{at}");
            frames += 1;
            assert!(frames < 100);
        };
        assert_eq!(end.err(), Some(Lost));
        assert_eq!(gpu.with_renderer(|_| ()), Err(Lost));
        gpu.trim();
        at += 1 + round / 6;
    }
}

/// Drivers say once that there was no memory, and then go on as if nothing had happened.
#[test]
fn without_memory_everything_has_to_be_made_again() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    if !gpu.info().software {
        return left_out("a real graphics processor may find that much memory");
    }
    let huge = TextureInfo::new(16384, 16384, Format::Rgba32f);
    let made = gpu.with_renderer(|r| {
        r.device().texture(&huge);
    });
    // Drivers for Vulkan take memory from the system, which often says yes until somebody writes into it.
    if common::is_vulkan() && made.is_ok() {
        return left_out("the driver says that it has that much memory");
    }
    assert_eq!(made, Err(Lost));
    assert_eq!(gpu.picture(10, 10, |_| ()).err(), Some(Lost));
}

/// There may be textures of 32768 pixels, but quads have smaller numbers.
#[test]
fn a_picture_that_is_wider_than_others_can_be() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let most = gpu.info().max_texture;
    let width = most + 6;
    let all = Rect::new(0.0, 0.0, width as f32, 2.0);
    let is = gpu.picture(width, 2, |p| p.fill_rect(all, WHITE)).unwrap();
    for (i, pixel) in is.pixels().iter().enumerate() {
        let right = if i as u32 % width < most { u32::MAX } else { 0 };
        assert_eq!(*pixel, right, "{most}, {i}");
    }
}

/// Nobody can have so many pixels, so nobody looks for the memory.
#[test]
fn a_picture_that_is_too_large() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let is = gpu.picture(100_000, 100_000, |p| p.fill_rect(RECT, WHITE));
    assert!(is.is_err());
}

#[test]
fn nothing_is_left_after_thousands_of_frames() {
    let Some((gpu, seen)) = checked(16384) else {
        return;
    };
    seen.borrow_mut().gentle = true;
    let count = std::env::var("MOSAIC_FRAMES").map_or(1300, |n| n.parse().unwrap());
    let mut marks = Vec::new();
    for i in 0..count {
        // An animation, with a new image and a new path in every frame, in a window that changes its size at times.
        let step = i / 100 % 7;
        let (width, height) = (80 + 30 * step, 60 + 10 * (6 - step));
        let color = 0xff00_0000 | (i * 77 % (1 << 24));
        let image = Image::new(Pixmap::from_pixels(140, 40, vec![color; 5600]).unwrap());
        gpu.picture(width, height, |p| {
            everything(width as f32, height as f32, p);
            p.image(&image, Rect::new(5.0, 5.0, 50.0, 30.0), 1.0);
            p.fill_path(&blob(i as usize, 40.0), FillRule::NonZero, &RED.into());
            let radius = (i % 300) as f32 * 0.1;
            let dot = RRect::circle(Point::new(50.0, 50.0), radius);
            p.shadow(
                &dot,
                &Shadow {
                    blur: (i % 170) as f32 * 0.2,
                    ..Shadow::default()
                },
            );
        })
        .unwrap();
        if i > 1000 && i % 100 == 99 {
            let seen = seen.borrow();
            marks.push((
                seen.textures.len(),
                seen.buffers.len(),
                seen.bytes(),
                common::resident(),
            ));
        }
    }
    println!("textures, buffers, their bytes, kilobytes of the process: {marks:?}");
    let (first, last) = (marks[0], marks[marks.len() - 1]);
    assert!(last.0 <= first.0 + 2 && last.1 <= 3, "{marks:?}");
    assert!(last.2 <= first.2 * 2, "{marks:?}");
    drop(gpu);
    let seen = seen.borrow();
    assert!(seen.pipelines <= 5);
}

/// Lines three texels wide, one across the other, so that half the size looks different.
fn grid(width: u32, height: u32) -> Image {
    let texel = |i: u32| {
        let (x, y) = (i % width, i / width);
        let color = 0xff00_0000 | (x / 16 % 256) << 16 | (y / 16 % 256) << 8;
        color | if (x / 3 + y / 3) % 2 == 0 { 255 } else { 0 }
    };
    let pixels = (0..width * height).map(texel).collect();
    Image::new(Pixmap::from_pixels(width, height, pixels).unwrap())
}

#[test]
fn pictures_that_are_longer_than_a_texture_stay_sharp() {
    let Some((gpu, seen)) = checked(1024) else {
        return;
    };
    for (width, height) in [(3000, 90), (200, 5000), (2100, 2300)] {
        let image = grid(width, height);
        let (w, h) = (width as f32, height as f32);
        for at in [0.0, 0.31, 0.5, 0.97] {
            let (x, y) = ((-at * w).round(), (-at * h).round());
            let rect = Rect::new(x, y, w, h);
            same(&gpu, 400, 300, &|p| p.image(&image, rect, 1.0));
            // Between the texels, enlarged, mirrored and turned.
            same(&gpu, 400, 300, &|p| {
                p.image(&image, Rect::new(x + 0.4, y + 0.3, w * 1.3, h * 1.2), 0.7);
            });
            same(&gpu, 400, 300, &|p| {
                p.transform(&Affine::new(-1.0, 0.0, 0.0, 1.0, 300.0, 10.0));
                p.image(&image, rect, 1.0);
            });
            same(&gpu, 400, 300, &|p| {
                p.transform(&Affine::new(0.8, 0.6, -0.6, 0.8, 200.0, 20.0));
                p.image(&image, rect, 1.0);
            });
            // Its last texels go on beyond its edges.
            same(&gpu, 400, 300, &|p| {
                let far = Rect::new(x - 500.0, y - 450.0, w, h);
                let paint = Paint::Image(ImagePaint::new(&image, far, 1.0));
                p.fill_rrect(
                    &RRect::uniform(Rect::new(20.0, 20.0, 300.0, 200.0), 9.0),
                    &paint,
                );
            });
        }
    }
    // Scrolling sends it in parts, now and then, and painting only a few pixels doesn't send others.
    let image = grid(300, 8000);
    let place = target(&gpu, 400, 300);
    let all = IRect::new(0, 0, 400, 300);
    let (mut most, mut sum) = (0, 0);
    for i in 0..300 {
        let few = IRect::new(i % 90, 100, 20, 10);
        for parts in [all, few] {
            let stats = paint(&gpu, (place, 400, 300), &mut vec![parts], &mut |p| {
                p.image(&image, Rect::new(0.0, i as f32 * -20.0, 300.0, 8000.0), 1.0);
            });
            (most, sum) = (most.max(stats.bytes), sum + stats.bytes);
        }
    }
    assert!(most < 300 * 1024 * 4 + 5000, "{most}");
    assert!(sum < 40_000_000, "{sum}");
    assert!(seen.borrow().bytes() < 100_000_000);
}

#[test]
fn memory_for_very_much_is_given_back() {
    let Some((gpu, seen)) = checked(16384) else {
        return;
    };
    seen.borrow_mut().gentle = true;
    let little = |i: usize| {
        gpu.picture(200, 100, |p| {
            p.fill_rrect(
                &RRect::uniform(Rect::new((i % 90) as f32, 5.0, 60.0, 40.0), 7.5),
                &RED.into(),
            );
            p.fill_path(&blob(i % 5, 40.0), FillRule::NonZero, &WHITE.into());
        })
        .unwrap();
    };
    let much = || {
        let image = |i: u32| Image::new(Pixmap::from_pixels(120, 120, vec![!i; 14400]).unwrap());
        let images: Vec<Image> = (0..500).map(image).collect();
        gpu.picture(1000, 800, |p| {
            for i in 0..100_000 {
                let (x, y) = ((i % 1000) as f32, (i / 1000) as f32 * 7.0);
                p.fill_rrect(&RRect::uniform(Rect::new(x, y, 1.5, 5.5), 0.5), &RED.into());
            }
            for (i, image) in images.iter().enumerate() {
                let (x, y) = ((i % 40) as f32 * 22.0, (i / 40) as f32 * 50.0);
                p.image(image, Rect::new(x, y, 120.0, 120.0), 1.0);
                p.fill_path(&blob(i, 300.0), FillRule::NonZero, &WHITE.into());
            }
        })
        .unwrap();
    };
    (0..5).for_each(little);
    let usual = seen.borrow().bytes();
    much();
    assert!(seen.borrow().bytes() > 40_000_000);
    gpu.trim();
    let trimmed = seen.borrow().bytes();
    assert!(trimmed < 100_000, "{trimmed}");
    // Without being asked to it takes longer.
    much();
    (0..2100).for_each(little);
    let later = seen.borrow().bytes();
    assert!(later < usual + 9_000_000, "{later}, before {usual}");
    same(&gpu, 200, 150, &|p| everything(200.0, 150.0, p));
}

#[test]
fn large_pictures_are_not_sent_again_and_again() {
    let Some((gpu, seen)) = checked(16384) else {
        return;
    };
    seen.borrow_mut().gentle = true;
    // Each is more than what is usually kept. Two windows show one each, or somebody moves from one to the other.
    let image = |i: u32| {
        let pixels = vec![0xff00_0000 | i; 4500 * 4000];
        Image::new(Pixmap::from_pixels(4500, 4000, pixels).unwrap())
    };
    let images = [image(1), image(2)];
    let place = target(&gpu, 100, 80);
    let mut sent = Vec::new();
    for i in 0..60 {
        let stats = paint(
            &gpu,
            (place, 100, 80),
            &mut vec![IRect::new(0, 0, 100, 80)],
            &mut |p| p.image(&images[i % 2], Rect::new(0.0, 0.0, 4500.0, 4000.0), 1.0),
        );
        sent.push(stats.bytes >> 20);
    }
    assert!(sent[10..].iter().all(|mb| *mb == 0), "{sent:?}");
    // They still go when nobody looks at them any more.
    for _ in 0..1100 {
        gpu.picture(10, 10, |p| p.fill_rect(Rect::new(1.0, 1.0, 5.0, 5.0), RED))
            .unwrap();
    }
    assert!(seen.borrow().bytes() < 10_000_000);
}

#[test]
fn a_refused_shader_does_not_take_the_others_with_it() {
    let Some((gpu, seen)) = checked(16384) else {
        return;
    };
    let layer = |p: &mut dyn Painter, blend, blur| {
        p.fill_rect(Rect::new(0.0, 0.0, 200.0, 100.0), WHITE);
        p.push_layer(&Layer {
            blend,
            blur,
            ..Layer::new(Rect::new(0.0, 0.0, 200.0, 100.0))
        });
        p.fill_rect(Rect::new(50.0, 30.0, 70.0, 40.0), RED);
        p.pop_layer();
    };
    let next = seen.borrow().pipelines;
    seen.borrow_mut().refuse = Some(next);
    gpu.picture(200, 100, |p| layer(p, Blend::Plus, 0.0))
        .unwrap();
    assert_eq!(seen.borrow().refuse, None);
    same(&gpu, 200, 100, &|p| layer(p, Blend::Normal, 5.0));
}

/// Nothing is painted where the result would be, so nobody may look there: textures begin with whatever was in the memory
/// before.
#[test]
fn what_cannot_be_blurred_is_left_out() {
    for is_layer in [true, false] {
        let Some((gpu, seen)) = checked(16384) else {
            return;
        };
        let next = seen.borrow().pipelines;
        seen.borrow_mut().refuse = Some(next);
        for _ in 0..2 {
            let is = gpu
                .picture(200, 100, |p| {
                    p.fill_rect(Rect::new(0.0, 0.0, 200.0, 100.0), WHITE);
                    if is_layer {
                        p.push_layer(&Layer {
                            blur: 5.0,
                            ..Layer::new(Rect::new(0.0, 0.0, 200.0, 100.0))
                        });
                        p.fill_rect(RECT, RED);
                        p.pop_layer();
                    } else {
                        p.backdrop_blur(&RECT.into(), 5.0);
                    }
                })
                .unwrap();
            assert_eq!(seen.borrow().refuse, None);
            assert!(is.pixels().iter().all(|p| *p == u32::MAX));
        }
    }
}
