//! Programs of plain colors look in Chromium as in the interpreter, at every step and in the middle of what moves. Without Playwright nothing is tested.

mod common;

use std::rc::Rc;

use common::app::{App, browser, build};
use mosaic_interp::Look;
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Action, Session, Setup};
use mosaic_js::Entry;
use mosaic_paint::{Pixmap, png};
use mosaic_scene::Size;

const BASE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
/// How far a color may be off where nothing meets anything else, because each rounds in its own way.
const ROUNDED: u8 = 3;
/// How far it may be outside of the colors around it, where an edge goes through the pixel. Browsers paint the two sides of an edge one after the
/// other. Each covers half of such a pixel, so a quarter of what is behind them is still seen.
const CUT: u8 = 64 + ROUNDED;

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

/// The least and the greatest of each channel in a pixel and the eight around it.
fn around(picture: &Pixmap, x: i32, y: i32) -> ([u8; 4], [u8; 4]) {
    let (mut least, mut most) = ([255; 4], [0; 4]);
    for y in (y - 1).max(0)..(y + 2).min(picture.height() as i32) {
        for x in (x - 1).max(0)..(x + 2).min(picture.width() as i32) {
            for (i, channel) in picture.get(x, y).to_le_bytes().into_iter().enumerate() {
                least[i] = least[i].min(channel);
                most[i] = most[i].max(channel);
            }
        }
    }
    (least, most)
}

/// The pixels in which two pictures differ by more than the way in which an edge is smoothed.
fn differences(shown: &Pixmap, wanted: &Pixmap) -> Vec<(i32, i32)> {
    assert_eq!(
        (shown.width(), shown.height()),
        (wanted.width(), wanted.height())
    );
    let mut off = Vec::new();
    for y in 0..shown.height() as i32 {
        for x in 0..shown.width() as i32 {
            let (a, b) = (
                shown.get(x, y).to_le_bytes(),
                wanted.get(x, y).to_le_bytes(),
            );
            if a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= ROUNDED) {
                continue;
            }
            let (least, most) = around(wanted, x, y);
            let room = if least.iter().zip(most).all(|(a, b)| b - a <= ROUNDED) {
                ROUNDED
            } else {
                CUT
            };
            let is_between = (0..4).all(|i| {
                (least[i].saturating_sub(room)..=most[i].saturating_add(room)).contains(&a[i])
            });
            if !is_between {
                off.push((x, y));
            }
        }
    }
    off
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

/// Does what `looks.mjs` does for a step.
fn act(session: &mut Session, step: &str) {
    if let Some(ms) = step.strip_prefix("wait ") {
        session
            .advance(ms.parse().expect("a number"))
            .expect("it goes on");
        return;
    }
    if let Some(is) = step.strip_prefix("dark ") {
        session.set_look(Look {
            dark: is == "on",
            ..Look::default()
        });
        return;
    }
    let action = match step.strip_prefix("key ") {
        Some(key) => format!("press {}", key.to_lowercase()),
        None => format!("click button \"{step}\""),
    };
    for action in Action::parse_all(&action).expect("this is an action") {
        session.act(&action).expect("the view is there");
    }
}

/// Runs a program of `tests/looks` in both, as a development build and as a release build, and compares each picture.
#[track_caller]
fn compare(name: &str, size: (f32, f32), steps: &[&str]) {
    if !common::has_browser() {
        return;
    }
    let mut wrong = Vec::new();
    for is_dev in [true, false] {
        let app = build(
            &format!("crates/mosaic_js/tests/looks/{name}.mos"),
            &Entry::App,
            is_dev,
        );
        let mut session = start(&app, size);
        let mut wanted = vec![session.picture()];
        for step in steps {
            act(&mut session, step);
            wanted.push(session.picture());
        }
        let folder = app.folder.to_str().expect("a path that is text");
        let window = format!("{}x{}", size.0, size.1);
        let mut args = vec![folder, &window];
        args.extend(steps);
        let mut found = browser("looks.mjs", &args);
        let problems = found.pop().expect("what the console said");
        assert_eq!(problems.to_string(), "[]", "{name}");
        assert_eq!(found.len(), wanted.len());
        for (i, (found, wanted)) in found.iter().zip(&wanted).enumerate() {
            let shown = from_base64(found.as_str().expect("a text"));
            let shown = png::decode(&shown).unwrap_or_else(|_| panic!("a picture"));
            let off = differences(&shown, wanted);
            let step = i.checked_sub(1).map_or("the start", |i| steps[i]);
            if let Some((x, y)) = off.first() {
                for (kind, picture) in [("browser", &shown), ("interpreter", wanted)] {
                    let file = app.folder.join(format!("{i}_{kind}.png"));
                    std::fs::write(file, png::encode(picture)).expect("a picture");
                }
                wrong.push(format!(
                    "{i} {step}: {} pixels, the first at {x},{y}: {:?} and not {:?}; see {}",
                    off.len(),
                    shown.get(*x, *y).to_le_bytes(),
                    wanted.get(*x, *y).to_le_bytes(),
                    app.folder.display(),
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{name}:\n{}", wrong.join("\n"));
}

#[test]
fn edges() {
    compare("edges", (400.0, 500.0), &["turn", "thick", "turn"]);
}

#[test]
fn paints() {
    let steps = [
        "ink", "wait 80", "turn", "wait 300", "ink", "wait 300", "turn",
    ];
    compare("paints", (300.0, 140.0), &steps);
}

#[test]
fn parts() {
    let steps = [
        "warm",
        "wait 80",
        "dusk",
        "wait 50",
        "open",
        "all",
        "wait 70",
        "dusk",
        "wait 100",
        "warm",
        "wait 1000",
        "all",
        "wait 120",
        "warm",
        "wait 60",
        "open",
        "wait 1000",
    ];
    compare("parts", (500.0, 500.0), &steps);
}

/// Themes on each other, in a light window and in a dark one.
#[test]
fn piles() {
    let steps = [
        "look", "wait 300", "loud", "wait 90", "dark on", "wait 300", "look", "wait 300", "open",
        "loud", "wait 300", "look", "wait 300", "dark off", "wait 300", "loud", "look", "wait 300",
        "dark on", "wait 300",
    ];
    compare("piles", (500.0, 500.0), &steps);
}

#[test]
fn marks() {
    compare("marks", (260.0, 260.0), &["other", "longer", "other"]);
}

/// What `animate` moves because something comes, goes or changes its place beside it.
#[test]
fn beside() {
    let steps = [
        "open", "wait 60", "next", "wait 50", "turn", "wait 80", "open", "wait 90", "next",
        "wait 40", "turn", "wait 500", "next",
    ];
    compare("beside", (200.0, 260.0), &steps);
}

/// What it moves without that.
#[test]
fn alone() {
    let steps = [
        "wide",
        "wait 80",
        "open",
        "wait 60",
        "wait 3000",
        "wide",
        "wait 50",
    ];
    compare("alone", (200.0, 160.0), &steps);
}
