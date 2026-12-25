//! Numbers for people: `cargo test --release -p mosaic_js --test measure -- --ignored --nocapture`.

mod common;

use std::time::{Duration, Instant};

use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{FuncBody, Optimize, Program};
use mosaic_js::code::Facts;
use mosaic_js::{Entry, Options, generate};

fn compile(source: &str) -> (Project, Program) {
    let project = Project::single("app.mos", source);
    let checked = mosaic_check::check(&project);
    if let Some(found) = checked.diagnostics.iter().find(|found| found.is_error()) {
        let shown = mosaic_base::render::text(project.sources(), found, false);
        panic!("{shown}");
    }
    let keep = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    let program = mono_with(checked.program, &keep).expect("a program that ends");
    (project, program)
}

/// Exports all functions of the program's own file that aren't generic.
fn entry(project: &Project, program: &Program) -> Entry {
    let file = project.find("app.mos");
    let funcs = program.funcs.iter_enumerated().filter(|(_, f)| {
        Some(f.span.file) == file && f.captures == 0 && matches!(f.body, FuncBody::Expr(_))
    });
    let names = funcs.map(|(id, _)| (id, format!("f{}", id.0)));
    Entry::Functions(names.collect())
}

fn release(program: Program) -> Program {
    let passes = OptOptions {
        keep_unused: true,
        ..OptOptions::release(Optimize::Balanced)
    };
    opt(program, &passes)
}

/// The size of a text after compression with brotli.
fn compressed(name: &str, text: &str) -> usize {
    let folder = common::folder(&format!("measure_{name}"));
    std::fs::write(folder.join("app.js"), text).expect("a file");
    let script = "import{readFileSync}from'fs';import{brotliCompressSync}from'zlib';console.log(brotliCompressSync(readFileSync('app.js')).length)";
    std::fs::write(folder.join("run.mjs"), script).expect("a file");
    let printed = common::node(&folder, "run.mjs", &[]);
    printed.trim().parse().expect("a number")
}

#[test]
#[ignore = "it only prints numbers"]
fn sizes() {
    for (name, source) in [
        ("values", include_str!("golden/values.mos")),
        ("choices", include_str!("golden/choices.mos")),
        ("numbers", include_str!("golden/numbers.mos")),
        ("library", include_str!("programs/library.mos")),
    ] {
        let (project, program) = compile(source);
        let program = release(program);
        let options = Options::release(entry(&project, &program));
        let output = generate(&program, None, &options).expect("a script");
        let text = output.text("app.js").expect("a script");
        println!(
            "{name}: {} bytes of source, {} bytes, {} after compression",
            source.len(),
            text.len(),
            compressed(name, text)
        );
    }
}

/// How long this thread has worked, because others use the machine too. 0 where the system doesn't say.
fn cpu_time() -> Duration {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
    let nanos = text.split(' ').next().and_then(|n| n.parse().ok());
    Duration::from_nanos(nanos.unwrap_or(0))
}

/// How long it takes for a program of 50,000 lines.
#[test]
#[ignore = "it only prints numbers"]
fn speed() {
    let mut source = String::new();
    let mut count = 0;
    let parts = [
        include_str!("golden/values.mos"),
        include_str!("golden/choices.mos"),
        include_str!("golden/numbers.mos"),
        include_str!("programs/library.mos"),
    ];
    // Each copy gets names of its own.
    while count < 50_000 {
        for (i, part) in parts.iter().enumerate() {
            let mut own: Vec<&str> = Vec::new();
            for line in part.lines() {
                let mut words = line.split(|c: char| !c.is_alphanumeric() && c != '_');
                if matches!(words.next(), Some("func" | "enum" | "struct" | "type")) {
                    own.extend(words.next());
                }
            }
            for line in part.lines().filter(|line| !line.starts_with("//!")) {
                let mut rest = line;
                while let Some(start) = rest.find(|c: char| c.is_alphabetic() || c == '_') {
                    let end = rest[start..].find(|c: char| !c.is_alphanumeric() && c != '_');
                    let end = end.map_or(rest.len(), |end| start + end);
                    source += &rest[..end];
                    // Fields and arguments keep their names.
                    let is_part = rest[..start].ends_with('.') || rest[end..].starts_with(':');
                    if own.contains(&&rest[start..end]) && !is_part {
                        source += &format!("_{i}_{count}");
                    }
                    rest = &rest[end..];
                }
                source += rest;
                source.push('\n');
            }
        }
        count = source.lines().count();
    }
    let (project, program) = compile(&source);
    for is_dev in [true, false] {
        let program = if is_dev {
            program.clone()
        } else {
            release(program.clone())
        };
        let entry = entry(&project, &program);
        let options = if is_dev {
            Options::dev(entry)
        } else {
            Options::release(entry)
        };
        let sources = is_dev.then(|| project.sources());
        let start = Instant::now();
        let cpu = cpu_time();
        drop(Facts::of(&program, &options));
        let facts = cpu_time() - cpu;
        let output = generate(&program, sources, &options).expect("a script");
        let generated = cpu_time() - cpu - facts;
        let time = start.elapsed();
        println!(
            "{count} lines, {}: {generated:?} on the processor, {facts:?} of them for facts, {time:?} for both; {} functions, {} bytes",
            if is_dev { "dev" } else { "release" },
            program.funcs.len(),
            output.files[0].text.len()
        );
    }
}
