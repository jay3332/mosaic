//! What components become: `tests/lowered.txt` has programs, each with its component `Page` after `=>`, as `print` shows it,
//! and with the copies of components that templates have asked for.
//! `UPDATE=1` writes what is found into the file, for everybody to read.

mod common;

use std::path::Path;

use common::{check_all, project, sound};
use mosaic_ir::{CompId, print};

/// Without the numbers of functions, which change with every other function, and with those of templates from 1 on.
fn without_numbers(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('#') {
        let (before, after) = rest.split_at(at);
        out.push_str(before);
        let digits = after[1..].bytes().take_while(u8::is_ascii_digit).count();
        // Colors have a `#` too, but not after a name.
        let is_number = digits > 0 && before.ends_with(|c: char| c.is_alphanumeric() || c == '_');
        let skip = if is_number { digits + 1 } else { 1 };
        out.push_str(if is_number { "" } else { "#" });
        rest = &after[skip..];
    }
    templates_from_one(&(out + rest))
}

/// `use.96` is the template that has that place among those of the program and the library.
fn templates_from_one(text: &str) -> String {
    let mut parts = text.split("use.");
    let mut out = parts.next().unwrap_or("").to_string();
    let mut known: Vec<&str> = Vec::new();
    for part in parts {
        let digits = part.bytes().take_while(u8::is_ascii_digit).count();
        let (number, after) = part.split_at(digits);
        out.push_str("use.");
        if digits > 0 {
            let place = known.iter().position(|n| *n == number);
            let place = place.unwrap_or_else(|| {
                known.push(number);
                known.len() - 1
            });
            out.push_str(&(place + 1).to_string());
        }
        out.push_str(after);
    }
    out
}

/// Styles counted from 0 in the order in which a text names them. Their numbers change with every other style.
fn count_styles(text: &str) -> String {
    let mut parts = text.split("use.");
    let mut out = parts.next().unwrap_or_default().to_owned();
    let mut seen: Vec<&str> = Vec::new();
    for part in parts {
        let end = part.find(|c: char| !c.is_ascii_digit());
        let (number, rest) = part.split_at(end.unwrap_or(part.len()));
        let at = seen.iter().position(|n| *n == number).unwrap_or_else(|| {
            seen.push(number);
            seen.len() - 1
        });
        out.push_str(&format!("use.{at}{rest}"));
    }
    out
}

/// The component `Page` of a program, and copies.
fn page(source: &str) -> String {
    let project = project(source);
    let checked = check_all(&project);
    if !checked.diagnostics.is_empty() {
        let shown = checked.diagnostics.iter();
        let shown = shown.map(|d| mosaic_base::render::text(project.sources(), d, false));
        panic!("{}", shown.collect::<String>());
    }
    let comps = &checked.program.comps;
    // The library has one too.
    let page = comps
        .iter()
        .position(|c| c.name == "Page" && !project.is_std(c.span.file));
    let page = CompId(page.expect("a component `Page`") as u32);
    let mut shown = without_numbers(&print::component(&checked.program, page));
    for (id, comp) in comps.iter_enumerated() {
        if comp.path.as_str().contains('+') {
            shown.push_str(&without_numbers(&print::component(&checked.program, id)));
        }
    }
    let problems = sound(checked.program);
    assert!(problems.is_empty(), "{problems:#?}\nin {source}");
    count_styles(&shown)
}

#[test]
fn components_become_what_the_ir_says() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lowered.txt");
    let text = std::fs::read_to_string(&path).expect("the cases");
    let mut found = String::new();
    let mut parts = text.split("\n## ");
    found.push_str(parts.next().unwrap().trim_end());
    found.push('\n');
    for part in parts {
        let source = part.split("\n=>\n").next().unwrap().trim_end();
        let (_, source_text) = source.split_once('\n').expect("a program");
        let page = page(source_text);
        found.push_str(&format!("\n## {source}\n=>\n{}\n", page.trim_end()));
    }
    if std::env::var_os("UPDATE").is_some() {
        std::fs::write(&path, &found).expect("the file can be written");
        return;
    }
    for (found, wanted) in found.split("\n## ").zip(text.split("\n## ")) {
        assert_eq!(found.trim_end(), wanted.trim_end(), "\nfound:\n{found}");
    }
}
