//! What becomes tidy when somebody types a `}`: the thing that it closes, and nothing around it.
//!
//! The formatter says how the whole item should look, but what is around the thing can be written in another way, and a
//! part of the changes between the two texts is only right together with the others. So the texts aren't compared by
//! lines here. Both are cut into the same pieces, which are their tokens and comments, and the closed thing takes over
//! what stands between its pieces. Whatever is around it, no piece can get lost or come twice.

use mosaic_base::{Edit, FileId, Severity, Span};
use mosaic_syntax::ast::Item;
use mosaic_syntax::format::format_range;
use mosaic_syntax::token::TokenKind;
use mosaic_syntax::tree::Tree;
use mosaic_syntax::{Parsed, parse};

use crate::walk::{Node, around};

#[cfg(test)]
mod tests;

/// The text with what ends at `closing` made tidy. `None` if that can't be done without changing the program.
pub fn closed(text: &str, parsed: &Parsed, closing: Span) -> Option<String> {
    // Only an item without mistakes: what is around can be half finished.
    let edit = format_range(text, closing.start..closing.end).ok()??;
    let whole = applied(text, &edit);
    let formatted = parse(FileId::default(), &whole);
    let old = Pieces::of(text, parsed);
    let new = Pieces::of(&whole, &formatted);
    let pairs = old.pairs(&new)?;

    let last = old.at(closing.start)?;
    let first = old.at(beginning(parsed, closing))?;
    let line = old.line_of(first);
    // The first line gets the indentation of the formatter only if it begins in the same way there.
    let same_line = pairs[line.first].filter(|at| old.leads(line.first) && new.leads(*at));
    let indent = match same_line {
        Some(at) => new.line_of(at).indent,
        None => line.indent,
    };
    let mut out = String::with_capacity(text.len() + whole.len() / 8);
    out.push_str(&text[..line.start]);
    out.push_str(indent);
    out.push_str(&text[line.start + line.indent.len()..old.list[first].start]);

    // The rest moves with it.
    let mut before: Option<usize> = None;
    let mut shift = 0;
    for (at, pair) in (first..=last).zip(&pairs[first..=last]) {
        let Some(pair) = *pair else { continue };
        match before {
            Some(before) => {
                let gap = &whole[new.list[before].end..new.list[pair].start];
                push_moved(&mut out, gap, shift);
            }
            None => shift = indent.len() as isize - new.line_of(pair).indent.len() as isize,
        }
        // A string of several lines moves with the code, which only the formatter knows how to do.
        out.push_str(match shift {
            0 => new.text_of(pair),
            _ => old.text_of(at),
        });
        before = Some(pair);
    }
    out.push_str(&text[closing.end as usize..]);

    let again = parse(FileId::default(), &out);
    let result = Pieces::of(&out, &again);
    let is_same = old.pairs(&result).is_some() && is_same(parsed, &again, closing);
    is_same.then_some(out)
}

/// Where something begins that ends with a brace: a view, a loop, or an `if` with all that is before its last `else`.
fn beginning(parsed: &Parsed, closing: Span) -> u32 {
    let path = around(&parsed.module, closing);
    let ending = path.iter().filter_map(Node::span);
    let ending = ending.filter(|span| span.end == closing.end);
    ending.map(|span| span.start).min().unwrap_or(closing.start)
}

/// Whether the item around a place says the same in both, and everything else is still there.
fn is_same(old: &Parsed, new: &Parsed, place: Span) -> bool {
    let errors = |parsed: &Parsed| {
        let all = parsed.diagnostics.iter();
        all.filter(|found| found.severity == Severity::Error)
            .count()
    };
    let (old_items, new_items) = (&old.module.items, &new.module.items);
    let is_around = |item: &Item| item.span.start <= place.start && place.end <= item.span.end;
    let Some(at) = old_items.iter().position(is_around) else {
        return false;
    };
    let tree = |item: &Item| Tree::from(item).to_string();
    old_items.len() == new_items.len()
        && errors(old) == errors(new)
        && tree(&old_items[at]) == tree(&new_items[at])
}

/// The text after a change.
fn applied(text: &str, edit: &Edit) -> String {
    let (start, end) = (edit.span.start as usize, edit.span.end as usize);
    format!("{}{}{}", &text[..start], edit.text, &text[end..])
}

/// Adds what stands between two pieces, with the next line `shift` columns further to the right.
fn push_moved(out: &mut String, gap: &str, shift: isize) {
    let Some(at) = gap.rfind('\n') else {
        return out.push_str(gap);
    };
    let (breaks, line) = gap.split_at(at + 1);
    let code = line.trim_start_matches(' ');
    let indent = (line.len() - code.len()) as isize + shift;
    out.push_str(breaks);
    out.push_str(&" ".repeat(indent.max(0) as usize));
    out.push_str(code);
}

/// What the formatter takes away where nobody needs it: `(x) => x`, and `on drag(x) => { … }`.
fn can_be_left_out(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::LParen | TokenKind::RParen | TokenKind::FatArrow
    )
}

/// A token, a comment, or a whole string with the values in it.
#[derive(Clone, Copy)]
struct Piece {
    /// `None` for a comment.
    kind: Option<TokenKind>,
    start: usize,
    end: usize,
}

/// A text in pieces. `,` and `;` count as what is between them, because the formatter adds and removes both.
struct Pieces<'a> {
    text: &'a str,
    list: Vec<Piece>,
}

/// A line of the text.
struct Line<'a> {
    start: usize,
    /// The white space that it begins with.
    indent: &'a str,
    /// The first piece that begins in it.
    first: usize,
}

impl<'a> Pieces<'a> {
    fn of(text: &'a str, parsed: &Parsed) -> Self {
        let mut list: Vec<Piece> = Vec::with_capacity(parsed.tokens.len());
        let mut comments = parsed.comments.iter().peekable();
        let mut strings = 0u32;
        let mut push = |kind, span: Span| {
            let (start, end) = (span.start as usize, span.end as usize);
            list.push(Piece { kind, start, end });
        };
        let mut string = Span::default();
        for token in &parsed.tokens {
            while let Some(comment) = comments.next_if(|c| c.span.start < token.span.start) {
                if strings == 0 {
                    push(None, comment.span);
                }
            }
            match token.kind {
                TokenKind::StrStart => {
                    if strings == 0 {
                        string = token.span;
                    }
                    strings += 1;
                }
                TokenKind::StrEnd => {
                    strings = strings.saturating_sub(1);
                    if strings == 0 {
                        string.end = token.span.end;
                        push(Some(TokenKind::StrStart), string);
                    }
                }
                TokenKind::Comma | TokenKind::Semi | TokenKind::Eof => {}
                kind if strings == 0 => push(Some(kind), token.span),
                _ => {}
            }
        }
        Self { text, list }
    }

    fn text_of(&self, at: usize) -> &'a str {
        &self.text[self.list[at].start..self.list[at].end]
    }

    /// The piece that begins at an offset.
    fn at(&self, offset: u32) -> Option<usize> {
        let found = self
            .list
            .binary_search_by_key(&(offset as usize), |p| p.start);
        found.ok()
    }

    /// The line in which a piece begins.
    fn line_of(&self, at: usize) -> Line<'a> {
        let offset = self.list[at].start;
        let start = self.text[..offset].rfind('\n').map_or(0, |at| at + 1);
        let line = &self.text[start..offset];
        Line {
            start,
            indent: &line[..line.len() - line.trim_start_matches([' ', '\t']).len()],
            first: self.list.partition_point(|piece| piece.start < start),
        }
    }

    /// Whether a piece is the first thing in its line.
    fn leads(&self, at: usize) -> bool {
        let line = self.line_of(at);
        line.start + line.indent.len() == self.list[at].start
    }

    /// The same pieces in another text, or `None` if it has others. What is left out there has no pair.
    fn pairs(&self, other: &Self) -> Option<Vec<Option<usize>>> {
        let mut out = Vec::with_capacity(self.list.len());
        let mut next = 0;
        for (at, piece) in self.list.iter().enumerate() {
            if next < other.list.len() && self.is_same(at, other, next) {
                out.push(Some(next));
                next += 1;
            } else if piece.kind.is_some_and(can_be_left_out) {
                out.push(None);
            } else {
                return None;
            }
        }
        (next == other.list.len()).then_some(out)
    }

    fn is_same(&self, at: usize, other: &Self, to: usize) -> bool {
        let kind = self.list[at].kind;
        let (a, b) = (self.text_of(at), other.text_of(to));
        kind == other.list[to].kind
            && match kind {
                // The lines and the values in it can move. What it says is compared with the tree.
                Some(TokenKind::Str | TokenKind::StrStart) => true,
                None => a == b || a.replace("\r\n", "\n") == b.replace("\r\n", "\n"),
                // `0xFF` is written as `0xff`, and `#FFF` as `#fff`.
                Some(TokenKind::Number | TokenKind::Color) => a.eq_ignore_ascii_case(b),
                Some(_) => a == b,
            }
    }
}
