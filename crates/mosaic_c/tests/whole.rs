//! Whole programs, from the source to a file that runs: `whole/shelf.mos` with every level, for other systems, and what is in it.
//!
//! What they are linked with is built from the source, which takes some minutes the first time. `MOSAIC_LIBRARY` names a finished one for this system,
//! with the features `headless,bundled-fonts,shaping,images`, and `MOSAIC_LIBRARY_AARCH64_LINUX` and the like one for another.

#[path = "../../../ci/left_out.rs"]
mod left_out;

use left_out::left_out;
use std::path::{Path, PathBuf};
use std::process::Command;

use mosaic_c::driver::Links;
use mosaic_c::whole::{self, Error, Front, Library, Whole};
use mosaic_c::{Options, Target};
use mosaic_check::{Project, check};
use mosaic_ir::{Optimize, Program};
use mosaic_paint::{Pixmap, png};

const SHELF: &str = include_str!("whole/shelf.mos");
/// What somebody does with it, in the language of `mosaic_rt/src/front/script.rs`.
const SCRIPT: &str = "tree\nclick The longest first\nclick One more\ntree\npicture picture.png\n";

fn shelf() -> (Project, Program) {
    checked("shelf.mos", SHELF)
}

fn checked(name: &str, text: &str) -> (Project, Program) {
    let project = Project::single(name, text);
    let checked = check(&project);
    let all: Vec<_> = checked.diagnostics.iter().map(|d| &d.message).collect();
    assert!(checked.is_ok(), "{all:?}");
    (project, checked.program)
}

fn build(name: &str, options: &Options, link: &[String]) -> Result<PathBuf, Error> {
    build_of(shelf(), name, options, link)
}

fn build_of(
    (project, program): (Project, Program),
    name: &str,
    options: &Options,
    link: &[String],
) -> Result<PathBuf, Error> {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("whole_{name}"));
    std::fs::create_dir_all(&folder).expect("a folder");
    let file = folder.join("shelf.exe");
    let variable = if options.target.is_host() {
        "MOSAIC_LIBRARY".to_owned()
    } else {
        format!("MOSAIC_LIBRARY_{}", name.replace('-', "_").to_uppercase())
    };
    let given = std::env::var_os(variable).map(PathBuf::from);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let whole = Whole {
        options,
        component: None,
        fronts: &[Front::Hidden],
        library: given
            .as_deref()
            .map_or(Library::Source(&root), Library::File),
        extra: &[],
        link,
        links: &Links::default(),
        cache: &Path::new(env!("CARGO_TARGET_TMPDIR")).join("whole_cache"),
        program: &file,
    };
    whole::build(program, project.sources(), &whole)?;
    Ok(file)
}

/// Plays the script, on another machine if `runner` is one: what the program says, and its picture.
fn play(program: &Path, runner: &[&str]) -> (String, Pixmap) {
    let folder = program.parent().unwrap();
    std::fs::write(folder.join("script.txt"), SCRIPT).unwrap();
    let mut command = match runner {
        [] => Command::new(program),
        [first, rest @ ..] => {
            let mut command = Command::new(first);
            command.args(rest).arg(program);
            command
        }
    };
    command
        .current_dir(folder)
        .env("MOSAIC_SCRIPT", "script.txt")
        .env("MOSAIC_SIZE", "320x240@2");
    let done = command
        .output()
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
    let said = String::from_utf8_lossy(&done.stdout).replace("\r\n", "\n");
    let errors = String::from_utf8_lossy(&done.stderr);
    assert!(
        done.status.success(),
        "{command:?}: {}\n{said}\n{errors}",
        done.status
    );
    let picture = std::fs::read(folder.join("picture.png")).expect("the script writes a picture");
    (said, png::decode(&picture).expect("a picture"))
}

/// Works in the background with the real library: on threads of their own, while the window goes on.
#[test]
#[ignore = "builds the library with the windows, which takes minutes"]
fn works_run_beside_the_window() {
    for (name, options) in [
        ("works", Options::release(Target::host(), Optimize::Speed)),
        ("works_develop", Options::develop(Target::host())),
    ] {
        let program = checked("works.mos", include_str!("whole/works.mos"));
        let file = build_of(program, name, &options, &[]).expect("it is built");
        let folder = file.parent().expect("a folder");
        std::fs::write(folder.join("script.txt"), "click Start\nfinish\ntree\n").unwrap();
        for _ in 0..5 {
            let done = Command::new(&file)
                .current_dir(folder)
                .env("MOSAIC_SCRIPT", "script.txt")
                .env("MOSAIC_SIZE", "320x240@1")
                .output()
                .expect("it runs");
            let said = String::from_utf8_lossy(&done.stdout);
            let errors = String::from_utf8_lossy(&done.stderr);
            assert!(done.status.success(), "{}\n{said}\n{errors}", done.status);
            for wanted in ["from a work", "sum 499500", "sorted 1999", "shown 4950"] {
                assert!(said.contains(wanted), "{wanted}: {said}\n{errors}");
            }
        }
    }
}

/// Kernels with `impl gpu` give and stop the same on the graphics card, if there is one, and all but the one that stops are really computed there.
#[test]
#[ignore = "builds the library for the command line, which takes a minute"]
fn kernels_on_the_card() {
    for (name, options) in [
        ("card", Options::release(Target::host(), Optimize::Speed)),
        ("card_develop", Options::develop(Target::host())),
    ] {
        let program = checked("card.mos", include_str!("whole/card.mos"));
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("whole_{name}"));
        std::fs::create_dir_all(&folder).expect("a folder");
        let file = folder.join("card.exe");
        let whole = Whole {
            options: &options,
            component: None,
            fronts: &[Front::Line],
            library: Library::Source(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")),
            extra: &[],
            link: &[],
            links: &Links::default(),
            cache: &Path::new(env!("CARGO_TARGET_TMPDIR")).join("whole_cache"),
            program: &file,
        };
        whole::build(program.1, program.0.sources(), &whole).expect("it is built");
        for mode in ["processor", "card", "both", "auto"] {
            let done = Command::new(&file).env("MOSAIC_KERNELS", mode).output();
            let done = done.expect("it runs");
            // A command keeps its output for others, and `print` isn't for them.
            let errors = String::from_utf8_lossy(&done.stderr);
            let right = "284698 787110 16586 2330 -172243 247 222481 704358";
            assert!(errors.contains(right), "{name} {mode}: {errors}");
            let kept = "kept 45539 -414795 775865 -505157 176725 586104 true 228603";
            assert!(errors.contains(kept), "{name} {mode}: {errors}");
            assert!(
                errors.contains("int.divide_by_zero"),
                "{name} {mode}: {errors}"
            );
            if errors.contains("there is no card") {
                left_out("a graphics card for kernels");
            } else {
                let notes: Vec<_> = errors.matches("isn't done by the card").collect();
                let forced = usize::from(mode == "card" || mode == "both");
                assert_eq!(notes.len(), forced, "{name} {mode}: {errors}");
            }
        }
    }
}

/// Drivers ask to be told when the program ends, and may do so while they are being opened. Then they are told before us, so a program that ends in this
/// moment has to wait for them first. `slow_driver.c` is one that takes long and says when it goes wrong.
#[test]
#[cfg(target_os = "linux")]
fn a_program_ends_while_a_card_is_opened() {
    let options = Options::release(Target::host(), Optimize::Speed);
    let program = checked("ends.mos", include_str!("whole/ends.mos"));
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("whole_ends");
    std::fs::create_dir_all(&folder).expect("a folder");
    let file = folder.join("ends");
    let whole = Whole {
        options: &options,
        component: None,
        fronts: &[Front::Line],
        library: Library::Source(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")),
        extra: &[],
        link: &[],
        links: &Links::default(),
        cache: &Path::new(env!("CARGO_TARGET_TMPDIR")).join("whole_cache"),
        program: &file,
    };
    whole::build(program.1, program.0.sources(), &whole).expect("it is built");
    let driver = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/whole/slow_driver.c");
    let made = Command::new("cc")
        .args(["-shared", "-fPIC", "-O1", "-o"])
        .arg(folder.join("libvulkan.so.1"))
        .arg(driver)
        .status();
    assert!(made.expect("a compiler for C").success());
    for (end, is_well) in [("return", true), ("stop", false)] {
        // As many rounds as there are arguments. It depends on the computer how many take as long as opening a card is thought to.
        let mut rounds = 8;
        let (done, said) = loop {
            let done = Command::new(&file)
                .args(vec![end; rounds])
                .env("LD_LIBRARY_PATH", &folder)
                .env("MOSAIC_KERNELS", "auto")
                .output()
                .expect("it runs");
            let said = String::from_utf8_lossy(&done.stderr).into_owned();
            assert!(said.contains("worked true"), "{said}");
            if said.contains("driver: ") {
                break (done, said);
            }
            rounds *= 2;
            assert!(rounds < 10_000, "nobody wants the card");
        };
        let driver: Vec<_> = said.lines().filter(|l| l.starts_with("driver: ")).collect();
        let right = ["driver: opening", "driver: open", "driver: closed"];
        assert_eq!(driver, right, "{said}");
        assert_eq!(done.status.success(), is_well, "{said}");
    }
}

/// Every level makes another program, which does and shows the same.
#[test]
#[ignore = "builds the library with the windows, which takes minutes"]
fn all_levels() {
    let mut first = None;
    for optimize in [
        Optimize::Balanced,
        Optimize::Speed,
        Optimize::Size,
        Optimize::Memory,
    ] {
        let options = Options::release(Target::host(), optimize);
        let program = build(&format!("{optimize:?}"), &options, &[]).expect("it is built");
        let found = play(&program, &[]);
        assert!(
            found.0.contains("Persuasion") && found.0.contains("As they stand"),
            "{}",
            found.0
        );
        // The longest is the first one.
        let titles: Vec<_> = ["Ulysses", "Dune", "Emma", "Persuasion"]
            .iter()
            .map(|title| found.0.rfind(title).expect("it is shown"))
            .collect();
        assert!(titles.is_sorted(), "{}", found.0);
        let first = first.get_or_insert_with(|| found.clone());
        assert_eq!(found.0, first.0, "{optimize:?}");
        assert!(found.1 == first.1, "{optimize:?} paints something else");
    }
}

/// The parts of the program and of the core that are in a program, as the map of GNU ld lists them, such as `.text.mos_settle`.
#[cfg(target_os = "linux")]
fn parts(map: &str) -> Vec<String> {
    let start = map
        .find("Linker script and memory map")
        .expect("a map of GNU ld");
    let words: Vec<&str> = map[start..].split_whitespace().collect();
    // `.text.mos_settle 0x4b090 0x223 …/whole_cache/0dcb38d1.o`
    (words.windows(4))
        .filter(|part| {
            part[0].starts_with('.') && part[3].contains("whole_cache") && part[3].ends_with(".o")
        })
        .filter(|part| part[1].starts_with("0x") && !matches!(part[2], "0x0"))
        .map(|part| part[0].to_owned())
        .collect()
}

/// What nothing uses isn't in the program, and what never changes can't be changed.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "builds the library with the windows, which takes minutes"]
fn only_what_is_used() {
    let map = Path::new(env!("CARGO_TARGET_TMPDIR")).join("whole_map.txt");
    let options = Options::release(Target::host(), Optimize::Balanced);
    let link = [
        "-fuse-ld=bfd".to_owned(),
        format!("-Wl,-Map={}", map.display()),
    ];
    let program = build("map", &options, &link).expect("it is built");
    let bytes = std::fs::read(&program).unwrap();
    let has = |text: &str| {
        bytes
            .windows(text.len())
            .any(|part| part == text.as_bytes())
    };
    assert!(has("The longest first") && has("Ulysses"));
    assert!(!has("nobody sees this text") && !has("nobody reads this text"));

    let parts = parts(&std::fs::read_to_string(&map).unwrap());
    let names = |name: &str| {
        parts
            .iter()
            .filter(|part| part.contains(name))
            .collect::<Vec<_>>()
    };
    assert!(!names(".text.mos_settle").is_empty() && !names(".text.Books_show").is_empty());
    // JSON is only used by `never_called`, which nothing calls.
    for unused in [
        "Never",
        "never_called",
        "Lost",
        "json",
        "reader",
        "mos_test",
        "mos_guest",
        "mos_foreign_new",
    ] {
        assert!(
            names(unused).is_empty(),
            "{:?}: nothing uses it",
            names(unused)
        );
    }
    // What can be written of the program itself: a style has the number that the library knows it by.
    let written = |part: &&String| part.starts_with(".data.") && !part.starts_with(".data.rel.ro.");
    let written: Vec<&String> = parts.iter().filter(written).collect();
    let is_style = |name: &str| {
        let kinds = ["_box_", "_column_", "_row_", "_text_", "_icon_", "_outer_"];
        kinds.iter().any(|kind| name.contains(kind))
    };
    let of_core = [
        "chunk_size",
        "everywhere",
        "held",
        "maybe_most",
        "mos_turn",
        "nowhere",
        "ready",
    ];
    for part in written {
        let name = &part[".data.".len()..];
        assert!(
            is_style(name) || of_core.contains(&name),
            "{name} never changes"
        );
    }
    assert!(!names(".data.rel.ro.Books_kind").is_empty());
}

/// Programs for other systems, as far as this one can run them.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "builds the library with the windows for other systems, which takes many minutes"]
fn other_systems() {
    let here = build(
        "here",
        &Options::release(Target::host(), Optimize::Balanced),
        &[],
    )
    .expect("it is built");
    let expected = play(&here, &[]);
    for (name, runner) in [
        (
            "aarch64-linux",
            &["qemu-aarch64", "-L", "/usr/aarch64-linux-gnu"][..],
        ),
        ("x86_64-windows-gnu", &["wine"]),
        ("x86_64-linux-musl", &[]),
    ] {
        let has_runner = runner.first().is_none_or(|runner| {
            Command::new(runner)
                .arg("--version")
                .output()
                .is_ok_and(|done| done.status.success())
        });
        if !has_runner {
            left_out(format_args!("nothing here runs programs for {name}"));
            continue;
        }
        let target = Target::parse(name).expect("a target");
        let options = Options::release(target, Optimize::Balanced);
        let program = match build(name, &options, &[]) {
            Err(Error::Build(mosaic_c::driver::Error::NoCompiler { .. })) => {
                left_out(format_args!("there is no compiler for {name}"));
                continue;
            }
            built => built.expect("it is built"),
        };
        let found = play(&program, runner);
        assert_eq!(found.0, expected.0, "{name}");
        assert!(found.1 == expected.1, "{name} paints something else");
    }
}
