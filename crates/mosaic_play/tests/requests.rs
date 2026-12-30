//! Every request, as the page sends it.

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_play::{INTERFACE, Play};

fn ask(play: &mut Play, request: &str) -> Json {
    let answer = play.ask(request);
    Json::parse(&answer).unwrap_or_else(|problem| panic!("{problem}: {answer}"))
}

/// A request with files.
fn about(play: &mut Play, what: &str, files: &[(&str, &str)], more: Json) -> Json {
    let files = files
        .iter()
        .map(|(path, text)| obj! { "path" => *path, "text" => *text });
    let mut request = obj! { "do" => what, "files" => files.collect::<Vec<_>>() };
    if let (Json::Obj(fields), Json::Obj(more)) = (&mut request, more) {
        fields.extend(more);
    }
    ask(play, &request.to_string())
}

fn string<'a>(json: &'a Json, path: &str) -> &'a str {
    let found = json.at(path).and_then(Json::as_str);
    found.unwrap_or_else(|| panic!("no string at {path} in {json}"))
}

fn number(json: &Json, path: &str) -> usize {
    let found = json.at(path).and_then(Json::as_i64);
    found.unwrap_or_else(|| panic!("no number at {path} in {json}")) as usize
}

fn list<'a>(json: &'a Json, path: &str) -> &'a [Json] {
    let found = json.at(path).and_then(Json::as_arr);
    found.unwrap_or_else(|| panic!("no list at {path} in {json}"))
}

fn is_ok(json: &Json) -> bool {
    json.get("ok")
        .and_then(Json::as_bool)
        .expect("every answer has it")
}

/// `text.slice(from, to)` in JavaScript.
fn slice(text: &str, from: usize, to: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    String::from_utf16(&units[from..to]).unwrap()
}

/// What JavaScript makes out of `changes`.
fn changed(before: &str, file: &Json) -> String {
    let units: Vec<u16> = before.encode_utf16().collect();
    let (mut out, mut at) = (Vec::new(), 0);
    for change in list(file, "changes") {
        let (from, to) = (number(change, "from"), number(change, "to"));
        assert!(at <= from && from <= to);
        out.extend(&units[at..from]);
        out.extend(string(change, "text").encode_utf16());
        at = to;
    }
    out.extend(&units[at..]);
    String::from_utf16(&out).unwrap()
}

#[test]
fn version() {
    let answer = ask(&mut Play::new(), r#"{"do": "version"}"#);
    assert!(is_ok(&answer));
    assert_eq!(number(&answer, "interface"), INTERFACE as usize);
    assert_eq!(string(&answer, "version"), env!("CARGO_PKG_VERSION"));
    let requests = list(&answer, "requests").iter().filter_map(Json::as_str);
    // Nothing in the list is unknown.
    for request in requests.filter(|request| *request != "stop") {
        let answer = ask(&mut Play::new(), &obj! { "do" => request }.to_string());
        let error = answer
            .get("error")
            .and_then(Json::as_str)
            .unwrap_or_default();
        assert!(
            !error.contains("there is no request"),
            "{request}: {answer}"
        );
    }
}

#[test]
fn problems_with_places_for_javascript() {
    let mut play = Play::new();
    let text = "// 😀 é\nconst größe: string = \"😀\" + wrod\nconst word = \"a\"\n";
    let answer = about(&mut play, "check", &[("main.mos", text)], Json::Null);
    assert!(!is_ok(&answer));
    assert_eq!(
        (number(&answer, "errors"), number(&answer, "warnings")),
        (1, 0)
    );
    assert_eq!(string(&answer, "diagnostics.0.code"), "name.unknown");
    let problem = answer.at("diagnostics.0").unwrap();
    assert_eq!(
        (number(problem, "line"), number(problem, "column")),
        (2, 29)
    );
    let (from, to) = (number(problem, "from"), number(problem, "to"));
    assert_eq!(slice(text, from, to), "wrod");
    let edit = problem.at("fixes.0.edits.0").unwrap();
    assert_eq!(
        slice(text, number(edit, "from"), number(edit, "to")),
        "wrod"
    );
    // As everywhere else, too: in bytes.
    assert_eq!(&text[number(edit, "start")..number(edit, "end")], "wrod");

    // The same files don't have to come again.
    let again = ask(&mut play, r#"{"do": "check"}"#);
    assert_eq!(again, answer);

    // One fix by itself, as it came.
    let edits = problem.at("fixes.0.edits").unwrap().clone();
    let answer = ask(
        &mut play,
        &obj! { "do" => "apply", "edits" => edits }.to_string(),
    );
    let file = answer.at("changed.0").unwrap();
    assert_eq!(string(file, "file"), "main.mos");
    assert_eq!(string(file, "text"), text.replace("wrod", "word"));
    assert_eq!(changed(text, file), string(file, "text"));
    assert_eq!(list(file, "changes").len(), 1);
    assert!(is_ok(&ask(&mut play, r#"{"do": "check"}"#)));
}

#[test]
fn a_program_without_problems() {
    let mut play = Play::new();
    for text in [
        "",
        "export const a = 1\n",
        include_str!("../../../examples/todo.mos"),
    ] {
        let answer = about(&mut play, "check", &[("main.mos", text)], Json::Null);
        assert_eq!(
            answer,
            obj! {
                "ok" => true, "errors" => 0, "warnings" => 0, "fixable" => 0,
                "diagnostics" => Vec::<Json>::new(),
            }
        );
    }
}

#[test]
fn the_most_basic_problems_first_and_not_too_many() {
    let mut play = Play::new();
    let text: String = (0..60)
        .map(|i| format!("const a{i}: int = b{i}\n"))
        .collect();
    let files = [("a.mos", &*text), ("b.mos", "const c = d\n")];
    let answer = about(&mut play, "check", &files, Json::Null);
    assert_eq!(
        (
            list(&answer, "diagnostics").len(),
            number(&answer, "omitted")
        ),
        (50, 11)
    );
    let answer = about(
        &mut play,
        "check",
        &files,
        obj! { "limit" => 2, "first" => "b.mos" },
    );
    let files = list(&answer, "diagnostics")
        .iter()
        .map(|d| string(d, "file"));
    assert_eq!(files.collect::<Vec<_>>(), ["b.mos", "a.mos"]);
    assert_eq!(
        (number(&answer, "errors"), number(&answer, "omitted")),
        (61, 59)
    );
}

#[test]
fn everything_that_is_certain() {
    let mut play = Play::new();
    // `function` is certain, and that leads to a missing `return`. `wrod` is only a guess.
    let before = "// 😀\nexport function total(items: List<int>) -> int {\n  let sum = items.sum()\n  sum\n}\r\n\
                  export const word = 1\nexport const b = wrod  +  1\n";
    let sure = before
        .replace("function", "func")
        .replace("  sum\n", "  return sum\n");
    let files = [("main.mos", before), ("other.mos", "export const c = 1\n")];

    let answer = about(&mut play, "fix", &files, Json::Null);
    assert!(!is_ok(&answer), "{answer}");
    assert!(list(&answer, "fixed").len() >= 2, "{answer}");
    assert_eq!(string(&answer, "diagnostics.0.code"), "name.unknown");
    assert_eq!(list(&answer, "changed").len(), 1);
    assert_eq!(string(&answer, "changed.0.file"), "main.mos");
    assert_eq!(string(&answer, "changed.0.text"), sure);
    assert_eq!(changed(before, &list(&answer, "changed")[0]), sure);
    assert_eq!(answer.get("files"), None);

    let answer = about(&mut play, "fix", &files, obj! { "likely" => true });
    assert!(is_ok(&answer), "{answer}");
    assert_eq!(
        string(&answer, "changed.0.text"),
        sure.replace("wrod", "word")
    );

    // And then there is nothing left to do.
    let text = string(&answer, "changed.0.text").to_owned();
    let answer = about(
        &mut play,
        "fix",
        &[("main.mos", &text)],
        obj! { "likely" => true },
    );
    assert!(
        is_ok(&answer) && list(&answer, "fixed").is_empty() && list(&answer, "changed").is_empty()
    );
}

#[test]
fn formatting() {
    let mut play = Play::new();
    let (a, b) = ("// é😀\nconst  a=1\r\n\n\n\nconst b = 2", "const = = 1\n");
    let files = [("a.mos", a), ("b.mos", b), ("c.mos", "const c = 1\n")];
    let answer = about(&mut play, "format", &files, Json::Null);
    // `b.mos` has a mistake, and the others are formatted all the same.
    assert!(!is_ok(&answer));
    assert_eq!(string(&answer, "diagnostics.0.file"), "b.mos");
    assert_eq!(list(&answer, "changed").len(), 1);
    let file = answer.at("changed.0").unwrap();
    assert_eq!(string(file, "text"), "// é😀\nconst a = 1\n\nconst b = 2\n");
    assert_eq!(changed(a, file), string(file, "text"));

    let answer = ask(&mut play, r#"{"do": "format", "file": "a.mos"}"#);
    assert!(
        is_ok(&answer) && list(&answer, "changed").is_empty(),
        "{answer}"
    );
    let answer = ask(&mut play, r#"{"do": "format", "file": "d.mos"}"#);
    assert_eq!(string(&answer, "error"), "there is no file `d.mos`");
}

#[test]
fn line_breaks_of_windows_stay() {
    let mut play = Play::new();
    let text = "const a = 1\r\nconst b = 2\r\n";
    about(&mut play, "files", &[("main.mos", text)], Json::Null);
    let edit = obj! { "file" => "main.mos", "from" => 13, "to" => 13, "text" => "const c = 3\n" };
    let answer = ask(
        &mut play,
        &obj! { "do" => "apply", "edits" => vec![edit] }.to_string(),
    );
    assert_eq!(
        string(&answer, "changed.0.text"),
        "const a = 1\r\nconst c = 3\r\nconst b = 2\r\n"
    );
}

#[test]
fn outline_with_places() {
    let mut play = Play::new();
    let text = "// 😀\n/// A row. More.\nexport component Row {\n  property name: string\n  Text(name)\n}\n";
    let files = [("main.mos", text), ("cards/row.mos", "func f() {}\n")];
    let answer = about(&mut play, "outline", &files, Json::Null);
    assert_eq!(list(&answer, "files").len(), 2);
    let row = answer.at("files.0.declarations.0").unwrap();
    assert_eq!(string(row, "signature"), "component Row");
    assert_eq!(slice(text, number(row, "from"), number(row, "to")), "Row");
    let name = row.at("parts.0").unwrap();
    assert_eq!(
        slice(text, number(name, "from"), number(name, "to")),
        "name"
    );
    let answer = ask(&mut play, r#"{"do": "outline", "file": "cards/row.mos"}"#);
    assert_eq!(list(&answer, "files").len(), 1);
}

#[test]
fn what_a_code_means() {
    let mut play = Play::new();
    let answer = ask(&mut play, r#"{"do": "explain", "code": "type.mismatch"}"#);
    assert_eq!(string(&answer, "severity"), "error");
    assert!(!string(&answer, "wrong").is_empty());
    let answer = ask(&mut play, r#"{"do": "explain", "code": "type.mismtach"}"#);
    assert!(string(&answer, "error").contains("there is no code"));
}

#[test]
fn compiling() {
    let mut play = Play::new();
    let answer = about(
        &mut play,
        "compile",
        &[("main.mos", "const a = b\n")],
        Json::Null,
    );
    assert_eq!(string(&answer, "diagnostics.0.code"), "name.unknown");
    // What could be better in the library isn't said to somebody who uses it.
    assert_eq!(list(&answer, "diagnostics").len(), 1, "{answer}");
    let counter = include_str!("../../../examples/counter.mos");
    let answer = about(&mut play, "compile", &[("main.mos", counter)], Json::Null);
    if !cfg!(feature = "web") {
        assert!(!is_ok(&answer), "{answer}");
        assert!(!string(&answer, "reason").is_empty(), "{answer}");
        assert!(list(&answer, "missing").is_empty());
        return;
    }
    assert!(is_ok(&answer), "{answer}");
    for part in ["html", "css", "js"] {
        let size = number(&answer, &format!("sizes.{part}"));
        assert_eq!(string(&answer, part).len(), size);
        assert!(size > 0, "{part}");
    }
    let page = string(&answer, "page");
    assert!(page.starts_with("<!doctype html>"), "{page}");
    // It needs nothing else, and only its own end closes the script.
    assert!(!page.contains("app.js") && !page.contains("app.css"));
    assert_eq!(page.matches("</script").count(), 1);
    assert!(
        answer.get("run").is_none_or(|run| *run == Json::Null),
        "{answer}"
    );
}

/// In a release build every field has a short name, in the code as well as in the values. One that keeps its long name is read where nothing is.
#[test]
#[cfg(feature = "web")]
fn names_of_fields_are_short() {
    let mut play = Play::new();
    let text = "component Item {\n  property open: bool\n  computed icon: IconData = if open { .check } else { .search }\n  Row {\n    Icon(icon)\n    Text(\"a\")\n  }\n}\n\nexport component Main {\n  state items = [1, 2]\n  Column {\n    for item in items key item {\n      Item(open: item > 1, enter: .slide_up)\n    }\n    Button(icon: .plus, on click => items.push(3)) { \"b\" }\n  }\n}\nimport std.style.{IconData}\nimport std.ui.{Button}\n";
    let answer = about(&mut play, "compile", &[("main.mos", text)], Json::Null);
    assert!(is_ok(&answer), "{answer}");
    let js = string(&answer, "js");
    let bytes = js.as_bytes();
    let is_long = |at: &usize| {
        matches!(bytes[*at], b'$' | b'_')
            && matches!(bytes[at - 1], b'.' | b'{' | b',')
            && bytes.get(at + 1).is_some_and(u8::is_ascii_lowercase)
    };
    let long: Vec<&str> = (1..js.len())
        .filter(is_long)
        .map(|at| js.get(at - 1..at + 20).unwrap_or_default())
        .collect();
    assert!(long.is_empty(), "{long:?}");
}

/// Without an app it is the last component that others can use, or the one that somebody asks for.
#[test]
#[cfg(feature = "web")]
fn components_without_an_app() {
    let mut play = Play::new();
    let text = "export component First { Text(\"harbour\") }\n\nexport component Second { Text(\"lagoon\") }\n\ncomponent Third {\n  property name: string\n  Text(name)\n}\n";
    let mut compile = |more| about(&mut play, "compile", &[("main.mos", text)], more);
    let last = compile(Json::Null);
    assert!(is_ok(&last), "{last}");
    assert!(string(&last, "page").contains("lagoon") && !string(&last, "page").contains("harbour"));
    let first = compile(obj! { "component" => "First" });
    assert!(
        string(&first, "page").contains("harbour") && !string(&first, "page").contains("lagoon")
    );
    assert_eq!(
        string(&first, "html")
            .matches("<title>First</title>")
            .count(),
        1
    );
    let third = compile(obj! { "component" => "Third" });
    assert!(string(&third, "reason").contains("`app`"), "{third}");
    assert!(string(&third, "missing.0.what").contains("property `name`"));
    assert_eq!(number(&third, "missing.0.line"), 5);
    let fourth = compile(obj! { "component" => "Fourth" });
    assert!(string(&fourth, "reason").contains("no such component"));
    let nothing = about(
        &mut play,
        "compile",
        &[("main.mos", "const a = 1\n")],
        Json::Null,
    );
    assert!(
        string(&nothing, "reason").contains("no component"),
        "{nothing}"
    );
}

/// A document in a frame has no address, so the first place is said, and no paths begin with one.
#[test]
#[cfg(feature = "web")]
fn routes_without_an_address() {
    let text =
        "app Site {\n  route \"/\" => Home()\n}\n\ncomponent Home { Text(\"<base href='/x'>\") }\n";
    let answer = about(
        &mut Play::new(),
        "compile",
        &[("main.mos", text)],
        Json::Null,
    );
    assert!(is_ok(&answer), "{answer}");
    assert!(string(&answer, "html").contains("<base href=\"/\">"));
    let page = string(&answer, "page");
    assert!(!page.contains("<base href=\"/\">"), "{page}");
    assert_eq!(page.matches("history.replaceState(['/'], '')").count(), 1);
}

/// Its pages are one document, without the files that paint scenes. What is painted here with `show` isn't made by the generator.
#[test]
#[cfg(feature = "web")]
fn a_scene_cant_be_compiled() {
    let program = "import std.scene3d.{Mesh, Scene3D}\n\ncomponent Ball {\n  Scene3D(\"A ball\") { Mesh(.sphere(1)) }\n}\n\napp Small { window Main { Ball() } }\n";
    let answer = about(
        &mut Play::new(),
        "compile",
        &[("main.mos", program)],
        Json::Null,
    );
    assert!(!is_ok(&answer), "{answer}");
    let reason = "the playground can't show things in space yet";
    assert_eq!(string(&answer, "reason"), reason);
    assert_eq!(number(&answer, "missing.0.line"), 4, "{answer}");
}

#[test]
fn a_function_that_runs() {
    let mut play = Play::new();
    let text = "func twice(n: int) -> int = n * 2\nfunc main() { print(\"it is ${twice(21)}\") }\nfunc other() { print(\"</script>\") }\nasync func later() { }\n";
    let mut compile = |more| about(&mut play, "compile", &[("main.mos", text)], more);
    if !cfg!(feature = "web") {
        assert!(string(&compile(Json::Null), "reason").contains("isn't loaded"));
        return;
    }
    for dev in [true, false] {
        let answer = compile(obj! { "dev" => dev });
        assert_eq!(string(&answer, "run"), "main", "{answer}");
        assert!(string(&answer, "js").contains("it is "), "{answer}");
        // The page has it as a text, and nothing that would end the script.
        assert!(string(&answer, "page").contains("const { main: run }"));
        let answer = compile(obj! { "dev" => dev, "run" => "other" });
        assert!(!string(&answer, "js").contains("it is "), "{answer}");
        assert_eq!(string(&answer, "page").matches("</script").count(), 1);
    }
    for (name, reason) in [
        ("twice", "without parameters"),
        ("later", "`async`"),
        ("nobody", "no such function"),
    ] {
        let answer = compile(obj! { "run" => name });
        assert!(string(&answer, "reason").contains(reason), "{answer}");
        assert!(string(&answer, "missing.0.what").contains(name));
    }
}

#[test]
fn several_files_that_come_and_go() {
    let mut play = Play::new();
    let row = ("cards/row.mos", "export const size = 1\n");
    let main = (
        "main.mos",
        "import cards.row.{size}\nexport const a = size\n",
    );
    assert!(is_ok(&about(&mut play, "check", &[main, row], Json::Null)));
    let answer = about(&mut play, "check", &[main], Json::Null);
    assert_eq!(
        string(&answer, "diagnostics.0.code"),
        "import.unknown_module"
    );
    assert!(is_ok(&about(&mut play, "check", &[row, main], Json::Null)));
    let long = ("cards/row.mosaic", row.1);
    assert!(is_ok(&about(&mut play, "check", &[long, main], Json::Null)));
    // A name that a file of the library has, too.
    let math = ("core/math.mos", "export const pi = 3\n");
    assert!(is_ok(&about(
        &mut play,
        "check",
        &[row, main, math],
        Json::Null
    )));
    assert_eq!(play.files().count(), 3);
    assert!(is_ok(&about(&mut play, "check", &[], Json::Null)));
    assert_eq!(play.files().count(), 0);
}

#[test]
fn requests_that_make_no_sense() {
    let mut play = Play::new();
    about(
        &mut play,
        "files",
        &[("main.mos", "const a = 1\n")],
        Json::Null,
    );
    for (request, error) in [
        ("", "isn't JSON"),
        ("{", "isn't JSON"),
        ("[]", "no `do`"),
        ("{}", "no `do`"),
        (r#"{"do": 1}"#, "`do` has to be a string"),
        (r#"{"do": "hover"}"#, "no request `hover`"),
        (
            r#"{"do": "check", "limit": "all"}"#,
            "`limit` has to be a number",
        ),
        (r#"{"do": "check", "first": "b.mos"}"#, "no file `b.mos`"),
        (
            r#"{"do": "check", "files": {}}"#,
            "`files` has to be a list",
        ),
        (
            r#"{"do": "check", "files": [{"path": "a.mos"}]}"#,
            "`text` is missing",
        ),
        (
            r#"{"do": "check", "files": [{"path": "a.txt", "text": ""}]}"#,
            "doesn't end in `.mos`",
        ),
        (
            r#"{"do": "check", "files": [{"path": "/a.mos", "text": ""}]}"#,
            "can't be the name",
        ),
        (
            r#"{"do": "check", "files": [{"path": "../a.mos", "text": ""}]}"#,
            "can't be the name",
        ),
        (
            r#"{"do": "check", "files": [{"path": "if.mos", "text": ""}]}"#,
            "can't be the name",
        ),
        (
            r#"{"do": "check", "files": [{"path": "A.mos", "text": ""}]}"#,
            "can't be the name",
        ),
        (
            r#"{"do": "check", "files": [{"path": "a.mos", "text": ""}, {"path": "a.mos", "text": ""}]}"#,
            "twice",
        ),
        (
            r#"{"do": "apply", "edits": [{"file": "main.mos", "from": -1, "to": 0, "text": ""}]}"#,
            "`from`",
        ),
        (
            r#"{"do": "apply", "edits": [{"file": "main.mos", "from": 5, "to": 1, "text": ""}]}"#,
            "overlap",
        ),
        (
            r#"{"do": "apply", "edits": [{"file": "main.mos", "from": 0, "to": 5, "text": ""}, {"file": "main.mos", "from": 4, "to": 6, "text": ""}]}"#,
            "overlap",
        ),
    ] {
        let answer = ask(&mut play, request);
        assert!(
            !is_ok(&answer) && string(&answer, "error").contains(error),
            "{request}: {answer}"
        );
        list(&answer, "hints");
        // Nothing has changed.
        assert_eq!(
            play.files().collect::<Vec<_>>(),
            [("main.mos", "const a = 1\n")]
        );
    }
}

/// Asks as an editor does about the place of a part of the text.
#[cfg(feature = "ask")]
fn hover(play: &mut Play, text: &str, part: &str) -> String {
    let before = &text[..text.find(part).unwrap()];
    let start = before.rfind('\n').map_or(0, |at| at + 1);
    let place = obj! {
        "line" => before.matches('\n').count(),
        "character" => before[start..].encode_utf16().count(),
    };
    let params =
        obj! { "textDocument" => obj! { "uri" => "play:///main.mos" }, "position" => place };
    let message = obj! { "id" => 1, "method" => "textDocument/hover", "params" => params };
    let more = obj! { "message" => message };
    let answer = about(play, "ask", &[("main.mos", text)], more);
    let [said] = list(&answer, "said") else {
        panic!("{answer}");
    };
    string(said, "result.contents.value").to_owned()
}

#[cfg(feature = "ask")]
#[test]
fn editors_ask_about_the_newest_text() {
    let mut play = Play::new();
    let text = "// 😀\nconst   made = 1\nconst other = made\n";
    assert!(hover(&mut play, text, "made\n").contains("const made: int"));
    // With what `check` knows, and without.
    let changed = text.replace("= 1", "= \"\"");
    assert!(hover(&mut play, &changed, "made\n").contains("const made: string"));
    assert!(is_ok(&about(
        &mut play,
        "check",
        &[("main.mos", text)],
        Json::Null
    )));
    assert!(hover(&mut play, text, "made\n").contains("const made: int"));
    assert!(is_ok(&about(
        &mut play,
        "check",
        &[("main.mos", &changed)],
        Json::Null
    )));
    assert!(hover(&mut play, &changed, "made\n").contains("const made: string"));
    // A request without files is about those that are there, also when formatting has moved them.
    ask(&mut play, r#"{"do": "format"}"#);
    let request = r#"{"do": "ask", "message": {"id": "b", "method": "textDocument/hover", "params": {
        "textDocument": {"uri": "play:///main.mos"}, "position": {"line": 1, "character": 6}}}}"#;
    let answer = ask(&mut play, request);
    assert!(string(&list(&answer, "said")[0], "result.contents.value").contains("const made"));
}
