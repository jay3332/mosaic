//! Drawings with `pixel` in Chromium, with WebGL and without: they show what the interpreter paints. Without Playwright nothing is tested.

mod common;

use std::rc::Rc;

use common::app::{App, browser, build};
use mosaic_base::json::Json;
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Action, Session, Setup};
use mosaic_js::Entry;
use mosaic_paint::Pixmap;
use mosaic_scene::Size;

const SHAPES: &str = "crates/mosaic_js/tests/pixels/shapes.mos";
const BASE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn from_base64(text: &str) -> Vec<u8> {
    let digit = |b: u8| BASE.iter().position(|x| *x == b);
    let mut out = Vec::new();
    for four in text.as_bytes().chunks(4) {
        let digits: Vec<u32> = (four.iter().map_while(|b| digit(*b)))
            .map(|d| d as u32)
            .collect();
        let all = digits.iter().fold(0, |all, d| all << 6 | d) << (6 * (4 - digits.len()));
        out.extend(&all.to_be_bytes()[1..digits.len()]);
    }
    out
}

/// A drawing in a browser.
struct Shown {
    left: i32,
    top: i32,
    width: usize,
    /// Red, green, blue and alpha.
    pixels: Vec<[u8; 4]>,
}

fn read(json: &Json) -> Shown {
    let [left, top, width, _, data] = json.as_arr().expect("a list") else {
        panic!("five things")
    };
    let number = |json: &Json| json.as_f64().expect("a number") as i32;
    let bytes = from_base64(data.as_str().expect("a text"));
    Shown {
        left: number(left),
        top: number(top),
        width: number(width) as usize,
        pixels: bytes.as_chunks().0.to_vec(),
    }
}

impl Shown {
    fn covers(&self, x: i32, y: i32) -> bool {
        let height = self.pixels.len() / self.width;
        (self.left..self.left + self.width as i32).contains(&x)
            && (self.top..self.top + height as i32).contains(&y)
    }
}

/// How many pixels are off by more than 2, the greatest difference, and how many were compared: those that aren't covered by `later` drawings. Half
/// of the drawing is seen `over` a color, if there is one.
fn compare(
    shown: &Shown,
    wanted: &Pixmap,
    later: &[Shown],
    over: Option<[u8; 3]>,
) -> (usize, u8, usize) {
    let (mut off, mut worst, mut count) = (0, 0, 0);
    for (i, [red, green, blue, alpha]) in shown.pixels.iter().enumerate() {
        let x = shown.left + (i % shown.width) as i32;
        let y = shown.top + (i / shown.width) as i32;
        if later.iter().any(|other| other.covers(x, y)) {
            continue;
        }
        let pixel = wanted.get(x, y);
        let [r, g, b, _] = pixel.to_le_bytes();
        let [red, green, blue] = match over {
            Some([r, g, b]) => [(*red, r), (*green, g), (*blue, b)].map(|(a, b)| a.midpoint(b)),
            None => [*red, *green, *blue],
        };
        let difference = [(red, r), (green, g), (blue, b), (*alpha, 255)]
            .map(|(a, b)| a.abs_diff(b))
            .into_iter()
            .max()
            .unwrap_or(0);
        off += usize::from(difference > 2);
        worst = worst.max(difference);
        count += 1;
    }
    (off, worst, count)
}

fn start(app: &App, setup: Setup) -> Session {
    let platform = Box::new(Memory::default());
    let session = Session::start(Rc::clone(&app.program), platform, setup, Default::default());
    session.unwrap_or_else(|problem| panic!("{}", problem.0))
}

fn act(session: &mut Session, actions: &str) {
    for action in Action::parse_all(actions).expect("these are actions") {
        session.act(&action).expect("the view is there");
    }
}

#[test]
fn drawings_look_the_same() {
    if !common::has_browser() {
        return;
    }
    let app = build(SHAPES, &Entry::App, true);
    let size = Size::new(400.0, 400.0);
    let setup = Setup {
        size,
        ..Setup::default()
    };
    let mut session = start(&app, setup);
    let mut wanted = vec![session.picture()];
    for _ in 0..2 {
        act(&mut session, "click \"Step\"");
        wanted.push(session.picture());
    }
    let release = build(SHAPES, &Entry::App, false);
    let mut wrong = Vec::new();
    for (app, gl) in [
        (&app, "webgl"),
        (&app, "page"),
        (&release, "webgl"),
        (&release, "page"),
    ] {
        let is_dev = app.folder.to_string_lossy().contains("app_dev");
        let folder = app.folder.to_str().expect("a path that is text");
        let mut found = browser("pixels.mjs", &[folder, "400x400", gl, "Step", "Step"]);
        let said = found.pop().expect("what the console said");
        let said = said.to_string();
        assert_eq!(said.contains("stops here"), is_dev, "{said}");
        assert_eq!(found.len(), wanted.len());
        for (step, (found, wanted)) in found.iter().zip(&wanted).enumerate() {
            let found = found.as_arr().expect("a list");
            let found: Vec<Shown> = found.iter().map(read).collect();
            for (i, shown) in found.iter().enumerate() {
                // In a release build, pixels that stop are clear.
                if !is_dev && i == 1 {
                    assert!(shown.pixels.contains(&[0; 4]));
                    continue;
                }
                // The last one is in a box with `opacity: 50%`.
                let over = (i + 1 == found.len()).then_some([0x20, 0x60, 0x20]);
                let result = compare(shown, wanted, &found[i + 1..], over);
                println!("{gl}, step {step}, drawing {i}: {result:?}");
                if result.0 > 0 {
                    wrong.push(format!("{gl}, step {step}, drawing {i}: {result:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// An effect that gives back what is behind it looks like the page without it, and it follows when that changes.
#[test]
fn effects_see_the_page() {
    if !common::has_browser() {
        return;
    }
    for (is_dev, scale) in [(true, "1"), (false, "2")] {
        let app = build(
            "crates/mosaic_js/tests/pixels/behind.mos",
            &Entry::App,
            is_dev,
        );
        let folder = app.folder.to_str().expect("a path that is text");
        let mut found = browser("behind.mjs", &[folder, "480x420", scale, "Step"]);
        found.pop();
        assert_eq!(found.len(), 2);
        for result in found {
            println!("scale {scale}: {result}");
            let [off, _, all] = result.as_arr().expect("a list") else {
                panic!("{result}")
            };
            let part = off.as_f64().expect("a number") / all.as_f64().expect("a number");
            assert!(part < 0.002, "{result}");
        }
    }
}

/// The same for what is in fields, texts that are cut off, lines under texts, and what is selected.
#[test]
fn effects_see_words() {
    if !common::has_browser() {
        return;
    }
    let steps = [
        "types Name: !",
        "types Empty: Words",
        "selects Note",
        "selects \"be selected, over\"",
    ];
    for (is_dev, scale) in [(true, "1"), (false, "2")] {
        let app = build(
            "crates/mosaic_js/tests/pixels/words.mos",
            &Entry::App,
            is_dev,
        );
        let folder = app.folder.to_str().expect("a path that is text");
        // With room for a Hebrew font of the system that has higher lines than ours.
        let mut args = vec![folder, "460x480", scale];
        args.extend(steps);
        let mut found = browser("behind.mjs", &args);
        found.pop();
        assert_eq!(found.len(), steps.len() + 1);
        for result in &found {
            println!("scale {scale}: {result}");
        }
        for result in found {
            let [off, _, all] = result.as_arr().expect("a list") else {
                panic!("{result}")
            };
            let part = off.as_f64().expect("a number") / all.as_f64().expect("a number");
            // What is left are the edges of letters, most of them where a text is turned.
            assert!(part < 0.001, "{result}");
        }
    }
}

/// Glass over a drawing with `pixel`, as in the interpreter except for the texts and icons in front.
#[test]
fn glass_looks_the_same() {
    if !common::has_browser() {
        return;
    }
    for is_dev in [true, false] {
        let app = build("examples/glass.mos", &Entry::App, is_dev);
        let setup = Setup {
            size: Size::new(900.0, 620.0),
            ..Setup::default()
        };
        let mut session = start(&app, setup);
        let mut wanted = vec![session.picture()];
        act(&mut session, "click \"Next song\"");
        wanted.push(session.picture());
        let folder = app.folder.to_str().expect("a path that is text");
        // Where all names are short, those in the rules for icons are too.
        let script = std::fs::read_to_string(app.folder.join("app.js")).expect("a script");
        assert_eq!(script.contains("$stroke"), is_dev);
        let mut found = browser("pixels.mjs", &[folder, "900x620", "page", "Next song"]);
        let problems = found.pop().expect("what the console said").to_string();
        assert!(!problems.contains("error"), "{problems}");
        assert_eq!(found.len(), wanted.len());
        for (found, wanted) in found.iter().zip(&wanted) {
            let found: Vec<Shown> = found.as_arr().expect("a list").iter().map(read).collect();
            for (i, shown) in found.iter().enumerate() {
                let (off, worst, count) = compare(shown, wanted, &found[i + 1..], None);
                println!("drawing {i}: {off} of {count}, at most {worst}");
                // The pointer stays over a button, which it doesn't in the interpreter.
                let most = [count / 20, 0, count / 8][i];
                assert!(off <= most, "drawing {i}: {off} of {count}");
            }
        }
    }
}

/// Effects follow what scrolls and what moves by itself, and those in a dialog see the dialog.
#[test]
fn effects_follow() {
    if !common::has_browser() {
        return;
    }
    let app = build(
        "crates/mosaic_js/tests/pixels/layers.mos",
        &Entry::App,
        true,
    );
    let folder = app.folder.to_str().expect("a path that is text");
    let steps: [(&[&str], usize); 2] = [(&["wheel", "Open"], 3), (&["moves Move"], 2)];
    for (steps, lines) in steps {
        let mut args = vec![folder, "480x420", "1"];
        args.extend(steps);
        let mut found = browser("behind.mjs", &args);
        println!("{found:?}");
        found.pop();
        assert_eq!(found.len(), lines);
        for result in found {
            match result.as_arr() {
                Some([off, ..]) => assert_eq!(off.as_f64(), Some(0.0), "{result}"),
                // How often something had changed.
                _ => assert!(result.as_f64() > Some(2.0), "{result}"),
            }
        }
    }
}
