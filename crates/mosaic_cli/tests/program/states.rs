//! `mosaic states`: which states a component can be in.

use mosaic_base::json::Json;

use crate::common::Folder;

const DOOR: &str = "\
service keys {
  async func ask() -> bool
}
enum Step {
  case shut
  case asking
  case open
}
export component Door {
  event opened()
  consume keys
  state step: Step = .shut
  async func ask() {
    step = .asking
    if await keys.ask() {
      step = .open
      opened()
    } else {
      step = .shut
    }
  }
  Column {
    match step {
      case shut => Button(\"Open\", on click => ask())
      case asking => Text(\"Who is there?\")
      case open => Text(\"Come in\")
    }
  }
}
import std.ui.{Button}
";

#[test]
fn lists_all_states() {
    let folder = Folder::package(DOOR);
    let text = folder.run(&["states", "Door"]).ended(0);
    let has = |line: &str| assert!(text.contains(line), "{line}:\n{text}");
    has("Door  src/main.mos:9:18\n3 states, starts in 1\n");
    has("\n1  step is .shut\n   click button \"Open\"  → 2, calls keys.ask\n");
    has("\n2  step is .asking, waits for keys.ask\n");
    has("   keys.ask answers true  → 3, sends opened  src/main.mos:15:8\n");
    has("\nnothing leads out of 3\nthere are no others\n");
}

#[test]
fn says_it_to_programs() {
    let folder = Folder::package(DOOR);
    let answer = folder.run(&["states", "src/main.mos", "--json"]).json(0);
    let states = answer.at("states").and_then(Json::as_arr);
    assert_eq!(states.map(<[Json]>::len), Some(3), "{answer}");
    let text = |path: &str| answer.at(path).and_then(Json::as_str);
    assert_eq!(text("states.1.waits.0.what"), Some("keys.ask"));
    assert_eq!(text("steps.0.cause"), Some("click button \"Open\""));
    assert_eq!(answer.at("dead_ends.0").and_then(Json::as_i64), Some(3));
}

#[test]
fn draws_them() {
    let folder = Folder::package(DOOR);
    let drawing = folder.run(&["states", "Door", "--as", "mermaid"]).ended(0);
    assert!(drawing.starts_with("stateDiagram-v2\n"), "{drawing}");
    let drawing = folder.run(&["states", "Door", "--as", "dot"]).ended(0);
    assert!(drawing.starts_with("digraph "), "{drawing}");
    let refused = folder
        .run(&["states", "Door", "--as", "dot", "--json"])
        .json(2);
    assert!(
        refused
            .to_string()
            .contains("Leave out `--as` or `--json`."),
        "{refused}"
    );
}

#[test]
fn an_app_has_none() {
    let app = "\napp Home {\n  window Main(title: \"Home\") { Door() }\n}\n";
    let folder = Folder::package(&(DOOR.to_owned() + app));
    let refused = folder.run(&["states", "src/main.mos"]).ended(2);
    assert!(
        refused.contains("components have states") && refused.contains("`Door`"),
        "{refused}"
    );
}

/// A click can first take the focus from the field, so the prover doesn't know for sure that the button is still off then.
#[test]
fn says_what_is_not_certain() {
    let source = "\
export component Post {
  state text = \"\"
  state left = false
  state is_sent = false
  Column {
    TextInput(value: text, label: \"Text\", on change(now) => text = now, on blur => left = true)
    Button(\"Send\", disabled: true, on click => is_sent = true)
  }
}
import std.ui.{Button}
";
    let sends = |source: &str| -> Vec<String> {
        let text = Folder::package(source).run(&["states", "Post"]).ended(0);
        let lines = text.lines().filter(|line| line.contains("click button"));
        lines.map(str::to_owned).collect()
    };
    let perhaps = sends(source);
    assert!(
        !perhaps.is_empty() && perhaps.iter().all(|line| line.contains(", perhaps")),
        "{perhaps:?}"
    );
    assert_eq!(
        sends(&source.replace(", on blur => left = true", "")),
        [""; 0]
    );
}
