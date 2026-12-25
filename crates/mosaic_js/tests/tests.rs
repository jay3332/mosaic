//! Test blocks that show nothing: they print the same and end the same in Node and in the interpreter.

mod common;

use std::rc::Rc;

use mosaic_base::json::Json;
use mosaic_check::Project;
use mosaic_interp::platform::Memory;
use mosaic_interp::{Runtime, Trap};
use mosaic_ir::builder::make;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_ir::{ExprKind, FuncBody, FuncId, Program, Test, Ty};
use mosaic_js::{Entry, Options, generate};

/// Runs every test in a module of its own, because a program that stopped stays stopped.
const DRIVER: &str = r"
import { writeFileSync } from 'node:fs';
const results = [], { tests } = await import('./app.mjs');
let printed;
console.log = text => { printed.push(text) };
for (const i of tests.keys()) {
  printed = [];
  const { tests, runTest } = await import('./app.mjs?' + i);
  let end = '';
  try { await runTest(tests[i][1]) } catch (e) { end = e.message }
  results.push([tests[i][0], printed.join('\n'), end]);
}
writeFileSync('results.json', JSON.stringify(results));
";

fn ends(result: Result<(), Trap>) -> String {
    result.map_or_else(|trap| trap.code().name().to_owned(), |()| String::new())
}

/// The source with an async function `test_0` for the first test and so on, because the checker doesn't take in tests yet. The names of the tests come
/// with it.
fn as_functions(source: &str, needs: &str) -> (String, Vec<String>) {
    let (mut changed, mut names) = (String::new(), Vec::new());
    for line in source.lines() {
        if let Some(name) = line.strip_prefix("test \"") {
            changed += &format!("async func test_{}() needs {{ {needs} }} {{", names.len());
            names.push(name.trim_end_matches("\" {").to_owned());
        } else if let Some(what) = line.trim_start().strip_prefix("expect ") {
            changed += &format!("if !({what}) {{ panic(\"not as expected\") }}");
        } else {
            changed += line;
        }
        for (instance, method, _) in METHODS {
            let call = format!("{instance}.{method}(");
            changed = changed.replace(&call, &format!("as_{method}({instance}, "));
        }
        changed.push('\n');
    }
    changed = changed.replace(", )", ")");
    for (.., func) in METHODS {
        changed += &format!("\n{func}\n");
    }
    (changed, names)
}

/// Functions of services that tests call on an instance, which the checker doesn't know yet either. These stand for them until [`with_methods`].
const METHODS: &[(&str, &str, &str)] = &[
    (
        "test_clock",
        "advance",
        "func as_advance<T>(of: T, time: Duration) { }",
    ),
    (
        "test_clock",
        "sleep",
        "async func as_sleep<T>(of: T, time: Duration) { }",
    ),
    (
        "polite",
        "hello",
        "func as_hello<T>(of: T, name: string) -> string = \"\"",
    ),
    ("polite", "count", "func as_count<T>(of: T) -> int = 0"),
];

/// Lets the functions of [`METHODS`] call those that they stand for.
fn with_methods(program: &mut Program) {
    for id in program.funcs.indices().collect::<Vec<_>>() {
        let func = &program.funcs[id];
        let Some(name) = func.name.as_str().strip_prefix("as_") else {
            continue;
        };
        let name = name.split('<').next().unwrap_or(name).to_owned();
        let locals: Vec<_> = func
            .locals
            .iter_enumerated()
            .map(|(id, l)| (id, l.ty))
            .collect();
        let (ret, is_async) = (func.ret, func.is_async);
        let Ty::Service(_, comp) = *program.types.get(locals[0].1) else {
            panic!("a function of a service");
        };
        let is_called = |id: &FuncId| {
            let f = &program.funcs[*id];
            f.owner.is_some_and(|(owner, _)| owner == comp)
                && f.name.as_str().ends_with(&format!(".{name}"))
        };
        let called = program.funcs.indices().find(is_called);
        let called = called.unwrap_or_else(|| panic!("no function {name}"));
        let args = locals
            .iter()
            .map(|(id, ty)| make(ExprKind::Local(*id), *ty))
            .collect();
        let call = ExprKind::Call(called, Vec::new(), args);
        let body = if is_async {
            let task = program.types.intern(Ty::Task(ret));
            make(ExprKind::Await(Box::new(make(call, task))), ret)
        } else {
            make(call, ret)
        };
        program.funcs[id].body = FuncBody::Expr(body);
    }
}

fn check(name: &str, source: &str, needs: &str) {
    let (source, names) = as_functions(source, needs);
    let project = Project::single(name, source);
    let checked = mosaic_check::check(&project);
    let shown: String = (checked.diagnostics.iter())
        .filter(|found| found.is_error())
        .map(|found| mosaic_base::render::text(project.sources(), found, false))
        .collect();
    assert!(checked.is_ok(), "{shown}");
    let keep = MonoOptions {
        // Also `TestClock` and `TestRandom`, which nobody has to name.
        keep_all: true,
        ..Default::default()
    };
    let mut program = mono_with(checked.program, &keep).expect("a program that ends");
    let file = project.find(name).expect("it was added");
    let funcs = program.funcs.iter_enumerated();
    let tests = funcs.filter(|(_, f)| f.span.file == file && f.name.as_str().starts_with("test_"));
    program.tests = (tests.zip(names))
        .map(|((id, f), name)| Test {
            name,
            func: id,
            services: Vec::new(),
            contexts: Vec::new(),
            span: f.span,
        })
        .collect();
    assert!(program.tests.len() > 5);
    with_methods(&mut program);
    for is_dev in [true, false] {
        let passes = OptOptions {
            level: if is_dev {
                OptLevel::Dev
            } else {
                OptLevel::Release
            },
            ..Default::default()
        };
        run(name, &opt(program.clone(), &passes), is_dev);
    }
}

fn run(name: &str, program: &Program, is_dev: bool) {
    let options = if is_dev {
        Options::dev(Entry::Tests)
    } else {
        Options::release(Entry::Tests)
    };
    let output = generate(program, None, &options);
    let output = output.unwrap_or_else(|missing| panic!("{missing:?}"));
    let folder = common::folder(&format!("tests_{name}_{is_dev}"));
    std::fs::write(
        folder.join("app.mjs"),
        output.text("app.js").expect("a script"),
    )
    .unwrap();
    std::fs::write(folder.join("run.mjs"), DRIVER).unwrap();
    common::node(&folder, "run.mjs", &[]);
    let results = std::fs::read_to_string(folder.join("results.json")).expect("results");
    let results = Json::parse(&results).expect("JSON");
    let program = Rc::new(program.clone());
    for (i, found) in results.as_arr().expect("a list").iter().enumerate() {
        let platform = Box::new(Memory::default());
        let mut runtime = Runtime::new(Rc::clone(&program), platform, Default::default());
        let end = ends(runtime.run_test(i));
        let platform: &mut dyn std::any::Any = runtime.platform();
        let memory: &mut Memory = platform.downcast_mut().expect("the one that was given");
        let found: Vec<&str> = found
            .as_arr()
            .unwrap()
            .iter()
            .filter_map(Json::as_str)
            .collect();
        let [title, printed, stop] = found[..] else {
            panic!("three texts")
        };
        let wanted = (memory.printed.join("\n"), end);
        let found = (
            printed.to_owned(),
            stop.split(':').next().unwrap_or("").to_owned(),
        );
        assert_eq!(found, wanted, "{title:?}, {stop}, in {}", folder.display());
    }
}

#[test]
fn tasks() {
    check("tasks.mos", include_str!("programs/tasks.mos"), "");
}

#[test]
fn services() {
    let needs = "cart, search, clock, random, storage, files, clipboard, share, http, system, log";
    check("services.mos", include_str!("programs/services.mos"), needs);
}
