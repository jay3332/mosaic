//! Shows what the parser, the certain fixes and the formatter make of texts, and whether formatting twice changes anything.
//! `<202E>` in a text stands for that character, and `====` on a line of its own is between two texts.
//!
//! Copy it to `crates/mosaic_syntax/examples/try.rs`, then `cargo run -p mosaic_syntax --example try -- texts.txt x`.
//! Without the `x` nothing is formatted. `!!!!` marks what changes the second time. With `diff` instead it writes the first
//! error of each program that `turned.py` has made.

use mosaic_base::*;
use mosaic_syntax::*;
fn show(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\n' => "\n    ".into(),
            c if c.is_ascii_graphic() || c == ' ' => c.to_string(),
            c if c.is_alphanumeric() && (c as u32) < 0x2000 => c.to_string(),
            c => format!("<{:X}>", c as u32),
        })
        .collect()
}
fn unescape(s: &str) -> String {
    // <202E> stands for that character
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        if let Some(j) = rest.find('>')
            && j >= 1
            && let Ok(n) = u32::from_str_radix(&rest[..j], 16)
            && rest[..j].len() >= 2
            && rest[..j]
                .chars()
                .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
        {
            out.push(char::from_u32(n).unwrap());
            rest = &rest[j + 1..];
        } else {
            out.push('<');
        }
    }
    out + rest
}
fn fixes(text: &str, ds: &[Diagnostic], all: bool) -> String {
    let mut edits: Vec<Edit> = Vec::new();
    for d in ds {
        if let Some(f) = d.fixes.first()
            && (all || f.status == FixStatus::Certain)
        {
            if f.edits.iter().any(|e| {
                edits
                    .iter()
                    .any(|o| o.span.start < e.span.end && e.span.start < o.span.end)
            }) {
                println!("  OVERLAP");
                continue;
            }
            edits.extend(f.edits.iter().cloned());
        }
    }
    edits.sort_by_key(|e| std::cmp::Reverse((e.span.start, e.span.end)));
    let mut out = text.to_owned();
    for e in edits {
        out.replace_range(e.span.start as usize..e.span.end as usize, &e.text);
    }
    out
}
fn main() {
    let file = std::env::args().nth(1).unwrap();
    let all = std::fs::read_to_string(file).unwrap();
    if std::env::args().nth(2).as_deref() == Some("diff") {
        for case in all.split('\0') {
            let p = parse(FileId::default(), case);
            println!(
                "{}",
                p.diagnostics
                    .iter()
                    .find(|d| d.is_error())
                    .map_or("ok", |d| d.code)
            );
        }
        return;
    }
    for case in all.split("\n====\n") {
        let text = unescape(case);
        println!("---- {}", show(&text));
        let p = parse(FileId::default(), &text);
        for d in &p.diagnostics {
            println!(
                "  {:?} {} @{} {}",
                d.severity,
                d.code,
                show(&text[d.span.start as usize..d.span.end as usize]),
                show(&d.message)
            );
            for f in &d.fixes {
                println!("     fix {:?}: {}", f.status, show(&f.title));
            }
        }
        let fixed = fixes(&text, &p.diagnostics, false);
        if fixed != text {
            let q = parse(FileId::default(), &fixed);
            println!(
                "  certain => {}\n     leaves {:?}",
                show(&fixed),
                q.diagnostics
                    .iter()
                    .map(|d| show(&d.message))
                    .collect::<Vec<_>>()
            );
        }
        if std::env::args().nth(2).is_some() {
            match format(&text) {
                Ok(f) => {
                    println!("  format:\n    {}", show(&f));
                    match format(&f) {
                        Ok(g) if g == f => {}
                        Ok(g) => println!("  !!!! TWICE:\n    {}", show(&g)),
                        Err(_) => println!("  !!!! WRONG AFTER"),
                    }
                }
                Err(_) => println!("  not formatted"),
            }
        }
    }
}
