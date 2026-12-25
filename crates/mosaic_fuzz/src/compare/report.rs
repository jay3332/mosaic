//! What a program did, as text: for files of the corpus, and for backends that are programs of
//! their own.
//!
//! ```text
//! prints "1"
//! prints "two\nlines"
//! tree "Button Save at 0,0 80x32\n"
//! stops with int.overflow
//! ```
//!
//! The last line is `ends`, `stops with` and a code, `takes too long`, or `breaks "why"` if the
//! backend itself fails. In quotes, `\n` is a line break, `\"` a quote, `\\` a backslash, and
//! `\u{…}` any character by its number.

use super::{Ending, Outcome};

/// A text in quotes, on one line.
pub fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                out.push_str(&format!("\\u{{{:x}}}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The text that stands in quotes, or nothing if it isn't one.
pub fn unquoted(text: &str) -> Option<String> {
    let mut rest = text.trim().strip_prefix('"')?.strip_suffix('"')?.chars();
    let mut out = String::new();
    while let Some(c) = rest.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match rest.next()? {
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            '0' => out.push('\0'),
            'u' => {
                let digits: String = rest.by_ref().skip(1).take_while(|c| *c != '}').collect();
                out.push(char::from_u32(u32::from_str_radix(&digits, 16).ok()?)?);
            }
            c => out.push(c),
        }
    }
    Some(out)
}

/// The text for what a program did.
pub fn written(outcome: &Outcome) -> String {
    let mut out = String::new();
    outcome
        .lines
        .iter()
        .for_each(|line| out.push_str(&format!("prints {}\n", quoted(line))));
    outcome
        .trees
        .iter()
        .for_each(|tree| out.push_str(&format!("tree {}\n", quoted(tree))));
    match &outcome.end {
        Ending::Fine => out.push_str("ends\n"),
        Ending::Stop(code) => out.push_str(&format!("stops with {code}\n")),
        Ending::TooLong => out.push_str("takes too long\n"),
        Ending::Broken(why) => out.push_str(&format!("breaks {}\n", quoted(why))),
    }
    out
}

/// Reads such a text. Nothing if no line says how the program ended. Other lines are left out.
pub fn read(text: &str) -> Result<Option<Outcome>, String> {
    let (mut lines, mut trees, mut end) = (Vec::new(), Vec::new(), None);
    for line in text.lines() {
        let (first, rest) = line.split_once(' ').unwrap_or((line, ""));
        let text = || unquoted(rest).ok_or_else(|| format!("`{rest}` isn't a text in quotes"));
        match (first, rest) {
            ("prints", _) => lines.push(text()?),
            ("tree", _) => trees.push(text()?),
            ("ends", "") => end = Some(Ending::Fine),
            ("takes", "too long") => end = Some(Ending::TooLong),
            ("breaks", _) => end = Some(Ending::Broken(text()?)),
            ("stops", _) => {
                end = rest
                    .strip_prefix("with ")
                    .map(|code| Ending::Stop(code.to_string()))
            }
            _ => {}
        }
    }
    Ok(end.map(|end| Outcome { lines, trees, end }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_can_be_read() {
        for end in [
            Ending::Fine,
            Ending::Stop("int.overflow".into()),
            Ending::TooLong,
            Ending::Broken("a \"b\"\nc".into()),
        ] {
            let outcome = Outcome {
                lines: vec![
                    "a \"b\" \\ \u{7f}\r".into(),
                    "two\nlines".into(),
                    String::new(),
                    "\\u{41} é\u{2028}".into(),
                ],
                trees: vec!["Button a at 0,0 1x1\n  Text b at 0,0 1x1\n".into()],
                end,
            };
            assert_eq!(read(&written(&outcome)), Ok(Some(outcome)));
        }
    }

    #[test]
    fn a_text_without_an_end_is_nothing() {
        assert_eq!(read("prints \"1\"\nand more\n"), Ok(None));
        assert!(read("prints 1\nends\n").is_err());
    }
}
