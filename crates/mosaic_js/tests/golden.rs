//! Small programs and the JavaScript that is made of them, for people to look at. `UPDATE=1` writes the files anew.

mod common;

use std::path::Path;

use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_js::code::{Facts, Gen};
use mosaic_js::js::write::{PROGRAM, Style, write};
use mosaic_js::{Entry, Options};

/// Compiles the app of a file, or its functions that begin with `main`, and gives the script without the runtime.
fn compile(name: &str, source: &str, is_dev: bool) -> String {
    script_of(&Project::single(name, source), name, is_dev)
}

/// The same for a file of a project.
fn script_of(project: &Project, name: &str, is_dev: bool) -> String {
    let mut checked = mosaic_check::check(project);
    for found in &checked.diagnostics {
        let shown = mosaic_base::render::text(project.sources(), found, false);
        assert!(checked.is_ok(), "{shown}");
    }
    let is_app = mosaic_check::start(project, &mut checked).is_ok();
    let keep = MonoOptions {
        keep_all: !is_app,
        ..MonoOptions::app()
    };
    let program = mono_with(checked.program, &keep).expect("a program that ends");
    let passes = OptOptions {
        level: if is_dev {
            OptLevel::Dev
        } else {
            OptLevel::Release
        },
        keep_unused: !is_app,
        ..Default::default()
    };
    let program = opt(program, &passes);
    let entry = if is_app { Entry::App } else { Entry::default() };
    let options = if is_dev {
        Options::dev(entry)
    } else {
        Options::release(entry)
    };
    let facts = Facts::of(&program, &options);
    let mut g = Gen::new(&facts, &options);
    if is_app {
        g.app();
    }
    let file = project.find(name).filter(|_| !is_app);
    for (id, f) in program.funcs.iter_enumerated() {
        let name = f.name.as_str();
        if Some(f.span.file) == file && name.starts_with("main") && !name.contains('.') {
            let var = g.func_var(id);
            g.script.exports.push((var, f.name));
        }
    }
    let script = g.script().unwrap_or_else(|missing| panic!("{missing:?}"));
    // Release builds have the shortest names. Nobody can read them, so these files have the long ones.
    let style = Style {
        is_readable: true,
        shortens_properties: false,
        maps: false,
    };
    let text = write(&script, style).code;
    let own = text.split_once(PROGRAM).map(|(_, own)| own.trim_start());
    own.unwrap_or(&text).to_owned()
}

#[test]
fn golden() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let updates = std::env::var("UPDATE").is_ok();
    let mut wrong = Vec::new();
    let mut files: Vec<_> = std::fs::read_dir(&folder)
        .expect("a folder")
        .map(|entry| entry.expect("a file").path())
        .filter(|path| path.extension().is_some_and(|e| e == "mos"))
        .collect();
    files.sort();
    assert!(!files.is_empty());
    for path in files {
        let source = std::fs::read_to_string(&path).expect("a program");
        let name = path.file_name().and_then(|n| n.to_str()).expect("a name");
        for (is_dev, end) in [(true, "dev.js"), (false, "release.js")] {
            let script = compile(name, &source, is_dev);
            assert_eq!(
                script,
                compile(name, &source, is_dev),
                "it is always the same"
            );
            let path = path.with_extension(end);
            if updates {
                std::fs::write(&path, script).expect("a file");
            } else if std::fs::read_to_string(&path).is_ok_and(|text| text == script) {
                continue;
            } else {
                wrong.push(path.display().to_string());
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "these would be different, `UPDATE=1` writes them:\n{}",
        wrong.join("\n")
    );
}

/// All icons together have over half a megabyte of drawings, which only a program gets that names their list.
#[test]
fn icons_that_a_program_has() {
    let library = include_str!("../../../std/icons/lucide.mos");
    let paths = library.split("path: \"").skip(1);
    let paths: Vec<&str> = paths.filter_map(|rest| rest.split('"').next()).collect();
    assert!(paths.len() > 2000, "only {}", paths.len());
    let drawn = |source: &str| {
        let script = compile("icons.mos", source, false);
        paths.iter().filter(|path| script.contains(**path)).count()
    };
    let button = "import std.style.{IconData}\n\nfunc main() -> IconData = .a_arrow_down";
    assert_eq!(drawn(button), 1);
    let mut project = Project::single("icons.mos", button);
    let list = project.find("std/icons/all.mos").expect("a list");
    project.remove_file(list);
    let without = script_of(&project, "icons.mos", false);
    assert!(
        compile("icons.mos", button, false) == without,
        "the list costs something without an import"
    );
    let picker = "import std.icons.{icons}
import std.style.{IconData}
func main(wanted: string) -> List<IconData> = icons.filter(icon => icon.name.contains(wanted))";
    assert_eq!(drawn(picker), paths.len());
}

/// A file can be used in many places, and is in the script once.
#[test]
fn long_texts_are_there_once() {
    let source = "const terms = asset.text(\"terms.md\")
func main(all: bool) -> string = if all { terms } else { asset.text(\"terms.md\").trim() }
func main_too() -> List<string> = [terms, asset.text(\"terms.md\"), asset.text(\"same.md\")]";
    let mut project = Project::single("terms.mos", source);
    let package = project.root().expect("the program");
    let terms = format!("Terms{}", " and more".repeat(200));
    project.add_asset(package, "terms.md", terms.as_str());
    project.add_asset(package, "same.md", terms.as_str());
    let script = script_of(&project, "terms.mos", false);
    assert_eq!(script.matches(&terms).count(), 1, "{script}");
}

/// Two calls of a component never fill the slot of the same instance, and only one branch is there. So no rule for one of them looks for another one.
#[test]
fn contents_of_a_slot_dont_look_for_each_other() {
    let app = common::app::build(
        "crates/mosaic_js/tests/programs/apart.mos",
        &Entry::App,
        true,
    );
    let css = std::fs::read_to_string(app.folder.join("app.css")).expect("a style sheet");
    let mut found = 0;
    for rule in css.split('}').filter(|rule| !rule.contains(".app:")) {
        for selector in rule
            .split('{')
            .next()
            .into_iter()
            .flat_map(|s| s.split(", "))
        {
            // A class that says what a view does now, as in `first-tag2-0`, can be shared.
            let classes = selector.split('.').filter(|class| !class.contains("-tag"));
            let is_in =
                |class: &str| ["first", "second", "third"].map(|name| class.starts_with(name));
            let mut named = [false; 3];
            for class in classes {
                let now = is_in(class);
                (0..3).for_each(|i| named[i] |= now[i]);
            }
            let named = named.into_iter().filter(|is_named| *is_named).count();
            assert!(named < 2, "{selector}");
            found += named;
        }
    }
    assert!(found > 0);
}
