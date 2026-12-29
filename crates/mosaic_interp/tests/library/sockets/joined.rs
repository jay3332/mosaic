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
    text + "\n" + &rules
}
