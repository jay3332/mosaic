//! How long a large program takes: `speed [lines] [folder]` makes modules of random code until there are so many lines, and measures each step. With
//! a folder, the C files of a build for development are written there.

use std::time::Instant;

use mosaic_base::FileId;
use mosaic_c::{Options, Target};
use mosaic_check::{Checked, Project};
use mosaic_fuzz::make::{self, Settings};
use mosaic_ir::{Optimize, mono, opt};

/// The time that all threads worked, in milliseconds, where the system says it: other programs don't make that longer.
fn worked() -> Option<f64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let ticks = stat.rsplit(')').next()?.split_whitespace().skip(11).take(2);
    Some(ticks.filter_map(|n| n.parse::<f64>().ok()).sum::<f64>() * 10.0)
}

/// Checks a program of these modules. Each is a package, because their extensions would meet in one.
fn whole(sources: &[String]) -> (Project, Vec<FileId>, Checked) {
    let mut project = Project::new();
    let modules = sources.iter().enumerate().map(|(i, source)| {
        let package = project.add_package(&format!("p{i}"), "");
        project.add_file(package, "main.mos", source.as_str())
    });
    let modules = modules.collect();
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
        lines += source.lines().count();
        sources.push(source);
        seed += 1;
    }
    // A few have a mistake.
    let (_, modules, checked) = whole(&sources);
    let wrong: Vec<FileId> = checked.diagnostics.iter().map(|d| d.span.file).collect();
    let mut is_right = modules.iter().map(|module| !wrong.contains(module));
    sources.retain(|_| is_right.next() == Some(true));
    let lines: usize = sources.iter().map(|s| s.lines().count()).sum();
    let mut last = (Instant::now(), worked());
    let mut step = |name: &str| {
        let time = last.0.elapsed().as_secs_f64() * 1000.0;
        print!("{name:>12} {time:7.1} ms");
        if let (Some(now), Some(before)) = (worked(), last.1) {
            print!(", {:5.0} ms of work", now - before);
        }
        println!();
        last = (Instant::now(), worked());
    };
    println!("{lines} lines in {} modules", sources.len());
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
                stay: &mosaic_c::STAY,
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
