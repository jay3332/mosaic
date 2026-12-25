//! The parser and the formatter.

use mosaic_base::{FileId, Severity};
use mosaic_syntax::token::TokenKind;
use mosaic_syntax::tree::Tree;
use mosaic_syntax::{Parsed, format_parsed, lex, parse};

use super::Finding;
use crate::grammar::{Grammar, Kind, Token, tokens};

/// The tree without positions. The formatter puts imports first, and may give them and their names
/// another order.
fn shape(parsed: &Parsed) -> String {
    let mut tree = Tree::from(&parsed.module);
    let is_import = |item: &Tree| item.label.starts_with("import");
    for import in tree.children.iter_mut().filter(|item| is_import(item)) {
        for names in import.children.iter_mut().filter(|t| t.label == "names") {
            names.children.sort_by_cached_key(Tree::to_string);
            // The formatter takes away what is there twice.
            names.children.dedup_by_key(|name| name.to_string());
        }
    }
    tree.children.sort_by_cached_key(|item| {
        let is_import = is_import(item);
        (!is_import, is_import.then(|| item.to_string()))
    });
    tree.to_string()
}

/// A program that is right has no syntax errors, and stays the same program when it is formatted,
/// once and twice.
pub fn accepts(source: &str) -> Result<(), Finding> {
    let parsed = parse(FileId::default(), source);
    if let Some(first) = parsed.diagnostics.first() {
        let at = &source[first.span.start as usize..];
        let detail = format!(
            "{}\nat {:?}",
            first.message,
            at.chars().take(40).collect::<String>()
        );
        return Err(Finding::new(format!("parse: {}", first.code), detail));
    }
    formats(source, &parsed)
}

/// Formatting keeps the tree, and formatting again changes nothing.
fn formats(source: &str, parsed: &Parsed) -> Result<(), Finding> {
    let Some(formatted) = format_parsed(source, parsed) else {
        return Err(Finding::new(
            "format: nothing",
            "the formatter says that there are errors",
        ));
    };
    let again = parse(FileId::default(), &formatted);
    if let Some(first) = again
        .diagnostics
        .iter()
        .find(|d| d.severity == Severity::Error)
    {
        let detail = format!("{}\n{formatted}", first.message);
        return Err(Finding::new(
            format!("format: makes {}", first.code),
            detail,
        ));
    }
    let (a, b) = (shape(parsed), shape(&again));
    if a != b {
        return Err(Finding::new("format: another tree", difference(&a, &b)));
    }
    let twice = format_parsed(&formatted, &again).unwrap_or_default();
    if twice != formatted {
        return Err(Finding::new(
            "format: twice isn't once",
            difference(&formatted, &twice),
        ));
    }
    Ok(())
}

/// What the parser may reject although the productions match, because a rule in words says so.
/// `import a.B` names a module like a type, so it is wrong anyway. Children follow only the path of a
/// component, which `self.B` isn't. `a...b` could be the range `a .. .b`, but `...` is an operator of
/// other languages.
const BY_WORDS: [&str; 11] = [
    "syntax.children",
    "syntax.modifier",
    "syntax.missing_body",
    "syntax.missing_value",
    "syntax.duplicate",
    "syntax.reserved",
    "syntax.too_deep",
    "syntax.number",
    "syntax.import",
    "syntax.mode",
    "syntax.operator",
];

/// The parser and the productions of the specification agree on a text: whether it is a program,
/// and its tokens.
pub fn agrees(grammar: &Grammar, text: &str) -> Result<(), Finding> {
    let own = grammar.accepts(text);
    let parsed = parse(FileId::default(), text);
    let error = parsed
        .diagnostics
        .iter()
        .find(|d| d.severity == Severity::Error);
    match (&own, error) {
        (Ok(()), Some(error))
            if error.code.starts_with("syntax.") && !BY_WORDS.contains(&error.code) =>
        {
            let at: String = text[error.span.start as usize..].chars().take(30).collect();
            let detail = format!("{}\nat {at:?} in\n{text}", error.message);
            return Err(Finding::new(
                format!("grammar: accepts what gives {}", error.code),
                detail,
            ));
        }
        (Err(wrong), None) => {
            let at: String = text[wrong.at..].chars().take(30).collect();
            let detail = format!("{}\nat {at:?} in\n{text}", wrong.message);
            let kind = if wrong.code == "syntax" {
                "rejects what the parser accepts"
            } else {
                wrong.code
            };
            return Err(Finding::new(format!("grammar: {kind}"), detail));
        }
        _ => {}
    }
    if own.is_err() || error.is_some() {
        return Ok(());
    }
    if let Ok(own) = tokens(text) {
        let all = one_by_one(lex(FileId::default(), text).tokens);
        let same = |a: &Token, b: &mosaic_syntax::token::Token| {
            // Whether the end is on a line of its own is a matter of taste.
            (a.newline == b.newline_before || a.kind == Kind::End)
                && (a.range.start, a.range.end) == (b.span.start as usize, b.span.end as usize)
                && is_kind(a.kind, b.kind)
        };
        if own.len() != all.len() || !own.iter().zip(&all).all(|(a, b)| same(a, b)) {
            let first = own.iter().zip(&all).find(|(a, b)| !same(a, b));
            return Err(Finding::new(
                "grammar: other tokens",
                format!("{first:?} in\n{text}"),
            ));
        }
    }
    formats(text, &parsed).map_err(|f| Finding {
        detail: format!("{}\nin\n{text}", f.detail),
        ..f
    })
}

/// Their tokens with `>=` as two, as the specification has them.
fn one_by_one(tokens: Vec<mosaic_syntax::token::Token>) -> Vec<mosaic_syntax::token::Token> {
    let mut all = Vec::with_capacity(tokens.len());
    for token in tokens {
        if token.kind != TokenKind::Ge {
            all.push(token);
            continue;
        }
        let (mut first, mut second) = (token, token);
        (first.span.end, second.span.start) = (token.span.start + 1, token.span.start + 1);
        second.newline_before = false;
        all.extend([first, second]);
    }
    all
}

fn is_kind(own: Kind, theirs: TokenKind) -> bool {
    match own {
        Kind::Word => {
            matches!(theirs, TokenKind::Ident | TokenKind::Underscore)
                || theirs
                    .text()
                    .is_some_and(|t| t.starts_with(|c: char| c.is_ascii_lowercase()))
        }
        Kind::Number | Kind::Index => theirs == TokenKind::Number,
        Kind::Str => theirs == TokenKind::Str,
        Kind::StrStart => theirs == TokenKind::StrStart,
        Kind::StrText => theirs == TokenKind::StrText,
        Kind::StrName => theirs == TokenKind::StrName,
        Kind::StrEnd => theirs == TokenKind::StrEnd,
        Kind::Char => theirs == TokenKind::Char,
        Kind::Color => theirs == TokenKind::Color,
        Kind::Symbol => {
            matches!(theirs, TokenKind::StrOpen | TokenKind::StrClose)
                || theirs
                    .text()
                    .is_some_and(|t| !t.starts_with(|c: char| c.is_ascii_lowercase()))
        }
        Kind::End => theirs == TokenKind::Eof,
    }
}

/// The first line that isn't the same.
pub fn difference(a: &str, b: &str) -> String {
    let (mut a, mut b) = (a.lines(), b.lines());
    let mut line = 1;
    loop {
        match (a.next(), b.next()) {
            (None, None) => return "only line breaks differ".to_string(),
            (x, y) if x == y => line += 1,
            (x, y) => {
                return format!(
                    "line {line}: {:?}\nbecame {:?}",
                    x.unwrap_or("nothing"),
                    y.unwrap_or("nothing")
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use mosaic_base::FileId;
    use mosaic_syntax::parse;

    use super::{accepts, shape};

    #[test]
    fn the_formatter_may_give_imports_another_order() {
        assert_eq!(
            accepts("import b.{when, case_}\nimport a.{d as c, b as e, a}\nconst x = 1\n"),
            Ok(())
        );
    }

    #[test]
    fn names_of_imports_have_no_order() {
        let shape = |text: &str| shape(&parse(FileId::default(), text));
        let long = "import alpha.bravo.charlie.delta.{first_name, second_name as other_name, second_name, third_name}";
        let other = "import alpha.bravo.charlie.delta.{third_name, second_name, second_name as other_name, first_name}";
        assert_eq!(shape(long), shape(other));
        assert_eq!(shape("import a.{b as c, a}"), shape("import a.{a, b as c}"));
        assert_ne!(shape("import a.{b as c, a}"), shape("import a.{a, c as b}"));
        assert_ne!(
            shape("func a(b: int, c: int) {}"),
            shape("func a(c: int, b: int) {}")
        );
    }
}
