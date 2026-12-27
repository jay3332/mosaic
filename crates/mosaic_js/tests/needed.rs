//! What a page has of the library depends on the whole program: a control that adapts to what is around it brings nothing for places that it is
//! never in.

mod common;

use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{Optimize, Program};
use mosaic_js::{Entry, Options, generate};

/// The app of a file as a release build for the web has it, and its script.
#[track_caller]
fn compile(source: &str) -> (Program, String) {
    let project = Project::single("app.mos", source);
    let mut checked = mosaic_check::check(&project);
    let shown: String = (checked.diagnostics.iter())
        .filter(|found| found.is_error())
        .map(|found| mosaic_base::render::text(project.sources(), found, false))
        .collect();
    assert!(shown.is_empty(), "{shown}");
    mosaic_check::start(&project, &mut checked).unwrap_or_else(|found| panic!("{found:?}"));
    let wanted = MonoOptions {
        target: Some("web".into()),
        ..MonoOptions::app()
    };
    let program = mono_with(checked.program, &wanted).expect("a program that ends");
    let program = opt(program, &OptOptions::release(Optimize::Balanced));
    let output = generate(&program, None, &Options::release(Entry::App));
    let output = output.unwrap_or_else(|missing| panic!("{missing:?}"));
    let script = output.text("app.js").unwrap_or_default().to_owned();
    (program, script)
}

fn has(program: &Program, comp: &str) -> bool {
    program.comps.iter().any(|c| c.name.as_str() == comp)
}

const CONTROLS: [&str; 3] = [
    r#"Checkbox(label: "Agree", value: bind on)"#,
    r#"Switch(label: "Agree", value: bind on)"#,
    r#"Disclosure("More") { "All of it" }"#,
];

#[test]
fn a_control_alone_has_no_row() {
    for control in CONTROLS {
        let (program, _) = compile(&format!(
            "export component App {{\n  state on = false\n  Column {{\n    {control}\n    Text(\"$on\")\n  }}\n}}\n"
        ));
        assert!(!has(&program, "ListRow"), "{control}");
        assert!(program.contexts.iter().all(|c| c.name != "in_row_group"));
    }
}

/// `Home` could be on a page of its own, but its `Switch` has the same code as the one in the group.
#[test]
fn a_group_anywhere_brings_the_row() {
    let routes = r#"
app Test {
  route "/" => Home()
  route "/settings" => Settings()
}
component Home {
  state on = false
  Switch(label: "Agree", value: bind on)
}
component Settings {
  state on = false
  RowGroup { Switch(label: "Agree", value: bind on) }
}
"#;
    let behind = r#"
export component App {
  state on = false
  Column {
    Switch(label: "Agree", value: bind on)
    if on {
      RowGroup { Switch(label: "Send news", value: bind on) }
    }
  }
}
"#;
    for source in [routes, behind] {
        assert!(has(&compile(source).0, "ListRow"), "{source}");
    }
}

/// A row says that what is in it stands in no group.
#[test]
fn a_provide_of_the_usual_value_brings_nothing() {
    let (program, _) = compile(
        r#"
context dense: bool = false

component Mark {
  consume dense
  Text(if dense { "small mark" } else { "large mark" })
}

export component App {
  state count = 0
  Column {
    Mark()
    provide dense = false { Mark() }
    Button(on click => count += 1) { "$count" }
  }
}
"#,
    );
    assert!(program.contexts.iter().all(|c| c.name != "dense"));
    let text = mosaic_ir::print::program(&program);
    assert!(text.contains("large mark"), "{text}");
    assert!(!text.contains("small mark"), "{text}");
}
