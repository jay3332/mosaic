//! Programs that run and are painted here, asked in JSON as the page does it.

#![cfg(feature = "show")]

use mosaic_base::json::Json;
use mosaic_play::Play;

const COUNTER: &str = r#"
export component Counter {
  state count = 0
  Column {
    Text("Count: $count")
    Button(on click { count += 1; print("now $count") }) { "More" }
  }
}
"#;

fn ask(play: &mut Play, request: &str) -> Json {
    Json::parse(&play.ask(request)).expect("an answer in JSON")
}

fn show(play: &mut Play, text: &str, more: &str) -> Json {
    let text = Json::from(text);
    let files = format!(r#"[{{"path": "main.mos", "text": {text}}}]"#);
    ask(
        play,
        &format!(r#"{{"do": "show", "files": {files}, "width": 200, "height": 100 {more}}}"#),
    )
}

fn frame(play: &mut Play, now: u32) -> Json {
    ask(play, &format!(r#"{{"do": "frame", "now": {now}}}"#))
}

fn strings(json: &Json, name: &str) -> Vec<String> {
    let list = json.get(name).and_then(Json::as_arr).unwrap_or_default();
    list.iter()
        .filter_map(Json::as_str)
        .map(str::to_owned)
        .collect()
}

/// Presses somewhere, and lets go.
fn press(play: &mut Play, x: u32, y: u32, time: u32) -> Json {
    let event =
        |what: &str| format!(r#"{{"event": "{what}", "time": {time}, "x": {x}, "y": {y}}}"#);
    let events = [event("move"), event("down"), event("up")].join();
    ask(play, &format!(r#"{{"do": "input", "events": [{events}]}}"#))
}

trait Joined {
    fn join(&self) -> String;
}

impl Joined for [String; 3] {
    fn join(&self) -> String {
        self.as_slice().join(", ")
    }
}

#[test]
fn a_program_runs_and_is_painted() {
    let mut play = Play::new();
    let shown = show(&mut play, COUNTER, r#", "scale": 2, "now": 1000"#);
    assert_eq!(strings(&shown, "components"), ["main.Counter"], "{shown}");
    let first = frame(&mut play, 1000);
    assert_eq!(first.get("width").and_then(Json::as_i64), Some(400));
    assert_eq!(first.get("areas").unwrap().to_string(), "[[0,0,400,200]]");
    assert_eq!(play.picture().len(), 400 * 200 * 4);
    let before = play.picture().to_vec();
    assert!(
        before.chunks(4).any(|pixel| pixel != &before[..4]),
        "something is there"
    );

    let pressed = press(&mut play, 30, 40, 1100);
    assert!(
        pressed.get("used").and_then(Json::as_bool).unwrap(),
        "{pressed}"
    );
    let next = frame(&mut play, 1100);
    assert_eq!(strings(&next, "printed"), ["now 1"], "{next}");
    assert!(before != play.picture(), "the number has changed");
}

#[test]
fn things_in_space_are_painted() {
    let mut play = Play::new();
    let cube = r#"
import scene3d.{Mesh, Scene3D}

export component Cube {
  Scene3D("A cube", height: 100px) { Mesh(.box(1, 1, 1)) }
}
"#;
    let shown = show(&mut play, cube, "");
    assert_eq!(strings(&shown, "components"), ["main.Cube"], "{shown}");
    frame(&mut play, 0);
    let at = |x: usize, y: usize| &play.picture()[(y * 200 + x) * 4..][..4];
    assert!(at(100, 50) != at(2, 2), "the cube is in the middle");
}

#[test]
fn state_stays_when_the_code_changes() {
    let mut play = Play::new();
    show(&mut play, COUNTER, "");
    frame(&mut play, 0);
    press(&mut play, 30, 40, 10);
    frame(&mut play, 10);
    let changed = COUNTER.replace("now $count", "it is $count");
    let shown = show(&mut play, &changed, "");
    assert_eq!(shown.get("lost").unwrap().to_string(), "[]");
    frame(&mut play, 20);
    press(&mut play, 30, 40, 600);
    assert_eq!(strings(&frame(&mut play, 600), "printed"), ["it is 2"]);

    // Another type can't take the old value.
    let changed = COUNTER.replace("count = 0", "count = 0.5");
    let shown = show(&mut play, &changed, "");
    assert_eq!(
        shown.get("lost").and_then(Json::as_arr).unwrap().len(),
        1,
        "{shown}"
    );
}

#[test]
fn what_cannot_be_shown() {
    let mut play = Play::new();
    let nothing = ask(&mut play, r#"{"do": "frame", "now": 0}"#);
    assert_eq!(
        nothing.get("error").and_then(Json::as_str),
        Some("no program is shown")
    );
    let wrong = show(&mut play, "component A { Text(b) }\n", "");
    assert_eq!(
        wrong.get("errors").and_then(Json::as_i64),
        Some(1),
        "{wrong}"
    );
    let none = show(&mut play, "func main() { print(\"a\") }\n", "");
    assert!(none.get("reason").is_some(), "{none}");
    let other = show(&mut play, COUNTER, r#", "component": "Clock""#);
    let reason = other.get("reason").and_then(Json::as_str).unwrap();
    assert!(reason.contains("no component `Clock`"), "{other}");
}

#[test]
fn a_program_is_light_or_dark() {
    let app = "app A { window Main(width: 200px, height: 100px) { B() } }\n";
    for program in [
        "export component B { Text(\"a\") }\n".into(),
        format!("{app}component B {{ Text(\"a\") }}\n"),
    ] {
        for (more, is_dark) in [
            ("", false),
            (r#", "dark": true"#, true),
            (r#", "dark": false"#, false),
        ] {
            let mut play = Play::new();
            show(&mut play, &program, more);
            frame(&mut play, 0);
            let corner = play.picture()[(200 * 100 - 1) * 4];
            assert_eq!(corner < 60, is_dark, "{corner} with {more} in {program}");
        }
    }
}

#[test]
fn a_program_that_stops_says_where() {
    let mut play = Play::new();
    let text = "component A {\n  state n = 0\n  Button(on click { n = 1 / n }) { \"Go\" }\n}\n";
    show(&mut play, text, "");
    frame(&mut play, 0);
    press(&mut play, 20, 15, 10);
    let answer = frame(&mut play, 10);
    let stopped = answer.get("stopped").expect("it divides by zero");
    assert_eq!(
        stopped.get("line").and_then(Json::as_i64),
        Some(3),
        "{answer}"
    );
    // It begins again with the next change.
    let shown = show(&mut play, &text.replace("1 / n", "n + 1"), "");
    assert_eq!(shown.get("ok").and_then(Json::as_bool), Some(true));
    assert!(frame(&mut play, 20).get("stopped").is_none());
}

#[test]
fn text_that_is_typed() {
    let mut play = Play::new();
    let text = "component A {\n  state name = \"\"\n  TextInput(bind name, label: \"Name\")\n  watch name { print(name) }\n}\n";
    let shown = show(&mut play, text, "");
    assert_eq!(
        shown.get("ok").and_then(Json::as_bool),
        Some(true),
        "{shown}"
    );
    frame(&mut play, 0);
    press(&mut play, 20, 10, 10);
    let answer = frame(&mut play, 10);
    assert!(
        answer
            .get("field")
            .is_some_and(|field| field.get("kind").is_some()),
        "{answer}"
    );
    let typed = r#"{"do": "input", "events": [
        {"event": "key", "key": "h", "time": 20},
        {"event": "key", "key": "é", "time": 21},
        {"event": "key", "key": "Backspace", "time": 22},
        {"event": "text", "text": "i"}
    ]}"#;
    ask(&mut play, typed);
    assert_eq!(
        strings(&frame(&mut play, 30), "printed").last().unwrap(),
        "hi"
    );
    // The keys of a Russian keyboard that select everything and copy it.
    let shortcuts = r#"{"do": "input", "events": [
        {"event": "key", "key": "ф", "base": "a", "command": true, "control": true, "time": 40},
        {"event": "key", "key": "с", "base": "c", "command": true, "control": true, "time": 41}
    ]}"#;
    ask(&mut play, shortcuts);
    let answer = frame(&mut play, 50);
    assert_eq!(
        answer.get("copy").and_then(Json::as_str),
        Some("hi"),
        "{answer}"
    );
}

#[test]
fn an_app_has_its_theme_and_its_services() {
    let mut play = Play::new();
    let text = |accent: &str| {
        format!(
            r##"
service greeter {{ func greet() -> string = "hello" }}
service Loud for greeter {{ func greet() -> string = "HELLO" }}
theme Sea {{ color {{ accent = {accent} }} }}
component Card {{ Box(width: 200px, height: 100px, background: color.accent) }}
component Main {{
  consume greeter
  state times = 0
  mount {{ times += 1; print("${{greeter.greet()}} $times") }}
  Card()
}}
app Harbour {{
  theme = Sea
  provide greeter = Loud()
  route "/" => Main()
  route "/card" => Card()
  window Home {{ Router() }}
}}
"##
        )
    };
    let shown = show(&mut play, &text("#0a5f7a"), "");
    assert_eq!(shown.get("component"), Some(&Json::Null), "{shown}");
    assert_eq!(strings(&shown, "components"), ["main.Card", "main.Main"]);
    assert_eq!(strings(&frame(&mut play, 0), "printed"), ["HELLO 1"]);
    let middle = |play: &Play| play.picture()[(50 * 200 + 100) * 4..][..4].to_vec();
    assert_eq!(middle(&play), [0x0a, 0x5f, 0x7a, 0xff]);

    // After a change it is made anew, and has its state.
    show(&mut play, &text("#7a5f0a"), "");
    assert_eq!(strings(&frame(&mut play, 10), "printed"), ["HELLO 2"]);
    assert_eq!(middle(&play), [0x7a, 0x5f, 0x0a, 0xff]);

    // One of its components, with the same theme.
    let shown = show(&mut play, &text("#7a5f0a"), r#", "component": "Card""#);
    assert_eq!(
        shown.get("component").and_then(Json::as_str),
        Some("main.Card")
    );
    frame(&mut play, 20);
    assert_eq!(middle(&play), [0x7a, 0x5f, 0x0a, 0xff]);
}
