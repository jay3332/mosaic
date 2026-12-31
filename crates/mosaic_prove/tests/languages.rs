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

/// A component with a text beside a box of 200px. `before` is above it, and `parts` are parts of it. Larger text would have no room in any
/// language.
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
app Small {{ text_scale = 1; window Main {{ Box(width: 1px, height: 1px) }} }}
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

/// A theme that isn't exported would count as one of every program, so tests of the library that need one are in `crates/mosaic_interp/tests/library`.
#[test]
fn the_library_has_no_themes_of_its_own() {
    let program = compile(&project("component App { Text(\"a\") }", &[]));
    let hidden: Vec<&str> = (program.hidden_themes.iter())
        .map(|id| program.themes[*id].name.as_str())
        .collect();
    assert_eq!(hidden, [""; 0]);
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
app Small { text_scale = 1; window Main { Box(width: 1px, height: 1px) } }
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

/// The solver gives up on so many languages at once, so they are looked at a few at a time.
#[test]
fn the_last_of_many_languages_counts() {
    let texts = r#"if self.width > 500px { "Discard" } else { "Drop" }"#;
    let source = beside(texts, "", "");
    let tags = "de fr es it pt nl sv da nb fi pl cs";
    let files = |last: &'static str| {
        let mut files: Vec<(&str, &str)> = tags
            .split(' ')
            .map(|tag| (tag, "\"Discard\" = \"Weg\"\n\"Drop\" = \"Weg\""))
            .collect();
        files.last_mut().expect("twelve").1 = last;
        files
    };
    let short = "\"Discard\" = \"Zahodit\"\n\"Drop\" = \"Pustit\"";
    assert_eq!(said(&source, &files(short)), "");
    let long = "\"Discard\" = \"Zahodit\"\n\"Drop\" = \"Nejneobhospodařovávatelnější\"";
    let said = said(&source, &files(long));
    assert!(said.contains("the language is `cs`"), "{said}");
}

/// `cargo test --release -p mosaic_prove --features check --test languages -- --ignored --nocapture`
#[test]
#[ignore = "measures"]
fn many_languages() {
    const TAGS: &str =
        "de fr es it pt nl sv da nb fi pl cs sk hu ro bg el tr ru uk hr sl lt lv et ja ko zh vi id";
    const SOURCE: &str = r#"
struct Order { id: int, name: string, count: int }

component OrderRow {
  property order: Order
  event delete()
  state asks = false
  spec {
    given self.width >= 320px
    assert forall t in self.texts { t.inside(self) }
  }
  Row(gap: space.md, align: .center, pad: space.md) {
    Column(fill: true, min_width: 0px) {
      Text(order.name, overflow: .ellipsis)
      Text("${order.count} pieces", color: color.text_muted, overflow: .ellipsis)
    }
    if asks { Button(on click => delete()) { "Delete" } } else { Button(on click { asks = true }) { "Remove" } }
  }
}

component Page {
  property orders: List<Order>
  state query = ""
  computed found = orders.filter(o => o.name.contains(query))
  spec {
    given self.width >= 320px
    assert forall t in self.texts { t.inside(self) }
  }
  Column(gap: space.lg, pad: space.lg) {
    Heading("Your orders", level: 1)
    TextField(label: "Search", value: bind query)
    if found.is_empty { EmptyState(title: "Nothing found", icon: .search) }
    for o in found key o.id { OrderRow(o, on delete { query = "" }) }
    Text("Total: ${found.count}")
    Row(gap: space.sm) {
      Button(on click { query = "" }) { "Back" }
      Button(on click { query = "" }) { "Next" }
    }
    Text("Settings")
    Text("Account")
  }
}

app Orders { title = raw "Orders"; text_scale = 1; window Main { Page([Order(1, raw "Shoes", 2)]) } }
"#;
    let word = |tag: &str, text: &str| format!("{}{}", text.split(' ').next().unwrap(), tag);
    for count in [0, 1, 2, 5, 10, 30] {
        let mut files = Vec::new();
        for tag in TAGS.split(' ').take(count) {
            let mut file = format!(
                "\"${{order.count}} pieces\" = \"${{order.count}} P{tag}\"\n\"Total: ${{found.count}}\" = \"T{tag}: ${{found.count}}\"\n"
            );
            for text in [
                "Delete",
                "Remove",
                "Your orders",
                "Search",
                "Nothing found",
                "Back",
                "Next",
                "Settings",
                "Account",
            ] {
                file += &format!("\"{text}\" = \"{}\"\n", word(tag, text));
            }
            files.push((tag, file));
        }
        let files: Vec<(&str, &str)> = files.iter().map(|(t, f)| (*t, f.as_str())).collect();
        let time = std::time::Instant::now();
        let found = said(SOURCE, &files);
        println!("{count} languages: {:?}\n{found}", time.elapsed());
    }
}
