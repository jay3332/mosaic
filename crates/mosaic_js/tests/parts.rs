//! Exported components as elements for pages of others, from the program to a browser. `UPDATE=1` writes the files in `tests/parts` anew.

mod common;

use std::path::Path;

use mosaic_base::{Diagnostic, Symbol};
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_js::parts::Parts;
use mosaic_js::{Entry, Missing, Options, Output, generate};

const BOOKS: &str = include_str!("parts/books.mos");
/// Two more packages in the same page.
const LAYERS: &str = include_str!("parts/layers.mos");
const RADIO: &str = "import std.ui.{Button}
export component Radio {
  consume player
  property address: string = \"\"
  Button(on click => if player.media == none { player.play(Media.url(address)) } else { player.toggle() }) {
    if player.playing { \"pause\" } else { \"play\" }
  }
}
";

/// Why there is no script.
#[derive(Debug)]
enum No {
    Wrong(Vec<Diagnostic>),
    Missing(Vec<Missing>),
}

/// As `mosaic build --lib --target web` does it. Gives also the types.
fn build(source: &str, is_dev: bool) -> Result<(Output, String), No> {
    let project = Project::single("books.mos", source);
    let checked = mosaic_check::check(&project);
    let shown: String = (checked.diagnostics.iter())
        .filter(|found| found.is_error())
        .map(|found| mosaic_base::render::text(project.sources(), found, false))
        .collect();
    assert!(checked.is_ok(), "{shown}");
    let exports = mosaic_check::exports(&project, &checked);
    let paths: Vec<Symbol> = (exports.components.iter())
        .map(|comp| checked.program.comps[*comp].path)
        .collect();
    let only = MonoOptions {
        target: Some(Symbol::new("web")),
        roots: paths.clone(),
        ..MonoOptions::app()
    };
    let program = mono_with(checked.program, &only).expect("a program that ends");
    let sources = Some(project.sources());
    let parts = Parts::of(&program, sources, ("books", "1.0.0"), &paths).map_err(No::Wrong)?;
    let types = parts.types().to_owned();
    let entry = Entry::Parts(parts);
    let (how, options) = match is_dev {
        true => (OptOptions::default(), Options::dev(entry)),
        false => (
            OptOptions::release(Default::default()),
            Options::release(entry),
        ),
    };
    let output = generate(&opt(program, &how), sources, &options).map_err(No::Missing)?;
    Ok((output, types))
}

/// What is said about a program that can't be a part of a page, each with the line that it is about.
fn refused(source: &str) -> Vec<String> {
    let at = |span: mosaic_base::Span| {
        let line = source
            .get(..span.start as usize)
            .map(|before| before.matches('\n').count());
        line.map_or(0, |line| line + 1)
    };
    match build(source, false) {
        Ok(_) => panic!("nothing is wrong with\n{source}"),
        Err(No::Wrong(found)) => (found.iter())
            .map(|found| format!("{} {} {}", at(found.span), found.code, found.message))
            .collect(),
        Err(No::Missing(found)) => (found.iter())
            .map(|found| format!("{} {}", at(found.at), found.what))
            .collect(),
    }
}

/// What stands in the package, but for the runtime.
#[test]
fn what_is_in_the_package() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/parts");
    let (output, types) = build(BOOKS, true).expect("it can be built");
    let paths: Vec<&str> = output.files.iter().map(|file| &*file.path).collect();
    assert_eq!(paths, ["index.js", "index.js.map"], "there is no page");
    let script = output.text("index.js").expect("a script");
    let own = script.split_once(mosaic_js::js::write::PROGRAM);
    let (own, _) = own
        .expect("the runtime first")
        .1
        .split_once("//# ")
        .expect("a map");
    // The rules of its views are the theme's, which changes often, and with it the numbers in the names of colors.
    let (before, rules) = own.split_once("\n.root {").expect("its rules");
    let (_, after) = rules.split_once("\n`,").expect("their end");
    let own = format!("{}\n`,{after}", before.trim_start());
    let mut wrong = Vec::new();
    for (name, text) in [("books.js", own.as_str()), ("books.d.ts", &types)] {
        let path = folder.join(name);
        if std::env::var("UPDATE").is_ok() {
            std::fs::write(&path, text).expect("a file");
        } else if std::fs::read_to_string(&path).ok().as_deref() != Some(text) {
            wrong.push(name);
        }
    }
    assert_eq!(
        wrong, [""; 0],
        "these would be different, `UPDATE=1` writes them"
    );
}

/// A page can give any value, whatever the program itself gives.
#[test]
fn nothing_is_known_about_a_property() {
    let pick = "component Pick {
  property at: int = 0
  let names = [\"one\", \"two\", \"three\"]
  Text(names[at])
}
export component Inside { Pick(at: 1) }
";
    let stops = |source: &str| {
        let (output, _) = build(source, false).expect("it can be built");
        output.files[0].text.contains("list.index")
    };
    assert!(
        !stops(pick),
        "the index is there when only the program gives it"
    );
    assert!(stops(&format!("export {pick}")));
}

#[test]
fn works_in_a_page_of_somebody_else() {
    if !common::has_browser() || common::is_other_engine() {
        return;
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parts/parts.js");
    for is_dev in [true, false] {
        let (output, _) = build(BOOKS, is_dev).expect("it can be built");
        let folder = common::folder(if is_dev { "parts_dev" } else { "parts" });
        for file in &output.files {
            std::fs::write(folder.join(&file.path), &file.text).expect("a file for a test");
        }
        for (name, source) in [("radio.js", RADIO), ("layers.js", LAYERS)] {
            let (output, _) = build(source, is_dev).expect("it can be built");
            let script = output.text("index.js").expect("a script");
            std::fs::write(folder.join(name), script).expect("a file for a test");
        }
        common::node(&folder, script, &[]);
    }
}

/// What goes on without a view ends with the last element that has to do with it, also if that only has it through something else.
#[test]
fn what_is_heard_ends_with_its_elements() {
    let source = "import std.speech.{speech}
import std.ui.{Button}
service reader {
  consume speech
  async func read() { await speech.say(\"a\") }
}
service jukebox {
  consume sounds
  func ring() { sounds.play(Media.url(\"/a.wav\")) }
}
component Play { consume player Button(on click => player.toggle()) { \"a\" } }
export component Loud { Play() }
export component Rings { consume jukebox Button(on click => jukebox.ring()) { \"a\" } }
export component Sees { consume camera mount { await camera.follow() } Text(\"a\") }
export component Hears { consume microphone Button(on click => await microphone.record()) { \"a\" } }
export component Speaks { consume reader Button(on click => await reader.read()) { \"a\" } }
export component Quiet { Text(\"a\") }
";
    let (output, _) = build(source, true).expect("it can be built");
    let script = output.text("index.js").expect("a script");
    for (tag, rests) in [
        ("books-loud", "[], [restTapes])"),
        ("books-rings", "[], [restSounds])"),
        ("books-sees", "[], [restCamera])"),
        ("books-hears", "[], [restMicrophone])"),
        ("books-speaks", "[], [restSpeech])"),
        ("books-quiet", "[], [])"),
    ] {
        let of = script
            .split_once(&format!("'{tag}'"))
            .expect("an element")
            .1;
        let of: String = of
            .split(';')
            .next()
            .unwrap_or(of)
            .split_whitespace()
            .collect();
        let rests: String = rests.split_whitespace().collect();
        assert!(of.replace(",)", ")").ends_with(&rests), "{tag}: {of}");
    }
}

/// What JavaScript has nothing like, and names that belong to every element.
#[test]
fn what_cant_cross() {
    let of = |inside: &str| {
        refused(&format!(
            "export component TrackRow {{\n{inside}\n  Text(\"a\")\n}}"
        ))
    };
    assert_eq!(
        of("  property draw: (int) -> string"),
        [
            "2 export.type the property `draw` of `TrackRow` can't cross to JavaScript: it is a function"
        ]
    );
    assert_eq!(
        of("  property all: List<(int) -> string>"),
        [
            "2 export.type the property `all` of `TrackRow` can't cross to JavaScript: in it is a function"
        ]
    );
    assert_eq!(
        of("  property row: View? = none"),
        [
            "2 program.unsupported parts of other pages can't have this yet: the view `row` of `TrackRow`"
        ]
    );
    assert_eq!(
        of("  property id: string\n  property tab_index: int = 0"),
        [
            "2 export.name the property `id` of `TrackRow` can't have this name in a web component: every element has `id`",
            "3 export.name the property `tab_index` of `TrackRow` can't have this name in a web component: every element has `tabIndex`",
        ]
    );
    assert_eq!(
        of("  event error()"),
        [
            "2 export.name the event `error` of `TrackRow` can't have this name in a web component: every element of Mosaic sends it when the program has stopped"
        ]
    );
    assert_eq!(
        refused(
            "export component UrlField { Text(\"a\") }\nexport component URLField { Text(\"a\") }"
        ),
        ["2 export.name two exports are called `<url-field>`"]
    );
}

/// Everything that is about the whole page says so, with its place in the program and not in the library.
#[test]
fn what_parts_cant_have_yet() {
    let of = |inside: &str| {
        refused(&format!(
            "import std.ui.{{Button, Dialog, PlayerBar, Tooltip}} export component TrackRow {{\n  state open = true\n{inside}\n}}"
        ))
    };
    for (inside, line, words) in [
        (
            "  Button(on click => open = false) { \"a\" Tooltip(\"b\") }",
            3,
            "`tooltip`",
        ),
        (
            "  if open { Dialog(title: \"a\", on close => open = false) { Text(\"b\") } }",
            3,
            "`tooltip`",
        ),
        (
            "  Column {\n  if open { Text(\"b\", live: .polite) }\n  Button(on click => open = !open) { \"a\" }\n  }",
            4,
            "`live`",
        ),
        (
            "  consume window\n  Button(on click => window.announce(\"a\")) { \"a\" }",
            4,
            "`window.announce`",
        ),
        (
            "  consume window\n  Button(on click => await window.set_full_screen(true)) { \"a\" }",
            4,
            "`window.set_full_screen`",
        ),
        (
            "  consume window\n  Text(\"${window.full_screen}\")",
            1,
            "`window.full_screen`",
        ),
        (
            "  consume files\n  Button(on click => await files.choose()) { \"a\" }",
            4,
            "`files`",
        ),
        ("  Box(shared: \"a\", size: 10px)", 3, "`shared`"),
        ("  PlayerBar()", 3, "`tooltip`"),
        (
            "  consume gamepad\n  mount { await gamepad.as_keys() }",
            1,
            "`TrackRow` uses `gamepad`, which uses `router`",
        ),
        (
            "  consume notifications\n  Button(on click => await notifications.show(\"a\", to: \"/b\")) { \"a\" }",
            4,
            "the place of a message",
        ),
        (
            "  consume notifications\n  Button(on click => await notifications.ask(\"a\")) { \"a\" }",
            4,
            "`notifications.ask`",
        ),
        (
            "  Scroll { Column(lazy: true) { for i in 1..900 { Text(\"$i\") } } }",
            3,
            "`lazy`",
        ),
        (
            "  consume router\n  Button(on click => router.push(\"/\")) { \"a\" }",
            1,
            "export.service",
        ),
    ] {
        let found = of(inside);
        let is_it =
            |found: &String| found.starts_with(&format!("{line} ")) && found.contains(words);
        assert!(found.iter().any(is_it), "{words}: {found:?}");
    }
}
