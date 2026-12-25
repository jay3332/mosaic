//! Statements hold in every language of a program, or the example says in which one they don't.

#![allow(missing_docs)]

use mosaic_base::render;
use mosaic_check::Project;
use mosaic_ir::Program;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_prove::check::{Checker, Options};
use mosaic_prove::prove::Prover;

fn project(source: &str, translations: &[(&str, &str)]) -> Project {
    let mut project = Project::new();
    let package = project.add_package("small", "");
    project.add_file(package, "main.mos", source);
    for (tag, text) in translations {
        let path = format!("languages/{tag}.toml");
        project.add_translations(package, tag, &path, *text);
    }
    project
}

fn compile(project: &Project) -> Program {
    let checked = mosaic_check::check(project);
    let mut found = checked.diagnostics.iter();
    if let Some(found) = found.find(|d| d.is_error() || d.code.starts_with("language")) {
        panic!("{}", render::text(project.sources(), found, false));
    }
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    mono_with(checked.program, &options).expect("a program that ends")
}

/// What is said about a program with these translations, without the help on what to do about it.
fn said(source: &str, translations: &[(&str, &str)]) -> String {
    let project = project(source, translations);
    let program = compile(&project);
    let prover = Prover::new(&program);
    let checker = Checker::new(&prover, project.sources(), Options::default());
    let mut lines = Vec::new();
    for found in checker.program() {
        let notes = found.notes.into_iter();
        lines.push(found.message);
        lines
            .extend(notes.filter(|n| n.starts_with("in this example") || n.starts_with("it gets")));
    }
    lines.join("\n")
}

/// A component with a text beside a box of 200px. `before` is above it, and `parts` are parts of it.
fn beside(text: &str, before: &str, parts: &str) -> String {
    format!(
        r#"{before}
component Actions {{
  {parts}
  Row(gap: 8px, pad: 16px, width: .fill) {{
    Box(width: 200px, height: 40px)
    Text({text})
  }}
  spec {{
    given self.width >= 400px
    assert forall t in self.texts {{ t.inside(self) }}
  }}
}}
"#
    )
}

const TOO_LONG: &str = "`Text` sticks out of its `Row` by 2px when `self.width` is 400px and";

fn too_long_in(language: &str) -> String {
    format!("{TOO_LONG} the language is `{language}`")
}

#[test]
fn examples_say_in_which_language_they_are() {
    let source = beside(r#""Discard""#, "", "");
    assert_eq!(said(&source, &[]), "");
    let into = |translations: &[(&str, &str)]| {
        let files = translations.iter();
        let files = files.map(|(tag, text)| (*tag, format!("\"Discard\" = {text:?}")));
        let files: Vec<(&str, String)> = files.collect();
        let files: Vec<(&str, &str)> = files.iter().map(|(tag, text)| (*tag, &**text)).collect();
        said(&source, &files)
    };
    assert_eq!(into(&[("de", "Verwerfen"), ("fr", "Jeter")]), "");
    let german = "in this example, \"Unwiderruflich verwerfen\" is 163px wide";
    assert_eq!(
        into(&[("de", "Unwiderruflich verwerfen"), ("fr", "Jeter")]),
        format!("{}\n{german}", too_long_in("de"))
    );
    // Languages that begin alike.
    for (short, long) in [
        ("pt-BR", "pt-PT"),
        ("zh-Hans", "zh-Hant"),
        ("zh-Hant", "zh-Hans"),
    ] {
        let said = into(&[(short, "Descartar"), (long, "Irrevogavelmente")]);
        assert_eq!(said.lines().next(), Some(&*too_long_in(long)));
    }
}

#[test]
fn the_own_language_can_be_the_long_one() {
    let source = beside(r#""Irrevocably discard""#, "", "");
    let german = r#""Irrevocably discard" = "Verwerfen""#;
    let said = said(&source, &[("de", german)]);
    assert_eq!(said.lines().next(), Some(&*too_long_in("en")));
}

#[test]
fn forms_of_words_and_dates_have_their_widths() {
    let files = beside(
        "files(3)",
        r#"func files(n: int) -> Words = "$n files""#,
        "",
    );
    let german = r#""$n files" = { 1 = "Eine Dateienbestandteilliste", other = "$n Dateien" }"#;
    assert_eq!(said(&files, &[("de", german)]), "");
    let german = r#""$n files" = { 1 = "Eine Datei", other = "$n Dateienbestandteile" }"#;
    assert_eq!(
        said(&files, &[("de", german)]),
        format!(
            "{}\nin this example, \"3 Dateienbestandteile\" is 163px wide",
            too_long_in("de")
        )
    );
    // In Hungarian the parts of a date stay together.
    let date = beside("Date(2026, 12, 24).text()", "", "");
    let said = said(&date, &[("hu", "")]);
    assert!(said.contains("the language is `hu`"), "{said}");
    assert!(said.contains("2026. dec. 24."), "{said}");
}

#[test]
fn only_languages_of_the_program_count() {
    let text = r#"if locale.right_to_left { "Irrevocably" } else { "No" }"#;
    let source = beside(text, "", "consume locale");
    let german = r#"
"Irrevocably" = "Unwiderruflich"
"No" = "Nein"
"#;
    assert_eq!(said(&source, &[("de", german)]), "");
    let arabic = said(&source, &[("ar", german)]);
    assert_eq!(arabic.lines().next(), Some(&*too_long_in("ar")));
}

#[test]
fn a_part_of_a_window_can_have_another_language() {
    let around = r#"
component All {
  Column {
    provide locale = Locale.of("de") { Actions() }
  }
  spec {
    given self.width >= 400px
    assert forall t in self.texts { t.inside(self) }
  }
}"#;
    let source = beside(r#""Discard""#, around, "");
    let (short, long) = (r#""Discard" = "Weg""#, r#""Discard" = "Irrevocablement""#);
    // `All` never shows French, but `Actions` can be anywhere.
    let french = said(&source, &[("de", short), ("fr", long)]);
    assert_eq!(french.lines().next(), Some(&*too_long_in("fr")));
    assert!(!french.contains("Column"), "{french}");
    let german = said(&source, &[("de", long), ("fr", short)]);
    assert!(
        german.contains("`Text` in `Actions` sticks out of `Column` by 2px"),
        "{german}"
    );
}

#[test]
fn steps_are_taken_in_the_language_of_the_example() {
    let source = r#"
component Actions {
  state asks = false
  Row(gap: 8px, pad: 16px, width: .fill) {
    Box(width: 200px, height: 40px)
    Button(on click { asks = true }) { if asks { "Sure?" } else { "Discard" } }
  }
  spec {
    given self.width >= 400px
    assert forall t in self.texts { t.inside(self) }
  }
}
"#;
    let german = r#"
"Discard" = "Weg"
"Sure?" = "Unwiderruflich?"
"#;
    let said = said(source, &[("de", german)]);
    let steps = r#"it gets there like this: click button "Weg""#;
    assert!(said.contains("the language is `de`"), "{said}");
    assert!(said.ends_with(steps), "{said}");
}

#[test]
fn answers_count_until_there_is_another_language() {
    let source = format!(
        "{}component Plain {{ Box(width: 200px, height: 40px) }}\n",
        beside(r#""Discard""#, "", "")
    );
    let german = ("de", r#""Discard" = "Verwerfen""#);
    let keys = |translations: &[(&str, &str)]| {
        let program = compile(&project(&source, translations));
        ["Actions", "Plain"].map(|name| {
            let mut comps = program.comps.iter_enumerated();
            let comp = comps.find(|(_, comp)| comp.name == name).expect("it").0;
            Prover::new(&program).key(comp, "").meaning
        })
    };
    let before = keys(&[german, ("fr", r#""Discard" = "Jeter""#)]);
    // It is asked for in the same way, but there are other regions.
    let other = keys(&[german, ("nl", r#""Discard" = "Jeter""#)]);
    assert_ne!(before[0], other[0]);
    assert_eq!(before[1], other[1]);
}
