//! C headers: those in `tests/c` with the options on their first line, and one that most systems have.

mod common;

use std::path::Path;

use common::{args, cc, golden, left_out, path, sound, used_by};
use mosaic_bind::{Args, Bound, Problem};

fn bind(line: &str) -> Result<Bound, Problem> {
    let mut args = Args::read(line.split_whitespace().map(str::to_owned)).unwrap();
    args.c.folder = path("c");
    args.bind()
}

/// Each compiler has to accept what is declared.
fn compiles(bound: &Bound) {
    compiles_with(bound, &[]);
}

/// The same with arguments for the compiler: the folders of the headers, which `include` in `mosaic.toml` gives.
fn compiles_with(bound: &Bound, more: &[String]) {
    for compiler in cc::compilers() {
        if let Some(said) = cc::problems(&bound.library, compiler, &path("c"), more) {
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
        // Where `uint64_t` is a `long long`, places for a `size_t` are left out.
        if cfg!(target_os = "linux") {
            golden(&format!("c/{name}.mos"), &bound.text);
        }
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
            return left_out(problem);
        }
        Err(problem) => panic!("{problem}"),
    };
    assert!(bound.warnings.is_empty(), "{:?}", bound.warnings);
    // `long` has another size on Windows, and the header of macOS has no names for parameters.
    if cfg!(target_os = "linux") {
        golden("c/zlib.mos", &bound.text);
    }
    sound(&bound);
    compiles(&bound);
}

/// A program in Mosaic that uses what comes from the header of SQLite.
#[test]
fn used() {
    match bind("sqlite3.h --link sqlite3") {
        Ok(bound) => {
            let file = "c/run/people.mos";
            let program = std::fs::read_to_string(path(file)).unwrap();
            let program = program.replace("\r\n", "\n");
            golden(file, &mosaic_syntax::format(&program).unwrap());
            used_by(&bound, "people", &program);
        }
        Err(problem) if problem.message.contains("isn't there") => {
            left_out("sqlite3.h isn't there")
        }
        Err(problem) => panic!("{problem}"),
    }
}

/// Everything in the headers that are there. Nothing about them is known, except for what is always true. All of them take
/// minutes, so this takes a few. `MOSAIC_BIND_HEADER` asks for others: `all`, or a part of a name.
#[test]
fn whole_headers() {
    const USUAL: &[&str] = &[
        "zlib.h",
        "sqlite3.h",
        "curl/",
        "SDL2/",
        "lua5.4/",
        "math.h",
        "png.h",
    ];
    let only = std::env::var("MOSAIC_BIND_HEADER").ok();
    let is_wanted = |line: &&str| match only.as_deref() {
        None => USUAL.iter().any(|name| line.starts_with(name)),
        Some(only) => only == "all" || line.contains(only),
    };
    // One is made of macros that take another type than the function of the same name, and one doesn't work without
    // `stdio.h` before it.
    let is_library =
        |line: &&str| !line.starts_with("stdatomic.h") && !line.starts_with("jpeglib.h");
    let lines = include_str!("c/headers.txt").lines();
    for line in lines.filter(is_wanted).filter(is_library) {
        match bind(line) {
            Ok(bound) => {
                sound(&bound);
                let words: Vec<&str> = line.split_whitespace().collect();
                let more = words.windows(2).filter_map(|pair| match pair[0] {
                    "--include" => Some(format!("-I{}", pair[1])),
                    // A header of one's own would do this.
                    "--define" => Some(format!("-D{}", pair[1])),
                    _ => None,
                });
                compiles_with(&bound, &more.collect::<Vec<_>>());
            }
            Err(problem) if problem.message.contains("isn't there") => {
                left_out(format_args!("{line} isn't there"))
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
                left_out(format_args!("the header of {name} isn't there"));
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
    let bound = bind("./broken/needs.h").unwrap();
    let shown: Vec<String> = bound.warnings.iter().map(ToString::to_string).collect();
    assert_eq!(
        shown,
        [
            "nothing declares `FILE`, which `./broken/needs.h` needs\n  Write a header of your own that first includes what declares it and then this one, and take that."
        ]
    );
    assert!(
        bound.text.contains("func needs_nothing(")
            && bound.text.contains("nothing declares: `needs_print`\n"),
        "{}",
        bound.text
    );
    assert!(Path::new(&path("c/shapes.h")).is_file());
}
