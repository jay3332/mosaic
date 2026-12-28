//! Compares pictures with those of the software renderer, which defines what is right.

mod common;
#[allow(dead_code)]
#[path = "../../mosaic_paint/tests/random/mod.rs"]
mod random;
#[allow(dead_code)]
#[path = "../../mosaic_paint/tests/scenes/mod.rs"]
mod scenes;

use common::compare;
use mosaic_paint::{Color, IRect, Layer, Painter, Pixmap, Point, RRect, Rect, Renderer, png};
use scenes::{HEIGHT, WIDTH};

fn save(name: &str, pixmap: &Pixmap) {
    if let Some(dir) = std::env::var_os("MOSAIC_PICTURES") {
        let path = std::path::Path::new(&dir).join(name).with_extension("png");
        std::fs::write(path, png::encode(pixmap)).unwrap();
    }
}

/// Colorful stripes and spots, some of them soft.
fn colorful(p: &mut dyn Painter, width: f32, height: f32) {
    p.fill_rect(Rect::new(0.0, 0.0, width, height), Color::WHITE);
    let colors = [0xef4444ff, 0x3b82f6ff, 0x111827ff, 0x10b981ff, 0xf59e0bff];
    for i in 0..(width / 40.0) as usize {
        let x = i as f32 * 40.0;
        let color = Color::hex(colors[i % colors.len()]);
        p.fill_rect(Rect::new(x, 0.0, 4.0 + (i % 7) as f32 * 5.0, height), color);
        let spot = RRect::circle(Point::new(x, i as f32 * 37.0 % height), 14.0);
        p.fill_rrect(&spot, &Color::hex(colors[(i + 2) % colors.len()]).into());
    }
}

#[test]
fn blurs_match() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let mut software = Renderer::new();
    let mut problems = Vec::new();
    for sigma in [
        0.5, 1.0, 2.0, 3.9, 4.5, 5.5, 7.0, 8.0, 9.0, 12.0, 15.5, 17.0, 30.0, 50.0, 100.0, 300.0,
    ] {
        for behind in [true, false] {
            let draw = |p: &mut dyn Painter| {
                let all = Rect::new(0.0, 0.0, 400.0, 300.0);
                if behind {
                    colorful(p, 400.0, 300.0);
                    p.backdrop_blur(
                        &RRect::uniform(Rect::new(23.0, 31.0, 333.0, 222.0), 20.0),
                        sigma,
                    );
                } else {
                    p.fill_rect(all, Color::WHITE);
                    p.push_layer(&Layer {
                        blur: sigma,
                        ..Layer::new(all)
                    });
                    p.clip_rrect(&Rect::new(60.0, 50.0, 201.0, 155.0).into());
                    colorful(p, 400.0, 300.0);
                    p.pop_layer();
                }
            };
            let mut right = Pixmap::new(400, 300);
            let all = right.bounds();
            draw(&mut software.paint(&mut right, all));
            let other = gpu.picture(400, 300, |p| draw(p)).unwrap();
            let d = compare(&right, &other);
            println!("{sigma:5} {behind:5} {d:?}");
            if d.mean > 0.9 || d.flat > 6 {
                problems.push(format!("{sigma} {behind}: {d:?}"));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// Glass that is only a few pixels high or wide, everywhere on the coarser grid of a strong blur. The outermost pixels of that grid may be
/// hardly covered, but what is behind the glass there has to count as much as in software.
#[test]
fn blurs_of_strips_match() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let mut software = Renderer::new();
    let (width, height) = (420, 340);
    let mut problems = Vec::new();
    for sigma in [5.0, 7.0, 16.0, 35.0, 70.0, 200.0, 500.0] {
        for is_upright in [false, true] {
            let strips = (0..120).map(|i| {
                let (long, short) = (9 + i % 13, 1 + i * 7 % 19);
                let (x, y) = (i % 12 * 35 + i % 3, i / 12 * 33 + i * 5 % 11);
                if is_upright {
                    IRect::new(x, y, short, long)
                } else {
                    IRect::new(x, y, long, short)
                }
            });
            let draw = |p: &mut dyn Painter| {
                // Lines along the strips, of which each is unlike its neighbors.
                for i in 0..u32::max(width, height) {
                    let color = Color::hex(i.wrapping_mul(2_654_435_761) | 255);
                    let (at, all) = (i as f32, width.max(height) as f32);
                    p.fill_rect(
                        if is_upright {
                            Rect::new(at, 0.0, 1.0, all)
                        } else {
                            Rect::new(0.0, at, all, 1.0)
                        },
                        color,
                    );
                }
                for strip in strips.clone() {
                    p.backdrop_blur(&Rect::from(strip).into(), sigma);
                }
            };
            let mut right = Pixmap::new(width, height);
            let all = right.bounds();
            draw(&mut software.paint(&mut right, all));
            let other = gpu.picture(width, height, |p| draw(p)).unwrap();
            let far = |strip: &IRect| {
                let rows = strip.top..strip.bottom;
                let places = rows.flat_map(|y| (strip.left..strip.right).map(move |x| (x, y)));
                let pairs = places.map(|(x, y)| (right.get(x, y), other.get(x, y)));
                let far = pairs.flat_map(|(a, b)| {
                    let pairs = a.to_le_bytes().into_iter().zip(b.to_le_bytes());
                    pairs.map(|(a, b)| a.abs_diff(b))
                });
                far.max().unwrap_or(0)
            };
            let worst = strips.clone().max_by_key(far).unwrap();
            println!("{sigma:5} {is_upright:5} {:3} {worst:?}", far(&worst));
            if far(&worst) > 4 {
                problems.push((sigma, far(&worst), worst));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn scenes_match() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    println!("{:?}", gpu.info());
    let mut software = Renderer::new();
    let mut problems = Vec::new();
    for round in 0..2 {
        for scene in scenes::all() {
            let mut right = Pixmap::new(WIDTH, HEIGHT);
            let all = right.bounds();
            scenes::paint(&scene, &mut software.paint(&mut right, all));
            let other = gpu
                .picture(WIDTH, HEIGHT, |p| scenes::paint(&scene, p))
                .unwrap();
            let d = compare(&right, &other);
            println!("{:20} {d:?}", scene.name);
            save(scene.name, &other);
            save(&format!("{}_right", scene.name), &right);
            if d.mean > 0.5 || d.flat > 4 {
                problems.push(format!("{} ({round}): {d:?}", scene.name));
            }
        }
    }
    let error = gpu.with_renderer(|r| r.device().check()).unwrap();
    assert_eq!(error, None);
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn random_pictures_match() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let mut software = Renderer::new();
    let things = random::things();
    let background = Color::from_premultiplied(0xff30_60a0);
    let mut problems = Vec::new();
    let (mut sum, mut n) = (0.0, 0);
    let count = std::env::var("MOSAIC_RANDOM").map_or(600, |n| n.parse().unwrap());
    let first: u64 = std::env::var("MOSAIC_FIRST").map_or(0, |n| n.parse().unwrap());
    for seed in first..first + count {
        // Every fourth picture has senseless numbers. There is nothing to compare, but nothing may go wrong either.
        let wild = seed % 4 == 0;
        let draw = |p: &mut dyn Painter| {
            p.fill_rect(Rect::new(0.0, 0.0, 80.0, 64.0), background);
            random::draw(p, seed, wild, true, &things);
        };
        let mut right = Pixmap::new(80, 64);
        let all = right.bounds();
        draw(&mut software.paint(&mut right, all));
        let other = gpu.picture(80, 64, |p| draw(p)).unwrap();
        for p in other.pixels() {
            let [r, g, b, a] = p.to_le_bytes();
            assert!(r <= a && g <= a && b <= a, "{seed}: {p:08x}");
        }
        if wild {
            continue;
        }
        let d = compare(&right, &other);
        sum += d.mean;
        n += 1;
        if d.mean > 1.0 || d.flat > 6 {
            problems.push((d.mean + f64::from(d.flat) * 0.1, seed, d));
            save(&format!("random_{seed}"), &other);
            save(&format!("random_{seed}_right"), &right);
        }
    }
    let error = gpu.with_renderer(|r| r.device().check()).unwrap();
    assert_eq!(error, None);
    problems.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mean = sum / f64::from(n);
    println!("mean {mean}, {} problems", problems.len());
    for p in problems.iter().take(40) {
        println!("{p:?}");
    }
    // Mesa's software rounds colors before it blends them, as the software renderer does, and has 0.006. Graphics processors
    // blend what isn't rounded yet, and then one channel in 40 is off by 1.
    assert!(mean < 0.03, "{mean}");
    // Something thin that lies exactly between two pixels is on one of them, which depends on the last bit of a number. That
    // happens once in several hundred of these pictures, for example with a dash, and changes few pixels.
    assert!(problems.len() <= 1 + n as usize / 400);
    assert!(problems.iter().all(|p| p.2.mean < 2.0), "{problems:#?}");
}
