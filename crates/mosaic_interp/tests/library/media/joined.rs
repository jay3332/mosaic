//! The rules of players and sounds are tested with recordings that a test plays. `tape` is private, so `rules.mos` and the module of the library
//! become one program, as for sockets.

use std::fs;
use std::path::PathBuf;

/// `std/core/media.mos` and `rules.mos` as one program.
pub fn media_rules() -> String {
    let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let read = |path: &str| fs::read_to_string(root.join(path)).expect("a file");
    let library = read("std/core/media.mos");
    let rules = read("crates/mosaic_interp/tests/library/media/rules.mos");
    let mut text = String::new();
    let mut lines = library.lines();
    while let Some(line) = lines.next() {
        if line.starts_with("import core.tasks") {
            text += "import std.tasks.{until}";
        } else if line.starts_with("import core.") {
            // Programs have the services anyway.
        } else if line.contains("intrinsic func") {
            text += &line.replace("intrinsic func", "func");
            // `tape` stays the default of a program, so its functions need bodies here.
            text += match line.rsplit_once(") -> ") {
                _ if line.ends_with('(') => "",
                Some((_, "Heard")) => {
                    " {\n    await until(() => level < 0%)\n    return Heard(.silent)\n  }"
                }
                Some((_, "bool")) => " = true",
                Some((_, "Duration")) => " = 0ms",
                Some((_, "image")) => " = image.pixels([0, 0, 0, 0], width: 1)",
                Some((_, "News")) => {
                    " {\n    await until(() => last < 0)\n    return News(.ready)\n  }"
                }
                _ => " {}",
            };
        } else {
            text += line;
            // The end of the only one with a line for each parameter.
            if line == "    has_next: bool," {
                text += "\n  ) {}";
                lines.next();
            }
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
pub fn media_rules_file() -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let file = folder.join("media_rules.mos");
    // Others may write it at the same time, and nobody may read a half of it.
    let own = folder.join(format!("media_rules.{}", std::process::id()));
    fs::write(&own, media_rules()).expect("a file");
    fs::rename(&own, &file).expect("a file");
    file
}
