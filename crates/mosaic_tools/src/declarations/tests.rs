use super::*;

fn of(text: &str) -> Vec<Declaration> {
    let mut sources = SourceMap::default();
    let file = sources.add("a.mos", text);
    let parsed = mosaic_syntax::parse(file, text);
    assert!(parsed.is_ok(), "{:?}", parsed.diagnostics);
    declarations(&sources, file, &parsed.module)
}

fn text(text: &str) -> String {
    let mut out = String::new();
    for declaration in of(text) {
        out.push_str(&declaration.head);
        out.push('\n');
        for part in &declaration.parts {
            out.push_str(&format!("  {}\n", part.text));
        }
    }
    out
}

#[test]
fn components_show_what_others_use() {
    let source = r#"
/// A person.
/// Can be invited.
export component Row<T: Equatable> {
  /// Who it is.
  property person: Person
  property options: List<T> = [
  ]
  event invite?(id: int, how: How)
  event close()
  state open = false
  computed x = 1
  func f() { open = true }
  Text(person.name)
}
export draw Line(values: List<float>, tint: Color = color.accent) { func paint(c: Canvas, size: Size) {} }
import std.drawing.{Canvas, Size}
import std.ui.{Base}
"#;
    assert_eq!(
        text(source),
        "\
component Row<T: Equatable>
  person: Person
  options: List<T> = [ ]
  on invite?(id: int, how: How)
  on close()
draw Line
  values: List<float>
  tint: Color = color.accent
"
    );
    let all = of(source);
    assert_eq!(all[0].docs, "A person.\nCan be invited.");
    assert_eq!(all[0].parts[0].docs, "Who it is.");
    assert!(all[0].exported);
}

#[test]
fn types_services_and_the_rest() {
    let source = r#"
struct Point { x: px = 0px, y: px = 0px
  const zero: Point = Point()
  computed length: px = (x * x + y * y).sqrt()
  mutating func move(by: Point) { x += by.x }
  static func at<T: Codable + Equatable>(value: T) -> Point = Point()
}
enum Answer { case yes, case no(string), case later(at: Instant, why: string) }
type Percent = int where self >= 0 && self <= 100
trait Shape { func area() -> float }
extend List<Point>: Shape { func area() -> float = 0.0 }
service mail {
  consume http
  state unread: int = 0
  computed any: bool = unread > 0
  async func load(folder: string = "inbox") -> List<string> needs { http, clock }
}
context depth: int = 0
const words = ["a very long list of words that nobody wants to read in an outline", "b"]
template Loud(size: px = 20px) for Button { set height = size }
theme Night: Base { look { dark = true }; color { accent = #ff0000 }; use Loud for Button }
app Demo {
  title = "Demo"
  targets { web, linux }
  route "/x/:id" => Point(id: route.id)
  window Main { Text("x") }
}
import a.{b}
test "x" { expect true }
import std.time.{Instant}
import std.ui.{Base, Button}
"#;
    assert_eq!(
        text(source),
        "\
struct Point
  x: px = 0px
  y: px = 0px
  const zero: Point = Point()
  computed length: px
  mutating func move(by: Point)
  static func at<T: Codable + Equatable>(value: T) -> Point
enum Answer
  yes
  no(string)
  later(at: Instant, why: string)
type Percent = int where self >= 0 && self <= 100
trait Shape
  func area() -> float
extend List<Point>: Shape
  func area() -> float
service mail
  state unread: int = 0
  computed any: bool
  async func load(folder: string = \"inbox\") -> List<string> needs { http, clock }
context depth: int = 0
const words = …
template Loud(size: px = 20px) for Button
theme Night: Base
  look.dark = true
  color.accent = #ff0000
  use Loud for Button
app Demo
  title = \"Demo\"
  targets { web, linux }
  route \"/x/:id\" => Point(id: route.id)
  window Main
"
    );
}

#[test]
fn sentences() {
    let sentence = first_sentence;
    assert_eq!(sentence("One. Two."), "One.");
    assert_eq!(sentence("As in 2.0. `use x` now."), "As in 2.0.");
    assert_eq!(
        sentence("Things, e.g. this one\nor that. More"),
        "Things, e.g. this one or that."
    );
    assert_eq!(sentence("No period\n\nMore"), "No period");
    assert_eq!(sentence(""), "");
}
