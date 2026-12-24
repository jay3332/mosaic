//! Measures the lexer, the parser and the formatter on the standard library, repeated to about a million lines:
//! `cargo run --release -p mosaic_syntax --example bench -- [lines]`.

use std::path::Path;
use std::time::{Duration, Instant};

use mosaic_base::FileId;

/// The time this thread has had a processor, so that other programs don't count. Only Linux tells it without
/// further dependencies; elsewhere it is the time that passes.
fn now(start: Instant) -> Duration {
    std::fs::read_to_string("/proc/thread-self/schedstat")
        .ok()
        .and_then(|text| text.split(' ').next()?.parse().ok())
        .map_or_else(|| start.elapsed(), Duration::from_nanos)
}

/// The shortest of several runs, which is the one that was disturbed least.
fn best(mut run: impl FnMut()) -> Duration {
    let start = Instant::now();
    let mut best = Duration::MAX;
    for _ in 0..7 {
        let before = now(start);
        run();
        best = best.min(now(start) - before);
    }
    best
}

fn collect(folder: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "mos") {
            out.push(std::fs::read_to_string(path).unwrap());
        }
    }
}

fn main() {
    let wanted: usize = std::env::args()
        .nth(1)
        .map_or(1_000_000, |n| n.parse().expect("the number of lines"));
    let mut files = Vec::new();
    collect(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std"),
        &mut files,
    );
    // `//!` belongs at the top of a file.
    let library = files.join("\n").replace("//!", "// ");
    let lines = library.lines().count();
    let repeats = wanted.div_ceil(lines);
    let one_file = vec![library.as_str(); repeats].join("\n");
    let total = (one_file.lines().count() as f64, one_file.len() as f64);

    let report = |name: &str, (lines, bytes): (f64, f64), time: Duration| {
        let seconds = time.as_secs_f64();
        println!(
            "{name:<28} {:7.1} ms  {:6.2} M lines/s  {:6.0} MB/s",
            seconds * 1e3,
            lines / seconds / 1e6,
            bytes / seconds / 1e6
        );
    };
    println!(
        "{} lines, {:.1} MB, the standard library ({lines} lines) {repeats} times",
        total.0,
        total.1 / 1e6
    );
    let lex = best(|| {
        std::hint::black_box(mosaic_syntax::lex(FileId(0), &one_file));
    });
    report("lex, one file", total, lex);
    let parse = best(|| {
        let parsed = mosaic_syntax::parse(FileId(0), &one_file);
        assert!(parsed.diagnostics.is_empty());
        // Letting go of the tree is not part of parsing.
        std::mem::forget(parsed);
    });
    report("lex and parse, one file", total, parse);
    // As it is in practice: many files, where the memory of one is used again for the next.
    let sizes = files.iter().fold((0.0, 0.0), |(l, b), f| {
        (l + f.lines().count() as f64, b + f.len() as f64)
    });
    let times = repeats as f64;
    let many = best(|| {
        for _ in 0..repeats {
            for (i, file) in files.iter().enumerate() {
                std::hint::black_box(mosaic_syntax::parse(FileId(i as u32), file));
            }
        }
    });
    report(
        "lex, parse and drop, files",
        (sizes.0 * times, sizes.1 * times),
        many,
    );
    let parsed = mosaic_syntax::parse(FileId(0), &one_file);
    let format = best(|| {
        std::hint::black_box(mosaic_syntax::format_parsed(&one_file, &parsed));
    });
    report("format, one parsed file", total, format);
    // Everything that happens when a file is saved. The icons are long lines without much in them.
    for (name, icons) in [
        ("lex, parse and format, files", true),
        ("the same without the icons", false),
    ] {
        let files = files
            .iter()
            .filter(|f| icons || !f.contains("extend IconData {"));
        let (mut lines, mut bytes) = (0, 0);
        let time = best(|| {
            (lines, bytes) = (0, 0);
            for _ in 0..repeats {
                for file in files.clone() {
                    std::hint::black_box(mosaic_syntax::format(file)).unwrap();
                    lines += file.lines().count();
                    bytes += file.len();
                }
            }
        });
        report(name, (lines as f64, bytes as f64), time);
    }
}
