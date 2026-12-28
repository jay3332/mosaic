//! Drawings with `pixel`, which a finished program shows without the pixels that stop, and says nothing about.

use crate::left_out::left_out;
use crate::native::{Kind, Native};
use crate::source::Case;
use crate::{Close, compare, root};

const FOLDER: &str = "crates/mosaic_js/tests/pixels";

fn try_one(name: &str, kind: Kind, stops: &[&str]) {
    let native = Native::new(&root());
    let case = Case::new(&root().join(format!("{FOLDER}/{name}.mos")));
    let mut source = case.read().unwrap_or_else(|why| panic!("{why}"));
    source.name = format!("{name}_{kind:?}").to_lowercase();
    let expected = source.play(1, 20).unwrap_or_else(|why| panic!("{why}"));
    let made = native
        .build_with(&source, kind)
        .unwrap_or_else(|why| panic!("{why}"));
    let (found, end) = made.run(&expected).unwrap_or_else(|why| panic!("{why}"));
    let close = Close {
        // A graphics processor also has its own way to paint the edges of everything else.
        most: if kind == Kind::Gpu { 4 } else { 2 },
        leaves_out_stops: !matches!(kind, Kind::Develop | Kind::Gpu),
    };
    if let Err(why) = compare(&expected, &found, &end, made.folder(), close) {
        panic!("{name}, {kind:?}: {why}");
    }
    // Where the file is depends on where the test runs.
    let mut said: Vec<String> = end
        .lines()
        .filter(|line| line.contains("`pixel`"))
        .map(|line| {
            let (what, place) = line.rsplit_once(", at ").unwrap_or((line, ""));
            format!("{what}, at {}", place.rsplit('/').next().unwrap_or(""))
        })
        .collect();
    said.sort_unstable();
    assert_eq!(said, stops, "{end}");
    if std::env::var_os("KEEP").is_none() {
        made.remove();
    }
}

const STOPS: [&str; 2] = [
    "int.divide_by_zero: `pixel` stops here for some pixels, which are magenta, at shapes.mos:28",
    "program.panic: `pixel` stops here for some pixels, which are magenta: \"too low\", at shapes.mos:27",
];

#[test]
fn pixels_that_stop() {
    try_one("shapes", Kind::Develop, &STOPS);
    try_one("shapes", Kind::Release, &[]);
    try_one("shapes", Kind::Checked, &[]);
}

/// The same with a graphics processor, whose shader says where it stops. It paints without a window. Needs a library with the features
/// `headless,bundled-fonts,shaping,images,gpu`.
#[test]
fn with_a_graphics_processor() {
    if !Native::new(&root()).has_gpu() {
        return left_out("MOSAIC_GPU_LIBRARY names no library");
    }
    try_one("shapes", Kind::Gpu, &STOPS);
    try_one("behind", Kind::Gpu, &[]);
    try_one("layers", Kind::Gpu, &[]);
}

#[test]
fn effects() {
    for name in ["behind", "layers"] {
        try_one(name, Kind::Develop, &[]);
        try_one(name, Kind::Checked, &[]);
    }
}
