//! When answers from before still count.

#![allow(missing_docs)]

mod small;

use mosaic_prove::key::Key;
use mosaic_prove::prove::Prover;

const SOURCE: &str = r#"
struct Person { name: string }

func half(x: px) -> px = x / 2.0

component Card {
  property person: Person
  Box(width: half(200px), height: 40px, background: color.accent, on click => note()) {
    Badge(text: person.name)
  }
  func note() { }
  spec {
    given self.width >= 100px
    assert fits(self)
  }
}

component Badge {
  property text: string
  Text(text, overflow: .ellipsis)
}

component Unrelated {
  Box(width: 1px)
}
"#;

fn key(source: &str) -> Key {
    let program = small::compile(source);
    Prover::new(&program).key(small::comp(&program, "Card"), "")
}

/// The key after a change of the source.
fn after(from: &str, to: &str) -> Key {
    assert!(SOURCE.contains(from), "{from}");
    key(&SOURCE.replacen(from, to, 1))
}

#[test]
fn the_same_source_has_the_same_key() {
    assert_eq!(key(SOURCE), key(SOURCE));
}

#[test]
fn what_isnt_used_doesnt_matter() {
    let first = key(SOURCE);
    // What comes after it moves nothing.
    assert_eq!(first, after("Box(width: 1px)", "Box(width: 2px)"));
    for (from, to) in [
        ("struct Person", "// Somebody.\nstruct Person"),
        ("func half", "func other(x: int) -> int = x + 1\nfunc half"),
        ("Badge(text", " Badge( text"),
    ] {
        let other = after(from, to);
        assert_eq!(first.meaning, other.meaning, "{to}");
        assert_ne!(first.exact, other.exact, "{to}");
    }
}

#[test]
fn what_is_used_matters() {
    let first = key(SOURCE);
    for (from, to) in [
        ("x / 2.0", "x / 4.0"),
        ("200px", "201px"),
        ("40px", "4px"),
        (".ellipsis", ".clip"),
        ("100px\n", "101px\n"),
        ("assert fits(self)", "assert !fits(self)"),
        ("name: string }", "name: string  age: int }"),
        ("func note() { }", "func note() { half(1px) }"),
        ("color.accent", "color.danger"),
    ] {
        assert_ne!(first.meaning, after(from, to).meaning, "{to}");
    }
}

#[test]
fn how_it_is_asked_matters() {
    let program = small::compile(SOURCE);
    let comp = small::comp(&program, "Card");
    let mut prover = Prover::new(&program);
    let first = prover.key(comp, "");
    assert_ne!(first.meaning, prover.key(comp, "states 1").meaning);
    prover.options.steps += 1;
    assert_ne!(first.meaning, prover.key(comp, "").meaning);
}
