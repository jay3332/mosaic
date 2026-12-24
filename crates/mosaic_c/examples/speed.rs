//! How long a large program takes: `speed [lines] [folder]` makes modules of random code until there are so many lines, and measures each step. With
//! a folder, the C files of a build for development are written there.

use std::time::Instant;

use mosaic_base::FileId;
use mosaic_c::{Options, Target};
use mosaic_check::{Checked, Project};
use mosaic_fuzz::make::{self, Settings};
use mosaic_ir::{Optimize, mono, opt};

/// Checks a program of these modules.
fn whole(sources: &[String]) -> (Project, Vec<FileId>, Checked) {
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let add = |(i, source): (usize, &String)| {
        project.add_file(app, &format!("m{i}.mos"), source.as_str())
    };
    let modules = sources.iter().enumerate().map(add).collect();
    let checked = mosaic_check::check(&project);
    (project, modules, checked)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let wanted: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(50_000);
    let folder = args.next();
    let mut settings = Settings::default();
    (
        settings.allowed.counting,
        settings.allowed.services,
        settings.allowed.tasks,
    ) = (false, false, false);
    let (mut lines, mut sources, mut seed) = (0, Vec::new(), 1);
    while lines < wanted {
        let source = make::pure(seed, settings).source();
        if whole(std::slice::from_ref(&source)).2.is_ok() {
            lines += source.lines().count();
            sources.push(source);
        }
        seed += 1;
    }
    let mut last = Instant::now();
    let mut step = |name: &str| {
        println!(
            "{name:>12} {:7.1} ms",
            last.elapsed().as_secs_f64() * 1000.0
        );
        last = Instant::now();
    };
    println!("{lines} lines in {} modules", sources.len());
    step("");
    let (project, modules, checked) = whole(&sources);
    assert!(checked.is_ok(), "{:?}", checked.diagnostics.first());
    step("check");
    let general = mono::mono_with(
        checked.program,
        &mono::MonoOptions {
            keep_all: true,
            ..Default::default()
        },
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    step("specialize");
    for is_release in [false, true] {
        let options = if is_release {
            opt::OptOptions::release(Optimize::Balanced)
        } else {
            opt::OptOptions::default()
        };
        let program = general.clone();
        step("(copy)");
        let program = opt::opt(
            program,
            &opt::OptOptions {
                keep_unused: true,
                ..options
            },
        );
        step("optimize");
        let mut options = if is_release {
            Options::release(Target::host(), Optimize::Balanced)
        } else {
            Options::develop(Target::host())
        };
        options.exports = program
            .funcs
            .iter_enumerated()
            .filter(|(_, f)| modules.contains(&f.span.file) && f.captures == 0 && f.owner.is_none())
            .map(|(id, _)| id)
            .collect();
        step("(roots)");
        let output = mosaic_c::generate(&program, project.sources(), &options);
        step(if is_release {
            "C, release"
        } else {
            "C, develop"
        });
        let size: usize = output.files.iter().map(|f| f.text.len()).sum();
        let count: usize = output.files.iter().map(|f| f.text.lines().count()).sum();
        println!(
            "{} files with {count} lines, {} kB, {} problems",
            output.files.len(),
            size / 1000,
            output.problems.len()
        );
        if let (Some(folder), false) = (&folder, is_release) {
            std::fs::create_dir_all(folder).expect("a folder");
            for file in &output.files {
                std::fs::write(std::path::Path::new(folder).join(&file.name), &file.text)
                    .expect("can be written");
            }
        }
    }
}
