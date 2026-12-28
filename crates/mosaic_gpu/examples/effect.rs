//! How long a frame with an effect takes, with `examples/glass.mos` in a window of 1920 × 1080: `cargo run --release -p mosaic_gpu --example effect`.
//!
//! The processor takes many seconds for everything, so it paints that only twice, or as often as the first argument says.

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

mod measure;

use measure::{Samples, Short, Timer, since};

const SOURCE: &str = include_str!("../../../examples/glass.mos");

/// The least time, and the middle with where most are, in ms.
fn show(what: &str, times: &Samples, card: &Samples) {
    let least = Short(times.least());
    println!("{what:45} {least:>8}   {times:26} {card}");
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
    println!(
        "{:45} {:>8}   {:26} by the clock of the card",
        "ms", "least", "middle"
    );
    let count = std::env::args().nth(1).and_then(|count| count.parse().ok());
    let mut pixels = Pixmap::new(1920, 1080);
    let mut renderer = Renderer::new();
    for (what, area, count) in [
        ("everything", all, count.unwrap_or(2)),
        ("the round glass", glass, 10),
    ] {
        let mut times = Samples::default();
        for _ in 0..count {
            let start = Instant::now();
            session
                .scene()
                .paint(&mut renderer.paint(&mut pixels, area), area);
            times.add(since(start));
        }
        show(&format!("processor, {what}"), &times, &Samples::default());
    }

    let gpu = match Gpu::offscreen() {
        Ok(gpu) => gpu,
        Err(why) => return println!("no graphics card: {why}"),
    };
    println!("{} ({})", gpu.info().name, gpu.info().driver);
    let timer = Timer::new(&gpu);
    gpu.with_renderer(|r| {
        let info = TextureInfo::new(1920, 1080, Format::Rgba8);
        let target = Target::Texture(r.device().texture(&info));
        let mut frames = |what: &str, area: IRect, count: usize| {
            let (mut times, mut card) = (Samples::default(), Samples::default());
            for _ in 0..count {
                let start = Instant::now();
                if let Some(timer) = &timer {
                    timer.start();
                }
                let mut parts = vec![area];
                r.record(1920, 1080, &mut parts, &mut |p| {
                    session.scene().paint(p, area);
                });
                r.finish(target, &parts, Load::Keep);
                if let Some(timer) = &timer {
                    timer.stop();
                }
                r.device().submit();
                // One pixel, which is there when everything before it is.
                r.device().read(target, IRect::new(0, 0, 1, 1));
                times.add(since(start));
                if let Some(time) = timer.as_ref().and_then(Timer::wait) {
                    card.add(time);
                }
            }
            show(&format!("card, {what}"), &times, &card);
        };
        frames("the first frame with its shaders", all, 1);
        frames("everything, until it is painted", all, 200);
        frames("the round glass, until it is painted", glass, 200);
    })
    .expect("the card is there");
}
