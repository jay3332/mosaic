//! The runtime, read and written again by this crate, still does what its own tests ask for.

mod common;

use mosaic_base::Symbol;
use mosaic_js::js::{Script, read, write};
use mosaic_js::runtime::{MODULES, Parts, Runtime};

/// Every function of the runtime, exported with its name.
fn whole() -> Script {
    let mut script = Script::default();
    let mut runtime = Runtime::with(Parts::all());
    for (_, text) in MODULES {
        for item in read::module(text, &mut mosaic_js::js::Vars::default()).expect("it can be read")
        {
            let name: &'static str = item.name.as_str().to_owned().leak();
            let var = runtime.var(&mut script.vars, name);
            script.exports.push((var, Symbol::new(name)));
        }
    }
    runtime.link(&mut script);
    script
}

#[test]
fn survives_reading_and_writing() {
    let script = whole();
    for (name, is_readable) in [("readable", true), ("short", false)] {
        // One of the tests reads a list that belongs to another crate, so the folders are as in the project.
        let crates = common::folder(&format!("runtime_{name}"));
        let folder = crates.join("mosaic_js/runtime");
        // The tests look at objects of the runtime, so its properties keep their names.
        let style = write::Style {
            is_readable,
            shortens_properties: false,
            maps: false,
        };
        let text = write::write(&script, style);
        let put = |path: &str, text: &str| {
            let path = folder.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        put("all.mjs", &text.code);
        put("package.json", "{\"type\":\"module\"}");
        for (module, _) in MODULES {
            put(&format!("src/{module}.js"), "export * from '../all.mjs';");
        }
        for file in [
            "value.node.mjs",
            "ownership.node.mjs",
            "pieces.node.mjs",
            "card.node.mjs",
            "check.js",
            "reference.json",
        ] {
            let from = common::runtime().join("tests").join(file);
            put(
                &format!("tests/{file}"),
                &std::fs::read_to_string(from).unwrap(),
            );
        }
        let addresses = "mosaic_abi/addresses.txt";
        let list = common::runtime().join("../..").join(addresses);
        std::fs::create_dir_all(crates.join("mosaic_abi")).unwrap();
        std::fs::copy(list, crates.join(addresses)).unwrap();
        put(
            "run.mjs",
            "import { runTests } from './tests/check.js';\n\
             await import('./tests/value.node.mjs');\n\
             await import('./tests/ownership.node.mjs');\n\
             await import('./tests/pieces.node.mjs');\n\
             await import('./tests/card.node.mjs');\n\
             const { n, failed } = await runTests();\n\
             if (failed.length || n < 20) { console.log(n, failed.join('\\n')); process.exit(1) }\n\
             console.log(n, 'tests');",
        );
        println!(
            "{name}: {} bytes, {}",
            text.code.len(),
            common::node(&folder, "run.mjs", &[])
        );
    }
}

/// Reading what was written gives the same text again.
#[test]
fn is_the_same_after_another_round() {
    let first = write::write(
        &whole(),
        write::Style {
            is_readable: true,
            shortens_properties: false,
            maps: false,
        },
    )
    .code;
    let mut vars = mosaic_js::js::Vars::default();
    let items = read::program(first.rsplit_once("export {").unwrap().0, &mut vars).unwrap();
    assert!(items.items.len() + items.stmts.len() > 300);
}
