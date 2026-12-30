//! That every name of the library is where the table says, and only there.

use std::collections::BTreeSet;

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus};
use mosaic_syntax::ast::{ItemKind, Template, ThemeEntry, TypeKind};

use super::{
    BEHIND_WORDS, ELSEWHERE, EVERYTHING, FORMER, Home, INSIDE, MODULES, OTHER_WORDS, PRELUDE,
    RENAMED, Reach, WORDS_IN, home_of, homes, module_called, name_in, name_of, reach,
};
use crate::{Project, check};

/// Names that the checker makes, and no file declares.
const MADE: [&str; 39] = [
    "TextPart",
    "bool",
    "char",
    "string",
    "int",
    "int8",
    "int16",
    "int64",
    "uint8",
    "uint16",
    "uint32",
    "uint64",
    "float",
    "float32",
    "void",
    "never",
    "px",
    "fr",
    "deg",
    "Color",
    "Duration",
    "Ratio",
    "ByteSize",
    "List",
    "Map",
    "Set",
    "View",
    "Equatable",
    "Hashable",
    "Codable",
    "Comparable",
    "Describable",
    "Words",
    "ViewFacts",
    "Component",
    "Order",
    "image",
    "asset",
    "Load",
];

/// What the files of the library export: their paths as modules, each with the name and kind of an item.
fn exports(project: &Project) -> Vec<(String, &'static str, &ItemKind)> {
    let files = project.files().filter(|file| !project.has_icons(*file));
    let items = files.flat_map(|file| {
        let path = project.module_path(file);
        let items = project.parsed(file).module.items.iter();
        let items = items.filter(|item| item.exported);
        items.filter_map(move |item| Some((path.clone(), name_of(item)?, &item.kind)))
    });
    items.collect()
}

/// A program that knows only the small prelude.
fn strict(text: &str) -> Project {
    let mut project = Project::single("main.mos", text);
    project.use_small_prelude();
    project
}

/// Whether a template is for every view.
fn is_for_any(template: &Template) -> bool {
    match &template.target.kind {
        TypeKind::Named(path, _) => path.parts.len() == 1 && path.parts[0].name == "View",
        _ => false,
    }
}

fn errors(project: &Project) -> Vec<Diagnostic> {
    let mut found = check(project).diagnostics;
    found.retain(|one| one.is_error() && !project.is_std(one.span.file));
    found
}

/// All of them once more, so that nobody adds a name in passing. A new one has to pass the rule that stands at [`PRELUDE`].
#[test]
fn what_is_known_without_an_import() {
    let known =
        "bool char string int int8 int16 int64 uint8 uint16 uint32 uint64 float float32 void never
        px fr deg Color Duration Ratio ByteSize List Map Set View TextPart
        Equatable Hashable Codable Comparable Order Describable Result Load image asset
        min max run panic print
        Row Column Box Grid Flow Scroll Spacer Text Span TextInput Image Icon Layer Router
        Border Font Transition";
    let sorted = |names: Vec<&'static str>| BTreeSet::from_iter(names);
    let known: Vec<&str> = known.split_whitespace().collect();
    assert_eq!(known.len(), 59);
    assert_eq!(sorted(PRELUDE.to_vec()), sorted(known));
    let behind = "clock random http storage files notifications share clipboard router window focus system log locale";
    let behind: Vec<&str> = behind.split(' ').collect();
    assert_eq!(behind.len(), 14);
    assert_eq!(sorted(BEHIND_WORDS.to_vec()), sorted(behind));
}

/// Neither two tables nor two modules say where something is.
#[test]
fn every_export_has_one_home() {
    let project = Project::new();
    let mut wrong = Vec::new();
    for (file, name, _) in exports(&project) {
        let is_inside = reach(&file) == Reach::Inside || INSIDE.contains(&name);
        let tables = [
            is_inside,
            PRELUDE.contains(&name),
            BEHIND_WORDS.contains(&name) && WORDS_IN.contains(&&*file),
            (ELSEWHERE.iter()).any(|(of, other, _)| (*of, *other) == (&*file, name)),
        ];
        let tables = tables.iter().filter(|is| **is).count();
        let modules = MODULES
            .iter()
            .filter(|module| module.files.contains(&&*file));
        let count = match tables {
            0 => modules.count(),
            _ => tables,
        };
        if count != 1 || home_of(&file, name).is_none() != is_inside {
            wrong.push(format!("{file}.{name}: {count}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
    let named: BTreeSet<&str> = ELSEWHERE.iter().map(|(_, name, _)| *name).collect();
    assert_eq!(named.len(), ELSEWHERE.len(), "a name stands twice");
}

#[test]
fn the_tables_name_what_there_is() {
    let project = Project::new();
    let exports = exports(&project);
    let is_there = |name: &str| {
        MADE.contains(&name) || exports.iter().any(|(_, exported, _)| *exported == name)
    };
    let elsewhere = ELSEWHERE.iter().map(|(_, name, _)| *name);
    let names = PRELUDE.into_iter().chain(BEHIND_WORDS).chain(elsewhere);
    let lost: Vec<&str> = names.filter(|name| !is_there(name)).collect();
    assert!(lost.is_empty(), "{lost:?}");
    let all: BTreeSet<&str> = PRELUDE.into_iter().chain(BEHIND_WORDS).collect();
    assert_eq!(
        all.len(),
        PRELUDE.len() + BEHIND_WORDS.len(),
        "a name stands twice"
    );
    for (file, name, _) in ELSEWHERE {
        let is_here = |(of, exported, _): &(String, &str, _)| (&**of, *exported) == (file, name);
        let is_made = file.is_empty() && MADE.contains(&name);
        assert!(is_made || exports.iter().any(is_here), "{file}.{name}");
    }
    let elsewhere = ELSEWHERE.iter().map(|(.., module)| module);
    let others = OTHER_WORDS.iter().chain(&FORMER).map(|(_, module)| module);
    for module in elsewhere.chain(others) {
        assert!(
            module_called(module).is_some(),
            "there is no module `{module}`"
        );
    }
    for (other, _) in OTHER_WORDS {
        assert!(
            module_called(other).is_none(),
            "`{other}` is a module itself"
        );
    }
    for (module, before, now) in RENAMED {
        assert!(is_there(before), "{before}");
        assert_eq!(homes(now), [Home::Module(module)], "{now}");
        assert!(!homes(before).contains(&Home::Module(module)), "{before}");
    }
    for name in INSIDE {
        assert!(is_there(name) && homes(name).is_empty(), "{name}");
    }
}

#[test]
fn no_type_has_two_modules() {
    let project = Project::new();
    for (_, name, kind) in exports(&project) {
        let is_func = matches!(kind, ItemKind::Func(_) | ItemKind::Template(_));
        let mut homes = homes(name);
        // `files` is a service, and a function of `std.markdown`.
        homes.retain(|home| *home != Home::Behind);
        assert!(is_func || homes.len() <= 1, "{name}: {homes:?}");
    }
}

#[test]
fn known_names_mean_one_thing() {
    let project = Project::new();
    let mut taken: BTreeSet<&str> = crate::body::FACTS.into_iter().chain(["window"]).collect();
    for (_, name, kind) in exports(&project) {
        match kind {
            ItemKind::Service(_) | ItemKind::Context(_) => {
                taken.insert(name);
            }
            ItemKind::Theme(theme) => {
                taken.extend(theme.entries.iter().filter_map(|entry| match entry {
                    ThemeEntry::Group(group, _) => Some(group.name.as_str()),
                    _ => None,
                }));
            }
            _ => {}
        }
    }
    let both: Vec<&str> = PRELUDE
        .into_iter()
        .filter(|name| taken.contains(name))
        .collect();
    assert!(both.is_empty(), "{both:?}");
}

#[test]
fn every_module_can_be_imported() {
    let lines = MODULES
        .iter()
        .map(|module| format!("import {}", module.path()));
    let text = lines.collect::<Vec<_>>().join("\n");
    let found = errors(&strict(&text));
    assert!(found.is_empty(), "{found:?}");
}

/// Both files call theirs `File`.
#[test]
fn the_files_of_two_modules() {
    let text = "import std.files.{File}
import std.markdown.{Document}

func place(file: File) -> string = file.path

func title(post: Document<string>) -> string = post.title

func made() -> File = File(\"notes/a.txt\", \"a.txt\")
";
    for project in [strict(text), Project::single("main.mos", text)] {
        let found = errors(&project);
        assert!(found.is_empty(), "{found:?}");
    }
    assert_eq!(homes("File"), [Home::Module("files")]);
}

/// Code that needs a name, by what it stands for.
fn using(name: &str, kind: Option<&ItemKind>) -> String {
    match kind {
        // It is declared as a component, and stands for the type of all things in space.
        Some(ItemKind::Component(_)) if name == "ScenePart" => {
            format!("func takes_{name}(it: {name}) {{}}")
        }
        Some(
            ItemKind::Component(_)
            | ItemKind::Layout(_)
            | ItemKind::Draw(_)
            | ItemKind::Platform(_),
        ) => {
            format!("component Shows{name} {{ {name}() }}")
        }
        Some(ItemKind::Template(_) | ItemKind::Gesture(_)) => {
            format!("component Uses{name} {{ Box(use {name}) }}")
        }
        Some(ItemKind::Service(service)) if service.implements.is_some() => {
            format!("func makes_{name}() {{ let it = {name}() }}")
        }
        Some(ItemKind::Service(_) | ItemKind::Context(_)) => {
            format!("component Asks_{name} {{\n  consume {name}\n  Box()\n}}")
        }
        Some(ItemKind::Theme(_)) => format!("theme My{name}: {name} {{}}"),
        Some(ItemKind::Trait(_)) => format!("func has_{name}<T: {name}>(it: T) {{}}"),
        Some(ItemKind::Func(_) | ItemKind::Kernel(_)) => {
            format!("func calls_{name}() {{ let it = {name}() }}")
        }
        Some(ItemKind::Const(_)) => format!("func reads_{name}() {{ let it = {name} }}"),
        _ => format!("func takes_{name}(it: {name}) {{}}"),
    }
}

/// Each name that has to be imported is found, and is there after its fix.
#[test]
fn every_name_gets_its_import() {
    let library = Project::new();
    let exports = exports(&library);
    for module in MODULES.iter().filter(|module| module.name != EVERYTHING) {
        let kind = |name: &str| {
            let mut exports = exports.iter();
            let found = exports.find(|(_, of, _)| name_in(module.name, of) == name);
            found.map(|(_, _, kind)| *kind)
        };
        // Templates of a component come with it.
        let comes_along = |name: &str| match kind(name) {
            Some(ItemKind::Template(template)) => !is_for_any(template),
            _ => false,
        };
        let names = module.names().filter(|name| homes(name).len() == 1);
        let names: Vec<&str> = names.filter(|name| !comes_along(name)).collect();
        let lines = names.iter().map(|name| using(name, kind(name)));
        let text = lines.collect::<Vec<_>>().join("\n");
        let found = errors(&strict(&text));
        let mut edits: Vec<Edit> = Vec::new();
        for name in &names {
            let named = |one: &&Diagnostic| {
                &text[one.span.start as usize..one.span.end as usize] == *name
                    && matches!(one.code, "name.unknown" | "template.unknown")
            };
            let error = found.iter().find(named);
            let error = error.unwrap_or_else(|| panic!("nothing is said about `{name}`"));
            let fix = error
                .fixes
                .iter()
                .find(|fix| fix.status == FixStatus::Certain);
            let fix = fix.unwrap_or_else(|| panic!("`{name}` has no certain fix: {error:?}"));
            edits.extend(fix.edits.iter().cloned());
        }
        let mut fixed = text;
        for edit in edits {
            assert_eq!(edit.span.start, edit.span.end, "{edit:?}");
            fixed.insert_str(edit.span.start as usize, &edit.text);
        }
        let mut left = errors(&strict(&fixed));
        left.retain(|one| {
            [
                "name.unknown",
                "template.unknown",
                "import.unknown_item",
                "syntax.import",
            ]
            .contains(&one.code)
        });
        assert!(left.is_empty(), "{}: {left:#?}", module.name);
    }
}
