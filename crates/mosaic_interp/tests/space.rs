//! Things in space, painted by the processor.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use mosaic_check::Project;
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Action, Outcome, Report, Session, Setup, TestOptions, run_tests};
use mosaic_interp::{Look, Options};
use mosaic_ir::Program;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_paint::Pixmap;
use mosaic_scene::Size;

/// What people do with things.
const REACH: &str = include_str!("space/reach.mos");
const RAIN: &str = include_str!("space/rain.mos");
const TOWER: &str = include_str!("space/tower.mos");
const MODEL: &str = include_str!("space/model.mos");
const PRODUCT: &str = include_str!("space/product.mos");
const PREVIEW: &str = include_str!("space/preview.mos");
const CHART: &str = include_str!("space/chart.mos");
const WALK: &str = include_str!("space/walk.mos");
/// The first page of a product, from the design.
const LANDING: &str = include_str!("space/landing.mos");

fn compile(project: &Project, level: OptLevel) -> Program {
    let checked = mosaic_check::check(project);
    let wrong = checked.diagnostics.iter().filter(|d| d.is_error());
    let wrong = wrong.map(|d| mosaic_base::render::text(project.sources(), d, false));
    let wrong: String = wrong.collect();
    assert!(wrong.is_empty(), "{wrong}");
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(checked.program, &options).expect("a program that ends");
    let options = OptOptions {
        level,
        keep_unused: true,
        ..OptOptions::default()
    };
    opt(program, &options)
}

/// `App` of a program with the names of `scene3d`.
fn start(source: &str, size: Size) -> Session {
    start_with(source, size, true)
}

/// The same, where motion takes its time unless it is `still`.
fn start_with(source: &str, size: Size, still: bool) -> Session {
    let names = "Camera, Environment, Group, Light, Line, Material, Mesh, Pin, Scene3D, ScenePart";
    let source = format!("import scene3d.{{{names}}}\n{source}");
    let program = compile(&Project::single("main.mos", source), OptLevel::Release);
    let setup = Setup {
        component: Some("App".to_owned()),
        size,
        still,
        ..Setup::default()
    };
    let platform = Box::new(Memory::default());
    let session = Session::start(Rc::new(program), platform, setup, Options::default());
    let session = session.expect("the setup is right");
    assert_eq!(session.stopped(), None);
    session
}

fn click(session: &mut Session, name: &str) {
    for action in Action::parse_all(&format!("click {name:?}")).expect("an action") {
        session.act(&action).expect("the view is there");
    }
    assert_eq!(session.stopped(), None);
}

/// A new empty folder.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("mosaic-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder for pictures");
    folder
}

/// Keeps a picture in the folder of `MOSAIC_KEEP`, for whoever wants to look at it.
fn keep(name: &str, picture: &Pixmap) {
    if let Ok(folder) = std::env::var("MOSAIC_KEEP") {
        let file = std::path::Path::new(&folder).join(format!("{name}.png"));
        std::fs::write(file, mosaic_paint::png::encode(picture)).expect("a folder for pictures");
    }
}

/// The first run approves the pictures. The next ones must have the same pixels, whatever the optimizer did.
#[test]
fn a_chart_looks_the_same_every_time() {
    let [front, side] = looks_the_same("chart.mos", CHART, ["rain.png", "rain from the side.png"]);
    assert!(front != side, "it was turned");
}

#[test]
fn a_landing_page_looks_the_same_every_time() {
    looks_the_same("landing.mos", LANDING, ["landing.png"]);
}

/// Presses, keys, drags and flat views at places in space.
#[test]
fn things_can_be_reached() {
    passes("reach.mos", REACH, 10);
}

/// Lines go through what can be pressed, come and go, and end where the program says.
#[test]
fn a_walk_is_drawn_with_lines() {
    passes("walk.mos", WALK, 2);
}

/// The programs of the design, with their own tests.
#[test]
fn a_chart_tells_its_numbers() {
    passes("rain.mos", RAIN, 1);
}

#[test]
fn a_tower_can_be_built() {
    passes("tower.mos", TOWER, 1);
}

const CHAIR: &[u8] = include_bytes!("../../mosaic_3d/tests/chair.glb");

/// A project with a program and the model of a chair, and the folder that they are in.
fn with_chair(name: &str, source: &str) -> (Project, PathBuf) {
    let folder = folder(name);
    std::fs::write(folder.join("chair.glb"), CHAIR).expect("a file");
    let mut project = Project::single("main.mos", source);
    let package = project.root().expect("the program is in one");
    project.set_place(package, &folder, "");
    (project, folder)
}

/// Models from files: their clips, poses, colors and parts. The other two programs are in the design.
#[test]
fn models_do_what_the_program_says() {
    for (name, source, count) in [
        ("model", MODEL, 6),
        ("product", PRODUCT, 1),
        ("preview", PREVIEW, 2),
    ] {
        let (project, folder) = with_chair(name, source);
        let program = compile(&project, OptLevel::Release);
        let options = TestOptions {
            assets: HashMap::from([("chair.glb".to_owned(), folder.join("chair.glb"))]),
            ..TestOptions::default()
        };
        let report = run_tests(&program, project.sources(), &options, &mut |_| ());
        all_passed(&report, count);
    }
}

/// A clip goes on by itself, and fades into the next one. Colors and materials are found by their names.
#[test]
fn a_model_moves_and_wears_other_colors() {
    let source = r##"
import scene3d.{Camera, Material, Model, Scene3D}
component App {
  state slides = false
  state is_green = false
  Column(align: .start) {
    Scene3D(.decorative, size: 300px, background: #ffffff, camera:
      Camera(tilt: 0deg, look_at: float3(0, 1, 0), shows: 1.5, parallel: true)) {
      Model(
        asset("chair.glb"),
        at: float3(-1, 0, 0),
        clip: if slides { "Slide" } else { none },
        colors: if is_green { ["Fabric": #00ff00] } else { [:] },
        materials: ["Wood": Material(#000000, lit: false)],
        animate: linear(500ms),
      )
    }
    Button(on click => slides = !slides) { "Slide" }
    Button(on click => is_green = true) { "Green" }
  }
}"##;
    let (project, folder) = with_chair("clips", source);
    let program = Rc::new(compile(&project, OptLevel::Release));
    let begin = |still: bool| {
        let setup = Setup {
            component: Some("App".to_owned()),
            size: Size::new(300.0, 400.0),
            still,
            ..Setup::default()
        };
        let mut platform = Memory::default();
        let file = folder.join("chair.glb");
        platform.assets.insert("chair.glb".to_owned(), file);
        let options = Options::default();
        let session = Session::start(program.clone(), Box::new(platform), setup, options);
        session.expect("the setup is right")
    };
    let is_there = |[r, g, b, _]: [u8; 4]| r.min(g).min(b) < 200;
    let mut session = begin(false);
    near(span(&mut session, 300, is_there), (9, 102));
    assert_eq!(session.next(), None, "nothing moves");
    keep("chair", &session.picture());
    // The leg is black, without any light on it.
    assert_eq!(session.picture().get(56, 230), 0xff00_0000);

    click(&mut session, "Slide");
    session.advance(250.0).expect("it goes on");
    // Half of the clip counts, which has moved it by 0.5.
    near(span(&mut session, 300, is_there), (9 + 23, 102 + 23));
    session.advance(500.0).expect("it goes on");
    // There are 30 pictures in a second, so the last one is a little old: and it begins with the first of them: 53 ms are 10px here.
    let went = |session: &mut Session, way: i32| {
        let found = span(session, 300, is_there).expect("it is there").0 - 9;
        assert!(
            (way - 12..way + 2).contains(&found),
            "{found} instead of {way}"
        );
    };
    went(&mut session, 141);
    session.advance(500.0).expect("it goes on");
    went(&mut session, 47);

    click(&mut session, "Green");
    session.advance(500.0).expect("it goes on");
    session.advance(20.0).expect("it goes on");
    let picture = session.picture();
    let green = (0..300).filter(|x| {
        let [r, g, b, _] = picture.get(*x, 100).to_le_bytes();
        g > 200 && r < 130 && b < 130
    });
    assert!(green.count() > 80, "the fabric is green");

    // In tests, a clip stands at its beginning.
    let mut session = begin(true);
    click(&mut session, "Slide");
    near(span(&mut session, 300, is_there), (9, 102));
}

/// Runs so many tests in a program.
fn passes(name: &str, source: &str, count: usize) {
    let project = Project::single(name, source);
    let program = compile(&project, OptLevel::Release);
    let options = TestOptions::default();
    let report = run_tests(&program, project.sources(), &options, &mut |_| ());
    all_passed(&report, count);
}

fn all_passed(report: &Report, count: usize) {
    assert_eq!(report.results.len(), count);
    let wrong = report.results.iter();
    let wrong = wrong.filter(|result| !matches!(result.outcome, Outcome::Passed));
    let wrong = wrong.map(|result| format!("{}: {:?}", result.name, result.outcome));
    let wrong: Vec<_> = wrong.collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What can be pressed is as large as its picture, whatever box it doesn't have.
#[test]
fn only_small_things_are_too_small_to_hit() {
    let source = r#"
component App {
  Scene3D("Two", camera: Camera(tilt: 0deg, look_at: float3.zero, shows: 1, parallel: true), size: 200px) {
    Mesh(.box(0.6, 0.6, 0.6), at: float3(-0.5, 0, 0), label: "Large", on click { })
    Mesh(.box(0.6, 0.1, 0.6), at: float3(0.5, 0, 0), label: "Flat", on click { })
    Mesh(.box(0.1, 0.1, 0.1), at: float3(0.5, 0.5, 0))
  }
}"#;
    let mut session = start(source, Size::new(300.0, 300.0));
    session.picture();
    let found = session.problems(false).into_iter();
    let found: Vec<_> = found.map(|problem| problem.message).collect();
    let [flat] = &found[..] else {
        panic!("{found:#?}");
    };
    // 94 px for each length of 1.
    assert!(flat.contains("\"Flat\" is 56"), "{flat}");
    assert!(
        flat.contains("px in the picture, too small to hit."),
        "{flat}"
    );
}

/// The ring of the focus goes around the picture of a thing, and pins cover what is behind them.
#[test]
fn a_thing_with_the_focus_has_a_ring() {
    let source = r#"
component App {
  Scene3D("Two", camera: front, size: 200px, background: #ffffff) {
    Mesh(.box(0.6, 0.6, 0.6), label: "Red", material: Material(#ff0000, lit: false), on click { }) {
      Pin(at: float3(0.2, 0.3, 0.3)) { Box(size: 20px, background: #0000ff) }
    }
  }
}"#;
    let mut session = start(&format!("{FRONT}{source}"), Size::new(200.0, 200.0));
    let before = session.picture();
    assert_eq!(before.get(100, 100), RED);
    // The middle of the pin is 19px to the right and 28px above the middle.
    assert_eq!(before.get(119, 72), BLUE);
    assert_eq!(before.get(100, 65), WHITE);
    for action in Action::parse_all("press tab").expect("an action") {
        session.act(&action).expect("a key");
    }
    let after = session.picture();
    keep("ring", &after);
    let changed = |x, y| before.get(x, y) != after.get(x, y);
    // 28px from the middle, with a gap and a ring around it.
    let ring: Vec<i32> = (0..200).filter(|x| changed(*x, 120)).collect();
    assert!(!ring.is_empty(), "there is a ring");
    assert!(
        ring.iter()
            .all(|x| (62..72).contains(x) || (128..138).contains(x)),
        "{ring:?}"
    );
}

/// Runs the test in a program, which compares these pictures.
fn looks_the_same<const N: usize>(name: &str, source: &str, names: [&str; N]) -> [Vec<u8>; N] {
    let folder = folder(name);
    let project = Project::single(name, source);
    let file = project.find(name).expect("it was added");
    let options = TestOptions {
        folders: HashMap::from([(file, folder.clone())]),
        ..TestOptions::default()
    };
    for (round, level) in [OptLevel::None, OptLevel::None, OptLevel::Release]
        .into_iter()
        .enumerate()
    {
        let program = compile(&project, level);
        let report = run_tests(&program, project.sources(), &options, &mut |_| ());
        assert_eq!(report.results.len(), 1);
        for result in &report.results {
            assert!(
                matches!(result.outcome, Outcome::Passed),
                "round {round}: {:?}",
                result.outcome
            );
        }
    }
    let pictures = names.map(|name| std::fs::read(folder.join(name)).expect("the picture"));
    if let Ok(kept) = std::env::var("MOSAIC_KEEP") {
        for (name, picture) in names.iter().zip(&pictures) {
            std::fs::write(std::path::Path::new(&kept).join(name), picture).expect("a folder");
        }
    }
    let _ = std::fs::remove_dir_all(&folder);
    pictures
}

/// 94px for each length of 1, with the zero in the middle of 200px.
const FRONT: &str = "
const front = Camera(tilt: 0deg, look_at: float3.zero, shows: 1, parallel: true)
";

/// From where a color begins and where it ends in the middle row of a picture.
fn span(session: &mut Session, width: i32, is: impl Fn([u8; 4]) -> bool) -> Option<(i32, i32)> {
    let picture = session.picture();
    let mut all = (0..width).filter(|x| is(picture.get(*x, 100).to_le_bytes()));
    let first = all.next()?;
    Some((first, all.last().unwrap_or(first)))
}

/// Colors as `0xAABBGGRR`.
const WHITE: u32 = 0xffff_ffff;
const RED: u32 = 0xff00_00ff;
const BLUE: u32 = 0xffff_0000;

#[test]
fn a_picture_follows_the_state() {
    let source = r#"
component Dot { Mesh(.sphere(0.3), material: Material(#0000ff, lit: false)) }
component App {
  state has_dot = false
  state x = -0.5
  Column(align: .start) {
    Scene3D(.decorative, camera: front, size: 200px, background: #ffffff) {
      Mesh(.box(1, 1, 1), at: float3(x, 0, 0), material: Material(#ff0000, lit: false))
      if has_dot { Dot(at: float3(0.5, 0, 0)) }
    }
    Row {
      Button(on click => has_dot = !has_dot) { "Dot" }
      Button(on click => x = 0.5) { "Move" }
    }
  }
}"#;
    let mut session = start(&format!("{FRONT}{source}"), Size::new(200.0, 300.0));
    let shown = |session: &mut Session| {
        let picture = session.picture();
        [53, 147].map(|x| picture.get(x, 100))
    };
    assert_eq!(shown(&mut session), [RED, WHITE]);
    click(&mut session, "Dot");
    assert_eq!(shown(&mut session), [RED, BLUE]);
    // The box is nearer to the camera.
    click(&mut session, "Move");
    assert_eq!(shown(&mut session), [WHITE, RED]);
    click(&mut session, "Dot");
    assert_eq!(shown(&mut session), [WHITE, RED]);
}

/// Built-in views get only what a program says, so what has defaults has to know them as the library writes them.
#[test]
fn what_is_not_said_has_its_default() {
    let shapes = [
        "box(1, 1, 1)",
        "sphere(1)",
        "cylinder(1, 1)",
        "cone(1, 1)",
        "capsule(1, 3)",
        "rod(float3(-1, 0, 0), float3(1, 1, 0), 0.2)",
        "plane(1, 1)",
        "panel(1, 1)",
        "disc(1)",
        "ring(1, 0.3)",
        "triangles([float3(0, 0, 0), float3(1, 0, 0), float3(0, 1, 0)], [0, 1, 2])",
        "land(width: 2, depth: 2, steps: 9, height: (x, z) => x * z)",
    ];
    let all = "at: .zero, turn: 0deg, tilt: 0deg, roll: 0deg, scale: 1, opacity: 100%, origin: none, material: Material()";
    let row = |more: &str| {
        let scene = "Scene3D(.decorative, size: 40px, background: #000000)";
        let scenes = shapes.map(|shape| format!("{scene} {{ Mesh(.{shape}{more}) }}"));
        format!("Row {{ {} }}", scenes.join("; "))
    };
    let (short, long) = (row(""), row(&format!(", {all}")));
    let source = format!("component App {{ Column(align: .start) {{ {short}; {long} }} }}");
    let picture = start(&source, Size::new(480.0, 80.0)).picture();
    keep("defaults", &picture);
    for (left, shape) in (0..).step_by(40).zip(shapes) {
        let places = (0..40).flat_map(|y| (left..left + 40).map(move |x| (x, y)));
        let mut seen = places.map(|(x, y)| [picture.get(x, y), picture.get(x, y + 40)]);
        assert!(seen.clone().all(|[short, long]| short == long), "{shape}");
        assert!(seen.any(|[short, _]| short != 0xff00_0000), "{shape}");
    }
}

/// They are those of flat views beside it, when the look changes too, and where a part has a theme of its own.
#[test]
fn colors_come_from_the_theme() {
    let source = r#"
component Pair {
  Row {
    Box(size: 40px, background: color.data_1)
    Scene3D(.decorative, camera: front, size: 40px) { Mesh(.panel(4, 4), material: Material(color.data_1, lit: false)) }
  }
}
component App {
  Column(align: .start) {
    Pair()
    Box(theme: BaseDark) { Pair() }
  }
}"#;
    let mut session = start(&format!("{FRONT}{source}"), Size::new(80.0, 80.0));
    let mut colors = |dark: bool| {
        let look = session.setup().look;
        session.set_look(Look { dark, ..look });
        let picture = session.picture();
        [20, 60].map(|y| {
            assert_eq!(picture.get(20, y), picture.get(60, y));
            picture.get(20, y)
        })
    };
    let [light, dark] = colors(false);
    assert_ne!(light, dark);
    assert_eq!(colors(true), [dark, dark]);
    assert_eq!(colors(false), [light, dark]);
}

/// Things in things, given by a slot and by a function, at the places that all of them have together.
#[test]
fn things_come_in_every_way_that_views_do() {
    let source = r#"
component Pair {
  property first: ScenePart
  property second: () -> ScenePart
  Group(scale: 0.5) {
    Group(at: float3(-1, 0, 0)) { first }
    Group(at: float3(1, 0, 0)) { second() }
  }
}
func plate(color: Color) -> ScenePart { Mesh(.panel(1, 1), material: Material(color, lit: false)) }
component App {
  Column(align: .start) {
    Scene3D(.decorative, camera: front, size: 200px, background: #ffffff) {
      Pair(first: plate(#ff0000), second: () => plate(#0000ff))
    }
  }
}"#;
    let mut session = start(&format!("{FRONT}{source}"), Size::new(200.0, 300.0));
    let picture = session.picture();
    // Plates with sides of 47px, whose middles are 47px beside the middle.
    let row = [27, 53, 73, 80, 120, 127, 147, 173].map(|x| picture.get(x, 100));
    assert_eq!(row, [WHITE, RED, RED, WHITE, WHITE, BLUE, BLUE, WHITE]);
    let column = [73, 79, 121, 127].map(|y| picture.get(53, y));
    assert_eq!(column, [WHITE, RED, RED, WHITE]);
}

/// Without `look_at` and `shows`, the camera sees everything, and goes back when there is more.
#[test]
fn the_camera_sees_everything() {
    let source = r#"
component App {
  state count = 1
  // The button has a shadow.
  Column(align: .start, gap: 20px) {
    Scene3D(.decorative, width: 300px, height: 200px, background: #ffffff) {
      for i in 0..<count { Mesh(.box(1, 1, 1), at: float3(i * 2, 0, 0), material: Material(#ff0000, lit: false)) }
    }
    Button(on click => count += 3) { "More" }
  }
}"#;
    let mut session = start(source, Size::new(300.0, 300.0));
    let red = |session: &mut Session, name: &str| {
        let picture = session.picture();
        keep(name, &picture);
        let edge = (0..300).map(|x| (x, 0)).chain((0..300).map(|x| (x, 199)));
        let edge = edge.chain((0..200).flat_map(|y| [(0, y), (299, y)]));
        assert!(edge.into_iter().all(|(x, y)| picture.get(x, y) == WHITE));
        let all = (0..200).flat_map(|y| (0..300).map(move |x| (x, y)));
        all.filter(|(x, y)| picture.get(*x, *y) == RED).count()
    };
    let one = red(&mut session, "one box");
    assert!(one > 300 * 200 / 5, "{one}");
    click(&mut session, "More");
    let four = red(&mut session, "four boxes");
    assert!(four > 300 * 200 / 20 && four < one, "{four}");
}

/// People reach the whole scene, by its label. The things in it are lines of their own, without places in the window.
#[test]
fn a_tree_has_the_things() {
    let source = r#"
component Tower {
  property floors: int
  Group { for i in 0..<floors { Mesh(.box(1, 1, 1), at: float3(0, i, 0), id: "floor $i") } }
}
component App { Scene3D("A tower", size: 200px) { Tower(floors: 2) } }"#;
    let session = start(source, Size::new(200.0, 200.0));
    let tree = session.tree();
    let lines: Vec<&str> = tree.lines().map(str::trim).collect();
    assert!(
        lines.iter().any(|line| line.contains("\"A tower\"")),
        "{tree}"
    );
    let inside = &lines[lines.len() - 3..];
    let expected = [
        "Tower in space",
        "Mesh #floor 0 in space",
        "Mesh #floor 1 in space",
    ];
    assert_eq!(inside, expected, "{tree}");
}

/// Without a light around them, things show what each light gives them.
#[test]
fn lights_shine_on_things() {
    let source = r#"
component Lit {
  property lamp: ScenePart
  Scene3D(.decorative, camera: front, size: 40px, background: #000000, environment: Environment(.even(#000000), lamp: 0)) {
    Mesh(.panel(4, 4), material: Material(roughness: 1))
    lamp
  }
}
component App {
  state is_blue = false
  Column(align: .start) {
    Row {
      Lit(Light(.sun, at: float3(0, 0, 5)))
      Lit(Light(.point(reach: 3), at: float3(0, 0, 3)))
      Lit(Light(.point(reach: 3), at: float3(0, 0, 6)))
      Lit(Light(.point(reach: 3, fades: false), at: float3(0, 0, 6)))
      Lit(Light(.spot(angle: 10deg, reach: 3), at: float3(0, 0, 3)))
      Lit(Light(.spot(angle: 10deg, reach: 3), at: float3(0, 0, 3), look_at: float3(3, 0, 0)))
      Lit(Light(.sun, at: float3(0, 0, 5), color: if is_blue { #0000ff } else { #ff0000 }))
    }
    Button(on click => is_blue = true) { "Blue" }
  }
}"#;
    let mut session = start(&format!("{FRONT}{source}"), Size::new(280.0, 200.0));
    let picture = session.picture();
    keep("lights", &picture);
    // Each scene in the middle and in a corner: its red and its blue.
    let of = |picture: &Pixmap, i: i32| {
        [(20, 20), (2, 2)].map(|(x, y)| {
            let [red, _, blue, _] = picture.get(i * 40 + x, y).to_le_bytes();
            (red, blue)
        })
    };
    let [sun, near, far, even, spot, aside, red] = [0, 1, 2, 3, 4, 5, 6].map(|i| of(&picture, i));
    let is_bright = |seen: (u8, u8)| seen.0 > 200 && seen.1 > 200;
    assert!(sun.into_iter().all(is_bright), "{sun:?}");
    assert!(is_bright(near[0]), "{near:?}");
    // Twice as far away it is a quarter of the light.
    assert!(far[0].0 < near[0].0 - 40 && far[0].0 > 60, "{far:?}");
    assert!(is_bright(even[0]), "{even:?}");
    assert!(is_bright(spot[0]) && spot[1] == (0, 0), "{spot:?}");
    assert_eq!(aside[0], (0, 0));
    assert!(red[0].0 > 200 && red[0].1 < 40, "{red:?}");
    click(&mut session, "Blue");
    let blue = of(&session.picture(), 6);
    assert!(blue[0].1 > 200 && blue[0].0 < 40, "{blue:?}");
}

/// Lines are as wide from everywhere, and move with `animate`. The box around everything has them in it.
#[test]
fn lines_are_as_wide_from_everywhere() {
    let source = r#"
component App {
  state far = false
  state right = false
  let x = if right { 0.5 } else { 0.0 }
  Column(align: .start) {
    Scene3D(
      .decorative,
      camera: Camera(tilt: 0deg, look_at: float3.zero, shows: if far { 6 } else { 1 }),
      size: 200px,
      background: #ffffff,
    ) {
      Line(points: [float3(x, -9, 0), float3(x, 9, 0)], color: #ff0000, width: 8px, animate: linear(1s))
    }
    Scene3D(.decorative, camera: Camera(tilt: 0deg, parallel: true), size: 100px, background: #ffffff) {
      Line(points: [float3(-3, 5, 0), float3(-3, 7, 0), float3(-1, 7, 0)], color: #0000ff80, width: 4px)
    }
    Button(on click => far = !far) { "Far" }
    Button(on click => right = !right) { "Right" }
  }
}"#;
    let mut session = start_with(source, Size::new(200.0, 400.0), false);
    let colored = |pixel: [u8; 4]| pixel[1] < 128;
    let picture = session.picture();
    keep("lines", &picture);
    assert_eq!(span(&mut session, 200, colored), Some((96, 103)));
    assert_eq!(picture.get(100, 100), RED);
    // The camera has found the other one: it is at both edges of the room that everything has, and as strong at its corner.
    let half = |x: i32, y: i32| picture.get(x, y).to_le_bytes() == [127, 127, 255, 255];
    let found = (200..300).flat_map(|y| (0..100).map(move |x| (x, y)));
    let found: Vec<_> = found.filter(|(x, y)| half(*x, *y)).collect();
    assert!(found.len() > 200, "{}", found.len());
    click(&mut session, "Far");
    assert_eq!(span(&mut session, 200, colored), Some((96, 103)));
    click(&mut session, "Far");
    click(&mut session, "Right");
    session.advance(500.0).expect("it goes on");
    let (from, to) = span(&mut session, 200, colored).expect("a line");
    // Between two pixels it is in one more.
    assert!((7..=8).contains(&(to - from)), "{from} {to}");
    session.advance(600.0).expect("it goes on");
    let (last, _) = span(&mut session, 200, colored).expect("a line");
    // Halfway it was half of the way from the middle.
    assert!((last - 96 - 2 * (from - 96)).abs() <= 1, "{from} {last}");
}

/// A floor of only shadows shows what is behind the scene, but for the shadow. It isn't a part of everything that the camera sees.
#[test]
fn a_shadow_falls_on_a_floor_that_is_not_seen() {
    let source = r#"
component App {
  state has_shadows = true
  Column(align: .start) {
    Scene3D(.decorative, camera: Camera(tilt: 90deg, shows: 2, look_at: .zero), size: 200px, background: #ffffff, environment: Environment(.even(#000000), lamp: 0)) {
      Mesh(.plane(20, 20), material: .shadow)
      Mesh(.sphere(0.5), at: float3(0, 1, 0), material: Material(#ff0000, roughness: 1))
      Light(.sun, at: float3(-2, 2, 0), shadows: has_shadows)
    }
    Button(on click => has_shadows = false) { "None" }
  }
}"#;
    let mut session = start(source, Size::new(200.0, 300.0));
    let row = |session: &mut Session, name: &str| {
        let picture = session.picture();
        keep(name, &picture);
        [10, 100, 160].map(|x| picture.get(x, 100))
    };
    let [free, ball, shadow] = row(&mut session, "shadow");
    assert_eq!(free, WHITE);
    let [r, g, b, _] = shadow.to_le_bytes();
    assert!(
        r < 200 && r.abs_diff(g) < 3 && g.abs_diff(b) < 3,
        "{shadow:x}"
    );
    click(&mut session, "None");
    assert_eq!(row(&mut session, "no shadow"), [WHITE, ball, WHITE]);
}

/// A rod goes from place to place, a disc can have a hole, and triangles have the corners that are said.
#[test]
fn shapes_with_places() {
    let source = r#"
component Flat {
  property shape: Shape
  property tilt: deg = 0deg
  Scene3D(.decorative, camera: front, size: 200px, background: #ffffff) {
    Mesh(shape, tilt: tilt, material: Material(#ff0000, lit: false))
  }
}
component App {
  Row {
    Flat(.rod(float3(-0.8, 0, 0), float3(0, 0, 0), 0.1))
    Flat(.disc(0.8, hole: 0.4), tilt: -90deg)
    Flat(.triangles([float3(0, 0, 0), float3(0.8, 0, 0), float3(0, 0.8, 0)], [0, 1, 2, 0, 1, 7]))
  }
}"#;
    let source = format!("import scene3d.{{Shape}}\n{FRONT}{source}");
    let mut session = start(&source, Size::new(600.0, 200.0));
    let picture = session.picture();
    keep("places", &picture);
    // 94px for each length of 1.
    let rod = [(20, 100), (30, 100), (95, 100), (105, 100), (60, 85)];
    let rod = rod.map(|(x, y)| picture.get(x, y));
    assert_eq!(rod, [WHITE, RED, RED, WHITE, WHITE]);
    let disc = [(300, 100), (330, 100), (345, 100), (370, 100), (380, 100)];
    let disc = disc.map(|(x, y)| picture.get(x, y));
    assert_eq!(disc, [WHITE, WHITE, RED, RED, WHITE]);
    let triangle = [
        (510, 90),
        (560, 95),
        (510, 40),
        (560, 40),
        (490, 90),
        (510, 110),
    ];
    let triangle = triangle.map(|(x, y)| picture.get(x, y));
    assert_eq!(triangle, [RED, RED, RED, WHITE, WHITE, WHITE]);
}

/// A group fades as one: what is behind its front doesn't show through it.
#[test]
fn a_group_fades_as_one() {
    let source = r#"
component App {
  state part = 50%
  Column(align: .start) {
    Scene3D(.decorative, camera: front, size: 200px, background: #ffffff) {
      Group(opacity: part) {
        Mesh(.panel(1, 1), material: Material(#0000ff, lit: false))
        Mesh(.panel(0.5, 0.5), at: float3(0, 0, 0.1), material: Material(#ff0000, lit: false))
      }
    }
    Button(on click => part = 0%) { "Fade" }
  }
}"#;
    let mut session = start(&format!("{FRONT}{source}"), Size::new(200.0, 300.0));
    let shown = |session: &mut Session| {
        let picture = session.picture();
        [(100, 100), (135, 100)].map(|(x, y)| picture.get(x, y).to_le_bytes())
    };
    let [[r, g, b, _], [r2, g2, b2, _]] = shown(&mut session);
    assert!(
        r > 250 && g > 100 && g < 200 && g.abs_diff(b) < 3,
        "{r} {g} {b}"
    );
    assert!(
        b2 > 250 && r2 > 100 && r2 < 200 && r2.abs_diff(g2) < 3,
        "{r2} {g2} {b2}"
    );
    click(&mut session, "Fade");
    assert_eq!(shown(&mut session), [[255; 4]; 2]);
}

fn near(found: Option<(i32, i32)>, wanted: (i32, i32)) {
    let is_near = found.is_some_and(|f| f.0.abs_diff(wanted.0) < 3 && f.1.abs_diff(wanted.1) < 3);
    assert!(is_near, "{found:?} instead of {wanted:?}");
}

/// Each part of a thing moves as `animate` says, and with less motion or in tests all of it is there at once.
#[test]
fn things_move() {
    let source = r#"
component App {
  state is_there = false
  Column(align: .start) {
    Scene3D(.decorative, camera: front, size: 200px, background: #ffffff) {
      Mesh(
        .box(if is_there { 1 } else { 0.5 }, 1, 1),
        at: if is_there { float3(0.5, 0, 0) } else { float3(-0.5, 0, 0) },
        material: Material(if is_there { #ff0000 } else { #0000ff }, lit: false),
        animate: Motions(linear(1000ms), color: linear(500ms)),
      )
    }
    Button(on click => is_there = !is_there) { "Go" }
  }
}"#;
    let source = format!("{FRONT}{source}");
    let size = Size::new(200.0, 300.0);
    let colored = |[r, g, b, _]: [u8; 4]| g < 30 && r.max(b) > 100;
    let (from, to) = ((30, 76), (100, 193));
    let mut session = start_with(&source, size, false);
    near(span(&mut session, 200, colored), from);
    click(&mut session, "Go");
    near(span(&mut session, 200, colored), from);
    session.advance(500.0).expect("it goes on");
    // Halfway: 0.75 wide, in the middle, and as red as it gets.
    near(span(&mut session, 200, colored), (65, 135));
    assert_eq!(session.picture().get(100, 100), RED);
    session.advance(500.0).expect("it goes on");
    near(span(&mut session, 200, colored), to);
    assert_eq!(session.next(), None, "nothing moves anymore");
    // It turns back in the middle of its way, and is where it was after that time.
    click(&mut session, "Go");
    session.advance(250.0).expect("it goes on");
    click(&mut session, "Go");
    session.advance(260.0).expect("it goes on");
    near(span(&mut session, 200, colored), to);

    let mut session = start(&source, size);
    click(&mut session, "Go");
    near(span(&mut session, 200, colored), to);
    let mut session = start_with(&source, size, false);
    let look = session.setup().look;
    session.set_look(Look {
        reduced_motion: true,
        ..look
    });
    click(&mut session, "Go");
    near(span(&mut session, 200, colored), to);
}

/// Things fade in and out as flat views do, and what goes on and on does so without moving the page.
#[test]
fn things_come_and_go() {
    let source = r#"
component App {
  state is_there = false
  Column(align: .start) {
    Scene3D(.decorative, camera: front, size: 200px, background: #ffffff) {
      if is_there {
        let fade = Transition(opacity: 0%, scale: 0.5, motion: linear(400ms))
        Mesh(.box(1, 1, 1), material: Material(#ff0000, lit: false), enter: fade, exit: fade)
      }
    }
    Button(on click => is_there = !is_there) { "Go" }
  }
}"#;
    let mut session = start_with(&format!("{FRONT}{source}"), Size::new(200.0, 300.0), false);
    let there = |[r, g, _, _]: [u8; 4]| r > 200 && g < 250;
    assert_eq!(span(&mut session, 200, there), None);
    click(&mut session, "Go");
    session.advance(200.0).expect("it goes on");
    near(span(&mut session, 200, there), (65, 135));
    let half = session.picture().get(100, 100).to_le_bytes()[1];
    assert!((90..=165).contains(&half), "{half}");
    session.advance(200.0).expect("it goes on");
    near(span(&mut session, 200, there), (53, 146));
    assert_eq!(session.picture().get(100, 100), RED);
    assert_eq!(session.next(), None);
    click(&mut session, "Go");
    session.advance(200.0).expect("it goes on");
    near(span(&mut session, 200, there), (65, 135));
    session.advance(200.0).expect("it goes on");
    assert_eq!(span(&mut session, 200, there), None);
    assert_eq!(session.next(), None);
}

/// `rotate` is `turn` for a thing. One that turns forever asks for pictures only while its scene can be seen.
#[test]
fn a_thing_that_turns_forever() {
    let source = r#"
component App {
  state is_shown = true
  Column(align: .start) {
    Button(on click => is_shown = !is_shown) { "Hide" }
    if is_shown {
      Scene3D(.decorative, camera: front, size: 200px, background: #ffffff) {
        Mesh(
          .panel(1, 1),
          material: Material(#ff0000, lit: false, both_sides: true),
          enter: Transition(rotate: 360deg, motion: linear(6s), repeats: .forever),
        )
      }
    }
  }
}"#;
    let size = Size::new(200.0, 300.0);
    let mut session = start_with(&format!("{FRONT}{source}"), size, false);
    let wide = |session: &mut Session| {
        let picture = session.picture();
        (0..200).filter(|x| picture.get(*x, 150) == RED).count()
    };
    let flat = wide(&mut session);
    assert!(flat > 88, "{flat}");
    // After a sixth of a turn it is half as wide.
    session.advance(1000.0).expect("it goes on");
    let turned = wide(&mut session);
    assert!((40..=52).contains(&turned), "{turned}");
    assert!(session.next().is_some());
    click(&mut session, "Hide");
    // The button moves too.
    session.advance(1000.0).expect("it goes on");
    assert_eq!(session.next(), None);
}

/// The camera takes the shorter way around, and comes closer by the same factor in the same time.
#[test]
fn a_camera_moves() {
    let source = r#"
component App {
  state is_there = false
  Column(align: .start) {
    Scene3D(
      .decorative,
      camera: front.with(turn: if is_there { 10deg } else { 350deg }, zoom: if is_there { 4 } else { 1 }),
      size: 200px,
      background: #ffffff,
      animate: linear(1000ms),
    ) {
      Mesh(.panel(0.4, 0.4), material: Material(#ff0000, lit: false))
    }
    Button(on click => is_there = !is_there) { "Go" }
  }
}"#;
    let size = Size::new(200.0, 300.0);
    let mut session = start_with(&format!("{FRONT}{source}"), size, false);
    let red = |[r, g, _, _]: [u8; 4]| r > 200 && g < 100;
    near(span(&mut session, 200, red), (82, 117));
    click(&mut session, "Go");
    session.advance(500.0).expect("it goes on");
    // Seen from the front, and twice as large.
    near(span(&mut session, 200, red), (63, 137));
    session.advance(500.0).expect("it goes on");
    near(span(&mut session, 200, red), (26, 174));
    assert_eq!(session.next(), None);
}

/// Its first row is at the top, and it is multiplied with the color. What can be seen through shows what is behind.
#[test]
fn a_picture_lies_on_a_thing() {
    let source = r#"
component App {
  state is_other = false
  computed one = image.values([1, 0, 0, 0], width: 2)
  computed other = image.values([0, 0, 0, 1], width: 2)
  Column(align: .start) {
    Scene3D(.decorative, camera: front, size: 200px, background: #ffffff) {
      Mesh(.panel(1, 1), material: Material(#ff0000, lit: false), picture: if is_other { other } else { one })
    }
    Button(on click => is_other = !is_other) { "Go" }
  }
}"#;
    let size = Size::new(200.0, 300.0);
    let mut session = start_with(&format!("{FRONT}{source}"), size, false);
    let corners = |session: &mut Session| {
        let picture = session.picture();
        [(75, 75), (125, 75), (75, 125), (125, 125)].map(|(x, y)| picture.get(x, y) == RED)
    };
    assert_eq!(corners(&mut session), [true, false, false, false]);
    click(&mut session, "Go");
    assert_eq!(corners(&mut session), [false, false, false, true]);
}

/// A list makes only the rows that can be seen, and so only their scenes.
#[test]
fn scenes_in_a_long_list() {
    let source = r#"
component App {
  Scroll(size: .fill) {
    Column(lazy: true) {
      for i in 0..<10_000 {
        Scene3D("Ball $i", width: .fill, height: 100px, animate: linear(200ms)) {
          Mesh(
            .sphere(1),
            enter: Transition(rotate: 360deg, motion: linear(6s), repeats: .forever),
          )
        }
      }
    }
  }
}"#;
    let mut session = start(source, Size::new(200.0, 300.0));
    let count = |session: &mut Session| {
        let tree = session.tree();
        tree.matches("Ball").count()
    };
    let first = count(&mut session);
    assert!((3..=20).contains(&first), "{first}");
    for action in Action::parse_all(r#"scroll image "Ball 1" 0,500000"#).expect("an action") {
        session.act(&action).expect("there is a list");
    }
    assert_eq!(session.stopped(), None);
    let later = count(&mut session);
    assert!((3..=20).contains(&later), "{later}");
}

/// A pin whose place is behind something isn't shown, unless it says so or has the focus.
#[test]
fn what_hides_a_place_hides_its_pin() {
    let source = r#"
component App {
  state turned = false
  state is_in_front = false
  Column(align: .start) {
    Scene3D("A ball", camera: front.with(turn: if turned { 180deg } else { 0deg }), size: 200px, background: #ffffff) {
      Mesh(.sphere(0.5), material: Material(#ff0000, lit: false)) {
        Pin(at: float3(0, 0, 0.55), in_front: is_in_front) {
          Box(size: 20px, background: #0000ff, focusable: true, focus_ring: .clear, label: "Mark")
        }
      }
    }
    Button(on click => turned = !turned) { "Turn" }
    Button(on click => is_in_front = !is_in_front) { "In front" }
  }
}"#;
    let mut session = start(&format!("{FRONT}{source}"), Size::new(200.0, 300.0));
    let middle = |session: &mut Session| session.picture().get(100, 100);
    assert_eq!(middle(&mut session), BLUE);
    click(&mut session, "Turn");
    assert_eq!(middle(&mut session), RED);
    click(&mut session, "In front");
    assert_eq!(middle(&mut session), BLUE);
    click(&mut session, "In front");
    assert_eq!(middle(&mut session), RED);
    // From the last button, Tab goes around to the first stop, which is the one behind the ball.
    for action in Action::parse_all("press tab").expect("an action") {
        session.act(&action).expect("a key");
    }
    assert_eq!(middle(&mut session), BLUE);
}
