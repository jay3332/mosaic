//! What comes out for paths that are computed. What is said about them is among the cases in `tests/cases/assets.txt`.

use mosaic_base::Diagnostic;
use mosaic_ir::validate::{Stage, validate};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{Const, Expr, ExprKind, Program};

use mosaic_check::{Checked, Project, check};

/// Checks a program with these files beside it. A picture has nothing in it, and a text its own path.
fn checked(files: &[&str], main: &str) -> Checked {
    let mut project = Project::new();
    let package = project.add_package("example", "");
    project.add_file(package, "main.mos", main);
    for path in files {
        project.add_asset(package, path, *path);
    }
    check(&project)
}

/// Collects what the program looks up in, and which pictures it names.
#[derive(Default)]
struct Found(Vec<String>);

impl Visitor for Found {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Const(Const::Str(text)) = &e.kind {
            self.0.push(text.to_string());
        }
        read::walk_expr(self, e);
    }
}

fn strings(e: &Expr) -> Vec<String> {
    let mut found = Found::default();
    found.expr(e);
    found.0
}

/// The tables that the program looks up paths in, with the paths of each.
fn tables(program: &Program) -> Vec<Vec<String>> {
    let tables = program.globals.iter().filter(|g| g.name == "files");
    let paths = tables.map(|table| match &table.value.expr.kind {
        ExprKind::Map(entries) => {
            let paths = entries.iter().map(|(path, _)| strings(path));
            paths.flatten().collect()
        }
        other => panic!("{other:?}"),
    });
    paths.collect()
}

/// The program, which has no mistakes, and the pictures that come with it.
#[track_caller]
fn right(files: &[&str], main: &str) -> (Program, Vec<String>) {
    let checked = checked(files, main);
    let messages = |all: &[Diagnostic]| {
        let all = all.iter().filter(|d| d.is_error());
        all.map(|d| d.message.clone()).collect::<Vec<_>>()
    };
    assert_eq!(messages(&checked.diagnostics), Vec::<String>::new());
    assert_eq!(
        validate(&checked.program, Stage::Checked),
        Vec::<String>::new()
    );
    let mut assets: Vec<String> = checked.assets.iter().map(|a| a.path.clone()).collect();
    assets.sort_unstable();
    (checked.program, assets)
}

const PICTURES: &[&str] = &[
    "photos/cat.png",
    "photos/dog.png",
    "photos/read.txt",
    "logo.png",
];

/// The constant `name`, whose value has these strings in it.
#[track_caller]
fn has(program: &Program, name: &str, expected: &[&str]) {
    let global = program.globals.iter().find(|g| g.name == name);
    assert_eq!(strings(&global.expect("it is there").value.expr), expected);
}

#[test]
fn one_path_is_written_in_place_of_the_call() {
    let (program, assets) = right(
        PICTURES,
        r#"
struct Photo { file: string }
const folder = "photos"
const is_dark = true
const cat = Photo(file: "cat.png")
func path_of(name: string) -> string = "$folder/$name.png"
export const a: image = asset("$folder/cat.png")
export const b = asset(path_of("dog"))
export const c = asset("photos/${cat.file}")
export const d = asset(if is_dark { path_of("cat") } else { "light.png" })
export const e = asset.text("$folder/read.txt")
export const f = asset.names(folder)
"#,
    );
    has(&program, "a", &["photos/cat.png"]);
    has(&program, "b", &["photos/dog.png"]);
    has(&program, "c", &["photos/cat.png"]);
    has(&program, "d", &["photos/cat.png"]);
    has(&program, "e", &["photos/read.txt"]);
    has(&program, "f", &["cat.png", "dog.png", "read.txt"]);
    assert_eq!(assets, ["photos/cat.png", "photos/dog.png"]);
    assert_eq!(tables(&program), Vec::<Vec<String>>::new());
}

#[test]
fn a_constant_goes_through_a_folder() {
    let (program, assets) = right(
        PICTURES,
        r#"
const names = asset.names("photos").filter(name => name.ends_with(".png"))
export const photos: List<image> = names.map(name => asset("photos/$name"))
export const pairs = names.map(name => (name, asset("photos/$name")))
"#,
    );
    let both = ["photos/cat.png", "photos/dog.png"];
    assert_eq!(assets, both);
    assert_eq!(tables(&program), [both], "one for both calls");
}

#[test]
fn a_constant_with_files_can_need_another_one() {
    let (program, _) = right(
        &["cat", "texts/cat", "texts/dog"],
        r#"
const names = asset.names("texts")
const first = asset.text("texts/${names[0]}")
export const all = asset.text("${first.replace("texts/", with: "")}")
"#,
    );
    has(&program, "all", &["cat"]);
}

#[test]
fn a_loop_gives_every_item() {
    let (program, assets) = right(
        &[
            "photos/1.png",
            "photos/2.png",
            "photos/3.png",
            "photos/cat.png",
        ],
        r#"
struct Photo { file: string, title: string }
const all = [Photo(file: "1.png", title: "One"), Photo(file: "2.png", title: "Two")]
component Gallery {
  state is_open = false
  Column {
    for photo in all { Image(asset("photos/${photo.file}"), label: photo.title) }
    for (i, photo) in all.enumerated() {
      if is_open { Image(asset("photos/${i + 1}.png"), label: photo.title) }
    }
    for i in 1..3 { let name = "$i.png"; Image(asset("photos/$name"), label: name) }
  }
}
func pictures() -> List<image> {
  var found: List<image> = []
  for photo in all.sorted(p => p.title) { found.push(asset("photos/${photo.file}")) }
  return found
}
"#,
    );
    let (one, two, three) = ("photos/1.png", "photos/2.png", "photos/3.png");
    assert_eq!(assets, [one, two, three]);
    let expected = [&[one, two][..], &[one, two, three]];
    assert_eq!(tables(&program), expected);
}

#[test]
fn a_function_is_called_with_something_known() {
    let (program, assets) = right(
        PICTURES,
        r#"
func in_folder(name: string) -> image = asset("photos/$name")
func deeper(name: string) -> image = in_folder("$name.png")
func unused(name: string) -> image = asset("none/$name")
component Page {
  Column {
    Image(deeper("cat"), label: "Cat")
    Image(in_folder("dog.png"), label: "Dog")
    for name in ["cat"] { Image(deeper(name), label: name) }
  }
}
"#,
    );
    let both = ["photos/cat.png", "photos/dog.png"];
    assert_eq!(assets, both);
    assert_eq!(tables(&program), [&both[..], &[]]);
}

#[test]
fn a_function_that_calls_itself_and_a_variable() {
    let (program, _) = right(
        &["1.txt", "2.txt"],
        r#"
func down(i: int) -> string = if i == 0 { "" } else { asset.text("$i.txt") + down(i - 1) }
func up() -> List<string> {
  var i = 0
  var found: List<string> = []
  while i < 2 { i += 1; found.push(asset.text("$i.txt")) }
  return found
}
export const all = down(2)
"#,
    );
    assert_eq!(tables(&program), [["1.txt", "2.txt"]]);
}

/// A function that needs far more work than a constant may take, and ones that use what it gives.
const HEAVY: &str = r#"
export struct Page { name: string, title: string, size: int }
func parse(text: string) -> Page {
  var sum = 0
  for i in 0..<20_000_000 { sum = (sum + i) % 7 }
  return Page(name: text, title: "$text $sum", size: sum)
}
func shown(page: Page, all: List<Page>) -> string {
  let (a, b) = (page.title, all.count)
  return if page.size > 3 && a != "" { "$a of $b" } else { page.name }
}
"#;

#[test]
fn much_work_with_what_is_in_the_files() {
    let files = [
        "pages/a.md",
        "pages/b.md",
        "pages/a.md.png",
        "pages/b.md.png",
    ];
    let (program, assets) = right(
        &files,
        &format!(
            r#"{HEAVY}
const names = asset.names("pages").filter(name => name.ends_with(".md"))
const total = parse("").size
export const pages = names.map(name => parse(asset.text("pages/$name")))
export const all = pages.map(page => shown(page, pages))
export const entries = names.map(name => {{
  let page = parse(asset.text("pages/$name"))
  let title = if page.size + total > 3 {{ page.title.upper() }} else {{ "$name: ${{page.title}}" }}
  let photo: image = asset("pages/$name.png")
  return (title, photo, shown(page, [page]).count, total)
}})
export func read() -> List<string> {{
  var found: List<string> = []
  for (i, name) in names.enumerated() {{
    let page = parse(asset.text("pages/$name"))
    found.push(page.title)
    found[i] += "${{page.size}}"
  }}
  return found
}}
"#
        ),
    );
    assert_eq!(assets, [files[2], files[3]]);
    let all = tables(&program);
    let texts = vec![files[0].to_owned(), files[1].to_owned()];
    assert!(all.contains(&texts), "{all:?}");
}

/// The path depends on what needs too much work.
#[test]
fn too_much_work() {
    let main = format!(
        r#"{HEAVY}
const names = ["a.md", "b.md"]
export const pages = names.map(name => parse(asset.text(name)).title).map(title => asset.text(title))
"#
    );
    let message = "this path can't be computed while the program is built: it is too much work";
    assert_eq!(messages(&["a.md", "b.md"], &main), [message]);

    // Each one alone could be computed, and all of them together would take minutes.
    let main = r#"
func heavy(i: int) -> int { var sum = i; for k in 0..<900_000 { sum = (sum + k) % 7 }; return sum }
component Page { Column { for i in 0..<1000 { Text(asset.text("${heavy(i) * 0}.md")) } } }
"#;
    assert_eq!(messages(&["0.md"], main), [message]);
}

/// A call opens files for 200,000 combinations of values, and no more.
#[test]
fn many_combinations() {
    let main = |to: i32| {
        format!(
            r#"
export func texts() -> int {{
  var n = 0
  for i in 0..<{to} {{ let k = i % 2; for j in 0..<200 {{ n += asset.text("${{(k + j) % 2}}.md").count }} }}
  return n
}}
"#
        )
    };
    let files = ["0.md", "1.md"];
    let (program, _) = right(&files, &main(1000));
    assert_eq!(tables(&program), [files]);
    let message = "this path can't be computed while the program is built: there are too many";
    assert_eq!(messages(&files, &main(1001)), [message]);
    let nothing = "component Page { Column { for i in 0..<2_000_000_000 { for j in 0..<i / 2_000_000_000 { Text(asset.text(\"$j.md\")) } } } }";
    assert_eq!(messages(&files, nothing), [message]);
}

fn messages(files: &[&str], main: &str) -> Vec<String> {
    let diagnostics = checked(files, main).diagnostics;
    diagnostics.into_iter().map(|d| d.message).collect()
}

/// What was looked at for the calls before one can be gone by then, and must not be taken for what is looked at for this one.
#[test]
fn a_call_after_others() {
    let function = |i| {
        format!(
            r#"
func texts_{i}() -> List<string> {{
  var found: List<string> = []
  for folder in ["photos"] {{ for name in asset.names(folder) {{ found.push(asset.text("$folder/$name")) }} }}
  return found
}}
"#
        )
    };
    for (functions, before) in (0..4).flat_map(|i| (0..3).map(move |j| (i, j))) {
        let functions: String = (0..functions).map(function).collect();
        let before = "  expect names.count == 2\n".repeat(before);
        let main = format!(
            r#"
const names = asset.names("photos").filter(name => name.ends_with(".png"))
{functions}
test "all" {{
{before}  let all: List<image> = names.map(name => asset("photos/$name"))
}}
"#
        );
        let (_, assets) = right(PICTURES, &main);
        assert_eq!(assets, ["photos/cat.png", "photos/dog.png"], "{main}");
    }
}
