//! Changes programs at random: whatever stands in a file, the checker finds an answer, with places that exist.
//!
//! `ROUNDS=100000 SEED=7 cargo test -p mosaic_check --test random` looks further. With `LAST=folder`, each thread writes the
//! program there that it looks at, which shows the one that ends the whole process.

mod common;

use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::Mutex;

use common::dice::{Dice, number};
use common::{apply, project, same_with_less, sound};
use mosaic_base::Diagnostic;
use mosaic_check::{Look, Project, check, look};

/// Texts to change: the programs in `cases`, the examples and the library.
fn texts() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut texts = Vec::new();
    for entry in std::fs::read_dir(root.join("tests/cases")).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        for case in text.split("\n## ").skip(1) {
            let code = case.split_once('\n').unwrap().1;
            let lines = code.lines().filter(|l| !l.starts_with(">>"));
            texts.push(lines.collect::<Vec<_>>().join("\n"));
        }
    }
    for folder in ["../../examples", "../../std/core"] {
        for entry in std::fs::read_dir(root.join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "mos") {
                texts.push(std::fs::read_to_string(path).unwrap());
            }
        }
    }
    texts.sort();
    texts
}

/// Words, numbers, signs and spaces.
fn pieces(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        let end = if is_word(first) {
            rest.find(|c| !is_word(c)).unwrap_or(rest.len())
        } else if first.is_whitespace() {
            rest.find(|c: char| !c.is_whitespace())
                .unwrap_or(rest.len())
        } else {
            first.len_utf8()
        };
        let (piece, after) = rest.split_at(end);
        out.push(piece);
        rest = after;
    }
    out
}

/// A text with a few pieces changed. Most changes keep it readable for the parser.
fn changed(text: &str, all: &[&str], dice: &mut Dice) -> String {
    let mut pieces: Vec<&str> = pieces(text);
    let words: Vec<usize> = (0..pieces.len())
        .filter(|i| pieces[*i].starts_with(|c: char| c.is_alphanumeric()))
        .collect();
    for _ in 0..1 + dice.below(3) {
        if pieces.is_empty() || words.is_empty() {
            break;
        }
        let word = words[dice.below(words.len())].min(pieces.len() - 1);
        let other = words[dice.below(words.len())].min(pieces.len() - 1);
        let any = dice.below(pieces.len());
        match dice.below(10) {
            0..=3 => pieces[word] = pieces[other],
            4 | 5 => pieces[word] = all[dice.below(all.len())],
            6 => pieces.swap(word, other),
            7 => {
                pieces.remove(any);
            }
            8 => pieces.insert(any, pieces[dice.below(pieces.len())]),
            _ => {
                const SIGNS: &[&str] = &[
                    "(", ")", "{", "}", "?", ".", ",", "=>", "->", "??", ":", "=", "<", ">",
                    "await ", "!", "&&", "\n",
                ];
                pieces[any] = SIGNS[dice.below(SIGNS.len())];
            }
        }
    }
    pieces.concat()
}

#[test]
fn nothing_makes_it_fail() {
    let rounds = number("ROUNDS", 600);
    let seed = number("SEED", 1);
    let last = std::env::var_os("LAST").map(std::path::PathBuf::from);
    let texts = texts();
    let all: Vec<&str> = texts
        .iter()
        .flat_map(|t| pieces(t))
        .filter(|p| p.starts_with(|c: char| c.is_alphanumeric()))
        .collect();
    let failed: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(1, usize::from) as u64;
    std::panic::set_hook(Box::new(|_| {}));
    std::thread::scope(|scope| {
        for thread in 0..threads {
            let (texts, all, failed, last) = (&texts, &all, &failed, &last);
            scope.spawn(move || {
                for round in (thread..rounds).step_by(threads as usize) {
                    let mut dice = Dice::new(seed << 32 | round);
                    let text = &texts[dice.below(texts.len())];
                    let text = changed(text, all, &mut dice);
                    let whole = round % 8 == 0;
                    if let Some(folder) = last {
                        let _ = std::fs::write(folder.join(format!("{thread}.mos")), &text);
                    }
                    let examine = || examine(&text, whole);
                    let result = std::panic::catch_unwind(AssertUnwindSafe(examine));
                    let problem = match result {
                        Ok(None) => continue,
                        Ok(Some(problem)) => problem,
                        Err(panic) => {
                            let text = panic.downcast_ref::<String>().cloned();
                            text.or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                                .unwrap_or_default()
                        }
                    };
                    let problem = format!("== round {round}: {problem}\n{text}");
                    // A long run can be stopped before its end.
                    println!("{problem}");
                    failed.lock().unwrap().push(problem);
                }
            });
        }
    });
    let _ = std::panic::take_hook();
    let failed = failed.into_inner().unwrap();
    assert!(
        failed.is_empty(),
        "{} failed\n{}",
        failed.len(),
        failed[..failed.len().min(5)].join("\n")
    );
}

/// While somebody writes, a file ends anywhere: also after a letter that takes several bytes.
#[test]
fn a_file_can_end_after_any_letter() {
    let text = r#"layout 列(間: int = 1) { func arrange(children: Children, limits: Limits) -> Size { return 大(1) } }
draw 点(色: Color = 赤) { func paint(canvas: Canvas, size: Size) { canvas.fill(色) } }
func 数(値: int?) -> int { let 名 = 値 else { print(名); return 名 }; return min(名, 名) }
service 店 { state 品: int = 数(名); func 売() { 品 += 数(品) } }
component 窓 { property 題: string = 名; consume 店; Text("$題${店.品}", on click => 店.売()) }
test "名" { expect 数(名) == 名 }
"#;
    let ends = text.char_indices().filter(|(_, c)| !c.is_ascii());
    for (at, c) in ends {
        let text = &text[..at + c.len_utf8()];
        assert_eq!(examine(text, true), None, "{text}");
    }
}

/// What the checker does wrong with a text. Most texts have mistakes, and these are found much faster without the library
/// and the rules for whole programs. `whole` asks for them anyway.
fn examine(text: &str, whole: bool) -> Option<String> {
    let project = project(text);
    if !whole {
        let files: Vec<_> = project.files().filter(|f| !project.is_std(*f)).collect();
        let only = Look {
            files: Some(&files),
            at: None,
            stop: None,
        };
        let found = look(&project, &only)?.checked.diagnostics;
        let problem = in_place(&project, text, &found);
        if problem.is_some() || found.iter().any(Diagnostic::is_error) {
            return problem;
        }
    }
    let checked = check(&project);
    if let Err(problem) = same_with_less(&project, &checked) {
        return Some(problem);
    }
    let problem = in_place(&project, text, &checked.diagnostics);
    if problem.is_some() || checked.diagnostics.iter().any(Diagnostic::is_error) {
        return problem;
    }
    let problems = sound(checked.program);
    (!problems.is_empty()).then(|| problems.join("\n"))
}

/// Whether everything that is said is about places that exist.
fn in_place(project: &Project, text: &str, found: &[Diagnostic]) -> Option<String> {
    let sources = project.sources();
    for d in found {
        let spans = std::iter::once(d.span)
            .chain(d.labels.iter().map(|l| l.span))
            .chain(d.fixes.iter().flat_map(|f| &f.edits).map(|e| e.span));
        for span in spans {
            let text = &sources.file(span.file).text;
            if text.get(span.start as usize..span.end as usize).is_none() {
                return Some(format!("{} has a place that doesn't exist", d.code));
            }
        }
        for fix in &d.fixes {
            if apply(project, text, fix).is_none() {
                return Some(format!(
                    "the fix `{}` has a place that doesn't exist",
                    fix.title
                ));
            }
        }
        mosaic_base::render::text(sources, d, false);
    }
    None
}
