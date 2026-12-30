//! Every pure function of the standard library and of the examples, with many inputs, in Node and in the interpreter.

mod common;

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::LazyLock;

use common::interp::{Random, is_data, show};
use common::module::{Texts, add_call, from_env, module};
use common::run::{End, run};
use mosaic_base::{BitSet, Idx, Span};
use mosaic_check::Project;
use mosaic_interp::platform::Memory;
use mosaic_interp::{Code, Runtime};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{FuncBody, FuncId, Program, ServiceId, TokenId, TyId};
use mosaic_js::Options;
use mosaic_js::code::{Facts, Gen};
use mosaic_js::js::tree::Expr as E;

use common::values::Writer;

/// Compiles a project, or says what is wrong with it.
fn compile(project: &Project) -> Result<Program, String> {
    let checked = mosaic_check::check(project);
    if let Some(found) = checked.diagnostics.iter().find(|d| d.is_error()) {
        return Err(mosaic_base::render::text(project.sources(), found, false));
    }
    let options = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    mono_with(checked.program, &options).map_err(|e| format!("{e:?}"))
}

/// Tests made into functions, as a program without tests leaves them out.
fn functions_of_tests(source: &str) -> String {
    let mut changed = String::new();
    let mut count = 0;
    let mut lines = source.lines().peekable();
    while let Some(line) = lines.next() {
        if line.starts_with("test \"") {
            changed += &format!("func test_{count}() {{");
            count += 1;
        } else if let Some(what) = line.trim_start().strip_prefix("expect ") {
            let mut what = what.to_owned();
            let goes_on = |line: &&str| {
                ["&&", "||", "== ", "!= "]
                    .iter()
                    .any(|op| line.trim_start().starts_with(op))
            };
            while let Some(more) = lines.next_if(goes_on) {
                what = format!("{what}\n{more}");
            }
            changed += &format!("if !({what}) {{ panic(\"not as expected\") }}");
        } else {
            changed += line;
        }
        changed.push('\n');
    }
    changed
}

/// Functions that make something as big as an argument says.
const MAKES_BIG: &[&str] = &[
    "repeated",
    "pad_start",
    "pad_end",
    "padded",
    "filled",
    "range",
    "table",
    // How many signs a mark has left is as long as the text at most.
    "flat",
];

/// Whether both say that a text is no JSON, which every browser does in its own words.
fn is_no_json(call: &str, found: &End, wanted: &End) -> bool {
    let is_error = |end: &End| matches!(end, End::Value(text) if text.starts_with(".1("));
    let words = |end: &End| matches!(end, End::Value(text) if text.contains(":unexpected '") || text.contains(":the text ends too early"));
    call.starts_with("decode") && is_error(found) && is_error(wanted) && words(wanted)
}

/// Whether a function goes through all letters that have another case. Which ones do is up to the version of Unicode, and
/// every browser has its own.
fn is_about_all_cases(call: &str) -> bool {
    call.starts_with("other_cases(") || call.starts_with("Reader.this(")
}

/// The functions that ask for something of a theme, a service or the size of a text, themselves or through others. Those belong to views, and
/// need a page: `runtime/tests/ruler.page.js` compares sizes with texts.
fn of_views(program: &Program) -> BitSet {
    #[derive(Default)]
    struct Uses {
        funcs: Vec<FuncId>,
        needs_page: bool,
    }
    impl Visitor for Uses {
        fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
            self.funcs.push(*id);
        }
        fn token_id(&mut self, _: &TokenId) {
            self.needs_page = true;
        }
        fn service_id(&mut self, _: &ServiceId) {
            self.needs_page = true;
        }
    }
    let uses = program.funcs.iter().map(|func| {
        let mut uses = Uses {
            needs_page: matches!(&func.body, FuncBody::Intrinsic(name) if name == "text_size"),
            ..Uses::default()
        };
        read::walk_func(&mut uses, func);
        uses
    });
    let uses: Vec<Uses> = uses.collect();
    let mut found = BitSet::new();
    loop {
        let before = found.len();
        for (i, uses) in uses.iter().enumerate() {
            if uses.needs_page || uses.funcs.iter().any(|f| found.contains(f.index())) {
                found.insert(i);
            }
        }
        if found.len() == before {
            return found;
        }
    }
}

/// How often each function is there, by its name and place: a generic one is there once for each of its types.
type Instances = HashMap<(String, u32), usize>;

/// Those of a program that has only the library, which `the_library` compares. Its functions have the same numbers in every program, and so the same
/// inputs, so nobody else has to do it again.
static LIBRARY: LazyLock<Instances> = LazyLock::new(|| instances(&only_the_library()));

fn only_the_library() -> Program {
    compile(&Project::single("library.mos", String::new())).expect("an empty program")
}

/// Compares all functions of a program that can be called with constants, but for those of the library alone.
fn check(name: &str, project: &Project) {
    let original = compile(project).unwrap_or_else(|e| panic!("{e}"));
    compare(name, &original, &LIBRARY, 40, (0, 1));
}

/// Compares the functions of the library, one of so many parts of them.
fn the_library(part: u32, of: u32) {
    let name = format!("library_{part}");
    let program = only_the_library();
    compare(&name, &program, &HashMap::new(), 100, (part, of));
}

fn instances(program: &Program) -> Instances {
    let mut all = HashMap::new();
    for f in &program.funcs {
        *all.entry((f.name.to_string(), f.span.start)).or_default() += 1;
    }
    all
}

/// Calls each function with so many inputs, or one part of all functions. Leaves out what is there as often in `known`, which other tests are about.
fn compare(name: &str, original: &Program, known: &Instances, inputs: u64, part: (u32, u32)) {
    let mut own = instances(original);
    own.retain(|which, count| known.get(which) != Some(count));
    for is_dev in [true, false] {
        let options = if is_dev {
            Options::dev(Default::default())
        } else {
            Options::release(Default::default())
        };
        let passes = OptOptions {
            level: if is_dev {
                OptLevel::Dev
            } else {
                OptLevel::Release
            },
            keep_unused: true,
            ..Default::default()
        };
        let mut program = opt(original.clone(), &passes);
        let mode = if is_dev { "dev" } else { "release" };
        let mut calls: Vec<(FuncId, String, FuncId)> = Vec::new();
        let count = from_env("INPUTS", inputs);
        let mut functions = 0;
        let of_views = of_views(&program);
        for id in program.funcs.indices().collect::<Vec<_>>() {
            let f = &program.funcs[id];
            let params: Vec<_> = f
                .locals
                .iter()
                .take(f.params as usize)
                .map(|l| l.ty)
                .collect();
            // Those that aren't pure belong to services, and these ask what time it is, and in which place.
            let is_there = match &f.body {
                _ if f.name.as_str() == "day_after" || f.name.as_str().starts_with("zone_") => {
                    false
                }
                // Pages can't show things in space yet, so nothing reads a model there.
                FuncBody::Intrinsic(name) if name.as_str() == "about_model" => false,
                FuncBody::Expr(_) | FuncBody::Kernel(_) => true,
                // A page finds a file at another address than a program on a device, on purpose.
                FuncBody::Intrinsic(name) if name.as_str() == "asset_address" => false,
                FuncBody::Intrinsic(name) => mosaic_ir::intrinsics::info(name.as_str()).pure,
                FuncBody::Extern(..) | FuncBody::None => false,
            };
            let is_plain = is_there
                && !of_views.contains(id.index())
                && !f.is_async
                && f.owner.is_none()
                && f.captures == 0;
            let has_data = params
                .iter()
                .chain([&f.ret])
                .all(|ty| is_data(&program, *ty));
            let is_own = own.contains_key(&(f.name.to_string(), f.span.start));
            if !is_plain || !has_data || !is_own || id.0 % part.1 != part.0 {
                continue;
            }
            functions += 1;
            let name = f.name.as_str().to_owned();
            let is_big = MAKES_BIG.iter().any(|n| name.contains(n));
            let count = if params.is_empty() { 1 } else { count };
            for n in 0..count {
                let mut random = Random {
                    program: &program,
                    state: u64::from(id.0) * 1000 + n,
                    has_big: !is_big && n % 2 == 1,
                };
                let args: Vec<_> = params.iter().map(|ty| random.value(*ty, 0)).collect();
                let shown = format!(
                    "{name}({})",
                    args.iter().map(brief).collect::<Vec<_>>().join(", ")
                );
                let call = add_call(&mut program, id, args, "call");
                calls.push((call, shown, id));
            }
        }
        let program = Rc::new(program);
        let folder = common::folder(&format!("library_{name}_{mode}"));
        let limits = mosaic_interp::Options {
            step_limit: Some(2_000_000),
            ..Default::default()
        };
        let mut runtime = Runtime::new(Rc::clone(&program), Box::new(Memory::default()), limits);
        let mut wanted = Vec::new();
        for (call, shown, id) in &calls {
            printed(&mut runtime);
            let end = match runtime.call(*call, &mut []) {
                Ok(value) => End::Value(show(&program, program.funcs[*call].ret, &value) + ";"),
                Err(trap) if matches!(trap.code(), Code::Interrupted | Code::Unsupported) => {
                    continue;
                }
                Err(trap) => End::Stop(trap.code().name().to_owned(), trap.span()),
            };
            wanted.push((*call, shown, *id, end, printed(&mut runtime)));
        }
        let mut wrong = Vec::new();
        let (mut values, mut stops, mut skipped) = (0, 0, Vec::new());
        // For each function, how many calls there were, and those that were too deep for the browser alone.
        let mut calls: HashMap<FuncId, (usize, Vec<String>)> = HashMap::new();
        for (i, some) in wanted.chunks(4000).enumerate() {
            let facts = Facts::of(&program, &options);
            let mut g = Gen::new(&facts, &options);
            let mut runs = Vec::new();
            let mut there = Vec::new();
            let vars: Vec<_> = some.iter().map(|w| g.func_var(w.0)).collect();
            let mut writer = Writer {
                program: &program,
                vars: &mut g.script.vars,
                done: Vec::new(),
                items: Vec::new(),
            };
            for (w, var) in some.iter().zip(vars) {
                let mut texts = Texts::new(&mut writer);
                let call = E::call(var.into(), vec![], Span::default());
                texts.add(&mut writer, program.funcs[w.0].ret, call);
                runs.push(texts.finish());
                there.push(w);
            }
            let items = std::mem::take(&mut writer.items);
            let text = match module(g, items, runs, &options) {
                Ok(text) => text,
                Err(missing) => {
                    skipped.push(missing);
                    continue;
                }
            };
            let file = format!("m{i}");
            let found = run(&folder, &[(file.clone(), text)]);
            for ((_, shown, id, wanted, prints), found) in there.iter().zip(&found[&file]) {
                let of_func = calls.entry(*id).or_default();
                of_func.0 += 1;
                if matches!(&found.end, End::Stop(message, _) if message.starts_with("program.too_deep: "))
                    && !matches!(wanted, End::Stop(code, _) if code == "program.too_deep")
                {
                    of_func
                        .1
                        .push(format!("{shown}\n  too deep, and wanted {wanted:?}"));
                    continue;
                }
                let is_same = found.printed == *prints
                    && match (&found.end, wanted) {
                        (End::Stop(message, at), End::Stop(code, wanted)) => {
                            stops += 1;
                            // Functions that the checker makes have no place, and how many calls fit is up to the machine.
                            let has_place =
                                *wanted != Some(Span::default()) && code != "program.too_deep";
                            (!has_place || at == wanted) && message.split(':').next() == Some(code)
                        }
                        (a, b) => {
                            values += 1;
                            a == b || is_no_json(shown, a, b) || is_about_all_cases(shown)
                        }
                    };
                if !is_same {
                    wrong.push(format!(
                        "{shown}\n  found  {:?}\n  wanted {wanted:?}",
                        found.end
                    ));
                }
            }
        }
        // How many calls fit is up to the machine, so some that go deep may be too deep for the browser alone. One that never ends would be so
        // for most of what a function gets.
        let too_deep: usize = calls.values().map(|(_, deep)| deep.len()).sum();
        for (all, deep) in calls.into_values() {
            if deep.len() > 3 && deep.len() * 2 > all {
                wrong.extend(deep);
            }
        }
        println!(
            "{name}, {mode}: {functions} functions, {values} values, {stops} stops, {too_deep} too deep"
        );
        assert!(skipped.is_empty(), "{}", skipped.join("\n"));
        let some = &wrong[..wrong.len().min(from_env("WRONG", 12) as usize)];
        assert!(
            wrong.is_empty(),
            "{} are wrong, in {}:\n{}",
            wrong.len(),
            folder.display(),
            some.join("\n")
        );
    }
}

fn printed(runtime: &mut Runtime) -> Vec<String> {
    let platform: &mut dyn std::any::Any = runtime.platform();
    let memory: &mut Memory = platform.downcast_mut().expect("the one that was given");
    std::mem::take(&mut memory.printed)
}

/// An argument, for people.
fn brief(e: &mosaic_ir::Expr) -> String {
    use mosaic_ir::ExprKind;
    let list = |all: &[mosaic_ir::Expr]| all.iter().map(brief).collect::<Vec<_>>().join(", ");
    match &e.kind {
        ExprKind::Const(c) => format!("{c:?}"),
        ExprKind::None => "none".to_owned(),
        ExprKind::Some(e) => format!("some({})", brief(e)),
        ExprKind::List(all) => format!("[{}]", list(all)),
        ExprKind::Tuple(all) | ExprKind::Struct(all) => format!("({})", list(all)),
        ExprKind::Variant(case, all) => format!(".{case}({})", list(all)),
        ExprKind::Map(all) => {
            let all = all
                .iter()
                .map(|(k, v)| format!("{}: {}", brief(k), brief(v)));
            format!("[{}]", all.collect::<Vec<_>>().join(", "))
        }
        other => format!("{other:?}"),
    }
}

macro_rules! library {
    ($name:literal) => {
        concat!("../../mosaic_interp/tests/library/", $name)
    };
}

#[test]
fn the_library_1() {
    the_library(0, 4);
}

#[test]
fn the_library_2() {
    the_library(1, 4);
}

#[test]
fn the_library_3() {
    the_library(2, 4);
}

#[test]
fn the_library_4() {
    the_library(3, 4);
}

#[test]
fn text() {
    let source = functions_of_tests(include_str!(library!("text.mos")));
    check("text", &Project::single("text.mos", source));
}

/// Operators that types declare, whose functions have a sign as their name.
#[test]
fn signs() {
    let source = functions_of_tests(include_str!(library!("signs.mos")));
    check("signs", &Project::single("signs.mos", source));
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
    let mut project = Project::single("files.mos", source);
    let package = project.root().expect("the program");
    project.add_asset(package, "texts/odd.txt", ODD);
    project.add_asset(package, "texts/empty.txt", "");
    project.add_asset(package, "texts/more/last.txt", "");
    let every: Vec<u8> = (0..=255).chain([0, 1]).collect();
    project.add_asset(package, "files/every.dat", every);
    project.add_asset(package, "files/few.dat", [0, 255, 7]);
    // The longest that there can be.
    project.add_asset(package, "long.txt", "12 é 👋\n".repeat(90_909));
    check("files_of_the_package", &project);
}

/// Values out of JSON and TOML that the checker has read, beside those that the program reads itself.
#[test]
fn values_in_files() {
    let mut project = Project::single("contents.mos", include_str!(library!("contents/main.mos")));
    let package = project.root().expect("the program");
    let articles = include_str!(library!("contents/articles.json"));
    project.add_asset(package, "articles.json", articles);
    let settings = include_str!(library!("contents/settings.toml"));
    project.add_asset(package, "settings.toml", settings);
    let shelf = include_str!(library!("contents/shelf.toml"));
    project.add_asset(package, "shelf.toml", shelf);
    check("contents", &project);
}

/// The same where the path is computed.
#[test]
fn computed_paths() {
    let source = functions_of_tests(include_str!(library!("files/main.mos")));
    let mut project = Project::single("computed.mos", source);
    let package = project.root().expect("the program");
    for path in include_str!(library!("files/files.txt")).lines() {
        project.add_asset(package, path, path);
    }
    check("computed", &project);
}

/// Folders of texts. The addresses of their pictures are others in a browser, and the program knows both.
#[test]
fn texts_in_folders() {
    let source = functions_of_tests(include_str!(library!("texts/main.mos")));
    let mut project = Project::single("texts.mos", source);
    let package = project.root().expect("the program");
    for file in include_str!(library!("texts/files.txt"))
        .split("// file: ")
        .skip(1)
    {
        let (path, text) = file.split_once('\n').expect("a path");
        project.add_asset(package, path, text);
    }
    check("texts", &project);
}

#[test]
fn private_members() {
    let mut project = Project::new();
    let package = project.add_package("example", "");
    let declared = include_str!(library!("private.mos"));
    project.add_file(package, "private_members.mos", declared);
    let user = include_str!(library!("private_user.mos"));
    project.add_file(package, "private_user.mos", user);
    check("private_members", &project);
}

#[test]
fn numbers() {
    let source = functions_of_tests(include_str!(library!("numbers.mos")));
    check("numbers", &Project::single("numbers.mos", source));
}

/// Numbers, dates, times, units and lists in many languages.
#[test]
fn locale() {
    let source = functions_of_tests(include_str!(library!("locale.mos")));
    check("locale", &Project::single("locale.mos", source));
}

#[test]
fn collections() {
    let source = functions_of_tests(include_str!(library!("collections.mos")));
    check("collections", &Project::single("collections.mos", source));
}

#[test]
fn editing() {
    let source = include_str!(library!("editing.mos"));
    check("editing", &Project::single("editing.mos", source));
}

#[test]
fn positions() {
    let source = functions_of_tests(include_str!(library!("positions.mos")));
    check("positions", &Project::single("positions.mos", source));
}

#[test]
fn angles() {
    let source = functions_of_tests(include_str!(library!("angles.mos")));
    check("angles", &Project::single("angles.mos", source));
}

#[test]
fn vectors() {
    let source = functions_of_tests(include_str!(library!("vectors.mos")));
    check("vectors", &Project::single("vectors.mos", source));
}

#[test]
fn types_that_follow() {
    let source = functions_of_tests(include_str!(library!("follow.mos")));
    check("follow", &Project::single("follow.mos", source));
}

#[test]
fn optional() {
    let source = functions_of_tests(include_str!(library!("optional.mos")));
    check("optional", &Project::single("optional.mos", source));
}

#[test]
fn regex() {
    let source = functions_of_tests(include_str!(library!("regex.mos")));
    check("regex", &Project::single("regex.mos", source));
}

#[test]
fn json() {
    let source = functions_of_tests(include_str!(library!("json.mos")));
    check("json", &Project::single("json.mos", source));
}

/// Addresses, bytes, random numbers, and optionals that are changed.
#[test]
fn small_types() {
    let mut project = Project::new();
    let package = project.add_package("small", "");
    for (name, source) in [
        ("addresses.mos", include_str!(library!("url.mos"))),
        ("bytes.mos", include_str!(library!("bytes.mos"))),
        ("numbers.mos", include_str!(library!("random.mos"))),
        ("optionals.mos", include_str!(library!("optionals.mos"))),
    ] {
        project.add_file(package, name, functions_of_tests(source));
    }
    check("small_types", &project);
}

/// Texts with translations, which the checker puts into the program.
#[test]
fn words() {
    let mut project = Project::new();
    let package = project.add_package("words", "");
    let source = include_str!(library!("words/main.mos"));
    project.add_file(package, "words.mos", source);
    for (tag, file) in [
        ("en", include_str!(library!("words/languages/en.toml"))),
        (
            "en-GB",
            include_str!(library!("words/languages/en-GB.toml")),
        ),
        ("de", include_str!(library!("words/languages/de.toml"))),
        (
            "de-AT",
            include_str!(library!("words/languages/de-AT.toml")),
        ),
        ("ru", include_str!(library!("words/languages/ru.toml"))),
    ] {
        project.add_translations(package, tag, &format!("languages/{tag}.toml"), file);
    }
    check("words", &project);
}

#[test]
fn drawing() {
    let source = functions_of_tests(include_str!(library!("drawing.mos")));
    check("drawing", &Project::single("drawing.mos", source));
}

/// Functions that use the generic ones of the library with all kinds of types.
#[test]
fn generic() {
    let source = include_str!("programs/library.mos");
    check("generic", &Project::single("library.mos", source));
}

#[test]
fn examples() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut files: Vec<_> = (std::fs::read_dir(folder).expect("the examples"))
        .map(|entry| entry.expect("a file").path())
        .filter(|path| path.extension().is_some_and(|e| e == "mos"))
        .collect();
    files.sort();
    for path in files {
        let name = path.file_stem().expect("a name").to_string_lossy();
        let source = std::fs::read_to_string(&path).expect("a text");
        match compile(&Project::single(&format!("{name}.mos"), source)) {
            Ok(program) => compare(&name, &program, &LIBRARY, 40, (0, 1)),
            // Checking the examples is the work of other tests.
            Err(e) => println!("{name}: left out, {}", e.lines().next().unwrap_or("")),
        }
    }
}
