//! The test that a program runs in.

use std::fmt::Write;

use super::{program, string_literal};
use crate::ast::Program;
use crate::make::{Case, Watch};
use crate::ui::Action;

/// What stands before a line that says what is on the screen. No program prints it.
pub const SEEN: char = '\u{f8f2}';

/// Says everything that a test can know about each view, on one line. What has no role of its own is found as `generic`.
const LOOK_AROUND: &str = r#"
func look_around<E>(view: TestView<E>) needs {} {
  var all: List<string> = []
  for role in Role.cases {
    for found in view.find_all(role) {
      let words = json.encode((found.label, found.value, found.text))
      let flags = json.encode((found.checked, found.selected, found.disabled, found.focused))
      all.push("${role.name} $words $flags ${json.encode(found.bounds)} ${json.encode(found.shown)}")
    }
  }
  print("\u{f8f2}${all.join(" | ")}")
}
"#;

/// The text of a program, and its script as a `test`.
pub fn case(case: &Case) -> String {
    let look = match case.watch {
        Watch::Nothing => "",
        Watch::Views | Watch::Moving => LOOK_AROUND,
    };
    format!(
        "{}\n{}{}",
        program(&case.program),
        watched(&case.program, case.app, &case.script, case.watch),
        look
    )
}

/// A script as a `test` block for a component without properties. It prints as [`crate::machine`]
/// does.
pub fn script(program: &Program, app: usize, script: &[Action]) -> String {
    watched(program, app, script, Watch::Nothing)
}

fn watched(program: &Program, app: usize, script: &[Action], watch: Watch) -> String {
    let is_moving = watch == Watch::Moving;
    let app = program.name(program.parts[app].name);
    let mut out = String::from("test \"script\" {\n");
    let has_clock = is_moving
        || script.iter().any(|a| {
            matches!(a, Action::Advance(_))
                || matches!(a, Action::Raw(text) | Action::Given(_, text) if text.contains("clock."))
        });
    let has_view = watch != Watch::Nothing
        || script
            .iter()
            .any(|a| !matches!(a, Action::Advance(_) | Action::Given(..)));
    if has_clock {
        out.push_str("  let clock = TestClock()\n");
    }
    let mut with = Vec::new();
    if has_clock {
        with.push("clock");
    }
    for action in script {
        if let Action::Given(service, implementation) = action
            && !with.contains(service)
        {
            let _ = writeln!(out, "  let {service} = {implementation}");
            with.push(service);
        }
    }
    if is_moving {
        with.push("motion: true");
    }
    let start = if has_view { "let view = " } else { "" };
    let with = match with.is_empty() {
        true => String::new(),
        false => format!(" with {{ {} }}", with.join(", ")),
    };
    let _ = writeln!(out, "  {start}render {app}(){with}");
    let look = match watch {
        Watch::Nothing => "",
        Watch::Views => "  look_around(view)\n",
        // Shorter than what the library's motions take, so that most are seen under way.
        Watch::Moving => "  look_around(view)\n  clock.advance(48ms)\n  look_around(view)\n",
    };
    let picture = |name: &str| match watch {
        Watch::Nothing => String::new(),
        _ => format!(
            "  print(\"{}picture ${{view.matches_picture(\"{name}\")}}\")\n",
            "\\u{f8f2}"
        ),
    };
    out.push_str(&picture("first"));
    out.push_str(look);
    for action in script {
        let _ = match action {
            Action::Given(..) => continue,
            Action::Click(role, label) => writeln!(
                out,
                "  view.find(.{role}, {}).click()",
                string_literal(label)
            ),
            Action::ClickAt(role, at) => writeln!(out, "  view.find_all(.{role})[{at}].click()"),
            Action::Type(label, text) => {
                writeln!(
                    out,
                    "  view.find(.text_field, {}).type({})",
                    string_literal(label),
                    string_literal(text)
                )
            }
            Action::Advance(time) => writeln!(out, "  clock.advance({time}ms)"),
            Action::Resize(width, height) => writeln!(out, "  view.resize({width}px, {height}px)"),
            Action::Text => writeln!(out, "  print(\"text: ${{view.text.words().join(\" \")}}\")"),
            Action::Spoken => writeln!(out, "  print(\"spoken: ${{view.spoken.join(\" | \")}}\")"),
            Action::Press(key) => writeln!(out, "  view.press(.{key})"),
            Action::Value(label) => {
                writeln!(
                    out,
                    "  print(\"value: ${{view.find(.text_field, {}).value}}\")",
                    string_literal(label)
                )
            }
            Action::Raw(text) => writeln!(out, "  {}", text.replace('\n', "\n  ")),
        };
        out.push_str(look);
    }
    out.push_str(&picture("last"));
    out.push_str("}\n");
    out
}
