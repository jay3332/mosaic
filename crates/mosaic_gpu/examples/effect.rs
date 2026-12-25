//! How long a frame with an effect takes, with `examples/glass.mos` in a window of 1920 × 1080: `cargo run --release -p mosaic_gpu --example effect`.

use std::rc::Rc;
use std::time::Instant;

use mosaic_check::Project;
use mosaic_gpu::Gpu;
use mosaic_gpu::device::{Format, TextureInfo};
use mosaic_gpu::{Load, Target};
use mosaic_interp::Options;
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Session, Setup};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_paint::{IRect, Pixmap, Renderer};
use mosaic_scene::Size;

const SOURCE: &str = include_str!("../../../examples/glass.mos");

/// The least and the middle time of some runs, in ms.
fn time(what: &str, count: usize, mut run: impl FnMut()) {
    let mut times: Vec<f64> = (0..count)
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!(
        "{what:50} {:9.3} ms {:9.3} ms",
        times[0],
        times[times.len() / 2]
    );
}

fn main() {
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let checked = mosaic_check::check(&Project::single("glass.mos", SOURCE));
    let program = Rc::new(mono_with(checked.program, &options).expect("a program that ends"));
    let setup = Setup {
        component: Some("App".into()),
        size: Size::new(1920.0, 1080.0),
        ..Setup::default()
    };
    let options = Options {
        shaders: Some(&mosaic_gpu::SHADERS),
        ..Options::default()
    };
    let mut session = Session::start(program, Box::new(Memory::default()), setup, options)
        .expect("the example has an `App`");

    let all = IRect::new(0, 0, 1920, 1080);
    // Around the round glass, which is what a movement of it paints.
    let glass = IRect::new(50, 66, 192, 192);
    println!("{:50} {:>12} {:>12}", "", "least", "middle");
    let mut pixels = Pixmap::new(1920, 1080);
    let mut renderer = Renderer::new();
    for (what, area, count) in [("everything", all, 2), ("the round glass", glass, 5)] {
        time(&format!("processor, {what}"), count, || {
            session
                .scene()
                .paint(&mut renderer.paint(&mut pixels, area), area);
        });
    }

    let gpu = match Gpu::offscreen() {
        Ok(gpu) => gpu,
        Err(why) => return println!("no graphics card: {why}"),
    };
    println!("{:?}", gpu.info());
    gpu.with_renderer(|r| {
        let info = TextureInfo::new(1920, 1080, Format::Rgba8);
        let target = Target::Texture(r.device().texture(&info));
        let mut frame = |area: IRect, waits: bool| {
            let mut parts = vec![area];
            r.record(1920, 1080, &mut parts, &mut |p| {
                session.scene().paint(p, area);
            });
            r.finish(target, &parts, Load::Keep);
            if waits {
                // One pixel, which is there when everything before it is.
                r.device().read(target, IRect::new(0, 0, 1, 1));
            }
        };
        time("card, the first frame with its shaders", 1, || {
            frame(all, true)
        });
        for (what, area) in [("everything", all), ("the round glass", glass)] {
            time(&format!("card, {what}, until it is painted"), 200, || {
                frame(area, true)
            });
        }
    })
    .expect("the card is there");
}
