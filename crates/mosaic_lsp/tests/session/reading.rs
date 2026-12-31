//! What helps with reading: hovers, signatures, hints, colors, outlines and formatting.

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::client::{Session, apply, cursor, list, slice, text};

const MAIN: &str = r#"//! A small garden.

/// How tall a plant can be.
const tallest = 200

/// A plant.
/// It grows.
struct Plant {
  /// What people call it.
  name: string
  height: int
}

/// Makes a plant taller, but not
/// taller than the tallest.
func grow(plant: Plant, by: int = 1) -> Plant {
  let height = min(plant.height + by, tallest)
  return Plant(name: plant.name, height: height)
}

const accent_like = #3366ff80

component Bed {
  /// The plants, from the left.
  property plants: List<Plant> = []
  state chosen: int? = none
  Row(gap: space.md) {
    for (i, plant) in plants.enumerated() {
      Button(on click => chosen = i) { plant.name }
    }
  }
}

func example() -> int {
  let first = grow(Plant(name: "🌱 a", height: 2), by: 3)
  let all = [first, first]
  let heights = all.map(p => p.height)
  return heights.count
}
import std.ui.{Button}
"#;

fn hover(session: &mut Session, part: &str) -> String {
    let answer = session.at("hover", part);
    assert!(answer != Json::Null, "nothing about {part}");
    text(&answer, "contents.value").to_owned()
}

#[test]
fn hovers_have_signature_and_documentation() {
    let mut session = Session::new(MAIN);
    assert_eq!(
        hover(&mut session, "= gr‸ow("),
        "```mosaic\nfunc grow(plant: Plant, by: int = 1) -> Plant\n```\n\n\
         Makes a plant taller, but not\ntaller than the tallest."
    );
    for (part, wanted) in [
        ("tall‸est)", "const tallest: int = 200"),
        ("let hei‸ght", "let height: int"),
        ("plant.hei‸ght", "height: int"),
        ("(p‸ =>", "p: Plant"),
        ("return hei‸ghts", "let heights: List<int>"),
        ("state cho‸sen", "state chosen: int?"),
        ("property pla‸nts", "property plants: List<Plant> = []"),
        ("in pla‸nts.", "The plants, from the left."),
        ("struct Pla‸nt", "It grows."),
        ("Ro‸w(", "component Row"),
        ("(ga‸p:", "gap"),
        ("space.m‸d", "md"),
        ("heights.cou‸nt", "count"),
        ("all.ma‸p", "func map"),
    ] {
        let found = hover(&mut session, part);
        assert!(found.contains(wanted), "{part} has no {wanted:?}:\n{found}");
    }
    let answer = session.at("hover", "accent_like = #33‸66ff80");
    let shown = answer.to_string();
    assert!(answer == Json::Null || shown.contains("3366ff"), "{shown}");
    assert_eq!(session.at("hover", "/// A plan‸t."), Json::Null);
    let answer = session.at("hover", "🌱 a\", hei‸ght");
    assert_eq!(slice(MAIN, answer.get("range").expect("a range")), "height");
}

const LOOKS: &str = r#"
theme Night: Base {
  look { accent_hue = 40 }
  color { accent = #ff8000 }
}

/// For what people should see first.
template Loud for Button {
  when hovered { set width = 200px }
}

component Main {
  Button(use Loud) { "a" }
}

app Shop {
  theme = Night
  route "/" => Main()
}
import std.ui.{Base, Button}
"#;

#[test]
fn hovers_know_themes_templates_and_apps() {
    let mut session = Session::new(LOOKS);
    let accent = hover(&mut session, "color { acc‸ent");
    assert!(
        accent.starts_with("```mosaic\ncolor.accent: Color = #ff8000\n```"),
        "{accent}"
    );
    assert!(accent.contains("data:image/svg+xml") && accent.contains("*In `Base`*"));
    for (part, wanted) in [
        ("look { accent‸_hue", "look.accent_hue: Hue = 40"),
        ("(use Lo‸ud", "For what people should see first."),
        ("when hov‸ered", "hovered: bool"),
        ("set wid‸th", "property width: Extent"),
        ("theme = Ni‸ght", "theme Night"),
        ("=> Ma‸in", "component Main"),
    ] {
        let found = hover(&mut session, part);
        assert!(found.contains(wanted), "{part}: {found}");
    }
}

/// `color.danger` of the library depends on the contrast that somebody wants, so it isn't written there as a color.
#[test]
fn hovers_show_colors_that_are_worked_out() {
    const VIEW: &str = "component A { Text(\"a\", color: color.danger) }\n";
    let mut session = Session::new(&format!("{VIEW}import std.ui.{{Button}}\n"));
    let danger = hover(&mut session, "color.dan‸ger");
    assert!(danger.contains("color.danger: Color"), "{danger}");
    assert!(danger.contains("data:image/svg+xml"), "{danger}");
    // The card has the value of the library, and the program has another one.
    let own = "app S { theme = Night window Main { A() } }\n\
               theme Night: Base { color { danger = #ff8000 } }\nimport std.ui.{Base}\n";
    let mut session = Session::new(&format!("{VIEW}{own}"));
    let danger = hover(&mut session, "color: color.dan‸ger");
    assert!(danger.contains("color.danger: Color"), "{danger}");
    assert!(!danger.contains("data:image/svg+xml"), "{danger}");
}

#[test]
fn hovers_know_what_is_read_while_compiling() {
    let mut session = Session::new("const notes = asset.text(\"notes.md\")");
    let found = hover(&mut session, "asset.te‸xt");
    assert!(
        found.contains("func text(path: string) -> string"),
        "{found}"
    );
    let found = hover(&mut session, "ass‸et.text");
    assert!(found.contains("asset(path: string) -> image"), "{found}");
}

#[test]
fn hovers_know_what_a_window_has() {
    let mut session = Session::new(
        "component A { Text(\"a\", opacity: if window.visible { 100% } else { 50% }) }",
    );
    let found = hover(&mut session, "window.vis‸ible");
    assert!(
        found.starts_with("```mosaic\nvisible: bool\n```\n\nWhether the window can be seen"),
        "{found}"
    );
}

#[test]
fn hovers_explain_the_words_of_the_language() {
    let mut session = Session::new(
        r#"app Small {
  title = "Small"
  window Main(width: 480px) { Page() }
}

component Page {
  state count = 0
  async computed later = wait(count)
  property on_top: bool = true
  Button(on click => count += 1) { "${later.value ?? 0}" }
  for item in 1..3 { Text("$item") }
}

async func wait(event: int) -> int = event
import std.ui.{Button}
"#,
    );
    for (part, wanted) in [
        ("a‸pp Small", "```mosaic\napp\n```\n\nThe program:"),
        (
            "ti‸tle =",
            "```mosaic\ntitle: string\n```\n\nWhat people call",
        ),
        ("wid‸th: 480px", "```mosaic\nwidth: px\n```\n\nHow wide"),
        ("win‸dow Main", "```mosaic\nwindow\n```"),
        ("st‸ate count", "```mosaic\nstate\n```"),
        // Two words that mean something together.
        ("as‸ync computed", "```mosaic\nasync computed\n```"),
        ("async comp‸uted", "```mosaic\nasync computed\n```"),
        ("as‸ync func", "```mosaic\nasync\n```"),
        ("o‸n click", "```mosaic\non\n```"),
        ("fo‸r item", "```mosaic\nfor\n```"),
        ("on_top: bo‸ol", "```mosaic\nbool\n```"),
    ] {
        let found = hover(&mut session, part);
        assert!(found.starts_with(wanted), "{part}: {found}");
    }
    // The examples can be read as programs.
    assert!(hover(&mut session, "st‸ate count").contains("\ncomponent"));
    // Here it is a name like any other.
    let found = hover(&mut session, "int = ev‸ent");
    assert!(found.contains("event: int"), "{found}");
}

#[test]
fn signatures_say_which_argument_is_next() {
    let mut session = Session::new(MAIN);
    let mut at = |text_with: &str| {
        let whole = format!(
            "{MAIN}\nfunc more(plant: Plant) {{\n  {}\n}}",
            text_with.replace('‸', "")
        );
        session.replace(&whole);
        session.at("signatureHelp", text_with)
    };
    let active = |answer: &Json| {
        let signature = &list(answer, "signatures")[0];
        let number = answer.get("activeParameter").and_then(Json::as_i64);
        let number = number.or(signature.get("activeParameter").and_then(Json::as_i64));
        let params = list(signature, "parameters");
        let label = text(signature, "label").to_owned();
        let param = number.and_then(|n| params.get(n as usize)?.get("label").cloned());
        let units: Vec<u16> = label.encode_utf16().collect();
        let param = param.map(|param| match param {
            Json::Arr(ends) => {
                let end = |i: usize| ends[i].as_i64().expect("a number") as usize;
                String::from_utf16(&units[end(0)..end(1)]).expect("text")
            }
            label => label.as_str().expect("text").to_owned(),
        });
        (label, param)
    };
    let (label, param) = active(&at("grow(‸)"));
    assert_eq!(label, "grow(plant: Plant, by: int = 1) -> Plant");
    assert_eq!(param.as_deref(), Some("plant: Plant"));
    assert_eq!(
        active(&at("grow(plant, ‸)")).1.as_deref(),
        Some("by: int = 1")
    );
    assert_eq!(
        active(&at("grow(plant, by: ‸)")).1.as_deref(),
        Some("by: int = 1")
    );
    // The order of names doesn't matter.
    assert_eq!(
        active(&at("grow(by: 2, pla‸)")).1.as_deref(),
        Some("plant: Plant")
    );
    // The inner call counts, and after it the outer one again.
    assert!(active(&at("grow(grow(‸))")).0.starts_with("grow("));
    assert_eq!(
        active(&at("grow(min(1, 2), ‸)")).1.as_deref(),
        Some("by: int = 1")
    );
    assert_eq!(
        active(&at("grow(min(1, 2)‸)")).1.as_deref(),
        Some("plant: Plant")
    );
    assert_eq!(at("grow(plant)‸"), Json::Null);
    // Nothing is closed yet.
    assert_eq!(
        active(&at("grow(plant, ‸")).1.as_deref(),
        Some("by: int = 1")
    );
    assert_eq!(at("let a‸ = 1"), Json::Null);
}

#[test]
fn hints_say_what_is_not_written() {
    let mut session = Session::new(MAIN);
    let range = session.range(MAIN);
    let answer = session
        .ask("inlayHint", vec![("range", range)])
        .expect("hints");
    let mut edits: Vec<Json> = Vec::new();
    for hint in list(&answer, "") {
        let at = hint.get("position").expect("a position");
        let label = match hint.get("label").expect("a label") {
            Json::Arr(parts) => parts.iter().map(|part| text(part, "value")).collect(),
            label => label.as_str().expect("text").to_owned(),
        };
        let range = obj! { "start" => at.clone(), "end" => at.clone() };
        edits.push(obj! { "range" => range, "newText" => label });
    }
    let shown = apply(MAIN, &edits);
    for part in [
        "let height: int = min(",
        "let heights: List<int> = ",
        "let all: List<Plant> = ",
        "let first: Plant = grow(",
    ] {
        assert!(shown.contains(part), "no {part:?} in\n{shown}");
    }
    // What is obvious or written stays as it is.
    assert!(
        shown.contains("const tallest = 200") && shown.contains("by: 3)"),
        "{shown}"
    );
    assert!(shown.contains("state chosen: int? = none"));
}

/// The kinds of words that semantic tokens give, in the form `word:type.modifier`.
pub fn colored(session: &mut Session) -> Vec<String> {
    let answer = session.about("semanticTokens/full");
    let legend = session
        .client
        .server_info
        .at("capabilities.semanticTokensProvider.legend");
    let legend = legend.expect("a legend").clone();
    let mut out = Vec::new();
    let (mut line, mut character) = (0, 0);
    let numbers: Vec<i64> = list(&answer, "data")
        .iter()
        .filter_map(Json::as_i64)
        .collect();
    for token in numbers.chunks(5) {
        let [down, right, length, kind, modifiers] = *token else {
            panic!("five numbers each");
        };
        if down > 0 {
            character = 0;
        }
        line += down;
        character += right;
        let at = |character: i64| obj! { "line" => line, "character" => character };
        let range = obj! { "start" => at(character), "end" => at(character + length) };
        let mut entry = format!("{}:", slice(&session.text, &range));
        entry.push_str(
            list(&legend, "tokenTypes")[kind as usize]
                .as_str()
                .expect("a name"),
        );
        for (i, modifier) in list(&legend, "tokenModifiers").iter().enumerate() {
            if modifiers >> i & 1 == 1 {
                entry.push('.');
                entry.push_str(modifier.as_str().expect("a name"));
            }
        }
        out.push(entry);
    }
    out
}

#[test]
fn semantic_tokens() {
    let mut session = Session::new(MAIN);
    let found = colored(&mut session);
    let has = |start: &str| found.iter().any(|entry| entry.starts_with(start));
    for wanted in [
        "tallest:variable",
        "Plant:struct",
        "Plant:struct.declaration",
        "name:property",
        "grow:function",
        "height:variable",
        "by:parameter",
        "Bed:component.declaration",
        "Row:component",
        "chosen:state",
        "md:token",
        "click:event",
        "map:method",
    ] {
        assert!(has(wanted), "no {wanted} in {found:?}");
    }
    // Words of the language are for the grammar of the editor.
    assert!(!has("struct:") && !has("return:"), "{found:?}");
}

#[test]
fn semantic_tokens_come_as_changes() {
    let mut session = Session::new(MAIN);
    let first = session.about("semanticTokens/full");
    let id = text(&first, "resultId").to_owned();
    let mut data = list(&first, "data").to_vec();
    session.replace(&MAIN.replace(
        "let all = [first, first]",
        "let every = [first]\n  let all = every",
    ));
    let answer = session.ask(
        "semanticTokens/full/delta",
        vec![("previousResultId", id.into())],
    );
    let answer = answer.expect("changes");
    let edits = list(&answer, "edits");
    let mut size = 0;
    for edit in edits.iter().rev() {
        let number = |key: &str| edit.get(key).and_then(Json::as_i64).expect("a number") as usize;
        let new = edit.get("data").and_then(Json::as_arr).unwrap_or_default();
        size += new.len();
        let start = number("start");
        data.splice(start..start + number("deleteCount"), new.iter().cloned());
    }
    let whole = session.about("semanticTokens/full");
    assert_eq!(data, list(&whole, "data"));
    assert!(size < data.len() / 4, "{size} of {}", data.len());
}

#[test]
fn outline() {
    let mut session = Session::new(MAIN);
    let answer = session.about("documentSymbol");
    let names: Vec<&str> = list(&answer, "").iter().map(|s| text(s, "name")).collect();
    assert_eq!(
        names,
        ["tallest", "Plant", "grow", "accent_like", "Bed", "example"]
    );
    let bed = &list(&answer, "")[4];
    let parts: Vec<&str> = list(bed, "children")
        .iter()
        .map(|s| text(s, "name"))
        .collect();
    assert_eq!(parts, ["plants", "chosen"]);
    let whole = slice(MAIN, bed.get("range").expect("a range"));
    assert!(
        whole.starts_with("component Bed {") && whole.ends_with('}'),
        "{whole}"
    );
    assert_eq!(
        slice(MAIN, bed.get("selectionRange").expect("a range")),
        "Bed"
    );
}

#[test]
fn folding_and_selecting() {
    let mut session = Session::new(MAIN);
    let answer = session.about("foldingRange");
    let line = |json: &Json, key: &str| json.get(key).and_then(Json::as_i64).expect("a line");
    let lines: Vec<&str> = MAIN.lines().collect();
    let starts: Vec<&str> = list(&answer, "")
        .iter()
        .map(|range| {
            assert!(line(range, "startLine") < line(range, "endLine"));
            lines[line(range, "startLine") as usize].trim()
        })
        .collect();
    for start in [
        "struct Plant {",
        "component Bed {",
        "Row(gap: space.md) {",
        "/// A plant.",
    ] {
        assert!(starts.contains(&start), "no {start} in {starts:?}");
    }
    let at = session.place("plant.hei‸ght + by");
    let answer = session.ask("selectionRange", vec![("positions", Json::Arr(vec![at]))]);
    let answer = answer.expect("ranges");
    let mut now = Some(&list(&answer, "")[0]);
    let mut parts = Vec::new();
    while let Some(range) = now {
        parts.push(slice(MAIN, range.get("range").expect("a range")));
        now = range.get("parent").filter(|parent| **parent != Json::Null);
    }
    let start = [
        "height",
        "plant.height",
        "plant.height + by",
        "plant.height + by, tallest",
    ];
    assert_eq!(parts[..4], start, "{parts:?}");
    assert_eq!(parts.last(), Some(&MAIN));
    assert!(parts.windows(2).all(|pair| pair[1].len() > pair[0].len()));
}

#[test]
fn colors_can_be_chosen() {
    let mut session = Session::new(MAIN);
    let answer = session.about("documentColor");
    let [one] = list(&answer, "") else {
        panic!("one color: {answer}");
    };
    let range = one.get("range").expect("a range").clone();
    assert_eq!(slice(MAIN, &range), "#3366ff80");
    let blue = one.at("color.blue").and_then(Json::as_f64);
    assert_eq!(blue, Some(1.0));
    let color = obj! { "red" => 1.0, "green" => 0.0, "blue" => 0.0, "alpha" => 1.0 };
    let answer = session.ask(
        "colorPresentation",
        vec![("color", color), ("range", range)],
    );
    let answer = answer.expect("ways to write it");
    assert_eq!(text(&list(&answer, "")[0], "label"), "#ff0000");
}

#[test]
fn formatting() {
    let ugly = "func f( a:int )->int{return a+1}\nfunc   g()   {}\n";
    let mut session = Session::new(ugly);
    let answer = session.ask("formatting", vec![("options", obj! { "tabSize" => 2 })]);
    let done = apply(ugly, list(&answer.expect("edits"), ""));
    assert_eq!(
        Ok(done.clone()),
        mosaic_tools::format::format_text(ugly).map_err(drop)
    );
    let range = session.range("func   g()   {}");
    let answer = session
        .ask("rangeFormatting", vec![("range", range)])
        .expect("edits");
    let part = apply(ugly, list(&answer, ""));
    assert_eq!(part, ugly.replace("func   g()   {}", "func g() {}"));
    // What is right has no edits, and what can't be parsed stays as it is.
    session.replace(&done);
    assert_eq!(session.about("formatting"), Json::Arr(Vec::new()));
    session.replace("func f( {");
    let answer = session.about("formatting");
    assert!(
        answer == Json::Null || list(&answer, "").is_empty(),
        "{answer}"
    );
}

/// The breaks of Windows stay, also in the lines that are new.
#[test]
fn formatting_with_line_breaks_of_windows() {
    let ugly =
        "// a\r\nfunc f( a:int )->int{\r\nlet b=a\r\n\r\n\r\nreturn b}\r\nfunc   g()   {}\r\n";
    let tidy =
        "// a\r\nfunc f(a: int) -> int {\r\n  let b = a\r\n\r\n  return b\r\n}\r\nfunc g() {}\r\n";
    let mut session = Session::new(ugly);
    let answer = session.about("formatting");
    let done = apply(ugly, list(&answer, ""));
    assert_eq!(done, tidy);
    let range = session.range("return b}");
    let answer = session.ask("rangeFormatting", vec![("range", range)]);
    let part = apply(ugly, list(&answer.expect("edits"), ""));
    assert_eq!(part, tidy.replace("func g() {}", "func   g()   {}"));
    // One edit for each line would move every cursor.
    session.replace(&done);
    assert_eq!(session.about("formatting"), Json::Arr(Vec::new()));
}

#[test]
fn formatting_while_typing() {
    let mut session = Session::new("");
    for (typed, wanted) in [
        (
            "func f() {\n  if true {\n      let a=1\n    }‸\n}\n",
            "func f() {\n  if true { let a = 1 }\n}\n",
        ),
        // Everything that ends here is one thing, also when it has other braces before.
        (
            "func f() {\n  let  a=1\n  if a>1 {\n    g()\n  } else {\n  g()\n  g()\n}‸\n}\nfunc  g()  {}\n",
            "func f() {\n  let  a=1\n  if a > 1 {\n    g()\n  } else {\n    g()\n    g()\n  }\n}\nfunc  g()  {}\n",
        ),
        (
            "component A {\n  Row{\n  \"a\"\n  \"b\"\n  }‸\n}\n",
            "component A {\n  Row {\n    \"a\"\n    \"b\"\n  }\n}\n",
        ),
        (
            "func f() {\r\n  if a {\r\n b\r\n\r\n\r\n   c }‸\r\n}\r\n",
            "func f() {\r\n  if a {\r\n    b\r\n\r\n    c\r\n  }\r\n}\r\n",
        ),
        // What is around it is written in another way, and all of it stays.
        (
            "func f(\n  a: int) -> int {\n  let b = [1,\n    2].map(x => {\n  let c=x\n  c }‸)\n  a }\n",
            "func f(\n  a: int) -> int {\n  let b = [1,\n    2].map(x => {\n      let c = x\n      c\n    })\n  a }\n",
        ),
    ] {
        let (text, at) = cursor(typed);
        session.replace(&text);
        let answer = session.ask(
            "onTypeFormatting",
            vec![("position", at), ("ch", "}".into())],
        );
        assert_eq!(apply(&text, list(&answer.expect("edits"), "")), wanted);
    }
}
