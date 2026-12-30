//! Fixes and other changes.

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::client::{Session, apply, list, text};

/// The actions for a part of the document, with the text that each of them gives.
fn actions(session: &mut Session, part: &str, only: Option<&str>) -> Vec<(String, String)> {
    let range = match part.contains(crate::client::CURSOR) {
        true => {
            let at = session.place(part);
            obj! { "start" => at.clone(), "end" => at }
        }
        false => session.range(part),
    };
    let uri = session.uri.clone();
    let known = session.client.diagnostics.get(&uri);
    let known = known.map_or(Vec::new(), |known| list(known, "diagnostics").to_vec());
    let mut context = obj! { "diagnostics" => Json::Arr(known) };
    if let (Some(only), Json::Obj(fields)) = (only, &mut context) {
        fields.push(("only".into(), vec![only].into()));
    }
    let answer = session.ask("codeAction", vec![("range", range), ("context", context)]);
    let answer = answer.expect("actions");
    list(&answer, "")
        .iter()
        .map(|action| {
            if let Some(only) = only {
                assert!(text(action, "kind").starts_with(only), "{action}");
            }
            let changes = action.at("edit.changes").expect("changes");
            let edits = changes.get(&uri).expect("edits of this document");
            let new = apply(&session.text, list(edits, ""));
            (text(action, "title").to_owned(), new)
        })
        .collect()
}

#[test]
fn mistakes_can_be_fixed() {
    let start = "func total(count: int) -> int = cuont + 1\n";
    let mut session = Session::new(start);
    session.codes();
    let found = actions(&mut session, "cu‸ont", Some("quickfix"));
    let wanted = start.replace("cuont", "count");
    assert!(found.iter().any(|(_, new)| *new == wanted), "{found:?}");
    // It says which mistake it is for.
    let at = session.range("cuont");
    let uri = session.uri.clone();
    let known = list(&session.client.diagnostics[&uri], "diagnostics").to_vec();
    let context = obj! { "diagnostics" => Json::Arr(known.clone()) };
    let answer = session.ask("codeAction", vec![("range", at), ("context", context)]);
    let answer = answer.expect("actions");
    assert_eq!(list(&list(&answer, "")[0], "diagnostics"), &known[..1]);
    // Elsewhere there is nothing to fix.
    assert_eq!(actions(&mut session, "func to‸tal", Some("quickfix")), []);
}

#[test]
fn removed_lines_leave_nothing() {
    let mut session = Session::new(
        "component A {\n  consume clock\n  consume router\n  state name = \"\"\n  Text(name)\n}\n",
    );
    assert_eq!(session.codes(), ["needs.unused", "needs.unused"]);
    let found = actions(&mut session, "clo‸ck", Some("quickfix"));
    let wanted = "component A {\n  consume router\n  state name = \"\"\n  Text(name)\n}\n";
    assert_eq!(found[0].1, wanted);
    let found = actions(&mut session, "clo‸ck", Some("source.fixAll"));
    let wanted = "component A {\n  state name = \"\"\n  Text(name)\n}\n";
    assert_eq!(found[0].1, wanted);
}

#[test]
fn missing_imports_are_a_fix() {
    let mut session = Session::with(&[
        ("a.mos", "export func size() -> int = 1\n"),
        ("main.mos", "func f() -> int = size()\n"),
    ]);
    session.codes();
    let found = actions(&mut session, "si‸ze()", Some("quickfix"));
    let wanted = "import a.{size}\n\nfunc f() -> int = size()\n";
    assert!(found.iter().any(|(_, new)| new == wanted), "{found:?}");
}

#[test]
fn imports_are_sorted() {
    let start = "//! About this.\n\nimport b.{two, nobody}\nimport a.{one}\nimport b.{three}\n\n\
                 func f() -> int = one() + two() + three()\n";
    let mut session = Session::with(&[
        ("a.mos", "export func one() -> int = 1\n"),
        (
            "b.mos",
            "export func two() -> int = 2\nexport func three() -> int = 3\nexport func nobody() {}\n",
        ),
        ("main.mos", start),
    ]);
    assert_eq!(session.codes(), ["import.unused"]);
    let found = actions(&mut session, start, Some("source.organizeImports"));
    let [(_, new)] = found.as_slice() else {
        panic!("one action: {found:?}");
    };
    let wanted = "//! About this.\n\nimport a.{one}\nimport b.{three, two}\n\n\
                  func f() -> int = one() + two() + three()\n";
    let same = "//! About this.\n\nimport a.{one}\nimport b.{two, three}\n\n\
                func f() -> int = one() + two() + three()\n";
    assert!(new == wanted || new == same, "{new}");
    let new = new.clone();
    session.replace(&new);
    assert_eq!(session.codes(), [""; 0]);
    assert_eq!(
        actions(&mut session, &new, Some("source.organizeImports")),
        []
    );
}

#[test]
fn all_certain_fixes_at_once() {
    let start = "import a.{one, two, three}\nfunc f() -> int = one()\n";
    let mut session = Session::with(&[
        (
            "a.mos",
            "export func one() -> int = 1\nexport func two() {}\nexport func three() {}\n",
        ),
        ("main.mos", start),
    ]);
    session.codes();
    let found = actions(&mut session, start, Some("source.fixAll"));
    let [(_, new)] = found.as_slice() else {
        panic!("one action: {found:?}");
    };
    let new = new.clone();
    session.replace(&new);
    // What stands beside each other can take a second time.
    if !session.codes().is_empty() {
        let (_, new) = actions(&mut session, &new, Some("source.fixAll")).remove(0);
        session.replace(&new);
    }
    assert_eq!(session.codes(), [""; 0], "{}", session.text);
    assert!(session.text.contains("import a.{one}"), "{}", session.text);
}

#[test]
fn types_can_be_written_down() {
    let start =
        "func f(all: List<int>) {\n  let 🌱 = 1\n  let most = all.first\n  log(\"$most\")\n}\n"
            .replace("🌱", "a");
    let mut session = Session::new(&start);
    let found = actions(&mut session, "let mo‸st", Some("refactor"));
    assert_eq!(found[0].0, "Write the type of `most`");
    assert_eq!(found[0].1, start.replace("let most", "let most: int?"));
    let new = found[0].1.clone();
    session.replace(&new);
    assert_eq!(actions(&mut session, "let mo‸st", Some("refactor")), []);
}

#[test]
fn several_views_get_a_container() {
    let start = "component A {\n  state on = true\n  Column {\n    Text(\"one\")\n    if on { Text(\"two\") }\n    Text(\"three\")\n  }\n}\n";
    let mut session = Session::new(start);
    // Whole lines, as people select them.
    for part in [
        "    Text(\"one\")\n    if on { Text(\"two\") }\n",
        "ext(\"one\")\n    if",
    ] {
        let found = actions(&mut session, part, Some("refactor"));
        let titles: Vec<&str> = found.iter().map(|(title, _)| title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Put 2 views into a `Row`",
                "Put 2 views into a `Column`",
                "Put 2 views into a `Box`"
            ]
        );
        assert!(
            found[0].1.contains(
                "  Column {\n    Row {\n      Text(\"one\")\n      if on { Text(\"two\") }\n    }\n    Text(\"three\")\n"
            ),
            "{}",
            found[0].1
        );
    }
    // Statements of a function aren't views.
    session.replace("func f() {\n  g()\n  g()\n}\nfunc g() {}\n");
    assert_eq!(
        actions(&mut session, "  g()\n  g()\n", Some("refactor")),
        []
    );
}

#[test]
fn views_get_containers_and_lose_them() {
    let start = "import std.ui.{Page}\n\ncomponent A {\n  Page {\n    Column(gap: space.md) {\n      Text(\"\"\"\n        one\n        \"\"\")\n      Text(\"two\")\n    }\n  }\n}\n";
    let mut session = Session::new(start);
    let found = actions(&mut session, "Col‸umn", Some("refactor"));
    let of = |title: &str| {
        let found = found.iter().find(|(own, _)| own == title);
        found.unwrap_or_else(|| panic!("no {title}")).1.clone()
    };
    let wrapped = of("Put `Column` into a `Row`");
    assert!(
        wrapped.contains("    Row {\n      Column(gap: space.md) {\n"),
        "{wrapped}"
    );
    let bare = of("Take away `Column` around its children");
    assert!(bare.contains("  Page {\n    Text(\"\"\"\n"), "{bare}");
    assert!(bare.contains("\n    Text(\"two\")\n  }"), "{bare}");
    // One view can't become two where only one can be.
    let outer = actions(&mut session, "  Pa‸ge", Some("refactor"));
    assert_eq!(outer.len(), 4, "{outer:?}");
    let mistakes = session.codes();
    for new in [wrapped, bare] {
        session.replace(&new);
        assert_eq!(session.codes(), mistakes, "{new}");
        let answer = session.about("formatting");
        assert!(
            answer == Json::Null || list(&answer, "").is_empty(),
            "{new}\n{answer}"
        );
    }
}

#[test]
fn changes_have_the_line_breaks_of_the_file() {
    let start = "component A {\r\n  Row {\r\n    Text(\"a\")\r\n    Text(\"b\")\r\n  }\r\n}\r\n";
    let mut session = Session::new(start);
    let found = actions(&mut session, "Text(\"a\")\r\n    Text(\"b\")", None);
    assert!(found.iter().any(|(_, new)| new.matches('\n').count() > 6));
    for (title, new) in found {
        assert_eq!(
            new.matches('\n').count(),
            new.matches("\r\n").count(),
            "{title}: {new:?}"
        );
    }
}

#[test]
fn things_in_space_get_a_group_and_lose_it() {
    let start = "import std.scene3d.{Mesh, Scene3D}\n\ncomponent A {\n  Scene3D(\"A ball\") {\n    Mesh(.sphere(1), at: float3(0, 1, 0), turn: 30deg)\n  }\n}\nimport std.num.{float3}\n";
    let mut session = Session::new(start);
    let found = actions(&mut session, "    Me‸sh", Some("refactor"));
    let titles: Vec<&str> = found.iter().map(|(title, _)| title.as_str()).collect();
    assert_eq!(titles, ["Put `Mesh` into a `Group`"]);
    let grouped = &found[0].1;
    assert!(grouped.contains("{Mesh, Scene3D, Group}"), "{grouped}");
    session.replace(grouped);
    assert_eq!(session.codes(), [""; 0], "{grouped}");
    let found = actions(&mut session, "    Gro‸up", Some("refactor"));
    let away = "Take away `Group` around its children";
    assert!(found.iter().any(|(title, _)| title == away), "{found:?}");
    // The ball can't stand where the scene does.
    let found = actions(&mut session, "  Scene‸3D", Some("refactor"));
    let titles = found.iter().map(|(title, _)| title.as_str());
    let containers = ["Row", "Column", "Box"].map(|name| format!("Put `Scene3D` into a `{name}`"));
    assert_eq!(titles.collect::<Vec<_>>(), containers);
}
