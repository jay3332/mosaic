//! Lets Node judge declarations, if it is there: each function has to be one, and each constant has to exist.
//!
//! This runs the package, so it is only for the ones of the tests.

use std::path::Path;
use std::process::Command;

use mosaic_bind::model::{ItemKind, Library, Origin};

/// Whether Node is there.
pub fn is_there() -> bool {
    Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

/// Says what isn't there, or isn't an expression. `project` has the package in its `node_modules`.
pub fn problems(library: &Library, project: &Path) -> Option<String> {
    let Origin::Js { package, .. } = &library.origin else {
        panic!("not for JavaScript")
    };
    let mut code = format!(
        "import * as module from {package:?};\nconst all = {{ __proto__: null, ...module }}, wrong = [];\n"
    );
    code.push_str("const test = (name, of) => { try { if (typeof of() !== 'function') wrong.push(name + ' is no function') } catch (e) { wrong.push(name + ': ' + e) } };\n");
    for item in library.items() {
        match &item.kind {
            ItemKind::Func(it) => {
                let foreign = it
                    .foreign
                    .clone()
                    .unwrap_or_else(|| format!("module.{}", it.name));
                // As a text, so that one mistake doesn't hide the others.
                code.push_str(&format!("test({:?}, () => new Function('module', ...Object.keys(all).filter(x => x !== 'default'), {:?})(module, ...Object.entries(all).filter(([x]) => x !== 'default').map(([, v]) => v)));\n", it.name, format!("return ({foreign})")));
            }
            ItemKind::Const(it) => code.push_str(&format!(
                "{:?} in module || wrong.push({:?});\n",
                it.name,
                format!("{} isn't there", it.name)
            )),
            ItemKind::Handle(_) | ItemKind::Struct(_) => {}
        }
    }
    code.push_str("if (wrong.length) { console.error(wrong.join('\\n')); process.exit(1) }\n");
    let file = project.join("test.mjs");
    std::fs::write(&file, code).unwrap();
    let output = Command::new("node").arg(&file).output().unwrap();
    (!output.status.success()).then(|| String::from_utf8_lossy(&output.stderr).into_owned())
}
