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
            let numbers: Vec<&str> = used.numbers.iter().map(|hole| hole.code()).collect();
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
        let mut project = load(&folder.join(path)).project;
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
enum Gender { case female  case male }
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
