use mosaic_base::json::Json;

use super::*;
use crate::answer::{Answer, Exit};
use crate::style::Style;
use crate::testing::TestFolder;

fn text(library: &Library, question: &str) -> String {
    library.answer(question).unwrap().text(Style::default())
}

/// The names of what a question finds.
fn names(library: &Library, question: &str) -> Vec<String> {
    let docs = library.answer(question).unwrap();
    docs.topics()
        .iter()
        .map(|topic| library.name(*topic))
        .collect()
}

#[test]
fn everything_with_other_words_exists() {
    assert!(
        words::WORDS.is_sorted(),
        "`WORDS` is searched by halves, so it has to be sorted"
    );
    let project = Project::new();
    let library = Library::new(&project);
    for (name, _) in words::WORDS {
        assert!(
            !library.named(name).is_empty(),
            "the standard library has no `{name}` any more, so take it out of `src/docs/words.rs`"
        );
    }
}

/// What people ask, in the words of other toolkits and in plain ones. The answer has to be among the first three.
#[test]
fn questions_find_what_they_mean() {
    let project = Project::new();
    let library = Library::new(&project);
    let mut wrong = Vec::new();
    for (question, expected) in [
        ("modal", "Dialog"),
        ("popup window", "Dialog"),
        ("confirm delete", "Dialog"),
        ("dropdown", "Select"),
        ("dropdown menu", "Menu"),
        ("pick a date", "DateField"),
        ("date picker", "DateField"),
        ("toggle", "Switch"),
        ("text input", "TextField"),
        ("multiline text", "TextArea"),
        ("loading spinner", "Spinner"),
        ("snackbar", "toasts"),
        ("autocomplete", "Combobox"),
        ("hstack", "Row"),
        ("vertical stack", "Column"),
        ("accordion", "Disclosure"),
        ("line chart", "Chart"),
        ("pie chart", "Donut"),
        ("sort a list", "List.sorted"),
        ("wait a second", "clock.sleep"),
        ("read a file", "files.read"),
        ("fetch", "http"),
        ("copy to the clipboard", "clipboard"),
        ("parse json", "json.decode"),
        ("random number", "random"),
        ("upload", "DropZone"),
        ("drawer", "Sheet"),
        ("wizard", "Steps"),
        ("resizable panels", "SplitPane"),
        ("file tree", "Tree"),
        ("keyboard shortcut", "Keys"),
        ("infinite scroll lazy", "Column"),
        ("accent color", "color.accent"),
        ("relative time", "ago"),
        ("save settings", "storage"),
        ("buttn", "Button"),
        ("star rating", "Rating"),
        ("quick open", "CommandPalette"),
        ("progress bar", "Progress"),
        ("error message", "ErrorNote"),
        ("fade in", "Transition.fade"),
        ("bouncy animation", "spring"),
    ] {
        let found = names(&library, question);
        if !found.iter().take(3).any(|name| name == expected) {
            wrong.push(format!(
                "{question:?} should find {expected}, but finds {found:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_component_has_everything_about_it() {
    let project = Project::new();
    let library = Library::new(&project);
    let page = text(&library, "Button");
    assert!(page.starts_with("component Button\n"), "{page}");
    for part in [
        "busy: bool = false",
        "Shows a spinner and ignores presses.",
        "on click()",
        "use Primary",
        "The main action of a screen.",
        "mosaic docs View",
        "examples/",
        "  Button(",
    ] {
        assert!(page.contains(part), "{part:?} is missing in\n{page}");
    }
    // However the name is written.
    assert_eq!(text(&library, "button"), page);
    assert_eq!(text(&library, "text field"), text(&library, "TextField"));
}

#[test]
fn a_type_has_all_its_functions() {
    let project = Project::new();
    let library = Library::new(&project);
    let page = text(&library, "List");
    for part in [
        "func sorted() -> List<T>",
        "extend<T: Comparable> List<T>",
        "computed count: int",
        "func map<U>(",
        // Of lists of strings.
        "func join(",
    ] {
        assert!(page.contains(part), "{part:?} is missing in\n{page}");
    }
    let page = text(&library, "List.sorted");
    assert!(
        page.contains("func sorted() -> List<T> in extend<T: Comparable> List<T>"),
        "{page}"
    );
    // One example is enough for both.
    assert_eq!(page.matches("examples/").count(), 1, "{page}");
}

#[test]
fn services_are_shown_at_work() {
    let project = Project::new();
    let library = Library::new(&project);
    let example = library.example(library.named("clock")[0]).unwrap();
    assert!(example.text.contains("clock."), "{example:?}");
}

#[test]
fn tokens_with_their_values() {
    let project = Project::new();
    let library = Library::new(&project);
    let page = text(&library, "tokens");
    assert!(page.contains("look.hue: float = 260.0"), "{page}");
    assert!(page.contains("color.accent: Color"), "{page}");
    let page = text(&library, "color.accent");
    assert!(
        page.contains("The main action, and what is switched on."),
        "{page}"
    );
    assert!(page.contains("Base: if look.dark {"), "{page}");
}

#[test]
fn every_component_can_be_shown() {
    let project = Project::new();
    let library = Library::new(&project);
    let mut without_example = Vec::new();
    for (i, page) in library.pages.iter().enumerate() {
        let topic = Topic::Page(i);
        let text = text(&library, &page.name);
        assert!(
            text.contains(&page.name) && !text.contains("(abi)") && !text.contains(" abi\n"),
            "{text}"
        );
        if page.declarations[0].kind == Kind::Component && page.name != "View" {
            match library.example(topic) {
                Some(example) => assert!(example.text.contains(&page.name), "{example:?}"),
                None => without_example.push(page.name.as_str()),
            }
        }
    }
    assert!(examples::programs().count() > 10);
    assert!(
        without_example.is_empty(),
        "no example program uses {without_example:?}. Show them in `src/docs/gallery.mos`"
    );
}

/// What is shown as an example has to work.
#[test]
fn the_gallery_is_right() {
    let text = examples::GALLERY;
    assert_eq!(crate::format::format_text(text).as_deref(), Ok(text));
    let project = Project::single("gallery.mos", text);
    let problems = mosaic_check::check(&project).diagnostics;
    assert!(problems.is_empty(), "{problems:#?}");
    let library = Library::new(&project);
    let titles = text
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("// "));
    for name in titles.flat_map(|names| names.split(", ")) {
        let topic = library.named(name)[0];
        let example = library.example(topic).unwrap();
        assert_eq!(example.place, None, "{name}");
        assert!(
            example.text.lines().count() <= 14 && !example.text.starts_with(' '),
            "{example:?}"
        );
    }
}

#[test]
fn an_overview_of_everything() {
    let project = Project::new();
    let library = Library::new(&project);
    let page = text(&library, "");
    for name in ["Button", "clock", "List", "gradient", "json.decode"] {
        assert!(page.contains(name), "{name} is missing in\n{page}");
    }
    assert!(!page.contains("arrow_down"), "{page}");
}

#[test]
fn a_package_comes_before_the_library() {
    let folder = TestFolder::new(&[
        (
            "mosaic.toml",
            "name = \"small\"\nversion = \"1.0.0\"\n[dependencies]\nother = { path = \"other\" }\n",
        ),
        (
            "other/mosaic.toml",
            "name = \"other\"\nversion = \"0.1.0\"\n",
        ),
        (
            "other/src/x.mos",
            "/// Shown for a whale.\nexport component Whale {}\ncomponent Hidden {}\n",
        ),
        (
            "src/main.mos",
            "/// Our own button.\ncomponent Button { property size_of_whale: int = 1 }\n\ncomponent Main { Button(size_of_whale: 3) }\n",
        ),
    ]);
    let workspace = Workspace::open(folder.path()).unwrap();
    let library = Library::of(&workspace);
    let page = text(&library, "Button");
    assert!(
        page.starts_with("component Button in small\nOur own button.\n"),
        "{page}"
    );
    assert!(page.contains("Does something when pressed."), "{page}");
    assert_eq!(names(&library, "whale")[0], "Whale");
    assert_eq!(names(&library, "size of a whale")[0], "Button");
    assert!(library.named("Hidden").is_empty());

    let json = library.answer("Whale").unwrap().json();
    let get = |path: &str| json.at(path).and_then(Json::as_str);
    assert_eq!(get("shown.0.package"), Some("other"));
    assert_eq!(
        get("shown.0.declarations.0.docs"),
        Some("Shown for a whale.")
    );
}

#[test]
fn nothing_is_an_answer_that_helps() {
    let project = Project::new();
    let library = Library::new(&project);
    let failure = library.answer("qqqqqqqq").unwrap_err();
    assert_eq!(failure.exit, Exit::Usage);
    assert_eq!(failure.hints.len(), 1);
}
