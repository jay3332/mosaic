//! Drawings with `pixel` in Chromium, with WebGL and without: they show what the interpreter paints. Without Playwright nothing is tested.

mod common;

use std::rc::Rc;

use common::app::{browser, build};
use mosaic_base::json::Json;
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Action, Session, Setup};
use mosaic_js::Entry;
use mosaic_scene::Size;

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

/// How many pixels are off by more than `most`, and the greatest difference, over the pixels for which `counts` says so.
fn compare(
    shown: &Shown,
    wanted: &mosaic_paint::Pixmap,
    counts: impl Fn(usize, usize) -> bool,
) -> (usize, u8, usize) {
    let (mut off, mut worst, mut count) = (0, 0, 0);
    for (i, [red, green, blue, alpha]) in shown.pixels.iter().enumerate() {
        let (x, y) = (i % shown.width, i / shown.width);
        if !counts(x, y) {
            continue;
        }
        let pixel = wanted.get(shown.left + x as i32, shown.top + y as i32);
        let [r, g, b, _] = pixel.to_le_bytes();
        let difference = [(*red, r), (*green, g), (*blue, b), (*alpha, 255)]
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

#[test]
fn drawings_look_the_same() {
    if !common::has_browser() {
        return;
    }
    let app = build("crates/mosaic_js/tests/pixels/shapes.mos", &Entry::App, true);
    let size = Size::new(400.0, 400.0);
    let setup = Setup {
        size,
        ..Setup::default()
    };
    let memory = Box::new(Memory::default());
    let session = Session::start(Rc::clone(&app.program), memory, setup, Default::default());
    let mut session = session.unwrap_or_else(|problem| panic!("{}", problem.0));
    let mut wanted = vec![session.picture()];
    for _ in 0..2 {
        for action in Action::parse_all("click \"Step\"").expect("an action") {
            session.act(&action).expect("there is one");
        }
        wanted.push(session.picture());
    }
    let folder = app.folder.to_str().expect("a path that is text");
    let mut wrong = Vec::new();
    for gl in ["webgl", "none"] {
        let mut found = browser("pixels.mjs", &[folder, "400x400", gl, "Step", "Step"]);
        let said = found.pop().expect("what the console said");
        println!("{gl}: {said}");
        assert_eq!(found.len(), wanted.len());
        for (step, (found, wanted)) in found.iter().zip(&wanted).enumerate() {
            for (i, json) in found.as_arr().expect("a list").iter().enumerate() {
                let shown = read(json);
                let result = compare(&shown, wanted, |_, _| true);
                println!("{gl}, step {step}, drawing {i}: {result:?}");
                if result.0 > 0 {
                    wrong.push(format!("{gl}, step {step}, drawing {i}: {result:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
