//! Reads the script of a program back from its text.
//!
//! [`print::case`](crate::print::case) writes the script of a program as its test. What it writes
//! for each step, [`script`] understands again, so that the programs of the corpus can also run in
//! a backend that only takes input.

use super::report::unquoted;
use crate::ui::Action;

/// The roles that scripts look for.
const ROLES: &[&str] = &[
    "button",
    "checkbox",
    "switch",
    "text_field",
    "heading",
    "link",
    "slider",
    "radio",
    "tab",
];

/// The keys that scripts press.
const KEYS: &[&str] = &[
    "enter",
    "escape",
    "tab",
    "space",
    "backspace",
    "delete",
    "up",
    "down",
    "left",
    "right",
    "home",
    "end",
    "page_up",
    "page_down",
];

/// The steps of the first test in a text, if there is one and it renders `App()`. A statement that
/// is no step of a script is an [`Action::Raw`].
pub fn script(source: &str) -> Option<Vec<Action>> {
    let mut lines = source.lines().skip_while(|line| !line.starts_with("test "));
    lines.next()?;
    let mut steps = Vec::new();
    let mut is_shown = false;
    for line in lines
        .take_while(|line| !line.starts_with('}'))
        .map(str::trim)
    {
        if line.contains("render App()") {
            is_shown = true;
        } else if !line.is_empty() && !line.starts_with("//") && line != "let clock = TestClock()" {
            steps.push(step(line).unwrap_or_else(|| Action::Raw(line.into())));
        }
    }
    is_shown.then_some(steps)
}

fn step(line: &str) -> Option<Action> {
    if let Some(rest) = line.strip_prefix("view.find_all(.") {
        let (role, rest) = known(rest, ROLES)?;
        let at = rest.strip_prefix(")[")?.strip_suffix("].click()")?;
        return Some(Action::ClickAt(role, at.parse().ok()?));
    }
    if let Some(rest) = line.strip_prefix("view.find(.") {
        let (role, rest) = known(rest, ROLES)?;
        let (label, rest) = text(rest.strip_prefix(", ")?)?;
        if rest == ").click()" {
            return Some(Action::Click(role, label));
        }
        let (typed, rest) = text(rest.strip_prefix(").type(")?)?;
        return (role == "text_field" && rest == ")").then_some(Action::Type(label, typed));
    }
    if let Some(rest) = line.strip_prefix("clock.advance(") {
        return Some(Action::Advance(rest.strip_suffix("ms)")?.parse().ok()?));
    }
    if let Some(rest) = line.strip_prefix("view.resize(") {
        let (width, height) = rest.strip_suffix("px)")?.split_once("px, ")?;
        return Some(Action::Resize(width.parse().ok()?, height.parse().ok()?));
    }
    if let Some(rest) = line.strip_prefix("view.press(.") {
        let (key, rest) = known(rest, KEYS)?;
        return (rest == ")").then_some(Action::Press(key));
    }
    if let Some(rest) = line.strip_prefix("print(\"value: ${view.find(.text_field, ") {
        let (label, rest) = text(rest)?;
        return (rest == ").value}\")").then_some(Action::Value(label));
    }
    match line {
        "print(\"text: ${view.text.words().join(\" \")}\")" => Some(Action::Text),
        "print(\"spoken: ${view.spoken.join(\" | \")}\")" => Some(Action::Spoken),
        _ => None,
    }
}

/// The name that a text starts with, if it is one of these, and what follows it.
fn known<'a>(line: &'a str, names: &[&'static str]) -> Option<(&'static str, &'a str)> {
    let end = line.find(|c: char| !c.is_ascii_lowercase() && c != '_')?;
    let (name, rest) = line.split_at(end);
    Some((names.iter().find(|n| **n == name)?, rest))
}

/// The string literal that a text starts with, and what follows it.
fn text(line: &str) -> Option<(String, &str)> {
    let mut is_escaped = false;
    let end = line.char_indices().skip(1).find(|(_, c)| {
        let is_end = *c == '"' && !is_escaped;
        is_escaped = *c == '\\' && !is_escaped;
        is_end
    })?;
    let (literal, rest) = line.split_at(end.0 + 1);
    Some((unquoted(literal)?, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_that_is_printed_can_be_read() {
        let case = crate::make::interface(7, crate::make::Settings::default());
        let steps = [
            Action::Click("button", "a \"b\" \\".into()),
            Action::ClickAt("switch", 3),
            Action::Type("L$x".into(), "é\n\u{1f600}\t".into()),
            Action::Advance(15.0),
            Action::Resize(300.0, 700.0),
            Action::Text,
            Action::Spoken,
            Action::Press("enter"),
            Action::Value(String::new()),
            Action::Raw("expect view.is_there".into()),
        ];
        let written = crate::print::script(&case.program, case.app, &steps);
        let read = script(&written.replace("render ", "render App() //")).expect("a script");
        assert_eq!(format!("{read:?}"), format!("{steps:?}"));
    }

    #[test]
    fn a_text_without_a_test_has_no_script() {
        assert!(script("func main() {}\n").is_none());
        assert!(script("test \"a\" {\n  expect 1 == 1\n}\n").is_none());
    }
}
