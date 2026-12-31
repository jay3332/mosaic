//! `test` blocks: each one prints the same and ends the same way as in the interpreter.

use std::any::Any;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime};
use mosaic_ir::mono::{self, MonoOptions};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};

use crate::native::{Ended, Native};
use crate::source::{Case, Source};
use crate::{difference, each, root};

/// What the interpreter says about each test.
fn expected(source: &Source) -> Result<Vec<(String, Ended)>, String> {
    let options = MonoOptions {
        tests: true,
        ..MonoOptions::app()
    };
    let program = mono::mono_with(source.program.clone(), &options);
    let program = program.map_err(|error| error.message.clone())?;
    let passes = OptOptions {
        level: OptLevel::Release,
        ..OptOptions::default()
    };
    let program = Rc::new(opt(program, &passes));
    let run = |test: usize| {
        let options = Options {
            step_limit: Some(20_000_000_000),
            ..Options::default()
        };
        let assets = source.assets.iter();
        let mut memory = Memory::default();
        memory.assets = assets
            .map(|(name, file)| ((*name).to_owned(), file.clone()))
            .collect();
        let platform = Box::new(memory);
        let mut runtime = Runtime::new(Rc::clone(&program), platform, options);
        let end = runtime.run_test(test);
        let platform: &mut dyn Any = runtime.platform();
        let memory: &mut Memory = platform.downcast_mut().expect("the one that was given");
        Ended {
            printed: memory
                .printed
                .iter()
                .map(|line| format!("{line}\n"))
                .collect(),
            stop: end
                .err()
                .map(|trap| format!("{}: {}", trap.code().name(), trap.message())),
            wrong: String::new(),
        }
    };
    let names = program.tests.iter().map(|test| test.name.to_string());
    Ok(names
        .enumerate()
        .map(|(at, name)| (name, run(at)))
        .collect())
}

fn compare(case: &Case, native: &Native) -> Result<(), String> {
    let source = case.read_tests()?;
    let expected = expected(&source)?;
    if expected.is_empty() {
        return Err("it has no tests".into());
    }
    // The slower one finds what is wrong with memory, and the faster one is what a compiler made of the same C with all that it can.
    for sanitize in [true, false] {
        let made = native.build_tests(&source, sanitize)?;
        let names: Vec<&String> = expected.iter().map(|(name, _)| name).collect();
        let found = made.tests()?;
        if found.iter().ne(names.iter().copied()) {
            return Err(format!("it has the tests {found:?} instead of {names:?}"));
        }
        let mut wrong = String::new();
        for (at, (name, wanted)) in expected.iter().enumerate() {
            let found = made.run_test(at)?;
            if found == *wanted {
                continue;
            }
            wrong += &format!("\n-- {name}, sanitize: {sanitize}\n");
            if found.printed != wanted.printed {
                wrong += &difference(&wanted.printed, &found.printed);
            }
            if found.stop != wanted.stop {
                wrong += &format!(
                    "it stops with {:?} instead of {:?}\n",
                    found.stop, wanted.stop
                );
            }
            wrong.extend(found.wrong.lines().take(40).flat_map(|line| [line, "\n"]));
        }
        if !wrong.is_empty() {
            return Err(wrong);
        }
        if std::env::var_os("KEEP").is_none() {
            made.remove();
        }
    }
    Ok(())
}

/// The scenarios of the executable model of the language.
#[test]
fn blocks_of_the_model() {
    let cases = Case::all(&root().join("spec/model/scenarios"));
    each(&cases, &compare);
}

/// Things in space: the same places, hits and pins, though another library paints them.
#[test]
fn blocks_with_scenes() {
    let folder = root().join("crates/mosaic_interp/tests/space");
    let mut cases = Case::all(&folder);
    // The first two compare themselves with pictures, and the last has no tests. `scenes` in `main.rs` compares all of their pixels.
    cases.retain(|case| !["chart", "landing", "themes"].contains(&case.name.as_str()));
    for case in &mut cases {
        if ["model", "preview", "product"].contains(&case.name.as_str()) {
            case.assets = vec![("chair.glb", root().join("crates/mosaic_3d/tests"))];
        }
    }
    each(&cases, &compare);
}

/// A file of the library as a program, which imports what the library knows by itself.
fn of_library(name: &str) -> PathBuf {
    let text = std::fs::read_to_string(root().join(format!("std/{name}.mos"))).expect("a file");
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("std");
    std::fs::create_dir_all(&folder).expect("a folder");
    let file = folder.join(name.replace('/', "_")).with_extension("mos");
    let imports = mosaic_check::imports_for(&text);
    std::fs::write(&file, format!("{text}\n{imports}")).expect("a file");
    file
}

/// The library, and what the interpreter has to say about it.
#[test]
fn blocks_of_the_library() {
    let of_std = ["ui/dates", "ui/pickers"];
    let mut cases: Vec<Case> = (of_std.iter())
        .map(|name| Case {
            name: format!("std_{}", name.replace('/', "_")),
            ..Case::new(&of_library(name))
        })
        .collect();
    let of_interpreter = root().join("crates/mosaic_interp/tests/library");
    cases.extend(Case::all(&of_interpreter));
    // It uses the file beside it by the name that a test of the interpreter gives that file.
    let user = cases.iter_mut().find(|case| case.name == "private_user");
    let user = user.expect("it is there");
    user.modules = vec![("private_members.mos", of_interpreter.join("private.mos"))];
    for name in [
        "afterwards",
        "blocks",
        "circles",
        "first",
        "focus",
        "gaps",
        "given",
        "going",
        "lazy",
        "loops",
        "owners",
        "pages",
        "parts",
        "settled",
        "until",
        "works",
    ] {
        // The interpreter has some with the same names.
        cases.push(Case {
            name: format!("native_{name}"),
            ..Case::new(&root().join(format!("crates/mosaic_c/tests/programs/{name}.mos")))
        });
    }
    // What the web is asked about the pointer, a press and the focus in a root view, and about themes on each other.
    for name in ["states", "themes"] {
        cases.push(Case::new(
            &root().join(format!("crates/mosaic_js/tests/programs/{name}.mos")),
        ));
    }
    cases.push(Case::new(&crate::joined::socket_rules_file()));
    cases.push(Case::new(&crate::media::media_rules_file()));
    each(&cases, &compare);
}

/// The examples that have tests.
#[test]
fn blocks_of_the_examples() {
    let mut cases = Case::all(&root().join("examples"));
    cases.retain(|case| {
        std::fs::read_to_string(&case.path).is_ok_and(|text| text.contains("\ntest \""))
    });
    // There is a small `chat` and an app with that name.
    cases.extend(
        Case::all(&root().join("examples/apps"))
            .into_iter()
            .map(|case| Case {
                name: format!("app_{}", case.name),
                ..case
            }),
    );
    each(&cases, &compare);
}

/// Any other program, or all in a folder, to look into something: `FILE=…`.
#[test]
#[ignore = "needs a file"]
fn blocks_of_a_file() {
    let file = std::env::var("FILE").expect("FILE is the path of a program");
    let path = std::path::Path::new(&file);
    let cases = if path.is_dir() {
        Case::all(path)
    } else {
        vec![Case::new(path)]
    };
    each(&cases, &compare);
}

/// The programs that were written again in Mosaic.
#[test]
#[ignore = "builds some hundred thousand lines of C"]
fn blocks_of_the_ports() {
    let mut cases = Case::all(&root().join("examples/ports"));
    // It is `compass` with a real server, and its tests are there.
    cases.retain(|case| case.name != "compass_online");
    each(&cases, &compare);
}
