//! What gestures, drawings, specs and explorations are made of: it is read, found and renamed like everything else.

use mosaic_base::json::Json;

use crate::client::{Session, apply, list, slice, text};
use crate::reading::colored;

const MAIN: &str = r##"/// Held for a while.
gesture Hold(after: int = 3) {
  event done(place: Point)
  state start = Point(0px, 0px)
  when idle {
    on pointer_down(p) => { start = p.position; go held }
  }
  when held {
    on pointer_move { claim(); if after > 2 { go idle } }
    on pointer_up { done(start); go idle }
  }
}

enum Step { case open, case paid(by: string) }

component Pay {
  property note: string = ""
  state step: Step = .open
  Column {
    Button("Pay", on click => step = .paid(by: "me"))
    Text(note, use Hold(on done(_) => step = .open))
  }
  spec {
    given note != ""
    assert forall v in self.descendants { v.left >= 0px && v.inside(self) }
    assert forall s in self.states { s.step == .open || s.reaches(.paid) }
    assert forall s in self.states { s is .paid || s.reaches(.open) }
    budget self.update_time <= 1ms
  }
}

/// A ring.
draw Ring(width: px = 2px, tint: Color = #ff0000) {
  func paint(canvas: Canvas, size: Size) {
    let center = Point(size.width / 2, size.height / 2)
    canvas.stroke_circle(center, radius: size.width / 2, stroke: Stroke(width, tint))
  }
}

explore Pay {
  vary note in ["a", "b"]
  vary dark in [true, false]
  across self.width in [320px, 640px]
  judge contrast && balance
}
import std.drawing.{Canvas, Point, Size, Stroke}
import std.input.{claim}
import std.ui.{Button}
"##;

/// A session with the text above, which is right.
fn session() -> Session {
    let mut session = Session::new(MAIN);
    let codes = session.codes();
    assert!(
        codes.iter().all(|code| code.starts_with("spec.")),
        "{codes:?}"
    );
    session
}

fn hover(session: &mut Session, part: &str) -> String {
    let answer = session.at("hover", part);
    assert!(answer != Json::Null, "nothing about {part}");
    text(&answer, "contents.value").to_owned()
}

#[test]
fn hovers_show_how_it_is_written() {
    let mut session = session();
    for (part, wanted) in [
        (
            "use Ho‸ld(",
            "```mosaic\ngesture Hold(after: int = 3) {\n  event done(place: Point)\n}\n```\n\nHeld for a while.",
        ),
        (
            "draw Ri‸ng",
            "```mosaic\ndraw Ring(width: px = 2px, tint: Color = #ff0000)\n```\n\nA ring.",
        ),
        ("if aft‸er", "```mosaic\nafter: int = 3\n```\n\n*In `Hold`*"),
        ("go he‸ld", "```mosaic\nwhen held\n```\n\n*In `Hold`*"),
        (
            "reaches(.pa‸id)",
            "```mosaic\ncase paid(by: string)\n```\n\n*In `Step`*",
        ),
        ("s.‸step", "```mosaic\nstate step: Step\n```\n\n*In `Pay`*"),
    ] {
        assert_eq!(hover(&mut session, part), wanted, "{part}");
    }
}

#[test]
fn hovers_explain_facts() {
    let mut session = session();
    for (part, head, docs) in [
        // The first letter counts as well, though the dot touches it.
        ("v.‸left", "left: px", "left edge"),
        (
            "self.desc‸endants",
            "descendants: List<ViewFacts>",
            "any depth",
        ),
        ("v.ins‸ide(", "inside(v: ViewFacts) -> bool", "sticks out"),
        ("s.rea‸ches(.paid)", "reaches(case) -> bool", ".paid"),
        ("self.update_ti‸me", "update_time", "mosaic bench"),
        ("vary da‸rk", "dark", "dark version"),
    ] {
        let found = hover(&mut session, part);
        assert!(
            found.starts_with(&format!("```mosaic\n{head}")),
            "{part}: {found}"
        );
        assert!(found.contains(docs), "{part}: {found}");
    }
}

/// Renames, and gives the new text.
fn renamed(session: &mut Session, part: &str, name: &str) -> String {
    let at = session.place(part);
    let answer = session.ask("rename", vec![("position", at), ("newName", name.into())]);
    let answer = answer.unwrap_or_else(|error| panic!("{part}: {error}"));
    let edits = answer.get("changes").and_then(|all| all.get(&session.uri));
    apply(MAIN, list(edits.expect("edits"), ""))
}

#[test]
fn renaming_reaches_every_use() {
    let mut session = session();
    for (part, name, old, new, count) in [
        ("case pa‸id", "settled", "paid", "settled", 4),
        ("state st‸ep", "phase", " step", " phase", 3),
        ("s.st‸ep ==", "phase", "s.step", "s.phase", 1),
        ("when id‸le", "waiting", "idle", "waiting", 3),
        ("go he‸ld", "pressed", "held", "pressed", 2),
        ("property no‸te", "hint", "note", "hint", 4),
        ("event do‸ne", "ended", "done", "ended", 3),
        ("Hold(af‸ter", "times", "after", "times", 2),
        ("gesture Ho‸ld", "Press", "Hold", "Press", 2),
    ] {
        let after = renamed(&mut session, part, name);
        assert_eq!(MAIN.matches(old).count(), count, "{old}");
        assert_eq!(after.matches(new).count(), count, "{part}: {after}");
        assert!(!after.contains(old), "{part}: {after}");
        // The result means the same.
        session.replace(&after);
        let codes = session.codes();
        assert!(
            codes.iter().all(|code| code.starts_with("spec.")),
            "{part}: {codes:?}"
        );
        session.replace(MAIN);
    }
}

#[test]
fn definitions_of_phases_and_cases() {
    let mut session = session();
    for (part, line) in [("go he‸ld", 7), ("reaches(.pa‸id)", 13), ("vary no‸te", 16)] {
        let answer = session.at("definition", part);
        let place = &list(&answer, "")[0];
        let range = place.get("targetSelectionRange").or(place.get("range"));
        let start = range.and_then(|range| range.at("start.line"));
        assert_eq!(start.and_then(Json::as_i64), Some(line), "{part}: {answer}");
    }
}

#[test]
fn colors_say_what_words_are() {
    let mut session = session();
    let found = colored(&mut session);
    for (word, count) in [
        ("held:enumMember", 2),
        ("idle:enumMember", 3),
        ("start:state", 3),
        ("paid:enumMember", 4),
        ("Ring:component.declaration", 1),
        ("step:state", 4),
    ] {
        let with = found.iter().filter(|entry| entry.starts_with(word));
        assert_eq!(with.count(), count, "{word} in {found:?}");
    }
}

#[test]
fn the_outline_has_phases() {
    let mut session = session();
    let answer = session.about("documentSymbol");
    let hold = &list(&answer, "")[0];
    let parts = list(hold, "children").iter();
    let names: Vec<&str> = parts.map(|part| text(part, "name")).collect();
    assert_eq!(names, ["after", "done", "start", "when idle", "when held"]);
    let held = &list(hold, "children")[4];
    let whole = slice(MAIN, held.get("range").expect("a range"));
    assert!(
        whole.starts_with("held {") && whole.ends_with("go idle }"),
        "{whole}"
    );
}
