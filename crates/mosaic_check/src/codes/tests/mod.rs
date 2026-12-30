//! Every code has an entry, and every example is what it says.

mod checked;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use mosaic_base::{Diagnostic, FileId};
use mosaic_syntax::parse;

use super::*;
use crate::package::Loader;

/// The codes whose wrong example can't be wrong here, and why.
const NOT_SHOWN: &[(&str, &str)] = &[
    ("syntax.encoding", "examples are UTF-8 themselves"),
    (
        "asset.unreadable",
        "examples are short, and UTF-8 themselves",
    ),
    ("syntax.file_size", "it would need 4 GB"),
    ("package.changed", "it needs a repository on the network"),
    ("package.refused", "it needs a repository on the network"),
];

/// The chapters of the specification.
fn chapters() -> Vec<String> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/src/chapters");
    let files = fs::read_dir(folder).unwrap();
    files
        .map(|file| fs::read_to_string(file.unwrap().path()).unwrap())
        .collect()
}

/// The codes with a rule in the specification, and whether they are only ever warnings.
fn rules() -> BTreeMap<String, bool> {
    let mut found = BTreeMap::new();
    for text in chapters() {
        for rule in text.split("#error-rule(\"").skip(1) {
            let (code, rest) = rule.split_once('"').unwrap();
            let settings = rest.split_once(")[").unwrap().0;
            let warning = settings.contains("\"warning\"");
            *found.entry(code.to_owned()).or_insert(true) &= warning;
        }
    }
    found
}

/// What a program can ask of its window. These look like codes, too.
const WINDOW_FACTS: [&str; 5] = [
    "window.width",
    "window.height",
    "window.visible",
    "window.active",
    "window.full_screen",
];

/// Everything in the sources of this crate that looks like a code.
fn made_here() -> BTreeSet<String> {
    fn read(folder: &Path, groups: &BTreeSet<&str>, found: &mut BTreeSet<String>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if path.is_dir() && !matches!(name, "tests" | "codes") {
                read(&path, groups, found);
            } else if name.ends_with(".rs") && name != "tests.rs" {
                let text = fs::read_to_string(&path).unwrap();
                found.extend(
                    text.split('"')
                        .filter(|part| is_code(part, groups))
                        .map(str::to_owned),
                );
            }
        }
    }
    fn is_code(text: &str, groups: &BTreeSet<&str>) -> bool {
        text.split_once('.').is_some_and(|(group, name)| {
            let plain = |c: char| c.is_ascii_lowercase() || c == '_';
            groups.contains(group)
                && !name.is_empty()
                && name.chars().all(plain)
                && !matches!(name, "mos" | "toml")
                && !mosaic_ir::intrinsics::info(text).pure
                && text != "focus.to"
                && text != "markdown.files"
                && text != "clock.today"
                && !WINDOW_FACTS.contains(&text)
        })
    }
    let groups = all()
        .map(|entry| entry.code.split('.').next().unwrap())
        .collect();
    let mut found = BTreeSet::new();
    read(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &groups,
        &mut found,
    );
    found
}

#[test]
fn every_code_is_explained_once() {
    let rules = rules();
    assert!(
        rules.len() > 200,
        "the rules are written in another way now"
    );
    let made = made_here();
    let mut needed: BTreeSet<&str> = rules.keys().chain(&made).map(|code| &**code).collect();
    needed.extend(mosaic_syntax::codes::CODES.iter().map(|(code, _)| *code));
    needed.extend(mosaic_locale::files::CODES);
    // The checker finds some stops before the program runs, and those are explained as such.
    needed.retain(|code| !stops().any(|stop| stop.code == *code));
    let mut seen = BTreeSet::new();
    for entry in all() {
        assert!(seen.insert(entry.code), "{} is there twice", entry.code);
        if let Some(warning) = rules.get(entry.code) {
            assert_eq!(
                entry.severity == Severity::Warning,
                *warning,
                "{}",
                entry.code
            );
        }
        assert_eq!(explain(entry.code), Some(entry));
    }
    let missing: Vec<_> = needed.difference(&seen).collect();
    let unknown: Vec<_> = seen.difference(&needed).collect();
    assert!(
        missing.is_empty() && unknown.is_empty(),
        "missing: {missing:?}, unknown: {unknown:?}"
    );
    assert_eq!(explain("type.nothing"), None);
}

/// So has everything that stops a running program.
#[test]
fn every_stop_is_explained_once() {
    let mut needed: Vec<String> = Vec::new();
    for text in chapters() {
        let rules = text.split("#stop-rule(\"").skip(1);
        needed.extend(rules.map(|rule| rule.split_once('"').unwrap().0.to_owned()));
    }
    needed.sort();
    let mut seen: Vec<&str> = stops().map(|entry| entry.code).collect();
    assert!(seen.is_sorted(), "they are in the order of their names");
    seen.sort();
    assert_eq!(seen, needed);
    assert!(seen.iter().all(|code| explain(code).is_none()));
}

#[test]
fn the_text_is_a_text() {
    for entry in all().chain(stops()) {
        let Entry {
            code, title, text, ..
        } = *entry;
        assert!(
            !title.ends_with('.') && title.len() <= 70,
            "{code}: {title}"
        );
        assert!(
            title.starts_with(|c: char| c.is_uppercase() || c == '`'),
            "{code}: {title}"
        );
        assert!(
            text.ends_with(['.', '`', ')']) && text.len() >= 40,
            "{code}: {text}"
        );
        for part in [title, text] {
            assert_eq!(part.matches('`').count() % 2, 0, "{code}: {part}");
        }
        for example in [entry.wrong, entry.right] {
            assert!(
                example.ends_with('\n') && !example.starts_with('\n'),
                "{code}"
            );
            assert!(
                !example.contains('\t') && example.lines().all(|line| line.trim_end() == line),
                "{code}"
            );
        }
        assert_ne!(entry.wrong, entry.right, "{code}");
    }
}

#[test]
fn examples_in_several_files() {
    assert_eq!(
        files("const a: int = 1\n"),
        [("main.mos", "const a: int = 1\n")]
    );
    assert_eq!(
        files("# file: mosaic.toml\nname = \"a\"\n// file: a/b.mos\nx\ny\n"),
        [("mosaic.toml", "name = \"a\"\n"), ("a/b.mos", "x\ny\n")]
    );
}

fn parsed(example: &str) -> Vec<Diagnostic> {
    let sources = files(example)
        .into_iter()
        .filter(|(name, _)| name.ends_with(".mos"));
    sources
        .flat_map(|(_, text)| parse(FileId(0), text).diagnostics)
        .collect()
}

#[test]
fn examples_are_written_correctly() {
    let mut wrong = Vec::new();
    for entry in all() {
        let mut check = |which: &str, example: &str, expected: Option<&str>| {
            let found = parsed(example);
            let fits = match expected {
                Some(code) => !found.is_empty() && found.iter().all(|one| one.code == code),
                None => found.is_empty(),
            };
            if !fits {
                let found: Vec<String> = found
                    .iter()
                    .map(|one| format!("{}: {}", one.code, one.message))
                    .collect();
                wrong.push(format!("{}, {which}: {found:?}", entry.code));
            }
        };
        let by_parser = mosaic_syntax::codes::explain(entry.code).is_some();
        let shown = NOT_SHOWN.iter().all(|(code, _)| *code != entry.code);
        check(
            "wrong",
            entry.wrong,
            (by_parser && shown).then_some(entry.code),
        );
        check("right", entry.right, None);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The first fix that is offered turns the wrong example of a mistake in writing into something that can be read.
#[test]
fn fixes_help() {
    let mut without = Vec::new();
    for entry in all().filter(|entry| mosaic_syntax::codes::explain(entry.code).is_some()) {
        for (_, text) in files(entry.wrong) {
            let found = parse(FileId(0), text).diagnostics;
            let mut edits: Vec<_> = found
                .iter()
                .filter_map(|one| one.fixes.first())
                .flat_map(|fix| &fix.edits)
                .collect();
            if edits.len() < found.len() {
                without.push(entry.code);
                continue;
            }
            edits.sort_by_key(|edit| std::cmp::Reverse((edit.span.start, edit.span.end)));
            let mut fixed = text.to_owned();
            for edit in edits {
                fixed.replace_range(edit.span.start as usize..edit.span.end as usize, &edit.text);
            }
            let left = parse(FileId(0), &fixed).diagnostics;
            assert!(left.is_empty(), "{}: {fixed}\n{left:?}", entry.code);
        }
    }
    // Most of them have one.
    assert!(
        without.len() * 3 < mosaic_syntax::codes::CODES.len(),
        "{without:?}"
    );
}

/// Writes an example into a folder, loads it, and looks at it while its files are there.
fn loaded<T>(name: &str, example: &str, look: impl FnOnce(crate::package::Loaded) -> T) -> T {
    // Tests that run at the same time each have their own.
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let process = std::process::id();
    let folder = std::env::temp_dir().join(format!("mosaic-codes-{process}-{count}-{name}"));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let files = files(example);
    let single = files.len() == 1 && files[0].0.ends_with(".mos");
    let has_manifest = files.iter().any(|(name, _)| *name == "mosaic.toml");
    for (name, text) in &files {
        let place = folder.join(name);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(place, text).unwrap();
    }
    if !single && !has_manifest {
        fs::write(
            folder.join("mosaic.toml"),
            "name = \"example\"\nversion = \"1.0.0\"\nsource = \".\"\n",
        )
        .unwrap();
    }
    let loader = Loader {
        offline: true,
        save_lock: false,
        cache: folder.join("cache"),
        files: None,
    };
    let result = look(loader.load(&if single {
        folder.join(files[0].0)
    } else {
        folder.clone()
    }));
    fs::remove_dir_all(folder).unwrap();
    result
}

#[test]
fn examples_are_packages() {
    let mut wrong = Vec::new();
    for entry in all() {
        let by_loader = matches!(
            entry.code,
            "asset.outside" | "module.name" | "import.unknown_module"
        ) || entry.code.starts_with("package.");
        for (which, example) in [("wrong", entry.wrong), ("right", entry.right)] {
            let diagnostics = loaded(entry.code, example, |loaded| loaded.diagnostics);
            let found: Vec<&str> = diagnostics.iter().map(|one| one.code).collect();
            let expected = match entry.code {
                code if which == "wrong" && by_loader && code != "import.unknown_module" => {
                    vec![code]
                }
                _ => vec![],
            };
            if found != expected && NOT_SHOWN.iter().all(|(code, _)| *code != entry.code) {
                wrong.push(format!("{}, {which}: {found:?}", entry.code));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
