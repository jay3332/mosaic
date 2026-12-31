//! What a program gets of the tables of languages: only what its functions read, and nothing if there are none. That the texts are right
//! is compared by `std.rs`.

use mosaic_base::Span;
use mosaic_c::{Options, Target};
use mosaic_check::Project;
use mosaic_ir::mono::mono;
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{FuncId, Optimize, Program, Test};

/// The C of a finished program that prints one text, whose numbers can't be known before it runs.
fn made(text: &str, languages: &[&str]) -> String {
    let mut source = format!(
        "async func main() {{\n  let n = \"12 34\".split(\" \").count\n  print({text})\n}}\n"
    );
    source += &mosaic_check::imports_for(&source);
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
    let target = Target::parse("x86_64-linux-gnu").expect("a target");
    let mut options = Options::release(target, Optimize::Balanced);
    options.exports = vec![main(&program)];
    let output = mosaic_c::generate(&program, project.sources(), &options);
    assert!(output.problems.is_empty(), "{:?}", output.problems);
    output.files.iter().map(|file| file.text.as_str()).collect()
}

#[test]
fn a_program_without_texts_for_people_has_nothing() {
    let none = made("\"$n\"", &[]);
    assert!(!none.contains("usual en"), "{none}");
    assert_eq!(none, made("\"$n\"", &["de", "en", "ja"]));
}

#[test]
fn a_program_has_only_what_it_uses() {
    let numbers = made("n.text()", &["en"]);
    assert!(numbers.contains("mos_number_text(") && numbers.contains("=en\\n"));
    assert!(!numbers.contains("December"));
    let dates = made("Date(2026, 12, n).text()", &["en", "de"]);
    assert!(dates.contains("December") && dates.contains("Dezember"));
    assert!(!dates.contains("km"));
    let units = made("n.unit(.kilometer)", &["en"]);
    assert!(units.contains("# km") && !units.contains("# mi") && !units.contains("# kg"));
}

/// Tables that no compiler takes between quotes.
#[test]
fn a_program_can_have_all_languages() {
    let all: Vec<&str> = mosaic_locale::data::languages().collect();
    let text = made("Date(2026, 12, n).text()", &all);
    assert!(text.contains("uint8_t text["));
}

#[test]
fn a_component_can_ask_for_the_locale_of_the_system() {
    let source = "component Shown {\n  consume locale\n  Text(locale.tag)\n}\napp Main {\n  window Main { Shown() }\n}\n";
    let project = Project::single("app.mos", source);
    let checked = mosaic_check::check(&project);
    assert!(checked.is_ok(), "{:?}", checked.diagnostics);
    let target = Target::parse("x86_64-linux-gnu").expect("a target");
    let options = Options::release(target, Optimize::Balanced);
    let output = mosaic_c::whole::translate(checked.program, project.sources(), &options, None);
    let output = output.expect("a program");
    let text: String = output.files.iter().map(|file| file.text.as_str()).collect();
    assert!(text.contains("{mos_locale_here(MOS_STR("), "{text}");
}
