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

/// Values of every type that a shader can read.
#[test]
fn shaders_get_the_values_of_the_program() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let source = "
enum Look { case soft  case hard }
struct Dot { place: Point  tint: Color  wide: float32 }
draw Dots(dots: (Dot, Dot), kind: Look, mask: uint32, turn: deg, wait: Duration, shift: int, inverse: bool) {
  func near(at: Point, dot: Dot) -> bool = at.distance(dot.place) < 1px * float(dot.wide)
  func pixel(at: Point, size: Size) -> Color {
    var paper = if inverse { color.text } else { color.surface }
    for dot in [dots.0, dots.1] {
      if near(at, dot) { paper = paper.mix(dot.tint, if kind is .soft { 50% } else { 100% }) }
    }
    let bit = (at.y / size.height * 32.0).floor() & 31
    if at.x < 10px && (mask >> bit) & 1 == 1 { return #00ff00 }
    if at.x > size.width - 10px { return if shift + bit < 0 { #ff0000 } else { #0000ff } }
    let wave = (turn.sin() + wait / 1s) * 20px
    return if (at.y - wave - 30px).abs() < 3px { color.text_muted } else { paper }
  }
}
component App {
  state on = false
  Column {
    Dots(
      dots: (Dot(Point(40px, 40px), tint: #ff8000, wide: 22.5), Dot(Point(80px, 50px), tint: #0080ffc0, wide: 30.0)),
      kind: if on { .hard } else { .soft },
      mask: if on { 0xf0f0_1234 } else { 0x8000_0001 },
      turn: if on { -40deg } else { 25deg },
      wait: 1500ms,
      shift: if on { -16 } else { -3 },
      inverse: on,
      width: 140px,
      height: 96px,
    )
    Button(on click { on = !on }) { \"Change\" }
  }
}";
    let mut session = start(source, Size::new(160.0, 160.0), 2.0);
    let first = session.picture();
    check(&gpu, &mut session, "values");
    act(&mut session, "click \"Change\"");
    check(&gpu, &mut session, "values_changed");
    let changed = session.picture();
    assert!(first.pixels() != changed.pixels());
}

/// The card says where a function stops, as the interpreter does.
#[test]
fn stops_are_told_with_their_place() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    let source = "
draw Broken(parts: int) {
  func pixel(at: Point, size: Size) -> Color = if 10 / (parts - (at.x / 10px).floor()) > 0 { #ffffff } else { #000000 }
}
component App {
  Broken(parts: 2, width: 60px, height: 20px)
}";
    let mut session = start(source, Size::new(100.0, 60.0), 1.0);
    gpu.with_renderer(|r| r.watch(true)).unwrap();
    let scene = session.scene();
    gpu.picture(100, 60, |p| {
        scene.paint(p, mosaic_paint::IRect::new(0, 0, 100, 60))
    })
    .unwrap();
    let stops = gpu.with_renderer(|r| r.stops()).unwrap();
    assert_eq!(stops.len(), 1);
    assert_eq!(session.runtime().warnings(), []);
    for (key, number) in stops {
        session.runtime().shader_stopped(key, number);
    }
    let from_card = session.runtime().warnings().to_vec();
    assert_eq!(from_card.len(), 1);
    // It is the same one, so it isn't told again.
    check(&gpu, &mut session, "stops");
    assert_eq!(session.runtime().warnings(), from_card);
}
