//! Parts of a document that can be hidden.

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_syntax::ast::ItemKind;
use mosaic_syntax::token::{CommentKind, TokenKind};

use crate::protocol::Reply;
use crate::question::Question;

struct Fold {
    start: u32,
    end: u32,
    kind: Option<&'static str>,
}

/// Answers `textDocument/foldingRange`.
pub fn reply(question: &Question) -> Reply {
    let file = question.source();
    let mut folds = Vec::new();
    brackets(question, &mut folds);
    comments(question, &mut folds);
    imports(question, &mut folds);
    let mut out: Vec<(usize, usize, Json)> = Vec::new();
    for fold in folds {
        let (first, mut last) = (file.line_index(fold.start), file.line_index(fold.end));
        if fold.kind.is_none() && question.client.whole_lines {
            // The line with the bracket at the end stays.
            last = last.saturating_sub(1);
        }
        if first >= last {
            continue;
        }
        let mut shown = obj! { "startLine" => first, "endLine" => last };
        if let Json::Obj(fields) = &mut shown {
            if fold.kind.is_none() && !question.client.whole_lines {
                let start = mosaic_tools::position::to_editor(file, fold.start);
                let end = mosaic_tools::position::to_editor(file, fold.end);
                fields.push(("startCharacter".into(), start.character.into()));
                fields.push(("endCharacter".into(), end.character.into()));
            }
            fields.extend(fold.kind.map(|kind| ("kind".to_owned(), kind.into())));
        }
        out.push((first, last, shown));
    }
    out.sort_by_key(|(first, last, _)| (*first, std::cmp::Reverse(*last)));
    // Of several that begin on a line, an editor can only show one.
    out.dedup_by_key(|(first, _, _)| *first);
    Ok(Json::Arr(
        out.into_iter().map(|(_, _, fold)| fold).collect(),
    ))
}

fn brackets(question: &Question, folds: &mut Vec<Fold>) {
    let mut open: Vec<(TokenKind, u32)> = Vec::new();
    for token in &question.parsed().tokens {
        let opening = match token.kind {
            TokenKind::LBrace | TokenKind::LParen | TokenKind::LBracket => {
                open.push((token.kind, token.span.end));
                continue;
            }
            TokenKind::RBrace => TokenKind::LBrace,
            TokenKind::RParen => TokenKind::LParen,
            TokenKind::RBracket => TokenKind::LBracket,
            _ => continue,
        };
        // Something that is never closed ends nothing around it.
        let Some(at) = open.iter().rposition(|(kind, _)| *kind == opening) else {
            continue;
        };
        folds.push(Fold {
            start: open[at].1,
            end: token.span.start,
            kind: None,
        });
        open.truncate(at);
    }
}

fn comments(question: &Question, folds: &mut Vec<Fold>) {
    let file = question.source();
    let mut regions = Vec::new();
    let mut before: Option<(CommentKind, usize)> = None;
    for comment in &question.parsed().comments {
        let text = question.project.sources().slice(comment.span);
        let words = text.trim_start_matches('/').trim_start();
        if comment.kind == CommentKind::Line && words.starts_with("#region") {
            regions.push(comment.span.start);
            before = None;
            continue;
        }
        if comment.kind == CommentKind::Line && words.starts_with("#endregion") {
            folds.extend(regions.pop().map(|start| Fold {
                start,
                end: comment.span.end,
                kind: Some("region"),
            }));
            before = None;
            continue;
        }
        let line = file.line_index(comment.span.start);
        let goes_on = comment.kind != CommentKind::Block
            && comment.newline_before
            && before.is_some_and(|(kind, last)| kind == comment.kind && last + 1 == line);
        match folds.last_mut().filter(|_| goes_on) {
            Some(fold) => fold.end = comment.span.end,
            None => folds.push(Fold {
                start: comment.span.start,
                end: comment.span.end,
                kind: Some("comment"),
            }),
        }
        before = Some((comment.kind, file.line_index(comment.span.end)));
    }
}

fn imports(question: &Question, folds: &mut Vec<Fold>) {
    let items = question.parsed().module.items.iter();
    let mut imports = items.filter(|item| matches!(item.kind, ItemKind::Import(_)));
    if let Some(first) = imports.next() {
        folds.push(Fold {
            start: first.span.start,
            end: imports.next_back().unwrap_or(first).span.end,
            kind: Some("imports"),
        });
    }
}
