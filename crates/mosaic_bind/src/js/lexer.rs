//! Tokens of declarations in TypeScript.

/// What a token is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    /// A name or a keyword, also with `#` or `$`.
    Word,
    Number,
    /// A text with its quotes.
    Text,
    /// A text with backticks, whole.
    Template,
    /// Anything else. `=>` and `...` are one token.
    Sign,
}

/// One token.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Token<'a> {
    pub kind: Kind,
    pub text: &'a str,
    /// From 1.
    pub line: u32,
    /// Whether it is the first one on its line, which can end a declaration without `;`.
    pub is_first: bool,
    /// The last `/** … */` before it, with its signs.
    pub docs: &'a str,
}

/// Reads all tokens. Whatever the text is, there are some.
pub(super) fn tokens(text: &str) -> Vec<Token<'_>> {
    // Most tokens of real files have about five bytes, with the space around them.
    let mut out = Vec::with_capacity(text.len() / 8);
    let mut rest = text;
    let (mut line, mut docs) = (1, "");
    let mut is_first = true;
    loop {
        let trimmed = rest.trim_start_matches(is_space);
        let space = &rest[..rest.len() - trimmed.len()];
        let breaks = count(space);
        line += breaks;
        is_first |= breaks > 0;
        rest = trimmed;
        let Some(first) = rest.chars().next() else {
            return out;
        };
        let (kind, len) = if rest.starts_with("//") || out.is_empty() && rest.starts_with("#!") {
            rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
            continue;
        } else if rest.starts_with("/*") {
            let end = rest[2..].find("*/").map_or(rest.len(), |end| end + 4);
            let comment;
            (comment, rest) = rest.split_at(end);
            line += count(comment);
            is_first |= comment.contains('\n');
            if comment.starts_with("/**") && comment.len() > 4 {
                docs = comment;
            }
            continue;
        } else if is_start(first) || first == '#' {
            let len = rest[first.len_utf8()..].find(|c: char| !is_start(c) && !c.is_alphanumeric());
            let len = len.map_or(rest.len(), |len| len + first.len_utf8());
            (Kind::Word, len)
        } else if first.is_ascii_digit()
            || first == '.' && rest[1..].starts_with(|c: char| c.is_ascii_digit())
        {
            (Kind::Number, number(rest))
        } else if matches!(first, '"' | '\'') {
            (Kind::Text, quoted(rest))
        } else if first == '`' {
            (Kind::Template, template(rest))
        } else {
            let sign = ["...", "=>"].iter().find(|sign| rest.starts_with(**sign));
            (Kind::Sign, sign.map_or(first.len_utf8(), |sign| sign.len()))
        };
        let token;
        (token, rest) = rest.split_at(len);
        out.push(Token {
            kind,
            text: token,
            line,
            is_first,
            docs,
        });
        if matches!(kind, Kind::Template | Kind::Text) {
            line += count(token);
        }
        docs = "";
        is_first = false;
    }
}

fn count(text: &str) -> u32 {
    text.bytes().filter(|c| *c == b'\n').count() as u32
}

/// Also the mark that some editors put at the start of a file.
fn is_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

fn is_start(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, '_' | '$') || !c.is_ascii() && c.is_alphabetic()
}

/// `1`, `1.5e-3`, `0xff`, `1_000n`
fn number(text: &str) -> usize {
    let bytes = text.as_bytes();
    let is_decimal = !matches!(bytes, [b'0', b'x' | b'X' | b'b' | b'B' | b'o' | b'O', ..]);
    let is_part = |i: usize| match bytes[i] {
        c if c.is_ascii_alphanumeric() || c == b'_' => true,
        // `1...` can't be, but `[1, ...a]` ends before the dots.
        b'.' => is_decimal && bytes.get(i + 1) != Some(&b'.'),
        b'+' | b'-' => is_decimal && matches!(bytes[i - 1], b'e' | b'E'),
        _ => false,
    };
    (1..bytes.len())
        .find(|&i| !is_part(i))
        .unwrap_or(bytes.len())
}

/// The length of a text with its quotes. It ends with the line at the latest.
fn quoted(text: &str) -> usize {
    let quote = text.as_bytes()[0];
    let mut escaped = false;
    for (i, c) in text.bytes().enumerate().skip(1) {
        match c {
            _ if escaped => escaped = false,
            b'\\' => escaped = true,
            b'\n' => return i,
            _ if c == quote => return i + 1,
            _ => {}
        }
    }
    text.len()
}

/// The length of a text in backticks, in whose `${…}` there can be others.
fn template(text: &str) -> usize {
    let bytes = text.as_bytes();
    // For each text that is open, the braces that are open in its `${…}`.
    let mut open: Vec<u32> = vec![0];
    let mut i = 1;
    while let Some(&c) = bytes.get(i) {
        let Some(braces) = open.last_mut() else { break };
        i += 1;
        if *braces == 0 {
            match c {
                b'\\' => i += 1,
                b'$' if bytes.get(i) == Some(&b'{') => {
                    *braces = 1;
                    i += 1;
                }
                b'`' => {
                    open.pop();
                    if open.is_empty() {
                        return i;
                    }
                }
                _ => {}
            }
        } else {
            match c {
                b'{' => *braces += 1,
                b'}' => *braces -= 1,
                b'`' => open.push(0),
                b'"' | b'\'' => i += quoted(&text[i - 1..]) - 1,
                _ => {}
            }
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str) -> String {
        let all = tokens(text);
        let all = all
            .iter()
            .map(|t| format!("{}{}@{}", if t.is_first { "^" } else { "" }, t.text, t.line));
        all.collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn read() {
        let text = "/** Doc. */ // x\nexport declare const $a: 'x\\'y' | `${A}\n`;\nlet b = 1_0.5 => ...#c /* no */ \"open\n/";
        let wanted = "^export@2 declare@2 const@2 $a@2 :@2 'x\\'y'@2 |@2 `${A}\n`@2 ;@3 ^let@4 b@4 =@4 1_0.5@4 =>@4 ...@4 #c@4 \"open@4 ^/@5";
        assert_eq!(shown(text), wanted);
        assert_eq!(tokens(text)[0].docs, "/** Doc. */");
        assert_eq!(tokens(text)[1].docs, "");
        // The last comment is the one for what follows.
        assert_eq!(
            tokens("/** A file. */\n/** A name. */\na")[0].docs,
            "/** A name. */"
        );
    }

    #[test]
    fn numbers_and_templates() {
        for text in [
            "1.5e-3",
            "0xffe",
            ".5",
            "1_000n",
            "2e+7",
            "`a${`b${C<\"}`\">}`}c`",
            "`\\`${{ a: \"`\" }}`",
        ] {
            assert_eq!(shown(text), format!("^{text}@1"));
        }
        assert_eq!(shown("0xe+1"), "^0xe@1 +@1 1@1");
        assert_eq!(shown("\u{feff}#!/bin/a\na\u{a0}b"), "^a@2 b@2");
    }

    #[test]
    fn broken() {
        for text in [
            "/*", "/**", "\"", "`", "é", "'\\", "'\\é", "\u{0}", "`\\", "`\\é", "`${", "`${`",
            "`${'é", "`${\"\\", "1.", "1..", ".", "1e", "1e+", "#", "#!",
        ] {
            _ = tokens(text);
        }
    }
}
