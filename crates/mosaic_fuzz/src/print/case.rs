//! The test that a program runs in.

use std::fmt::Write;

use super::{program, string_literal};
use crate::ast::Program;
use crate::make::Case;
use crate::ui::Action;

/// The text of a program, and its script as a `test`.
pub fn case(case: &Case) -> String {
    format!(
        "{}\n{}",
        program(&case.program),
        script(&case.program, case.app, &case.script)
    )
}

/// A script as a `test` block for a component without properties. It prints as [`crate::machine`]
/// does.
pub fn script(program: &Program, app: usize, script: &[Action]) -> String {
    let app = program.name(program.parts[app].name);
    let mut out = String::from("test \"script\" {\n");
    let has_clock = script.iter().any(|a| {
        matches!(a, Action::Advance(_)) || matches!(a, Action::Raw(text) if text.contains("clock."))
    });
    let has_view = script.iter().any(|a| !matches!(a, Action::Advance(_)));
    if has_clock {
        out.push_str("  let clock = TestClock()\n");
    }
    let start = if has_view { "let view = " } else { "" };
    let with = if has_clock { " with { clock }" } else { "" };
    let _ = writeln!(out, "  {start}render {app}(){with}");
    for action in script {
        let _ = match action {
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
    }
    out.push_str("}\n");
    out
}
