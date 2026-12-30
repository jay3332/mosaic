//! What editors ask about components.

mod common;

use common::asked::Asked;
use mosaic_check::{DefinitionId, DefinitionKind as K};

const MAIN: &str = r#"
/// What the user listens to.
service player {
  /// The song that plays.
  state song: string? = none
  computed is_playing = song != none
  func play(name: string, volume: float = 1.0) { song = name }
}
/// How many columns there are.
context columns: int = 2

/// One song.
component Song {
  /// Its name.
  property name: string
  property is_big: bool = false
  /// The user wants to hear it.
  event play(name: string)
  consume columns
  state plays: int = 0
  computed title = "$name ${plays * columns}"
  func start() { plays += 1; play(name) }
  Row(on click => start(), pad: space.sm, when hovered { set opacity = 90% }, animate: motion.quick) {
    Text(title, font: if is_big { font.title } else { font.body })
  }
}

component Page {
  consume player
  state shown: List<string> = ["a", "b"]
  Column(gap: space.md) {
    provide columns = 3 {
      for name in shown key name {
        let label = name + "!"
        Song(label, is_big: player.is_playing, on play(song) => player.play(song, volume: 0.5))
      }
    }
    Button(on click { shown.push("c") }) { "More" }
  }
}
import std.ui.{Button}
"#;

fn asked() -> Asked {
    Asked::of(&format!("// file: main.mos{MAIN}"))
}

#[test]
fn members_are_definitions() {
    let asked = asked();
    let is = |around: &str, word: &str, kind: K, signature: &str, line: u32| {
        let found = asked.declared("main.mos", around, word);
        let place = format!("main.mos:{line}");
        assert_eq!(
            found,
            (kind, signature.into(), place),
            "`{word}` in `{around}`"
        );
    };
    is("consume player", "player", K::Service, "service player", 2);
    is(
        "consume columns",
        "columns",
        K::Context,
        "context columns: int",
        9,
    );
    is("plays * columns", "plays", K::Cell, "plays: int", 19);
    is("= \"$name", "name", K::Cell, "name: string", 14);
    is("Text(title", "title", K::Cell, "title: string", 20);
    is("click => start()", "start", K::Func, "func start()", 21);
    is("play(name) }", "play", K::Cell, "play", 17);
    is("Song(label", "Song", K::Component, "component Song", 12);
    is("is_big: player", "is_big", K::Cell, "is_big: bool", 15);
    is("on play(song)", "play", K::Cell, "play", 17);
    is(
        "player.is_playing",
        "is_playing",
        K::Cell,
        "is_playing: bool",
        5,
    );
    is(
        ".play(song, volume",
        "play",
        K::Func,
        "func play(name: string, volume: float)",
        6,
    );
    is("Song(label", "label", K::Let, "let label: string", 33);
    is(
        "provide columns",
        "columns",
        K::Context,
        "context columns: int",
        9,
    );
}

#[test]
fn arguments_lead_to_what_they_are_for() {
    let asked = asked();
    let song = asked.arguments(
        "Song(label, is_big: player.is_playing, on play(song) => player.play(song, volume: 0.5))",
    );
    assert_eq!(song, ["label for name: string", "song for name: string"]);
    let (kind, signature, place) = asked.declared("main.mos", "volume: 0.5", "volume");
    assert_eq!((kind, signature.as_str()), (K::Param, "volume: float"));
    assert_eq!(place, "main.mos:6");
    assert_eq!(asked.arguments("shown.push(\"c\")"), ["\"c\" for item: T"]);
    let (_, _, place) = asked.declared("main.mos", "pad: space.sm", "pad");
    assert!(place.starts_with("views.mos:"), "{place}");
    let (_, _, place) = asked.declared("main.mos", "set opacity", "opacity");
    assert!(place.starts_with("views.mos:"), "{place}");
    let (_, _, place) = asked.declared("main.mos", "pad: space.sm", "sm");
    assert!(place.starts_with("theme.mos:"), "{place}");
}

#[test]
fn members_have_docs() {
    let asked = asked();
    let docs = |around: &str, word: &str| {
        let id = asked.definition("main.mos", around, word);
        let docs = asked.checked.index.definitions[id].docs.as_deref();
        docs.map(str::trim).map(str::to_owned)
    };
    assert_eq!(docs("Song(label", "Song").as_deref(), Some("One song."));
    assert_eq!(docs("= \"$name", "name").as_deref(), Some("Its name."));
    let play = docs("on play(song)", "play");
    assert_eq!(play.as_deref(), Some("The user wants to hear it."));
    let columns = docs("plays * columns", "columns");
    assert_eq!(columns.as_deref(), Some("How many columns there are."));
    let own = "set opacity = 90% }, animate";
    assert!(docs(own, "animate").is_some_and(|d| d.starts_with("How changes")));
}

#[test]
fn members_have_references() {
    let asked = asked();
    let lines = |id: DefinitionId| -> Vec<u32> {
        let places = asked.checked.index.references_to(id);
        let file = |s: mosaic_base::Span| asked.project.sources().file(s.file);
        places.map(|s| file(s).line_col(s.start).line).collect()
    };
    let plays = asked.definition("main.mos", "state plays", "plays");
    assert_eq!(lines(plays), [19, 20, 21]);
    let name = asked.definition("main.mos", "= \"$name", "name");
    assert_eq!(lines(name), [14, 20, 21]);
    let play = asked.definition("main.mos", "on play(song)", "play");
    assert_eq!(lines(play), [17, 21, 34]);
    let columns = asked.definition("main.mos", "consume columns", "columns");
    assert_eq!(lines(columns), [9, 18, 20, 31]);
}

#[test]
fn expressions_in_views_have_types() {
    let asked = asked();
    assert_eq!(asked.ty("Text(title", "title"), "string");
    assert_eq!(asked.ty("pad: space.sm", "sm"), "px");
    assert_eq!(asked.ty("for name in shown", "shown"), "List<string>");
    assert_eq!(asked.ty("when hovered", "hovered"), "bool");
    assert_eq!(asked.ty("opacity = 90%", "90%"), "Ratio");
}

/// Code that implementations take over from their service is checked for each of them, and the index has it once.
#[test]
fn what_is_taken_over_is_there_once() {
    let asked = Asked::of(
        "// file: main.mos\n\
         export service store {\n  \
           computed n = 1\n  \
           func next<T>(from: T, by: int) -> int {\n    let sum = by + n\n    return sum\n  }\n  \
           func last() -> int\n\
         }\n\
         export service One for store { func last() -> int = 1 }\n\
         export service Two for store { func last() -> int = n }\n",
    );
    assert!(asked.checked.diagnostics.is_empty());
    let index = &asked.checked.index;
    let file = asked.file("main.mos");
    let own = index
        .references
        .iter()
        .filter(|(span, _)| span.file == file);
    let mut names: Vec<_> = own.map(|(span, _)| *span).collect();
    let every = names.len();
    names.dedup();
    assert_eq!(names.len(), every, "a name means two things");
    let sum = asked.definition("main.mos", "return sum", "sum");
    assert_eq!(index.references_to(sum).count(), 2);
    let all = index.definitions.iter();
    let sums = all.filter(|d| d.name == "sum" && d.span.file == file);
    assert_eq!(sums.count(), 1);
}
