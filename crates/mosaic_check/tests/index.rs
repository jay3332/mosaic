//! What editors ask: definitions, references, types and signatures.

mod common;

use common::{check_all, project};
use mosaic_base::FileId;
use mosaic_check::{Checked, DefinitionId, DefinitionKind, Project};
use mosaic_ir::print;

const MAIN: &str = "\
import model.{Track, longest}
import model

/// Says hello.
/// Twice.
func greet(name: string, times: int = 2) -> string {
  let text = \"Hello $name\"
  return text.repeated(times)
}

struct Queue<T> { items: List<T> = [] }
extend<T: Equatable> Queue<T> {
  /// How many there are.
  computed size: int = items.count
  mutating func add(item: T) { if !(item in items) { items.push(item) } }
}

const best = longest([Track(\"a\", 3), .new(\"b\")])
const again: model.Track? = best
enum Kind { case small  case large(int) }
const kinds: List<Kind> = [.small, .large(3)]
func sizes() -> int {
  var q = Queue([1])
  q.add(2)
  return q.size
}
";

const MODEL: &str = "\
export struct Track { title: string, seconds: int }
export extend Track { static func new(title: string) -> Track = Track(title, seconds: 0) }
export func longest(tracks: List<Track>) -> Track? = tracks.max_by(t => t.seconds)
";

struct Asked {
    project: Project,
    checked: Checked,
}

impl Asked {
    fn new() -> Self {
        let project = project(&format!(
            "// file: main.mos\n{MAIN}// file: model.mos\n{MODEL}"
        ));
        let checked = check_all(&project);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        Self { project, checked }
    }

    fn file(&self, name: &str) -> FileId {
        self.project
            .find(&format!("example/{name}"))
            .expect("the file")
    }

    /// The place of `word` in `around`, which is in the file once.
    fn at(&self, name: &str, around: &str, word: &str) -> (FileId, u32) {
        let file = self.file(name);
        let text = &self.project.sources().file(file).text;
        assert_eq!(text.matches(around).count(), 1, "{around}");
        let start = text.find(around).unwrap() + around.find(word).expect("the word");
        (file, start as u32)
    }

    fn definition(&self, name: &str, around: &str, word: &str) -> DefinitionId {
        let (file, offset) = self.at(name, around, word);
        let found = self.checked.index.definition_at(file, offset);
        found.unwrap_or_else(|| panic!("nothing is defined at `{word}` in `{around}`"))
    }

    /// Kind, signature and the line of the declaration.
    fn declared(&self, name: &str, around: &str, word: &str) -> (DefinitionKind, String, String) {
        let id = self.definition(name, around, word);
        let index = &self.checked.index;
        let d = &index.definitions[id];
        let file = self.project.sources().file(d.span.file);
        let line = file.line_col(d.span.start).line;
        let path = file.path.rsplit('/').next().unwrap();
        (
            d.kind,
            index.signature(&self.checked.program, id),
            format!("{path}:{line}"),
        )
    }

    fn ty(&self, around: &str, word: &str) -> String {
        let (file, offset) = self.at("main.mos", around, word);
        let (_, ty) = self
            .checked
            .index
            .type_at(file, offset)
            .expect("an expression");
        print::ty(&self.checked.program, ty)
    }
}

#[test]
fn definitions() {
    let asked = Asked::new();
    let is = |around: &str, word: &str, kind: DefinitionKind, signature: &str, place: &str| {
        let found = asked.declared("main.mos", around, word);
        assert_eq!(
            found,
            (kind, signature.into(), place.into()),
            "`{word}` in `{around}`"
        );
    };
    use DefinitionKind as K;
    is(
        "return text.repeated",
        "text",
        K::Let,
        "let text: string",
        "main.mos:7",
    );
    is(
        "Hello $name",
        "name",
        K::Param,
        "name: string",
        "main.mos:6",
    );
    is(
        "repeated(times)",
        "times",
        K::Param,
        "times: int",
        "main.mos:6",
    );
    is(
        "text.repeated(",
        "repeated",
        K::Func,
        "func repeated(times: int) -> string",
        "text.mos:49",
    );
    is("[Track(", "Track", K::Struct, "struct Track", "model.mos:1");
    is(
        ".new(",
        "new",
        K::Func,
        "func new(title: string) -> Track",
        "model.mos:2",
    );
    is(
        "= longest([",
        "longest",
        K::Func,
        "func longest(tracks: List<Track>) -> Track?",
        "model.mos:3",
    );
    is(
        "Track? = best",
        "best",
        K::Const,
        "const best: Track?",
        "main.mos:18",
    );
    is(
        "model.Track",
        "model",
        K::Module,
        "module model",
        "model.mos:1",
    );
    is("[.small", "small", K::Case, "case small", "main.mos:20");
    is(
        "q.size",
        "size",
        K::Computed,
        "computed size: int",
        "main.mos:14",
    );
    is("q.size", "q", K::Var, "var q: Queue<int>", "main.mos:23");
    is(
        "size: int = items.count",
        "items",
        K::Field,
        "items: List<T>",
        "main.mos:11",
    );
}

#[test]
fn references() {
    let asked = Asked::new();
    let texts = |id: DefinitionId| -> Vec<String> {
        let places = asked.checked.index.references_to(id).map(|span| {
            let file = asked.project.sources().file(span.file);
            let at = file.line_col(span.start);
            let text = &file.text[span.start as usize..span.end as usize];
            format!(
                "{} {}:{} {text}",
                file.path.rsplit('/').next().unwrap(),
                at.line,
                at.col
            )
        });
        places.collect()
    };
    let track = texts(asked.definition("model.mos", "struct Track", "Track"));
    assert_eq!(track.len(), 9, "{track:#?}");
    assert!(track.iter().all(|t| t.ends_with(" Track")), "{track:#?}");
    let name = texts(asked.definition("main.mos", "greet(name", "name"));
    assert_eq!(name, ["main.mos 6:12 name", "main.mos 7:22 name"]);
    let add = texts(asked.definition("main.mos", "q.add(2)", "add"));
    assert_eq!(add, ["main.mos 15:17 add", "main.mos 24:5 add"]);
}

#[test]
fn types() {
    let asked = Asked::new();
    assert_eq!(asked.ty("return text.repeated", "text"), "string");
    assert_eq!(asked.ty("Track? = best", "best"), "Track?");
    assert_eq!(asked.ty("q.size", "size"), "int");
    assert_eq!(asked.ty("item in items", "items"), "List<T>");
    assert_eq!(asked.ty("[.small", "small"), "Kind");
    // Every expression of a body has one.
    let main = asked.file("main.mos");
    let count = asked
        .checked
        .index
        .types
        .iter()
        .filter(|(s, _)| s.file == main)
        .count();
    assert!(count > 25, "{count}");
}

#[test]
fn docs() {
    let asked = Asked::new();
    let docs = |around: &str, word: &str| {
        let id = asked.definition("main.mos", around, word);
        asked.checked.index.definitions[id]
            .docs
            .as_deref()
            .map(str::trim)
            .map(str::to_owned)
    };
    assert_eq!(
        docs("func greet", "greet").as_deref(),
        Some("Says hello.\nTwice.")
    );
    assert_eq!(
        docs("q.size", "size").as_deref(),
        Some("How many there are.")
    );
    assert!(docs("text.repeated(", "repeated").is_some());
}

#[test]
fn everything_is_in_order() {
    let asked = Asked::new();
    let index = &asked.checked.index;
    let key = |s: &mosaic_base::Span| (s.file, s.start, std::cmp::Reverse(s.end));
    assert!(index.references.is_sorted_by_key(|(s, _)| key(s)));
    assert!(index.types.is_sorted_by_key(|(s, _)| key(s)));
    for (span, ty) in index.types.iter().take(2000) {
        assert_eq!(index.type_of(*span), Some(*ty));
    }
}
