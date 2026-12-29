//! `mosaic fix` makes every certain fix without anybody looking. So a fix is only certain if whoever wrote the line would
//! make it without thinking.
//!
//! Here, each certain fix of the programs in `cases` is made by itself, and what comes out is looked at:
//!
//! - Its message is gone, and there is no new error.
//! - After a warning, the program does what it did before: its code is the same. Only a translation comes back that was lost when a value
//!   in its text got another name.
//! - It adds no unit and converts no number. Only a share such as `0.5` may become `50%`, which is the same.
//! - Its kind is listed in `certain.txt`. `UPDATE=1 cargo test -p mosaic_check --test certain` writes the list anew. Before
//!   a line is added, ask whether the fix takes away something that has a meaning, makes something public that was hidden,
//!   chooses a name because it sounds like one of another library, or one of two that could be meant.

mod common;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{check_all, check_used, project};
use mosaic_base::{Diagnostic, Edit, Fix, FixStatus};
use mosaic_check::{Project, codes};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{Program, print};

const HEAD: &str = "\
Every kind of certain fix that a program in `cases` gets, by the code of its message. What `mosaic fix` does with it, it does
without anybody looking. `certain.rs` says what to ask before a line is added.

";

fn tests() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests")
}

/// The programs in `cases`, with the names of their files and titles.
fn programs() -> Vec<(String, String)> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(tests().join("cases")).unwrap() {
        let path = entry.unwrap().path();
        let file = path.file_stem().unwrap().to_str().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        for case in text.split("\n## ").skip(1) {
            let (title, lines) = case.split_once('\n').unwrap();
            let code = lines.lines().filter(|line| !line.starts_with(">>"));
            let code: Vec<&str> = code.collect();
            let code = format!("{}\n", code.join("\n").trim_end());
            all.push((format!("{file}, {title}"), code));
        }
    }
    all.sort();
    all
}

fn old<'a>(project: &'a Project, edit: &Edit) -> &'a str {
    let text = &project.sources().file(edit.span.file).text;
    &text[edit.span.start as usize..edit.span.end as usize]
}

/// A program of one or several files after a fix.
fn fixed(project: &Project, code: &str, fix: &Fix) -> String {
    let files = codes::files(code);
    let one = files.len() == 1;
    let mut new = String::new();
    for (path, text) in files {
        let mut text = text.to_owned();
        let path_of = |e: &Edit| &project.sources().file(e.span.file).path;
        let edits = fix.edits.iter().filter(|e| path_of(e).ends_with(path));
        let mut edits: Vec<&Edit> = edits.collect();
        edits.sort_by_key(|e| std::cmp::Reverse((e.span.start, e.span.end)));
        for edit in edits {
            text.replace_range(edit.span.start as usize..edit.span.end as usize, &edit.text);
        }
        if !one {
            let _ = writeln!(new, "// file: {path}");
        }
        new.push_str(&text);
    }
    new
}

/// What a program does. `unused` is a name that the fix has taken away.
fn meaning(program: Program, unused: &str) -> String {
    let options = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    let program = mono_with(program, &options).expect("there are no errors");
    let text = print::program(&opt(program, &OptOptions::default()));
    // Nothing depends on what a component consumes and never reads.
    let lines = text.lines().filter(|l| !l.starts_with("  consumes "));
    let mut out = String::new();
    for line in lines {
        let words = line.split_inclusive(|c: char| !c.is_alphanumeric() && c != '_');
        for word in words {
            let bare = word.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '_');
            match bare {
                "" => out.push_str(word),
                _ if bare == unused => out.push_str(&word.replacen(bare, "_", 1)),
                _ => out.push_str(word),
            }
        }
        out.push('\n');
    }
    // An unnamed parameter is written with its number.
    let mut parts = out.split('%');
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        text.push('_');
        text.push_str(part.trim_start_matches(|c: char| c.is_ascii_digit()));
    }
    text
}

/// Whether a fix writes a unit or a conversion that wasn't there.
fn converts(project: &Project, fix: &Fix) -> bool {
    let before: String = fix.edits.iter().map(|e| old(project, e)).collect();
    fix.edits.iter().any(|edit| {
        let new = &edit.text;
        let conversions = ["px(", "fr(", "deg(", "float(", "float32(", "int(", "int64("];
        let mut calls = conversions
            .iter()
            .chain(&[".to_float", ".to_int", ".round()"]);
        let units = [
            "px", "fr", "deg", "ms", "s", "min", "h", "%", "x", "b", "kb", "mb", "gb",
        ];
        let words = new.split(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '%' | '.'));
        let mut words = words.filter(|word| {
            let unit = word.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
            // In `.min()` and `.x`, the letters are a name, and in `b: `, which goes in front of an argument.
            let number = &word[..word.len() - unit.len()];
            let is_after_number =
                number.is_empty() && old(project, edit).is_empty() && !new.ends_with(": ");
            let share = number.parse::<f64>().ok().filter(|_| unit == "%");
            let is_same = share.is_some_and(|s| old(project, edit).parse() == Ok(s / 100.0));
            let has_number = is_after_number || number.contains(|c: char| c.is_ascii_digit());
            has_number && !is_same && units.contains(&unit)
        });
        // What stands in place of `int.from(ms)` converts as that does.
        let has_from = before.contains(".from(");
        calls.any(|call| new.contains(call) && !before.contains(call) && !has_from)
            || words.any(|word| !before.contains(word))
    })
}

/// The same for every name: `use `…``.
fn kind(diagnostic: &Diagnostic, fix: &Fix) -> String {
    let mut title = String::new();
    for (i, part) in fix.title.split('`').enumerate() {
        title.push_str(if i % 2 == 0 { part } else { "`…`" });
    }
    format!("{}: {title}", diagnostic.code)
}

/// Makes the certain fixes of a program, each by itself. Adds their kinds to `kinds`, and what is wrong to `wrong`.
fn look(name: &str, code: &str, kinds: &mut Vec<String>, wrong: &mut Vec<String>) {
    let found = project(code);
    let checked = check_all(&found);
    let is_right = !checked.diagnostics.iter().any(Diagnostic::is_error);
    let count = |all: &[Diagnostic], code: &str| all.iter().filter(|d| d.code == code).count();
    for diagnostic in &checked.diagnostics {
        let certain = diagnostic.fixes.iter();
        let certain: Vec<&Fix> = certain
            .filter(|fix| fix.status == FixStatus::Certain)
            .collect();
        if certain.len() > 1 {
            wrong.push(format!("{name}: {} has two certain fixes", diagnostic.code));
        }
        for fix in certain {
            kinds.push(kind(diagnostic, fix));
            let new = fixed(&found, code, fix);
            let mut problem = |what: String| {
                let (code, title) = (diagnostic.code, &fix.title);
                wrong.push(format!("{name}: {code}, {title}: {what} in\n{new}"));
            };
            if new.contains('…') && !code.contains('…') {
                problem("something is left to fill in".into());
                continue;
            }
            if converts(&found, fix) {
                problem("a unit or a conversion is new".into());
            }
            let fixed = project(&new);
            let after = check_used(&fixed);
            // What only an unused thing has used is unused without it, which is another message with the same code.
            // And a function that nobody knows says nothing about the ones in its arguments.
            let is_about_one =
                diagnostic.code.ends_with(".unused") || diagnostic.code == "type.unknown_member";
            let again = |all: &[Diagnostic]| {
                let same = |d: &&Diagnostic| !is_about_one || d.message == diagnostic.message;
                let all = all.iter().filter(|d| d.code == diagnostic.code);
                all.filter(same).count()
            };
            if again(&after) >= again(&checked.diagnostics) {
                problem("the message comes again".into());
            }
            for error in after.iter().filter(|d| d.is_error()) {
                if count(&after, error.code) > count(&checked.diagnostics, error.code) {
                    problem(format!("now, {}: {}", error.code, error.message));
                }
            }
            // Behind a route in a `for`, a constant has the values of all names, also of those that nothing uses.
            let keeps_all = diagnostic.code == "name.unused" && code.contains("{ route ");
            if is_right
                && !keeps_all
                && diagnostic.code != "language.unused"
                && !after.iter().any(Diagnostic::is_error)
            {
                let unused = match diagnostic.code {
                    "name.unused" => old(&found, &fix.edits[0]),
                    _ => "",
                };
                let before = check_all(&project(code)).program;
                let after = check_all(&fixed).program;
                if meaning(before, unused) != meaning(after, unused) {
                    problem("the program does something else".into());
                }
            }
        }
    }
}

#[test]
fn certain_fixes_are_what_was_meant() {
    let programs = programs();
    let next = AtomicUsize::new(0);
    let found = Mutex::new((Vec::new(), Vec::new()));
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let (mut kinds, mut wrong) = (Vec::new(), Vec::new());
                while let Some((name, code)) = programs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    look(name, code, &mut kinds, &mut wrong);
                }
                let mut found = found.lock().unwrap();
                found.0.append(&mut kinds);
                found.1.append(&mut wrong);
            });
        }
    });
    let (kinds, mut wrong) = found.into_inner().unwrap();
    wrong.sort();
    let kinds: BTreeSet<String> = kinds.into_iter().collect();
    let list: Vec<&str> = kinds.iter().map(String::as_str).collect();
    let list = format!("{HEAD}{}\n", list.join("\n"));
    let path = tests().join("certain.txt");
    if std::env::var_os("UPDATE").is_some() {
        std::fs::write(&path, &list).unwrap();
    }
    let known = std::fs::read_to_string(&path).unwrap_or_default();
    let (known, list): (BTreeSet<&str>, BTreeSet<&str>) =
        (known.lines().collect(), list.lines().collect());
    let new = list.difference(&known).map(|line| format!("new: {line}"));
    wrong.extend(new);
    let gone = known.difference(&list).map(|line| format!("gone: {line}"));
    wrong.extend(gone);
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
