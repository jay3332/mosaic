//! Programs in several languages: every place shows what the files with translations say, compared with the tables of
//! [`mosaic_locale`].

use std::rc::Rc;

use mosaic_check::{Checked, Project};
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Session, Setup};
use mosaic_interp::{Options, Runtime, Value};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_ir::{FuncId, Program};
use mosaic_locale::data;

/// A project with files for some languages.
fn project(source: &str, languages: &[(&str, &str)]) -> Project {
    let mut project = Project::new();
    let package = project.add_package("example", "example/");
    project.add_file(package, "main.mos", source);
    for (tag, text) in languages {
        project.add_translations(package, tag, &format!("languages/{tag}.toml"), *text);
    }
    project
}

fn check(project: &Project) -> Checked {
    let checked = mosaic_check::check(project);
    if let Some(found) = checked.diagnostics.iter().find(|d| d.is_error()) {
        let shown = mosaic_base::render::text(project.sources(), found, false);
        panic!("{shown}");
    }
    checked
}

/// Runs functions of a program as they are, and optimized.
struct Runs {
    program: Rc<Program>,
    runtime: Runtime,
}

fn runs(checked: Checked) -> impl Iterator<Item = Runs> {
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(checked.program, &options).expect("a program that ends");
    let levels = [OptLevel::None, OptLevel::Release];
    levels.into_iter().map(move |level| {
        let options = OptOptions {
            level,
            keep_unused: true,
            ..OptOptions::default()
        };
        let program = Rc::new(opt(program.clone(), &options));
        let platform = Box::new(Memory::default());
        let runtime = Runtime::new(program.clone(), platform, Options::default());
        Runs { program, runtime }
    })
}

impl Runs {
    /// The function that gets the locale as its last argument.
    fn find(&self, name: &str, params: u32) -> FuncId {
        let mut funcs = self.program.funcs.iter_enumerated();
        let found = funcs.find(|(_, f)| f.name == name && f.params == params + 1);
        found.expect("a function with a locale").0
    }

    fn text(&mut self, func: FuncId, args: &[Value], tag: &str) -> String {
        let locale = Value::Struct(vec![Value::Str(tag.into())].into());
        let mut args: Vec<Value> = args.iter().cloned().chain([locale]).collect();
        match self.runtime.call(func, &mut args) {
            Ok(Value::Str(text)) => text.as_str().to_owned(),
            Ok(_) => panic!("it gives a text"),
            Err(trap) => panic!("{trap}"),
        }
    }
}

const NUMBERS: &str = r#"
export func whole(n: int) -> Words = "$n files"
export func large(n: int64) -> Words = "$n files"
export func small(n: int8) -> Words = "$n files"
export func unsigned(n: uint64) -> Words = "$n files"
export func grouped(n: int) -> Words = "${n.text()} files"
export func zero(x: float) -> Words = "${x.text(digits: 0)} files"
export func one(x: float) -> Words = "${x.text(digits: 1)} files"
export func two(x: float) -> Words = "${x.fixed(2)} files"
export func three(x: float) -> Words = "${x.text(digits: 3)} files"
export func short(x: float) -> Words = "${x.compact()} files"
export func short_whole(n: int64) -> Words = "${n.compact()} files"
// Only what something calls gets a locale.
export func all() -> List<Words> = [
  whole(1), large(1), small(1), unsigned(1), grouped(1), zero(1), one(1), two(1), three(1), short(1), short_whole(1),
]
import std.locale.{Words}
"#;

/// Each language has a text for each of its forms, which begins with the name of the form.
#[test]
fn all_languages_have_their_forms() {
    let holes = [
        "$n",
        "${n.text()}",
        "${x.text(digits: 0)}",
        "${x.text(digits: 1)}",
        "${x.fixed(2)}",
        "${x.text(digits: 3)}",
        "${x.compact()}",
        "${n.compact()}",
    ];
    let tags: Vec<&str> = data::languages().collect();
    let files: Vec<(&str, String)> = tags
        .iter()
        .map(|tag| {
            let locale = mosaic_locale::Locale::new(data::table(tag).expect("a table"), tag);
            let mut text = String::new();
            for hole in holes {
                let forms = locale.forms().map(|form| {
                    let name = form.name();
                    format!("{name} = \"{tag} {name} {hole}\"")
                });
                let forms: Vec<String> = forms.collect();
                text += &format!("\"{hole} files\" = {{ {} }}\n", forms.join(", "));
            }
            (*tag, text)
        })
        .collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(tag, text)| (*tag, &**text)).collect();
    let project = project(NUMBERS, &files);
    let checked = check(&project);

    let whole = [
        0,
        1,
        2,
        3,
        4,
        5,
        6,
        7,
        8,
        9,
        10,
        11,
        12,
        13,
        14,
        15,
        19,
        20,
        21,
        22,
        23,
        25,
        31,
        41,
        71,
        72,
        81,
        91,
        99,
        100,
        101,
        102,
        103,
        104,
        111,
        112,
        113,
        119,
        121,
        122,
        200,
        201,
        211,
        1000,
        1001,
        999_949,
        999_950,
        1_000_000,
        1_000_001,
        1_500_000,
        2_000_000,
        11_000_000,
        2_147_483_647,
    ];
    let points = [
        0.0,
        0.1,
        0.5,
        0.04,
        0.05,
        0.96,
        0.9949,
        0.995,
        1.0,
        1.04,
        1.1,
        1.2,
        1.5,
        2.0,
        2.1,
        2.25,
        3.3,
        5.0,
        9.94,
        9.96,
        10.0,
        11.5,
        21.1,
        21.0,
        100.01,
        101.0,
        112.3,
        999.4,
        999.6,
        1000.0,
        1049.0,
        1050.0,
        1200.0,
        9_949.0,
        9_951.0,
        10_499.0,
        999_499.0,
        999_500.0,
        1_000_000.0,
        1_200_000.0,
        21_000_000.0,
        1e9,
        1e12,
        3e14,
        1e15,
    ];
    for mut runs in runs(checked) {
        let mut wrong = Vec::new();
        for tag in &tags {
            let locale = mosaic_locale::Locale::new(data::table(tag).expect("a table"), tag);
            let mut expect = |runs: &mut Runs, name: &str, value: Value, number: &str| {
                let func = runs.find(name, 1);
                let shown = runs.text(func, &[value], tag);
                let form = match name.starts_with("short") {
                    true => locale.form_compact(number),
                    false => locale.form(number),
                };
                let begin = format!("{tag} {} ", form.name());
                if !shown.starts_with(&begin) {
                    wrong.push(format!("{name}({number}) is {shown:?}, not {begin:?}"));
                }
            };
            for n in whole.iter().flat_map(|n: &i64| [*n, -n]) {
                let text = n.to_string();
                expect(&mut runs, "large", Value::Int(n), &text);
                expect(&mut runs, "short_whole", Value::Int(n), &text);
                if i32::try_from(n).is_ok() {
                    expect(&mut runs, "whole", Value::Int(n), &text);
                    expect(&mut runs, "grouped", Value::Int(n), &text);
                }
                if i8::try_from(n).is_ok() {
                    expect(&mut runs, "small", Value::Int(n), &text);
                }
                if let Ok(n) = u64::try_from(n) {
                    expect(&mut runs, "unsigned", Value::UInt64(n), &text);
                }
            }
            for x in points.iter().flat_map(|x| [*x, -x]) {
                for (name, digits) in [("zero", 0), ("one", 1), ("two", 2), ("three", 3)] {
                    let text = mosaic_locale::fixed(x, digits);
                    expect(&mut runs, name, Value::Float(x), &text);
                }
                let text = mosaic_locale::decimal(x, 3);
                expect(&mut runs, "short", Value::Float(x), &text);
            }
        }
        let count = wrong.len();
        wrong.truncate(60);
        assert!(count == 0, "{count} are wrong:\n{}", wrong.join("\n"));
    }
}

/// A program with everything that a translation can do, and its tests in several languages.
#[test]
fn everything_that_a_translation_can_do() {
    let project = project(
        include_str!("library/words/main.mos"),
        &[
            ("en", include_str!("library/words/languages/en.toml")),
            ("en-GB", include_str!("library/words/languages/en-GB.toml")),
            ("de", include_str!("library/words/languages/de.toml")),
            ("de-AT", include_str!("library/words/languages/de-AT.toml")),
            ("ru", include_str!("library/words/languages/ru.toml")),
        ],
    );
    let checked = check(&project);
    let options = MonoOptions {
        tests: true,
        ..MonoOptions::app()
    };
    let program = mono_with(checked.program, &options).expect("a program that ends");
    let is_own = |test: &mosaic_ir::Test| !project.is_std(test.span.file);
    for level in [OptLevel::None, OptLevel::Release] {
        let options = OptOptions {
            level,
            keep_unused: true,
            ..OptOptions::default()
        };
        let program = Rc::new(opt(program.clone(), &options));
        let mut count = 0;
        let mut wrong = Vec::new();
        for (i, test) in program.tests.iter().enumerate().filter(|(_, t)| is_own(t)) {
            count += 1;
            let platform = Box::new(Memory::default());
            let mut runtime = Runtime::new(program.clone(), platform, Options::default());
            if let Err(trap) = runtime.run_test(i) {
                let at = trap.span().map(|span| project.sources().locate(span));
                wrong.push(format!(
                    "{:?}: {}: {trap}",
                    test.name,
                    at.unwrap_or_default()
                ));
            }
        }
        assert_eq!(count, 11);
        assert!(wrong.is_empty(), "{level:?}:\n{}", wrong.join("\n"));
    }
}

/// A window runs in the direction of the language that is shown in it, whatever that of the system is. A program without a language that
/// is written from the right doesn't keep what is only for those.
#[test]
fn windows_run_in_the_direction_of_their_language() {
    let source = r#"
export component Main {
  if direction is .right_to_left { "from the right" } else { "from the left" }
}
"#;
    let arabic = r#""from the right" = "من اليمين"
"from the left" = "من اليسار"
"#;
    // What it shows for somebody with a language, and whether its layout is mirrored.
    let shown = |languages: &[(&str, &str)], wanted: &str, level: OptLevel| {
        let options = MonoOptions {
            keep_all: true,
            ..MonoOptions::default()
        };
        let program = check(&project(source, languages)).program;
        let program = mono_with(program, &options).expect("a program that ends");
        let options = OptOptions {
            level,
            keep_unused: true,
            ..OptOptions::default()
        };
        let program = Rc::new(opt(program, &options));
        if level == OptLevel::Release {
            let is_kept = mosaic_ir::print::program(&program).contains("from the right");
            assert_eq!(is_kept, !languages.is_empty());
        }
        let mut platform = Memory::default();
        platform.language = wanted.to_owned();
        let setup = Setup {
            component: Some("Main".into()),
            ..Setup::default()
        };
        let session = Session::start(program, Box::new(platform), setup, Options::default());
        let mut session = session.expect("a program that starts");
        let is_mirrored = session.scene().is_rtl();
        let tree = session.tree();
        let words = ["from the right", "from the left", "من اليمين", "من اليسار"];
        let found = words.into_iter().find(|words| tree.contains(words));
        (found.unwrap_or_else(|| panic!("{tree}")), is_mirrored)
    };
    for level in [OptLevel::None, OptLevel::Dev, OptLevel::Release] {
        let shown = |languages: &[(&str, &str)], wanted| shown(languages, wanted, level);
        let left = ("from the left", false);
        for wanted in ["en", "de", "ar-EG", "he"] {
            assert_eq!(shown(&[], wanted), left, "{wanted}");
        }
        let both = [("ar", arabic)];
        assert_eq!(shown(&both, "ar-EG"), ("من اليمين", true));
        for wanted in ["en", "de", "he"] {
            assert_eq!(shown(&both, wanted), left, "{wanted}");
        }
    }
}
