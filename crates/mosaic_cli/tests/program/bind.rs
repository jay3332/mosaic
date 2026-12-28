//! `mosaic bind`: declarations for foreign libraries.

use crate::common::{Folder, MANIFEST};
use crate::left_out::left_out;

const HEADER: &str =
    "/* Adds two numbers. */\nint tiny_add(int a, int b);\nint tiny_old(int a, ...);\n";

fn folder() -> Option<Folder> {
    // Headers are read with the preprocessor of the system.
    let compiler = std::process::Command::new("cc").arg("--version").output();
    if compiler.is_err() {
        left_out("there is no C compiler");
        return None;
    }
    Some(Folder::new(&[
        ("mosaic.toml", MANIFEST),
        (
            "src/main.mos",
            "app Small {\n  Text(\"{tiny_add(1, 2)}\")\n}\n",
        ),
        ("native/tiny.h", HEADER),
    ]))
}

#[test]
fn a_header_of_the_package() {
    let Some(folder) = folder() else { return };
    let words = ["bind", "native/tiny.h", "--out", "src/tiny.mos"];
    let said = folder.run(&words).ended(0);
    let wanted = "`src/tiny.mos` has 1 declaration for `native/tiny.h`, nothing to check\n\
                  1 is left out. The end of the text says why\n";
    assert_eq!(said, wanted);
    let text = folder.read("src/tiny.mos");
    // Relative to the module.
    assert!(
        text.contains("export extern c \"./../native/tiny.h\" {"),
        "{text}"
    );
    assert!(
        text.contains("func tiny_add(a: int, b: int) -> int"),
        "{text}"
    );
    folder.run(&["fmt", "--check", "src/tiny.mos"]).ended(0);
    // The same again changes nothing, and what somebody has changed stays.
    folder.run(&words).ended(0);
    folder.write("src/tiny.mos", "// mine\n");
    let said = folder.run(&words).ended(2);
    assert!(
        said.starts_with("error: `src/tiny.mos` is there already"),
        "{said}"
    );
    assert_eq!(folder.read("src/tiny.mos"), "// mine\n");
}

/// The name in the declarations is relative to their module, as `mosaic build` looks for it.
#[test]
fn a_script_of_the_package() {
    let folder = Folder::package("app Small {\n  Text(\"{twice(2)}\")\n}\n");
    folder.write("ui/twice.js", "export const twice = n => n * 2;\n");
    let types = "export declare function twice(n: number): number;\n";
    folder.write("ui/twice.d.ts", types);
    let words = ["bind", "./ui/twice.js", "--out", "src/twice.mos"];
    folder.run(&words).ended(0);
    let text = folder.read("src/twice.mos");
    assert!(text.contains("extern js \"./../ui/twice.js\""), "{text}");
}

#[test]
fn declarations_for_other_programs() {
    let Some(folder) = folder() else { return };
    let json = folder.run(&["bind", "native/tiny.h", "--json"]).json(0);
    let text = json.at("text").and_then(|text| text.as_str()).unwrap();
    assert!(text.contains("extern c \"./tiny.h\""), "{text}");
    let left_out = json.at("left_out").map(ToString::to_string).unwrap();
    assert!(left_out.contains("\"name\":\"tiny_old\""), "{left_out}");
}

#[test]
fn what_is_missing() {
    let folder = Folder::package("");
    let said = folder.run(&["bind", "marked"]).ended(3);
    let wanted = "error: the package `marked` isn't there\n  Install it in the project: `npm install marked`.\n";
    assert!(said.starts_with(wanted), "{said}");
    let said = folder.run(&["bind"]).ended(2);
    let wanted = "error: `mosaic bind` needs a <library>\n";
    assert!(said.starts_with(wanted), "{said}");
    let said = folder.run(&["bind", "marked", "--close", "x"]).ended(2);
    assert!(said.starts_with("error: `x` needs a `=`"), "{said}");
}
