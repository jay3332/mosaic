//! From a name to where it is declared and used, and changing it everywhere.

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::client::{Client, Folder, Session, abilities, apply, cursor, list, slice, text};

const SHAPES: &str = r#"/// Something with corners.
export struct Shape {
  corners: int
  func is_round() -> bool = corners == 0
}

export func triangle() -> Shape = Shape(corners: 3)
"#;

const MAIN: &str = r#"import shapes.{Shape, triangle as three}

// 🦊 comes before some of the names
func count(shapes: List<Shape>) -> int {
  var corners = 0
  for shape in shapes { corners += shape.corners }
  let text = "🦊 $corners and ${corners + 1}"
  return corners + text.count
}

component Card {
  property shape: Shape = three()
  state is_open = false
  event close?()
  Text("${shape.corners}")
  if is_open { Button(on click => close()) { "x" } }
}

component Main {
  Card(shape: three(), on close => {})
}
"#;

fn session() -> Session {
    Session::with(&[("shapes.mos", SHAPES), ("main.mos", MAIN)])
}

/// The text that the first link of an answer leads to, with the end of its address.
fn target(session: &Session, answer: &Json) -> (String, String) {
    let link = &list(answer, "")[0];
    let uri = text(link, "targetUri");
    let source = if uri == session.uri { MAIN } else { SHAPES };
    let range = link.get("targetSelectionRange").expect("a range");
    let name = uri.rsplit('/').next().expect("a name").to_owned();
    (name, slice(source, range).to_owned())
}

#[test]
fn definitions() {
    let mut session = session();
    for (part, file, name) in [
        ("+= shape.cor‸ners", "shapes.mos", "corners"),
        ("+= sha‸pe.", "main.mos", "shape"),
        ("shapes.{Sha‸pe", "shapes.mos", "Shape"),
        ("List<Sha‸pe>", "shapes.mos", "Shape"),
        ("= three‸()", "shapes.mos", "triangle"),
        ("🦊 $cor‸ners", "main.mos", "corners"),
        ("${cor‸ners + 1", "main.mos", "corners"),
        ("  Ca‸rd(shape", "main.mos", "Card"),
        ("Card(sha‸pe:", "main.mos", "shape"),
        ("on clo‸se =>", "main.mos", "close"),
        ("if is_o‸pen", "main.mos", "is_open"),
    ] {
        let answer = session.at("definition", part);
        assert!(matches!(&answer, Json::Arr(_)), "nothing for {part}");
        assert_eq!(
            target(&session, &answer),
            (file.into(), name.into()),
            "{part}"
        );
    }
    assert_eq!(session.at("definition", "// 🦊 co‸mes"), Json::Null);
    let answer = session.at("definition", "shape.cor‸ners }");
    let origin = list(&answer, "")[0].get("originSelectionRange");
    assert_eq!(slice(MAIN, origin.expect("a range")), "corners");
}

#[test]
fn definitions_of_types() {
    let mut session = session();
    for (part, name) in [
        ("for sha‸pe in", "Shape"),
        ("count(sha‸pes:", "Shape"),
        ("property sha‸pe:", "Shape"),
    ] {
        let answer = session.at("typeDefinition", part);
        assert_eq!(
            target(&session, &answer),
            ("shapes.mos".into(), name.into()),
            "{part}"
        );
    }
}

#[test]
fn the_library_can_be_read() {
    let mut session = session();
    let answer = session.at("definition", "Te‸xt(");
    let uri = text(&list(&answer, "")[0], "targetUri").to_owned();
    assert!(uri.starts_with("mosaic-std:"), "{uri}");
    let content = session.client.request(
        "workspace/textDocumentContent",
        obj! { "uri" => uri.as_str() },
    );
    let content = content.expect("the text");
    let library = text(&content, "text").to_owned();
    let range = list(&answer, "")[0]
        .get("targetSelectionRange")
        .expect("a range");
    assert_eq!(slice(&library, range), "Text");
    // It is a document like others, with everything that only reads.
    session.client.open(&uri, &library);
    let at = range.get("start").expect("a start").clone();
    let hover = session.client.at("hover", &uri, &at).expect("a hover");
    assert!(text(&hover, "contents.value").contains("Text"), "{hover}");
    let symbols = session
        .client
        .about("documentSymbol", &uri)
        .expect("symbols");
    assert!(!list(&symbols, "").is_empty());
    let params = obj! {
        "textDocument" => obj! { "uri" => uri.as_str() },
        "position" => at,
        "newName" => "Words",
    };
    assert!(
        session
            .client
            .request("textDocument/rename", params)
            .is_err()
    );
    let nowhere = obj! { "uri" => "mosaic-std:/std/nothing.mos" };
    let nowhere = session
        .client
        .request("workspace/textDocumentContent", nowhere);
    assert!(nowhere.is_err());
}

#[test]
fn the_library_is_in_files_for_other_editors() {
    let folder = Folder::package(&[("main.mos", "")]);
    let mut client = Client::with(&[&folder], obj! {});
    let uri = folder.uri("src/main.mos");
    client.open(&uri, "component A { Text(\"a\") }");
    let at = obj! { "line" => 0, "character" => 15 };
    let answer = client.at("definition", &uri, &at).expect("a place");
    let uri = text(&list(&answer, "")[0], "uri").to_owned();
    let path = uri.strip_prefix("file://").expect("a file");
    let source = std::fs::read_to_string(path).expect("it is there");
    let range = list(&answer, "")[0].get("range").expect("a range");
    assert_eq!(slice(&source, range), "Text");
    // It opens as a part of the library, not as a file of its own with a hundred mistakes.
    client.open(&uri, &source);
    let hover = client.at("hover", &uri, range.get("start").expect("a start"));
    assert!(text(&hover.expect("a hover"), "contents.value").contains("Text"));
    assert!(!client.diagnostics.contains_key(&uri));
    assert!(abilities().get("textDocument").is_some());
}

/// Where a name is used: the file and the number of the line, in order.
fn uses(session: &mut Session, part: &str, with_declaration: bool) -> Vec<String> {
    let at = session.place(part);
    let context = obj! { "includeDeclaration" => with_declaration };
    let answer = session.ask("references", vec![("position", at), ("context", context)]);
    let answer = answer.expect("places");
    let mut found: Vec<String> = list(&answer, "")
        .iter()
        .map(|place| {
            let uri = text(place, "uri");
            let line = place
                .at("range.start.line")
                .and_then(Json::as_i64)
                .expect("a line");
            let source = if *uri == session.uri { MAIN } else { SHAPES };
            let name = slice(source, place.get("range").expect("a range"));
            let file = uri.rsplit('/').next().expect("a name");
            format!("{file}:{} {name}", line + 1)
        })
        .collect();
    found.sort();
    found
}

#[test]
fn references() {
    let mut session = session();
    let expected = [
        "main.mos:15 corners",
        "main.mos:6 corners",
        "shapes.mos:3 corners",
        "shapes.mos:4 corners",
        "shapes.mos:7 corners",
    ];
    assert_eq!(uses(&mut session, "shape.cor‸ners }", true), expected);
    // What the library itself does with something of the library isn't there.
    let texts = uses(&mut session, "Te‸xt(", false);
    assert!(texts.iter().all(|place| place.starts_with("main.mos:")));
    // Once everything is checked, that is used, with the same result.
    session.codes();
    assert_eq!(uses(&mut session, "shape.cor‸ners }", true), expected);
    assert_eq!(uses(&mut session, "Te‸xt(", false), texts);
    assert_eq!(uses(&mut session, "shape.cor‸ners }", false).len(), 4);
    assert_eq!(
        uses(&mut session, "var cor‸ners", false),
        [
            "main.mos:6 corners",
            "main.mos:7 corners",
            "main.mos:7 corners",
            "main.mos:8 corners"
        ]
    );
    assert_eq!(
        uses(&mut session, "event clo‸se", true),
        [
            "main.mos:14 close",
            "main.mos:16 close",
            "main.mos:20 close"
        ]
    );
}

#[test]
fn highlights() {
    let mut session = session();
    let answer = session.at("documentHighlight", "var cor‸ners");
    let mut found: Vec<(&str, i64)> = list(&answer, "")
        .iter()
        .map(|one| {
            let kind = one.get("kind").and_then(Json::as_i64).expect("a kind");
            (slice(MAIN, one.get("range").expect("a range")), kind)
        })
        .collect();
    found.sort_unstable();
    // It is written at the declaration and where it is counted.
    assert_eq!(
        found,
        [
            ("corners", 2),
            ("corners", 2),
            ("corners", 2),
            ("corners", 3),
            ("corners", 3)
        ]
    );
}

/// Renames, and gives the new texts of both modules.
fn renamed(session: &mut Session, part: &str, name: &str) -> Result<(String, String), String> {
    let at = session.place(part);
    let answer = session.ask("rename", vec![("position", at), ("newName", name.into())]);
    let answer = answer.map_err(|error| text(&error, "message").to_owned())?;
    let edits = |uri: &str| {
        let changes = answer.get("changes").expect("changes");
        changes
            .get(uri)
            .and_then(Json::as_arr)
            .unwrap_or_default()
            .to_vec()
    };
    let shapes = session.folder.uri("src/shapes.mos");
    Ok((
        apply(SHAPES, &edits(&shapes)),
        apply(MAIN, &edits(&session.uri)),
    ))
}

#[test]
fn renaming_changes_every_file() {
    let mut session = session();
    let (shapes, main) = renamed(&mut session, "shape.cor‸ners }", "points").expect("edits");
    assert!(
        !shapes.contains("corners:") && shapes.contains("points: int"),
        "{shapes}"
    );
    assert!(shapes.contains("Shape(points: 3)") && shapes.contains("= points == 0"));
    // The variable with the same name stays.
    assert!(main.contains("corners += shape.points"), "{main}");
    assert!(main.contains("🦊 $corners and ${corners + 1}"));
    let (_, main) = renamed(&mut session, "var cor‸ners", "sum").expect("edits");
    assert!(main.contains("🦊 $sum and ${sum + 1}"), "{main}");
    assert!(main.contains("sum += shape.corners"));
    // The name behind another one changes in the import, not where the other one is used.
    let shapes_uri = session.folder.uri("src/shapes.mos");
    session.client.open(&shapes_uri, SHAPES);
    let at = obj! { "line" => 6, "character" => 14 };
    let params = obj! {
        "textDocument" => obj! { "uri" => shapes_uri.as_str() },
        "position" => at,
        "newName" => "with_three",
    };
    let answer = session
        .client
        .request("textDocument/rename", params)
        .expect("edits");
    let changes = answer.get("changes").expect("changes");
    let main = apply(MAIN, list(changes.get(&session.uri).expect("edits"), ""));
    assert!(main.contains("{Shape, with_three as three}"), "{main}");
    assert!(main.contains("= three()"));
}

#[test]
fn templates_and_themes_are_found() {
    let text = "theme Night { color { accent = .black } }\n\
                theme Late: Night { color { accent = .white } }\n\
                template Loud for Button { set width = 200px }\n\
                component Main { Button(use Loud) { \"a\" } }\n\
                app Shop { theme = Late  route \"/\" => Main() }\n";
    let mut session = Session::new(text);
    for (part, name, line) in [
        ("theme = La‸te", "Late", 1),
        ("Late: Nig‸ht", "Night", 0),
        ("(use Lo‸ud", "Loud", 2),
        ("=> Ma‸in", "Main", 3),
    ] {
        let answer = session.at("definition", part);
        let range = list(&answer, "")[0].get("targetSelectionRange");
        let range = range.expect("a range");
        assert_eq!(slice(text, range), name, "{part}");
        assert_eq!(range.at("start.line").and_then(Json::as_i64), Some(line));
        let context = obj! { "includeDeclaration" => true };
        let at = session.place(part);
        let answer = session.ask("references", vec![("position", at), ("context", context)]);
        let places = answer.expect("places");
        let names = list(&places, "").iter();
        let names: Vec<&str> = names
            .map(|place| slice(text, place.get("range").expect("a range")))
            .collect();
        assert_eq!(names, [name; 2], "{part}");
    }
    let at = session.place("(use Lo‸ud");
    let edits = session.ask("rename", vec![("position", at), ("newName", "Bold".into())]);
    let edits = edits.expect("edits");
    let edits = edits
        .get("changes")
        .and_then(|changes| changes.get(&session.uri));
    let new = apply(text, list(edits.expect("edits"), ""));
    assert_eq!(new, text.replace("Loud", "Bold"));
}

#[test]
fn renaming_changes_what_is_one_thing() {
    let mut session = session();
    let (_, main) = renamed(&mut session, "event clo‸se", "leave").expect("edits");
    assert!(main.contains("event leave?()"), "{main}");
    assert!(main.contains("on click => leave()") && main.contains("on leave => {}"));
    let (_, main) = renamed(&mut session, "Card(sha‸pe:", "form").expect("edits");
    assert!(main.contains("property form: Shape") && main.contains("Card(form: three()"));
    assert!(main.contains("${form.corners}"), "{main}");
}

#[test]
fn renaming_refuses_what_would_break() {
    let mut session = session();
    let mut problem = |part: &str, name: &str| {
        let result = renamed(&mut session, part, name);
        result.expect_err(&format!("{part} to {name}"))
    };
    // `text` is there already, and the second one would hide the first.
    assert!(!problem("var cor‸ners", "text").is_empty());
    assert!(!problem("var cor‸ners", "return").is_empty());
    assert!(!problem("var cor‸ners", "two words").is_empty());
    assert!(!problem("var cor‸ners", "Corners").is_empty());
    assert!(!problem("shapes.{Sha‸pe", "shape").is_empty());
    assert!(problem("Te‸xt(", "Words").contains("library"));
    assert_eq!(problem("var cor‸ners", " "), "the new name is empty");
}

#[test]
fn what_the_language_looks_for_keeps_its_name() {
    let mut session = Session::new(
        "component Panel {\n  property children: View\n  Column { children }\n}\n\
         component Main { Panel { \"a\" } }\n",
    );
    let at = session.place("property chil‸dren");
    let answer = session.ask(
        "rename",
        vec![("position", at), ("newName", "inner".into())],
    );
    let message = text(&answer.expect_err("a refusal"), "message").to_owned();
    assert!(message.contains("in line 5"), "{message}");
}

#[test]
fn a_refused_name_says_where_it_is_taken() {
    let folder = Folder::package(&[
        ("main.mos", ""),
        ("deep/other.mos", "import main.{one}\nconst two = one\n"),
    ]);
    let mut client = Client::new(&[&folder]);
    let uri = folder.uri("src/main.mos");
    let mut refused = |text: &str, name: &str| {
        let (text, at) = cursor(text);
        client.open(&uri, &text);
        let params = obj! {
            "textDocument" => obj! { "uri" => uri.as_str() }, "position" => at, "newName" => name,
        };
        let error = client.request("textDocument/rename", params).unwrap_err();
        client.close(&uri);
        self::text(&error, "message").to_owned()
    };
    let text = "const b = 2\nexport const o‸ne = 1\nconst c = one + b\n";
    let message = refused(text, "b");
    assert!(
        message.starts_with("`b` already means something else in line "),
        "{message}"
    );
    let message = refused("export const o‸ne = 1\n", "two");
    assert!(
        message.starts_with("`two` already means something else in `src/deep/other.mos`, line "),
        "{message}"
    );
}

#[test]
fn renaming_says_what_it_would_rename() {
    let mut session = session();
    let answer = session.at("prepareRename", "🦊 $cor‸ners");
    assert_eq!(text(&answer, "placeholder"), "corners");
    assert_eq!(
        slice(MAIN, answer.get("range").expect("a range")),
        "corners"
    );
    let at = session.place("ret‸urn");
    let answer = session
        .client
        .at("prepareRename", &session.uri.clone(), &at);
    assert!(matches!(answer, Ok(Json::Null) | Err(_)), "{answer:?}");
}

#[test]
fn symbols_of_the_package() {
    let mut session = session();
    let mut find = |query: &str| -> Vec<String> {
        let answer = session
            .client
            .request("workspace/symbol", obj! { "query" => query });
        let answer = answer.expect("symbols");
        list(&answer, "")
            .iter()
            .map(|s| text(s, "name").to_owned())
            .collect()
    };
    assert_eq!(find("Shape")[0], "Shape");
    assert_eq!(find("isro")[0], "is_round");
    assert_eq!(find("card"), ["Card"]);
    assert!(find("nothing_like_that").is_empty());
    // Without a question only what modules declare.
    let all = find("");
    for name in ["Shape", "triangle", "count", "Card"] {
        assert!(all.iter().any(|one| one == name), "{all:?}");
    }
    assert!(!all.iter().any(|one| one == "corners"), "{all:?}");
}
