//! What a program has under way. When it goes on as a changed one, that ends as if everything was removed, before the state is taken over. And who waits
//! until nothing goes on waits for some of it.

mod common;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use mosaic_check::Project;
use mosaic_interp::platform::{
    Answer, HttpFailure, Located, LocationCall, Memory, OperationId, Platform, Request, SocketCall,
    SocketNews,
};
use mosaic_interp::tools::{Action, Awaited, Beside, Lookout, Restored, Session, Setup};
use mosaic_interp::{Code, Str, Trap};
use mosaic_ir::Program;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_scene::Size;

/// A world with a server that says nothing.
#[derive(Debug, Default)]
struct World {
    rest: Memory,
    answers: VecDeque<(OperationId, Answer)>,
    /// What happens to connections, in this order.
    sockets: Rc<RefCell<Vec<String>>>,
    /// The server for requests can't be reached.
    is_offline: bool,
}

impl Platform for World {
    fn random(&mut self) -> f64 {
        self.rest.random()
    }
    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        match request {
            Request::Socket(SocketCall::Open { line, .. }) => {
                self.sockets.borrow_mut().push(format!("open {line}"));
                self.answers
                    .push_back((id, Answer::Socket(SocketNews::Open)));
                Ok(())
            }
            Request::Http { .. } if self.is_offline => {
                self.answers
                    .push_back((id, Answer::Http(Err(HttpFailure::Offline))));
                Ok(())
            }
            Request::Location(LocationCall::Allowed { .. }) => {
                self.answers
                    .push_back((id, Answer::Location(Located::Allowed)));
                Ok(())
            }
            Request::Http { .. } | Request::Socket(_) | Request::Location(_) => Ok(()),
            other => self.rest.start(id, other),
        }
    }
    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        self.answers.pop_front().or_else(|| self.rest.finished())
    }
    fn close_socket(&mut self, line: i32) {
        self.sockets.borrow_mut().push(format!("close {line}"));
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

fn program(source: &str) -> Rc<Program> {
    let project = Project::single("changed.mos", source);
    let checked = mosaic_check::check(&project);
    let errors = checked.diagnostics.iter().filter(|d| d.is_error());
    let errors: String = errors
        .map(|d| mosaic_base::render::text(project.sources(), d, false))
        .collect();
    assert!(errors.is_empty(), "{errors}");
    // All of its own components, so that a test can show any of them.
    let comps = checked.program.comps.iter();
    let own = comps.filter(|comp| !project.is_std(comp.span.file));
    let options = MonoOptions {
        roots: own.map(|comp| comp.path).collect(),
        ..MonoOptions::app()
    };
    Rc::new(mono_with(checked.program, &options).expect("a program that ends"))
}

/// Shows the app, or a component of it.
fn start(source: &str, component: Option<&str>, world: World) -> Session {
    let setup = Setup {
        component: component.map(str::to_owned),
        size: Size::new(400.0, 400.0),
        ..Setup::default()
    };
    let session = Session::start(program(source), Box::new(world), setup, common::options());
    let mut session = session.expect("the setup is right");
    assert_eq!(session.advance(100.0), Ok(()));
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

/// Goes on with the program after a change that nobody can tell.
#[track_caller]
fn change(session: &mut Session, source: &str) -> Restored {
    let restored = session.reload(program(source)).expect("it can start");
    assert_eq!(session.stopped(), None);
    assert_eq!(session.advance(100.0), Ok(()));
    restored
}

fn shown(session: &mut Session, component: &str, state: &str) -> String {
    let snapshot = session.snapshot();
    let cell = snapshot.cell(component, state);
    cell.unwrap_or_else(|| panic!("no `{state}` in {snapshot:?}"))
        .shown
        .clone()
}

const PAGES: &str = r#"
component Editor {
  consume router
  state way: Leaving? = none
  mount {
    while true { way = await router.leaving() }
  }
  Column {
    Text("Editor")
    Button("Discard", on click => if let way = way { router.leave(way) })
  }
}

component Home {
  consume router
  Button("Edit", on click => router.push("/edit"))
}

app Pages {
  route "/" => Home()
  route "/edit" => Editor()
}
import std.app.{Leaving}
import std.ui.{Button}
"#;

#[test]
fn whoever_asked_before_leaving_a_page_asks_no_more() {
    let mut session = start(PAGES, None, World::default());
    act(&mut session, r#"click "Edit""#);
    assert!(change(&mut session, PAGES).stops.is_empty());
    // The page was in the way of itself: somebody who was gone still held it.
    assert!(session.open_place("/"));
    assert!(session.tree().contains("Editor"), "{}", session.tree());
    act(&mut session, r#"click "Discard""#);
    assert!(session.tree().contains("Edit\""), "{}", session.tree());
    assert!(!session.tree().contains("Discard"), "{}", session.tree());
}

const BUSY: &str = r#"
component Busy {
  consume clock
  state is_busy = false
  state n = 0
  async func work() {
    is_busy = true
    defer { is_busy = false }
    await clock.sleep(3s)
  }
  Column {
    Button("Work", disabled: is_busy, on click => work())
    Button("Break", on click => n = 1 / n)
  }
}
import std.ui.{Button}
"#;

#[test]
fn what_a_defer_sets_back_is_set_back() {
    let mut session = start(BUSY, Some("Busy"), World::default());
    act(&mut session, r#"click "Work""#);
    assert_eq!(shown(&mut session, "Busy", "is_busy"), "true");
    change(&mut session, BUSY);
    assert_eq!(shown(&mut session, "Busy", "is_busy"), "false");
    // It works as before.
    act(&mut session, r#"click "Work""#);
    assert_eq!(shown(&mut session, "Busy", "is_busy"), "true");
    session.advance(4000.0).unwrap();
    assert_eq!(shown(&mut session, "Busy", "is_busy"), "false");
}

#[test]
fn it_is_set_back_after_a_stop_too() {
    let mut session = start(BUSY, Some("Busy"), World::default());
    act(&mut session, r#"click "Work""#);
    let breaks: Action = r#"click "Break""#.parse().unwrap();
    assert!(session.act(&breaks).is_err());
    let repaired = BUSY.replace("n = 1 / n", "n = 1");
    assert!(change(&mut session, &repaired).stops.is_empty());
    assert_eq!(shown(&mut session, "Busy", "is_busy"), "false");
}

#[test]
fn a_program_that_can_not_start_changes_nothing() {
    let mut session = start(BUSY, Some("Busy"), World::default());
    act(&mut session, r#"click "Work""#);
    let other = program("component Other { Text(\"x\") }");
    assert!(session.reload(other).is_err());
    assert_eq!(shown(&mut session, "Busy", "is_busy"), "true");
    session.advance(2000.0).unwrap();
    assert_eq!(shown(&mut session, "Busy", "is_busy"), "true");
    session.advance(1000.0).unwrap();
    assert_eq!(shown(&mut session, "Busy", "is_busy"), "false");
}

const PLACE: &str = r#"
import std.app.{arrivals}

component Main {
  consume arrivals
  state came = "nothing"
  mount { came = await arrivals.place("/signed-in") }
  Text("Came: $came")
}

app Place {
  schemes = ["com.example.place"]
  window First { Main() }
}
"#;

#[test]
fn an_address_comes_to_somebody_who_still_waits() {
    let mut session = start(PLACE, None, World::default());
    change(&mut session, PLACE);
    assert!(session.open_place("com.example.place:/signed-in?state=7"));
    let tree = session.tree();
    assert!(tree.contains("Came: /signed-in?state=7"), "{tree}");
}

const ROOM: &str = r#"
import std.sockets.{Socket, socket}

component Room {
  consume socket
  Text("There: ${socket.connected}")
}

component Page {
  provide socket = Socket("wss://chat.example/rooms/5") { Room() }
}
"#;

#[test]
fn a_connection_is_closed_and_there_is_a_new_one() {
    let sockets = Rc::<RefCell<Vec<String>>>::default();
    let world = World {
        sockets: sockets.clone(),
        ..World::default()
    };
    let mut session = start(ROOM, Some("Page"), world);
    assert_eq!(*sockets.borrow(), ["open 1"]);
    let before = session.snapshot();
    change(&mut session, ROOM);
    assert_eq!(*sockets.borrow(), ["open 1", "close 1", "open 2"]);
    assert!(session.tree().contains("There: true"));
    // Going back runs no code of what was there, but leaves no connection open either.
    session.restore(&before).unwrap();
    assert_eq!(sockets.borrow()[3], "close 2");
}

const ENDS: &str = r#"
component Inner {
  property left: () -> void
  Text("Inner", on disappear => left())
}

component Main {
  consume clock
  state log: List<string> = []
  state late = 0
  async func later() {
    late += 1
    defer { late += 10 }
    await clock.sleep(1s)
    late += 100
  }
  async func wait(name: string, stops: bool) {
    defer {
      print("$name ends")
      if stops { panic("$name can't end") }
      log.push(name)
      later()
    }
    await clock.sleep(10s)
  }
  mount {
    defer { log.push("mount") }
    wait("first", stops: false)
    wait("second", stops: true)
    wait("third", stops: false)
  }
  Column {
    Inner(left: () => log.push("inner"))
    Text("Log")
  }
}
"#;

#[test]
fn all_of_it_ends_though_something_stops() {
    let mut session = start(ENDS, Some("Main"), World::default());
    session.trace();
    let restored = change(&mut session, ENDS);
    let [stop] = &restored.stops[..] else {
        panic!("{:?}", restored.stops);
    };
    assert_eq!(stop.code(), Code::Panic);
    assert_eq!(stop.message(), "second can't end");
    assert_eq!(stop.turn(), Some("the end of the code before the change"));
    let log = r#"["inner", "third", "first", "mount"]"#;
    assert_eq!(shown(&mut session, "Main", "log"), log);
    let printed = &session.platform::<World>().expect("the world").rest.printed;
    assert_eq!(printed.join(", "), "third ends, second ends, first ends");
    // What they have started was cancelled when it began to wait, and doesn't go on.
    session.advance(3000.0).unwrap();
    assert_eq!(shown(&mut session, "Main", "late"), "22");
    let turns = session.take_turns();
    let ends: Vec<_> = turns
        .iter()
        .filter(|turn| turn.cause == "the end of the code before the change")
        .collect();
    assert_eq!(ends.len(), 1);
    assert!(
        ends[0]
            .changes
            .iter()
            .any(|change| change.cell.as_str() == "log")
    );
}

const EACH: &str = r#"
component Main {
  consume clock
  state log: List<string> = []
  async func part(name: string) {
    var n = 0
    defer { log.push("$name $n") }
    defer {
      n += 1
      panic("$name stops")
    }
    defer { n += 10 }
    await clock.sleep(10s)
  }
  mount {
    defer { log.push("mount") }
    defer { panic("mount stops") }
    log.push("ready")
  }
  mount {
    defer { log.push("around") }
    await (part("one"), part("two"))
  }
  Text("Main")
}
"#;

/// Also those further out in the same call, and those of the calls beside it.
#[test]
fn every_defer_runs_though_another_one_stops() {
    let mut session = start(EACH, Some("Main"), World::default());
    let restored = change(&mut session, EACH);
    let messages: Vec<_> = restored.stops.iter().map(Trap::message).collect();
    assert_eq!(messages, ["two stops", "one stops", "mount stops"]);
    let log = r#"["ready", "two 11", "one 11", "around", "mount", "ready"]"#;
    assert_eq!(shown(&mut session, "Main", "log"), log);
}

const SIGN_IN: &str = r#"
component Main {
  consume clock
  state word = ""
  mount {
    defer { panic("no user has $word") }
    await clock.sleep(10s)
  }
  TextField(label: "Password", value: bind word, input: .password)
}
import std.ui.{TextField}
"#;

#[test]
fn a_stop_at_the_end_has_no_password() {
    let mut session = start(SIGN_IN, Some("Main"), World::default());
    act(&mut session, "type \"Password\" \"hunter2\"");
    let restored = change(&mut session, SIGN_IN);
    let messages: Vec<_> = restored.stops.iter().map(Trap::message).collect();
    assert_eq!(messages, ["no user has •••"]);
}

const ENDLESS: &str = r#"
component Main {
  consume clock
  state n = 0
  mount {
    defer {
      while true { n = 1 - n }
    }
    await clock.sleep(10s)
  }
  Text("Main")
}
"#;

#[test]
fn an_end_without_an_end_is_left_after_a_while() {
    let mut session = start(ENDLESS, Some("Main"), World::default());
    let restored = change(&mut session, ENDLESS);
    assert_eq!(restored.stops.len(), 1, "{:?}", restored.stops);
    assert_eq!(restored.stops[0].code(), Code::TurnEndless);
    assert!(restored.stops[0].span().is_some());
}

const NEWS: &str = r#"
import std.http.{Request}
import std.location.{location}

component Asks {
  consume http
  mount {
    let _ = await http.events(Request("https://news.example/one"), event: e => print(e.data))
  }
  Text("Asks")
}

component Follows {
  consume http, clock, random
  mount {
    let _ = await http.subscribe(Request("https://news.example/all"), event: e => print(e.data))
  }
  Text("Follows")
}

component Moves {
  consume location
  mount { let _ = await location.follow(moved: place => print("${place.accuracy}")) }
  Text("Moves")
}

component Shines {
  consume window
  mount { let _ = await window.keep_awake() }
  Text("Shines")
}
"#;

/// Whether nothing goes on within five seconds that anybody waits for.
fn gets_idle(source: &str, component: &str, is_offline: bool) -> bool {
    let world = World {
        is_offline,
        ..World::default()
    };
    let mut session = start(source, Some(component), world);
    let mut lookout = Lookout::new(Awaited::Idle, session.now(), 5000.0, false);
    loop {
        let now = session.now();
        if let Some(waited) = lookout.look(&mut session, now, Beside::default()) {
            return waited.came;
        }
        session.advance(50.0).unwrap();
    }
}

#[test]
fn what_stays_open_is_not_waited_for() {
    assert!(!gets_idle(NEWS, "Asks", false), "the answer has an end");
    assert!(gets_idle(NEWS, "Follows", false));
    assert!(gets_idle(NEWS, "Follows", true), "it only pauses");
    assert!(gets_idle(ROOM, "Page", false));
    assert!(gets_idle(NEWS, "Moves", false));
    assert!(gets_idle(NEWS, "Shines", false));
}
