//! Compiles the core in C, and what the tests need instead of a window.

use std::path::Path;

/// The files of the core. The others need a scene or a system.
const CORE: &[&str] = &[
    "base", "circles", "foreign", "inst", "json", "list", "map", "moment", "num", "str", "task",
    "work",
];

/// What the tests have in Rust, exactly as the library computes it.
const REAL: &[&str] = &[
    "mos_unicode_upper",
    "mos_unicode_lower",
    "mos_unicode_graphemes",
    "mos_unicode_cells",
    "mos_unicode_is_letter",
    "mos_oklch",
    "mos_color_lightness",
    "mos_color_chroma",
    "mos_color_hue",
    "mos_color_covered",
    "mos_color_mix",
    "mos_color_contrast",
];

fn main() {
    let runtime = Path::new("../mosaic_c/runtime");
    let start = || {
        let mut build = cc::Build::new();
        build
            .std("c11")
            .opt_level(2)
            .include(runtime.join("include"))
            .include(runtime.join("src"));
        // So that tests can see what is never freed. A released build has the memory that programs have.
        if std::env::var("PROFILE").is_ok_and(|profile| profile != "release") {
            build.define("MOS_COUNT_BLOCKS", None);
        }
        build
    };
    let mut core = start();
    for file in CORE {
        core.file(runtime.join(format!("src/{file}.c")));
    }
    core.files(["src/direct.c", "src/direct_json.c"])
        .compile("mosaic_core");
    let mut stand_in = start();
    for name in REAL {
        stand_in.define(name, format!("fake_{name}").as_str());
    }
    stand_in
        .file("tests/stand_in.c")
        .include(runtime.join("tests"))
        .cargo_metadata(false)
        .compile("mosaic_stand_in");
    println!(
        "cargo::rustc-link-search=native={}",
        std::env::var("OUT_DIR").expect("set by cargo")
    );
    for path in [
        "../mosaic_c/runtime/src",
        "../mosaic_c/runtime/include",
        "../mosaic_c/runtime/tests",
        "src/direct.c",
        "src/direct.h",
        "src/direct_json.c",
        "tests/stand_in.c",
    ] {
        println!("cargo::rerun-if-changed={path}");
    }
}
