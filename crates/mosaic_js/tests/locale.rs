//! What a script gets of the tables of languages: only what its functions read, and nothing if there are none.

mod common;

use mosaic_base::Span;
use mosaic_check::Project;
use mosaic_ir::mono::mono;
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{FuncId, Optimize, Program, Test};
use mosaic_js::{Entry, Options, generate};

/// The finished script of a program with nothing but `async func main()`.
fn script(source: &str, languages: &[&str]) -> String {
    let project = Project::single("app.mos", source);
    let checked = mosaic_check::check(&project);
    if let Some(found) = checked.diagnostics.iter().find(|d| d.is_error()) {
        let shown = mosaic_base::render::text(project.sources(), found, false);
        panic!("{shown}");
    }
    let mut program = checked.program;
    program.languages = languages.iter().map(|tag| (*tag).into()).collect();
    let main = |program: &Program| -> FuncId {
        let mut all = program.funcs.iter_enumerated();
        let found = all.find(|(_, f)| f.name == "main");
        found.expect("a function `main`").0
    };
    // What a test uses is kept.
    program.tests.push(Test {
        name: "main".to_owned(),
        func: main(&program),
        services: Vec::new(),
        contexts: Vec::new(),
        span: Span::default(),
    });
    let program = mono(program).expect("a program that ends");
    let program = opt(program, &OptOptions::release(Optimize::Balanced));
    let entry = Entry::Functions(vec![(main(&program), "main".to_owned())]);
    let output = generate(&program, None, &Options::release(entry)).expect("a script");
    output.text("app.js").expect("a script").to_owned()
}

/// A program around some code, whose numbers can't be known before it runs.
fn with(code: &str) -> String {
    let main = format!(
        "async func main() {{\n  let n = \"12 34\".split(\" \").count\n  print({code})\n}}\n"
    );
    let imports = mosaic_check::imports_for(&main);
    main + &imports
}

#[test]
fn a_program_without_texts_for_people_has_nothing() {
    let source = with("\"$n\"");
    let small = script(&source, &[]);
    assert!(small.len() < 700, "{small}");
    assert_eq!(small, script(&source, &["de", "en", "ja"]));
}

#[test]
fn a_program_has_only_what_it_uses() {
    let numbers = script(&with("n.text()"), &["en"]);
    assert!(!numbers.contains("December") && !numbers.contains('€'));
    let dates = script(&with("Date(2026, 12, n).text()"), &["en", "de"]);
    assert!(dates.contains("December") && dates.contains("Dezember"));
    assert!(!dates.contains('€') && !dates.contains("km"));
    // Only the unit that it makes.
    let units = script(&with("n.unit(.kilometer)"), &["en"]);
    assert!(units.contains("# km") && !units.contains("# mi") && !units.contains("# kg"));
    let sizes = script(&with("(float(n) * 1mb).text()"), &["en"]);
    assert!(sizes.contains("# MB") && !sizes.contains("# km"));
}

/// Numbers for people.
#[test]
#[ignore = "it only prints numbers"]
fn sizes() {
    let all = "ar de en es fr hi it ja ko nl pl pt ru sv tr uk vi zh-Hans zh-Hant id";
    let all: Vec<&str> = all.split(' ').collect();
    for code in [
        "\"$n\"",
        "n.text()",
        "(float(n) * 1.5).money(\"EUR\")",
        "n.unit(.kilometer)",
        "Date(2026, 12, n).text()",
        "Date(2026, 12, n).text() + Time(n).text() + n.text()",
    ] {
        for languages in [&["en"][..], &["en", "de"], &all] {
            let text = script(&with(code), languages);
            let small = compressed(&text);
            println!(
                "{code} in {}: {} bytes, {small} compressed",
                languages.len(),
                text.len()
            );
        }
    }
}

/// The size of a text after compression with brotli.
fn compressed(text: &str) -> usize {
    let folder = common::folder("locale_sizes");
    std::fs::write(folder.join("app.js"), text).expect("a file");
    let script = "import{readFileSync}from'fs';import{brotliCompressSync}from'zlib';console.log(brotliCompressSync(readFileSync('app.js')).length)";
    std::fs::write(folder.join("run.mjs"), script).expect("a file");
    common::node(&folder, "run.mjs", &[])
        .trim()
        .parse()
        .expect("a number")
}
