//! Builds C programs with the core and this library, and runs them.

#![allow(dead_code)] // Not every test uses all of it.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

pub const CRATE: &str = env!("CARGO_MANIFEST_DIR");

/// The C side: `crates/mosaic_c/runtime`.
pub fn core() -> PathBuf {
    Path::new(CRATE).join("../mosaic_c/runtime")
}

/// A folder for what tests write.
pub fn folder() -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("rt-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("the folder of the build can be written");
    folder
}

/// Whether a program is installed. Tests that need one that isn't there say so and pass.
pub fn has(program: &str) -> bool {
    static MISSING: OnceLock<std::sync::Mutex<Vec<String>>> = OnceLock::new();
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let found = std::env::split_paths(&paths).any(|path| path.join(program).is_file());
    if !found {
        let mut missing = MISSING
            .get_or_init(Default::default)
            .lock()
            .expect("no panics");
        if !missing.iter().any(|other| other == program) {
            eprintln!("{program} isn't installed: some tests do nothing");
            missing.push(program.to_owned());
        }
    }
    found
}

/// The C compiler that is there.
pub fn compiler() -> Option<&'static str> {
    ["clang", "cc", "gcc"].into_iter().find(|name| has(name))
}

/// The static library that cargo made for this test, beside it.
fn library() -> PathBuf {
    let test = std::env::current_exe().expect("a test is a file");
    let deps = test.parent().expect("a file is in a folder");
    let newest = |folder: &Path| {
        let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let ours = files.filter(|file| {
            let name = file.file_name();
            let name = name.to_string_lossy();
            name.starts_with("libmosaic_rt") && name.ends_with(".a")
        });
        ours.max_by_key(|file| file.metadata().and_then(|about| about.modified()).ok())
            .map(|file| file.path())
    };
    // From version 1.100 on, each step of cargo has a folder of its own: `build/mosaic_rt/<hash>/out`.
    let steps = || {
        let folders = std::fs::read_dir(deps.parent()?.parent()?).ok()?;
        let libraries = folders
            .flatten()
            .filter_map(|step| newest(&step.path().join("out")));
        libraries.max_by_key(|file| file.metadata().and_then(|about| about.modified()).ok())
    };
    newest(deps)
        .or_else(|| newest(deps.parent()?))
        .or_else(steps)
        .expect("cargo makes the static library before the tests")
}

fn compile(compiler: &str) -> Command {
    let core = core();
    let mut command = Command::new(compiler);
    command
        .args([
            "-std=c11",
            "-O1",
            "-g",
            "-ffp-contract=off",
            "-Wall",
            "-Wno-unused-function",
        ])
        // Checks how each block is given back.
        .arg("-DMOS_COUNT_BLOCKS")
        .arg(format!("-I{}", core.join("include").display()))
        .arg(format!("-I{}", core.join("tests").display()));
    command
}

fn run_compiler(command: &mut Command, what: &Path) {
    let built = command.output().expect("the compiler runs");
    let errors = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{}: {errors}", what.display());
}

/// The compiled core, once for all tests of a file.
fn core_objects(compiler: &str) -> &'static [PathBuf] {
    static OBJECTS: OnceLock<Vec<PathBuf>> = OnceLock::new();
    OBJECTS.get_or_init(|| {
        let folder = folder().join("core");
        std::fs::create_dir_all(&folder).expect("the folder of the build can be written");
        let sources = core().join("src");
        let files = std::fs::read_dir(&sources).expect("the core has sources");
        let files = files.flatten().map(|file| file.path());
        let files: Vec<PathBuf> = files
            .filter(|file| file.extension().is_some_and(|end| end == "c"))
            .collect();
        run_compiler(
            compile(compiler)
                .arg("-c")
                .args(&files)
                .current_dir(&folder),
            &sources,
        );
        let object = |file: &PathBuf| Some(folder.join(file.with_extension("o").file_name()?));
        files.iter().filter_map(object).collect()
    })
}

/// Compiles `source` with the core and the library. `None` without a C compiler.
pub fn program(source: &Path) -> Option<PathBuf> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let name = source.file_stem()?.to_string_lossy().into_owned();
    // Two tests can use the same program at the same time.
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let out = folder().join(format!("{name}-{count}"));
    let compiler = compiler()?;
    let mut command = compile(compiler);
    command
        .arg("-o")
        .arg(&out)
        .arg(source)
        .args(core_objects(compiler));
    command.arg(library());
    if cfg!(target_os = "macos") {
        command.args(["-liconv", "-lobjc"]);
        for name in [
            "AppKit",
            "CoreFoundation",
            "CoreGraphics",
            "Foundation",
            "IOSurface",
            "Metal",
            "QuartzCore",
            "UserNotifications",
        ] {
            command.args(["-framework", name]);
        }
    } else {
        command.args(["-lm", "-ldl", "-lpthread"]);
    }
    run_compiler(&mut command, source);
    Some(out)
}

/// An example of the core.
pub fn example(name: &str) -> Option<PathBuf> {
    program(&core().join("examples").join(format!("{name}.c")))
}

/// The program with nothing around it that could make a difference, and with fonts that are the same everywhere.
pub fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os() {
        let text = name.to_string_lossy();
        if text.starts_with("MOSAIC_") || ["DISPLAY", "WAYLAND_DISPLAY"].contains(&&*text) {
            command.env_remove(name);
        }
    }
    command
        .env("MOSAIC_FONTS", Path::new(CRATE).join("../../assets/fonts"))
        .env("TZ", "UTC");
    command
}

/// The same under valgrind, which finds memory that is used wrongly or never freed.
pub fn checked(program: &Path) -> Command {
    let plain = command(program);
    let mut command = Command::new("valgrind");
    command
        .args(["-q", "--error-exitcode=99", "--leak-check=full"])
        .args([
            "--errors-for-leak-kinds=definite,indirect",
            "--show-leak-kinds=definite,indirect",
        ])
        .arg(program);
    for (name, value) in plain.get_envs() {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    command
}

/// What a program wrote, if it ended well.
pub fn output(what: &str, output: &Output) -> String {
    let errors = String::from_utf8_lossy(&output.stderr);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{what}: {}\n{text}\n{errors}",
        output.status
    );
    text.into_owned()
}

/// Compares with a file in `tests/expected`; `MOSAIC_ACCEPT=1` writes it.
pub fn expect(name: &str, found: &str) {
    let path = Path::new(CRATE)
        .join("tests/expected")
        .join(format!("{name}.txt"));
    if std::env::var_os("MOSAIC_ACCEPT").is_some() {
        std::fs::write(&path, found).expect("tests/expected can be written");
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_default();
    same(name, &expected, found);
}

/// Fails with the first line that is different.
pub fn same(name: &str, expected: &str, found: &str) {
    if expected == found {
        return;
    }
    let mut lines = expected.lines().zip(found.lines()).enumerate();
    let different = lines.find(|(_, (a, b))| a != b);
    let (line, a, b) = different.map_or_else(
        || {
            (
                expected.lines().count().min(found.lines().count()) + 1,
                "",
                "",
            )
        },
        |(at, (a, b))| (at + 1, a, b),
    );
    panic!("{name}, line {line}:\n  expected: {a}\n  found:    {b}\n\nall of it:\n{found}");
}
