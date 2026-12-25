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
";

#[test]
fn lists_all_states() {
    let folder = Folder::package(DOOR);
    let text = folder.run(&["states", "Door"]).ended(0);
    let has = |line: &str| assert!(text.contains(line), "{line}:\n{text}");
    has("Door  src/main.mos:9:18\n3 states, starts in 1\n");
    has("\n1  step is .shut\n   click button \"Open\"  → 2, calls keys.ask  src/main.mos:");
    has("\n2  step is .asking, waits for keys.ask\n");
    has("  → 3, sends opened  ");
    has("\nnothing leads out of 3\nthere are no others\n");
}

#[test]
fn says_it_to_programs() {
    let folder = Folder::package(DOOR);
    let answer = folder.run(&["states", "src/main.mos", "--json"]).json(0);
    assert_eq!(
        answer
            .at("states")
            .and_then(Json::as_arr)
            .map(<[Json]>::len),
        Some(3)
    );
    assert_eq!(answer.at("dead_ends.0").and_then(Json::as_i64), Some(3));
    assert_eq!(
        answer.at("steps.0.cause").and_then(Json::as_str),
        Some("click button \"Open\"")
    );
    let places = answer.at("steps.0.source").and_then(Json::as_str);
    assert!(
        places.is_some_and(|place| place.starts_with("src/main.mos:")),
        "{answer}"
    );
    let drawing = folder.run(&["states", "Door", "--as", "mermaid"]).ended(0);
    assert!(
        drawing.starts_with("stateDiagram-v2\n") && drawing.contains("\n  [*] --> s0\n"),
        "{drawing}"
    );
    assert!(
        folder
            .run(&["states", "Door", "--as", "dot"])
            .ended(0)
            .starts_with("digraph \"Door\" {\n")
    );
}

#[test]
fn says_what_has_no_states() {
    let app = "\napp Home {\n  window Main(title: \"Home\") { Door() }\n}\n";
    let folder = Folder::package(&(DOOR.to_owned() + app));
    let text = folder.run(&["states", "src/main.mos"]).ended(2);
    assert!(
        text.contains("components have states") && text.contains("`Door`"),
        "{text}"
    );
    let text = folder
        .run(&["states", "Door", "--as", "dot", "--json"])
        .ended(2);
    assert!(text.contains("Leave out `--as` or `--json`."), "{text}");
}
