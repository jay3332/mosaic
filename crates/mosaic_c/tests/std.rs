//! Every function of the library and the examples that can be called with plain values does the same in C as in the interpreter, for many arguments.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use common::interp::expected;
use common::parts::in_components;
use common::show::{Refined, Rng, random};
use common::{End, run, setting, ways};
use mosaic_base::{FileId, Idx, IndexVec};
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{
    Const, Expr, ExprKind, Func, FuncBody, FuncId, Local, Optimize, Program, Ty, effects,
};

/// Names what the test can't compare: what the stand-in for the library in C doesn't do right, and what fills the memory for most numbers.
fn is_left_out(name: &str) -> bool {
    let left_out = [
        "Color.",
        "oklch",
        "Theme.",
        "Base.tone",
        "palette",
        "string.cells",
        "int.padded",
        "string.pad_",
        "string.repeated",
        // The help of programs for the command line, whose columns are as wide as `cells` says.
        "help",
        "table",
        "Reader.this",
        "other_cases",
        // The two stand-ins for a system are in different time zones.
        "zone_",
        // This asks what time it is.
        "day_after",
        // What is in a file of a model. `model.mos` of `mosaic_interp` tries it, in C as well.
        "about_model",
    ];
    left_out.iter().any(|start| name.starts_with(start))
}

/// The languages of every program here.
const LANGUAGES: &[&str] = &[
    "en", "de", "fr", "pl", "pt-PT", "ru", "ar", "fa", "hi", "ja", "zh-Hant", "my",
];

/// Arguments that functions about languages are made for. Any other text says little about them.
const KNOWN: &[(&str, &[&str])] = &[
    (
        "tag",
        &[
            "en",
            "en-GB",
            "en-IN",
            "de",
            "de-AT",
            "de-CH",
            "fr-CA",
            "pl",
            "pt-PT",
            "ru",
            "ar-EG",
            "ar-MA",
            "fa",
            "hi",
            "ja",
            "zh-Hant-HK",
            "my",
            "en-US-u-hc-h23",
            "de-u-fw-sun",
            "es-MX",
            "no language",
        ],
    ),
    (
        "number",
        &[
            "0",
            "1",
            "2",
            "5",
            "11",
            "21",
            "1234.5",
            "-1234567.891",
            "0.07",
            "999999",
            "123456789012",
            "Infinity",
        ],
    ),
    ("part", &["0", "0.5", "1", "-0.123", "12.3456"]),
    (
        "address",
        &[
            "https://Ada:x@Files.dev:8080/a/../my notes?page=2&tag=a+b#top",
            "http://0x7f.1/%41?q=%zz&=&a",
            "http://[1:0:0:4::8]:80",
            "http://[::ffff:1.2.3.4]/\\a",
            "file:///C:/notes.txt",
            "mailto:ada@files.dev?subject=Hi there",
            "notes://%C3%A4/..",
            "http://ä.dev/ä?ä#ä",
            "https://a b/",
            "https://a:99999",
            "/notes",
        ],
    ),
    (
        "currency",
        &["EUR", "USD", "JPY", "KWD", "CHF", "INR", "XXX"],
    ),
    (
        "unit",
        &["km", "kg", "h", "MB", "celsius", "km/h", "no unit"],
    ),
    (
        "text",
        &[
            "1,234.5", "1.234,5", "1 234,5", "-12", "١٢٣", "12a", "", "(3.5)",
        ],
    ),
];

/// An argument for a parameter of a function about languages.
fn argument(rng: &mut Rng, program: &Program, refined: &Refined, l: &Local) -> Option<Expr> {
    let pick = |rng: &mut Rng, name: &str| {
        let known = KNOWN.iter().find(|(known, _)| *known == name)?.1;
        Some(ExprKind::Const(Const::Str((*rng.pick(known)).into())))
    };
    let kind = match program.types.get(l.ty) {
        Ty::Str => pick(rng, l.name.as_str()),
        Ty::Struct(id, _) if program.structs[*id].name == "Locale" => {
            let ty = program.structs[*id].fields[0].ty;
            pick(rng, "tag").map(|tag| ExprKind::Struct(vec![Expr::new(tag, ty, l.span)]))
        }
        _ => None,
    };
    match kind {
        Some(kind) => Some(Expr::new(kind, l.ty, l.span)),
        None => random(rng, program, refined, l.ty, 0),
    }
}

/// Whether a function gets a locale.
fn is_about_languages(program: &Program, f: &Func) -> bool {
    f.locals.iter().take(f.params as usize).any(|l| {
        l.name == "tag"
            || matches!(program.types.get(l.ty), Ty::Struct(id, _) if program.structs[*id].name == "Locale")
    })
}

/// Which functions to compare.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Which {
    All,
    Of(FileId),
    /// Those that [`functions_of_tests`] made. A program can't call the others with any text, such as one that opens the file with this name.
    TestsOf(FileId),
    /// Those of a file that only measures texts of one letter.
    Measured(FileId),
    AboutLanguages,
    /// What depends on the language in a program with translations, which says its languages itself.
    Translated,
}

/// Compares pure functions of a project. `None` when the project has mistakes.
fn compare(project: &Project, which: Which, many: usize) -> Result<usize, String> {
    let checked = mosaic_check::check(project);
    if !checked.is_ok() {
        return Err(checked
            .diagnostics
            .iter()
            .map(|d| format!("{}: {}\n", d.code, d.message))
            .collect());
    }
    let mut program = checked.program;
    if which != Which::Translated {
        program.languages = LANGUAGES.iter().map(|tag| (*tag).into()).collect();
    }
    let program = mono_with(
        program,
        &MonoOptions {
            keep_all: true,
            ..MonoOptions::default()
        },
    )
    .expect("no endless types");
    let mut program = opt(
        program,
        &OptOptions {
            keep_unused: true,
            ..OptOptions::release(Optimize::Balanced)
        },
    );
    let summaries = effects::analyze(&program);
    // The stand-in for the library in C only knows a few colours, and one letter.
    let unlike: &[&str] = match which {
        Which::Measured(_) => &["oklch"],
        _ => &["oklch", "text_size"],
    };
    let in_components = in_components(&program, unlike);
    let is_plain = |id: FuncId, f: &Func| {
        !f.is_async
            && f.owner.is_none()
            && f.captures == 0
            && !f.inout_self
            && f.needs.is_empty()
            && summaries.func(id).is_pure()
            && !in_components[id.index()]
            && !matches!(f.body, FuncBody::None | FuncBody::Extern(..))
    };
    let only = std::env::var("MOSAIC_ONLY").unwrap_or_default();
    let funcs: Vec<FuncId> = program
        .funcs
        .iter_enumerated()
        .filter(|(id, f)| {
            is_plain(*id, f)
                && match which {
                    Which::All => true,
                    Which::Of(file) | Which::Measured(file) => f.span.file == file,
                    Which::TestsOf(file) => {
                        let number = f.name.as_str().strip_prefix("test_").unwrap_or("-");
                        f.span.file == file && number.bytes().all(|c| c.is_ascii_digit())
                    }
                    Which::AboutLanguages | Which::Translated => is_about_languages(&program, f),
                }
                && !is_left_out(f.name.as_str())
                && f.name.as_str().contains(&only)
                && !matches!(program.types.get(f.ret), Ty::Func { .. } | Ty::Never)
        })
        .map(|(id, _)| id)
        .collect();
    let mut rng = Rng(setting("MOSAIC_SEED", 1) as u64);
    let refined = Refined::new(&Rc::new(program.clone()), &mut rng);
    let mut cases = Vec::new();
    let mut names = Vec::new();
    for func in funcs {
        let f = program.funcs[func].clone();
        let count = if f.params == 0 { 1 } else { many };
        for _ in 0..count {
            let args: Option<Vec<Expr>> = f.locals.raw[..f.params as usize]
                .iter()
                .map(|l| {
                    if is_about_languages(&program, &f) {
                        argument(&mut rng, &program, &refined, l)
                    } else {
                        random(&mut rng, &program, &refined, l.ty, 0)
                    }
                })
                .collect();
            let Some(args) = args else { break };
            let body = Expr::new(ExprKind::Call(func, Vec::new(), args), f.ret, f.span);
            let case = Func {
                name: format!("case{}", cases.len()).as_str().into(),
                params: 0,
                locals: IndexVec::new(),
                defaults: Vec::new(),
                body: FuncBody::Expr(body),
                ..f.clone()
            };
            cases.push(program.funcs.push(case));
            names.push(f.name.to_string());
        }
    }
    let program = Rc::new(program);
    // What takes too long isn't compared.
    let finished: Vec<_> = expected(&program, &cases)
        .into_iter()
        .zip(cases.iter().zip(&names))
        .filter_map(|(right, (case, name))| Some((right?, *case, name)))
        .collect();
    let cases: Vec<FuncId> = finished.iter().map(|f| f.1).collect();
    let functions: BTreeSet<&String> = finished.iter().map(|f| f.2).collect();
    println!(
        "{} calls of {} functions, {} of them stop",
        cases.len(),
        functions.len(),
        finished
            .iter()
            .filter(|f| matches!(f.0.end, End::Stop { .. }))
            .count()
    );
    if cases.is_empty() {
        return Ok(0);
    }
    for way in ways(2) {
        let ran = run(&program, project.sources(), &cases, &way)
            .unwrap_or_else(|error| panic!("{}: {error}", way.name));
        let mut wrong: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for (ran, (right, case, name)) in ran.into_iter().zip(&finished) {
            let ran = ran.comparable();
            // The program has less memory than the interpreter, and an argument can ask for a text of any length.
            if matches!(&ran.end, End::Stop { code, .. } if code == "program.out_of_memory") {
                continue;
            }
            if ran != *right {
                let FuncBody::Expr(body) = &program.funcs[*case].body else {
                    continue;
                };
                wrong.entry(name).or_default().push(format!(
                    "{}\n  gives {ran:?}\n  not   {right:?}",
                    mosaic_ir::print::expr(&program, None, &program.funcs[*case].locals, body)
                ));
            }
        }
        let text: Vec<String> = wrong
            .iter()
            .map(|(name, all)| format!("{name}: {} wrong, for example {}", all.len(), all[0]))
            .collect();
        assert!(
            text.is_empty(),
            "{}: {} functions are wrong\n{}",
            way.name,
            text.len(),
            text.join("\n")
        );
    }
    Ok(functions.len())
}

/// Another module with types that are called like those of `of_std.mos`, but are something else.
const SAME_NAMES: &str = r#"import std.json
type Row = int where self >= -4 && self <= 92
struct Even { row: Row, more: List<Row>, name: string }
func other_row(n: int) -> string = match json.decode<Row>("$n") { case ok(x) => "${x + 1}", case error(e) => e.message }
func other_even(row: int, more: List<int>, name: string) -> string {
  let text = "{\"row\": $row, \"more\": ${json.encode(more)}, \"name\": ${json.encode(name)}}"
  return match json.decode<Even>(text) { case ok(x) => json.encode([x]), case error(e) => "${e.path}: ${e.message}" }
}
"#;

#[test]
fn functions_of_the_library() {
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/of_std.mos"))
        .expect("the file");
    project.add_file(app, "main.mos", source.as_str());
    project.add_file(app, "same_names.mos", SAME_NAMES);
    let count = compare(&project, Which::All, setting("MOSAIC_CASES", 12))
        .unwrap_or_else(|errors| panic!("{errors}"));
    assert!(
        count > 400 || std::env::var_os("MOSAIC_ONLY").is_some(),
        "only {count} functions"
    );
}

fn functions_of_tests(source: &str) -> String {
    let mut functions = String::new();
    for line in source.lines() {
        if line.starts_with("test \"") {
            functions += &format!("func test_{}() {{\n", functions.len());
        } else if let Some(what) = line.trim_start().strip_prefix("expect ") {
            functions += &format!("if !({what}) {{ panic(\"not as expected\") }}\n");
        } else {
            functions += &format!("{line}\n");
        }
    }
    functions
}

/// Files whose path is computed.
#[test]
fn computed_paths() {
    let source = include_str!("../../mosaic_interp/tests/library/files/main.mos");
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let file = project.add_file(app, "main.mos", functions_of_tests(source));
    for path in include_str!("../../mosaic_interp/tests/library/files/files.txt").lines() {
        project.add_asset(app, path, path);
    }
    let count = compare(&project, Which::TestsOf(file), setting("MOSAIC_CASES", 12))
        .unwrap_or_else(|errors| panic!("{errors}"));
    assert_eq!(count, source.matches("\ntest \"").count());
}

/// Operators that types declare, whose functions have a sign as their name.
#[test]
fn signs() {
    let source = include_str!("../../mosaic_interp/tests/library/signs.mos");
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let file = project.add_file(app, "main.mos", functions_of_tests(source));
    let count = compare(&project, Which::TestsOf(file), setting("MOSAIC_CASES", 12))
        .unwrap_or_else(|errors| panic!("{errors}"));
    assert_eq!(count, source.matches("\ntest \"").count());
}

/// The tests of pictures, fonts and paths, made into functions. That they stop nowhere is the test in `mosaic_interp`.
#[test]
fn drawing() {
    let source = include_str!("../../mosaic_interp/tests/library/drawing.mos");
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let file = project.add_file(app, "main.mos", functions_of_tests(source));
    let count = compare(&project, Which::Of(file), setting("MOSAIC_CASES", 12))
        .unwrap_or_else(|errors| panic!("{errors}"));
    assert!(count >= source.matches("\ntest \"").count(), "{count}");
}

/// `Font.measure` gets its arguments right, and gives back what the library says.
#[test]
fn sizes_of_texts() {
    const SIZES: &str = r#"
func sizes() -> List<TextSize> {
  var all: List<TextSize> = []
  let widths: List<px?> = [none, 5px, 8px, 20.5px, 100px, 1000px]
  for count in 0..30 {
    for width in widths {
      for most in [0, 1, 3] { all.push(Font(size: 16px, line: 16px).measure("a".repeated(count), width: width, max_lines: most)) }
    }
  }
  return all
}
func height(count: int) -> px = Font(size: 16px, line: 16px).measure("a".repeated(count.clamp(0, 9)), width: 16px).height
import std.style.{TextSize}
"#;
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let file = project.add_file(app, "main.mos", SIZES);
    let only_one_letter = Which::Measured(file);
    let count = compare(&project, only_one_letter, 12).unwrap_or_else(|errors| panic!("{errors}"));
    assert!(count >= 2, "{count}");
}

/// The last use of a value is in a test behind others, and what comes when that test fails has to know whether the value is still there. Only
/// the optimizer writes such code: a call that it hasn't dissolved doesn't use up the list.
#[test]
fn values_that_a_later_test_uses_up() {
    const SOURCE: &str = r#"
func by_a_guard(word: string, n: int) -> string {
  let all = ["f".repeated(n.clamp(0, 9))].concat(["g"])
  let kept = [(n, word)]
  let got = match word {
    case "" => []
    case "apple" | _ if all.fold(false, (_, x) => x.count > 5) => kept
    case _ => kept
  }
  return "${got.count}"
}
func by_a_condition(word: string, n: int) -> string {
  let all = ["f".repeated(n.clamp(0, 9))].concat(["g"])
  if word != "apple", n > -9999, all.fold(true, (yes, x) => yes && x.count < 5) { return "all" }
  return "none"
}
"#;
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let file = project.add_file(app, "main.mos", SOURCE);
    let count = compare(&project, Which::Of(file), setting("MOSAIC_CASES", 40))
        .unwrap_or_else(|errors| panic!("{errors}"));
    assert!(count >= 2, "{count}");
}

/// Files that are read when the program is compiled, with everything in a text that a string of the made code could stumble over.
#[test]
fn files_of_the_package() {
    const ODD: &str = "\0\"'`\\ $x ${y} %s ??/ </script> <!-- \r\n\t\u{2028}\u{2029}\u{feff}\u{7f}\u{85} é 👋🏽\nend";
    let source = "
/// Texts as they stand in files, which can have everything in them.
func whole() -> string = asset.text(\"texts/odd.txt\")
func lines() -> List<string> = asset.text(\"texts/odd.txt\").lines()
func empty() -> string = asset.text(\"texts/empty.txt\")
func names() -> List<string> = asset.names(\"texts\")
const both = asset.names(\"texts\").map(name => name + asset.text(\"texts/odd.txt\"))
func joined() -> string = both.join(\", \")
const every = asset.bytes(\"files/every.dat\")
func many() -> Bytes = every
func some() -> List<int> = every.filter(byte => byte % 50 == 7).map(byte => int.from(byte) ?? 0)
func few() -> Bytes = asset.bytes(\"files/few.dat\")
func none() -> Bytes = asset.bytes(\"texts/empty.txt\")
func changed() -> Bytes {
  var bytes = every
  bytes[0] = 9
  bytes.push(every[1])
  return bytes
}
func longer() -> Bytes = asset.bytes(\"files/every.dat\").concat(asset.bytes(\"files/few.dat\"))
func word() -> string? = string.from_bytes(asset.bytes(\"texts/odd.txt\"))
func line(at: int) -> string? = asset.text(\"long.txt\").lines().get(at)
import std.binary.{Bytes}
";
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let file = project.add_file(app, "main.mos", source);
    project.add_asset(app, "texts/odd.txt", ODD);
    project.add_asset(app, "texts/empty.txt", "");
    project.add_asset(app, "texts/more/last.txt", "");
    let every: Vec<u8> = (0..=255).chain([0, 1]).collect();
    project.add_asset(app, "files/every.dat", every);
    project.add_asset(app, "files/few.dat", [0, 255, 7]);
    // The longest that there can be.
    project.add_asset(app, "long.txt", "12 é 👋\n".repeat(90_909));
    let count = compare(&project, Which::Of(file), setting("MOSAIC_CASES", 12))
        .unwrap_or_else(|errors| panic!("{errors}"));
    assert!(count >= 6, "{count}");
}

/// Values out of JSON and TOML that the checker has read, beside those that the program reads itself.
#[test]
fn values_in_files() {
    macro_rules! file {
        ($name:literal) => {
            include_str!(concat!(
                "../../mosaic_interp/tests/library/contents/",
                $name
            ))
        };
    }
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let file = project.add_file(app, "main.mos", file!("main.mos"));
    project.add_asset(app, "articles.json", file!("articles.json"));
    project.add_asset(app, "settings.toml", file!("settings.toml"));
    project.add_asset(app, "shelf.toml", file!("shelf.toml"));
    let count = compare(&project, Which::Of(file), setting("MOSAIC_CASES", 12))
        .unwrap_or_else(|errors| panic!("{errors}"));
    assert!(count >= 14, "{count}");
}

/// Folders of texts.
#[test]
fn texts_in_folders() {
    let source = include_str!("../../mosaic_interp/tests/library/texts/main.mos");
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let file = project.add_file(app, "main.mos", functions_of_tests(source));
    let files = include_str!("../../mosaic_interp/tests/library/texts/files.txt");
    for file in files.split("// file: ").skip(1) {
        let (path, text) = file.split_once('\n').expect("a path");
        project.add_asset(app, path, text);
    }
    let count = compare(&project, Which::TestsOf(file), setting("MOSAIC_CASES", 12))
        .unwrap_or_else(|errors| panic!("{errors}"));
    assert_eq!(count, source.matches("\ntest \"").count());
}

/// The interpreter has whole tables, and the C program what is packed for it.
#[test]
fn texts_in_many_languages() {
    let mut project = Project::new();
    let app = project.add_package("app", "");
    project.add_file(app, "main.mos", "");
    let count =
        compare(&project, Which::AboutLanguages, 100).unwrap_or_else(|errors| panic!("{errors}"));
    assert!(
        count > 30 || std::env::var_os("MOSAIC_ONLY").is_some(),
        "only {count} functions"
    );
}

/// The checker puts the translations into the program, as code that chooses between them.
#[test]
fn translations() {
    macro_rules! file {
        ($name:literal) => {
            include_str!(concat!("../../mosaic_interp/tests/library/words/", $name))
        };
    }
    let mut project = Project::new();
    let app = project.add_package("app", "");
    project.add_file(app, "main.mos", file!("main.mos"));
    for (tag, text) in [
        ("en", file!("languages/en.toml")),
        ("en-GB", file!("languages/en-GB.toml")),
        ("de", file!("languages/de.toml")),
        ("de-AT", file!("languages/de-AT.toml")),
        ("ru", file!("languages/ru.toml")),
    ] {
        project.add_translations(app, tag, &format!("languages/{tag}.toml"), text);
    }
    let count =
        compare(&project, Which::Translated, 100).unwrap_or_else(|errors| panic!("{errors}"));
    assert!(
        count > 40 || std::env::var_os("MOSAIC_ONLY").is_some(),
        "only {count} functions"
    );
}

#[test]
fn functions_of_the_examples() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .expect("examples")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "mos"))
        .collect();
    paths.sort();
    for path in paths {
        let source = std::fs::read_to_string(&path).expect("a file");
        let mut project = Project::new();
        let app = project.add_package("app", "");
        let file = project.add_file(app, "main.mos", source.as_str());
        match compare(&project, Which::Of(file), 4 * setting("MOSAIC_CASES", 12)) {
            Ok(count) => println!("{}: {count} functions", path.display()),
            Err(errors) => println!("{} has mistakes: {errors}", path.display()),
        }
    }
}
