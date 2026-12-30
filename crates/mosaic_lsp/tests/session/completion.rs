//! Lists while typing: what is first, what isn't there, and what accepting gives.

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::client::{Client, Folder, apply, cursor};

/// Another module of the package.
const GARDEN: &str = r#"//! Everything that grows.

/// How a plant feels. More about that.
export enum Mood { case happy, case thirsty(days: int) }

export struct Plant {
  name: string
  height: float = 0.0
  mood: Mood = .happy

  func water(by: float) -> Plant = self
}

/// Shows one plant.
export component PlantCard {
  /// Which one it is.
  property plant: Plant
  property is_big: bool = false
  /// Somebody wants to know more.
  event open?(name: string)
  Text(plant.name)
}

export template Hushed for Button { set radius = 2px }

export const greenest = #00ff00
import std.ui.{Button}
"#;

/// An editor with one document whose text is replaced all the time.
struct Editor {
    client: Client,
    uri: String,
    _folder: Folder,
}

/// What the editor shows.
struct List {
    items: Vec<Json>,
    text: String,
}

impl Editor {
    fn new() -> Self {
        let folder = Folder::package(&[("garden.mos", GARDEN), ("main.mos", "")]);
        let mut client = Client::new(&[&folder]);
        let uri = folder.uri("src/main.mos");
        client.open(&uri, "");
        Self {
            client,
            uri,
            _folder: folder,
        }
    }

    fn complete(&mut self, text: &str) -> List {
        self.complete_after(text, None)
    }

    /// The same after a character that an editor asks for by itself.
    fn complete_after(&mut self, text: &str, trigger: Option<&str>) -> List {
        let (text, at) = cursor(text);
        self.client.replace(&self.uri, &text);
        let mut params = obj! {
            "textDocument" => obj! { "uri" => self.uri.as_str() },
            "position" => at,
        };
        if let (Some(trigger), Json::Obj(fields)) = (trigger, &mut params) {
            let context = obj! { "triggerKind" => 2, "triggerCharacter" => trigger };
            fields.push(("context".into(), context));
        }
        let answer = self.client.request("textDocument/completion", params);
        let answer = answer.expect("a list");
        let items = answer.get("items").and_then(Json::as_arr).expect("items");
        let mut items = items.to_vec();
        // Editors sort by this.
        items.sort_by_key(|item| text_of(item, "sortText").to_owned());
        List { items, text }
    }
}

fn text_of<'a>(item: &'a Json, key: &str) -> &'a str {
    item.get(key).and_then(Json::as_str).unwrap_or_default()
}

impl List {
    fn labels(&self) -> Vec<&str> {
        self.items
            .iter()
            .map(|item| text_of(item, "label"))
            .collect()
    }

    fn first(&self) -> &str {
        self.labels().first().copied().unwrap_or("nothing")
    }

    fn has(&self, label: &str) -> bool {
        self.labels().contains(&label)
    }

    fn item(&self, label: &str) -> &Json {
        let mut items = self.items.iter();
        let found = items.find(|item| text_of(item, "label") == label);
        found.unwrap_or_else(|| panic!("no `{label}` in {:?}", self.labels()))
    }

    /// The document after an entry was chosen, with the cursor as `$0` where the server has put it.
    fn accept(&self, label: &str) -> String {
        let item = self.item(label);
        let mut edits = vec![item.get("textEdit").expect("an edit").clone()];
        let more = item.get("additionalTextEdits").and_then(Json::as_arr);
        edits.extend(more.unwrap_or_default().iter().cloned());
        apply(&self.text, &edits)
    }
}

/// What an entry of a list stands behind, for lists in which others may come first.
#[track_caller]
fn is_among(list: &List, count: usize, label: &str) {
    let labels = list.labels();
    let first = &labels[..labels.len().min(count)];
    assert!(first.contains(&label), "`{label}` isn't in {first:?}");
}

/// Texts with a cursor, and what has to be first there.
#[track_caller]
fn first_is(cases: &[(&str, &str)]) {
    let mut editor = Editor::new();
    let mut wrong = Vec::new();
    for (text, wanted) in cases {
        let list = editor.complete(text);
        if list.first() != *wanted {
            let labels = list.labels();
            let start = &labels[..labels.len().min(8)];
            wrong.push(format!("`{wanted}` isn't first in\n{text}\nbut {start:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

#[test]
fn members_of_a_function() {
    let mut editor = Editor::new();
    let list = editor.complete("const notes = asset.‸");
    assert_eq!(list.labels(), ["bytes", "names", "text", "value"]);
    assert!(editor.complete("const logo = ass‸").has("asset"));
}

#[test]
fn the_first_member_is_the_right_one() {
    first_is(&[
        ("func f(items: List<string>) -> int = items.cou‸", "count"),
        (
            "func f(items: List<string>) -> List<int> = items.ma‸",
            "map",
        ),
        ("func f(name: string) -> string = name.tr‸", "trim"),
        ("func f(name: string) -> bool = name.is_e‸", "is_empty"),
        (
            "struct P { x: int, y: int }\nfunc f(p: P) -> int = p.‸",
            "x",
        ),
        // The rest of the file doesn't parse.
        (
            "struct P { x: int, y: int }\nfunc f(p: P) { let a = p.‸\n  let b = (\n}",
            "x",
        ),
        (
            "func f(items: List<string>) {\n  let n = items.co‸\n  let m = 1\n}",
            "count",
        ),
        ("func f(a: string?) -> string = a.o‸", "or"),
        // A whole number is wanted, and only one of the members is one.
        (
            "struct P { name: string, size: int }\nfunc f(p: P) -> int { return p.‸ }",
            "size",
        ),
    ]);
}

#[test]
fn the_first_value_fits() {
    first_is(&[
        ("func f(count: int, name: string) -> string = ‸", "name"),
        (
            "func f(count: int, name: string) -> int { return ‸ }",
            "count",
        ),
        (
            "func f(is_on: bool) { let a: int = 1\n  if ‸ { } }",
            "is_on",
        ),
        ("func f() { let total = 1\n  let b = to‸ }", "total"),
        ("func f() { let total = 1\n  tot‸\n}", "total"),
        (
            "enum Size { case small, case large }\nfunc f() -> Size = .‸",
            "small",
        ),
        (
            "enum Size { case small, case large }\nfunc f() -> Size = .l‸",
            "large",
        ),
        (
            "enum Size { case small, case large }\nfunc f(s: Size) -> bool = s == .‸",
            "small",
        ),
        (
            "enum Size { case small, case large }\nfunc g(size: Size) {}\nfunc f() { g(.‸) }",
            "small",
        ),
        ("func f(on: bool) {}\nfunc g() { f(on: tr‸) }", "true"),
    ]);
}

#[test]
fn types_of_traits() {
    let mut editor = Editor::new();
    let source = "trait Source { type Item; type Key: Hashable; func next() -> Item? }\n";
    let list = editor.complete(&format!(
        "{source}func f<S: Source>(s: S) -> S.‸ = s.next()"
    ));
    assert_eq!(list.labels(), ["Item", "Key"]);
    let list = editor.complete(&format!("{source}func f<S: Source>(s: S.It‸) {{}}"));
    assert_eq!(list.labels()[0], "Item");
}

#[test]
fn several_numbers_in_one_value() {
    first_is(&[
        ("func f(a: float3‸) {}", "float3"),
        (
            "func f(a: float3) -> float = a.len‸\nimport std.num.{float3}",
            "length",
        ),
        (
            "func f(a: float3) -> float3 = (a * 2).norm‸\nimport std.num.{float3}",
            "normalized",
        ),
    ]);
}

#[test]
fn words_come_where_they_fit() {
    first_is(&[
        ("exp‸", "export"),
        ("export comp‸", "component"),
        ("fu‸", "func"),
        ("component A { st‸ }", "state"),
        ("component A { prop‸\n  Text(\"a\")\n}", "property"),
        ("func f() { ret‸ }", "return"),
        ("func f(items: List<int>) { fo‸ }", "for"),
        ("component A { async f‸ }", "func"),
        ("struct A {\n  a: int\n  priv‸\n}", "private"),
        ("service a {\n  private st‸\n}", "state"),
        ("struct A {\n  a: int\n  private mu‸\n}", "mutating func"),
        ("con‸", "const"),
        ("const f‸", "func"),
        ("struct A {\n  a: int\n  const f‸\n}", "func"),
        ("extend int {\n  static con‸\n}", "const func"),
        ("component A {\n  spec {\n    a‸\n  }\n}", "assert"),
        ("test \"adds\" {\n  ex‸\n}", "expect"),
        // What has begun goes on.
        ("func f(all: List<int>) { for x ‸ }", "in"),
        ("func f(all: List<int>) { for x i‸ all { } }", "in"),
        (
            "component A {\n  property all: List<int>\n  for x in all k‸ { }\n}",
            "key",
        ),
        ("func f(a: bool) {\n  if a {\n  } e‸\n}", "else"),
        (
            "func f(a: bool) -> int = if a { 1 } else if !a { 2 } ‸",
            "else",
        ),
        ("component A {\n  Text(if dark { \"a\" } e‸)\n}", "else"),
        (
            "component A {\n  spec {\n    assert forall v ‸\n  }\n}",
            "in",
        ),
        ("enum A {\n  case a\n  c‸\n}", "case"),
        ("func f(a: int?) {\n  match a {\n    c‸\n  }\n}", "case"),
        (
            "func f(a: int?) {\n  match a {\n    case none { }\n    ‸\n  }\n}",
            "case",
        ),
        ("func f() -> int n‸ { }", "needs"),
        ("service Fake f‸ { }", "for"),
        ("component A {\n  Row(when hovered { s‸ }) { }\n}", "set"),
        // Values that are words.
        ("component A { state is_open = f‸ }", "false"),
        ("component A { Column(fill: t‸) { } }", "true"),
        (
            "component A { Button(busy: ‸) { \"a\" } }\nimport std.ui.{Button}",
            "true",
        ),
    ]);
    let mut editor = Editor::new();
    let list = editor.complete("func f(items: List<string>) = items.‸");
    for word in ["return", "if", "state", "component"] {
        assert!(!list.has(word), "`{word}` after a dot");
    }
    assert!(editor.complete("con‸").has("const func"));
    let list = editor.complete("struct A {\n  a: int\n  c‸\n}");
    assert!(list.has("const func") && list.has("static const func"));
    let list = editor.complete("‸");
    for word in [
        "component",
        "func",
        "struct",
        "enum",
        "import",
        "app",
        "theme",
    ] {
        assert!(list.has(word), "no `{word}` at the start");
    }
    assert!(!list.has("return") && !list.has("count"));
    // After `else` there is nothing more, and a block of something else has none.
    for text in [
        "func f(a: bool) {\n  if a { } else { } e‸\n}",
        "func f(all: List<int>) {\n  for a in all { } e‸\n}",
    ] {
        assert!(!editor.complete(text).has("else"), "{text}");
    }
    let list = editor.complete("func f() {\n  ‸\n}");
    assert!(list.has("let") && list.has("return"));
    assert!(!list.has("component") && !list.has("property"));
}

#[test]
fn views_know_their_arguments() {
    first_is(&[
        ("component A { But‸ }", "Button"),
        ("component A { Row { Te‸ } }", "Text"),
        ("component A { Row(ga‸) { } }", "gap"),
        (
            "component A { Row(gap: ‸) { } }\nimport std.ui.{Base}",
            "space.xxs",
        ),
        (
            "component A { Row(gap: ‸, pad: space.lg) { } }\nimport std.ui.{Base}",
            "space.lg",
        ),
        (
            "component A { Row(gap: s‸) { } }\nimport std.ui.{Base}",
            "space.xs",
        ),
        ("component A { Row(align: .‸) { } }", "start"),
        (
            "component A { Button(on ‸) { \"a\" } }\nimport std.ui.{Button}",
            "click",
        ),
        (
            "component A { Button(on cl‸) { \"a\" } }\nimport std.ui.{Button}",
            "click",
        ),
        (
            "import garden.{Plant, PlantCard}\ncomponent A { PlantCard(‸) }",
            "plant",
        ),
    ]);
    let mut editor = Editor::new();
    let list = editor.complete("component A { Row(gap: space.sm, ‸) { } }\nimport std.ui.{Base}");
    assert!(!list.has("gap"), "it is given already");
    assert!(list.has("align") && list.has("pad"));
    let text = "import garden.{Plant, PlantCard}\ncomponent A { PlantCard(‸) }";
    let list = editor.complete(text);
    let labels = list.labels();
    assert_eq!(labels[..3], ["plant", "is_big", "on open"], "{labels:?}");
    let accepted = list.accept("on open");
    assert!(
        accepted.contains("PlantCard(on open(name) => )"),
        "{accepted}"
    );
}

/// What somebody has declared comes before what is there everywhere, and what fits before all that.
#[test]
fn what_is_meant_comes_first() {
    first_is(&[
        // A component hardly ever has itself inside.
        (
            "component Note {\n  Row { No‸ }\n}\ncomponent Notes { }",
            "Notes",
        ),
        (
            "component A {\n  property items: List<string>\n  property x: int\n  for item in ‸\n}",
            "items",
        ),
        (
            "func f(name: string, scores: Map<string, int>) { for x in ‸ }",
            "scores",
        ),
        // What a field is for is to have its value changed.
        (
            "component A {\n  state name = \"\"\n  TextField(value: ‸)\n}\nimport std.ui.{TextField}",
            "bind",
        ),
        ("app A {\n  theme = ‸\n}\nimport std.ui.{Base}", "Base"),
        // A type can't begin a view.
        ("component A {\n  inpu‸\n}", "TextInput"),
    ]);
    let mut editor = Editor::new();
    let list =
        editor.complete("component A {\n  state count = 0\n  Button(on click => ‸) { \"a\" }\n}\nimport std.ui.{Button}");
    let place = |name: &str| list.labels().iter().position(|label| *label == name);
    assert!(place("count") < place("dark") && place("count") < place("self"));
    assert!(place("dark").is_some());
    // There is no change that could be taken back.
    let list = editor.complete("component A {\n  Text(value: ‸)\n}");
    assert!(!list.has("bind"), "{:?}", list.labels());
    // Only a name can stand after a `$`.
    let list = editor.complete("component A {\n  property x: int\n  Text(\"$‸\")\n}");
    assert_eq!(list.first(), "x");
    for word in ["if", "none", "true", "Text", "Button", "space", "List"] {
        assert!(!list.has(word), "`{word}` after a `$`");
    }
}

#[test]
fn what_is_usual_comes_early() {
    let mut editor = Editor::new();
    let list = editor.complete("struct Tree { }\nstruct Plant { name: ‸ }");
    for name in ["string", "int", "bool", "List", "Tree"] {
        is_among(&list, 8, name);
    }
    let list = editor.complete("component A {\n  state open = false\n  Column {\n    ‸\n  }\n}");
    for name in ["Text", "Row", "Button", "if", "for"] {
        is_among(&list, 16, name);
    }
    let list = editor.complete("component A {\n  ‸\n}");
    for name in ["property", "state", "event", "computed", "func"] {
        is_among(&list, 10, name);
    }
    // A struct that is expected is made here.
    let list = editor.complete(
        "struct Point { x: int }\nfunc of(p: Point) { }\nfunc f(a: int, b: int) { of(‸) }",
    );
    is_among(&list, 3, "Point");
    let list = editor.complete("component A {\n  Table(rows: [1], columns: [Tab‸]) {\n  }\n}\nimport std.ui.{Table, TableColumn}");
    is_among(&list, 3, "TableColumn");
    let list = editor.complete("component A {\n  IconButton(us‸)\n}\nimport std.ui.{IconButton}");
    is_among(&list, 1, "use");
    // `use` and `on` are for components.
    let list = editor.complete("component A {\n  Button(‸) { \"a\" }\n}\nimport std.ui.{Button}");
    is_among(&list, 6, "use");
    is_among(&list, 6, "on click");
    let list = editor.complete("func of(p: int) { }\nfunc f() { of(‸) }");
    assert!(!list.has("use") && !list.has("on"));
}

#[test]
fn accepting_writes_what_is_needed() {
    let mut editor = Editor::new();
    let cases = [
        (
            "func g(a: int) {}\nfunc f() { g‸ }",
            "g",
            "func g(a: int) {}\nfunc f() { g($0) }",
        ),
        (
            "func go() {}\nfunc f() { g‸ }",
            "go",
            "func go() {}\nfunc f() { go() }",
        ),
        // Parentheses that are there stay.
        (
            "func go() {}\nfunc f() { g‸() }",
            "go",
            "func go() {}\nfunc f() { go() }",
        ),
        (
            "component A { Ro‸ }",
            "Row",
            "component A { Row {\n  $0\n} }",
        ),
        // The rest of a word is replaced.
        (
            "func f(total: int) = to‸taal",
            "total",
            "func f(total: int) = total",
        ),
        (
            "func f(name: string) {}\nfunc g() { f(‸) }",
            "name",
            "func f(name: string) {}\nfunc g() { f(name: ) }",
        ),
    ];
    for (text, label, wanted) in cases {
        let list = editor.complete(text);
        // Editors with both ranges replace the word if they are told to, and all others insert.
        assert_eq!(list.accept(label), wanted);
    }
}

#[test]
fn imports_are_added() {
    let mut editor = Editor::new();
    let list = editor.complete("component A { PlantC‸ }");
    assert_eq!(list.first(), "PlantCard");
    let accepted = list.accept("PlantCard");
    assert_eq!(
        accepted,
        "import garden.{PlantCard}\n\ncomponent A { PlantCard($0) }"
    );
    // What is imported already isn't imported twice.
    let list = editor.complete("import garden.{Plant}\n\ncomponent A { PlantC‸ }");
    assert_eq!(
        list.accept("PlantCard"),
        "import garden.{Plant, PlantCard}\n\ncomponent A { PlantCard($0) }"
    );
    // The lines are those of the file.
    let list = editor.complete("// One\r\ncomponent A { PlantC‸ }\r\n");
    let accepted = list.accept("PlantCard");
    assert!(
        accepted.starts_with("import garden.{PlantCard}\r\n\r\n"),
        "{accepted:?}"
    );
    let list = editor.complete("//! About this.\n\nfunc f(p: Plan‸) {}");
    assert_eq!(
        list.accept("Plant"),
        "//! About this.\n\nimport garden.{Plant}\n\nfunc f(p: Plant) {}"
    );
    assert!(!list.has("PlantCard"), "it isn't a type");
}

#[test]
fn imports_know_modules_and_names() {
    first_is(&[
        ("import ga‸", "garden"),
        ("import garden.{Mo‸}", "Mood"),
        ("import garden.{Plant, ‸}", "Mood"),
        ("import std.ic‸", "icons"),
        ("import std.icons.{‸}", "icons"),
        ("import std.sce‸", "scene3d"),
        ("import std.scene3d.{Me‸}", "Mesh"),
    ]);
    let mut editor = Editor::new();
    let list = editor.complete("import garden.{Plant, ‸}");
    assert!(!list.has("Plant"), "it is there already");
    let mood = list.item("Mood");
    let docs = mood.at("documentation.value").and_then(Json::as_str);
    assert!(docs.is_some_and(|docs| docs.contains("How a plant feels")));
}

/// They are in the library, and need an import all the same.
#[test]
fn things_in_space_are_offered_with_their_import() {
    let mut editor = Editor::new();
    let list = editor.complete("component A { Scene3‸ }");
    let new = list.accept("Scene3D");
    assert!(new.starts_with("import std.scene3d.{Scene3D}\n\n"), "{new}");
    let scene =
        "import std.scene3d.{Scene3D}\n\ncomponent A {\n  Scene3D(\"Boxes\") {\n    Mes‸\n  }\n}\n";
    let list = editor.complete(scene);
    let new = list.accept("Mesh");
    assert!(
        new.starts_with("import std.scene3d.{Scene3D, Mesh}\n"),
        "{new}"
    );
    let own = "import std.scene3d.{Mesh, Scene3D}\n\ncomponent A {\n  Scene3D(\"Boxes\") {\n    Mesh(sha‸)\n  }\n}\n";
    assert_eq!(editor.complete(own).first(), "shape");
    let every = own.replace("sha‸", ".sphere(1), til‸");
    assert_eq!(editor.complete(&every).first(), "tilt");
}

/// The library's `File` comes with its import, and one of the program itself is the only one.
#[test]
fn a_type_of_ones_own_hides_that_of_the_library() {
    let mut editor = Editor::new();
    let named = |item: &&Json| text_of(item, "label") == "File";
    let list = editor.complete("func f(a: Fil‸) {}");
    let files: Vec<_> = list.items.iter().filter(named).collect();
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(format!("{:?}", files[0]).contains("import std.files.{File}"));
    for before in ["import std.files.{File}", "struct File { a: int }"] {
        let list = editor.complete(&format!("{before}\n\nfunc f(a: Fil‸) {{}}"));
        let mut files = list.items.iter().filter(named);
        let file = files.next().expect("the known one");
        assert!(file.get("additionalTextEdits").is_none(), "{file:?}");
        assert!(files.next().is_none(), "{before}");
    }
}

#[test]
fn colors_have_squares() {
    let mut editor = Editor::new();
    let list =
        editor.complete("component A { Box(background: color.acc‸) { } }\nimport std.ui.{Base}");
    assert_eq!(list.first(), "accent");
    let accent = list.item("accent");
    assert_eq!(accent.get("kind").and_then(Json::as_i64), Some(16));
    let shown = text_of(accent, "documentation");
    assert!(shown.starts_with('#') && shown.len() == 7, "{shown}");
}

#[test]
fn more_is_told_when_asked() {
    let mut editor = Editor::new();
    let list = editor.complete("func f(name: string) -> string = name.tri‸");
    let item = list.item("trim").clone();
    assert!(item.get("documentation").is_none(), "it is asked for later");
    let resolved = editor.client.request("completionItem/resolve", item);
    let resolved = resolved.expect("the item");
    let docs = resolved.at("documentation.value").and_then(Json::as_str);
    assert!(docs.is_some_and(|docs| docs.contains("trim")), "{docs:?}");
}

#[test]
fn matching_offers_the_cases_that_are_left() {
    let text = "import garden.{Mood}\nfunc f(m: Mood) -> int = match m {\n  case ‸\n}";
    let mut editor = Editor::new();
    let list = editor.complete(text);
    assert_eq!(list.labels()[..2], ["happy", "thirsty"]);
    assert!(list.accept("thirsty").contains("case thirsty($0)"));
}

#[test]
fn templates_and_settings_are_known() {
    let mut editor = Editor::new();
    let list = editor.complete("component A { Button(use ‸) { \"a\" } }\nimport std.ui.{Button}");
    assert!(list.has("Primary"), "{:?}", list.labels());
    assert!(list.accept("Hushed").contains("import garden.{Hushed}"));
    let list = editor.complete("template Loud for Button { set ‸ }\nimport std.ui.{Button}");
    assert!(
        list.has("radius") && list.has("background"),
        "{:?}",
        list.labels()
    );
    let list = editor.complete("component A { Text(\"a\") }\napp Small { ‸ }");
    assert!(list.has("title") && list.has("icon"), "{:?}", list.labels());
}

#[test]
fn apps_and_explorations_have_their_own_names() {
    first_is(&[
        ("app A {\n  win‸\n}", "window"),
        ("app A {\n  ti‸\n}", "title"),
        (
            "kernel f(a: int) -> int {\n  reference = a\n  impl ‸\n}",
            "simd",
        ),
        (
            "kernel f(a: int) -> int {\n  reference = a\n  ver‸\n}",
            "verify",
        ),
        (
            "kernel f(a: int) -> int {\n  reference = a\n  verify e‸\n}",
            "exhaustive",
        ),
        ("app A { targets { ‸ } }", "web"),
        ("app A { targets { web, t‸ } }", "terminal"),
        ("component B { }\napp A { window Main(‸) { B() } }", "title"),
        (
            "component B { }\napp A { window Main(title: \"a\", ‸) { B() } }",
            "width",
        ),
        (
            "component B { }\napp A { window Main(title: \"a\") { ‸ } }",
            "B",
        ),
        ("component B { }\napp A { route \"/\" => ‸ }", "B"),
        (
            "theme Night: Base { color { accent = .black } }\napp A { theme = ‸ }\nimport std.ui.{Base}",
            "Night",
        ),
        ("app A { optimize = ‸ }", ".balanced"),
        (
            "component B { }\nexplore B {\n  vary da‸ in [true]\n}",
            "dark",
        ),
        ("component B { }\nexplore B {\n  judge ‸\n}", "contrast"),
        (
            "component B { }\nexplore B {\n  judge contrast && b‸\n}",
            "balance",
        ),
    ]);
    let mut editor = Editor::new();
    let list = editor.complete("app A { targets { web, ‸ } }");
    assert!(!list.has("web") && list.has("linux"));
    // An app is no value.
    let list = editor.complete("component B { }\napp Shop { route \"/\" => ‸ }");
    assert!(!list.has("Shop"));
}

#[test]
fn tests_know_what_they_test() {
    first_is(&[
        ("test \"a\" w‸ { }", "with"),
        (
            "test \"a\" {\n  let clock = TestClock()\n  clock.ad‸\n}\nimport std.test.{TestClock}",
            "advance",
        ),
        (
            "component B { }\ntest \"a\" {\n  let view = re‸\n}",
            "render",
        ),
        (
            "component B { }\ntest \"a\" {\n  let view = render B() ‸\n}",
            "with",
        ),
        (
            "component B { }\ntest \"a\" {\n  let view = render B() with { clock } ‸\n}",
            "at",
        ),
        ("component A {\n  spec {\n    assert fo‸\n  }\n}", "forall"),
        (
            "component A {\n  spec {\n    budget self.memory <= 1mb o‸\n  }\n}",
            "on",
        ),
        ("const count = 3\ntest \"a\" { expect cou‸ }", "count"),
        ("component B { }\ntest \"a\" { let view = render ‸ }", "B"),
        (
            "component B { }\ntest \"a\" {\n  let view = render B()\n  view.te‸\n}",
            "text",
        ),
        (
            "component B { }\ntest \"a\" {\n  let view = render B()\n  exp‸\n}",
            "expect",
        ),
        (
            "component B { consume clock }\ntest \"a\" { let view = render B() with { clo‸ } }",
            "clock",
        ),
    ]);
    let mut editor = Editor::new();
    let list = editor.complete("component B { }\ntest \"a\" { let view = render ‸ }");
    assert!(!list.has("none") && !list.has("count"));
    // The size is the last.
    let list =
        editor.complete("component B { }\ntest \"a\" { let view = render B() at (1px, 2px) ‸ }");
    assert!(!list.has("with") && !list.has("at"), "{:?}", list.labels());
}

/// `first_is` for texts that are put together.
#[track_caller]
fn first_is_in(around: impl Fn(&str) -> String, cases: &[(&str, &str)]) {
    let texts = cases.iter().map(|(text, wanted)| (around(text), *wanted));
    let texts: Vec<(String, &str)> = texts.collect();
    let cases = texts.iter().map(|(text, wanted)| (text.as_str(), *wanted));
    first_is(&cases.collect::<Vec<_>>());
}

#[test]
fn specs_know_their_facts() {
    let pay = |clause: &str| {
        format!(
            "enum Step {{ case open, case paid(by: string) }}\n\
             component Pay {{\n  property note: string = \"\"\n  state step: Step = .open\n  \
             Text(note)\n  spec {{\n    {clause}\n  }}\n}}"
        )
    };
    first_is_in(
        pay,
        &[
            ("assert self.sta‸", "states"),
            ("assert forall v in self.ch‸", "children"),
            ("assert forall v in self.children { v.le‸ }", "left"),
            ("assert forall s in self.states { s is ‸ }", "open"),
            ("assert forall s in self.states { s.reaches(.p‸) }", "paid"),
            (
                "assert forall v in self.children { v.handles(cl‸) }",
                "click",
            ),
            ("budget self.‸", "update_time"),
            ("budget self.m‸ <= 1mb", "memory"),
            ("given self.w‸", "width"),
            ("given not‸ == \"\"", "note"),
        ],
    );
    let mut editor = Editor::new();
    // Nothing declares facts, so their documentation comes from the server.
    for clause in [
        "assert forall v in self.children { v.‸ }",
        "assert forall t in self.transitions { t.‸ }",
        "budget self.‸",
    ] {
        let list = editor.complete(&pay(clause));
        for item in &list.items {
            let docs = item.at("documentation.value").and_then(Json::as_str);
            assert!(docs.is_some(), "{clause}: {item}");
        }
    }
    let list = editor.complete(&pay("assert forall v in self.children { v.ins‸ }"));
    let accepted = list.accept("inside");
    assert!(accepted.contains("{ v.inside($0) }"), "{accepted}");
    let list = editor.complete(&pay("given self.‸"));
    assert!(!list.has("children"), "it isn't known from outside");
}

#[test]
fn lines_go_on_with_the_right_word() {
    let spec =
        |clause: &str| format!("component A {{\n  Text(\"a\")\n  spec {{\n    {clause}\n  }}\n}}");
    first_is_in(
        spec,
        &[
            ("assert forall a ‸", "in"),
            ("assert forall a, b ‸", "in"),
            ("assert exists a ‸", "in"),
            ("assert forall a, b in self.children w‸", "where"),
            ("assert forall t in self.texts { t.overflow i‸ }", "is"),
            (
                "assert forall t in self.transitions where t.from is .a {\n      t.from i‸\n    }",
                "is",
            ),
            ("budget ‸", "self.update_time"),
            ("budget self.m‸", "memory"),
            ("budget s‸.memory <= 1mb", "self"),
            ("budget self.memory <= 1mb ‸", "on"),
            ("budget self.memory <= 1mb on ‸", ".mid_android"),
            ("budget self.memory <= 1mb on .‸", "mid_android"),
        ],
    );
    let kernel = |clause: &str| {
        format!(
            "kernel twice(a: int) -> int {{\n  reference = a + a\n  impl simd {{ return a + a }}\n  {clause}\n}}"
        )
    };
    first_is_in(
        kernel,
        &[
            ("keep ‸", "if"),
            ("keep if ‸", "self.speedup"),
            ("keep if self.‸ >= 1.2x", "speedup"),
        ],
    );
    first_is(&[
        ("type Small = int ‸", "where"),
        ("type Small = int where ‸", "self"),
        ("type Small = int where s‸", "self"),
        (
            "enum E { case a, case b }\nfunc f(e: E) -> int = match e { case a => 1  ‸ }",
            "case",
        ),
        (
            "enum E { case a, case b }\nfunc f(e: E) { match e { case a { }  ‸ } }",
            "case",
        ),
        // Also after a comma.
        ("enum E { case a, ‸ }", "case"),
        ("enum E { case a, c‸ }", "case"),
        (
            "enum E { case a, case b }\nfunc f(e: E) -> int = match e { case a => 1, ‸ }",
            "case",
        ),
        (
            "enum E { case a, case b }\nfunc f(e: E) { match e { case a { }, c‸ } }",
            "case",
        ),
        ("theme T { color { accent = #ffffff, ‸ } }", "surface"),
        ("theme T { color { accent = #ffffff, foc‸ } }", "focus"),
        (
            "component A { Text(\"a\") }\nexplore A { vary dark ‸ }",
            "in",
        ),
        (
            "component A { Text(\"a\") }\nexplore A { across self.width ‸ }",
            "in",
        ),
        (
            "component A { Text(\"a\") }\nexplore A { across s‸.width in [320px] }",
            "self",
        ),
        ("enum E { case a }\nfunc f(e: E) { if e ‸ }", "is"),
        ("enum E { case a }\nfunc f(e: E) -> bool = e ‸", "is"),
        (
            "enum E { case a }\nfunc f(e: E) { let all = [e]; if true && all[0] ‸ }",
            "is",
        ),
        (
            "kernel twice(a: int) -> int { reference = a + a }\nfunc f(all: List<int>) -> List<int> = twice.‸",
            "over",
        ),
    ]);
    let mut editor = Editor::new();
    for text in [
        "func f() -> int = 1 ‸",
        "func f(a: int ‸) { }",
        "struct A { b: int ‸ }",
    ] {
        let list = editor.complete(text);
        assert!(list.items.is_empty(), "{text}: {:?}", list.labels());
    }
    // Tests need what is made for them.
    is_among(
        &editor.complete("test \"a\" {\n  let clock = T‸\n}"),
        4,
        "TestClock",
    );
    // Nobody wants a list after every space.
    let list = editor.complete_after("func f(e: bool) { if e ‸ }", Some(" "));
    assert!(list.items.is_empty(), "{:?}", list.labels());
}

#[test]
fn gestures_have_phases() {
    let hold = |phase: &str| {
        format!(
            "gesture Hold {{\n  event done(after: Duration)\n  when idle {{\n    {phase}\n  }}\n  \
             when held {{ on pointer_up => go idle }}\n}}"
        )
    };
    first_is(&[
        ("gesture Hold {\n  ‸\n}", "when"),
        ("gesture Hold {\n  ev‸\n}", "event"),
        ("gesture Hold {\n  when idle { }\n  sta‸\n}", "state"),
    ]);
    first_is_in(
        hold,
        &[
            ("‸", "on"),
            ("on pointer_m‸", "pointer_move"),
            ("on pointer_down { go ‸ }", "held"),
            ("on pointer_down => g‸", "go"),
            ("on pointer_down { cl‸ }", "claim"),
            ("on pointer_down { do‸ }", "done"),
        ],
    );
    let mut editor = Editor::new();
    let list = editor.complete(&hold("on pointer_down => go held\n    on ‸"));
    assert!(!list.has("pointer_down"), "it has a handler already");
    assert!(!list.has("click"), "a phase hears of presses only");
    let accepted = list.accept("pointer_move");
    assert!(accepted.contains("on pointer_move(p) => \n"), "{accepted}");

    let page = |argument: &str| {
        let hold = hold("on pointer_down => go held");
        format!("{hold}\ncomponent Page {{\n  Box({argument}) {{ \"a\" }}\n}}")
    };
    let list = editor.complete(&page("use ‸"));
    is_among(&list, 3, "Hold");
    let list = editor.complete(&page("use Hold(‸)"));
    assert_eq!(list.first(), "on done", "{:?}", list.labels());
    assert!(!list.has("on click"), "it is no view");
    let accepted = list.accept("on done");
    assert!(accepted.contains("Hold(on done(after) => )"), "{accepted}");
    // Templates can't have one.
    let template = "\ntemplate Big for Box {\n  use ‸\n}";
    let list = editor.complete(&(hold("") + template));
    assert!(!list.has("Hold"), "{:?}", list.labels());
}

#[test]
fn drawings_and_other_declarations_have_their_own_words() {
    first_is(&[
        ("layout Masonry(columns: int) {\n  ‸\n}", "func arrange"),
        ("draw Ring {\n  ‸\n}", "func paint"),
        ("draw Glow {\n  pix‸\n}", "func pixel"),
        (
            "draw Ring {\n  func paint(canvas: Canvas, size: Size) {\n    canvas.ar‸\n  }\n}\nimport std.drawing.{Canvas, Size}",
            "arc",
        ),
        ("platform Map {\n  ‸\n}", "property"),
        ("platform Map {\n  im‸\n}", "impl"),
        ("platform Map {\n  impl ‸\n}", "web"),
        ("service pump {\n  pro‸\n}", "property"),
        ("service pump {\n  mo‸\n}", "mount"),
    ]);
    let mut editor = Editor::new();
    let list = editor.complete("platform Map {\n  ‸\n}");
    assert!(
        !list.has("state") && !list.has("Text"),
        "{:?}",
        list.labels()
    );
    let list = editor.complete("draw Ring {\n  func paint(canvas: Canvas, size: Size) { }\n  ‸\n}\nimport std.drawing.{Canvas, Size}");
    assert!(
        !list.has("func paint") && list.has("func"),
        "{:?}",
        list.labels()
    );
}

#[test]
fn explorations_know_what_can_change() {
    let explore = |clause: &str| {
        format!(
            "component Badge {{\n  property count: int = 1\n  \"$count\"\n}}\n\
             explore Badge {{\n  {clause}\n}}\nimport std.ui.{{Base}}"
        )
    };
    first_is_in(
        explore,
        &[
            ("vary ‸", "count"),
            ("vary co‸ in [1, 2]", "count"),
            ("vary th‸ in [Base]", "theme"),
            ("vary theme.co‸ in [1]", "color"),
            ("vary theme.color.acc‸ in [#ff0000]", "accent"),
            ("across self.w‸ in [320px]", "width"),
        ],
    );
}

#[test]
fn a_trigger_asks_only_where_little_fits() {
    let mut editor = Editor::new();
    let list = editor.complete_after("func f() { let a = ‸ }", Some(" "));
    assert!(
        list.items.is_empty(),
        "anything fits here: {:?}",
        list.labels()
    );
    let list = editor.complete_after(
        "component A { Row(gap: ‸) { } }\nimport std.ui.{Base}",
        Some(" "),
    );
    assert_eq!(list.first(), "space.xxs");
    let list = editor.complete_after(
        "component A { Button(on ‸) { \"a\" } }\nimport std.ui.{Button}",
        Some(" "),
    );
    assert_eq!(list.first(), "click");
    let list = editor.complete_after("func f(name: string) {}\nfunc g() { f(‸) }", Some("("));
    assert!(list.has("name"));
}

#[test]
fn nothing_is_offered_where_nothing_is_known() {
    let mut editor = Editor::new();
    for text in [
        "// a comment ‸",
        "func f() -> string = \"some te‸xt\"",
        "func ‸() {}",
        "func f(‸) {}",
        "func f() { let ‸ = 1 }",
        "func f() -> float = 1.‸",
    ] {
        let list = editor.complete(text);
        assert!(list.items.is_empty(), "{text}: {:?}", list.labels());
    }
    // But there are values in a text with a value.
    let list = editor.complete("func f(name: string) -> string = \"Hello ${na‸}\"");
    assert_eq!(list.first(), "name");
    let list = editor.complete("func f(name: string) -> string = \"Hello $na‸\"");
    assert_eq!(list.first(), "name");
}
