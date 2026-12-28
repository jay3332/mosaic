//! Test blocks that show nothing: they print the same and end the same in Node and in the interpreter.

mod common;

use std::rc::Rc;

use mosaic_base::json::Json;
use mosaic_check::Project;
use mosaic_interp::platform::Memory;
use mosaic_interp::{Runtime, Trap};
use mosaic_ir::Program;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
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
  try { await runTest(tests[i][1], tests[i][2]) } catch (e) { end = e.message }
  results.push([tests[i][0], printed.join('\n'), end]);
}
writeFileSync('results.json', JSON.stringify(results));
";

fn ends(result: Result<(), Trap>) -> String {
    result.map_or_else(|trap| trap.code().name().to_owned(), |()| String::new())
}

fn check(name: &str, source: &str) {
    let project = Project::single(name, source.to_owned());
    let checked = mosaic_check::check(&project);
    let shown: String = (checked.diagnostics.iter())
        .filter(|found| found.is_error())
        .map(|found| mosaic_base::render::text(project.sources(), found, false))
        .collect();
    assert!(checked.is_ok(), "{shown}");
    let program = mono_with(checked.program, &MonoOptions::default()).expect("a program that ends");
    assert!(!program.tests.is_empty());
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
    check("tasks.mos", include_str!("programs/tasks.mos"));
}

#[test]
fn services() {
    check("services.mos", include_str!("programs/services.mos"));
}

/// The tests of the library that the interpreter has, and an example.
#[test]
fn library() {
    check("kernels.mos", include_str!("../../../examples/kernels.mos"));
    macro_rules! library {
        ($($name:literal)*) => {
            $(check($name, include_str!(concat!("../../mosaic_interp/tests/library/", $name)));)*
        };
    }
    library!("text.mos" "numbers.mos" "collections.mos" "json.mos" "simd.mos" "bytes.mos" "url.mos" "random.mos" "optionals.mos" "markdown.mos" "const_funcs.mos" "bit_members.mos");
}
