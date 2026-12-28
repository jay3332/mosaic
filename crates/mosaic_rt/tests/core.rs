//! The tests of the core in `crates/mosaic_c/runtime/tests`, with the real scene behind them instead of the one that they bring along.
//!
//! What those print that is about the order of things must be the same here: what has been made and removed, tasks, watches, lists and
//! computed values.

mod common;

use common::{checked, command, output, program, same};

/// What the core's own tests print, as it is with the real scene: the stand-in also says when the focus moves. Its messages are its own, and it
/// counts turns in its own way.
fn compared(text: &str) -> String {
    let lines = text.lines().filter(|line| !line.starts_with("  focus to "));
    lines
        .map(|line| match line.strip_prefix("stopped: ") {
            Some(rest) => format!("stopped: {}\n", rest.split(':').next().unwrap_or(rest)),
            None => format!("{line}\n"),
        })
        .collect()
}

fn expected(name: &str) -> String {
    let file = common::core().join(format!("tests/expected/{name}.txt"));
    compared(&std::fs::read_to_string(file).expect("the core has what its tests print"))
}

/// `with_valgrind` for those that are over soon also when they are fifty times as slow.
fn run(name: &str, with_valgrind: bool) {
    let core = common::core().join("tests");
    let Some(built) = program(&core.join(format!("{name}.c"))) else {
        return;
    };
    let found = output(name, &command(&built).output().expect("it starts"));
    same(name, &expected(name), &compared(&found));
    if with_valgrind && common::has("valgrind") {
        let found = output(name, &checked(&built).output().expect("it starts"));
        same(name, &expected(name), &compared(&found));
    }
}

#[test]
fn keyed() {
    run("keyed", false);
}

#[test]
fn tasks() {
    run("tasks", true);
}

#[test]
fn views() {
    run("views", true);
}

#[test]
fn turns() {
    run("turns", true);
}

#[test]
fn flow() {
    run("flow", true);
}

#[test]
fn edges() {
    run("edges", false);
}

/// Small programs that print what happens, each in a process of its own.
#[test]
fn order() {
    let core = common::core().join("tests");
    let Some(built) = program(&core.join("order.c")) else {
        return;
    };
    let mut found = String::new();
    for case in 0.. {
        let done = command(&built)
            .arg(case.to_string())
            .output()
            .expect("it starts");
        let text = output("order", &done);
        if text == "end\n" {
            break;
        }
        found += &format!("# {case}\n{text}");
    }
    same("order", &expected("order"), &compared(&found));
}

/// The library is an owner of the pictures that nodes show, until they show others or go.
#[test]
fn pictures() {
    own("pictures");
}

/// What a node shows until the picture is decoded that it should show, in whatever order they come.
#[test]
fn late() {
    own("late");
}

/// Runs a program of this library.
fn own(name: &str) {
    let source = std::path::Path::new(common::CRATE).join(format!("tests/c/{name}.c"));
    let Some(built) = program(&source) else {
        return;
    };
    let found = output(name, &command(&built).output().expect("it starts"));
    common::expect(name, &found);
    if common::has("valgrind") {
        let found = output(name, &checked(&built).output().expect("it starts"));
        common::expect(name, &found);
    }
}
