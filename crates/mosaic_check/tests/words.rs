//! Which texts of a program are for people.

mod common;

use std::fmt::Write as _;
use std::path::Path;

use common::check_all;
use mosaic_check::{Checked, Project, load};

/// The texts of the program itself, a line for each.
fn list(project: &Project, checked: &Checked) -> String {
    let mut out = String::new();
    for used in checked.texts.list().iter().filter(|used| used.is_own) {
        let file = project.sources().file(used.at.file);
        let line = file.text[..used.at.start as usize].matches('\n').count() + 1;
        let _ = write!(out, "{line}: {:?}", used.text.to_string());
        if let Some(scope) = &used.scope {
            let _ = write!(out, " in {scope}");
        }
        if !used.role.is_empty() {
            let _ = write!(out, ", {}", used.role);
        }
        if !used.numbers.is_empty() {
            let numbers: Vec<&str> = used.numbers.iter().map(|n| n.hole.code()).collect();
            let _ = write!(out, ", counts {}", numbers.join(" and "));
        }
        if !used.cases.is_empty() {
            let _ = write!(out, ", by {}", used.cases.join(" "));
        }
        out.push('\n');
    }
    out
}

/// Prints the texts of programs, for looking at them:
/// `FILES="examples/todo.mos examples/mail" cargo test -p mosaic_check --test words -- --ignored --nocapture`
#[test]
#[ignore = "only for looking"]
fn of_files() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for path in std::env::var("FILES")
        .unwrap_or_default()
        .split_whitespace()
    {
        let mut project = load(folder.join(path)).project;
        let root = project.root().expect("there is a program");
        project.add_translations(root, "en", "languages/en.toml", "");
        let start = std::time::Instant::now();
        let checked = check_all(&project);
        println!("== {path} ({:?})", start.elapsed());
        print!("{}", list(&project, &checked));
        for d in &checked.diagnostics {
            print!("{}", mosaic_base::render::text(project.sources(), d, false));
        }
    }
}

const PROGRAM: &str = r#"
# file: main.mos
enum Gender { case female, case male }
struct Person { name: string, gender: Gender, photos: int, title: Words? = none }
const steps: List<Words> = ["Address", "Payment"]

func news(person: Person, is_new: bool) -> Words = match person.gender {
  case female if is_new => "Welcome!"
  case _ => "${person.name} added a photo".by(person.gender)
}
func looked(id: string) -> Words? = if id == "none" { none } else { "Entry $id" }
func ways() -> Map<string, Words> = ["files": "Files", "mail": "Mail"]
func result(id: string) -> Result<Words, string> = if id == "" { .error("empty") } else { .ok("Found") }

component Card {
  property title: Words
  property note: Words = "Nothing to say"
  property children: View
  Column {
    Heading(title)
    Text(note)
    children
  }
}
component Shown {
  state person = Person("Ada", gender: .female, photos: 3, title: "Countess")
  state price = 1.5
  state name = ""
  let id = "key"
  Column {
    Card(title: "Photos", note: if price > 1.0 { "Costly" } else { "Cheap" }) {
      "${person.photos} photos"
      Text("${person.photos.text()} of ${price.text(digits: 1)} for $name")
    }
    Card(title: person.title ?? "Nobody") { news(person, is_new: true) }
    for step in steps { Text(step, hint: "A step") }
    TextField("Name", value: name, placeholder: "Ada Lovelace", on change(value) => name = value)
    Button("Save", icon: .check, on click => name = "Grace")
    Text(looked(id) ?? raw "Mosaic")
    Text(ways()["files"] ?? "None: $name")
    match result(id) {
      case ok(text) => Text(text)
      case error(text) => Text(raw "$text")
    }
    Text("$name / ${1.5}")
  }
}
app A {
  title = "My photos"
  window Main { Shown() }
}
import std.locale.{Words}
import std.ui.{Button, Heading, TextField}
# file: languages/en.toml
"#;

/// Ids, names of icons and fonts, what is compared and what is typed aren't for people.
#[test]
fn of_a_program() {
    let project = common::project(PROGRAM.trim_start());
    let checked = check_all(&project);
    let shown: Vec<String> = checked
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| mosaic_base::render::text(project.sources(), d, false))
        .collect();
    assert!(shown.is_empty(), "{}", shown.join("\n"));
    let expected = r#"3: "Address" in steps
3: "Payment" in steps
6: "Welcome!" in news
7: "${person.name} added a photo" in news, by female male
9: "Entry $id" in looked
10: "Files" in ways
10: "Mail" in ways
11: "Found" in result
15: "Nothing to say" in Card, note of Card
24: "Countess" in Shown
29: "Photos" in Shown, title of Card
29: "Costly" in Shown, note of Card
29: "Cheap" in Shown, note of Card
30: "${person.photos} photos" in Shown, Card, counts person.photos
31: "${person.photos.text()} of ${price.text(digits: 1)} for $name" in Shown, Card, counts person.photos.text() and price.text(digits: 1)
33: "Nobody" in Shown, title of Card
34: "A step" in Shown, hint
35: "Name" in Shown, label of TextField
35: "Ada Lovelace" in Shown, placeholder of TextField
36: "Save" in Shown, Button
38: "None: $name" in Shown, text
47: "My photos" in A, title of the program
"#;
    assert_eq!(list(&project, &checked), expected);
}

const TRANSLATED: &str = r#"
# file: main.mos
func files(n: int) -> Words = "$n files"
func hello(name: Words) -> Words = "Hello, $name"
func greet() -> Words = hello(raw "Ada")
func rated(stars: float) -> Words = "${stars.text(digits: 1)} stars"
component Shown {
  Column {
    Text(files(3))
    Text(greet())
    Text(rated(4.5))
  }
}
app A {
  title = "Files"
  window Main { Shown() }
}
import std.locale.{Words}
# file: languages/en.toml
"$n files" = { 0 = "No files", one = "$n file", other = "$n files" }
# file: languages/de.toml
"Files" = "Dateien"
"$n files" = { one = "Eine Datei", other = "$n Dateien" }
"Hello, $name" = "Hallo, $name"
"${stars.text(digits: 1)} stars" = "${stars.text(digits: 1)} Sterne"
"#;

/// What the functions of a program look like, and those that it gets for its translations.
fn functions(text: &str) -> String {
    let project = common::project(text.trim_start());
    let checked = check_all(&project);
    if let Some(d) = checked.diagnostics.first() {
        panic!("{}", mosaic_base::render::text(project.sources(), d, false));
    }
    let mut out = String::new();
    for (id, func) in checked.program.funcs.iter_enumerated() {
        let is_made = ["language_index", "plural_form"].contains(&func.name.as_str());
        if is_made || !project.is_std(func.span.file) {
            out += &mosaic_ir::print::func(&checked.program, id);
        }
    }
    assert_eq!(common::sound(checked.program), Vec::<String>::new());
    // The numbers of functions change with the library.
    let mut parts = out.split('#');
    let first = parts.next().unwrap_or("").to_owned();
    parts.fold(first, |out, part| {
        out + part.trim_start_matches(|c: char| c.is_ascii_digit())
    })
}

/// English and German have the same rules for forms, so they share a function.
#[test]
fn translations_are_code() {
    let expected = r#"
fn files(n: int) -> string pure = if language_index(Locale.current().tag) == 1 then if plural_form(n) == 1 then "Eine Datei" else concat(text(n), " Dateien") else if n == 0 then "No files" else if plural_form(n) == 1 then concat(text(n), " file") else concat(text(n), " files")
fn hello(name: string) -> string pure = if language_index(Locale.current().tag) == 1 then concat("Hallo, ", name) else concat("Hello, ", name)
fn greet() -> string pure = hello("Ada")
fn rated(stars: float) -> string pure = {
  let %1 = float.text(stars, wrap(1))
  if language_index(Locale.current().tag) == 1 then concat(%1, " Sterne") else concat(%1, " stars")
}
fn language_index(tag: string) -> int pure = match string.slice(tag, 0, 3) {
  "de" | "de-" => 1
  _ => 0
}
fn plural_form(%0: int) -> int pure = {
  let %1 = if %0 < 0 then if %0 > -1000000000 then -%0 else 1000000000 - (%0 % 1000000) else %0
  if %1 == 1 then 1 else 5
}
"#;
    assert_eq!(functions(TRANSLATED), expected.trim_start());
}

/// A program that has no translations is the same as one that knows nothing about languages.
#[test]
fn others_stay_as_they_are() {
    let (source, _) = TRANSLATED
        .split_once("# file: languages/en.toml")
        .expect("there are translations");
    let shown = |text: &str| {
        let project = common::project(text.trim_start());
        mosaic_ir::print::program(&check_all(&project).program)
    };
    let plain = shown(source);
    assert!(!plain.contains("language_index"));
    let with_languages = shown(&format!("{source}# file: languages/en.toml\n"));
    assert_eq!(plain, with_languages);
}

/// Systems and stores show titles without running the program.
#[test]
fn titles_are_worked_out_for_each_language() {
    let source = r#"
# file: main.mos
const product = raw "Mosaic"
func manual() -> Words = "The manual of $product"
component Shown { Text(manual()) }
app A {
  title = "Files in $product"
  window Main { Shown() }
  window Help(title: manual()) { Shown() }
  window Other(title: "Other", width: 300px) { Shown() }
}
import std.locale.{Words}
# file: languages/de.toml
"Files in $product" = "Dateien in $product"
"The manual of $product" = "Das Handbuch von $product"
"Other" = "Other"
# file: languages/fr.toml
"The manual of $product" = "Le manuel de $product"
"Other" = "Autres"
"Files in $product" = ""
"#;
    let checked = check_all(&common::project(source.trim_start()));
    assert!(checked.is_ok());
    let app = checked.program.app.expect("an app");
    let shown = |titles: &[(mosaic_base::Symbol, String)]| {
        let titles = titles.iter().map(|(tag, title)| format!("{tag}: {title}"));
        titles.collect::<Vec<_>>().join(", ")
    };
    assert_eq!(app.title, "Files in Mosaic");
    // What isn't translated yet is said in the program's own language.
    assert_eq!(shown(&app.titles), "de: Dateien in Mosaic");
    let windows: Vec<String> = app.windows.iter().map(|w| shown(&w.titles)).collect();
    let help = "de: Das Handbuch von Mosaic, fr: Le manuel de Mosaic";
    assert_eq!(windows, ["", help, "fr: Autres"]);
}
