//! Programs in the interpreter with drawings that have `pixel`: a graphics card shows what the processor does.

mod common;

use std::rc::Rc;

use common::compare;
use mosaic_check::Project;
use mosaic_gpu::Gpu;
use mosaic_interp::Options;
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Action, Session, Setup};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_paint::{Pixmap, png};
use mosaic_scene::Size;

fn start(source: &str, size: Size, scale: f32) -> Session {
    let project = Project::single("main.mos", source);
    let checked = mosaic_check::check(&project);
    if let Some(found) = checked.diagnostics.iter().find(|_| !checked.is_ok()) {
        let shown = mosaic_base::render::text(project.sources(), found, false);
        panic!("{shown}");
    }
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = Rc::new(mono_with(checked.program, &options).expect("a program that ends"));
    let setup = Setup {
        component: Some("App".into()),
        size,
        scale,
        ..Setup::default()
    };
    let options = Options {
        shaders: Some(&mosaic_gpu::SHADERS),
        ..Options::default()
    };
    let session = Session::start(program, Box::new(Memory::default()), setup, options);
    let session = session.expect("the setup is right");
    assert_eq!(session.stopped(), None);
    session
}

fn act(session: &mut Session, actions: &str) {
    for action in Action::parse_all(actions).expect("these are actions") {
        session.act(&action).expect("the view is there");
    }
}

/// The window from the processor, and from the graphics card.
fn both(gpu: &Gpu, session: &mut Session) -> [Pixmap; 2] {
    let right = session.picture();
    let scene = session.scene();
    let paint = |p: &mut mosaic_gpu::Canvas| scene.paint(p, right.bounds());
    let other = gpu.picture(right.width(), right.height(), paint).unwrap();
    let refused = gpu.with_renderer(|r| r.refused().or_else(|| r.device().check()));
    assert_eq!(refused.unwrap(), None);
    [right, other]
}

#[track_caller]
fn check(gpu: &Gpu, session: &mut Session, name: &str) {
    let [right, other] = both(gpu, session);
    if let Some(dir) = std::env::var_os("MOSAIC_PICTURES") {
        for (kind, picture) in [("", &other), ("_right", &right)] {
            let file = std::path::Path::new(&dir).join(format!("{name}{kind}.png"));
            std::fs::write(file, png::encode(picture)).unwrap();
        }
    }
    let d = compare(&right, &other);
    println!("{name:20} {d:?}");
    assert!(d.mean <= 0.6 && d.flat <= 4, "{name}: {d:?}");
}

#[test]
fn the_example_looks_the_same() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let source = include_str!("../../../examples/glass.mos");
    for scale in [1.0, 1.5] {
        let mut session = start(source, Size::new(640.0, 480.0), scale);
        check(&gpu, &mut session, &format!("glass_{scale}"));
        act(&mut session, "click \"Next song\"");
        check(&gpu, &mut session, &format!("glass_{scale}_next"));
    }
}
