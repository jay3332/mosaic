//! What must hold for the result of formatting any program.

use mosaic_syntax::ast::{ItemKind, Module};
use mosaic_syntax::token::{Token, TokenKind};
use mosaic_syntax::tree::Tree;
use mosaic_syntax::{Parsed, format};

use crate::common::{parse_text, show_diagnostics};

/// The longest line, unless something in it can't be broken.
const WIDTH: usize = 110;

/// Formats `text`, which must be correct, and checks the result.
pub fn check(text: &str) -> Result<String, String> {
    let before = parse_text(text);
    let formatted = std::panic::catch_unwind(|| format(text))
        .map_err(|_| "it panics")?
        .map_err(|e| format!("the source is wrong:\n{}", show_diagnostics(text, &e)))?;
    let after = parse_text(&formatted);
    if !after.is_ok() {
        return Err(format!(
            "the result is wrong:\n{}",
            show_diagnostics(&formatted, &after.diagnostics)
        ));
    }
    same_meaning(&before.module, &after.module)?;
    same_comments(text, &before, &formatted, &after)?;
    let again = format(&formatted).map_err(|_| "the result is wrong the second time")?;
    if again != formatted {
        return Err(format!("formatting it again changes it to\n{again}"));
    }
    tidy(&formatted, &after)?;
    Ok(formatted)
}

/// What the formatter makes of `text`, or nothing if it fails.
pub fn attempt(text: &str) -> String {
    let result = std::panic::catch_unwind(|| format(text));
    result.ok().and_then(Result::ok).unwrap_or_default()
}

/// Like [`check`], and shows the program if something is wrong.
pub fn must_hold(name: &str, text: &str) -> String {
    match check(text) {
        Ok(formatted) => formatted,
        Err(error) => {
            let formatted = attempt(text);
            panic!("{name}\n{text}\n--- formatted\n{formatted}\n--- {error}")
        }
    }
}

/// The imports as pairs of a path and a name in it, sorted, and everything else.
fn split(module: &Module) -> (Vec<String>, String) {
    let mut imports = Vec::new();
    let mut rest = module.clone();
    rest.items.retain(|item| {
        let ItemKind::Import(import) = &item.kind else {
            return true;
        };
        let path: Vec<_> = import.path.iter().map(|p| p.name.as_str()).collect();
        match &import.names {
            None => imports.push(path.join(".")),
            Some(names) => imports.extend(names.iter().map(|n| {
                let alias = n.alias.map_or("", |a| a.name.as_str());
                format!("{}:{} {alias}", path.join("."), n.name.name)
            })),
        }
        false
    });
    imports.sort();
    imports.dedup();
    (imports, Tree::from(&rest).to_string())
}

/// A tree on one line, with the short form of each handler that only calls the event of the same name.
fn passed_on(tree: &str) -> String {
    let tree = tree.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut parts = tree.split("(on=> ");
    let mut short = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let name = part.split(' ').next().unwrap_or_default();
        let mut rest = &part[name.len()..];
        let mut params = "";
        if let Some(inside) = rest.strip_prefix(" (params ") {
            (params, rest) = inside.split_once(')').unwrap_or_default();
        }
        let args: Vec<String> = params.split(' ').map(|p| format!("(arg {p})")).collect();
        let call = match params {
            "" => format!(" (block (call {name} ())))"),
            _ => format!(" (block (call {name} (() {}))))", args.join(" ")),
        };
        match rest.strip_prefix(&call) {
            Some(rest) => short.push_str(&format!("(on {name}){rest}")),
            None => short.push_str(&format!("(on=> {part}")),
        }
    }
    short
}

fn same_meaning(before: &Module, after: &Module) -> Result<(), String> {
    let (mut before, mut after) = (split(before), split(after));
    if before.0 != after.0 {
        return Err(format!("other imports: {:?} and {:?}", before.0, after.0));
    }
    if before.1 != after.1 {
        // `on open(e) => open(e)` became `on open`.
        before.1 = passed_on(&before.1);
        after.1 = passed_on(&after.1);
    }
    let differs = before.1.lines().zip(after.1.lines()).find(|(a, b)| a != b);
    match differs {
        Some((a, b)) => Err(format!("another tree, with\n{b}\ninstead of\n{a}")),
        None if before.1 != after.1 => Err("another tree".to_owned()),
        None => Ok(()),
    }
}

fn same_comments(
    text: &str,
    before: &Parsed,
    formatted: &str,
    after: &Parsed,
) -> Result<(), String> {
    let list = |text: &str, parsed: &Parsed| -> Vec<String> {
        let one = |span: mosaic_base::Span| {
            let comment = &text[span.start as usize..span.end as usize];
            let lines: Vec<_> = comment
                .split('\n')
                .map(|l| l.trim_end_matches('\r'))
                .collect();
            // Stars at the start of all lines move with the first.
            let moved: Vec<_> = lines
                .iter()
                .map(|l| l.trim_start_matches([' ', '\t']))
                .collect();
            if moved.iter().skip(1).all(|l| l.starts_with('*')) {
                moved.join("\n")
            } else {
                lines.join("\n")
            }
        };
        parsed.comments.iter().map(|c| one(c.span)).collect()
    };
    let (mut old, mut new) = (list(text, before), list(formatted, after));
    let has_imports = |parsed: &Parsed| {
        let items = &parsed.module.items;
        items.iter().any(|i| matches!(i.kind, ItemKind::Import(_)))
    };
    if has_imports(before) {
        // Comments move with the imports.
        old.sort();
        new.sort();
    }
    if old != new {
        return Err(format!("other comments: {new:?} instead of {old:?}"));
    }
    Ok(())
}

/// No spaces at the ends of lines, never two between things on one line, one empty line at most, none at the edges of
/// blocks, nothing longer than necessary, and a `;` or `,` exactly where one is needed.
fn tidy(text: &str, parsed: &Parsed) -> Result<(), String> {
    if text.is_empty() {
        return Ok(());
    }
    if !text.ends_with('\n') || text.ends_with("\n\n") || text.starts_with('\n') {
        return Err("it doesn't end in exactly one line break".to_owned());
    }
    // Only what is between tokens and comments counts. A string stays as it is if its values don't fit on a line.
    let mut tokens = Vec::new();
    let mut strings: Vec<(u32, u32)> = Vec::new();
    let mut depth = 0;
    for token in &parsed.tokens {
        if token.kind == TokenKind::StrStart {
            depth += 1;
            if depth == 1 {
                strings.push((token.span.start, 0));
            }
        }
        if depth == 0 || depth == 1 && token.kind == TokenKind::StrStart {
            tokens.push(*token);
        }
        if token.kind == TokenKind::StrEnd {
            depth -= 1;
            if depth == 0 {
                strings.last_mut().unwrap().1 = token.span.end;
                tokens.last_mut().unwrap().span.end = token.span.end;
            }
        }
    }
    let in_string = |at: u32| {
        strings
            .iter()
            .any(|(start, end)| (*start..*end).contains(&at))
    };
    let comments = parsed.comments.iter().map(|c| c.span);
    let mut pieces: Vec<(usize, usize, bool)> = tokens
        .iter()
        .map(|t| (t.span, false))
        .chain(comments.filter(|c| !in_string(c.start)).map(|c| (c, true)))
        .map(|(s, is_comment)| (s.start as usize, s.end as usize, is_comment))
        .collect();
    pieces.sort_unstable();
    let mut at = 0;
    let mut after_comment = false;
    for (start, end, is_comment) in pieces {
        let gap = &text[at..start];
        if gap.contains(" \n") || gap.contains('\t') || gap.contains('\r') {
            return Err(format!("odd white space before {:?}", &text[start..end]));
        }
        if at > 0 && gap.contains("  ") && !gap.contains('\n') {
            return Err(format!("two spaces before {:?}", &text[start..end]));
        }
        if gap.contains("\n\n\n") {
            return Err(format!("two empty lines before {:?}", &text[start..end]));
        }
        if gap.contains("\n\n") && !after_comment && text[..at].ends_with(['{', '(', '[']) {
            return Err(format!("an empty line after {:?}", &text[at - 1..at]));
        }
        if gap.contains("\n\n") && text[start..].starts_with(['}', ')', ']']) {
            return Err(format!(
                "an empty line before {:?}",
                &text[start..start + 1]
            ));
        }
        at = end;
        after_comment = is_comment;
    }
    separators(text, &tokens)
}

/// On one line there is a `,` between two cases, arms or values and a `;` between two rules of a style. Neither stands
/// at the end of a line or in front of a closing bracket there, except after the last element of a list.
fn separators(text: &str, tokens: &[Token]) -> Result<(), String> {
    use TokenKind::{Case, Comma, Dot, Eq, LBrace, RBrace, RBracket, RParen, Semi, Set, Use, When};
    let kind = |i: usize| tokens.get(i).map(|t| t.kind);
    for (i, pair) in tokens.windows(2).enumerate() {
        let [first, second] = [pair[0].kind, pair[1].kind];
        let is_same_line = !pair[1].newline_before;
        let is_rule = match second {
            Set => kind(i + 2).is_some_and(TokenKind::is_word) && kind(i + 3) == Some(Eq),
            _ => matches!(second, Use | When),
        };
        // `; /// a` documents nothing.
        let after = &text[pair[0].span.end as usize..];
        let is_right = match first {
            Semi => second == Dot || is_same_line && is_rule || after.starts_with(" ///"),
            Comma if is_same_line => !matches!(second, RParen | RBracket | RBrace),
            Comma => second != Case,
            _ if is_same_line && second == Case => matches!(first, LBrace | Dot),
            _ => true,
        };
        if !is_right {
            let place = &text[pair[0].span.start as usize..pair[1].span.end as usize];
            return Err(format!("a wrong separator in {place:?}"));
        }
    }
    Ok(())
}

/// Lines that are too long although they could break: at a `,` or an operator that isn't in a string.
pub fn long_lines(text: &str) -> Vec<String> {
    let parsed = parse_text(text);
    let mut found = Vec::new();
    let mut start = 0;
    let mut in_string = 0;
    let mut tokens = parsed.tokens.iter().peekable();
    for line in text.split_inclusive('\n') {
        let end = start + line.len();
        let (mut after_comma, mut breaks) = (false, false);
        // The text at the end of a row of a table, such as `("name", "a long text"),`, can stick out.
        let mut has_last_text = false;
        let mut code_ends = start;
        while let Some(token) = tokens.next_if(|t| (t.span.start as usize) < end) {
            // The name in `Reply(200, body: "a long text")` belongs to the text.
            let is_name = tokens.peek().is_some_and(|t| t.kind == TokenKind::Colon);
            if after_comma && (is_name || token.kind == TokenKind::Colon) {
                code_ends = token.span.end as usize;
                continue;
            }
            let closes = matches!(
                token.kind,
                TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace | TokenKind::Comma
            );
            let is_text = matches!(token.kind, TokenKind::Str | TokenKind::StrStart);
            let is_last_text = after_comma && !has_last_text && is_text;
            breaks |= after_comma && !is_last_text || has_last_text && in_string == 0 && !closes;
            has_last_text |= is_last_text;
            after_comma = false;
            match token.kind {
                TokenKind::StrStart => in_string += 1,
                TokenKind::StrEnd => in_string -= 1,
                TokenKind::Comma => after_comma = in_string == 0,
                TokenKind::AmpAmp
                | TokenKind::PipePipe
                | TokenKind::Plus
                // At the beginning of a line it is broken there already.
                | TokenKind::QuestionQuestion => breaks |= in_string == 0 && code_ends > start,
                _ => {}
            }
            code_ends = token.span.end as usize;
        }
        let width = text
            .get(start..code_ends)
            .map_or(0, |code| code.chars().count());
        // `("name", "a long text")` stays on one line, because breaking it wouldn't make the text shorter.
        let quotes = line.replace("\\\"", "");
        let is_entry = quotes.trim_end().trim_end_matches(',').ends_with("\")")
            && quotes.contains("\", \"")
            && quotes.matches('"').count() == 4;
        if breaks && width > WIDTH && !is_entry {
            found.push(line.trim_end().to_owned());
        }
        start = end;
    }
    found
}
