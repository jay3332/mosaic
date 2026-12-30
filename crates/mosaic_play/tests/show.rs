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
import std.ui.{Button}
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
import std.scene3d.{Mesh, Scene3D}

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
    let text = "component A {\n  state n = 0\n  Button(on click { n = 1 / n }) { \"Go\" }\n}\nimport std.ui.{Button}\n";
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
fn keys_that_are_let_go() {
    let mut play = Play::new();
    let text = "component A {\n  Box(size: 40px, on key(k) => k.text == \"D\", on key_up(k) => print(\"up ${k.text}\"))\n}\n";
    show(&mut play, text, "");
    frame(&mut play, 0);
    let typed = r#"{"do": "input", "events": [
        {"event": "key", "key": "D", "base": "d", "shift": true, "time": 10},
        {"event": "key", "key": "e", "time": 11},
        {"event": "key_up", "key": "e", "time": 12},
        {"event": "key_up", "key": "d", "time": 13}
    ]}"#;
    ask(&mut play, typed);
    assert_eq!(strings(&frame(&mut play, 20), "printed"), ["up D"]);
}

#[test]
fn keys_that_type_nothing() {
    let mut play = Play::new();
    let text =
        "component A {\n  Box(size: 40px, on key(k) { print(\"${k.named.name} ${k.text}\") })\n}\n";
    show(&mut play, text, "");
    frame(&mut play, 0);
    let typed = r#"{"do": "input", "events": [
        {"event": "key", "key": "F1", "time": 10},
        {"event": "key", "key": "F12", "time": 11},
        {"event": "key", "key": "Insert", "time": 12},
        {"event": "key", "key": "ContextMenu", "time": 13}
    ]}"#;
    ask(&mut play, typed);
    let printed = strings(&frame(&mut play, 20), "printed");
    assert_eq!(printed, ["f1 ", "f12 ", "insert ", "menu "]);
}

#[test]
fn whether_somebody_looks() {
    let mut play = Play::new();
    let text = "component A {\n  watch (window.visible, window.active) { print(\"${window.visible} ${window.active}\") }\n  Box(size: 40px)\n}\n";
    show(&mut play, text, "");
    frame(&mut play, 0);
    let events = r#"{"do": "input", "events": [
        {"event": "focus", "has": true},
        {"event": "focus", "has": false},
        {"event": "shown", "is": false},
        {"event": "focus", "has": true},
        {"event": "shown", "is": true}
    ]}"#;
    ask(&mut play, events);
    let printed = strings(&frame(&mut play, 20), "printed");
    assert_eq!(printed, ["true false", "false false", "true true"]);
}

#[test]
fn an_app_has_its_theme_and_its_services() {
    let mut play = Play::new();
    let text = |accent: &str| {
        format!(
            r##"
service greeter {{ func greet() -> string = "hello" }}
service Loud for greeter {{ func greet() -> string = "HELLO" }}
theme Sea: Base {{ color {{ accent = {accent} }} }}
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
import std.ui.{{Base}}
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

/// Asks for something as the panel of an editor does it, and gives the answer.
fn stage(play: &mut Play, files: &[(&str, &str)], more: &str) -> Json {
    let file = |(path, text): &(&str, &str)| {
        let text = Json::from(*text);
        format!(r#"{{"path": "{path}", "uri": "file:///{path}", "text": {text}}}"#)
    };
    let files: Vec<_> = files.iter().map(file).collect();
    let files = files.join(", ");
    ask(
        play,
        &format!(r#"{{"do": "show", "stage": true, "files": [{files}] {more}}}"#),
    )
}

fn is_ok(answer: &Json) -> bool {
    answer.get("ok").and_then(Json::as_bool) == Some(true)
}

const PACKAGES: &str = r#", "packages": [
    {"name": "shop", "uri": "file:///shop", "folder": "", "version": "2.0.0", "language": null, "uses": {"widgets": "widgets:/"}, "assets": ["logo.png"]},
    {"name": "widgets", "uri": "file:///widgets", "folder": "widgets:/", "version": "1.0.0", "language": null, "uses": {}, "assets": []}
]"#;

#[test]
fn only_files_that_changed() {
    let mut play = Play::new();
    let main = "import widgets.badge.{Label}\nimport prices.{price}\nexport component Main {\n  state n = 0\n  Column {\n    Label(\"$price\")\n    Button(on click { n += 1; print(\"$n of $price\") }) { \"More\" }\n    Image(asset(\"logo.png\"), label: \"Logo\")\n  }\n}\nimport std.ui.{Button}\n";
    let prices = ("prices.mos", "export const price = 5\n");
    let badge = (
        "widgets:/badge.mos",
        "export component Label { property text: string; Text(text) }\n",
    );
    let shown = stage(&mut play, &[("main.mos", main), prices, badge], PACKAGES);
    assert!(is_ok(&shown), "{shown}");
    assert_eq!(strings(&shown, "components"), ["main.Main"]);
    frame(&mut play, 0);
    let click = |play: &mut Play, time: u32| {
        // Everything is as high as it has to be, so the button is somewhere on the way down.
        let mut printed = Vec::new();
        for y in 0..12 {
            press(play, 20, 5 + y * 8, time + y);
            printed.extend(strings(&frame(play, time + y), "printed"));
            if !printed.is_empty() {
                break;
            }
        }
        printed
    };
    assert_eq!(click(&mut play, 100), ["1 of 5"]);

    // The others stay, and so does the state.
    let shown = stage(
        &mut play,
        &[("prices.mos", "export const price = 7\n")],
        r#", "gone": []"#,
    );
    assert!(is_ok(&shown), "{shown}");
    assert_eq!(click(&mut play, 1000), ["2 of 7"]);

    // One that is gone, and comes back.
    let shown = stage(&mut play, &[], r#", "gone": ["prices.mos"]"#);
    let problems = shown.get("diagnostics").and_then(Json::as_arr).unwrap();
    assert_eq!(
        problems[0].get("code").and_then(Json::as_str),
        Some("import.unknown_module")
    );
    let shown = stage(&mut play, &[prices], r#", "gone": []"#);
    assert!(is_ok(&shown), "{shown}");
    assert_eq!(click(&mut play, 2000), ["3 of 5"]);

    // Another package has other state, whatever its components are called.
    let other = PACKAGES.replace("file:///shop", "file:///other");
    let shown = stage(&mut play, &[("main.mos", main), prices, badge], &other);
    assert!(is_ok(&shown), "{shown}");
    frame(&mut play, 3000);
    assert_eq!(click(&mut play, 3000), ["1 of 5"]);
}

const CARD: &str = r##"
/// How it feels.
export enum Mood { case calm, case loud }
theme Sea: Base { color { accent = #0a5f7a } }
theme Wood { color { accent = #7a5f0a } }
export component Card {
  property title: string
  property count: int = 1
  property mood: Mood = .calm
  property picked: (string) -> void = name => print(name)
  state is_open = false
  Column {
    Box(width: 60px, height: 40px, background: color.accent)
    Text("$title $count")
    for i in 0..<count { Box(width: 10px, height: 100px) }
  }
}
import std.ui.{Base}
"##;

/// The first pixel of the box in the theme's color.
fn corner(play: &Play) -> [u8; 3] {
    let picture = play.picture();
    [picture[0], picture[1], picture[2]]
}

#[test]
fn what_can_be_chosen() {
    let mut play = Play::new();
    let files = [
        ("card.mos", CARD),
        (
            "languages/de.toml",
            "\"$title $count\" = \"$count $title\"\n",
        ),
    ];
    let shown = stage(&mut play, &files, PACKAGES);
    assert!(is_ok(&shown), "{shown}");
    let choices = shown.get("choices").unwrap();
    assert_eq!(strings(choices, "themes")[..2], ["Sea", "Wood"]);
    assert!(strings(choices, "themes").contains(&"BaseDark".to_owned()));
    assert_eq!(strings(choices, "languages"), ["en", "de"]);
    let props = choices.get("props").and_then(Json::as_arr).unwrap();
    let props: Vec<_> = props.iter().map(ToString::to_string).collect();
    assert_eq!(
        props[0],
        r#"{"name":"title","type":"string","kind":"text","is_given":false,"is_made_up":true,"value":"Quarterly report"}"#
    );
    assert_eq!(
        props[1],
        r#"{"name":"count","type":"int","kind":"number","is_given":false,"is_made_up":false,"value":1}"#
    );
    assert!(props[2].contains(r#""kind":"case""#), "{}", props[2]);
    assert!(
        props[2].contains(r#""options":["calm","loud"],"value":"calm""#),
        "{}",
        props[2]
    );
    // JSON can't say a function.
    assert!(props[3].ends_with(r#""is_made_up":false}"#), "{}", props[3]);

    // As wide as a phone, and as high as what is in it.
    let height = |answer: &Json| answer.get("height").and_then(Json::as_i64).unwrap();
    let first = frame(&mut play, 0);
    assert_eq!(first.get("width").and_then(Json::as_i64), Some(390));
    let more = r#", "gone": [], "props": {"count": 3, "gone": true}, "theme": "Sea", "locale": "de", "size": "200""#;
    let shown = stage(&mut play, &[], more);
    assert!(is_ok(&shown), "{shown}");
    assert_eq!(shown.get("wrong").unwrap().to_string(), "[]");
    let second = frame(&mut play, 10);
    assert_eq!(second.get("width").and_then(Json::as_i64), Some(200));
    assert_eq!(height(&second), height(&first) + 200);
    assert_eq!(corner(&play), [0x0a, 0x5f, 0x7a]);
    stage(
        &mut play,
        &[],
        r#", "gone": [], "theme": "Wood", "dark": true, "size": "100x50", "scale": 2"#,
    );
    let third = frame(&mut play, 20);
    assert_eq!(
        (third.get("width").and_then(Json::as_i64), height(&third)),
        (Some(200), 100)
    );
    assert_eq!(corner(&play), [0x7a, 0x5f, 0x0a]);

    // Larger text makes it higher.
    stage(&mut play, &[], r#", "gone": [], "text_scale": 3"#);
    assert!(height(&frame(&mut play, 30)) > height(&first));

    // What doesn't fit is said, and what isn't there is no program.
    let shown = stage(
        &mut play,
        &[],
        r#", "gone": [], "props": {"count": "many", "title": "A"}"#,
    );
    assert!(is_ok(&shown), "{shown}");
    let wrong = shown.get("wrong").and_then(Json::as_arr).unwrap();
    assert_eq!(wrong.len(), 1, "{shown}");
    assert_eq!(wrong[0].get("name").and_then(Json::as_str), Some("count"));
    let shown = stage(&mut play, &[], r#", "gone": [], "theme": "Glass""#);
    assert_eq!(
        shown.get("error").and_then(Json::as_str),
        Some("there is no theme `Glass`")
    );
}

#[test]
fn nothing_begins_again_without_a_change() {
    let mut play = Play::new();
    let text = "export component A { mount { print(\"it begins\") }\n  Text(\"a\") }\n";
    stage(&mut play, &[("a.mos", text)], "");
    assert_eq!(strings(&frame(&mut play, 0), "printed"), ["it begins"]);
    for more in [
        "",
        r#", "dark": true"#,
        r#", "size": "300x200", "scale": 2"#,
    ] {
        let shown = stage(&mut play, &[("a.mos", text)], more);
        assert!(is_ok(&shown), "{shown}");
        assert_eq!(strings(&frame(&mut play, 10), "printed"), [""; 0], "{more}");
    }
    stage(&mut play, &[], r#", "gone": [], "locale": "de""#);
    assert_eq!(strings(&frame(&mut play, 20), "printed"), ["it begins"]);
}

#[test]
fn services_have_stand_ins_on_the_stage() {
    let mut play = Play::new();
    let text = r#"
service weather { func now() -> string }
service FakeWeather for weather { func now() -> string = "sunny" }
service RainyWeather for weather { func now() -> string = "rainy" }
export component Sky {
  consume weather
  consume http
  async computed page = http.get("https://example.com/sky")
  mount { print(weather.now()) }
  Text(if page.value == none { "Loading" } else { "There" })
}
"#;
    let shown = stage(&mut play, &[("sky.mos", text)], "");
    assert!(is_ok(&shown), "{shown}");
    assert_eq!(
        shown.get("stand_ins").unwrap().to_string(),
        r#"[{"service":"weather","by":"FakeWeather"},{"service":"http","by":null}]"#
    );
    let services = shown
        .get("choices")
        .and_then(|c| c.get("services"))
        .unwrap();
    assert!(
        services
            .to_string()
            .contains(r#"{"name":"weather","by":["FakeWeather","RainyWeather"]}"#),
        "{services}"
    );
    let first = frame(&mut play, 0);
    assert_eq!(strings(&first, "printed"), ["sunny"]);
    assert_eq!(
        strings(&first, "unanswered"),
        ["GET https://example.com/sky"],
        "{first}"
    );
    assert!(frame(&mut play, 10).get("unanswered").is_none());
    stage(
        &mut play,
        &[("sky.mos", text)],
        r#", "with": {"weather": "RainyWeather"}"#,
    );
    assert_eq!(strings(&frame(&mut play, 20), "printed"), ["rainy"]);

    // Without the stage nothing is there, and what needs it hears so.
    let mut play = Play::new();
    let shown = show(&mut play, text, "");
    assert!(shown.get("stand_ins").is_none(), "{shown}");
}

#[test]
fn errors_elsewhere_do_not_matter() {
    let mut play = Play::new();
    let files = [
        ("a.mos", "export component A { Text(\"a\") }\n"),
        (
            "b.mos",
            "export func b(it: Strange) {}\nconst c: int = \"c\"\n",
        ),
    ];
    let shown = stage(&mut play, &files, r#", "component": "a.A""#);
    assert!(is_ok(&shown), "{shown}");
    assert_eq!(strings(&shown, "left_out"), ["b.mos"]);
    assert_eq!(shown.get("has_app").and_then(Json::as_bool), Some(false));
    let shown = stage(
        &mut play,
        &[("a.mos", "export component A { Text(a) }\n")],
        r#", "gone": [], "component": "a.A""#,
    );
    assert_eq!(shown.get("ok").and_then(Json::as_bool), Some(false));
    // What was there before is there still.
    assert!(is_ok(&frame(&mut play, 10)));
}

#[test]
fn where_a_view_is_in_the_source() {
    let mut play = Play::new();
    let text = "export component A {\n  Column {\n    Box(width: 50px, height: 50px)\n    Button(on click { print(\"go\") }) { \"Go\" }\n  }\n}\nimport std.ui.{Button}\n";
    let shown = stage(&mut play, &[("a.mos", text)], "");
    assert!(is_ok(&shown), "{shown}");
    frame(&mut play, 0);
    let at = |play: &mut Play, x: u32, y: u32| {
        ask(play, &format!(r#"{{"do": "at", "x": {x}, "y": {y}}}"#))
    };
    let found = |answer: &Json| {
        let number = |name| answer.get(name).and_then(Json::as_i64).unwrap() as usize;
        assert_eq!(answer.get("file").and_then(Json::as_str), Some("a.mos"));
        text[number("from")..number("to")].to_owned()
    };
    let spacer = at(&mut play, 10, 10);
    assert_eq!(found(&spacer), "Box(width: 50px, height: 50px)", "{spacer}");
    assert_eq!(spacer.get("area").unwrap().to_string(), "[0,0,50,50]");
    // The label is made in the library, which nobody has clicked on purpose.
    let button = at(&mut play, 20, 70);
    assert!(found(&button).contains("Go"), "{button}");
    assert_eq!(at(&mut play, 5000, 5).to_string(), r#"{"ok":true}"#);

    // For people who use the keyboard, it is the view with the focus.
    let focused = |play: &mut Play| ask(play, r#"{"do": "at"}"#);
    assert_eq!(focused(&mut play).to_string(), r#"{"ok":true}"#);
    let tab = r#"{"event": "key", "key": "Tab", "time": 0}"#;
    ask(
        &mut play,
        &format!(r#"{{"do": "input", "events": [{{"event": "focus", "has": true}}, {tab}]}}"#),
    );
    frame(&mut play, 10);
    assert_eq!(
        found(&focused(&mut play)),
        "Button(on click { print(\"go\") }) { \"Go\" }"
    );
}
