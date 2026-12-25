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
    assert_eq!(tables(&program), [both, both]);
}

#[test]
fn a_constant_with_files_can_need_another_one() {
    let (program, _) = right(
        &["list.txt", "cat", "texts/cat", "texts/list.txt"],
        r#"
const names = asset.text("list.txt").split("/")
const first = asset.text("texts/${names.first ?? ""}")
export const all = asset.text("${first.replace("texts/", "")}")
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
    for i in 1..=3 { let name = "$i.png"; Image(asset("photos/$name"), label: name) }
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
    let expected = [
        &[one, two][..],
        &[one, two],
        &[one, two, three],
        &[one, two],
    ];
    assert_eq!(tables(&program), expected);
}

#[test]
fn a_function_is_called_with_something_known() {
    let (program, assets) = right(
        PICTURES,
        r#"
func in_folder(name: string) -> image = asset("photos/$name")
func deeper(name: string) -> image = in_folder("$name.png")
func never(name: string) -> image = asset("none/$name")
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
func down(i: int) -> List<string> = if i == 0 { [] } else { [asset.text("$i.txt")] + down(i - 1) }
func up() -> List<string> {
  var i = 0
  var found: List<string> = []
  while i < 2 { i += 1; found.push(asset.text("$i.txt")) }
  return found
}
export const all = down(2)
"#,
    );
    let both = ["1.txt", "2.txt"];
    assert_eq!(tables(&program), [both, both]);
}
