//! C headers: those in `tests/c` with the options on their first line, and one that most systems have.

mod common;

use std::path::Path;

use common::{args, cc, golden, path, sound};
use mosaic_bind::{Args, Bound, Problem};

fn bind(line: &str) -> Result<Bound, Problem> {
    let mut args = Args::read(line.split_whitespace().map(str::to_owned)).unwrap();
    args.c.folder = path("c");
    args.bind()
}

/// Each compiler has to accept what is declared.
fn compiles(bound: &Bound) {
    for compiler in cc::compilers() {
        if let Some(said) = cc::problems(&bound.library, compiler, &path("c")) {
            panic!("{}: {compiler} says\n{said}", bound.module);
        }
    }
}

#[test]
fn headers() {
    let mut count = 0;
    for file in std::fs::read_dir(path("c")).unwrap() {
        let file = file.unwrap().path();
        if file.extension().is_none_or(|end| end != "h") {
            continue;
        }
        let name = file.file_stem().unwrap().to_string_lossy();
        let text = std::fs::read_to_string(&file).unwrap();
        let mut args = args(&format!("./{name}.h"), &text);
        args.c.folder = path("c");
        let bound = args
            .bind()
            .unwrap_or_else(|problem| panic!("{name}: {problem}"));
        golden(&format!("c/{name}.mos"), &bound.text);
        sound(&bound);
        compiles(&bound);
        assert_eq!(
            args.bind().unwrap().text,
            bound.text,
            "{name}: not the same again"
        );
        count += 1;
    }
    assert!(count > 0);
}

/// All compilers say the same about a header.
#[test]
fn compilers() {
    let texts: Vec<String> = (cc::compilers().iter())
        .map(|compiler| {
            bind(&format!("./shapes.h --compiler {compiler}"))
                .unwrap()
                .text
        })
        .collect();
    assert!(texts.windows(2).all(|two| two[0] == two[1]));
}

/// A real header. Its version isn't always the same, so this takes only what all of them have.
#[test]
fn zlib() {
    let only = "zlibVersion,compressBound,crc32,adler32,gzopen,gzdopen,gzwrite,gzputs,gzclose,gzerror,Z_OK,Z_BEST_COMPRESSION,ZLIB_VERSION";
    let line = format!(
        "zlib.h --link z --docs none --needs gzopen=files --pure crc32,adler32,compressBound --only {only}"
    );
    let bound = match bind(&line) {
        Ok(bound) => bound,
        Err(problem) if problem.message.contains("isn't there") => {
            return eprintln!("not tested: {problem}");
        }
        Err(problem) => panic!("{problem}"),
    };
    assert!(bound.warnings.is_empty(), "{:?}", bound.warnings);
    // `long` has another size on Windows.
    if cfg!(not(windows)) {
        golden("c/zlib.mos", &bound.text);
    }
    sound(&bound);
    compiles(&bound);
}

/// Everything in the headers that are there. Nothing about them is known, except for what is always true.
#[test]
fn whole_headers() {
    for line in [
        "zlib.h",
        "sqlite3.h",
        "curl/curl.h",
        "SDL2/SDL.h --include /usr/include/SDL2",
        "lua5.4/lua.h",
        "math.h",
        "png.h",
    ] {
        match bind(line) {
            Ok(bound) => {
                sound(&bound);
                compiles(&bound);
            }
            Err(problem) if problem.message.contains("isn't there") => {
                eprintln!("{line}: not tested")
            }
            Err(problem) => panic!("{line}: {problem}"),
        }
    }
}

/// Programs that do with real libraries what one in Mosaic would do. The first line has the options.
#[test]
fn runs() {
    for name in ["sqlite3", "zlib", "curl", "lua", "sdl"] {
        let program = std::fs::read_to_string(path(&format!("c/run/{name}.c"))).unwrap();
        let line = program
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("// bind: "));
        let bound = match bind(line.unwrap()) {
            Ok(bound) => bound,
            Err(problem) if problem.message.contains("isn't there") => {
                eprintln!("{name}: not run, the header isn't there");
                continue;
            }
            Err(problem) => panic!("{name}: {problem}"),
        };
        for compiler in cc::compilers() {
            if let Some(printed) = cc::run(&bound.library, &program, compiler, &path("c"), name) {
                assert_eq!(printed, "", "{name}: {compiler}");
            }
        }
    }
}

#[test]
fn mistakes() {
    let shown = |line: &str| bind(line).unwrap_err().to_string();
    let message = shown("nothere.h");
    assert!(
        message.starts_with("the header `nothere.h` isn't there\n"),
        "{message}"
    );
    let message = shown("./broken/includes.h");
    assert!(
        message.starts_with("the header `nothere.h` isn't there\n"),
        "{message}"
    );
    assert!(message.contains("includes.h:2:"), "{message}");
    let message = shown("./broken/stops.h");
    assert!(
        message.contains("Define STOPS_WIDTH first") && message.contains("stops.h:3:"),
        "{message}"
    );
    let message = shown("zlib.h --compiler no-such-compiler");
    assert!(
        message.starts_with("there is no C compiler. Looked for `no-such-compiler`"),
        "{message}"
    );
    assert!(bind("./broken/stops.h --define STOPS_WIDTH=3").is_ok());
}

/// Names that nobody has are said, with the ones that are near.
#[test]
fn warnings() {
    let bound = bind("./shapes.h --only shape_fre,shape_new").unwrap();
    let shown: Vec<String> = bound.warnings.iter().map(ToString::to_string).collect();
    assert_eq!(
        shown,
        ["the library has nothing called `shape_fre`\n  Is it `shape_free`?"]
    );
    // What closes the handle comes along.
    assert!(bound.text.contains("func shape_free("), "{}", bound.text);
    let bound = bind("./shapes.h --define NDEBUG=1").unwrap();
    let shown: Vec<String> = bound.warnings.iter().map(ToString::to_string).collect();
    assert_eq!(
        shown,
        [
            "nothing defines `NDEBUG` when the program is compiled\n  Write a header of your own that defines it and then includes this one, and take that."
        ]
    );
    assert!(Path::new(&path("c/shapes.h")).is_file());
}
