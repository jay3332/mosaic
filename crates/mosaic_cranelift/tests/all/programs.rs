//! The programs that the generator of C and the interpreter are tested with, compared function by function.

use std::panic;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use mosaic_base::{FileId, Idx, IndexVec, SourceMap};
use mosaic_check::Project;
use mosaic_fuzz::compare::Job;
use mosaic_fuzz::compare::check::Checker;
use mosaic_fuzz::make::{self, Settings};
use mosaic_fuzz::shrink;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{Expr, ExprKind, Func, FuncBody, FuncId, Optimize, Program, Ty, TyId, effects};

use crate::common::interp::expected;
use crate::common::parts::in_components;
use crate::common::show::{Refined, Rng, random};
use crate::common::{Count, Ran, compile, run, setting};
use crate::small::with_imports;
use crate::{edges, ir, languages, owned};

/// A call to compare: a function without parameters, and the name of what it calls.
struct Case {
    func: FuncId,
    of: String,
    /// What to print when it is wrong.
    text: String,
}

/// Adds a function that calls `func` with these arguments.
pub fn case(program: &mut Program, func: FuncId, args: Vec<Expr>) -> FuncId {
    let f = program.funcs[func].clone();
    let body = Expr::new(ExprKind::Call(func, Vec::new(), args), f.ret, f.span);
    program.funcs.push(Func {
        name: format!("case{}", program.funcs.len()).as_str().into(),
        params: 0,
        locals: IndexVec::new(),
        defaults: Vec::new(),
        body: FuncBody::Expr(body),
        ..f
    })
}

/// Compares functions with the interpreter.
fn compare(program: Program, sources: &SourceMap, cases: Vec<Case>) -> Count {
    let program = Rc::new(program);
    let funcs: Vec<FuncId> = cases.iter().map(|case| case.func).collect();
    // What takes too long isn't compared.
    let finished: Vec<(Case, Ran)> = cases
        .into_iter()
        .zip(expected(&program, sources, &funcs))
        .filter_map(|(case, right)| Some((case, right?)))
        .collect();
    let funcs: Vec<FuncId> = finished.iter().map(|f| f.0.func).collect();
    let mut count = Count::default();
    for ((case, right), ran) in finished.iter().zip(run(&program, sources, &funcs)) {
        match ran {
            Err(what) => {
                count
                    .missing
                    .entry(what)
                    .or_default()
                    .insert(case.of.clone());
            }
            Ok(ran) if ran.agrees(right) => {
                count.calls += 1;
                count.functions.insert(case.of.clone());
            }
            Ok(ran) => {
                let what = format!("{}\n  gives {ran:?}\n  not   {right:?}", case.text);
                let first = count.wrong.entry(case.of.clone()).or_insert(what.clone());
                // The shortest says most.
                if what.len() < first.len() {
                    *first = what;
                }
            }
        }
    }
    count
}

/// A project after `mono` and maybe `opt`, and the functions in these files that plain values can be given to.
pub fn plain_functions(
    project: &Project,
    files: impl Fn(FileId) -> bool,
    is_optimized: bool,
) -> Result<(Program, Vec<FuncId>), String> {
    let checked = mosaic_check::check(project);
    if !checked.is_ok() {
        return Err(format!("{:#?}", checked.diagnostics));
    }
    let mut program = checked.program;
    program.languages = languages::LANGUAGES.map(Into::into).to_vec();
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let mut program = mono_with(program, &options).expect("no endless types");
    if is_optimized {
        let options = OptOptions {
            keep_unused: true,
            ..OptOptions::release(Optimize::Balanced)
        };
        program = opt(program, &options);
    }
    let summaries = effects::analyze(&program);
    let in_components = in_components(&program, &[]);
    let part = std::env::var("MOSAIC_ONLY").unwrap_or_default();
    // Filling the memory says nothing.
    let left_out = [
        "int.padded",
        "string.pad_",
        "string.repeated",
        "List.filled",
    ];
    let is_plain = |id: FuncId, f: &Func| {
        !f.is_async
            && f.owner.is_none()
            && f.captures == 0
            && !f.inout_self
            && f.needs.is_empty()
            && summaries.func(id).is_pure()
            && !in_components[id.index()]
            && !matches!(f.body, FuncBody::None | FuncBody::Extern(..))
            && !matches!(program.types.get(f.ret), Ty::Func { .. } | Ty::Never)
            && files(f.span.file)
            && f.name.as_str().contains(&part)
            && !left_out
                .iter()
                .any(|name| f.name.as_str().starts_with(name))
    };
    let funcs: Vec<FuncId> = program
        .funcs
        .iter_enumerated()
        .filter(|(id, f)| is_plain(*id, f))
        .map(|(id, _)| id)
        .collect();
    Ok((program, funcs))
}

/// Compares these functions with the interpreter, with random values.
fn functions(
    project: &Project,
    files: impl Fn(FileId) -> bool,
    many: usize,
    is_optimized: bool,
) -> Result<Count, String> {
    let (mut program, funcs) = plain_functions(project, files, is_optimized)?;
    let mut rng = Rng(setting("MOSAIC_SEED", 1) as u64);
    let refined = Refined::new(&Rc::new(program.clone()), &mut rng);
    let mut cases = Vec::new();
    let plain = program.clone();
    let mut asked = Vec::new();
    for func in funcs {
        let f = &program.funcs[func];
        let of = f.name.to_string();
        asked.push((func, of.clone()));
        let params = f.locals.raw[..f.params as usize].to_vec();
        let is_about_languages = languages::is_about(&program, f);
        for _ in 0..if params.is_empty() { 1 } else { many } {
            let args = params.iter().map(|l| {
                let known = is_about_languages.then(|| languages::argument(&mut rng, &program, l));
                known
                    .flatten()
                    .or_else(|| random(&mut rng, &program, &refined, l.ty, 0))
            });
            let Some(args) = args.collect() else { break };
            let func = case(&mut program, func, args);
            let FuncBody::Expr(body) = &program.funcs[func].body else {
                unreachable!("made here")
            };
            let text = mosaic_ir::print::expr(&program, None, &program.funcs[func].locals, body);
            cases.push(Case {
                func,
                of: of.clone(),
                text,
            });
        }
    }
    let mut count = compare(program, project.sources(), cases);
    // The others have to be compiled at least.
    asked.retain(|(_, name)| {
        !count.functions.contains(name)
            && !count.wrong.contains_key(name)
            && !count.missing.values().any(|names| names.contains(name))
    });
    let funcs: Vec<FuncId> = asked.iter().map(|(func, _)| *func).collect();
    let mut missing = compile(&plain, project.sources(), &funcs);
    for (func, name) in asked {
        match missing.remove(&func) {
            Some(what) => count.missing.entry(what).or_default().insert(name),
            None => count.compiled.insert(name),
        };
    }
    Ok(count)
}

pub fn file(path: &str) -> String {
    let path = format!("{}/../{path}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// Looks at the number of functions, unless the environment asks for something else than usual.
fn at_least(count: &Count, functions: usize) {
    count.tell();
    let is_usual = [
        "MOSAIC_ONLY",
        "MOSAIC_SEED",
        "MOSAIC_CASES",
        "MOSAIC_PROGRAMS",
        "MOSAIC_EXAMPLES",
    ]
    .iter()
    .all(|name| std::env::var_os(name).is_none());
    let found = count.functions.len();
    assert!(
        !is_usual || found >= functions,
        "only {found} functions, and it was {functions}"
    );
}

/// Another module with types that are called like those of `of_std.mos`, but are something else.
const SAME_NAMES: &str = r#"
type Row = int where self >= -4 && self <= 92
struct Even { row: Row, more: List<Row>, name: string }
func other_row(n: int) -> string = match json.decode<Row>("$n") { case ok(x) => "${x + 1}"  case error(e) => e.message }
func other_even(row: int, more: List<int>, name: string) -> string {
  let text = "{\"row\": $row, \"more\": ${json.encode(more)}, \"name\": ${json.encode(name)}}"
  return match json.decode<Even>(text) { case ok(x) => json.encode([x])  case error(e) => "${e.path}: ${e.message}" }
}
"#;

/// What `mosaic_c` tests the library with. It calls nearly all of it.
pub fn library() -> Project {
    let mut project = Project::new();
    let app = project.add_package("app", "");
    project.add_file(app, "main.mos", file("mosaic_c/tests/of_std.mos").as_str());
    project.add_file(app, "same_names.mos", with_imports(SAME_NAMES));
    project
}

#[test]
fn functions_of_the_library() {
    let count =
        functions(&library(), |_| true, setting("MOSAIC_CASES", 12), true).expect("no mistakes");
    at_least(&count, 1797);
}

fn stop_unless(what: &str) -> String {
    format!("if !({what}) {{ panic(\"not as expected\") }}")
}

/// The tests of the library in Mosaic, made into functions.
#[test]
fn tests_of_the_library() {
    let mut count = Count::default();
    let with_values = [
        "angles",
        "collections",
        "drawing",
        "json",
        "locale",
        "numbers",
        "optional",
        "positions",
        "regex",
        "simd",
        "text",
    ];
    // Only their tests, because some of their functions want all memory for a random number.
    let alone = [
        "arms",
        "binary",
        "bit_members",
        "bits",
        "braces",
        "bytes",
        "case_numbers",
        "const_funcs",
        "csv",
        "fixed_lists",
        "hash",
        "lent",
        "optionals",
        "parts",
        "paths",
        "private",
        "random",
        "rest",
        "seams",
        "selfs",
        "signs",
        "sign_traits",
        "sorting",
        "taken_apart",
        "text_parts",
        "today",
        "trait_constants",
        "traits_above",
        "trait_types",
        "unread_lets",
        "url",
        "vectors",
        "written",
    ];
    let many = setting("MOSAIC_CASES", 12);
    for (name, many) in
        (with_values.map(|name| (name, many)).into_iter()).chain(alone.map(|name| (name, 0)))
    {
        let mut source = String::new();
        let text = file(&format!("mosaic_interp/tests/library/{name}.mos"));
        // What the formatter has put on another line belongs to the condition.
        let text = ["&&", "||", "==", "!="].iter().fold(text, |text, sign| {
            text.replace(&format!("\n    {sign} "), &format!(" {sign} "))
        });
        for line in text.lines() {
            source += &match line.split_once("expect ") {
                _ if line.starts_with("test \"") => format!("func {name}_{}() {{", source.len()),
                Some((start, what)) if start.trim().is_empty() => stop_unless(what),
                Some((start, what)) if start.ends_with("{ ") && what.ends_with(" }") => {
                    format!("{start}{} }}", stop_unless(&what[..what.len() - 2]))
                }
                _ => line.to_owned(),
            };
            source.push('\n');
        }
        let mut project = Project::new();
        let app = project.add_package("app", "");
        let file = project.add_file(app, "main.mos", source);
        match functions(&project, |f| f == file, many, true) {
            Ok(new) => count.add(new),
            Err(error) => eprintln!("{name}: {}", &error[..error.len().min(600)]),
        }
    }
    at_least(&count, 300);
}

/// The programs at a path: a file, a package, or all that are in a folder.
fn programs(path: PathBuf, found: &mut Vec<PathBuf>) {
    if path.join("mosaic.toml").exists() || path.extension().is_some_and(|e| e == "mos") {
        found.push(path);
    } else if path.is_dir() {
        for entry in std::fs::read_dir(path).expect("the folder can be read") {
            programs(entry.expect("the entry can be read").path(), found);
        }
    }
}

/// The functions of the examples. `MOSAIC_EXAMPLES` names another folder, or one program. With `MOSAIC_OPT=0` they are as they were before `opt`.
#[test]
fn functions_of_the_examples() {
    let other = std::env::var_os("MOSAIC_EXAMPLES").map(PathBuf::from);
    let folder =
        other.unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples"));
    let mut found = Vec::new();
    programs(folder, &mut found);
    found.sort();
    let mut count = Count::default();
    for path in found {
        let project = mosaic_check::load(&path).project;
        let many = setting("MOSAIC_CASES", 2);
        let is_optimized = setting("MOSAIC_OPT", 1) != 0;
        let new = functions(&project, |f| !project.is_std(f), many, is_optimized);
        count.add(new.unwrap_or_else(|error| panic!("{}: {error}", path.display())));
    }
    at_least(&count, 3070);
}

/// Programs with components, whose functions can be compared already.
#[test]
fn functions_of_random_programs() {
    let mut count = Count::default();
    for source in file("mosaic_interp/tests/random_programs.txt")
        .split("=== ")
        .skip(1)
    {
        let (_, source) = source.split_once('\n').expect("a number");
        let mut project = Project::new();
        let app = project.add_package("app", "");
        let file = project.add_file(app, "main.mos", source);
        // Some of them aren't quite what the checker wants, because their own test doesn't use it.
        if let Ok(new) = functions(&project, |f| f == file, 4, true) {
            count.add(new);
        }
    }
    at_least(&count, 2);
}

/// Numbers at the ends of their types.
#[test]
fn functions_about_numbers() {
    let mut count = Count::default();
    for source in [edges::integers(), edges::FRACTIONS.to_owned()] {
        let mut project = Project::new();
        let app = project.add_package("app", "");
        let file = project.add_file(app, "main.mos", with_imports(&source));
        let new = functions(&project, |f| f == file, setting("MOSAIC_CASES", 4), true);
        count.add(new.unwrap_or_else(|error| panic!("{error}")));
    }
    at_least(&count, 2028);
}

/// Random functions that change what is read. Every second program is as it was before `opt`.
#[test]
fn functions_with_owners() {
    let start = setting("MOSAIC_SEED", 1) as u64;
    let mut count = Count::default();
    for seed in start..start + setting("MOSAIC_PROGRAMS", 120).div_ceil(40) as u64 {
        let mut project = Project::new();
        let app = project.add_package("app", "");
        let source = with_imports(&owned::program(seed, 40));
        let file = project.add_file(app, "main.mos", source.as_str());
        if let Some(path) = std::env::var_os("MOSAIC_SOURCE") {
            std::fs::write(path, &source).expect("a place for the source");
        }
        let many = setting("MOSAIC_CASES", 4);
        let new = functions(&project, |f| f == file, many, seed % 2 == 0);
        count.add(new.unwrap_or_else(|error| panic!("seed {seed}: {error}")));
    }
    at_least(&count, 159);
}

/// Compares what programs from the fuzzer print. They are checked together, because most of that time goes into the library.
fn compare_made(checker: &mut Checker, made: &[(String, make::Case)]) -> Count {
    let jobs = made.iter().map(|(_, case)| Job::of_main(case));
    let jobs: Vec<Job> = jobs.map(|job| job.expect("no interface")).collect();
    let sources: Vec<&str> = jobs.iter().map(|job| job.source.as_str()).collect();
    // Most of them are parts of one program. What can't stand beside others has its own.
    let mut programs: Vec<(Rc<Program>, Vec<Case>)> = Vec::new();
    for (((of, _), job), accepted) in made.iter().zip(&jobs).zip(checker.accepts(&sources)) {
        let (Ok(accepted), Some(main)) = (accepted, &job.main) else {
            continue;
        };
        let is_main = |f: &Func| f.span.file == accepted.file && f.name.as_str() == main;
        let mut funcs = accepted.fast.funcs.iter_enumerated();
        let Some((func, _)) = funcs.find(|(_, f)| is_main(f)) else {
            continue;
        };
        let case = Case {
            func,
            of: of.clone(),
            text: format!("{}\n{of}", job.source),
        };
        let same = |of: &&mut (Rc<Program>, _)| Rc::ptr_eq(&of.0, &accepted.fast);
        match programs.iter_mut().find(same) {
            Some((_, cases)) => cases.push(case),
            None => programs.push((Rc::clone(&accepted.fast), vec![case])),
        }
    }
    let mut count = Count::default();
    for (program, cases) in programs {
        count.add(compare((*program).clone(), &SourceMap::default(), cases));
    }
    count
}

/// Programs in source, from the fuzzer. Each prints what it computes. `MOSAIC_SIZE` asks for larger ones, `MOSAIC_STOPS` in how many of 100
/// the code may stop.
#[test]
fn programs_of_the_fuzzer() {
    let start = setting("MOSAIC_SEED", 1) as u64;
    let mut checker = Checker::default();
    // Services have cells, which belong to components.
    let mut settings = Settings::default();
    let allowed = &mut settings.allowed;
    (allowed.counting, allowed.services, allowed.tasks) = (false, false, false);
    settings.size = setting("MOSAIC_SIZE", 1) as u32;
    settings.stops = setting("MOSAIC_STOPS", 15) as u32;
    let seeds: Vec<u64> = (start..start + setting("MOSAIC_PROGRAMS", 200) as u64).collect();
    let mut count = Count::default();
    for seeds in seeds.chunks(40) {
        let made = seeds
            .iter()
            .map(|seed| (format!("seed {seed}"), make::pure(*seed, settings)));
        let made: Vec<_> = made.collect();
        let mut new = compare_made(&mut checker, &made);
        // The first one that is wrong is made small. The others often have the same reason.
        if count.wrong.is_empty()
            && let Some((of, case)) = made.iter().find(|(of, _)| new.wrong.contains_key(of))
        {
            let small = small(&mut checker, case.clone());
            let named = [(format!("{of}, made small"), small)];
            new.wrong.extend(compare_made(&mut checker, &named).wrong);
        }
        count.add(new);
    }
    at_least(&count, 200);
}

/// The smallest program that is still wrong.
fn small(checker: &mut Checker, case: make::Case) -> make::Case {
    // Some of what is tried isn't right, and what predicts what a program does panics then.
    let hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let limits = shrink::Limits { tries: 2000 };
    let small = shrink::shrink(case, limits, &mut |cases| {
        let named = cases.iter().cloned().enumerate();
        let named: Vec<_> = named.map(|(i, case)| (i.to_string(), case)).collect();
        let count = compare_made(checker, &named);
        let is_wrong = |i: usize| count.wrong.contains_key(&i.to_string());
        (0..cases.len()).map(is_wrong).collect()
    });
    panic::set_hook(hook);
    small
}

/// Programs in IR, which have what source can't say or the fuzzer doesn't.
#[test]
fn programs_of_the_ir() {
    let start = setting("MOSAIC_SEED", 1) as u64;
    let mut count = Count::default();
    for seed in start..start + setting("MOSAIC_PROGRAMS", 200).div_ceil(10) as u64 {
        let made = ir::generate::random(seed);
        let mut program = made.program;
        let mut cases = Vec::new();
        for func in made.funcs {
            let f = &program.funcs[func];
            if f.owner.is_some() || f.is_async || f.inout_self {
                continue;
            }
            let of = format!("seed {seed}: {}", f.name);
            let params: Vec<TyId> = f.locals.raw[..f.params as usize]
                .iter()
                .map(|l| l.ty)
                .collect();
            for turn in 0..8 {
                let args = ir::generate::arguments(seed * 100 + turn, &program, &params);
                let func = case(&mut program, func, args);
                cases.push(Case {
                    func,
                    of: of.clone(),
                    text: format!("{of}, turn {turn}"),
                });
            }
        }
        // Every second one as it is, because that has more of what `opt` takes away.
        if seed % 2 == 1 {
            let options = OptOptions {
                keep_unused: true,
                ..OptOptions::release(Optimize::Speed)
            };
            program = opt(program, &options);
        }
        count.add(compare(program, &SourceMap::default(), cases));
    }
    at_least(&count, 44);
}
