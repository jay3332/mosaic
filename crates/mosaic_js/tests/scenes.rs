//! Programs with things in space do in Chromium what they do in the interpreter: their own tests pass there, and they look the same. Without Playwright
//! nothing is tested. The module that paints is built from its source, which needs `rustup target add wasm32-unknown-unknown`.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::OnceLock;

use common::app::{App, browser, build, run_tests};
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Action, Session, Setup};
use mosaic_js::Entry;
use mosaic_paint::{Pixmap, png};
use mosaic_scene::{Button, Input, Modifiers, Point, PointerAction, PointerKind, Size};

/// The folder with the finished modules, one for all tests.
fn modules() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let root = common::app::repository();
        let folder = root.join("target/stage");
        for (name, features) in [("scene", "card,models"), ("soft", "models")] {
            let mut command = Command::new("python3");
            command
                .arg(root.join("crates/mosaic_stage/tools/build.py"))
                .arg(folder.join(format!("{name}.wasm")))
                .args(["--features", features])
                // They were set for this test.
                .env_remove("CARGO_MANIFEST_DIR");
            let done = command.output().expect("python3");
            let said = String::from_utf8_lossy(&done.stderr);
            assert!(done.status.success(), "{said}");
        }
        folder
    })
}

/// Puts beside a program what it loads.
fn complete(app: &App) {
    for name in ["scene.wasm", "soft.wasm"] {
        std::fs::copy(modules().join(name), app.folder.join(name)).expect("it was built");
    }
}

/// The file of a program in a folder of its own, with the model of a chair beside it.
fn with_chair(name: &str) -> PathBuf {
    let crates = common::app::repository().join("crates");
    let folder = common::folder(&format!("chairs/{name}"));
    let to = folder.join(format!("{name}.mos"));
    std::fs::copy(crates.join(format!("mosaic_interp/tests/space/{name}.mos")), &to).expect(name);
    std::fs::copy(
        crates.join("mosaic_3d/tests/chair.glb"),
        folder.join("chair.glb"),
    )
    .expect("the chair");
    to
}

/// Runs the tests of a program of the interpreter, as a development build and as a release build.
#[track_caller]
fn passes(name: &str, count: usize) {
    if !common::has_browser() {
        return;
    }
    let file = with_chair(name);
    let path = file.to_str().expect("a path that is text");
    let apps = [true, false].map(|is_dev| {
        let app = build(path, &Entry::Tests, is_dev);
        complete(&app);
        let assets = app.folder.join("assets");
        std::fs::create_dir_all(&assets).expect("a folder");
        std::fs::copy(file.with_file_name("chair.glb"), assets.join("chair.glb")).expect("a file");
        app
    });
    let mut wrong = String::new();
    for found in run_tests(&apps) {
        assert_eq!(found.len(), count, "{name}");
        for test in found {
            if let Some(error) = test.error {
                wrong += &format!("{}: {error}\n", test.name);
            }
        }
    }
    assert!(wrong.is_empty(), "{name}\n{wrong}");
}

#[test]
fn things_can_be_reached() {
    passes("reach", 9);
}

#[test]
fn a_chart_tells_its_numbers() {
    passes("rain", 1);
}

#[test]
fn a_tower_can_be_built() {
    passes("tower", 1);
}

#[test]
fn models_do_what_the_program_says() {
    passes("model", 6);
}

#[test]
fn a_product_can_be_looked_at() {
    passes("product", 1);
}

#[test]
fn files_of_people_are_shown() {
    passes("preview", 2);
}

fn start(app: &App, size: (f32, f32)) -> Session {
    let setup = Setup {
        size: Size::new(size.0, size.1),
        still: false,
        ..Setup::default()
    };
    let platform = Box::new(Memory::default());
    let session = Session::start(Rc::clone(&app.program), platform, setup, Default::default());
    session.unwrap_or_else(|problem| panic!("{}", problem.0))
}

/// Does what `scenes.mjs` does for a step.
fn act(session: &mut Session, step: &str) {
    let (verb, rest) = step.split_once(' ').unwrap_or((step, ""));
    let given: Vec<f32> = rest.split(' ').filter_map(|n| n.parse().ok()).collect();
    let time = session.now();
    let mut mouse = |action, x: f32, y: f32| {
        session.input(Input::Pointer {
            time,
            action,
            position: Point::new(x, y),
            kind: PointerKind::Mouse,
            id: 0,
            button: Button::Primary,
            pressure: 1.0,
            modifiers: Modifiers::default(),
        });
    };
    use PointerAction::{Down, Move, Up};
    match (verb, &given[..]) {
        ("wait", [ms]) => session.advance(f64::from(*ms)).expect("it goes on"),
        ("press", [x, y]) => {
            for action in [Move, Down, Up] {
                mouse(action, *x, *y);
            }
        }
        ("hover", [x, y]) => mouse(Move, *x, *y),
        ("wheel", [x, y, by]) => {
            mouse(Move, *x, *y);
            session.input(Input::Wheel {
                time,
                position: Point::new(*x, *y),
                delta: Point::new(0.0, *by),
                precise: true,
                modifiers: Modifiers::default(),
            });
        }
        ("drag", [x, y, dx, dy]) => {
            mouse(Move, *x, *y);
            mouse(Down, *x, *y);
            for i in 1..=10 {
                let part = i as f32 / 10.0;
                mouse(Move, x + dx * part, y + dy * part);
            }
            mouse(Up, x + dx, y + dy);
        }
        _ => {
            let action = match verb {
                "key" => format!("press {}", rest.to_lowercase()),
                _ => format!("click button \"{step}\""),
            };
            for action in Action::parse_all(&action).expect("this is an action") {
                session.act(&action).expect("the view is there");
            }
        }
    }
    assert_eq!(session.stopped(), None, "{step}");
}

/// How many pixels differ by more than `most` in some channel, and one of them.
fn differences(shown: &Pixmap, wanted: &Pixmap, most: u8) -> (usize, Option<(i32, i32)>) {
    let size = |of: &Pixmap| (of.width() as i32, of.height() as i32);
    assert_eq!(size(shown), size(wanted));
    let (width, height) = size(wanted);
    let all = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    let mut off = all.filter(|(x, y)| {
        let [a, b] = [shown, wanted].map(|of| of.get(*x, *y).to_le_bytes());
        a.iter().zip(b).any(|(a, b)| a.abs_diff(b) > most)
    });
    let first = off.next();
    (usize::from(first.is_some()) + off.count(), first)
}

/// Runs a program of `tests/scenes` in both, and compares each picture. With the processor it has to be the same, and WebGL paints edges and shadows a
/// little different.
#[track_caller]
fn compare(name: &str, size: (f32, f32), steps: &[&str]) {
    if !common::has_browser() {
        return;
    }
    let mut wrong = Vec::new();
    for (is_dev, by) in [(true, "soft"), (false, "soft"), (false, "card")] {
        let path = format!("crates/mosaic_js/tests/scenes/{name}.mos");
        let app = build(&path, &Entry::App, is_dev);
        complete(&app);
        let mut session = start(&app, size);
        let mut wanted = vec![session.picture()];
        for step in steps {
            act(&mut session, step);
            wanted.push(session.picture());
        }
        let folder = app.folder.to_str().expect("a path that is text");
        let window = format!("{}x{}", size.0, size.1);
        let mut args = vec![folder, &window, by];
        args.extend(steps);
        let mut found = browser("scenes.mjs", &args);
        let problems = found.pop().expect("what the console said");
        if problems.to_string() != "[]" {
            wrong.push(format!("{by}: {problems}"));
        }
        assert_eq!(found.len(), wanted.len());
        let (most, room) = if by == "soft" { (3, 0) } else { (40, 100) };
        for (i, (found, wanted)) in found.iter().zip(&wanted).enumerate() {
            let shown = common::from_base64(found.as_str().expect("a text"));
            let shown = png::decode(&shown).unwrap_or_else(|_| panic!("a picture"));
            let (off, first) = differences(&shown, wanted, most);
            let step = i.checked_sub(1).map_or("the start", |i| steps[i]);
            for (kind, picture) in [(by, &shown), ("wanted", wanted)] {
                let file = app.folder.join(format!("{i}_{kind}.png"));
                std::fs::write(file, png::encode(picture)).expect("a picture");
            }
            if let Some((x, y)) = first.filter(|_| off > room) {
                let [a, b] = [&shown, wanted].map(|of| of.get(x, y).to_le_bytes());
                let place = app.folder.display();
                wrong.push(format!(
                    "{by} {i} {step}: {off} pixels, the first at {x},{y}: {a:?} and not {b:?}; see {place}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{name}:\n{}", wrong.join("\n"));
}

#[test]
fn scenes_that_stand_still() {
    let steps = ["dot", "move", "more", "thick", "dot", "thick"];
    compare("still", (400.0, 400.0), &steps);
}

#[test]
fn flat_views_at_places_in_space() {
    let steps = ["move", "faint", "turn", "more", "move", "turn", "more", "faint"];
    compare("pins", (320.0, 360.0), &steps);
}

#[test]
fn things_that_move() {
    let steps = [
        "go", "wait 100", "wait 100", "ball", "wait 150", "go", "wait 80", "turn", "wait 200", "wait 400", "ball", "wait 120", "wait 1000",
    ];
    compare("motion", (420.0, 260.0), &steps);
}

#[test]
fn hands_on_a_scene() {
    let steps = [
        "press 197 188", "hover 197 188", "press 197 188", "hover 5 5", "drag 103 103 60 40", "drag 150 280 50 10", "wheel 150 150 -100", "wheel 150 150 200",
    ];
    compare("hands", (320.0, 340.0), &steps);
}
