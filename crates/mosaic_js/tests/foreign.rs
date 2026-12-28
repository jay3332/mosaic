//! Calls of a JavaScript library, by chapter 18 of the specification.

mod common;

use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_js::{Entry, Options, generate};

/// Calls every function and runs every test, each in a program of its own, and prints the results in the order of the names.
const DRIVER: &str = r"
const names = Object.keys(await import('./app.mjs')).sort();
for (const name of names) {
  const { [name]: call } = await import('./app.mjs?' + name);
  let end;
  try { end = call() } catch (e) { end = e.message }
  console.log(name + ': ' + end);
}
for (const i of (await import('./tests.mjs')).tests.keys()) {
  const { tests, runTest } = await import('./tests.mjs?' + i);
  try { await runTest(tests[i][1]) } catch (e) { console.log(e.message) }
}
";

/// The library is one for all of them, so `ok_closing` has what `bad_needed` closed before in front: `b1,a`.
const WANTED: &str = r#"bad_call: extern.failed: the foreign function `fail` failed: no luck
bad_change: int.overflow
bad_closed: extern.closed
bad_fraction: extern.result: the foreign function `echo` gave 1.5, which isn't a `int`
bad_given: extern.failed: the foreign function `a function value` failed: twice
bad_mode: extern.result
bad_needed: extern.closed
bad_percent: extern.result
bad_range: extern.result
ok_arguments: 1 2 3
ok_asks: 20
ok_closing: 4 b1,a,a2,a1,a b1 2
ok_constants: 41 now 0
ok_counter: 7
ok_each: 11 12 13
ok_error: "x" has no digits
ok_fields: a1 b1 a3!
once
ok_given: 2.5 abab none empty
ok_percent: 100
ok_result: 12
ok_text: a"b|bigint|9007199254740994|slow|ff880080|👩
ok_values: 5 1.5 b,a 2 nothing <5> true 366 2.5
xc 0
-b 0
ok_visit: true 99 1
ok_walk: 3 30
ok_whole: 5
12
too late
extern.failed: the foreign function `later` failed: too late"#;

#[test]
fn a_library() {
    let project = Project::single("foreign.mos", include_str!("programs/foreign.mos"));
    let checked = mosaic_check::check(&project);
    if let Some(found) = checked.diagnostics.iter().find(|found| found.is_error()) {
        panic!(
            "{}",
            mosaic_base::render::text(project.sources(), found, false)
        );
    }
    let keep = MonoOptions {
        keep_all: true,
        tests: true,
        ..Default::default()
    };
    let program = mono_with(checked.program, &keep).expect("a program that ends");
    for is_dev in [true, false] {
        let passes = OptOptions {
            level: if is_dev {
                OptLevel::Dev
            } else {
                OptLevel::Release
            },
            keep_unused: true,
            ..Default::default()
        };
        let program = opt(program.clone(), &passes);
        let options = |entry| {
            if is_dev {
                Options::dev(entry)
            } else {
                Options::release(entry)
            }
        };
        let entries = (program.funcs.iter_enumerated())
            .map(|(id, f)| (id, f.name.to_string()))
            .filter(|(_, name)| name.starts_with("ok_") || name.starts_with("bad_"))
            .filter(|(_, name)| !name.contains('.'));
        let entry = Entry::Functions(entries.collect());
        let folder = common::folder(&format!("foreign_{is_dev}"));
        for (file, entry) in [("app.mjs", entry), ("tests.mjs", Entry::Tests)] {
            let output = generate(&program, None, &options(entry))
                .unwrap_or_else(|missing| panic!("{missing:?}"));
            let packages: Vec<&str> = output.packages.iter().map(|p| p.as_str()).collect();
            assert_eq!(packages, ["./library.mjs"]);
            std::fs::write(folder.join(file), output.text("app.js").expect("a script")).unwrap();
        }
        std::fs::write(
            folder.join("library.mjs"),
            include_str!("programs/library.mjs"),
        )
        .unwrap();
        std::fs::write(folder.join("run.mjs"), DRIVER).unwrap();
        let found = common::node(&folder, "run.mjs", &[]);
        assert_eq!(found.lines().count(), WANTED.lines().count(), "{found}");
        for (found, wanted) in found.lines().zip(WANTED.lines()) {
            // Not every message matters.
            assert!(
                found.starts_with(wanted),
                "{found}\ninstead of\n{wanted}\nin {}",
                folder.display()
            );
        }
    }
}
