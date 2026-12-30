//! The rules of `Socket` are tested with connections that a test plays. The service for these, `wire`, is private, so the tests in `rules.mos` have to be in
//! the module of the library, and tests of a module of the library aren't run. So this makes a program of both.

use std::fs;
use std::path::PathBuf;

/// `std/core/sockets.mos` and `rules.mos` as one program.
pub fn socket_rules() -> String {
    let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let read = |path: &str| fs::read_to_string(root.join(path)).expect("a file");
    let library = read("std/core/sockets.mos");
    let rules = read("crates/mosaic_interp/tests/library/sockets/rules.mos");
    let mut text = String::new();
    for line in library.lines() {
        // Programs have the services anyway, and nothing that is `intrinsic`: then the functions of `wire` are open.
        if line.contains("intrinsic func settle()") {
            text += "  private func settle() {}";
        } else if !line.starts_with("import core.") {
            text += &line.replace("intrinsic func", "func");
        } else if line.contains("core.tasks") {
            text += "import std.tasks.{first, until}";
        }
        text.push('\n');
    }
    assert!(text.contains("import std.tasks"));
    text.push('\n');
    text += &rules;
    // Files of the library know names that a program imports.
    let imports = mosaic_check::imports_for(&text);
    text + "\n" + &imports
}

/// The same as a file.
#[allow(dead_code, reason = "not everybody wants a file")]
pub fn socket_rules_file() -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let file = folder.join("socket_rules.mos");
    // Others may write it at the same time, and nobody may read a half of it.
    let own = folder.join(format!("socket_rules.{}", std::process::id()));
    fs::write(&own, socket_rules()).expect("a file");
    fs::rename(&own, &file).expect("a file");
    file
}
