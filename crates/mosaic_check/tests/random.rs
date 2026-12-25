//! Changes programs at random: whatever stands in a file, the checker finds an answer, with places that exist.
//!
//! `ROUNDS=100000 SEED=7 cargo test -p mosaic_check --test random` looks further.

mod common;

use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::Mutex;

use common::{apply, project, same_with_less, sound};
use mosaic_base::Diagnostic;
use mosaic_check::check;

/// Numbers that only look random.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, end: usize) -> usize {
        (self.next() % end.max(1) as u64) as usize
    }
}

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
    let number = |name: &str, default: u64| {
        std::env::var(name).map_or(default, |v| v.parse().expect("a number"))
    };
    let rounds = number("ROUNDS", 600);
    let seed = number("SEED", 1);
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
            let (texts, all, failed) = (&texts, &all, &failed);
            scope.spawn(move || {
                for round in (thread..rounds).step_by(threads as usize) {
                    let mut dice =
                        Dice((seed << 32 | round).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
                    dice.next();
                    let text = &texts[dice.below(texts.len())];
                    let text = changed(text, all, &mut dice);
                    let result = std::panic::catch_unwind(AssertUnwindSafe(|| examine(&text)));
                    let problem = match result {
                        Ok(None) => continue,
                        Ok(Some(problem)) => problem,
                        Err(panic) => {
                            let text = panic.downcast_ref::<String>().cloned();
                            text.or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                                .unwrap_or_default()
                        }
                    };
                    failed
                        .lock()
                        .unwrap()
                        .push(format!("== round {round}: {problem}\n{text}"));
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

fn examine(text: &str) -> Option<String> {
    let project = project(text);
    let checked = check(&project);
    if let Err(problem) = same_with_less(&project, &checked) {
        return Some(problem);
    }
    let sources = project.sources();
    for d in &checked.diagnostics {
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
            if apply(&project, text, fix).is_none() {
                return Some(format!(
                    "the fix `{}` has a place that doesn't exist",
                    fix.title
                ));
            }
        }
        mosaic_base::render::text(sources, d, false);
    }
    if checked.diagnostics.iter().any(Diagnostic::is_error) {
        return None;
    }
    let problems = sound(checked.program);
    (!problems.is_empty()).then(|| problems.join("\n"))
}
