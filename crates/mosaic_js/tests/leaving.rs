//! How views go away, from the program through the generator to a real browser: `exit` is worked out once more as they leave.

mod common;

use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_js::{Entry, Options, generate};

/// The handler that takes something away also says where to. What `for` gives keeps the value that it had last, and so does code that stops then.
const APP: &str = r#"
struct Mail { name: string, paint: Color }
component Main {
  state goes = 0px
  state mails = [Mail("one", #ff0000), Mail("two", #0000ff)]
  func remove(to: px) {
    goes = to
    mails = [mails[1]]
  }
  Column(pad_x: 150px) {
    if mails.count > 1 {
      Row(size: 10px, background: #ff00ff, exit: Transition(opacity: 100%, offset_x: 1px * (100 / (mails.count - 1)), motion: curve(1s, 0.0, 0.0, 1.0, 1.0)))
    }
    for mail in mails key mail.name {
      Row(
        id: mail.name,
        size: 100px,
        background: mail.paint,
        exit: Transition(opacity: 100%, offset_x: if mail.name == "one" { goes } else { 0px }, motion: curve(1s, 0.0, 0.0, 1.0, 1.0)),
      ) {
        Row(
          size: 20px,
          background: #00ff00,
          exit: Transition(opacity: 100%, offset_x: goes, motion: curve(1s, 0.0, 0.0, 1.0, 1.0), with_parent: true),
        )
      }
    }
    Row {
      Button(on click => remove(140px)) { "Archive" }
      Button(on click => remove(-140px)) { "Delete" }
    }
  }
}

app Mails {
  title = "Mails"
  window Main(width: 400px, height: 600px) { Main() }
}
import std.style.{curve}
import std.ui.{Button}
"#;

#[test]
fn a_view_knows_why_it_goes() {
    if !common::has_browser() {
        return;
    }
    let project = Project::single("mails.mos", APP.to_owned());
    let mut checked = mosaic_check::check(&project);
    let shown: String = (checked.diagnostics.iter())
        .filter(|found| found.is_error())
        .map(|found| mosaic_base::render::text(project.sources(), found, false))
        .collect();
    assert!(checked.is_ok(), "{shown}");
    mosaic_check::start(&project, &mut checked).expect("an app");
    let program = mono_with(checked.program, &MonoOptions::app()).expect("a program that ends");
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/leaving/leaving.js");
    for (name, level, options) in [
        ("leaving_dev", OptLevel::Dev, Options::dev(Entry::App)),
        ("leaving", OptLevel::Release, Options::release(Entry::App)),
    ] {
        let passes = OptOptions {
            level,
            ..Default::default()
        };
        let output = generate(&opt(program.clone(), &passes), None, &options)
            .unwrap_or_else(|missing| panic!("{missing:?}"));
        let folder = common::folder(name);
        for file in &output.files {
            std::fs::write(folder.join(&file.path), &file.text).expect("a file for a test");
        }
        common::node(&folder, script, &[]);
    }
}
