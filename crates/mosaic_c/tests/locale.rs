//! What a program gets of the tables of languages: only what its functions read, and nothing if there are none. That the texts are right
//! is compared by `std.rs`.

use mosaic_base::Span;
use mosaic_c::code::Fun;
use mosaic_c::code::value::Val;
use mosaic_c::{Cx, Host, Options, Target};
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{CellId, Expr, ExprKind, FuncBody, FuncId, Optimize, Program, Test};

/// The C of a finished program that prints one text, whose numbers can't be known before it runs.
fn made(text: &str, languages: &[&str]) -> String {
    let source = format!(
        "async func main() {{\n  let n = \"12 34\".split(\" \").count\n  print({text})\n}}\n"
    );
    let project = Project::single("app.mos", source);
    let checked = mosaic_check::check(&project);
    if let Some(found) = checked.diagnostics.iter().find(|_| !checked.is_ok()) {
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

/// Reads any cell as the fact `locale`.
struct Here;

impl Host for Here {
    fn expr<'p>(&self, fun: &mut Fun<'_, 'p>, e: &'p Expr) -> Option<Val> {
        matches!(e.kind, ExprKind::Cell(_)).then(|| fun.locale_here(e.ty))
    }
}

#[test]
fn the_host_can_ask_for_the_locale_of_the_system() {
    let source = "func here(locale: Locale) -> Locale = locale\n";
    let project = Project::single("app.mos", source);
    let checked = mosaic_check::check(&project);
    assert!(checked.is_ok(), "{:?}", checked.diagnostics);
    let keep = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let mut program = mono_with(checked.program, &keep).expect("a program that ends");
    let here = {
        let mut funcs = program.funcs.iter_enumerated();
        funcs
            .find(|(_, f)| f.name == "here")
            .expect("it is there")
            .0
    };
    let FuncBody::Expr(body) = &mut program.funcs[here].body else {
        panic!("it has a body");
    };
    body.kind = ExprKind::Cell(CellId(0));
    let target = Target::parse("x86_64-linux-gnu").expect("a target");
    let mut options = Options::release(target, Optimize::Balanced);
    options.exports = vec![here];
    let roots = |_: &Cx| (vec![here], Vec::new());
    let output = mosaic_c::generate_with(&program, project.sources(), &options, &Here, roots);
    assert!(output.problems.is_empty(), "{:?}", output.problems);
    let text: String = output.files.iter().map(|file| file.text.as_str()).collect();
    assert!(text.contains("{mos_locale_here(MOS_STR("), "{text}");
}
