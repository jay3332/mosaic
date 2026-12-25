//! The `test` blocks of the standard library and of the examples.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use mosaic_check::{Project, load};
use mosaic_interp::tools::{TestOptions, run_tests};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};

/// Runs all tests of a project, as they are and optimized. Gives how many there are, and what is wrong.
fn run(name: &str, project: &Project) -> (usize, String) {
    let mut wrong = String::new();
    let checked = mosaic_check::check(project);
    for diagnostic in checked.diagnostics.iter().filter(|d| d.is_error()) {
        wrong += &mosaic_base::render::text(project.sources(), diagnostic, false);
    }
    if !wrong.is_empty() {
        return (0, format!("== {name}\n{wrong}"));
    }
    let options = MonoOptions {
        tests: true,
        ..MonoOptions::app()
    };
    let program = match mono_with(checked.program, &options) {
        Ok(program) => program,
        Err(error) => return (0, format!("== {name}\n{}\n", error.message)),
    };
    let count = program.tests.len();
    if count == 0 {
        return (0, wrong);
    }
    for level in [OptLevel::None, OptLevel::Release] {
        let options = OptOptions {
            level,
            ..OptOptions::default()
        };
        let program = opt(program.clone(), &options);
        let options = TestOptions {
            // For machines that do a lot at once. Most tests take a few milliseconds.
            time_limit: std::time::Duration::from_secs(120),
            step_limit: Some(500_000_000),
            ..TestOptions::default()
        };
        let report = run_tests(&program, project.sources(), &options, &mut |_| {});
        assert_eq!(report.results.len(), count);
        if report.failed() > 0 {
            let _ = writeln!(wrong, "== {name}, {level:?}\n{}", report.to_text());
        }
    }
    (count, wrong)
}

/// Every `.mos` file in `folder` that is a program, and every package.
fn programs(folder: &Path, found: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(folder).expect("the folder can be read");
    for entry in entries {
        let path = entry.expect("the entry can be read").path();
        if path.join("mosaic.toml").exists() || path.extension().is_some_and(|e| e == "mos") {
            found.push(path);
        } else if path.is_dir() {
            programs(&path, found);
        }
    }
}

#[test]
fn library() {
    let (count, wrong) = run("std", &Project::new());
    assert!(wrong.is_empty(), "\n{wrong}");
    assert!(count >= 7, "only {count} tests");
}

/// `EXAMPLE=board` runs those whose path has this in it, and `EXAMPLES=folder` the programs of another folder.
#[test]
fn examples() {
    let mut paths = Vec::new();
    let other = std::env::var_os("EXAMPLES").map(PathBuf::from);
    let is_other = other.is_some();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    programs(&other.unwrap_or(folder), &mut paths);
    paths.sort();
    let only = std::env::var("EXAMPLE").unwrap_or_default();
    paths.retain(|path| path.to_string_lossy().contains(&only));
    let (mut all, mut count) = (String::new(), 0);
    for path in paths {
        let (tests, wrong) = run(&path.to_string_lossy(), &load(&path).project);
        count += tests;
        all += &wrong;
    }
    assert!(all.is_empty(), "\n{all}");
    assert!(
        count > 60 || is_other || !only.is_empty(),
        "only {count} tests"
    );
}
