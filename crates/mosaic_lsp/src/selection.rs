//! What is selected when a selection grows: the word, what it is a part of, and so on.

use mosaic_base::json::Json;
use mosaic_base::{Span, obj};
use mosaic_syntax::token::TokenKind;
use mosaic_tools::position::from_editor;

use crate::protocol::{Problem, Reply, range, read_position};
use crate::question::Question;
use crate::walk::visit;

/// Answers `textDocument/selectionRange`.
pub fn reply(question: &Question) -> Reply {
    let positions = question.params.get("positions").and_then(Json::as_arr);
    let positions = positions.ok_or_else(|| Problem::Invalid("`positions` is missing".into()))?;
    let mut offsets = Vec::new();
    for position in positions {
        offsets.push(from_editor(question.source(), read_position(position)?));
    }
    let mut found: Vec<Vec<Span>> = vec![Vec::new(); offsets.len()];
    let mut add = |span: Span| {
        for (offset, found) in offsets.iter().zip(&mut found) {
            if span.touches(*offset) {
                found.push(span);
            }
        }
    };
    let file = question.file();
    add(Span::new(file, 0, question.text().len() as u32));
    visit(&question.parsed().module, &mut |node| {
        if let Some(span) = node.span() {
            add(span);
        }
    });
    let mut open: Vec<(TokenKind, Span)> = Vec::new();
    for token in &question.parsed().tokens {
        let opening = match token.kind {
            TokenKind::LBrace | TokenKind::LParen | TokenKind::LBracket => {
                open.push((token.kind, token.span));
                continue;
            }
            TokenKind::RBrace => TokenKind::LBrace,
            TokenKind::RParen => TokenKind::LParen,
            TokenKind::RBracket => TokenKind::LBracket,
            kind if kind.is_word() || kind == TokenKind::Number || kind == TokenKind::Color => {
                add(token.span);
                continue;
            }
            _ => continue,
        };
        if let Some(at) = open.iter().rposition(|(kind, _)| *kind == opening) {
            let start = open[at].1;
            add(start.to(token.span));
            add(inside(question, start.end, token.span.start));
            open.truncate(at);
        }
    }
    let ranges = found.into_iter().map(|spans| nested(question, spans));
    Ok(Json::Arr(ranges.collect()))
}

/// What stands between brackets, without the space around it.
fn inside(question: &Question, start: u32, end: u32) -> Span {
    let text = &question.text()[start as usize..end as usize];
    let before = text.len() - text.trim_start().len();
    let after = text.trim_start().len() - text.trim().len();
    let file = question.file();
    match text.trim().is_empty() {
        true => Span::new(file, start, end),
        false => Span::new(file, start + before as u32, end - after as u32),
    }
}

/// The places from the outermost to the innermost, each in the one before. Those that overlap others are left out.
fn nested(question: &Question, mut spans: Vec<Span>) -> Json {
    spans.sort_by_key(|span| (std::cmp::Reverse(span.len()), span.start));
    let mut out = Json::Null;
    let mut last: Option<Span> = None;
    for span in spans {
        let is_new = last.is_none_or(|last| {
            span != last && last.start <= span.start && span.end <= last.end
        });
        if !is_new {
            continue;
        }
        let shown = range(question.source(), span);
        out = match last {
            None => obj! { "range" => shown },
            Some(_) => obj! { "range" => shown, "parent" => out },
        };
        last = Some(span);
    }
    out
}
