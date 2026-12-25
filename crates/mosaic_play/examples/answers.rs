//! Prints programs with what `mosaic_tools` says about them on this machine, one in each line, with places in bytes.
//! `playground/test/answers.mjs` asks the WebAssembly module the same.
//!
//! ```text
//! cargo run --release -p mosaic_play --example answers -- [rounds] [seed] | node playground/test/answers.mjs
//! ```
//!
//! The programs are all of `examples/`, `std/` and the cases of the checker, each as it is, with the line breaks of Windows,
//! with tabs, and with characters that have other lengths in UTF-8 and UTF-16. Then come `rounds` programs with random mistakes.

use std::io::{BufWriter, Write};
use std::path::Path;
use std::{env, fs};

use mosaic_base::json::Json;
use mosaic_base::{SourceMap, Span, obj};
use mosaic_check::codes;
use mosaic_tools::fix::fix_in_memory;
use mosaic_tools::{View, Workspace};

type Files = Vec<(String, String)>;

/// Adds every file with this ending below a folder.
fn read(folder: &Path, ending: &str, out: &mut Vec<String>) {
    let entries = fs::read_dir(folder).expect("a folder of the repository");
    let mut paths: Vec<_> = entries.map(|e| e.expect("a file").path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            read(&path, ending, out);
        } else if path.extension().is_some_and(|e| e == ending) {
            let text = fs::read_to_string(&path).expect("a text");
            // Thousands of lines that are all alike.
            if text.len() < 200_000 {
                out.push(text);
            }
        }
    }
}

/// The same program in other forms, whose places are different.
fn forms(files: &Files) -> Vec<Files> {
    let with = |change: fn(&str) -> String| {
        let files = files.iter();
        files
            .map(|(path, text)| (path.clone(), change(text)))
            .collect()
    };
    vec![
        files.clone(),
        with(|text| text.replace('\n', "\r\n")),
        with(|text| text.replace("  ", "\t").replace(" = ", "\t=\t")),
        with(|text| {
            let lines = text.split_inclusive('\n').map(|line| {
                let at = line.len() - line.trim_start().len();
                format!("{}/* 😀é🇩🇪 */ {}", &line[..at], &line[at..])
            });
            format!("\u{feff}{}", lines.collect::<String>())
        }),
    ]
}

/// A small generator, so that the same programs come up every time.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = self.0.wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }
}

/// Puts something in, takes something out, or takes it from somewhere else.
fn with_mistakes(text: &str, random: &mut Random) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    for _ in 0..=random.below(3) {
        let at = random.below(chars.len() + 1);
        let end = (at + random.below(20)).min(chars.len());
        let from = random.below(chars.len() + 1);
        let piece: Vec<char> = chars[from..(from + random.below(20)).min(chars.len())].to_vec();
        match random.below(4) {
            0 => drop(chars.drain(at..end)),
            1 => drop(chars.splice(at..end, piece)),
            2 => drop(chars.splice(at..at, piece)),
            _ => {
                let one = [
                    '😀', 'é', '\r', '\t', '"', '{', '}', '(', ')', '.', '$', '\u{2028}',
                ];
                chars.insert(at, one[random.below(one.len())]);
            }
        }
    }
    chars.into_iter().collect()
}

fn place(sources: &SourceMap, span: Span) -> Json {
    let path = sources.file(span.file).path.as_str();
    obj! { "file" => path, "start" => span.start, "end" => span.end }
}

fn answers(files: &Files, likely: bool) -> Json {
    let mut workspace = Workspace::in_memory("app");
    let modules: Vec<(&str, &str)> = files.iter().map(|(p, t)| (&**p, &**t)).collect();
    workspace.set_modules(&modules);
    let sources = workspace.sources();
    let report = workspace.report(View {
        limit: usize::MAX,
        first: None,
    });
    let problems = report.problems.iter().map(|d| {
        let labels = d.labels.iter().map(|label| {
            let at = place(sources, label.span);
            obj! { "at" => at, "message" => label.message.as_str() }
        });
        let fixes = d.fixes.iter().map(|fix| {
            let edits = fix.edits.iter().map(|edit| {
                let at = place(sources, edit.span);
                obj! { "at" => at, "text" => edit.text.as_str() }
            });
            obj! { "title" => fix.title.as_str(), "edits" => Json::Arr(edits.collect()) }
        });
        obj! {
            "code" => d.code,
            "message" => d.message.as_str(),
            "at" => place(sources, d.span),
            "notes" => d.notes.clone(),
            "labels" => Json::Arr(labels.collect()),
            "fixes" => Json::Arr(fixes.collect()),
        }
    });
    let problems = Json::Arr(problems.collect());
    let fixed = fix_in_memory(&mut workspace, likely);
    let fixed = fixed.changed.iter().map(|changed| {
        obj! { "file" => changed.path.as_str(), "text" => &*changed.after }
    });
    let texts = files
        .iter()
        .map(|(path, text)| obj! { "path" => path.as_str(), "text" => text.as_str() });
    obj! {
        "files" => Json::Arr(texts.collect()),
        "problems" => problems,
        "likely" => likely,
        "fixed" => Json::Arr(fixed.collect()),
    }
}

fn main() {
    let mut args = env::args()
        .skip(1)
        .map(|n| n.parse::<u64>().expect("a number"));
    let (rounds, seed) = (args.next().unwrap_or(2000), args.next().unwrap_or(1));
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut texts = Vec::new();
    read(&root.join("examples"), "mos", &mut texts);
    read(&root.join("std"), "mos", &mut texts);
    let mut cases = Vec::new();
    read(
        &root.join("crates/mosaic_check/tests/cases"),
        "txt",
        &mut cases,
    );
    for file in &cases {
        for case in file.split("\n## ").skip(1) {
            let code = case.split_inclusive('\n').skip(1);
            texts.push(code.filter(|line| !line.starts_with(">>")).collect());
        }
    }
    let programs: Vec<Files> = texts
        .iter()
        .map(|text| {
            let files = codes::files(text).into_iter();
            let files = files.filter(|(path, _)| path.ends_with(".mos"));
            files
                .map(|(path, text)| (path.to_owned(), text.to_owned()))
                .collect()
        })
        .collect();
    let mut out = BufWriter::new(std::io::stdout().lock());
    let mut say = |answer: Json| writeln!(out, "{answer}").expect("somebody listens");
    for program in &programs {
        for (i, files) in forms(program).iter().enumerate() {
            say(answers(files, i % 2 == 1));
        }
    }
    for round in 0..rounds {
        let mut random = Random((seed + round) * 7919);
        let forms = forms(&programs[random.below(programs.len())]);
        let mut files = forms[random.below(forms.len())].clone();
        for (_, text) in &mut files {
            *text = with_mistakes(text, &mut random);
        }
        say(answers(&files, round % 2 == 1));
    }
}
