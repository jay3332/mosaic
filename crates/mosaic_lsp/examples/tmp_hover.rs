//! Puts something half written into programs and looks which hovers are others now.
use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_check::{LOOK_STACK, Project};
use mosaic_lsp::Answers;
use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::thread::Builder::new()
        .stack_size(LOOK_STACK)
        .spawn(move || run(&args))
        .unwrap()
        .join()
        .unwrap();
}

fn hover(answers: &mut Answers, line: usize, character: usize) -> String {
    let message = obj! { "id" => 1, "method" => "textDocument/hover", "params" => obj! {
    "textDocument" => obj! { "uri" => "play:///main.mos" }, "position" => obj! { "line" => line, "character" => character } } };
    let said = answers.ask(message);
    said[0]
        .at("result.contents.value")
        .and_then(Json::as_str)
        .unwrap_or("")
        .to_owned()
}

fn give(answers: &mut Answers, text: &str) {
    let mut project = Project::new();
    let app = project.add_package("app", "");
    project.add_file(app, "main.mos", text);
    answers.give(project.into());
}

const PIECES: &[&str] = &[
    "Text(",
    "Text(\"a",
    "if ",
    "if is",
    "for a in ",
    "let x = ",
    "x.",
    "Button(on click => ",
    "Row {",
    "{",
    "}",
    "match a {",
    "a = ",
    ".",
    "(",
    "[",
    "use ",
    "\"$",
    "state x",
    "func f(",
    "on ",
];

fn run(args: &[String]) {
    let every: usize = std::env::var("EVERY").map_or(7, |n| n.parse().unwrap());
    let mut found: BTreeMap<&str, (usize, usize, usize)> = BTreeMap::new();
    for path in args {
        let whole = std::fs::read_to_string(path).unwrap();
        let lines: Vec<&str> = whole.lines().collect();
        let project = Project::single("main.mos", whole.as_str());
        let file = project.find("main.mos").unwrap();
        let parsed = project.parsed(file).clone();
        let mut answers = Answers::new();
        give(&mut answers, &whole);
        // Places of names, with what is said there.
        let mut names = Vec::new();
        for token in parsed.tokens.iter().filter(|t| t.kind.is_word()) {
            let before = &whole[..token.span.start as usize];
            let line = before.matches('\n').count();
            let start = before.rfind('\n').map_or(0, |i| i + 1);
            let character = before[start..].encode_utf16().count();
            let text = hover(&mut answers, line, character);
            if !text.is_empty() {
                names.push((line, character, text));
            }
        }
        for (i, line) in lines
            .iter()
            .enumerate()
            .filter(|(i, line)| i % every == 3 && line.starts_with("  "))
        {
            let indent = &line[..line.len() - line.trim_start().len()];
            for piece in PIECES {
                let mut text = String::new();
                for (j, line) in lines.iter().enumerate() {
                    if i == j {
                        text.push_str(indent);
                        text.push_str(piece);
                        text.push('\n');
                    }
                    text.push_str(line);
                    text.push('\n');
                }
                give(&mut answers, &text);
                let of = found.entry(piece).or_default();
                for (k, (line, character, expected)) in names.iter().enumerate() {
                    // Near ones matter most.
                    if line.abs_diff(i) > 12 && k % 5 != 0 {
                        continue;
                    }
                    let now = hover(&mut answers, line + usize::from(*line >= i), *character);
                    of.0 += 1;
                    if now.is_empty() {
                        of.1 += 1;
                    } else if now != *expected {
                        of.2 += 1;
                        if std::env::var("V").is_ok_and(|v| v == *piece) {
                            println!(
                                "{path}:{} {piece} at {}: {} -> {}",
                                line + 1,
                                i + 1,
                                expected.lines().nth(1).unwrap_or(""),
                                now.lines().nth(1).unwrap_or("")
                            );
                        }
                    }
                    if now.is_empty() && std::env::var("E").is_ok_and(|v| v == *piece) {
                        println!(
                            "{path}:{} {piece} at {}: {} -> nothing",
                            line + 1,
                            i + 1,
                            expected.lines().nth(1).unwrap_or("")
                        );
                    }
                }
            }
        }
    }
    for (piece, (all, none, other)) in found {
        println!(
            "{piece:22} {all:6} names, nothing {none:5}, other {other:5}  {:.1} % good",
            100.0 - 100.0 * (none + other) as f64 / all as f64
        );
    }
}
