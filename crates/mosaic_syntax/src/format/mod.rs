//! The formatter. There is one style and nothing to configure.
//!
//! [`format`](fn@format) keeps the meaning of a program and all its comments, and formatting its result changes nothing.
//! A program with syntax errors is never touched.
//!
//! It works in two steps: `walk::Walker` goes over the syntax tree and the tokens and makes a `doc::Doc`, a
//! list of texts and places where lines can break. `print::Printer` then decides which of them do.

mod component;
mod doc;
mod expr;
mod imports;
mod items;
mod print;
mod stmt;
mod strings;
mod types;
mod walk;

use std::ops::Range;

use mosaic_base::{Diagnostic, Edit, FileId, Severity, Span};

use crate::ast::{Item, ItemKind};
use crate::parser::{Parsed, parse};
use crate::token::{Token, TokenKind};
use imports::Imports;
use print::Printer;
use walk::Walker;

/// Formats a program. If it has syntax errors, returns all diagnostics instead.
pub fn format(text: &str) -> Result<String, Vec<Diagnostic>> {
    let parsed = parse(FileId::default(), text);
    match format_parsed(text, &parsed) {
        Some(formatted) => Ok(formatted),
        None => Err(parsed.diagnostics),
    }
}

/// Formats a program that has been parsed already. `text` must be the text that was parsed. `None` if it has syntax
/// errors.
pub fn format_parsed(text: &str, parsed: &Parsed) -> Option<String> {
    if !parsed.is_ok() {
        return None;
    }
    let mut printer = Printer::new(text.len() + text.len() / 16);
    let walker = Walker::new(text, &parsed.tokens, &parsed.comments);
    let items = &parsed.module.items;
    let whole = match Imports::of(&walker, items) {
        None => print_items(walker, items.iter(), &mut printer),
        Some(imports) => print_with_imports(text, &imports, items, &mut printer),
    };
    Some(if whole {
        printer.finish()
    } else {
        text.to_owned()
    })
}

/// Formats only the items that `range` touches, for editors. Returns the one change to make, or `None` if there is
/// nothing to change. If there are syntax errors in these items, returns them instead; other items can have some.
pub fn format_range(text: &str, range: Range<u32>) -> Result<Option<Edit>, Vec<Diagnostic>> {
    let parsed = parse(FileId::default(), text);
    let walker = Walker::new(text, &parsed.tokens, &parsed.comments);
    let mut region: Option<(usize, usize, Range<u32>)> = None;
    // Where the next item begins.
    let mut limit = text.len() as u32;
    for (i, item) in parsed.module.items.iter().enumerate() {
        let extent = imports::extent(&walker, item);
        let comments = &parsed.comments[extent.comments];
        let start = comments
            .first()
            .map_or(item.span.start, |c| c.span.start.min(item.span.start));
        let end = comments
            .last()
            .map_or(item.span.end, |c| c.span.end.max(item.span.end));
        if start <= range.end && range.start <= end {
            region = Some(match region {
                None => (i, i + 1, start..end),
                Some((first, _, whole)) => (first, i + 1, whole.start..end),
            });
        } else if region.is_some() {
            limit = start;
            break;
        }
    }
    let errors: Vec<Diagnostic> = parsed
        .diagnostics
        .iter()
        .filter(|d| {
            // What is missing at the end of an item is reported after it.
            let concerns = |part: &Range<u32>| {
                (d.span.start <= part.end || d.span.start < limit) && part.start <= d.span.end
            };
            d.severity == Severity::Error
                && region.as_ref().is_none_or(|(_, _, part)| concerns(part))
        })
        .cloned()
        .collect();
    let Some((first, last, part)) = region else {
        return if errors.is_empty() {
            Ok(None)
        } else {
            Err(errors)
        };
    };
    if !errors.is_empty() {
        return Err(errors);
    }
    let inside = |span: Span| part.start <= span.start && span.end <= part.end;
    let from = parsed
        .tokens
        .partition_point(|t| !inside(t.span) && t.span.start < part.end);
    let to = parsed.tokens.partition_point(|t| t.span.end <= part.end);
    let mut tokens = parsed.tokens[from..to.max(from)].to_vec();
    tokens.push(Token {
        kind: TokenKind::Eof,
        newline_before: true,
        broken: false,
        span: Span::new(FileId::default(), part.end, part.end),
    });
    let comments: Vec<_> = parsed
        .comments
        .iter()
        .copied()
        .filter(|c| inside(c.span))
        .collect();
    let items = &parsed.module.items[first..last];
    let mut printer = Printer::new((part.end - part.start) as usize);
    let walker = Walker::new(text, &tokens, &comments);
    let imports = Imports::of(&walker, items);
    let whole = match &imports {
        None => print_items(walker, items.iter(), &mut printer),
        Some(imports) => print_with_imports(text, imports, items, &mut printer),
    };
    let mut formatted = printer.finish_part();
    // Spaces before the item go too.
    let before = &text[..part.start as usize];
    let start = before.trim_end_matches([' ', '\t']).len();
    let start = if start == 0 || before[..start].ends_with('\n') {
        start
    } else {
        before.len()
    };
    if !whole || text[start..part.end as usize] == *formatted {
        return Ok(None);
    }
    // Another import can be the last one now, with a comment after it.
    let rest = text[part.end as usize..].split('\n').next();
    if imports.is_some() && rest.is_some_and(|rest| !rest.trim().is_empty()) {
        formatted.push('\n');
    }
    Ok(Some(Edit {
        span: Span::new(FileId::default(), start as u32, part.end),
        text: formatted,
    }))
}

/// Prints the header, the imports, and then everything else.
fn print_with_imports<'a>(
    text: &'a str,
    imports: &'a Imports<'a>,
    items: &'a [Item],
    printer: &mut Printer,
) -> bool {
    let mut doc = imports.doc(text);
    let rest = imports.tokens.len() > 1 || !imports.comments.is_empty();
    if rest {
        doc.line(1, true);
    }
    printer.print(&doc);
    let walker = Walker::new(text, &imports.tokens, &imports.comments);
    let others = items
        .iter()
        .filter(|item| !matches!(item.kind, ItemKind::Import(_)));
    print_items(walker, others, printer)
}

/// Prints items and the comments between them. Returns false if a mistake in the formatter was found on the way,
/// which must never reach the file of a user.
fn print_items<'a>(
    mut walker: Walker<'a>,
    items: impl Iterator<Item = &'a Item>,
    printer: &mut Printer,
) -> bool {
    for (i, item) in items.enumerate() {
        walker.skip_semis();
        if i > 0 {
            walker.line_between(1);
        }
        walker.annotations();
        walker.item(item);
        // What follows on the same line belongs to the item.
        walker.settle();
        printer.print(&walker.doc);
        walker.doc.clear();
    }
    walker.skip_semis();
    walker.trail(1);
    printer.print(&walker.doc);
    let complete = walker.next() == TokenKind::Eof && !walker.has_comment();
    debug_assert!(complete && !walker.lost, "the formatter lost its place");
    complete && !walker.lost
}
