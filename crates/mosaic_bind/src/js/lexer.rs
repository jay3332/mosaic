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
    /// The `/** … */` right before it, with its signs.
    pub docs: &'a str,
}

/// Reads all tokens. Whatever the text is, there are some.
pub(super) fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let mut rest = text;
    let (mut line, mut docs) = (1, "");
    let mut is_first = true;
    loop {
        let trimmed = rest.trim_start();
        let space = &rest[..rest.len() - trimmed.len()];
        line += count(space);
        is_first |= space.contains('\n');
        rest = trimmed;
        let Some(first) = rest.chars().next() else {
            return out;
        };
        let (kind, len) = if rest.starts_with("//") {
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
            let len = rest[first.len_utf8()..].find(|c: char| !is_start(c) && !c.is_numeric());
            (
                Kind::Word,
                len.map_or(rest.len(), |len| len + first.len_utf8()),
            )
        } else if first.is_ascii_digit() {
            let len = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '_');
            (Kind::Number, len.unwrap_or(rest.len()))
        } else if matches!(first, '"' | '\'') {
            (Kind::Text, quoted(rest))
        } else if first == '`' {
            (Kind::Template, quoted(rest))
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
        line += count(token);
        docs = "";
        is_first = false;
    }
}

fn count(text: &str) -> u32 {
    text.bytes().filter(|c| *c == b'\n').count() as u32
}

fn is_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '$'
}

/// The length of a text with its quotes. `"` and `'` end with the line at the latest.
fn quoted(text: &str) -> usize {
    let quote = text.as_bytes()[0];
    let mut escaped = false;
    for (i, c) in text.bytes().enumerate().skip(1) {
        match c {
            _ if escaped => escaped = false,
            b'\\' => escaped = true,
            b'\n' if quote != b'`' => return i,
            _ if c == quote => return i + 1,
            _ => {}
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read() {
        let text = "/** Doc. */ // x\nexport declare const $a: 'x\\'y' | `${A}\n`;\nlet b = 1_0.5 => ...#c /* no */ \"open\n/";
        let shown: Vec<String> = (tokens(text).iter())
            .map(|t| format!("{}{}@{}", if t.is_first { "^" } else { "" }, t.text, t.line))
            .collect();
        let wanted = "^export@2 declare@2 const@2 $a@2 :@2 'x\\'y'@2 |@2 `${A}\n`@2 ;@3 ^let@4 b@4 =@4 1_0.5@4 =>@4 ...@4 #c@4 \"open@4 ^/@5";
        assert_eq!(shown.join(" "), wanted);
        assert_eq!(tokens(text)[0].docs, "/** Doc. */");
        assert_eq!(tokens(text)[1].docs, "");
    }

    #[test]
    fn broken() {
        for text in ["/*", "/**", "\"", "`", "é", "'\\", "'\\é", "\u{0}"] {
            _ = tokens(text);
        }
    }
}
