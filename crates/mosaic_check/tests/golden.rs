//! Programs and exactly what the checker says about them.
//!
//! Every file in `cases` has many programs. Each starts with `## name`, and ends with the diagnostics, marked with `>>`.
//! A program without any must be right, and then its code is validated, made concrete and optimized too.
//! `UPDATE=1 cargo test -p mosaic_check --test golden` writes the diagnostics anew. Read them all before keeping them.
//! `CASES=views,state` takes only files with these names, and `CASES_IN=folder` those of another folder.
//!
//! In a file that begins with the line `# small prelude`, programs know only the small prelude, as with `MOSAIC_PRELUDE=small`.

mod common;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{apply, check_all, check_used, same_with_less, sound};
use mosaic_base::{Diagnostic, FixStatus};
use mosaic_check::Project;

/// One program of a file.
struct Case {
    name: String,
    has_small_prelude: bool,
    code: String,
    expected: String,
}

impl Case {
    fn project(&self, code: &str) -> Project {
        let mut project = common::project(code);
        if self.has_small_prelude {
            project.use_small_prelude();
        }
        project
    }
}

fn cases(text: &str) -> Vec<Case> {
    let has_small_prelude = text.lines().next() == Some("# small prelude");
    let mut cases: Vec<Case> = Vec::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("## ") {
            cases.push(Case {
                name: name.to_owned(),
                has_small_prelude,
                code: String::new(),
                expected: String::new(),
            });
            continue;
        }
        let Some(case) = cases.last_mut() else {
            continue;
        };
        let into = if line.starts_with(">>") {
            &mut case.expected
        } else {
            &mut case.code
        };
        into.push_str(line);
        into.push('\n');
    }
    for case in &mut cases {
        case.code = format!("{}\n", case.code.trim_end());
    }
    cases
}

/// Diagnostics as they stand in the files.
fn shown(project: &Project, diagnostics: &[Diagnostic]) -> String {
    let sources = project.sources();
    let mut out = String::new();
    let place = |span: mosaic_base::Span| {
        let file = sources.file(span.file);
        let before = &file.text[..span.start as usize];
        let line = before.matches('\n').count() + 1;
        let column = before.len() - before.rfind('\n').map_or(0, |i| i + 1) + 1;
        let text = &file.text[span.start as usize..span.end as usize];
        let text = match text.split_once('\n') {
            Some((first, _)) => format!("{first}…"),
            None => text.to_owned(),
        };
        let path = file.path.rsplit('/').next().unwrap_or("");
        if project.is_std(span.file) {
            // Its lines move with every change of the library.
            return format!("{path} `{text}`");
        }
        let path = if path == "main.mos" {
            String::new()
        } else {
            format!("{path}:")
        };
        format!("{path}{line}:{column} `{text}`")
    };
    for d in diagnostics {
        let kind = if d.is_error() { "" } else { "warning " };
        let _ = writeln!(out, ">> {kind}{} {}: {}", d.code, place(d.span), d.message);
        for label in &d.labels {
            let _ = writeln!(out, ">>   {}: {}", place(label.span), label.message);
        }
        for note in &d.notes {
            let _ = writeln!(out, ">>   note: {note}");
        }
        for fix in &d.fixes {
            let status = match fix.status {
                FixStatus::Proved => "proved",
                FixStatus::Certain => "certain",
                FixStatus::Likely => "likely",
            };
            let edits: Vec<String> = fix
                .edits
                .iter()
                .map(|e| format!("{} -> `{}`", place(e.span), e.text.replace('\n', "\\n")))
                .collect();
            let _ = writeln!(
                out,
                ">>   fix ({status}): {}: {}",
                fix.title,
                edits.join(", ")
            );
        }
    }
    out
}

/// What is wrong with a case: another result than the expected one, or a fix that doesn't help.
fn run(case: &Case) -> (String, Vec<String>) {
    let project = case.project(&case.code);
    let checked = check_all(&project);
    let found = shown(&project, &checked.diagnostics);
    let mut problems = Vec::new();
    problems.extend(same_with_less(&project, &checked).err());
    fixes_help(&project, case, &checked.diagnostics, &mut problems);
    if !checked.diagnostics.iter().any(Diagnostic::is_error) {
        problems.extend(sound(checked.program));
    }
    (found, problems)
}

/// Each fix by itself removes its diagnostic, and brings no error that wasn't there.
fn fixes_help(
    project: &Project,
    case: &Case,
    diagnostics: &[Diagnostic],
    problems: &mut Vec<String>,
) {
    let errors = |diagnostics: &[Diagnostic]| -> Vec<&'static str> {
        diagnostics
            .iter()
            .filter(|d| d.is_error())
            .map(|d| d.code)
            .collect()
    };
    let before = errors(diagnostics);
    for d in diagnostics {
        for fix in &d.fixes {
            let Some(fixed) = apply(project, &case.code, fix) else {
                problems.push(format!("`{}` changes something else", fix.title));
                continue;
            };
            // Something to fill in is no program yet.
            if fixed.contains('…') {
                continue;
            }
            let after = check_used(&case.project(&fixed));
            let left = errors(&after);
            let count = |all: &[&str], code: &str| all.iter().filter(|c| **c == code).count();
            // Without a mistake in the syntax, more of the code is checked.
            let is_worse = !d.code.starts_with("syntax.")
                && left.iter().any(|c| count(&left, c) > count(&before, c));
            let is_same = d.is_error() && count(&left, d.code) >= count(&before, d.code);
            if is_worse || is_same {
                problems.push(format!(
                    "the fix `{}` for {} leads to {left:?} in\n{fixed}",
                    fix.title, d.code
                ));
            }
        }
    }
}

fn files() -> Vec<PathBuf> {
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cases");
    let folder = std::env::var_os("CASES_IN").map_or(own, PathBuf::from);
    let entries = std::fs::read_dir(folder).unwrap();
    let mut files: Vec<PathBuf> = entries.map(|e| e.unwrap().path()).collect();
    if let Ok(only) = std::env::var("CASES") {
        files.retain(|f| {
            let name = f.file_stem().unwrap().to_str().unwrap();
            only.split(',').any(|only| name.contains(only))
        });
    }
    files.sort();
    files
}

#[test]
fn golden() {
    let update = std::env::var_os("UPDATE").is_some();
    let texts: Vec<(PathBuf, String)> = files()
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path).unwrap();
            (path, text)
        })
        .collect();
    let all: Vec<(usize, Case)> = texts
        .iter()
        .enumerate()
        .flat_map(|(i, (_, text))| cases(text).into_iter().map(move |c| (i, c)))
        .collect();
    // Each on whichever thread is free.
    let results = Mutex::new(vec![None; all.len()]);
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((_, case)) = all.get(i) else {
                        return;
                    };
                    let result = std::panic::catch_unwind(|| run(case))
                        .unwrap_or_else(|_| (">> panic\n".into(), vec!["it panics".into()]));
                    results.lock().unwrap()[i] = Some(result);
                }
            });
        }
    });
    let results = results.into_inner().unwrap();
    let mut wrong = String::new();
    let mut new: Vec<String> = vec![String::new(); texts.len()];
    for ((file, case), result) in all.iter().zip(results) {
        let (found, problems) = result.unwrap();
        let name = texts[*file].0.file_stem().unwrap().to_str().unwrap();
        if found != case.expected && !update {
            let _ = writeln!(
                wrong,
                "== {name}, {}\n{}expected:\n{}found:\n{found}",
                case.name, case.code, case.expected
            );
        }
        for problem in problems {
            let _ = writeln!(wrong, "== {name}, {}: {problem}", case.name);
        }
        let into = &mut new[*file];
        let space = if into.is_empty() { "" } else { "\n" };
        let _ = write!(into, "{space}## {}\n{}{found}", case.name, case.code);
    }
    if update {
        for ((path, old), new) in texts.iter().zip(&new) {
            let head = old.find("## ").map_or("", |at| &old[..at]);
            let new = format!("{head}{new}");
            if *old != new {
                std::fs::write(path, new).unwrap();
            }
        }
    }
    assert!(wrong.is_empty(), "\n{wrong}");
}

/// How large a type made from type parameters is shows only when the code is made concrete.
#[test]
fn a_size_that_no_int_holds() {
    let project = common::project(
        "import std.binary.{Binary, size}\n\
         func twice<T: Binary>() -> int = size<(T, T)>()\n\
         func a() -> int = twice<uint8[2147483647]>()\n",
    );
    let checked = check_all(&project);
    assert_eq!(shown(&project, &checked.diagnostics), "");
    assert_eq!(
        sound(checked.program),
        [
            "mono: a value of `(uint8[2147483647], uint8[2147483647])` takes more than 2147483647 bytes"
        ]
    );
}

/// Nobody can count the bytes of a type that contains itself. That is said of the type, and not of what uses it.
#[test]
fn a_size_without_end() {
    let project = common::project(
        "import std.binary.{encode, size}\n\
         struct Node { v: uint8; kids: Node[2] }\n\
         struct Ring { next: Ring }\n\
         func a() -> int = size<Node>()\n\
         func b(x: Ring) -> Bytes = encode(x, order: .big)\n",
    );
    let found = check_all(&project).diagnostics;
    let codes: Vec<&str> = found.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["type.infinite", "type.infinite"]);
}

/// The last letter takes more than one byte, and nothing follows it, not even the end of the line.
#[test]
fn files_that_end_early() {
    for (text, code) in [
        ("layout 名", "syntax.expected"),
        ("draw A(a: int = 名", "syntax.unclosed"),
        (
            "func f(a: int?) {\n  let x = a else {\n    print(名",
            "syntax.unclosed",
        ),
    ] {
        let found = common::check_all(&common::project(text)).diagnostics;
        let codes: Vec<&str> = found.iter().map(|d| d.code).collect();
        assert!(codes.contains(&code), "{text}: {codes:?}");
    }
}
