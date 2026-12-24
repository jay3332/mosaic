//! Pixels that functions of a program compute, in the middle of other things. The software renderer computes the same ones with functions in
//! Rust.

mod common;
#[path = "../../mosaic_shader/tests/common/mod.rs"]
mod shader;

use common::{Difference, compare};
use mosaic_gpu::Gpu;
use mosaic_paint::{
    Affine, Backdrop, Blend, Color, Computed, IRect, Layer, Painter, PixelShader, Pixmap, Point,
    RRect, Rect, Renderer, png,
};
use mosaic_shader::{Number, OnStop, Pixel, Stop};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

/// A function in both forms.
struct Function {
    key: u64,
    pixel: Pixel,
    values: Vec<f32>,
    reference: Reference,
}

type Reference = fn(Point, Rect, &Backdrop) -> Color;

impl Function {
    fn paint(&self, p: &mut dyn Painter, rect: Rect) {
        let [vertex, fragment] = &self.pixel.glsl;
        p.computed(&Computed {
            rect,
            shader: Some(PixelShader {
                key: self.key,
                glsl: [vertex, fragment],
                metal: &self.pixel.metal,
            }),
            values: &self.values,
            reference: &|at, behind| (self.reference)(at, rect, behind),
            is_effect: self.pixel.is_effect,
        });
    }
}

const BLUE: u8 = 40;

fn places(at: Point, rect: Rect, _: &Backdrop) -> Color {
    let part = |v: f32, size: f32| (v / size * 255.0).round() as u8;
    Color::rgba(
        part(at.x, rect.width()),
        part(at.y, rect.height()),
        BLUE,
        200,
    )
}

fn stops(at: Point, rect: Rect, _: &Backdrop) -> Color {
    if at.x < rect.width() / 2.0 {
        Color::hex(0x2080_c0ff)
    } else {
        Color::hex(0xff00_ffff)
    }
}

fn mirror(at: Point, rect: Rect, behind: &Backdrop) -> Color {
    if at.x < 10.0 {
        return Color::CLEAR;
    }
    let color = behind.at(Point::new(at.x, rect.height() - at.y));
    Color::rgba(color.g, color.b, color.r, color.a)
}

fn larger(at: Point, _: Rect, behind: &Backdrop) -> Color {
    behind.at(Point::new(at.x / 3.0, at.y / 3.0))
}

/// `places`, `stops`, `mirror` and `larger`.
fn functions() -> [Function; 4] {
    let program = shader::effect::with_layer(include_str!("programs.mos"));
    let function = |key, name, values: &[Number], reference: Reference| {
        let func = shader::find(&program, name);
        let pixel = Pixel::new(&program, func, OnStop::Magenta).expect("it is one");
        let values = pixel.values(values).expect("they fit");
        Function {
            key,
            pixel,
            values,
            reference,
        }
    };
    let values = [Number::Int(BLUE.into()), Number::Int(200)];
    [
        function(1, "Places.pixel", &values, places),
        function(2, "stops", &[], stops),
        function(3, "mirror", &[], mirror),
        function(4, "larger", &[], larger),
    ]
}

fn background(p: &mut dyn Painter) {
    p.fill_rect(
        Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
        Color::WHITE,
    );
    for i in 0..20 {
        let i = i as f32;
        let color = Color::rgb(
            (i * 12.0) as u8,
            200 - (i * 9.0) as u8,
            (i * 71.0 % 255.0) as u8,
        );
        p.fill_rect(Rect::new(i * 16.0, i * 5.0, 9.0, 150.0), color);
        let dot = RRect::circle(Point::new(i * 17.0, 235.0 - i * 9.0), 8.0);
        p.fill_rrect(&dot, &Color { a: 180, ..color }.into());
    }
}

fn save(name: &str, pixmap: &Pixmap) {
    if let Some(dir) = std::env::var_os("MOSAIC_PICTURES") {
        let path = std::path::Path::new(&dir).join(name).with_extension("png");
        std::fs::write(path, png::encode(pixmap)).unwrap();
    }
}

fn both(gpu: &Gpu, name: &str, draw: &dyn Fn(&mut dyn Painter)) -> Difference {
    let mut right = Pixmap::new(WIDTH, HEIGHT);
    let all = right.bounds();
    draw(&mut Renderer::new().paint(&mut right, all));
    let other = gpu.picture(WIDTH, HEIGHT, |p| draw(p)).unwrap();
    save(name, &other);
    save(&format!("{name}_right"), &right);
    let error = gpu
        .with_renderer(|r| r.refused().or_else(|| r.device().check()))
        .unwrap();
    assert_eq!(error, None, "{name}");
    let d = compare(&right, &other);
    println!("{name:20} {d:?}");
    d
}

type Scene<'a> = (&'a str, &'a dyn Fn(&mut dyn Painter));

#[test]
fn pictures_match() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    println!("{:?}", gpu.info());
    let all = functions();
    let [places, stops, mirror, larger] = &all;
    let large = Rect::new(30.0, 20.0, 200.0, 150.0);
    let turned = Affine::rotate(17.0).around(Point::new(160.0, 120.0));
    let round = RRect::uniform(Rect::new(60.0, 40.0, 180.0, 130.0), 45.0);
    let half = |blend, opacity| Layer {
        opacity,
        blend,
        ..Layer::new(Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32))
    };
    let scenes: &[Scene] = &[
        ("plain", &|p| places.paint(p, large)),
        ("magenta", &|p| stops.paint(p, large)),
        ("scaled", &|p| {
            p.transform(&Affine::scale(1.5, 1.25));
            places.paint(p, Rect::new(10.3, 20.7, 140.0, 90.0));
        }),
        ("turned", &|p| {
            p.transform(&turned);
            places.paint(p, large);
        }),
        ("skewed", &|p| {
            p.transform(&Affine {
                c: 0.9,
                ..Affine::IDENTITY
            });
            places.paint(p, Rect::new(-20.0, 30.0, 150.0, 140.0));
        }),
        ("clipped", &|p| {
            p.clip_rrect(&round);
            places.paint(p, large);
        }),
        ("cut", &|p| {
            places.paint(p, Rect::new(-50.0, -70.0, 900.0, 200.0))
        }),
        ("faded", &|p| {
            p.push_layer(&half(Blend::Normal, 0.4));
            places.paint(p, large);
            stops.paint(p, Rect::new(100.0, 60.0, 200.0, 150.0));
            p.pop_layer();
        }),
        ("multiplied", &|p| {
            p.push_layer(&half(Blend::Multiply, 1.0));
            places.paint(p, large);
            p.pop_layer();
        }),
        ("mirror", &|p| mirror.paint(p, large)),
        ("mirror_turned", &|p| {
            p.transform(&turned);
            mirror.paint(p, large);
        }),
        ("mirror_clipped", &|p| {
            p.clip_rrect(&round);
            mirror.paint(p, large);
        }),
        ("mirror_cut", &|p| {
            p.transform(&Affine::scale(1.3, 1.3));
            mirror.paint(p, Rect::new(-50.0, 40.0, 150.0, 400.0));
        }),
        ("larger", &|p| larger.paint(p, large)),
        // Each sees the one before, also through a blur, and where nothing was painted.
        ("chain", &|p| {
            places.paint(p, Rect::new(40.0, 30.0, 100.0, 100.0));
            mirror.paint(p, large);
            larger.paint(p, Rect::new(100.0, 50.0, 150.0, 150.0));
            p.backdrop_blur(
                &RRect::uniform(Rect::new(20.0, 90.0, 250.0, 60.0), 9.0),
                5.0,
            );
            mirror.paint(p, Rect::new(150.0, 5.0, 100.0, 200.0));
        }),
        ("in_a_layer", &|p| {
            p.push_layer(&half(Blend::Normal, 0.7));
            places.paint(p, Rect::new(60.0, 50.0, 100.0, 100.0));
            mirror.paint(p, large);
            p.pop_layer();
        }),
    ];
    let mut problems = Vec::new();
    // Twice, because the second frame finds everything there.
    for round in 0..2 {
        for (name, draw) in scenes {
            let d = both(&gpu, name, &|p| {
                background(p);
                p.save();
                draw(p);
                p.restore();
                p.fill_rect(Rect::new(110.0, 100.0, 40.0, 8.0), Color::BLACK);
            });
            if d.mean > 0.4 || d.flat > 3 {
                problems.push(format!("{name} ({round}): {d:?}"));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn it_is_known_where_functions_stop() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let [places, stops, mirror, _] = &functions();
    let paint = |p: &mut dyn Painter| {
        background(p);
        // One stops in a few pixels only.
        stops.paint(p, Rect::new(3.0, 3.0, 21.0, 9.0));
        p.fill_rect(Rect::new(0.0, 0.0, 60.0, 60.0), Color::BLACK);
        places.paint(p, Rect::new(100.0, 100.0, 50.0, 50.0));
        mirror.paint(p, Rect::new(90.0, 100.0, 50.0, 50.0));
    };
    gpu.picture(WIDTH, HEIGHT, |p| paint(p)).unwrap();
    assert_eq!(gpu.with_renderer(|r| r.stops()).unwrap(), []);
    gpu.with_renderer(|r| r.watch(true)).unwrap();
    let picture = gpu.picture(WIDTH, HEIGHT, |p| paint(p)).unwrap();
    let found = gpu.with_renderer(|r| r.stops()).unwrap();
    let mut reasons = Vec::new();
    for (key, number) in &found {
        assert_eq!(*key, stops.key);
        let stop = stops.pixel.stop(*number).expect("it is one");
        reasons.push((stop.reason, stop.message.map(|m| m.as_str().to_owned())));
    }
    reasons.sort_by_key(|(reason, _)| *reason as u32);
    let expected = [
        (Stop::DivideByZero, None),
        (Stop::Panic, Some("too high".into())),
    ];
    assert_eq!(reasons, expected);
    // They are told once, and looking for them changes nothing.
    assert_eq!(gpu.with_renderer(|r| r.stops()).unwrap(), []);
    gpu.with_renderer(|r| r.watch(false)).unwrap();
    let same = gpu.picture(WIDTH, HEIGHT, |p| paint(p)).unwrap();
    assert!(same.pixels() == picture.pixels());
    assert_eq!(gpu.with_renderer(|r| r.stops()).unwrap(), []);
}

/// The processor computes the pixels then, and an effect does nothing.
#[test]
fn without_a_shader_the_picture_is_the_same() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let functions = functions();
    let places = &functions[0];
    for shader in [
        None,
        Some(PixelShader {
            key: 99,
            glsl: ["nonsense"; 2],
            metal: "nonsense",
        }),
    ] {
        let draw = |p: &mut dyn Painter| {
            background(p);
            p.transform(&Affine::rotate(30.0).around(Point::new(160.0, 120.0)));
            let rect = Rect::new(50.0, 60.0, 180.0, 130.0);
            for is_effect in [false, true] {
                p.computed(&Computed {
                    rect,
                    shader,
                    values: &places.values,
                    reference: &|at, behind| (places.reference)(at, rect, behind),
                    is_effect,
                });
            }
        };
        let mut right = Pixmap::new(WIDTH, HEIGHT);
        let all = right.bounds();
        let software = |p: &mut dyn Painter| {
            background(p);
            p.transform(&Affine::rotate(30.0).around(Point::new(160.0, 120.0)));
            places.paint(p, Rect::new(50.0, 60.0, 180.0, 130.0));
        };
        software(&mut Renderer::new().paint(&mut right, all));
        let other = gpu.picture(WIDTH, HEIGHT, |p| draw(p)).unwrap();
        let d = compare(&right, &other);
        assert!(d.mean < 0.4 && d.flat <= 3, "{d:?}");
        let refused = gpu.with_renderer(|r| r.refused()).unwrap();
        assert_eq!(refused.is_some(), shader.is_some(), "{refused:?}");
    }
}

/// A part of a picture that is painted again looks as if all of it was.
#[test]
fn parts_equal_the_whole() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let [places, _, mirror, _] = &functions();
    let draw = |p: &mut dyn Painter| {
        background(p);
        places.paint(p, Rect::new(20.0, 20.0, 120.0, 90.0));
        mirror.paint(p, Rect::new(90.0, 50.0, 150.0, 150.0));
    };
    let whole = gpu.picture(WIDTH, HEIGHT, |p| draw(p)).unwrap();
    use mosaic_gpu::device::{Format, TextureInfo};
    use mosaic_gpu::{Load, Target};
    gpu.with_renderer(|r| {
        let texture = r
            .device()
            .texture(&TextureInfo::new(WIDTH, HEIGHT, Format::Rgba8));
        let all = IRect::new(0, 0, WIDTH as i32, HEIGHT as i32);
        let target = Target::Texture(texture);
        draw(&mut r.paint(WIDTH, HEIGHT, all));
        r.finish(target, &[all], Load::Clear([0.0; 4]));
        for part in [
            IRect::new(30, 30, 40, 7),
            IRect::new(100, 60, 5, 5),
            IRect::new(0, 100, 320, 20),
        ] {
            let mut parts = vec![part];
            r.record(WIDTH, HEIGHT, &mut parts, &mut |p| draw(p));
            r.finish(target, &parts, Load::Keep);
            let found = r.device().read(target, all);
            assert!(found == whole.pixels(), "{part:?}");
        }
        r.device().free_texture(texture);
    })
    .unwrap();
}
