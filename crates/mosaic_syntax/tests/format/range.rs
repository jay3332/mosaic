//! Formatting the items that a selection touches.

use mosaic_syntax::{format, format_range};

use crate::common::{Random, parse_text, show_diagnostics};
use crate::generate::program;

/// Formats what `[` and `]` in `text` enclose, or what is at `|`, and returns the new text. `None` if nothing changes.
fn changed(text: &str) -> Result<Option<String>, String> {
    let (source, range) = match text.split_once('|') {
        Some((before, after)) => (format!("{before}{after}"), before.len()..before.len()),
        None => {
            let (before, rest) = text.split_once('«').unwrap();
            let (inside, after) = rest.split_once('»').unwrap();
            let start = before.len();
            (
                format!("{before}{inside}{after}"),
                start..start + inside.len(),
            )
        }
    };
    let range = range.start as u32..range.end as u32;
    let edit = format_range(&source, range).map_err(|errors| show_diagnostics(&source, &errors))?;
    Ok(edit.map(|edit| apply(&source, &edit)))
}

fn apply(source: &str, edit: &mosaic_base::Edit) -> String {
    let (start, end) = (edit.span.start as usize, edit.span.end as usize);
    format!("{}{}{}", &source[..start], edit.text, &source[end..])
}

#[track_caller]
fn gives(text: &str, expected: &str) {
    assert_eq!(changed(text).unwrap().as_deref(), Some(expected));
}

#[test]
fn only_the_item_around_the_cursor() {
    gives(
        "const a  = 1\nfunc f(){|a()}\nconst b  = 2\n",
        "const a  = 1\nfunc f() { a() }\nconst b  = 2\n",
    );
}

#[test]
fn all_items_that_a_selection_touches() {
    gives(
        "const a  = 1\nconst b«  = 2\n\n\n\nconst c»  = 3\nconst d  = 4\n",
        "const a  = 1\nconst b = 2\n\nconst c = 3\nconst d  = 4\n",
    );
}

#[test]
fn comments_of_the_item_belong_to_it() {
    gives(
        "const a  = 1  // a\n\n   /// Docs.\n   func f(){|a()}   // after\n// other\nconst b  = 2\n",
        "const a  = 1  // a\n\n/// Docs.\nfunc f() { a() } // after\n// other\nconst b  = 2\n",
    );
}

#[test]
fn on_a_line_with_others() {
    gives(
        "const a  = 1; const |b  = 2; const c  = 3\n",
        "const a  = 1; const b = 2; const c  = 3\n",
    );
}

#[test]
fn imports() {
    gives(
        "«import b\nimport  a.{C,B}\n»import a.{A}\nconst x  = 1\n",
        "import a.{A, B, C}\nimport b\nconst x  = 1\n",
    );
}

/// What comes next on the line stays outside of a comment, and apart.
#[test]
fn imports_that_change_places_on_a_line() {
    gives(
        "«import b // why\nimport a» const x  = 1\n",
        "import a\nimport b // why\n const x  = 1\n",
    );
    gives(
        "«import app.core import app.{Text as Z}»import math.{b}\n",
        "import app.{Text as Z}\nimport app.core\nimport math.{b}\n",
    );
}

#[test]
fn nothing_to_do() {
    assert_eq!(changed("const a = 1\n|\nconst b  = 2\n"), Ok(None));
    assert_eq!(changed("const |a = 1\nconst b  = 2\n"), Ok(None));
    assert_eq!(changed("|"), Ok(None));
    assert_eq!(changed("// only a comment |\n"), Ok(None));
}

#[test]
fn errors_elsewhere_do_not_matter() {
    gives(
        "const = 1\nfunc f(){|a()}\nfunc g() { a( }\n",
        "const = 1\nfunc f() { a() }\nfunc g() { a( }\n",
    );
}

#[test]
fn errors_in_the_item_are_returned() {
    let errors = changed("const a  = 1\nfunc f(){|a( }\n").unwrap_err();
    assert!(errors.contains("syntax."), "{errors}");
    let errors = changed("«const a  = 1\nfunc f(){a( }»\n").unwrap_err();
    assert!(errors.contains("syntax."), "{errors}");
}

/// What is wrong with an item can stand after it.
#[test]
fn errors_behind_the_item_are_returned() {
    for text in [
        "«const a: int = 1\nimport 5\n»",
        "«const a: int = 1\nimport (c)»\n",
        "«const a: int = 1\nimport ..b\n»",
        "«func f() { \u{200b}»",
        "«const a: int = 1\nimport 5\n»const b = 1",
    ] {
        let errors = changed(text).expect_err(text);
        assert!(errors.contains("syntax."), "{text}: {errors}");
    }
    gives("«const a  = 1»\nconst = 2\n", "const a = 1\nconst = 2\n");
}

/// Formatting every item of a program on its own gives the same as formatting all of it, but for the space between
/// them.
#[test]
fn item_by_item() {
    let mut count = 0;
    for seed in 0..400 {
        let text = program(&mut Random::new(seed + 1));
        if !parse_text(&text).is_ok() {
            continue;
        }
        let mut current = text.clone();
        for i in 0..parse_text(&text).module.items.len() {
            let at = parse_text(&current).module.items[i].span.start;
            if let Some(edit) = format_range(&current, at..at).unwrap() {
                current = apply(&current, &edit);
            }
            assert_eq!(format_range(&current, at..at), Ok(None), "{current}");
            count += 1;
        }
        let lines = |text: &str| -> Vec<String> {
            let lines = text.lines().filter(|l| !l.is_empty());
            lines.map(str::to_owned).collect()
        };
        assert_eq!(lines(&current), lines(&format(&text).unwrap()), "{text}");
    }
    assert!(count > 500, "only {count} items");
}
