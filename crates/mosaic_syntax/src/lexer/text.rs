//! What the source of a string stands for: escapes and indentation.

/// Appends `raw` with its escapes resolved. Escapes the lexer has rejected are kept as written.
pub(crate) fn unescape(raw: &str, out: &mut String) {
    let mut rest = raw;
    while let Some(at) = rest.find(['\\', '\r']) {
        out.push_str(&rest[..at]);
        let mut chars = rest[at..].chars();
        let first = chars.next();
        if first == Some('\r') {
            // Line breaks are `\n` whatever the file uses.
            if !rest[at + 1..].starts_with('\n') {
                out.push('\n');
            }
            rest = &rest[at + 1..];
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('0') => out.push('\0'),
            Some(c @ ('\\' | '"' | '\'' | '$')) => out.push(c),
            Some('u') if chars.as_str().starts_with('{') => {
                let after = chars.as_str();
                let end = after.bytes().take(8).position(|b| b == b'}');
                let value = end.and_then(|end| {
                    let c = char::from_u32(u32::from_str_radix(&after[1..end], 16).ok()?)?;
                    Some((c, end))
                });
                match value {
                    Some((c, end)) => {
                        out.push(c);
                        rest = &after[end + 1..];
                        continue;
                    }
                    None => out.push('u'),
                }
            }
            Some(c) => {
                out.push('\\');
                out.push(c);
            }
            None => out.push('\\'),
        }
        rest = chars.as_str();
    }
    out.push_str(rest);
}

/// `raw` with `\n` for every line break, whatever the file uses.
pub(crate) fn line_breaks(raw: &str) -> String {
    raw.replace("\r\n", "\n").replace('\r', "\n")
}

/// Removes the first line break and the indentation shared by every line from the text of a `"""` string, whose
/// interpolations lie between the pieces. The line with the closing quotes takes part, blank lines don't.
pub(crate) fn dedent(pieces: &[&str]) -> Vec<String> {
    if !pieces.iter().any(|p| p.contains('\n')) {
        return pieces.iter().map(|p| (*p).to_owned()).collect();
    }
    let mut pieces: Vec<&str> = pieces.to_vec();
    let opening = pieces[0].trim_start_matches([' ', '\t']);
    let starts_line = opening.starts_with('\n') || opening.starts_with("\r\n");
    if starts_line {
        pieces[0] = &opening[opening.find('\n').map_or(0, |i| i + 1)..];
    }
    let indent_of = |rest: &str| {
        let content = rest.trim_start_matches([' ', '\t']);
        let blank = content.starts_with('\n') || content.starts_with("\r\n");
        (rest.len() - content.len(), blank)
    };
    let mut common: Option<&str> = None;
    for (i, piece) in pieces.iter().enumerate() {
        let mut at = if i == 0 && starts_line {
            Some(0)
        } else {
            next_line(piece, 0)
        };
        while let Some(start) = at {
            let rest = &piece[start..];
            let (indent, blank) = indent_of(rest);
            if !blank {
                let here = &rest[..indent];
                common = Some(match common {
                    None => here,
                    Some(c) => {
                        let same = c
                            .bytes()
                            .zip(here.bytes())
                            .take_while(|(a, b)| a == b)
                            .count();
                        &c[..same]
                    }
                });
            }
            at = next_line(piece, start);
        }
    }
    let common = common.map_or(0, str::len);
    let mut out = Vec::with_capacity(pieces.len());
    for (i, piece) in pieces.iter().enumerate() {
        let mut text = String::with_capacity(piece.len());
        let mut start = 0;
        let mut line_start = i == 0 && starts_line;
        loop {
            let end = next_line(piece, start).unwrap_or(piece.len());
            let mut line = &piece[start..end];
            if line_start {
                let (indent, blank) = indent_of(line);
                line = &line[if blank { indent } else { common.min(indent) }..];
            }
            text.push_str(line);
            if end == piece.len() && !piece[start..end].ends_with('\n') {
                break;
            }
            start = end;
            line_start = true;
        }
        out.push(text);
    }
    out
}

/// Start of the line after the one holding `from`.
fn next_line(text: &str, from: usize) -> Option<usize> {
    text[from..].find('\n').map(|i| from + i + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> String {
        dedent(&[text]).remove(0)
    }

    #[test]
    fn indentation() {
        assert_eq!(one("abc"), "abc");
        assert_eq!(one("\n    a\n      b\n    "), "a\n  b\n");
        assert_eq!(one("\n    a\n      b"), "a\n  b");
        assert_eq!(one("\n    a\n\n    b\n  "), "  a\n\n  b\n");
        assert_eq!(one("\n    a\n   \n    b\n    "), "a\n\nb\n");
        assert_eq!(one("first\n  second\n  "), "first\nsecond\n");
        assert_eq!(one("\r\n  a\r\n  "), "a\r\n");
        assert_eq!(one("  \n  a"), "a");
        assert_eq!(one("\n"), "");
        assert_eq!(one("\n\ta\n  b"), "\ta\n  b");
        assert_eq!(
            dedent(&["\n  a ", " b\n  ", " c\n  "]),
            ["a ", " b\n", " c\n"]
        );
        assert_eq!(dedent(&["\n    ", "\n      x\n    "]), ["", "\n  x\n"]);
    }

    #[test]
    fn escapes() {
        let get = |raw: &str| {
            let mut out = String::new();
            unescape(raw, &mut out);
            out
        };
        assert_eq!(get(r#"a\n\t\\\"\'\0\$\u{1F600}b"#), "a\n\t\\\"'\0$😀b");
        assert_eq!(get("a\r\nb\rc"), "a\nb\nc");
        assert_eq!(get(r"\q\u{zz}\"), r"\qu{zz}\");
    }
}
