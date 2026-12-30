//! Programs as tools run them: sessions, what happened and why, going back, reloading, and recordings.

mod common;

use std::rc::Rc;
use std::time::Duration;

use mosaic_abi::{Place, Role};
use mosaic_base::Span;
use mosaic_base::json::Json;
use mosaic_check::Project;
use mosaic_interp::data::Data;
use mosaic_interp::platform::{
    Answer, HttpResponse, Located, LocationCall, Memory, Nowhere, OperationId, Platform, Request,
};
use mosaic_interp::tools::{
    Action, Given, Recording, Session, Setup, Target, difference, show_items,
};
use mosaic_interp::{Code, Look, Options, Trap};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::{CompId, Program};
use mosaic_scene::{Input, Size, Str};

const COUNTER: &str = r#"
component Line {
  property name: string
  property start: int = 0
  event picked(by: int)
  state clicks: int = start
  computed twice = clicks * 2
  func add(by: int) { clicks += by }
  Row {
    Text("$name $clicks")
    Button(label: "Add to $name", on click { add(1); picked(clicks) }) { "+" }
  }
}
component App {
  property title: string = "Counters"
  state total: int = 0
  state names: List<string> = ["a", "b"]
  Column(width: 200px) {
    Text(title)
    if total > 2 { Text("many") }
    for name in names key name { Line(name: name, on picked(n) => total += 1) }
    Text("total $total")
    Button(on click => names.push("c")) { "New" }
  }
}
import std.ui.{Button}
"#;

fn setup(component: &str) -> Setup {
    Setup {
        component: Some(component.to_owned()),
        size: Size::new(300.0, 400.0),
        ..Setup::default()
    }
}

fn program(source: &str) -> Rc<Program> {
    Rc::new(common::lower(source))
}

fn start(source: &str, setup: Setup) -> Session {
    let session = Session::start(
        program(source),
        Box::new(Memory::default()),
        setup,
        common::options(),
    )
    .expect("the setup is right");
    assert_eq!(session.stopped(), None);
    session
}

#[track_caller]
fn act(session: &mut Session, actions: &str) {
    for action in Action::parse_all(actions).expect("these are actions") {
        if let Err(trap) = session.act(&action) {
            panic!("{action}: {trap}\n{}", session.tree());
        }
    }
}

fn spoken(session: &mut Session) -> String {
    show_items(&session.items())
}

#[test]
fn actions_change_what_is_on_the_screen() {
    let mut session = start(COUNTER, setup("App"));
    let before = session.tree();
    assert!(before.contains("Line"), "{before}");
    act(&mut session, r#"click button "Add to b"; click "Add to b""#);
    let after = session.tree();
    let changed: Vec<_> = difference(&before, &after)
        .iter()
        .map(|line| {
            line.to_string()
                .split_whitespace()
                .take(3)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    let changed = changed.join("\n");
    assert!(changed.contains("+ Text \"b"), "{changed}");
    assert!(spoken(&mut session).contains("text \"b 2\""));
    let missing: Action = r#"click button "Remove""#.parse().unwrap();
    let trap = session.act(&missing).unwrap_err();
    assert_eq!(trap.code(), Code::TestNotFound);
    assert!(trap.message().contains("Add to a"), "{trap}");
    assert_eq!(session.stopped(), None);
}

#[test]
fn a_role_is_found_by_what_others_call_it() {
    for (asked, meant) in [
        ("row", "table_row"),
        ("textbox", "text_field"),
        ("buton", "button"),
    ] {
        let action = format!("click {asked} \"Ana\"");
        let wrong = action.parse::<Action>().unwrap_err();
        let expected = format!("`{asked}` isn't a role. Is it `{meant}`?");
        assert!(wrong.0.ends_with(&expected), "{wrong}");
    }
}

#[test]
fn knows_the_calls_and_values_behind_a_view() {
    let mut session = start(COUNTER, setup("App"));
    act(&mut session, r#"click button "Add to b""#);
    let (window, program) = (session.window(), session.program().clone());
    // The outermost view of a `Line` is a `Row`, and both are written somewhere.
    let nodes: Vec<_> = session
        .lines(&mut |_| None)
        .iter()
        .map(|line| line.node)
        .collect();
    let is_line = |calls: &[(CompId, Span)]| {
        calls
            .iter()
            .any(|(comp, _)| program.comps[*comp].name == "Line")
    };
    let runtime = session.runtime();
    let of_lines = nodes
        .iter()
        .filter(|node| is_line(&runtime.calls_of(window, **node).0));
    let of_lines: Vec<_> = of_lines.copied().collect();
    assert_eq!(of_lines.len(), 2);
    let (calls, own) = runtime.calls_of(window, of_lines[1]);
    // The programs of these tests only know the places of names.
    let text = |span: Span| &COUNTER[span.start as usize..span.end as usize];
    assert_eq!((text(calls[0].1), own.map(text)), ("Line", Some("Row")));
    let line = calls[0].0;
    let mut cells = program.comps[line].cells.iter_enumerated();
    let clicks = cells.find(|(_, cell)| cell.name == "clicks").unwrap().0;
    let values = of_lines
        .iter()
        .map(|node| runtime.cell_for(window, *node, line, clicks));
    let values: Vec<_> = values
        .map(|value| format!("{:?}", value.unwrap()))
        .collect();
    assert_eq!(values.len(), 2);
    assert_ne!(values[0], values[1]);
}

#[test]
fn says_what_happened_and_why() {
    let mut session = start(COUNTER, setup("App"));
    session.trace();
    act(&mut session, r#"click button "Add to b""#);
    let turns = session.take_turns();
    let click = turns
        .iter()
        .find(|turn| turn.cause == "click")
        .unwrap_or_else(|| panic!("{turns:#?}"));
    assert!(
        click
            .events
            .iter()
            .any(|e| e.event == "click" && e.path.contains("App/[\"b\"]/Line")),
        "{click:#?}"
    );
    assert_eq!(click.sent.len(), 1);
    assert_eq!(click.sent[0].event, "picked(1)");
    assert!(click.sent[0].is_heard);
    let changes: Vec<_> = click
        .changes
        .iter()
        .map(|c| {
            format!(
                "{} {}: {} -> {} by {}",
                c.path,
                c.cell,
                c.from,
                c.to,
                c.by.len()
            )
        })
        .collect();
    assert_eq!(
        changes,
        [
            "App/[\"b\"]/Line clicks: 0 -> 1 by 1",
            "App total: 0 -> 1 by 1"
        ]
    );
    assert!(
        click.changes[0].by[0].function.contains("add"),
        "{click:#?}"
    );
    let ran: Vec<_> = click
        .ran
        .iter()
        .map(|r| format!("{} {} {}: {}", r.path, r.view, r.part, r.because.join(", ")))
        .collect();
    assert!(
        ran.contains(&"App/[\"b\"]/Line Text text: clicks".to_owned()),
        "{ran:#?}"
    );
    assert!(ran.contains(&"App Text text: total".to_owned()), "{ran:#?}");
    assert!(
        ran.contains(&"App if condition: total".to_owned()),
        "{ran:#?}"
    );
    assert!(!ran.iter().any(|ran| ran.contains("[\"a\"]")), "{ran:#?}");
    assert_eq!(click.updated.len(), 2, "{:#?}", click.updated);
    assert_eq!(click.updated[0].props, ["text"]);
    act(&mut session, r#"click "New""#);
    let turns = session.take_turns();
    let made: Vec<_> = turns.iter().flat_map(|turn| &turn.made).collect();
    assert_eq!(made, ["App/[\"c\"]/Line"]);
}

#[test]
fn goes_back_to_a_state() {
    let mut session = start(COUNTER, setup("App"));
    act(
        &mut session,
        r#"click "Add to a"; click "New"; click "Add to c""#,
    );
    let (state, tree, picture) = (session.snapshot(), session.tree(), session.picture());
    assert_eq!(state.cell("App", "total").unwrap().shown, "2");
    assert_eq!(state.cell("App/[\"c\"]/Line", "clicks").unwrap().shown, "1");
    assert_eq!(
        state.cell("App/[\"c\"]/Line", "name").unwrap().shown,
        "\"c\""
    );
    act(
        &mut session,
        r#"click "Add to a"; click "Add to a"; click "New""#,
    );
    assert_ne!(session.tree(), tree);
    let restored = session.restore(&state).unwrap();
    assert_eq!(restored.lost, []);
    assert_eq!(restored.kept, 5);
    // The mouse isn't part of the state.
    let marks = |tree: &str| tree.replace("  hovered", "").replace(" hovered", "");
    assert_eq!(marks(&session.tree()), marks(&tree));
    assert_eq!(session.picture().width(), picture.width());
    assert_eq!(session.snapshot().instances, state.instances);
    act(&mut session, r#"click "Add to c""#);
    assert_eq!(session.snapshot().cell("App", "total").unwrap().shown, "3");
}

#[test]
fn a_value_that_would_stop_the_program_is_no_part_of_the_state() {
    let source = r#"
component App {
  state shares = 3
  computed part = 12 / shares
  Column {
    if shares > 0 { Text("$part each") }
    Button(on click => shares = 0) { "None" }
  }
}
import std.ui.{Button}
"#;
    let mut session = start(source, setup("App"));
    assert_eq!(session.snapshot().cell("App", "part").unwrap().shown, "4");
    act(&mut session, r#"click "None""#);
    assert_eq!(session.snapshot().cell("App", "part"), None);
}

#[test]
fn a_changed_program_keeps_the_state_that_still_fits() {
    let mut session = start(COUNTER, setup("App"));
    act(
        &mut session,
        r#"click "Add to a"; click "Add to a"; click "New""#,
    );
    // Another text, a view more around the rows, and `total` is something else.
    let changed = COUNTER
        .replace(r#"Text("$name $clicks")"#, r#"Text("$name: $clicks")"#)
        .replace(
            "for name in names key name { Line(",
            "for name in names key name { Column { Line(",
        )
        .replace("total += 1) }", "total += 1.0) } }")
        .replace("state total: int = 0", "state total: float = 0.0")
        .replace("total > 2 ", "total > 2.0 ");
    let restored = session.reload(program(&changed)).unwrap();
    assert_eq!(session.stopped(), None);
    let lost: Vec<_> = restored
        .lost
        .iter()
        .map(|l| format!("{} {}: {}", l.path, l.cell.unwrap(), l.why))
        .collect();
    assert_eq!(lost, ["App total: its type was `int` and is `float`"]);
    let spoken = spoken(&mut session);
    assert!(
        spoken.contains("a: 2") && spoken.contains("c: 0"),
        "{spoken}"
    );
    // A program without the component leaves everything as it is.
    let other = program("component Other { Text(\"x\") }");
    let wrong = session.reload(other).unwrap_err();
    assert!(wrong.0.contains("there is no component `App`"), "{wrong}");
    act(&mut session, r#"click "Add to a""#);
    assert!(session.tree().contains("a: 3"));
}

#[test]
fn a_changed_program_keeps_its_windows() {
    let source = "\
component Field {
  state text = \"\"
  Column {
    TextInput(value: bind text, label: \"Name\")
    Text(\"$text wide\")
  }
}
app Two {
  window Main() { Field() }
  window Side() { Field() }
}
";
    let mut session = start(source, Setup::default());
    for (window, width) in [(0, 500.0), (1, 200.0)] {
        assert!(session.use_window(window));
        session.input(Input::Resize {
            size: Size::new(width, 300.0),
            scale: 1.0,
            insets: [0.0; 4],
        });
        act(&mut session, "click \"Name\"");
    }
    let both = |session: &mut Session| {
        [0, 1].map(|window| {
            assert!(session.use_window(window));
            let has_focus = session.scene().focused().is_some();
            (session.scene().window_size().width, has_focus)
        })
    };
    let before = [(500.0, true), (200.0, true)];
    assert_eq!(both(&mut session), before);
    let changed = source.replace("wide", "long");
    session.reload(program(&changed)).unwrap();
    assert_eq!(both(&mut session), before);
}

/// What an edit does to a program that was used a little: the new source, what is on the screen then, and which state is lost.
#[track_caller]
fn edit(what: &str, from: &str, to: &str, shown: &[&str], lost: &[&str]) {
    let mut session = start(COUNTER, setup("App"));
    act(
        &mut session,
        r#"click "Add to a"; click "Add to a"; click "Add to b"; click "New""#,
    );
    let changed = COUNTER.replace(from, to);
    assert_ne!(changed, COUNTER, "{what}");
    let restored = session.reload(program(&changed)).unwrap();
    assert_eq!(session.stopped(), None, "{what}");
    let found: Vec<_> = restored
        .lost
        .iter()
        .map(|l| format!("{} {}", l.path, l.cell.map_or("*", |cell| cell.as_str())))
        .collect();
    assert_eq!(found, lost, "{what}");
    let tree = session.tree();
    for text in shown {
        assert!(tree.contains(text), "{what}: no `{text}` in\n{tree}");
    }
    // The old program is gone, and the new one works.
    assert_eq!(session.runtime().remains(), [""; 0], "{what}");
    let before = session.tree();
    assert!(session.reload(program(&changed)).unwrap().lost.is_empty());
    let after = session.tree();
    let still = |tree: &str| tree.replace("  hovered", "").replace(" hovered", "");
    assert_eq!(still(&after), still(&before), "{what}, once more");
}

#[test]
fn every_kind_of_edit() {
    let all = ["a 2", "b 1", "c 0", "total 3", "many"];
    edit(
        "a text",
        "total $total",
        "sum $total",
        &["a 2", "sum 3"],
        &[],
    );
    edit("a computed value", "clicks * 2", "clicks * 3", &all, &[]);
    edit("a function", "clicks += by", "clicks += by + by", &all, &[]);
    edit("a condition", "total > 2", "total > 5", &all[..4], &[]);
    let first = "state clicks: int = start";
    edit("a first value", first, "state clicks: int = 7", &all, &[]);
    edit(
        "a new state",
        first,
        "state more: string = \"new\"\n  state clicks: int = start",
        &all,
        &[],
    );
    edit(
        "a new property",
        "property start: int = 0",
        "property start: int = 0\n  property last: int = 4",
        &all,
        &[],
    );
    edit(
        "another name",
        "clicks",
        "count",
        &["a 0", "total 3"],
        &[
            "App/[\"a\"]/Line clicks",
            "App/[\"b\"]/Line clicks",
            "App/[\"c\"]/Line clicks",
        ],
    );
    edit(
        "another component",
        "Line",
        "Entry",
        &["a 0", "total 3"],
        &[
            "App/[\"a\"]/Line *",
            "App/[\"b\"]/Line *",
            "App/[\"c\"]/Line *",
        ],
    );
    edit(
        "another key",
        "name in names key name",
        "(i, name) in names.enumerated() key i",
        &["a 0", "c 0"],
        &[
            "App/[\"a\"]/Line *",
            "App/[\"b\"]/Line *",
            "App/[\"c\"]/Line *",
        ],
    );
    edit(
        "a view around everything",
        "Column(width: 200px) {",
        "Row { Text(\"new\") } Column(width: 200px) {",
        &all,
        &[],
    );
    edit(
        "a call after the others",
        r#"Text("total $total")"#,
        r#"Text("total $total") Line(name: "last", on picked(n) => total += n)"#,
        &["a 2", "b 1", "last 0"],
        &[],
    );
    // Calls of one component are told apart by their order.
    edit(
        "a call before the others",
        "Text(title)",
        r#"Text(title) Line(name: "first", on picked(n) => total += n)"#,
        &["first 0", "a 0", "total 3"],
        &[
            "App/[\"a\"]/Line *",
            "App/[\"b\"]/Line *",
            "App/[\"c\"]/Line *",
        ],
    );
}

const SHAPES: &str = r#"
struct Entry { name: string, done: bool = false }
enum Filter {
  case all
  case open
  case done
}
component App {
  state entries: List<Entry> = []
  state filter: Filter = .open
  state chosen: Entry? = none
  state next: int = 0
  Column {
    for entry in entries { Text(entry.name) }
    Text(match filter {
      case .all => "all"
      case .open => "open"
      case .done => "finished"
    })
    Text(if chosen != none { "chosen" } else { "nothing" })
    Button(label: "add", on click { entries.push(Entry(name: "e$next")); next += 1; chosen = entries[0] }) { "+" }
    Button(label: "next", on click => filter = .done) { ">" }
    Button(label: "clear", on click => entries = []) { "-" }
  }
}
import std.ui.{Button}
"#;

#[test]
fn edits_of_types() {
    let edited = |actions: &str, from: &str, to: &str| {
        let mut session = start(SHAPES, setup("App"));
        act(&mut session, actions);
        let changed = SHAPES.replace(from, to);
        assert_ne!(changed, SHAPES);
        let restored = session.reload(program(&changed)).unwrap();
        assert_eq!(session.stopped(), None);
        let lost: Vec<_> = restored.lost.iter().map(|lost| lost.why.clone()).collect();
        (session.tree(), lost)
    };
    let has = |tree: &str, texts: &[&str]| {
        for text in texts {
            assert!(tree.contains(text), "no `{text}` in\n{tree}");
        }
    };
    let used = r#"click "add"; click "add"; click "next""#;
    let (tree, lost) = edited(
        used,
        "done: bool = false",
        "done: bool = false, more: int = 7",
    );
    assert_eq!(lost, [""; 0]);
    has(&tree, &["e0", "e1", "finished", "chosen"]);
    let (tree, lost) = edited(used, "done: bool = false", "size: int = 7");
    assert_eq!(lost, [""; 0]);
    has(&tree, &["e0", "e1", "finished", "chosen"]);
    // The order of cases and the numbers behind them don't matter.
    let (tree, lost) = edited(
        used,
        "case all\n  case open\n  case done",
        "case done\n  case open\n  case all",
    );
    assert_eq!(lost, [""; 0]);
    has(&tree, &["finished"]);
    let (tree, lost) = edited(used, "done", "closed");
    assert_eq!(lost, ["`Filter` has no case `done` any more"]);
    has(&tree, &["e0", "e1", "open", "chosen"]);
    // An empty list stays one, whatever it is a list of.
    let empty = r#"click "add"; click "clear""#;
    let source = "state entries: List<Entry> = []";
    let (tree, lost) = edited(
        empty,
        source,
        r#"state entries: List<Entry> = [Entry(name: "first")]"#,
    );
    assert_eq!(lost, [""; 0]);
    assert!(!tree.contains("first"), "{tree}");
    // Without a default there is nothing to put into the new field. The program has to give one where it makes an entry, too.
    let whole = SHAPES.replace("Entry(name:", "Entry(note: \"\", name:");
    let wrong = "name: string, done";
    let (tree, lost) = edited(
        used,
        SHAPES,
        &whole.replace(wrong, "name: string, note: string, done"),
    );
    assert_eq!(lost, ["`Entry` has a new field `note`"; 2]);
    has(&tree, &["finished", "nothing"]);
}

#[test]
fn properties_can_be_given_and_changed() {
    let mut given = setup("Line");
    assert!(given.samples);
    let session = start(COUNTER, given.clone());
    assert!(
        session.tree().contains("Ana de Vries 0"),
        "{}",
        session.tree()
    );
    given.props = vec![
        ("name".to_owned(), Given::Data(Data::Str(Str::new("x")))),
        ("start".to_owned(), Given::Json(5.into())),
    ];
    let mut session = start(COUNTER, given.clone());
    assert!(session.tree().contains("x 5"));
    act(&mut session, "set name \"y z\"");
    assert!(session.tree().contains("y z 5"));
    let wrong = session.act(&"set name 3".parse().unwrap()).unwrap_err();
    assert!(wrong.message().contains("can't be `name`"), "{wrong}");
    let wrong = session.act(&"set nam 3".parse().unwrap()).unwrap_err();
    assert!(
        wrong.message().contains("It has `name`, `start`"),
        "{wrong}"
    );

    let begin = |setup: Setup| {
        let platform = Box::new(Nowhere::default());
        let session = Session::start(program(COUNTER), platform, setup, common::options());
        session.err().expect("this is wrong").0
    };
    let with = |change: fn(&mut Setup)| {
        let mut setup = setup("Line");
        change(&mut setup);
        begin(setup)
    };
    assert!(with(|s| s.samples = false).contains("needs a value for `name`"));
    assert!(with(|s| s.component = Some("Lin".into())).contains("There are: App, Line"));
    assert!(with(|s| s.theme = Some("Dark".into())).contains("no theme `Dark`"));
    assert!(with(|s| s.services.push(("x".into(), "Y".into()))).contains("no service `x`"));
}

/// A table that makes all of its rows, because somebody said that there are few, and then there are many.
#[test]
fn a_table_with_too_many_rows_is_told() {
    let source = r#"
component App {
  state count = 200
  Column {
    Button(on click => count += 1) { "More" }
    Table(
      label: "Numbers",
      rows: (0..<count).map(i => i),
      key: i => "$i",
      columns: [TableColumn("Number", text: i => "$i")],
      lazy: false,
    )
  }
}
import std.ui.{Button, Table, TableColumn}
"#;
    let mut session = start(source, setup("App"));
    assert!(session.runtime().warnings().is_empty());
    act(&mut session, "click \"More\"; click \"More\"");
    let warnings = session.runtime().warnings();
    let messages: Vec<_> = warnings.iter().map(|w| w.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "the `Table` \"Numbers\" makes all of its 201 rows at once, because of `lazy: false`. Leave that out, and only those near the visible part are made"
        ]
    );
}

/// The checker can't know an `id` that is computed. The program goes on, and is told once.
#[test]
fn a_focus_that_finds_nothing_is_told() {
    let source = r#"
service focus { intrinsic func to(id: string) }
component App {
  consume focus
  state row = 1
  Column {
    TextInput(id: "row-1", label: "Row", value: "", on change(_) {})
    Button(on click => focus.to("row-$row")) { "Go" }
    Button(on click => row += 1) { "Next" }
  }
}
import std.ui.{Button}
"#;
    let mut session = start(source, setup("App"));
    act(&mut session, "click \"Go\"");
    assert!(session.runtime().warnings().is_empty());
    act(&mut session, "click \"Next\"; click \"Go\"; click \"Go\"");
    let warnings = session.runtime().warnings();
    let messages: Vec<_> = warnings.iter().map(|w| w.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "`focus.to(\"row-2\")` finds nothing: no view that this component or one around it writes has the `id`"
        ]
    );
}

const TIMES: &str = r#"
component App {
  consume clock
  state ticks: int = 0
  mount {
    while true {
      await clock.sleep(1s)
      ticks += 1
    }
  }
  Column {
    Text("$ticks ticks")
    Text(if dark { "night" } else { "day" })
    Text("${self.width} wide")
  }
}
"#;

#[test]
fn time_passes_only_when_it_is_told_to() {
    let mut session = start(TIMES, setup("App"));
    assert!(session.tree().contains("0 ticks"));
    assert_eq!(session.next(), Some(1000.0));
    session.advance(999.0).unwrap();
    assert!(session.tree().contains("0 ticks"));
    act(&mut session, "wait 2.5s");
    assert!(session.tree().contains("3 ticks"));
    assert_eq!(session.now(), 3499.0);
    act(&mut session, "resize 500x100");
    assert!(session.tree().contains("500px wide") || session.tree().contains("500 wide"));
    session.set_look(Look {
        dark: true,
        reduced_motion: false,
        rtl: None,
        ..Look::default()
    });
    assert!(session.tree().contains("night"));
}

const OUTSIDE: &str = r#"
component App {
  consume clock
  consume random
  state all: List<string> = []
  state text = ""
  func roll() { all.push("${random.float()}") }
  Column(width: 250px) {
    TextInput(label: "Text", value: text, on change(v) => text = v, on submit => all.push(text))
    Button(on click { await clock.sleep(300ms); roll() }) { "Roll" }
    for one in all { Text(one) }
  }
}
import std.ui.{Button}
"#;

#[test]
fn a_recording_does_the_same_again() {
    let source = format!("service random {{ intrinsic func float() -> float }}\n{OUTSIDE}");
    let program = program(&source);
    let mut session = Session::record(
        program.clone(),
        Box::new(Memory::default()),
        setup("App"),
        common::options(),
    )
    .unwrap();
    act(
        &mut session,
        r#"click "Roll"; wait 200ms; type "Text" "hé"; press enter; wait 1s; click "Roll""#,
    );
    let state = session.snapshot();
    act(&mut session, r#"resize 280x200; wait 1s; click "Roll""#);
    session.restore(&state).unwrap();
    session.advance(17.0).unwrap();
    act(&mut session, r#"click "Roll"; wait 5s"#);
    let recording = session.recording().unwrap();
    let text = recording.to_text();
    let read = Recording::from_text(&text).unwrap();
    assert_eq!(read.to_text(), text);
    for recording in [&recording, &read] {
        let mut again = Session::replay(program.clone(), recording, common::options()).unwrap();
        assert_eq!(again.tree(), session.tree());
        assert_eq!(again.snapshot(), session.snapshot());
        assert_eq!(again.picture(), session.picture());
        assert_eq!(again.now(), session.now());
    }
    let other = common::lower(&source.replace("${random.float()}", "same"));
    let same = Session::replay(Rc::new(other), &recording, common::options()).unwrap();
    assert_ne!(same.tree(), session.tree());
    let more = source.replace("${random.float()}", "${random.float() + random.float()}");
    let strayed = Session::replay(Rc::new(common::lower(&more)), &recording, common::options());
    assert!(strayed.err().unwrap().0.contains("random number"));
    assert!(Recording::from_text("{}").is_err());
}

#[test]
fn answers_have_a_form_outside() {
    // Only so that the platform's types stay usable from outside.
    let mut memory = Memory::default();
    memory.answer_http(
        "GET",
        "https://example.com",
        Ok(HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: b"x".to_vec(),
            url: Str::default(),
            took: Duration::ZERO,
        }),
    );
    assert_eq!(memory.name(), "web");
}

/// Text, its focus ring and what is behind everything have the colors of the theme without anybody saying so.
#[test]
fn a_window_begins_with_values_of_the_theme() {
    let source = r#"
theme Light {
  color { text = #ff0000, surface = #0000ff, focus = #00ff00 }
}
theme Dark: Light {
  color { text = #ffff00, surface = #000000 }
}
app Main {
  theme = Light
  dark_theme = Dark
  window Main() { App() }
}
component App {
  Box(pad: 20px) { Button(on click { }) { "Hello" } }
}
import std.ui.{Button}
"#;
    let mut session = start(source, Setup::default());
    let count = |session: &mut Session, wanted: u32| {
        let picture = session.picture();
        assert_eq!(picture.pixels().len(), 1280 * 800);
        picture.pixels().iter().filter(|&&p| p == wanted).count()
    };
    // As `0xAABBGGRR`.
    let (red, blue, green) = (0xff00_00ff, 0xffff_0000, 0xff00_ff00);
    assert!(count(&mut session, blue) > 1_000_000);
    assert!(count(&mut session, red) > 10);
    assert_eq!(count(&mut session, green), 0);
    act(&mut session, "press tab");
    assert!(count(&mut session, green) > 100);
    session.set_look(Look {
        dark: true,
        reduced_motion: false,
        rtl: None,
        ..Look::default()
    });
    assert_eq!(count(&mut session, blue), 0);
    assert_eq!(count(&mut session, red), 0);
    assert!(count(&mut session, 0xff00_ffff) > 10);
}

const DOOR: &str = r#"
enum Filter { case all, case mine }
component App {
  property filter: Filter = .all
  property chosen: int? = 3
  state open = false
  state count = 0
  Column {
    Button(on click => open = !open) { "Door" }
    if open { Button(on click => count += 1) { "Bell" } }
    if filter == .mine { Text("only mine") }
    Text("${chosen ?? 0} $count")
    for name in ["a", "b"] key name { Line(name: name) }
  }
}
component Line {
  property name: string
  state clicks = 0
  Text("$name $clicks")
}
import std.ui.{Button}
"#;

/// Tools find views first, and use them later by their numbers.
#[test]
fn a_view_that_was_found_is_used_until_it_is_gone() {
    let mut session = start(DOOR, setup("App"));
    let bell = |session: &mut Session| {
        let bells = session.find(&Target::Role(Role::Button, "Bell".to_owned()));
        assert!(bells.len() < 2, "{}", session.tree());
        bells.first().copied().map(Target::View)
    };
    act(&mut session, r#"click button "Door""#);
    let first = bell(&mut session).expect("the door is open");
    session.act(&Action::Click(first.clone())).unwrap();
    assert!(spoken(&mut session).contains("3 1"));
    act(&mut session, r#"click button "Door""#);
    assert_eq!(bell(&mut session), None);
    assert!(session.find(&first).is_empty());
    let gone = session.act(&Action::Click(first.clone())).unwrap_err();
    assert_eq!(gone.code(), Code::TestGone);
    // Another one in the same place isn't the one that was found.
    act(&mut session, r#"click button "Door""#);
    assert_ne!(bell(&mut session), Some(first.clone()));
    session.act(&Action::Click(first)).unwrap_err();
    assert_eq!(session.stopped(), None);
}

#[test]
fn states_get_other_values_by_their_paths() {
    let mut session = start(DOOR, setup("App"));
    let paths = |session: &mut Session, component: &str| {
        let all = session.snapshot().instances.into_iter();
        let all = all.filter(|one| one.component.as_str() == component);
        all.map(|one| one.path).collect::<Vec<_>>()
    };
    let mut set = |path: &str, name: &str, value: Json| {
        let action = Action::Set(format!("{path}.{name}"), Given::Json(value));
        let result = session.act(&action);
        (result, spoken(&mut session), paths(&mut session, "Line"))
    };
    let (result, shown, lines) = set("App", "count", Json::from(4));
    assert_eq!(result, Ok(()));
    assert!(shown.contains("3 4"), "{shown}");
    let [a, b] = &lines[..] else {
        panic!("{lines:?}");
    };
    let (result, shown, _) = set(b, "clicks", Json::from(7));
    assert_eq!(result, Ok(()));
    assert!(shown.contains("a 0") && shown.contains("b 7"), "{shown}");
    // Nothing happens if it can't be.
    for (path, name, value) in [
        (a.as_str(), "clicks", Json::from("many")),
        (a, "name", Json::from("c")),
        (a, "size", Json::from(1)),
        ("App/Other", "clicks", Json::from(1)),
    ] {
        let (result, after, _) = set(path, name, value);
        assert_eq!(
            result.unwrap_err().code(),
            Code::TestNotFound,
            "{path}.{name}"
        );
        assert_eq!(after, shown);
    }
}

#[test]
fn values_are_set_as_a_program_writes_them() {
    let mut session = start(DOOR, setup("App"));
    act(&mut session, "set filter .mine; set chosen none");
    let shown = spoken(&mut session);
    assert!(
        shown.contains("only mine") && shown.contains("0 0"),
        "{shown}"
    );
    act(&mut session, "set filter all; set chosen 5");
    let shown = spoken(&mut session);
    assert!(
        !shown.contains("only mine") && shown.contains("5 0"),
        "{shown}"
    );
}

#[test]
fn turns_are_only_noted_while_somebody_wants_them() {
    let mut session = start(DOOR, setup("App"));
    let turns = |session: &mut Session| {
        act(session, r#"click button "Door""#);
        session.take_turns().len()
    };
    assert_eq!(turns(&mut session), 0);
    session.trace();
    let count = turns(&mut session);
    assert!(count > 0);
    // Whoever is there already misses nothing when somebody else comes.
    act(&mut session, r#"click button "Door""#);
    session.trace();
    assert_eq!(turns(&mut session), 2 * count);
    session.stop_tracing();
    assert_eq!(turns(&mut session), 0);
    session.trace();
    assert_eq!(turns(&mut session), count);
}

const PIECES: &str = r#"
component App {
  consume clock
  property is_endless: bool = false
  state done = 0
  mount {
    while is_endless || done < 25000 {
      done += 1
      await clock.sleep(0s)
    }
    print("counted to $done")
  }
  Text("$done")
}
"#;

/// A program that somebody uses, or one of a tool.
fn begin(source: &str, setup: Setup, is_live: bool) -> Session {
    let options = Options {
        is_live,
        ..common::options()
    };
    let platform = Box::new(Memory::default());
    Session::start(program(source), platform, setup, options).expect("the setup is right")
}

#[test]
fn work_in_pieces_goes_on_while_somebody_uses_the_program() {
    // For a tool this has no end, because nothing says how much time passes.
    let session = begin(PIECES, setup("App"), false);
    let code = session.stopped().map(Trap::code);
    assert_eq!(code, Some(Code::TurnEndless));

    let mut session = begin(PIECES, setup("App"), true);
    for i in 0..25_000 {
        // As a window does it before each picture.
        session.runtime().wake(f64::from(i) / 100.0);
    }
    session.resize(Size::new(200.0, 200.0));
    assert_eq!(session.stopped(), None);
    assert!(session.tree().contains("25000"), "{}", session.tree());
}

#[test]
fn time_passes_beside_work_that_never_ends() {
    let endless = Setup {
        props: vec![("is_endless".to_owned(), Given::Data(Data::Bool(true)))],
        ..setup("App")
    };
    let mut session = begin(PIECES, endless, true);
    session.advance(50.0).unwrap();
    assert_eq!(session.now(), 50.0);
    assert_eq!(session.stopped(), None);
}

/// A device that is somewhere.
#[derive(Debug, Default)]
struct Somewhere {
    rest: Memory,
    answers: Vec<(OperationId, Answer)>,
}

impl Platform for Somewhere {
    fn random(&mut self) -> f64 {
        self.rest.random()
    }
    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        let located = match request {
            Request::Location(LocationCall::Allowed { .. }) => Located::Allowed,
            Request::Location(LocationCall::Measured { since, .. }) if since < 1000.0 => {
                let place = Place::checked(59.3293, -18.0686, 30.0, 1000.0);
                Located::At(place.expect("a place"))
            }
            // It doesn't move.
            Request::Location(_) => return Ok(()),
            other => return self.rest.start(id, other),
        };
        self.answers.push((id, Answer::Location(located)));
        Ok(())
    }
    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        self.answers.pop().or_else(|| self.rest.finished())
    }
    fn stored(&mut self, key: &str) -> Option<Str> {
        self.rest.stored(key)
    }
    fn store(&mut self, key: &str, value: Option<&Str>) {
        self.rest.store(key, value);
    }
    fn copy_text(&mut self, text: &str) -> bool {
        self.rest.copy_text(text)
    }
    fn name(&self) -> &str {
        self.rest.name()
    }
    fn language(&self) -> &str {
        self.rest.language()
    }
    fn print(&mut self, line: &str) {
        self.rest.print(line);
    }
}

#[test]
fn nobody_hears_where_the_device_is() {
    // The real library, because what the device says goes through it.
    let source = r#"
import std.location.{Place, location}

component App {
  consume location
  state place: Place? = none
  if let place = place { Text("${place.latitude} and ${place.longitude}, ${place.accuracy}") }
  mount { let _ = await location.follow(moved: new => place = new) }
}
"#;
    let checked = mosaic_check::check(&Project::single("place.mos", source));
    let wrong: Vec<_> = checked.diagnostics.iter().map(|d| &d.message).collect();
    assert!(wrong.is_empty(), "{wrong:?}");
    let program = mono_with(checked.program, &MonoOptions::app()).expect("a program that ends");
    let mut session = Session::record(
        Rc::new(program),
        Box::new(Somewhere::default()),
        setup("App"),
        common::options(),
    )
    .unwrap();
    session.advance(16.0).unwrap();
    // The person sees it, and whoever asks with a tool doesn't.
    let shown = session.tree();
    assert!(shown.contains("59.3293 and -18.0686, 30"), "{shown}");
    assert_eq!(
        session.secrets().hide("59.3293 and -18.0686, 30"),
        "••• and -•••, 30"
    );
    let recording = session.recording().unwrap().to_text();
    assert!(!recording.contains("59.3"), "{recording}");
    assert!(!recording.contains("18.06"), "{recording}");
}

/// Tokens can get other values under way: code and styles see them, also in a part with another theme, and in what is made from them.
#[test]
fn tokens_change_under_way() {
    let source = r#"
theme Light: Base {
  look { dark = false }
  font { body = Font(size: 15px, line: 21px, weight: 400) }
  control { high = 32px, square = control.high }
  color { surface = #ffffff }
}
theme Small: Light { control { high = 20px } }
app Main { theme = Light; window Main() { App() } }
component Told {
  property name: string
  Text("$name ${control.high / 1px} ${control.square / 1px}", height: control.high)
}
component App {
  Column { Told(name: "all"); Column(theme: Small) { Told(name: "part") } }
}
import std.ui.{Base}
"#;
    let checked = mosaic_check::check(&Project::single("main.mos", source));
    let wrong = checked.diagnostics.iter().filter(|d| d.is_error());
    let wrong: Vec<_> = wrong.map(|d| &d.message).collect();
    assert!(wrong.is_empty(), "{wrong:?}");
    let program = mono_with(checked.program, &MonoOptions::app()).expect("a program that ends");
    let mut session = Session::start(
        Rc::new(program),
        Box::new(Memory::default()),
        Setup {
            size: Size::new(300.0, 400.0),
            ..Setup::default()
        },
        common::options(),
    )
    .unwrap();
    let mut shows = |tokens: &[(&str, f64)], all: [&str; 2]| {
        let tokens = tokens.iter();
        let tokens = tokens.map(|(name, value)| ((*name).to_owned(), Data::Float(*value)));
        session.set_tokens(tokens.collect()).unwrap();
        session.advance(16.0).unwrap();
        let shown = session.tree();
        for part in all {
            assert!(shown.contains(part), "{part}:\n{shown}");
        }
        let mut texts = session.items();
        texts.retain(|item| item.role == Role::Text);
        let scene = session.scene();
        let size = |node| scene.rect(node).map(|(_, size)| size.height);
        let heights = texts.iter().filter_map(|item| size(item.node));
        heights.collect::<Vec<f32>>()
    };
    let usual = ["all 32 32", "part 20 20"];
    assert_eq!(shows(&[], usual), [32.0, 20.0]);
    let given = [("control.high", 50.0)];
    assert_eq!(shows(&given, ["all 50 50", "part 50 50"]), [50.0, 50.0]);
    assert_eq!(shows(&[], usual), [32.0, 20.0]);
    assert!(
        session
            .set_tokens(vec![("control.low".to_owned(), Data::Float(1.0))])
            .is_err()
    );
}
