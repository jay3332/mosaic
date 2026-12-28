//! Random programs, with comments and line breaks in random places.

use mosaic_syntax::format;
use mosaic_syntax::token::TokenKind;
use mosaic_syntax::tree::Tree;

use crate::check::{attempt, check};
use crate::common::{Random, parse_text};
use crate::generate::program;

/// Changes the white space, the `;` and the `,` between random tokens, and adds comments, as long as the program
/// stays correct.
fn disturb(text: &str, random: &mut Random, changes: usize) -> String {
    let mut text = text.to_owned();
    for i in 0..changes {
        let parsed = parse_text(&text);
        let mut ends: Vec<u32> = parsed.tokens.iter().map(|t| t.span.end).collect();
        ends.pop();
        let comments: Vec<u32> = parsed.comments.iter().map(|c| c.span.end).collect();
        let index = random.below((ends.len() + comments.len()).max(1));
        let Some(at) = ends.iter().chain(&comments).nth(index) else {
            break;
        };
        let at = *at as usize;
        let rest = text[at..].trim_start_matches([' ', '\n']);
        let gap = &text[at..text.len() - rest.len()];
        let after_token = index < ends.len();
        let after_sign = after_token && text[..at].ends_with([',', ';']);
        let new = match random.below(22) {
            0 => String::new(),
            1 => " ".to_owned(),
            2 | 3 => "\n".to_owned(),
            4 => "\n\n\n".to_owned(),
            5 => format!(" /* {i} */ "),
            6 => format!("/*{i}*/"),
            7 | 8 => format!(" // {i}\n"),
            9 => format!("\n// {i}\n"),
            10 => format!("\n\n    // {i}\n\n"),
            11 => format!("\n  /* {i}\n     more */\n"),
            12 => format!(" /* {i}\n more */ "),
            13 => format!("\n/* {i} */ "),
            14 => format!(" /* {i} */\n"),
            15 if after_token && !rest.starts_with('/') => ";".to_owned() + gap,
            16 if after_token => ",".to_owned() + gap,
            // Before a `,` it would be about something else when that is moved.
            17 if rest.starts_with(|c: char| c.is_alphabetic()) => format!("\n/// {i}\n"),
            18 => format!("\n  /* {i}\n     * more\n*/\n"),
            19 => format!(" /* {i}\r\r\n\t\t* more */ "),
            // It documents nothing, also if the sign is at the start of a line.
            20 if after_sign && !rest.starts_with([',', ';']) => format!(" /// {i}\n"),
            _ => gap.to_owned(),
        };
        let changed = format!("{}{new}{rest}", &text[..at]);
        if parse_text(&changed).is_ok() {
            text = changed;
        }
    }
    text
}

/// Makes a failing program smaller, by leaving out lines and tokens as long as it still fails.
fn shrink(text: &str) -> String {
    let start = std::time::Instant::now();
    let fails = |text: &str| parse_text(text).is_ok() && check(text).is_err();
    let mut text = text.to_owned();
    loop {
        let before = text.len();
        let tokens = parse_text(&text).tokens;
        for size in [40, 20, 10, 5, 3, 2, 1] {
            let mut i = 0;
            while i + size < tokens.len() && start.elapsed().as_secs() < 20 {
                let parsed = parse_text(&text).tokens;
                let Some(last) = parsed.get(i + size) else {
                    break;
                };
                let (start, end) = (parsed[i].span.start as usize, last.span.start as usize);
                let smaller = format!("{}{}", &text[..start], &text[end..]);
                if smaller.len() < text.len() && fails(&smaller) {
                    text = smaller;
                } else {
                    i += 1;
                }
            }
        }
        if text.len() == before {
            return text;
        }
    }
}

fn run(name: &str, seeds: std::ops::Range<u64>, changes: usize) {
    let (mut valid, mut size) = (0, 0);
    let mut failures = Vec::new();
    let total = (seeds.end - seeds.start) as usize;
    for seed in seeds {
        let mut random = Random::new(seed + 1);
        let text = program(&mut random);
        let parsed = parse_text(&text);
        if !parsed.is_ok() {
            if std::env::var_os("FORMAT_SHOW_WRONG").is_some() {
                let errors = crate::common::show_diagnostics(&text, &parsed.diagnostics);
                println!(
                    "WRONG {}",
                    errors.lines().find(|l| l.contains(" error ")).unwrap()
                );
            }
            continue;
        }
        valid += 1;
        size += text.len();
        let count = random.below(changes + 1);
        let text = disturb(&text, &mut random, count);
        if check(&text).is_err() {
            let small = shrink(&text);
            let error = check(&small).unwrap_err();
            let formatted = attempt(&small);
            failures.push(format!(
                "{name}, seed {seed}\n{small}\n--- formatted\n{formatted}\n--- {error}"
            ));
            if failures.len() == 4 {
                break;
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n=======\n"));
    println!("{valid} of {total} are correct, with {size} bytes");
    assert!(valid * 2 > total, "only {valid} of {total} are correct");
}

/// How many programs to try, times what `FORMAT_ROUNDS` says.
fn seeds(first: u64, count: u64) -> std::ops::Range<u64> {
    let rounds = std::env::var("FORMAT_ROUNDS").map_or(1, |n| n.parse().unwrap());
    first..first + count * rounds
}

#[test]
fn as_generated() {
    run("as generated", seeds(0, 2000), 0);
}

#[test]
fn disturbed() {
    run("disturbed", seeds(1 << 32, 4000), 40);
}

/// Where a `,` can be left out, or a `;` can stand for it, all forms become the same text.
#[test]
fn signs_are_alike() {
    let mut tried = 0;
    for seed in seeds(1 << 33, 1500) {
        let text = program(&mut Random::new(seed + 1));
        let parsed = parse_text(&text);
        // A string with values that don't fit on its line stays as it is.
        if !parsed.is_ok() || parsed.tokens.iter().any(|t| t.kind == TokenKind::StrOpen) {
            continue;
        }
        let tree = Tree::from(&parsed.module).to_string();
        let formatted = format(&text).unwrap();
        for token in parsed.tokens.iter().filter(|t| t.kind == TokenKind::Comma) {
            for sign in ["  ", ";"] {
                let (start, end) = (token.span.start as usize, token.span.end as usize);
                let other = format!("{}{sign}{}", &text[..start], &text[end..]);
                let parsed = parse_text(&other);
                if parsed.is_ok() && Tree::from(&parsed.module).to_string() == tree {
                    assert_eq!(format(&other).unwrap(), formatted, "{other}");
                    tried += 1;
                }
            }
        }
    }
    assert!(tried > 1000, "only {tried} signs could be changed");
}
