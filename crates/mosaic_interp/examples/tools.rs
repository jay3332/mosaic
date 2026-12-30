//! How long tools wait for a program: `cargo run --release -p mosaic_interp --example tools`.

#[path = "../tests/common/mod.rs"]
mod common;

use std::hint::black_box;
use std::rc::Rc;
use std::time::Instant;

use mosaic_base::SourceMap;
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Action, Limits, Session, Setup, TestOptions, explore, run_tests};

const LIST: &str = r#"
component Line {
  property name: string
  state count: int = 0
  Row(gap: 8px, pad: 4px) {
    Text("$name: $count")
    Button(label: "Add to $name", on click => count += 1) { "+" }
  }
}
component App {
  state is_open = false
  Column(width: 300px) {
    Button(on click => is_open = !is_open) { "Open" }
    if is_open { Text("Hello") }
    for i in 0..<100 key i { Line(name: "line $i") }
  }
}
import std.ui.{Button}
"#;

/// The least time of a few runs, in ms.
fn time<T>(what: &str, count: usize, mut run: impl FnMut() -> T) {
    let mut least = f64::INFINITY;
    for _ in 0..count {
        let start = Instant::now();
        black_box(run());
        least = least.min(start.elapsed().as_secs_f64() * 1000.0);
    }
    println!("{what:44} {least:9.3} ms");
}

fn main() {
    let program = Rc::new(common::lower(LIST));
    let start = || {
        let setup = Setup::default();
        let world = Box::new(Memory::default());
        Session::start(program.clone(), world, setup, common::options()).expect("it starts")
    };
    time("start a session, 100 lines", 20, start);
    let click: Action = r#"click button "Add to line 50""#.parse().expect("an action");
    let mut session = start();
    time("click", 100, || session.act(&click));
    session.trace();
    time("click, noting everything", 100, || {
        let done = session.act(&click);
        (done, session.take_turns())
    });
    let mut session = start();
    time("tree", 20, || session.tree());
    time("picture", 20, || session.picture());
    time("problems", 5, || session.problems(false));
    time("snapshot", 20, || session.snapshot());
    let state = session.snapshot();
    time("restore", 20, || session.restore(&state).is_ok());

    let mut source = LIST.to_owned();
    for i in 0..400 {
        source += &format!(
            "test \"t{i}\" {{\n  let view = render App()\n  view.find(.button, \"Open\").click()\n  \
             expect view.has(.text, \"Hello\")\n}}\n"
        );
    }
    let tests = common::lower(&source);
    let mut sources = SourceMap::new();
    sources.add("app.mos", source.as_str());
    for threads in [1, 4] {
        let options = TestOptions {
            threads,
            ..TestOptions::default()
        };
        let report = run_tests(&tests, &sources, &options, &mut |_| {});
        assert_eq!(report.failed(), 0, "{}", report.to_text());
        let each = report.time.as_secs_f64() * 1000.0 / report.results.len() as f64;
        println!("a test, {threads} at the same time {each:27.3} ms");
    }

    let limits = Limits {
        states: 100,
        pictures: false,
        problems: false,
        ..Limits::default()
    };
    let world = || -> Box<dyn mosaic_interp::platform::Platform> { Box::new(Memory::default()) };
    let start = Instant::now();
    let found = explore(
        &program,
        &world,
        &Setup::default(),
        &common::options(),
        &limits,
    )
    .expect("it can be explored");
    let time = start.elapsed().as_secs_f64();
    println!(
        "explored {} states with {} moves in {time:.2} s",
        found.states.len(),
        found.edges.len()
    );
}
