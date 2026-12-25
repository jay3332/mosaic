//! Pixels that functions of a program compute, in the middle of other things. The software renderer computes the same ones with functions in
//! Rust.

mod common;
#[path = "common/programs.rs"]
mod programs;
#[path = "../../mosaic_shader/tests/common/mod.rs"]
mod shader;

use common::{Difference, compare};
use mosaic_gpu::Gpu;
use mosaic_paint::{
    Affine, Backdrop, Color, Computed, IRect, Painter, PixelShader, Pixmap, Point, Rect, Reference,
    Renderer, png,
};
use mosaic_shader::{Number, OnStop, Pixel, Stop};
use programs::{BLUE, FUNCTIONS, Function, HEIGHT, WIDTH, background};

/// The functions of `FUNCTIONS`, and their shaders.
fn functions() -> (Vec<Function>, Vec<Pixel>) {
    let program = shader::effect::with_layer(include_str!("programs.mos"));
    let mut pixels = Vec::new();
    let all = FUNCTIONS.iter().enumerate().map(|(i, (name, reference))| {
        let func = shader::find(&program, name);
        let pixel = Pixel::new(&program, func, OnStop::Magenta).expect("it is one");
        let values = [Number::Int(BLUE.into()), Number::Int(200)];
        let values = pixel
            .values(&values[..pixel.inputs.len()])
            .expect("they fit");
        let function = Function {
            key: i as u64 + 1,
            glsl: pixel.glsl.clone(),
            metal: pixel.metal.clone(),
            is_effect: pixel.is_effect,
            values,
            reference: *reference,
        };
        pixels.push(pixel);
        function
    });
    (all.collect(), pixels)
}

/// With `MOSAIC_BLESS`, the file is written.
#[test]
fn browsers_have_the_same_shaders() {
    let text = programs::text(&functions().0);
    if std::env::var_os("MOSAIC_BLESS").is_some() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/programs.glsl");
        std::fs::write(path, &text).unwrap();
        return;
    }
    assert!(
        text == include_str!("programs.glsl"),
        "run it with MOSAIC_BLESS=1"
    );
    let (read, made) = (programs::functions(), functions().0);
    for (read, made) in read.iter().zip(&made) {
        assert_eq!((&read.glsl, &read.values), (&made.glsl, &made.values));
        assert_eq!(read.is_effect, made.is_effect);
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

#[test]
fn pictures_match() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    println!("{:?}", gpu.info());
    let functions = functions().0;
    let scenes = programs::scenes(&functions);
    let mut problems = Vec::new();
    // Twice, because the second frame finds everything there.
    for round in 0..2 {
        for (name, draw) in &scenes {
            let d = both(&gpu, name, draw);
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
    let (functions, pixels) = functions();
    let [places, stops, mirror, _] = &functions[..] else {
        panic!("others");
    };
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
        let stop = pixels[1].stop(*number).expect("it is one");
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
    let functions = functions().0;
    let places = &functions[0];
    for shader in [
        None,
        Some(PixelShader {
            key: 99,
            glsl: ["nonsense"; 2],
            metal: "nonsense",
            runner: &mosaic_gpu::SHADERS,
        }),
    ] {
        let draw = |p: &mut dyn Painter| {
            background(p);
            p.transform(&Affine::rotate(30.0).around(Point::new(160.0, 120.0)));
            let rect = Rect::new(50.0, 60.0, 180.0, 130.0);
            let reference = |at: Point, behind: &Backdrop| (places.reference)(at, rect, behind);
            let mut computed = Computed::new(rect, Reference::Shared(&reference));
            computed.shader = shader;
            computed.values = &places.values;
            p.computed(&computed);
            computed.is_effect = true;
            p.computed(&computed);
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
    let functions = functions().0;
    let (places, mirror) = (&functions[0], &functions[2]);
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
