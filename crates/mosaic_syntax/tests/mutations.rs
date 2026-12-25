//! Damaged sources: the parser never panics, always ends, and its spans and fixes stay usable.

mod common;

use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use common::{Random, apply_fixes, check_invariants, mos_files, parse_text, programs};
use mosaic_base::{FileId, FixStatus};
use mosaic_syntax::{lex, parse_expr, parse_type};

/// What people and agents write by habit, and what is easily lost or left over.
const JUNK: &[&str] = &[
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    "<",
    ">",
    "\"",
    "'",
    "`",
    "\"\"\"",
    "${",
    "$",
    "\\",
    "/*",
    "*/",
    "//",
    "///",
    "//!",
    ",",
    ";",
    ":",
    "::",
    ".",
    "..",
    "...",
    "..<",
    "?",
    "?.",
    "??",
    "!",
    "!=",
    "!==",
    "=",
    "==",
    "===",
    ":=",
    "+=",
    "??=",
    "->",
    "=>",
    "<-",
    "|",
    "||",
    "&",
    "&&",
    "@",
    "#",
    "#fff",
    "%",
    "~",
    "^",
    "++",
    "--",
    "**",
    "…",
    "\u{feff}",
    // Turns the text around, turns it back, and ends a line for some editors.
    "\u{202e}",
    "\u{202c}",
    "\u{2028}",
    // A letter with an accent of its own, and one that looks like a Latin letter.
    "e\u{301}",
    "\u{430}b",
    "\0",
    "é",
    "𝒳",
    "\r\n",
    "\n",
    "\n\n",
    "\t",
    " ",
    "0x",
    "1.",
    "1e",
    "1_",
    "5min",
    "50%",
    "0b2",
    "99999999999999999999",
    "if",
    "else",
    "elif",
    "for",
    "while",
    "match",
    "switch",
    "when",
    "case",
    "default",
    "in",
    "of",
    "is",
    "not",
    "and",
    "or",
    "let",
    "var",
    "const",
    "val",
    "mut",
    "func",
    "fn",
    "function",
    "def",
    "lambda",
    "async",
    "await",
    "return",
    "yield",
    "class",
    "struct",
    "enum",
    "interface",
    "impl",
    "trait",
    "extend",
    "extends",
    "component",
    "property",
    "state",
    "event",
    "computed",
    "watch",
    "mount",
    "spec",
    "on",
    "use",
    "set",
    "bind",
    "raw",
    "render",
    "with",
    "at",
    "key",
    "import",
    "from",
    "export",
    "public",
    "static",
    "null",
    "None",
    "Some",
    "undefined",
    "true",
    "self",
    "this",
    "new",
    "delete",
    "typeof",
    "try",
    "catch",
    "throw",
    "do",
    "goto",
    "namespace",
    "range",
    "print",
    "<div>",
    "</div>",
    "<Text>",
    "</Text>",
    "<br/>",
    "className=",
    "onClick={",
    "style={{",
    "}}",
    "() =>",
    "x =>",
    "f\"{",
    "int",
    "x",
    "X",
    "_",
    "?:",
    "...xs",
    "```",
    "```mosaic\n",
    "\"$",
    "é(",
    "Text(é\n",
    "{ é: 1 }",
    "{ é in ",
];

/// A source and the places where its tokens start and end.
struct Source {
    text: String,
    tokens: Vec<(usize, usize)>,
}

impl Source {
    fn new(text: String) -> Self {
        let lexed = lex(FileId(0), &text);
        let tokens = lexed.tokens.iter().map(|t| t.span);
        let tokens = tokens.map(|s| (s.start as usize, s.end as usize)).collect();
        Self { text, tokens }
    }
}

fn sources() -> Vec<Source> {
    let mut files = mos_files("std");
    files.extend(mos_files("examples"));
    let texts = files.into_iter().map(|(_, text)| text);
    texts.map(Source::new).collect()
}

/// The mistakes that the parser knows.
fn mistakes() -> Vec<Source> {
    let names = ["mistakes", "certain", "unfinished"];
    let files = names.map(|name| format!("tests/golden/{name}.txt"));
    // The output of one and the source of the next are between two lines with `---`.
    let parts = files.iter().flat_map(|file| programs(file));
    let texts =
        parts.filter_map(|part| Some(part.rsplit_once("=== ")?.1.split_once('\n')?.1.to_owned()));
    texts.map(Source::new).collect()
}

/// Part of a source with some of its tokens deleted, repeated, swapped, replaced or cut off.
fn damaged(random: &mut Random, sources: &[Source]) -> String {
    let source = random.pick(sources);
    let all = &source.tokens;
    // Often from the start of an item, sometimes from anywhere.
    let mut from = random.below(all.len());
    if random.below(4) != 0 {
        while from > 0 && !(all[from].0 == 0 || source.text.as_bytes()[all[from].0 - 1] == b'\n') {
            from -= 1;
        }
    }
    let count = 1 + random.below(200);
    let to = (from + count).min(all.len());
    let mut pieces: Vec<&str> = Vec::new();
    for i in from..to {
        if i > from {
            pieces.push(&source.text[all[i - 1].1..all[i].0]);
        }
        pieces.push(&source.text[all[i].0..all[i].1]);
    }
    for _ in 0..1 + random.below(4) {
        let i = random.below(pieces.len().max(1));
        if pieces.is_empty() {
            break;
        }
        match random.below(8) {
            0 | 1 => _ = pieces.remove(i),
            2 => pieces.insert(i, pieces[i]),
            3 => {
                let j = random.below(pieces.len());
                pieces.swap(i, j);
            }
            4 | 5 => pieces.insert(i, random.pick::<&str>(JUNK)),
            6 => pieces[i] = random.pick::<&str>(JUNK),
            _ => {
                let len = 1 + random.below(20);
                pieces.drain(i..(i + len).min(pieces.len()));
            }
        }
    }
    let mut text = pieces.concat();
    if random.below(3) == 0 {
        let mut end = random.below(text.len() + 1);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text
}

/// Text made only of what goes wrong.
fn soup(random: &mut Random) -> String {
    let mut text = String::new();
    for _ in 0..1 + random.below(60) {
        text.push_str(random.pick::<&str>(JUNK));
        if random.below(3) != 0 {
            text.push(' ');
        }
    }
    text
}

/// One mistake with parts of others in it.
fn together(random: &mut Random, sources: &[Source]) -> String {
    let mut text = random.pick(sources).text.clone();
    for _ in 0..1 + random.below(3) {
        let source = random.pick(sources);
        let from = random.below(source.tokens.len());
        let count = [2, 6, 20, 60][random.below(4)];
        let to = (from + random.below(count)).min(source.tokens.len() - 1);
        let part = &source.text[source.tokens[from].0..source.tokens[to].1];
        let tokens = Source::new(text.clone()).tokens;
        let (start, end) = *random.pick(&tokens);
        // In front of a token, or in its place.
        let end = if random.below(3) == 0 { end } else { start };
        let space = *random.pick(&[" ", "\n", "\n    "]);
        text.replace_range(start..end, &format!("{space}{part}{space}"));
    }
    text
}

fn check(text: &str) -> Result<(), String> {
    let parsed = parse_text(text);
    check_invariants(text, &parsed)?;
    let fixed = apply_fixes(text, &parsed.diagnostics);
    check_invariants(&fixed, &parse_text(&fixed)).map_err(|e| format!("after the fixes: {e}"))?;
    parse_expr(FileId(0), text);
    parse_type(FileId(0), text);
    Ok(())
}

/// Runs `cases` generated texts and reports the first ones that go wrong, with their seeds.
fn run(cases: u64, make: impl Fn(&mut Random) -> String + Send + 'static) {
    let (started, progress) = channel();
    let worker = std::thread::spawn(move || {
        let mut wrong = String::new();
        let mut failures = 0;
        for seed in 0..cases {
            let text = make(&mut Random::new(seed));
            started.send(text.clone()).unwrap();
            let result = catch_unwind(AssertUnwindSafe(|| check(&text)));
            let problem = match result {
                Ok(Ok(())) => continue,
                Ok(Err(problem)) => problem,
                Err(panic) => {
                    let text = panic.downcast_ref::<String>().cloned();
                    format!("it panics: {}", text.unwrap_or_default())
                }
            };
            write!(wrong, "== {seed}: {problem}\n{text}\n\n").unwrap();
            failures += 1;
            if failures == 5 {
                break;
            }
        }
        wrong
    });
    let mut last = String::new();
    loop {
        match progress.recv_timeout(Duration::from_secs(60)) {
            Ok(text) => last = text,
            Err(RecvTimeoutError::Timeout) => panic!("parsing this doesn't end:\n{last}"),
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let wrong = worker.join().unwrap();
    assert!(wrong.is_empty(), "{wrong}");
}

/// The number of cases, which `MUTATIONS=1000000 cargo test --release` changes.
fn cases(usual: u64) -> u64 {
    let given = std::env::var("MUTATIONS").ok();
    given.map_or(usual, |n| n.parse().unwrap())
}

#[test]
fn damaged_library() {
    let sources = sources();
    run(cases(20_000), move |random| damaged(random, &sources));
}

#[test]
fn nothing_but_mistakes() {
    run(cases(20_000), soup);
}

#[test]
fn mistakes_together() {
    let sources = mistakes();
    assert!(sources.len() > 500, "{} sources", sources.len());
    run(cases(20_000), move |random| together(random, &sources));
}

/// A fix that is made without asking keeps what somebody wrote beside the code, wherever that stands.
#[test]
fn comments_stay() {
    let mut wrong = Vec::new();
    for Source { text, tokens } in mistakes() {
        for (_, at) in tokens {
            if text[..at].ends_with('/') || text[at..].starts_with('/') {
                continue;
            }
            for comment in ["/*C*/", "// C\n"] {
                let text = format!("{} {comment}{}", &text[..at], &text[at..]);
                let mut parsed = parse_text(&text);
                if parsed
                    .comments
                    .iter()
                    .all(|c| c.span.start as usize != at + 1)
                {
                    // It stands in a tag.
                    continue;
                }
                for diagnostic in &mut parsed.diagnostics {
                    diagnostic.fixes.retain(|f| f.status == FixStatus::Certain);
                    if diagnostic.fixes.is_empty() {
                        continue;
                    }
                    let fixed = apply_fixes(&text, std::slice::from_ref(diagnostic));
                    let comments = lex(FileId(0), &fixed).comments;
                    let mut texts = comments
                        .iter()
                        .map(|c| c.span.start as usize..c.span.end as usize);
                    if !texts.any(|c| fixed[c].trim_end() == comment.trim_end()) {
                        wrong.push(format!(
                            "{}\n{text}\n--- becomes\n{fixed}\n",
                            diagnostic.message
                        ));
                    }
                }
            }
        }
    }
    let count = wrong.len();
    wrong.truncate(3);
    assert!(wrong.is_empty(), "{count} lose it:\n{}", wrong.join("\n"));
}

/// A single bracket or quote that is missing gives few messages: the rest of the file is still read as it was meant.
#[test]
fn one_sign_less() {
    let sources = sources();
    let mut random = Random::new(3);
    let mut wrong = Vec::new();
    // A quote can turn a long text into code, and code into text.
    for (sign, most) in ["(", ")", "[", "]", "{", "}", ",", "\""]
        .into_iter()
        .zip([25, 20, 20, 20, 20, 22, 12, 80])
    {
        let mut problems = 0;
        let mut tried = 0;
        while tried < 200 {
            let text = &random.pick(&sources).text;
            let places: Vec<usize> = text.match_indices(sign).map(|(i, _)| i).collect();
            if places.is_empty() {
                continue;
            }
            let at = *random.pick(&places);
            let parsed = parse_text(&(text[..at].to_owned() + &text[at + 1..]));
            problems += parsed.diagnostics.iter().filter(|d| d.is_error()).count();
            tried += 1;
        }
        if problems * 10 > most * tried {
            wrong.push(format!(
                "{problems} problems in {tried} programs without a `{sign}`"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Every prefix of a small file that uses most of the language, as while it is typed.
#[test]
fn every_prefix() {
    let blocks = common::code_blocks("docs/design/language.md");
    let texts: Vec<String> = blocks.into_iter().map(|(_, text)| text).collect();
    let mut wrong = Vec::new();
    for text in &texts {
        for (end, _) in text.char_indices() {
            if let Err(problem) = check(&text[..end]) {
                wrong.push(format!("{problem}\n{}\n", &text[..end]));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{}",
        wrong[..wrong.len().min(3)].join("\n")
    );
}
