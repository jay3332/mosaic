//! Whole programs: what is built from them does the same as the interpreter, view by view and pixel by pixel, for everything that somebody does
//! with it.
//!
//! The library with the windows is built from the source, which takes some minutes the first time. `MOSAIC_LIBRARY` names a finished one, with the
//! features `headless,bundled-fonts,shaping,images`, and `MOSAIC_TEST_LIBRARY` one with `test,shaping,images`. `PROGRAMS=todo,chat` runs only these, and `SEED` and `STEPS` make other runs. What was made for
//! those that fail is in `target/tmp/programs`, with the pictures of both when they differ, and with `KEEP=1` that of all.
//! `NO_SANITIZER=1` leaves out the sanitizers, for computers where those don't get their memory.

mod blocks;
mod bodies;
mod films;
#[path = "../../../mosaic_interp/tests/library/sockets/joined.rs"]
mod joined;
#[path = "../../../../ci/left_out.rs"]
mod left_out;
#[path = "../../../mosaic_interp/tests/library/media/joined.rs"]
mod media;
mod monkey;
mod native;
mod person;
mod pixels;
mod sound;
mod source;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use mosaic_paint::{Pixmap, png};

use native::Native;
use source::Case;

/// After every so many steps the pictures are compared.
const PICTURES: usize = 20;
/// Programs in which each picture says something that is nowhere else: how a view leaves, what its edges look like, and which rules its size chooses.
const PICTURES_ALWAYS: &[&str] = &["larger", "leaving", "looks", "pictures", "piles", "sizes"];

fn root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.ancestors().nth(2).expect("the workspace").to_owned()
}

/// A number from the environment.
fn setting(name: &str, otherwise: usize) -> usize {
    let given = std::env::var(name).ok();
    given.and_then(|n| n.parse().ok()).unwrap_or(otherwise)
}

/// What one line of a script leads to.
#[derive(Clone, Default)]
pub struct Step {
    /// The line itself.
    pub line: String,
    /// What the program printed.
    pub printed: Vec<String>,
    /// The views afterwards.
    pub tree: String,
    /// The window afterwards, after some of the steps.
    pub picture: Option<Pixmap>,
    /// Code and message, if the program can't go on.
    pub stopped: Option<String>,
}

/// The first difference between two texts, with some lines before it.
fn difference(expected: &str, found: &str) -> String {
    let (expected, found): (Vec<_>, Vec<_>) = (expected.lines().collect(), found.lines().collect());
    let same = expected
        .iter()
        .zip(&found)
        .take_while(|(a, b)| a == b)
        .count();
    let from = same.saturating_sub(3);
    let part = |all: &[&str]| all[from.min(all.len())..(same + 4).min(all.len())].join("\n");
    format!(
        "the interpreter has\n{}\nand the program has\n{}",
        part(&expected),
        part(&found)
    )
}

/// How far apart two pictures can be and still count as the same.
#[derive(Clone, Copy, Default)]
struct Close {
    /// By how much each part of a color can be different. Functions `pixel` compute with 32 bits, as on a graphics card, and the interpreter
    /// with 64.
    most: u8,
    /// Leaves out the pixels whose function stopped, which are magenta in the interpreter.
    leaves_out_stops: bool,
}

/// What is different between two pictures.
fn other_pixels(expected: &Pixmap, found: &Pixmap, close: Close) -> Option<String> {
    let size = |picture: &Pixmap| (picture.width(), picture.height());
    if size(expected) != size(found) {
        return Some(format!(
            "its size is {:?} and not {:?}",
            size(found),
            size(expected)
        ));
    }
    let width = expected.width() as usize;
    let both = expected.pixels().iter().zip(found.pixels());
    let stopped = u32::from_le_bytes([255, 0, 255, 255]);
    let (mut many, mut most, mut first) = (0, 0, None);
    for (at, (a, b)) in both.enumerate() {
        // Nearly all are, and this file is compiled without optimization.
        if a == b {
            continue;
        }
        let parts = a.to_ne_bytes().into_iter().zip(b.to_ne_bytes());
        let off = parts.map(|(a, b)| a.abs_diff(b)).fold(0, u8::max);
        if off <= close.most || (close.leaves_out_stops && *a == stopped) {
            continue;
        }
        many += 1;
        most = most.max(off);
        first = first.or(Some((at % width, at / width)));
    }
    let (x, y) = first?;
    Some(format!(
        "{many} pixels are different, by {most} at most, the first at {x},{y}"
    ))
}

fn compare(
    expected: &[Step],
    found: &[Step],
    end: &str,
    folder: &Path,
    close: Close,
) -> Result<(), String> {
    for (at, step) in expected.iter().enumerate() {
        let lines: Vec<&str> = expected[..=at].iter().map(|s| s.line.as_str()).collect();
        let place = format!("after step {at}\n  {}", lines.join("\n  "));
        let Some(other) = found.get(at) else {
            return Err(format!("{place}\nthe program ended: {end}"));
        };
        if step.printed != other.printed {
            let what = difference(&step.printed.join("\n"), &other.printed.join("\n"));
            return Err(format!("{place}\nwhat was printed is different: {what}"));
        }
        // It has a limit of its own, and can't call functions of C libraries. The program goes on.
        let is_its_limit = |stop: &String| {
            stop.starts_with("program.interrupted:") || stop.contains("is a C function of")
        };
        if step.stopped.as_ref().is_some_and(is_its_limit) {
            return Ok(());
        }
        if step.stopped != other.stopped {
            return Err(format!(
                "{place}\nthe interpreter stopped with {:?}, and the program with {:?}: {end}",
                step.stopped, other.stopped
            ));
        }
        if step.tree != other.tree {
            for (name, text) in [
                ("interpreter.txt", &step.tree),
                ("program.txt", &other.tree),
            ] {
                std::fs::write(folder.join(name), text).map_err(|e| e.to_string())?;
            }
            return Err(format!("{place}\n{}", difference(&step.tree, &other.tree)));
        }
        let Some(picture) = &step.picture else {
            continue;
        };
        let Some(found) = &other.picture else {
            return Err(format!("{place}\nthere is no picture"));
        };
        if let Some(what) = other_pixels(picture, found, close) {
            for (name, picture) in [("interpreter.png", picture), ("program.png", found)] {
                std::fs::write(folder.join(name), png::encode(picture))
                    .map_err(|e| e.to_string())?;
            }
            return Err(format!(
                "{place}\nthe pictures in {} aren't the same: {what}",
                folder.display()
            ));
        }
    }
    Ok(())
}

/// Plays with a program here and there.
fn try_one(case: &Case, native: &Native, seed: u64, steps: usize) -> Result<(), String> {
    let source = case.read()?;
    if source.program.app.is_none() {
        // Nothing in it can be shown by itself. If it has tests, they run in `blocks.rs`.
        return Ok(());
    }
    let expected = source.play(seed, steps)?;
    let made = match (native.build(&source), &expected[0].stopped) {
        // Nobody can open it here and there.
        (Err(why), Some(stop)) if *stop == format!("program.unsupported: {why}") => return Ok(()),
        (made, _) => made?,
    };
    let (found, end) = made.run(&expected)?;
    let close = Close {
        most: if source.program.comps.iter().any(|c| c.pixel.is_some()) {
            2
        } else {
            0
        },
        ..Close::default()
    };
    compare(&expected, &found, &end, made.folder(), close)?;
    if !end.is_empty() {
        return Err(end);
    }
    if std::env::var_os("KEEP").is_none() {
        made.remove();
    }
    Ok(())
}

/// Tries all programs, some at the same time.
fn try_all(cases: &[Case]) {
    let (seed, steps) = (setting("SEED", 1) as u64, setting("STEPS", 40));
    each(cases, &|case, native| try_one(case, native, seed, steps));
}

/// Does something with every program, some at the same time.
fn each(cases: &[Case], act: &(dyn Fn(&Case, &Native) -> Result<(), String> + Sync)) {
    // Each is built in a folder with its name, so two with the same one would run each other's program.
    let mut names: Vec<&str> = cases.iter().map(|case| case.name.as_str()).collect();
    names.sort_unstable();
    let twice = names.windows(2).find(|two| two[0] == two[1]);
    assert!(twice.is_none(), "two programs have one name: {twice:?}");
    let only = std::env::var("PROGRAMS").ok();
    let only: Option<Vec<&str>> = only.as_deref().map(|names| names.split(',').collect());
    let native = Native::new(&root());
    let next = AtomicUsize::new(0);
    let wrong = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        for _ in 0..setting("THREADS", threads) {
            let work = || {
                while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let name = &case.name;
                    if only
                        .as_ref()
                        .is_some_and(|only| !only.contains(&name.as_str()))
                    {
                        continue;
                    }
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        act(case, &native)
                    }));
                    let result = result.unwrap_or_else(|_| Err("the test itself broke".into()));
                    if let Err(why) = result {
                        wrong.lock().unwrap().push(format!("== {name}: {why}\n"));
                    }
                }
            };
            // The checker and the interpreter need more than a thread usually has.
            let thread = std::thread::Builder::new().stack_size(256 << 20);
            thread.spawn_scoped(scope, work).expect("a thread");
        }
    });
    let mut wrong = wrong.into_inner().unwrap();
    wrong.sort();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Any other program, to look into something: `FILE=…`, `SHOWS=…` for one of its components, and `SCRIPT=…` for a file with the
/// steps.
#[test]
#[ignore = "needs a file"]
fn a_file() {
    let file = std::env::var("FILE").expect("FILE is the path of a program");
    let shows = std::env::var("SHOWS").ok();
    try_all(&[Case {
        shows,
        ..Case::new(Path::new(&file))
    }]);
}

#[test]
fn examples() {
    try_all(&Case::all(&root().join("examples")));
}

/// Every component of `std/ui`.
#[test]
fn library() {
    let gallery = root().join("crates/mosaic_cli/tests/terminal/gallery.mos");
    let pages = [
        "Basics", "Notes", "Fields", "Choices", "Lists", "Charts", "Dates", "Layers", "Panes",
    ];
    let mut cases: Vec<Case> = pages
        .map(|page| Case {
            name: format!("gallery_{}", page.to_lowercase()),
            shows: Some(page.into()),
            ..Case::new(&gallery)
        })
        .into();
    cases.push(Case::new(&gallery));
    for name in [
        "pages",
        "corners",
        "cells",
        "larger",
        "leaving",
        "looks",
        "pictures",
        "sizes",
        "asks_first",
        "before",
    ] {
        cases.push(Case::new(
            &root().join(format!("crates/mosaic_c/tests/programs/{name}.mos")),
        ));
    }
    cases.push(Case::new(
        &root().join("crates/mosaic_js/tests/from_the_right"),
    ));
    cases.push(Case::new(
        &root().join("crates/mosaic_js/tests/programs/both_ways.mos"),
    ));
    cases.push(Case::new(
        &root().join("crates/mosaic_js/tests/looks/piles.mos"),
    ));
    try_all(&cases);
}

/// Things in space, painted by the same library.
#[test]
fn scenes() {
    let folder = root().join("crates/mosaic_interp/tests/space");
    let mut cases = Case::all(&folder);
    for case in &mut cases {
        if ["model", "preview", "product"].contains(&case.name.as_str()) {
            case.assets = vec![("chair.glb", root().join("crates/mosaic_3d/tests"))];
        }
    }
    try_all(&cases);
}

/// Real programs of several files.
#[test]
fn apps() {
    let mut cases = Case::all(&root().join("examples/apps"));
    // What is on the disk of a computer isn't the same everywhere, and nobody wants to lose any of it.
    let commander = cases.iter_mut().find(|case| case.name == "commander");
    commander.expect("it is there").instead =
        Some(("provide disk = RealDisk()", "provide disk = MemoryDisk()"));
    try_all(&cases);
}

/// The programs that were written again in Mosaic. They take long.
#[test]
#[ignore = "builds some hundred thousand lines of C"]
fn ports() {
    try_all(&Case::all(&root().join("examples/ports")));
}
