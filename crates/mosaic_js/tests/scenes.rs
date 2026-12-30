//! Programs with things in space do in Chromium what they do in the interpreter: their own tests pass there, and they look the same. Without Playwright
//! nothing is tested. The module that paints is built from its source.

mod common;

use std::path::PathBuf;
use std::rc::Rc;

use common::app::{App, browser, build, run_tests};
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Action, Session, Setup};
use mosaic_js::Entry;
use mosaic_paint::{Pixmap, png};
use mosaic_scene::{Button, Input, Modifiers, Point, PointerAction, PointerKind, Size};

/// The file of a program in a folder of its own, with the model of a chair beside it.
fn with_chair(name: &str) -> PathBuf {
    let crates = common::app::repository().join("crates");
    let folder = common::folder(&format!("chairs/{name}"));
    let to = folder.join(format!("{name}.mos"));
    std::fs::copy(
        crates.join(format!("mosaic_interp/tests/space/{name}.mos")),
        &to,
    )
    .expect(name);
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
    passes("reach", 10);
}

#[test]
fn a_chart_tells_its_numbers() {
    passes("rain", 1);
}

#[test]
fn lines_are_no_place_to_press() {
    passes("walk", 2);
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
    let kind = match verb {
        "finger" => PointerKind::Touch,
        _ => PointerKind::Mouse,
    };
    let mut mouse = |action, x: f32, y: f32| {
        session.input(Input::Pointer {
            time,
            action,
            position: Point::new(x, y),
            kind,
            id: i32::from(verb == "finger"),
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
        // Only pages are asked.
        ("cursor", _) => {}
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
        ("drag" | "finger", [x, y, dx, dy]) => {
            if verb == "drag" {
                mouse(Move, *x, *y);
            }
            mouse(Down, *x, *y);
            for i in 1..=10 {
                let part = i as f32 / 10.0;
                mouse(Move, x + dx * part, y + dy * part);
            }
            mouse(Up, x + dx, y + dy);
        }
        _ => {
            let action = match verb {
                "key" => format!("press {}", rest.to_lowercase().trim_start_matches("arrow")),
                _ => format!("click button \"{step}\""),
            };
            for action in Action::parse_all(&action).expect("this is an action") {
                session.act(&action).expect("the view is there");
            }
        }
    }
    // What is under the mouse now hears of it in the next frame.
    if verb != "wait" {
        session.advance(1.0).expect("it goes on");
    }
    assert_eq!(session.stopped(), None, "{step}");
}

/// How many pixels differ by more than `most` in some channel, and one of them. With `near`, they may also be anything between what is wanted there and up to
/// that far away, as edges are that lie a bit beside.
fn differences(
    shown: &Pixmap,
    wanted: &Pixmap,
    most: u8,
    near: i32,
) -> (usize, Option<(i32, i32)>) {
    let size = |of: &Pixmap| (of.width() as i32, of.height() as i32);
    assert_eq!(size(shown), size(wanted));
    let (width, height) = size(wanted);
    let all = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    let mut off = all.filter(|(x, y)| {
        let is_off = |around: i32| {
            let rows = (y - around).max(0)..(y + around + 1).min(height);
            let columns = (x - around).max(0)..(x + around + 1).min(width);
            let around = rows.flat_map(|y| columns.clone().map(move |x| (x, y)));
            let (mut least, mut largest) = ([255; 4], [0; 4]);
            for (x, y) in around {
                let pixel = wanted.get(x, y).to_le_bytes();
                least = std::array::from_fn(|i| pixel[i].min(least[i]));
                largest = std::array::from_fn(|i| pixel[i].max(largest[i]));
            }
            let pixel = shown.get(*x, *y).to_le_bytes();
            (0..4).any(|i| {
                pixel[i] < least[i].saturating_sub(most)
                    || pixel[i] > largest[i].saturating_add(most)
            })
        };
        is_off(0) && (near == 0 || is_off(near))
    });
    let first = off.next();
    (usize::from(first.is_some()) + off.count(), first)
}

/// Runs a program of `tests/scenes` in both, and compares each picture. With the processor it has to be the same, and WebGL finds other pixels at some edges.
#[track_caller]
fn compare(name: &str, size: (f32, f32), steps: &[&str]) {
    if common::has_browser() {
        let path = format!("crates/mosaic_js/tests/scenes/{name}.mos");
        let ways = [(true, "soft"), (false, "soft"), (false, "card")];
        let wrong = differ(&path, size, steps, &ways);
        assert!(wrong.is_empty(), "{name}:\n{}", wrong.join("\n"));
    }
}

fn differ(path: &str, size: (f32, f32), steps: &[&str], ways: &[(bool, &str)]) -> Vec<String> {
    let mut wrong = Vec::new();
    for &(is_dev, by) in ways {
        let app = build(path, &Entry::App, is_dev);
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
        // Where faces of two things lie in each other, each card has other pixels in front.
        let (most, near, room) = if by == "soft" {
            (3, 0, 0)
        } else {
            (40, 1, 100)
        };
        for (i, (found, wanted)) in found.iter().zip(&wanted).enumerate() {
            let shown = common::from_base64(found.as_str().expect("a text"));
            let shown = png::decode(&shown).unwrap_or_else(|_| panic!("a picture"));
            let (off, first) = differences(&shown, wanted, most, near);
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
    wrong
}

#[test]
fn scenes_that_stand_still() {
    let steps = ["dot", "move", "more", "thick", "dot", "thick"];
    compare("still", (400.0, 400.0), &steps);
}

/// Programs of the interpreter, in windows that end above their first words: browsers have other fonts.
#[test]
fn programs_look_the_same() {
    if !common::has_browser() {
        return;
    }
    for (name, component, size) in [
        ("chart", "RainChart", (700.0, 420.0)),
        ("themes", "Lamps", (300.0, 350.0)),
        ("walk", "Walk", (300.0, 300.0)),
    ] {
        let of = common::app::repository().join("crates/mosaic_interp/tests/space");
        let source = std::fs::read_to_string(of.join(format!("{name}.mos"))).expect("a file");
        let file = common::folder("programs_look_the_same").join(format!("{name}.mos"));
        let app = format!("\ncomponent App {{ {component}() }}\n");
        std::fs::write(&file, source + &app).expect("a file");
        let path = file.to_str().expect("a path that is text");
        let wrong = differ(path, size, &[], &[(true, "soft"), (false, "card")]);
        assert!(wrong.is_empty(), "{name}:\n{}", wrong.join("\n"));
    }
}

#[test]
fn flat_views_at_places_in_space() {
    let steps = [
        "move", "faint", "turn", "more", "move", "turn", "more", "faint",
    ];
    compare("pins", (320.0, 360.0), &steps);
}

#[test]
fn things_that_move() {
    let steps = [
        "go",
        "wait 100",
        "wait 100",
        "ball",
        "wait 150",
        "go",
        "wait 80",
        "turn",
        "wait 200",
        "wait 400",
        // It looks as usual again while it goes.
        "hover 100 165",
        "ball",
        "wait 120",
        "wait 1000",
    ];
    compare("motion", (420.0, 260.0), &steps);
}

#[test]
fn hands_on_a_scene() {
    let steps = [
        "press 45 255",
        "key Tab",
        "press 45 255",
        "press 197 188",
        "cursor grab",
        "press 197 188",
        "hover 5 5",
        "cursor auto",
        "drag 103 103 60 40",
        "drag 150 280 50 10",
        "wheel 150 150 -100",
        "wheel 150 150 200",
    ];
    compare("hands", (320.0, 340.0), &steps);
}

/// Steps of 10 pixels are fast: browsers take a finger for themselves after about 15. Playwright has fingers that move only in Chromium.
#[test]
fn a_finger_turns_a_scene() {
    if common::is_other_engine() {
        return;
    }
    let steps = [
        "finger 30 80 100 0",
        "finger 80 30 0 100",
        "finger 30 230 100 20",
    ];
    compare("finger", (200.0, 330.0), &steps);
}

/// Writes a program with a random scene, and does something random with it.
struct Dice {
    state: u64,
    /// The focus came by a key.
    has_ring: bool,
    /// How often Tab surely finds something. After the last view, browsers leave the page.
    tabs: u32,
}

impl Dice {
    fn below(&mut self, count: u64) -> u64 {
        // The generator SplitMix64.
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) % count
    }

    fn one_in(&mut self, count: u64) -> bool {
        self.below(count) == 0
    }

    fn pick<'a>(&mut self, all: &[&'a str]) -> &'a str {
        all[self.below(all.len() as u64) as usize]
    }

    /// In tenths.
    fn number(&mut self, from: i64, to: i64) -> String {
        let tenths = from + self.below((to - from + 1) as u64) as i64;
        format!("{:.1}", tenths as f64 / 10.0)
    }

    fn place(&mut self, far: i64) -> String {
        let [x, y, z] = [0; 3].map(|_| self.number(-far, far));
        format!("float3({x}, {y}, {z})")
    }

    fn color(&mut self) -> &'static str {
        self.pick(&["#ff0000", "#00c000", "#0000ff", "#ffc000", "#8040ff80"])
    }

    /// One or another, by a state of the program.
    fn maybe(&mut self, a: String, b: String) -> String {
        match self.one_in(3) {
            true => format!("if {} {{ {a} }} else {{ {b} }}", self.pick(&["a", "b"])),
            false => a,
        }
    }

    fn flat(&mut self) -> String {
        let [width, height] = [0; 2].map(|_| 6 + self.below(30));
        let color = self.color();
        format!("Box(width: {width}px, height: {height}px, background: {color})")
    }

    fn thing(&mut self, depth: usize, out: &mut String) {
        let indent = "  ".repeat(depth + 3);
        let is_there = self.one_in(4);
        if is_there {
            let flag = self.pick(&["a", "b", "!a"]);
            *out += &format!("{indent}if {flag} {{\n");
        }
        let places = [self.place(8), self.place(8)];
        let [here, there] = places;
        let mut args = vec![format!("at: {}", self.maybe(here, there))];
        let kind = self.below(9);
        if kind == 8 {
            let [a, b] = [0; 2].map(|_| {
                let points: Vec<String> = (0..2 + self.below(3)).map(|_| self.place(8)).collect();
                format!("[{}]", points.join(", "))
            });
            args.insert(0, self.maybe(a, b));
            let (color, width) = (self.color(), 1 + self.below(9));
            args.push(format!("color: {color}, width: {width}px"));
            for more in ["animate: linear(300ms)", "enter: .fade", "exit: .fade"] {
                if self.one_in(4) {
                    args.push(more.into());
                }
            }
            *out += &format!("{indent}Line({})\n", args.join(", "));
        } else if kind == 0 {
            let origin = self.pick(&[".center", ".bottom", ".top_start", ".end"]);
            let front = self.one_in(3);
            let inside = self.flat();
            args.push(format!("origin: {origin}, in_front: {front}"));
            *out += &format!("{indent}Pin({}) {{ {inside} }}\n", args.join(", "));
        } else {
            for angle in ["turn", "tilt", "roll"] {
                if self.one_in(3) {
                    let [a, b] = [0; 2].map(|_| format!("{}deg", 15 * self.below(24)));
                    args.push(format!("{angle}: {}", self.maybe(a, b)));
                }
            }
            if self.one_in(4) {
                args.push(format!("scale: {}", self.number(5, 15)));
            }
            if self.one_in(4) {
                let [a, b] = ["40%", "100%"].map(str::to_owned);
                args.push(format!("opacity: {}", self.maybe(a, b)));
            }
            if self.one_in(4) {
                args.push("animate: linear(300ms)".into());
            }
            if self.one_in(5) {
                args.push("enter: Transition(opacity: 0%, scale: 0.5)".into());
            }
            if self.one_in(5) {
                args.push("exit: .fade".into());
            }
            if self.one_in(8) {
                args.push("inert: true".into());
            }
            let name = if kind < 3 {
                "Group"
            } else {
                let [a, b] = [0; 2].map(|_| self.number(2, 9));
                let shape = match self.below(5) {
                    0 | 1 => format!(".box({a}, {b}, 0.5)"),
                    2 => format!(".sphere({b})"),
                    3 => format!(".cylinder({a}, {b})"),
                    _ => format!(".panel({a}, {b})"),
                };
                args.insert(0, shape);
                let [a, b] = [0; 2].map(|_| self.color().to_owned());
                let color = self.maybe(a, b);
                let is_lit = self.one_in(3);
                args.push(format!("material: Material({color}, lit: {is_lit})"));
                if self.one_in(2) {
                    let flag = self.pick(&["a", "b"]);
                    args.push(format!(
                        "label: \"Thing\", on click(hit) {{ last = hit.scene_at\n{flag} = !{flag} }}"
                    ));
                }
                if self.one_in(3) {
                    args.push("on hover(inside) => is_over = inside".into());
                }
                if self.one_in(5) {
                    args.push(
                        "on drag(d) { if d.phase is .moved { last = d.across(float3(0, 0, 1)) } }"
                            .into(),
                    );
                }
                if self.one_in(4) {
                    let color = self.color();
                    args.push(format!(
                        "when hovered {{ set material = Material({color}, lit: false) }}"
                    ));
                }
                "Mesh"
            };
            *out += &format!("{indent}{name}({})", args.join(", "));
            if depth < 3 && (name == "Group" || self.one_in(3)) {
                *out += " {\n";
                for _ in 0..1 + self.below(3) {
                    self.thing(depth + 1, out);
                }
                *out += &format!("{indent}}}");
            }
            *out += "\n";
        }
        if is_there {
            *out += &format!("{indent}}}\n");
        }
    }

    fn program(&mut self) -> String {
        let mut inside = String::new();
        for _ in 0..2 + self.below(4) {
            self.thing(0, &mut inside);
        }
        let (turn, tilt) = (15 * self.below(24), self.below(60));
        let is_parallel = self.one_in(2);
        let more = self.pick(&[
            "",
            ", pad: 12px",
            ", border: Border(#000000, width: 3px)",
            ", animate: linear(200ms)",
        ]);
        let zooms = self.one_in(2);
        let program = format!(
            r#"component Key {{
  property name: string
  event click()
  Box(size: 20px, background: #808080, role: .button, label: name, focus_ring: .clear, on click => click())
}}

component App {{
  state camera = Camera(turn: {turn}deg, tilt: {tilt}deg, look_at: float3.zero, shows: 1.47, parallel: {is_parallel})
  state a = false
  state b = true
  state is_over = false
  state last = float3(0, 0, 1)

  Column(align: .start, gap: 40px) {{
    Scene3D("Things", camera: bind camera, wheel_zooms: {zooms}, size: 260px, background: #ffffff{more}) {{
{inside}      Mesh(.sphere(0.06), at: last, material: Material(#000000, lit: false), inert: true)
    }}
    // Pins can stick out of their scene. On a page they are over what comes after it, but not over what is a layer, too.
    Row(gap: 10px, opacity: 99%) {{
      Key("a", on click => a = !a)
      Key("b", on click => b = !b)
      Box(size: 20px, background: if is_over {{ #000000 }} else {{ #c0c0c0 }})
    }}
  }}
}}
"#
        );
        format!("{}\n{program}", mosaic_check::imports_for(&program))
    }

    fn step(&mut self) -> String {
        let [x, y] = [0; 2].map(|_| 20 + self.below(220));
        let mut kind = self.below(9);
        // Browsers go on to show the focus of what a key has reached when somebody presses it.
        if self.has_ring && (2..=4).contains(&kind) {
            kind = 0;
        }
        self.has_ring &= kind > 4;
        match kind {
            0 => {
                self.tabs = 1;
                "a".into()
            }
            1 => {
                self.tabs = 0;
                "b".into()
            }
            2 | 3 => {
                self.tabs = 2;
                format!("press {x} {y}")
            }
            4 => {
                self.tabs = 2;
                let [mut dx, mut dy] = [0; 2].map(|_| self.below(80) as i64 - 40);
                // Playwright's Firefox tells nothing of a mouse outside of the window, nor that it is released there.
                if common::engine() == "firefox" {
                    (dx, dy) = (dx.max(1 - x as i64), dy.max(1 - y as i64));
                }
                format!("drag {x} {y} {dx} {dy}")
            }
            5 => format!("hover {x} {y}"),
            6 => format!("wheel {x} {y} {}", self.pick(&["-100", "150"])),
            8 if self.has_ring && self.one_in(2) => {
                format!("key {}", self.pick(&["Enter", "ArrowLeft", "ArrowUp"]))
            }
            8 if self.tabs > 0 => {
                self.has_ring = true;
                self.tabs -= 1;
                "key Tab".into()
            }
            _ => format!("wait {}", 16 + self.below(200)),
        }
    }
}

/// Random scenes, and random hands on them. `SCENES` says how many, and `SEED` with which number they begin. `BY=card` paints all with WebGL and
/// `BY=soft` with the processor. Without it, they take turns, with and without what only a page for development has.
#[test]
fn random_scenes() {
    if !common::has_browser() {
        return;
    }
    let number = |name, usual| {
        let given = std::env::var(name).ok();
        given.map_or(usual, |given| given.parse().expect("a number"))
    };
    let first: u64 = number("SEED", 0);
    let by = std::env::var("BY").ok();
    let folder = common::folder("random_scenes");
    let mut wrong = Vec::new();
    for seed in first..first + number("SCENES", 12) {
        let mut dice = Dice {
            state: seed,
            has_ring: false,
            tabs: 3,
        };
        let file = folder.join(format!("{seed}.mos"));
        std::fs::write(&file, dice.program()).expect("a file");
        let steps: Vec<String> = (0..12).map(|_| dice.step()).collect();
        let steps: Vec<&str> = steps.iter().map(String::as_str).collect();
        let path = file.to_str().expect("a path that is text");
        let usual = if seed / 2 % 2 == 0 { "soft" } else { "card" };
        let ways = [(seed % 2 == 0, by.as_deref().unwrap_or(usual))];
        let found = differ(path, (300.0, 350.0), &steps, &ways);
        if !found.is_empty() {
            wrong.push(format!("{seed}: {steps:?}\n{}", found.join("\n")));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}
