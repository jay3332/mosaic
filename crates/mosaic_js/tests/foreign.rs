//! Calls of a JavaScript library, by chapter 18 of the specification.

mod common;

use mosaic_base::Span;
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_ir::visit::{VisitorMut, write};
use mosaic_ir::{Extern, ExternFunc, FuncBody, Opaque, Program, Test, Ty, TyId};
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

const WANTED: &str = r#"bad_call: extern.failed: the foreign function `fail` failed: no luck
bad_change: int.overflow
bad_closed: extern.closed
bad_fraction: extern.result: the foreign function `echo` gave 1.5, which isn't a `int`
bad_mode: extern.result
bad_percent: extern.result
bad_range: extern.result
ok_arguments: 1 2 3
ok_counter: 7
ok_each: 11 12 13
ok_error: "x" has no digits
ok_fields: a1 b1 a3!
ok_percent: 100
ok_result: 12
ok_text: a"b|bigint|9007199254740994|slow|ff880080|👩
ok_values: 5 1.5 b,a 2 nothing <5> true 366 2.5
ok_walk: 3 30
ok_whole: 5
12
too late
extern.failed: the foreign function `later` failed: too late"#;

/// A function of the `extern` block: its name, and its text after `=`.
type Declared = (String, Option<String>);

/// The source with ordinary functions and a struct in place of the `extern` block, because the checker doesn't lower those yet.
fn without_extern(source: &str) -> (String, Vec<Declared>) {
    let (mut changed, mut functions, mut is_inside) = (String::new(), Vec::new(), false);
    for line in source.lines() {
        if line.starts_with("extern js") {
            is_inside = true;
        } else if is_inside && line == "}" {
            is_inside = false;
        } else if is_inside && line.trim_start().starts_with("type ") {
            changed += "struct Counter { id: int }";
        } else if is_inside {
            let line = line.trim_start().trim_start_matches("pure ");
            let (head, text) = match line.split_once(" = \"") {
                Some((head, text)) => (head, Some(text.trim_end_matches('"').to_owned())),
                None => (line, None),
            };
            changed += &format!("{head} {{ panic(\"\") }}");
            let name = head.split_once("func ").expect("a function").1;
            let name = name.split('(').next().expect("a name");
            functions.push((name.to_owned(), text));
        } else {
            changed += line;
        }
        changed.push('\n');
    }
    (changed, functions)
}

struct Replace(TyId, TyId);

impl VisitorMut for Replace {
    fn ty(&mut self, id: &mut TyId) {
        if *id == self.0 {
            *id = self.1;
        }
    }
}

/// Puts the block back.
fn with_extern(program: &mut Program, functions: &[Declared]) {
    let id_of = |name: &str| {
        let mut funcs = program.funcs.iter_enumerated();
        funcs
            .find(|(_, f)| f.name.as_str() == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .0
    };
    let library = mosaic_ir::ExternId(program.externs.len() as u32);
    let funcs: Vec<ExternFunc> = functions
        .iter()
        .map(|(name, foreign)| ExternFunc {
            func: id_of(name),
            foreign: foreign.clone(),
            outs: Vec::new(),
        })
        .collect();
    let close = Some(id_of("stop_counter"));
    for (i, func) in funcs.iter().enumerate() {
        program.funcs[func.func].body = FuncBody::Extern(library, i as u32);
    }
    program.externs.push(Extern {
        lang: "js".into(),
        source: "./library.mjs".into(),
        options: Vec::new(),
        funcs,
        span: Span::default(),
    });
    let counter = program.opaques.push(Opaque {
        name: "Counter".into(),
        foreign: None,
        close,
    });
    let structs = program.structs.iter_enumerated();
    let (id, _) = { structs }
        .find(|(_, s)| s.name.as_str() == "Counter")
        .expect("a stand-in");
    let old = program.types.intern(Ty::Struct(id, Vec::new()));
    let new = program.types.intern(Ty::Opaque(counter));
    write::walk_program(&mut Replace(old, new), program);
}

#[test]
fn a_library() {
    let (source, functions) = without_extern(include_str!("programs/foreign.mos"));
    let project = Project::single("foreign.mos", source);
    let mut checked = mosaic_check::check(&project);
    for found in checked.diagnostics.iter().filter(|found| found.is_error()) {
        panic!(
            "{}",
            mosaic_base::render::text(project.sources(), found, false)
        );
    }
    with_extern(&mut checked.program, &functions);
    let keep = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    let mut program = mono_with(checked.program, &keep).expect("a program that ends");
    let tests = program
        .funcs
        .iter_enumerated()
        .filter(|(_, f)| f.name.as_str().starts_with("test_"));
    program.tests = tests
        .map(|(id, f)| Test {
            name: f.name.to_string(),
            func: id,
            services: Vec::new(),
            contexts: Vec::new(),
            span: f.span,
        })
        .collect();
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
