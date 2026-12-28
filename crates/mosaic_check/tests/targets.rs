//! What is left of a program when it is made for one target.

mod common;

use common::{check_all, project};
use mosaic_base::{Severity, Symbol};
use mosaic_ir::Program;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::validate::{Stage, assert_valid};

const PROGRAM: &str = r#"
component Web { Text("web") }
component Phone { Text("phone") }
component Desk { Text("desk") }
component Other { Text("other") }
component Inside {
  property is_phone: bool
  if is_phone { Phone() }
}

func on_web() -> string = "on the web"
func on_phone() -> string = "on a phone"
func elsewhere() -> string = "elsewhere"
func words() -> string needs { system } = match system.platform() {
  case "web" => on_web()
  case "ios" | "android" => on_phone()
  case _ => elsewhere()
}

component Page {
  consume system
  state said = ""
  Column {
    if system.platform() == "web" { Row { Web() } }
    match system.platform() {
      case "ios" | "android" => Inside(is_phone: true)
      case "web" => Text("web")
      case _ => Row { Desk() }
    }
    if system.platform() is "ios" && said != "" { Other() }
    Button(on click => said = words()) { "Say" }
  }
}

app Example {
  window Main { Page() }
}
import std.ui.{Button}
"#;

fn made_for(source: &str, target: Option<&str>) -> Program {
    let checked = check_all(&project(source));
    let mut found = checked.diagnostics.iter();
    let error = found.find(|d| d.severity == Severity::Error);
    assert!(error.is_none(), "{error:#?}");
    let options = MonoOptions {
        target: target.map(Symbol::new),
        ..MonoOptions::app()
    };
    let program = mono_with(checked.program, &options).expect("the program is right");
    assert_valid(&program, Stage::Mono);
    program
}

/// The components and functions that a program has, of these.
fn has(program: &Program) -> String {
    let comps = ["Web", "Phone", "Desk", "Other"];
    let funcs = ["on_web", "on_phone", "elsewhere"];
    let comps = comps.into_iter().filter(|name| {
        let mut all = program.comps.iter();
        all.any(|comp| comp.name == *name)
    });
    let funcs = funcs.into_iter().filter(|name| {
        let mut all = program.funcs.iter();
        all.any(|func| func.name == *name)
    });
    comps.chain(funcs).collect::<Vec<_>>().join(" ")
}

#[test]
fn only_what_runs_there() {
    for (target, expected) in [
        (None, "Web Phone Desk Other on_web on_phone elsewhere"),
        (Some("web"), "Web on_web"),
        (Some("ios"), "Phone Other on_phone"),
        (Some("android"), "Phone on_phone"),
        (Some("linux"), "Desk elsewhere"),
    ] {
        assert_eq!(has(&made_for(PROGRAM, target)), expected, "{target:?}");
    }
}

const PRETEND: &str = r#"
service Pretend for system {
  func platform() -> string = "ios"
  func language() -> string = "en"
}
"#;

#[test]
fn a_system_of_ones_own_can_say_something_else() {
    let program = PROGRAM.replace(
        "app Example {",
        "app Example {\n  provide system = Pretend()",
    );
    let all = "Web Phone Desk Other on_web on_phone elsewhere";
    assert_eq!(
        has(&made_for(&format!("{program}{PRETEND}"), Some("web"))),
        all
    );
}

/// A finished program has no tests, so what they pretend doesn't matter there.
#[test]
fn a_system_that_only_tests_make() {
    let test = r#"
test "on a phone" {
  let system = Pretend()
  let page = render Page() with { system }
  expect page.text.contains("phone")
}
import std.ui.{Page}
"#;
    let program = format!("{PROGRAM}{PRETEND}{test}");
    assert_eq!(has(&made_for(&program, Some("web"))), "Web on_web");
}
