//! The parser and the formatter.

use mosaic_base::FileId;
use mosaic_syntax::tree::Tree;
use mosaic_syntax::{Parsed, format_parsed, parse};

use super::Finding;

/// The tree without positions.
fn shape(parsed: &Parsed) -> String {
    Tree::from(&parsed.module).to_string()
}

/// A program that is right has no syntax errors, and stays the same program when it is formatted, once and twice.
pub fn accepts(source: &str) -> Result<(), Finding> {
    let parsed = parse(FileId::default(), source);
    if let Some(first) = parsed.diagnostics.first() {
        let at = &source[first.span.start as usize..];
        let detail = format!("{}\nat {:?}", first.message, at.chars().take(40).collect::<String>());
        return Err(Finding::new(format!("parse: {}", first.code), detail));
    }
    let Some(formatted) = format_parsed(source, &parsed) else {
        return Err(Finding::new("format: nothing", "the formatter says that there are errors"));
    };
    let again = parse(FileId::default(), &formatted);
    if let Some(first) = again.diagnostics.first() {
        let detail = format!("{}\n{formatted}", first.message);
        return Err(Finding::new(format!("format: makes {}", first.code), detail));
    }
    let (a, b) = (shape(&parsed), shape(&again));
    if a != b {
        return Err(Finding::new("format: another tree", difference(&a, &b)));
    }
    let twice = format_parsed(&formatted, &again).unwrap_or_default();
    if twice != formatted {
        return Err(Finding::new("format: twice isn't once", difference(&formatted, &twice)));
    }
    Ok(())
}

/// The first line that isn't the same.
pub fn difference(a: &str, b: &str) -> String {
    let (mut a, mut b) = (a.lines(), b.lines());
    let mut line = 1;
    loop {
        match (a.next(), b.next()) {
            (None, None) => return "only line breaks differ".to_string(),
            (x, y) if x == y => line += 1,
            (x, y) => return format!("line {line}: {:?}\nbecame {:?}", x.unwrap_or("nothing"), y.unwrap_or("nothing")),
        }
    }
}
