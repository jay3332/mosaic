//! Reporting mistakes and continuing after them.
//!
//! The aim is one diagnostic per mistake. A structural error is not reported at a token where one was reported
//! before or where skipping stopped ([`State::error_at`]), nor right after a literal the lexer has reported.
//! Skipping never leaves the innermost bracket. Whether a bracket is matched at all comes from a table that is
//! built at the first error.

use std::cell::OnceCell;

use mosaic_base::{Diagnostic, Edit, Fix, FixStatus, Span};

use super::Parser;
use super::pools::Pooled;
use crate::lexer::lex;
use crate::token::{Comment, CommentKind, Token, TokenKind as T};

/// No matching bracket.
const NO_PAIR: u32 = u32::MAX;

/// How many problems are kept for a file. Nobody reads more, and each takes hundreds of times as much memory as the
/// text that it is about.
pub(crate) const MAX_DIAGNOSTICS: usize = 10_000;

/// The longest message or title, in bytes. Some repeat what is in the source, which can be anything.
const MAX_MESSAGE: usize = 400;

/// Instead of the code of a diagnostic that nobody gets to see. It is taken out at the end, so that nothing has to move
/// for each of many.
const DROPPED: &str = "";

/// What error recovery remembers.
#[derive(Default)]
pub(super) struct State {
    /// Token at which the last structural error was reported or skipping stopped.
    pub(super) error_at: Option<usize>,
    /// For each bracket token, the index of its partner.
    pairs: Option<Vec<u32>>,
    /// Diagnostics that collect repeated mistakes: token identifying the group, code, index of the diagnostic.
    groups: Vec<(usize, &'static str, usize)>,
    /// How many bytes all fixes write.
    written: usize,
    /// How many diagnostics the lexer gave. They are the first.
    lexed: usize,
    /// Where the lines start, for those that are long.
    lines: OnceCell<Vec<u32>>,
    /// Some `{` of the file is never closed. Known with `pairs`.
    open_brace: bool,
    /// Whether some `}` in the file closes nothing.
    stray_brace: bool,
    /// Where a bracket starts that isn't closed, and where that was noticed.
    unclosed: Vec<(u32, u32)>,
    /// Where a `{` was expected first, since the last `}` that closed nothing.
    no_brace: Option<u32>,
    /// The start of the item in which too deep nesting was reported.
    deep_in: Option<usize>,
    /// The first token of the current item.
    pub(super) item: usize,
    /// Token of the innermost `{` whose statements are being read.
    pub(super) block: usize,
    /// Arguments found between braces that are still open.
    pub(super) strays: Vec<super::foreign::Stray>,
    /// Arguments found in blocks that belong to no view.
    pub(super) lost_strays: Vec<super::foreign::Stray>,
    /// Token of the `}` that closes a `namespace`.
    pub(super) namespace_end: Option<usize>,
    /// The name after the `,` of `let a = 1, b = 2`, and whether it can change.
    pub(super) let_again: Option<(usize, bool)>,
    /// The first and the last token of one line that should have been on a line of their own.
    pub(super) crowded: Option<(usize, usize)>,
    /// Where the name after `operator fun` starts, which is a sign here.
    pub(super) operator: Option<u32>,
    /// The last `,` after which a line ended that was read as a statement.
    pub(super) comma: Option<usize>,
    /// What follows at the top level is the rest of a list or map whose `[` is missing, which was said at its first entry.
    pub(super) is_in_list: bool,
    /// The last `e ?? return`.
    pub(super) leaving: Option<super::foreign::Leaving>,
    /// The second `|` of the last `|x: T| e`, which doesn't go on with the type.
    pub(super) closing_bar: Option<usize>,
    /// The token after the last block that stood on its own.
    pub(super) bare_block: Option<usize>,
    /// What to change in the `[T]` or `T[]` being read, for one diagnostic about all that are in it.
    pub(super) type_edits: Option<Vec<Edit>>,
    /// Token of the `)` after a view that was returned in parentheses.
    pub(super) view_end: Option<usize>,
    /// A loop with a label was reported, so `break` and `continue` can name it.
    pub(super) labels: bool,
    /// How many tags could not be converted to views.
    pub(super) broken_tags: u32,
    /// Words of other languages that the file declares or imports, once somebody asked.
    pub(super) own_words: OnceCell<Vec<&'static str>>,
    /// `>=` tokens whose `>` closed type arguments, with the original token.
    splits: Vec<(usize, Token)>,
}

/// The bracket that closes `kind`.
fn closing(kind: T) -> Option<T> {
    Some(match kind {
        T::LParen => T::RParen,
        T::LBracket => T::RBracket,
        T::LBrace => T::RBrace,
        T::StrOpen => T::StrClose,
        T::StrStart => T::StrEnd,
        _ => return None,
    })
}

/// True for tokens that end whatever is around them.
pub(super) fn is_closer(kind: T) -> bool {
    matches!(
        kind,
        T::RParen | T::RBracket | T::RBrace | T::StrClose | T::StrEnd | T::Eof
    )
}

impl Parser<'_> {
    /// True when an error here would only repeat an earlier one.
    pub(super) fn quiet(&self) -> bool {
        self.recovery.error_at == Some(self.pos) || self.prev.broken
    }

    /// Reports a structural error at the current token, unless it follows from an earlier one.
    pub(super) fn structural(&mut self, make: impl FnOnce(&Self) -> Diagnostic) {
        if !self.quiet() {
            let mut diagnostic = make(self);
            if self.at(T::AtSign)
                && matches!(diagnostic.code, "syntax.expected" | "syntax.unexpected")
            {
                let (code, message) = match self.is_annotation() {
                    true => ("syntax.attribute", super::annotation::PLACE),
                    false => ("syntax.character", "`@` has no meaning in Mosaic"),
                };
                diagnostic = Diagnostic::error(code, self.tok.span, message);
            }
            self.report(diagnostic);
        }
        self.recovery.error_at = Some(self.pos);
    }

    /// Reports a mistake that was understood, so that parsing continues as if it were not there.
    ///
    /// The diagnostic is the last one until the next is reported, also when there are more than are kept.
    pub(super) fn report(&mut self, mut diagnostic: Diagnostic) {
        shorten(&mut diagnostic.message);
        // Things inside of each other can each repeat all that is in them.
        for fix in &mut diagnostic.fixes {
            shorten(&mut fix.title);
            self.recovery.written += fix.edits.iter().map(|e| e.text.len()).sum::<usize>();
        }
        if self.recovery.written > 4 * self.text.len() + 0x1_0000 {
            diagnostic.fixes.clear();
        }
        if self.diagnostics.len() > MAX_DIAGNOSTICS {
            let is_error = self.diagnostics[MAX_DIAGNOSTICS].is_error();
            if is_error && !diagnostic.is_error() {
                return;
            }
            self.keep_diagnostics(MAX_DIAGNOSTICS);
        }
        self.diagnostics.push(diagnostic);
    }

    /// Asks before a fix is made after a bracket that isn't closed: what is there may be read as something else once it
    /// is, such as the next function as one inside of this one.
    pub(super) fn doubt_fixes(&mut self) {
        let mut regions = std::mem::take(&mut self.recovery.unclosed);
        if regions.is_empty() {
            return;
        }
        regions.sort_unstable();
        // The furthest end of all that start before a place.
        let mut last = 0;
        for (_, end) in &mut regions {
            last = last.max(*end);
            *end = last;
        }
        let within = |at: u32| {
            let before = regions.partition_point(|(start, _)| *start <= at);
            before > 0 && at < regions[before - 1].1
        };
        for diagnostic in &mut self.diagnostics {
            let reported_within = within(diagnostic.span.start);
            for fix in &mut diagnostic.fixes {
                // What moves up to the line of the bracket is reported below it.
                if fix.status == FixStatus::Certain
                    && (reported_within || fix.edits.iter().any(|e| within(e.span.start)))
                {
                    fix.status = FixStatus::Likely;
                }
            }
        }
    }

    /// Puts what was reported in the order of the source.
    pub(super) fn sort_diagnostics(&mut self) {
        let diagnostics = &mut self.diagnostics;
        diagnostics.retain(|d| d.code != DROPPED);
        for fix in diagnostics.iter_mut().flat_map(|d| &mut d.fixes) {
            keep_apart(fix, self.text, &self.tokens);
            if fix.status == FixStatus::Certain && loses_comment(fix, &self.comments) {
                fix.status = FixStatus::Likely;
            }
        }
        diagnostics.sort_by_key(|d| (d.span.start, d.span.end));
        if diagnostics.len() > MAX_DIAGNOSTICS
            && let Some(last) = diagnostics.last_mut()
        {
            let note =
                "There are more mistakes in this file, which come up when these are corrected.";
            last.notes.push(note.to_owned());
        }
    }

    /// Marks the current token so that errors at it are not reported.
    pub(super) fn hush(&mut self) {
        self.recovery.error_at = Some(self.pos);
    }

    /// "expected …, but found …"
    pub(super) fn expected(&mut self, what: &str) {
        self.structural(|p| {
            Diagnostic::error(
                "syntax.expected",
                p.here(),
                format!("expected {what}, but {}", p.found()),
            )
        });
    }

    /// Reports the current token, which is no member of the block that it stands in, also at the start of a line.
    pub(super) fn no_member(&mut self, what: &str) {
        self.structural(|p| {
            Diagnostic::error(
                "syntax.expected",
                p.tok.span,
                format!("expected {what}, but found {}", p.found_token()),
            )
        });
    }

    /// Where to point for something missing before the current token.
    pub(super) fn here(&self) -> Span {
        if self.tok.newline_before || self.at(T::Eof) {
            self.missing()
        } else {
            self.tok.span
        }
    }

    /// "found `x`", "the line ends", "the file ends"
    pub(super) fn found(&self) -> String {
        match self.tok.kind {
            T::Eof => "the file ends".to_owned(),
            _ if self.tok.newline_before && self.prev.kind != T::Eof => "the line ends".to_owned(),
            _ => format!("found {}", self.found_token()),
        }
    }

    fn found_token(&self) -> String {
        match self.tok.kind {
            T::StrStart => "a string".to_owned(),
            T::StrClose | T::StrEnd => self.tok.kind.describe().to_owned(),
            _ => {
                let text = self.word();
                if text.len() <= 40 && !text.contains('`') {
                    format!("`{text}`")
                } else {
                    self.tok.kind.describe().to_owned()
                }
            }
        }
    }

    /// Consumes `kind` or reports that it is missing.
    pub(super) fn expect(&mut self, kind: T) -> bool {
        if self.eat(kind) {
            return true;
        }
        self.expected(kind.describe());
        false
    }

    /// For the entry points that parse less than a file.
    pub(super) fn expect_end(&mut self) {
        if !self.at(T::Eof) {
            self.expected("the end");
        }
    }

    // Brackets.

    /// The partner of the bracket at `index`.
    pub(super) fn pair(&mut self, index: usize) -> Option<usize> {
        if self.recovery.pairs.is_none() {
            let pairs = match_brackets(&self.tokens);
            let mut all = self.tokens.iter().zip(&pairs);
            self.recovery.open_brace = all.any(|(t, p)| t.kind == T::LBrace && *p == NO_PAIR);
            let mut all = self.tokens.iter().zip(&pairs);
            self.recovery.stray_brace = all.any(|(t, p)| t.kind == T::RBrace && *p == NO_PAIR);
            self.recovery.pairs = Some(pairs);
        }
        let pairs = self.recovery.pairs.as_deref().unwrap_or_default();
        pairs
            .get(index)
            .filter(|i| **i != NO_PAIR)
            .map(|i| *i as usize)
    }

    /// True when the token at `index` closes a bracket that starts at `start` in the source.
    pub(super) fn closes(&mut self, index: usize, start: u32) -> bool {
        is_closer(self.tokens[index].kind)
            && self
                .pair(index)
                .is_some_and(|open| self.tokens[open].span.start == start)
    }

    /// Moves to a later token without reading what is between.
    fn jump(&mut self, to: usize) {
        self.pos = to;
        self.prev = self.tokens[to - 1];
        self.tok = self.tokens[to];
    }

    /// Skips the current token, and when it opens a bracket everything up to the closing one.
    pub(super) fn skip_one(&mut self) {
        if closing(self.tok.kind).is_some()
            && let Some(close) = self.pair(self.pos)
            && close > self.pos
        {
            self.jump(close);
        }
        self.bump();
    }

    /// Skips to the start of the next line, `;` or the end of the block. Always makes progress unless there.
    pub(super) fn skip_line(&mut self) {
        let start = self.pos;
        while !(matches!(
            self.tok.kind,
            T::RBrace | T::StrClose | T::StrEnd | T::Eof | T::Semi
        ) || (self.pos > start && self.tok.newline_before))
        {
            self.skip_one();
        }
        self.hush();
    }

    /// Skips to the next `,` or the end of the list.
    fn skip_to_separator(&mut self) {
        while !(self.at(T::Comma)
            || is_closer(self.tok.kind)
            || (self.tok.newline_before && self.nth(1) == T::Colon && self.tok.kind.is_word()))
        {
            self.skip_one();
        }
        self.hush();
    }

    /// Columns of white space before the first token of the line holding `offset`.
    pub(super) fn indent(&self, offset: u32) -> usize {
        let bytes = self.text.as_bytes();
        let near = (offset as usize).saturating_sub(256);
        let start = match bytes[near..offset as usize]
            .iter()
            .rposition(|b| *b == b'\n')
        {
            Some(i) => near + i + 1,
            None if near == 0 => 0,
            None => self.long_line(offset),
        };
        // No one indents by more, and many may ask for the same line.
        bytes[start..]
            .iter()
            .take(1_000)
            .take_while(|b| matches!(b, b' ' | b'\t'))
            .count()
    }

    /// Where the line starts that holds `offset`, which is far from its start.
    #[cold]
    fn long_line(&self, offset: u32) -> usize {
        let lines = self.recovery.lines.get_or_init(|| {
            let breaks = self.text.bytes().zip(1..);
            breaks
                .filter(|(b, _)| *b == b'\n')
                .map(|(_, i)| i)
                .collect()
        });
        let next = lines.partition_point(|start| *start <= offset);
        next.checked_sub(1).map_or(0, |line| lines[line] as usize)
    }

    /// At the start of a line, a declaration that can't be inside the bracket at `open`: that bracket was not closed.
    /// A declaration that is indented further than the bracket's line is misplaced instead.
    pub(super) fn at_outer_item(&mut self, open: usize) -> bool {
        if !self.tok.newline_before
            || !(self.starts_item()
                || self.starts_method()
                || self.recovery.block == open && self.starts_member())
        {
            return false;
        }
        let indent = self.indent(self.tokens[open].span.start);
        if self.indent(self.tok.span.start) > indent {
            return false;
        }
        match self.pair(open) {
            None => true,
            // A brace is missing in this file, and this one would close further left than its line starts.
            Some(close) => {
                let close = self.tokens[close];
                self.recovery.open_brace
                    && close.newline_before
                    && self.indent(close.span.start) < indent
            }
        }
    }

    /// True at `property a` and the like, which no block of statements can hold.
    #[inline]
    fn starts_member(&self) -> bool {
        self.tok.kind.is_contextual()
            && matches!(
                self.tok.kind,
                T::Property | T::Event | T::State | T::Computed | T::Consume | T::Mount | T::Watch
            )
            && self.declares()
    }

    /// True at `mutating func` and the like, which only stand in a type.
    #[inline]
    fn starts_method(&self) -> bool {
        matches!(self.tok.kind, T::Mutating | T::Static | T::Pure)
            && !self.nth_token(1).newline_before
            && matches!(
                self.nth(1),
                T::Func | T::Async | T::Mutating | T::Static | T::Const | T::Pure | T::Intrinsic
            )
    }

    /// Whether what follows is meant to be in braces, though the `{` in front of it is missing: lines that are indented
    /// further than this one, or a `}` on the same line that closes nothing in it.
    pub(super) fn lacks_brace(&mut self) -> bool {
        if is_closer(self.tok.kind) {
            return false;
        }
        if self.tok.newline_before {
            return self.indent(self.tok.span.start) > self.indent(self.prev.span.start);
        }
        let mut depth = 0u32;
        let mut close = None;
        for (i, token) in self.tokens.iter().enumerate().skip(self.pos).take(256) {
            match token.kind {
                _ if token.newline_before => return false,
                T::LParen | T::LBracket | T::LBrace | T::StrStart | T::StrOpen => depth += 1,
                T::RBrace if depth == 0 => {
                    close = Some(i);
                    break;
                }
                kind if is_closer(kind) => match depth.checked_sub(1) {
                    Some(less) => depth = less,
                    None => return false,
                },
                _ => {}
            }
        }
        let Some(close) = close else { return false };
        let Some(open) = self.pair(close) else {
            return true;
        };
        self.tokens
            .get(open + 1..=self.pos)
            .is_some_and(|between| between.iter().any(|t| t.newline_before))
    }

    /// The same after a function, which has no body in some places: then the indentation alone says nothing.
    pub(super) fn lacks_body(&mut self) -> bool {
        if self.starts_item() || self.starts_method() || self.starts_member() || !self.lacks_brace()
        {
            return false;
        }
        self.some_brace_is_missing()
    }

    /// Whether some `}` of the file closes nothing.
    pub(super) fn some_brace_is_missing(&mut self) -> bool {
        // This looks for all brackets.
        let _ = self.pair(self.pos);
        self.recovery.stray_brace
    }

    /// Reports that `what`, which begins with a `{`, isn't here. If only the `{` is missing, the rest is read with
    /// `read`, one line at a time.
    pub(super) fn no_brace(&mut self, what: &str, mut read: impl FnMut(&mut Self)) {
        if !self.lacks_brace() {
            self.expected(what);
            self.recovery.no_brace.get_or_insert(self.tok.span.start);
            return;
        }
        let one_line = !self.tok.newline_before;
        let line = self.indent(self.prev.span.start);
        let at = self.missing();
        let was_quiet = self.quiet();
        let found = self.found();
        self.hush();
        self.deeper(|p| {
            let outer = std::mem::replace(&mut p.ctx, super::Ctx::BLOCK);
            while !(is_closer(p.tok.kind)
                || p.tok.newline_before && (one_line || p.indent(p.tok.span.start) <= line))
            {
                if !p.eat(T::Semi) {
                    read(p);
                }
            }
            p.ctx = outer;
        });
        // Further left it closes something else.
        let closes = self.at(T::RBrace)
            && !(self.tok.newline_before && self.indent(self.tok.span.start) < line);
        if closes {
            self.bump();
        }
        if !was_quiet {
            let mut diagnostic = Diagnostic::error(
                "syntax.expected",
                at,
                format!("expected {what}, but {found}"),
            );
            if closes {
                diagnostic = diagnostic.fix(FixStatus::Likely, "add `{`", at, " {");
            }
            self.report(diagnostic);
        }
    }

    /// At a `}` that closes nothing. If a `{` was missing before it, all that is in between was read one level too far
    /// outside.
    pub(super) fn stray_brace(&mut self) {
        if let Some(start) = self.recovery.no_brace.take() {
            let region = (start, self.tok.span.start);
            self.recovery.unclosed.push(region);
        }
    }

    /// Reports that the bracket at `open` is not closed, which was noticed at the current token.
    pub(super) fn unclosed(&mut self, open: usize) {
        if self.quiet() {
            let start = self.tokens[open].span.start;
            self.recovery.unclosed.push((start, self.tok.span.start));
            return self.hush();
        }
        // Looking for the best explanation reads the whole item, so files with very many errors do without.
        let (culprit, count) = if self.diagnostics.len() < 64 {
            self.blame(open)
        } else {
            (open, 1)
        };
        let bracket = self.tokens[culprit];
        let noticed = self.tok.span.start;
        self.recovery.unclosed.push((bracket.span.start, noticed));
        let text = match bracket.kind {
            T::StrOpen => "${",
            T::Lt => "<",
            kind => kind.text().unwrap_or(""),
        };
        let close = match bracket.kind {
            T::LParen => ")",
            T::LBracket => "]",
            T::Lt => ">",
            _ => "}",
        };
        let mut diagnostic = Diagnostic::error(
            "syntax.unclosed",
            bracket.span,
            format!("this `{text}` is never closed"),
        );
        let at = self.missing();
        if bracket.kind == T::LBrace {
            let same_line = !self.text[bracket.span.end as usize..at.end as usize].contains('\n');
            let mut insert = String::new();
            let mut opens = vec![culprit];
            if count > 1 {
                opens = self.open_braces(culprit);
            }
            for open in opens.iter().rev() {
                if same_line {
                    insert.push_str(" }");
                } else {
                    insert.push('\n');
                    let indent = self.indent(self.tokens[*open].span.start);
                    insert.push_str(&indentation(indent));
                    insert.push('}');
                }
            }
            let (place, title) = if culprit == open || count > 1 {
                (at, "add the missing `}`".to_owned())
            } else {
                // The closing brace that was taken by the culprit belongs to a bracket further out.
                let place = self
                    .pair(culprit)
                    .map_or(at, |close| self.tokens[close - 1].span.at_end());
                (place, "add the missing `}`".to_owned())
            };
            if place != at {
                diagnostic =
                    diagnostic.label(place, "the indentation says that it ends here".to_owned());
            } else if !self.at(T::Eof) {
                diagnostic = diagnostic.label(self.tok.span, "found this instead");
            }
            diagnostic = diagnostic.fix(FixStatus::Likely, title, place, insert);
        } else {
            if !self.at(T::Eof) {
                diagnostic = diagnostic.label(self.here(), format!("expected `{close}` here"));
            }
            diagnostic = diagnostic.fix(FixStatus::Likely, format!("add `{close}`"), at, close);
        }
        self.report(diagnostic);
        self.hush();
    }

    /// Finds the brace that is really missing its partner. When a `}` starts a line and is indented less than the
    /// line of the `{` it closes, that `{` was left open. Otherwise it is `open` itself, and the second
    /// result counts how many are open around it.
    fn blame(&mut self, open: usize) -> (usize, usize) {
        if self.tokens[open].kind != T::LBrace {
            return (open, 1);
        }
        let first = self.recovery.item.min(open);
        for close in first..self.pos {
            let token = self.tokens[close];
            if token.kind == T::RBrace
                && token.newline_before
                && let Some(start) = self.pair(close)
                && start >= first
                && self.indent(token.span.start) < self.indent(self.tokens[start].span.start)
            {
                return (start, 1);
            }
        }
        (open, self.open_braces(open).len())
    }

    /// The braces that are open at the current token, from the outermost in this item to `innermost`.
    fn open_braces(&mut self, innermost: usize) -> Vec<usize> {
        let mut open = Vec::new();
        for i in self.recovery.item..=innermost {
            if self.tokens[i].kind == T::LBrace && self.pair(i).is_none_or(|c| c >= self.pos) {
                open.push(i);
            }
        }
        open
    }

    // Lists.

    /// Parses `( item, item, … )` or the same with other brackets, starting at the opening one.
    pub(super) fn list<R: Pooled>(
        &mut self,
        what: &str,
        mut item: impl FnMut(&mut Self) -> Option<R>,
    ) -> Vec<R> {
        let open = self.pos;
        let Some(close) = closing(self.tok.kind) else {
            return Vec::new();
        };
        self.bump();
        let ctx = super::Ctx {
            pattern: self.ctx.pattern,
            ..super::Ctx::PAREN
        };
        let outer = std::mem::replace(&mut self.ctx, ctx);
        let start = self.pool::<R>().len();
        loop {
            if self.tok.kind == close {
                self.bump();
                break;
            }
            if self.at(T::Comma) {
                self.expected(&format!("{what} before the comma"));
                self.bump();
                continue;
            }
            if is_closer(self.tok.kind) || self.leaves_list(open) {
                self.unclosed(open);
                break;
            }
            let before = self.pos;
            if let Some(value) = self.beside(&mut item) {
                self.pool().push(value);
            }
            if self.at(T::Comma) {
                self.bump();
            } else if self.tok.kind != close && !self.separator(open, before, what) {
                break;
            }
        }
        self.ctx = outer;
        self.take_from(start)
    }

    /// True at a line that starts with something no list can hold.
    fn leaves_list(&mut self, open: usize) -> bool {
        self.tok.newline_before
            && (matches!(
                self.tok.kind,
                T::Let
                    | T::Var
                    | T::Return
                    | T::While
                    | T::For
                    | T::Break
                    | T::Continue
                    | T::Defer
                    | T::Import
                    | T::Export
                    | T::Struct
                    | T::Enum
                    | T::Trait
                    | T::Extend
                    | T::Func
            ) || self.at_loose_member() && self.pair(open).is_none()
                || self.at_outer_item(open)
                || self.at_next_field(open))
    }

    /// True at `b:` on a new line after `a: (`, whose bracket is not closed: another field, not a part of the tuple.
    fn at_next_field(&mut self, open: usize) -> bool {
        self.nth(1) == T::Colon
            && self.tok.kind.is_word()
            && open > 0
            && self.tokens[open].kind == T::LParen
            && self.tokens[open - 1].kind == T::Colon
            && self.pair(open).is_none()
    }

    /// After an item that is not followed by `,` or the closing bracket. False when the list ends here.
    fn separator(&mut self, open: usize, before: usize, what: &str) -> bool {
        if self.pos == before {
            self.expected(what);
            self.skip_one();
            self.skip_to_separator();
            self.eat(T::Comma);
            return true;
        }
        if is_closer(self.tok.kind) {
            self.unclosed(open);
            return false;
        }
        if self.tok.newline_before && (self.prev.broken || self.pair(open).is_none()) {
            self.unclosed(open);
            return false;
        }
        if self.pair(open).is_none() && self.at(T::LBrace) {
            self.unclosed(open);
            return false;
        }
        if !self.quiet() && (self.starts_operand() || self.tok.kind.is_word()) {
            let at = self.missing();
            // The certain ones and the others are two groups, because each has one fix.
            let (status, group) = if self.starts_element(open) {
                (FixStatus::Certain, open)
            } else {
                (FixStatus::Likely, usize::MAX - open)
            };
            self.grouped(
                group,
                Diagnostic::error(
                    "syntax.missing_comma",
                    self.tok.span,
                    format!("a comma is missing before {}", self.found_text()),
                )
                .fix(status, "add the comma", at, ","),
            );
            return true;
        }
        if self.at(T::Semi) && !is_closer(self.nth(1)) {
            let span = self.tok.span;
            self.grouped(
                open,
                Diagnostic::error(
                    "syntax.separator",
                    span,
                    "what is between brackets is separated by commas",
                )
                .fix(FixStatus::Certain, "write `,`", span, ","),
            );
            self.bump();
            return true;
        }
        self.structural(|p| {
            Diagnostic::error(
                "syntax.unexpected",
                p.tok.span,
                format!("{} doesn't belong here", p.found_text()),
            )
        });
        self.skip_to_separator();
        self.eat(T::Comma);
        true
    }

    /// True when the current token, after an item of the list at `open`, can only be the start of another one. Elsewhere
    /// it can also be a word of another language, or a second value where one belongs.
    fn starts_element(&self, open: usize) -> bool {
        let is_literal = |kind| matches!(kind, T::Number | T::Str | T::True | T::False);
        let next = self.nth_token(1);
        self.tok.newline_before
            || next.kind == T::Colon
            || self.at(T::On) && next.kind.is_name()
            || self.tokens[open].kind == T::LBracket
                && is_literal(self.tok.kind)
                && is_literal(self.prev.kind)
    }

    /// The current token in backticks, or a description when it is long.
    pub(super) fn found_text(&self) -> String {
        let text = self.word();
        if self.tok.kind == T::StrStart
            || text.len() > 40
            || text.contains(['`', '\n'])
            || text.is_empty()
        {
            self.tok.kind.describe().to_owned()
        } else {
            format!("`{text}`")
        }
    }

    /// Reports a mistake that tends to be repeated: later ones in the same group only add their edits to the fix of
    /// the first.
    pub(super) fn grouped(&mut self, group: usize, diagnostic: Diagnostic) {
        let known = self
            .recovery
            .groups
            .iter()
            .rev()
            .take(16)
            .find(|(g, code, _)| *g == group && *code == diagnostic.code)
            // It may have been dropped, and needs another one then.
            .filter(|(_, code, index)| {
                (self.diagnostics.get(*index)).is_some_and(|d| d.code == *code)
            })
            .map(|(_, _, index)| *index);
        match known {
            Some(index) => {
                let edits = diagnostic.fixes.into_iter().flat_map(|f| f.edits);
                if let Some(fix) = self.diagnostics[index].fixes.first_mut() {
                    fix.edits.extend(edits);
                }
            }
            None => {
                let code = diagnostic.code;
                self.report(diagnostic);
                let index = self.diagnostics.len() - 1;
                self.recovery.groups.push((group, code, index));
            }
        }
    }

    /// Makes the fix of the diagnostic with this group and code one that somebody has to look at.
    #[cold]
    pub(super) fn only_likely(&mut self, group: usize, code: &str) {
        let mut groups = self.recovery.groups.iter().rev();
        if let Some((_, _, index)) = groups.find(|(g, c, _)| *g == group && *c == code)
            && let Some(diagnostic) = self.diagnostics.get_mut(*index)
        {
            for fix in &mut diagnostic.fixes {
                fix.status = FixStatus::Likely;
            }
        }
    }

    /// Puts what the lexer reported in the order of the source, to find it there.
    pub(super) fn expect_lexed(&mut self) {
        self.diagnostics.sort_by_key(|d| d.span.start);
        self.recovery.lexed = self.diagnostics.len();
    }

    /// Forgets what the lexer reported between `start` and `end`, which turned out to be in another notation: all with
    /// this code, if there is one.
    #[cold]
    pub(super) fn drop_lexed(&mut self, start: u32, end: u32, code: Option<&str>) {
        let count = self.recovery.lexed.min(self.diagnostics.len());
        let lexed = &mut self.diagnostics[..count];
        let first = lexed.partition_point(|d| d.span.start < start);
        for diagnostic in lexed[first..].iter_mut().take_while(|d| d.span.start < end) {
            if diagnostic.span.end <= end && code.is_none_or(|code| diagnostic.code == code) {
                diagnostic.code = DROPPED;
            }
        }
    }

    /// Forgets the diagnostics after the first `known` that `which` says. All others keep their places, because groups
    /// know them by those.
    #[cold]
    pub(super) fn drop_since(&mut self, known: usize, which: impl Fn(&Diagnostic) -> bool) {
        for diagnostic in &mut self.diagnostics[known..] {
            if which(diagnostic) {
                diagnostic.code = DROPPED;
            }
        }
    }

    /// Forgets all but the first `count` diagnostics.
    #[cold]
    pub(super) fn keep_diagnostics(&mut self, count: usize) {
        self.diagnostics.truncate(count);
        // They are in the order of their diagnostics.
        let groups = &mut self.recovery.groups;
        while groups.pop_if(|(_, _, index)| *index >= count).is_some() {}
        self.naming.reserved.retain(|(_, index)| *index < count);
    }

    // Depth.

    /// Reports too deep nesting and skips what is nested.
    #[cold]
    pub(super) fn too_deep(&mut self) {
        self.report_too_deep();
        if !is_closer(self.tok.kind) {
            self.skip_one();
        }
        self.hush();
    }

    /// Once per item.
    #[cold]
    pub(super) fn report_too_deep(&mut self) {
        if self.recovery.deep_in == Some(self.recovery.item) {
            return;
        }
        self.recovery.deep_in = Some(self.recovery.item);
        self.report(
            Diagnostic::error(
                "syntax.too_deep",
                self.tok.span,
                format!("this is nested more than {} levels deep", super::MAX_DEPTH),
            )
            .note("Give parts of it names with `let`, or move them into functions or components."),
        );
    }

    // Tokens that mean two things.

    /// At `>=` after type arguments: consumes the `>` and leaves `=`.
    pub(super) fn split_ge(&mut self) {
        let whole = self.tok;
        self.recovery.splits.push((self.pos, whole));
        let (start, end) = (whole.span.start, whole.span.end);
        self.prev = Token {
            kind: T::Gt,
            span: Span::new(self.file, start, start + 1),
            ..whole
        };
        self.tok = Token {
            kind: T::Eq,
            newline_before: false,
            broken: false,
            span: Span::new(self.file, start + 1, end),
        };
        self.tokens[self.pos] = self.tok;
    }

    /// Puts the `>` of every split `>=` back into the token list.
    pub(super) fn restore_split_tokens(&mut self) {
        if self.recovery.splits.is_empty() {
            return;
        }
        let mut splits = self.recovery.splits.iter().peekable();
        let mut out = Vec::with_capacity(self.tokens.len() + self.recovery.splits.len());
        for (i, token) in self.tokens.iter().enumerate() {
            if let Some((_, whole)) = splits.next_if(|(at, _)| *at == i) {
                out.push(Token {
                    kind: T::Gt,
                    span: Span::new(self.file, whole.span.start, whole.span.start + 1),
                    ..*whole
                });
            }
            out.push(*token);
        }
        self.tokens = out;
    }

    /// Makes an edit.
    pub(super) fn edit(&self, start: u32, end: u32, text: impl Into<String>) -> Edit {
        debug_assert!(start <= end, "an edit ends before it starts");
        Edit {
            span: Span::new(self.file, start, end),
            text: text.into(),
        }
    }
}

/// White space for a new line. Sources may have lines that begin with a million spaces, and a fix may have many lines.
pub(super) fn indentation(columns: usize) -> String {
    " ".repeat(columns.min(80))
}

/// Cuts a message off that is too long to be read.
fn shorten(message: &mut String) {
    if message.len() <= MAX_MESSAGE {
        return;
    }
    let end = (0..=MAX_MESSAGE).rfind(|i| message.is_char_boundary(*i));
    message.truncate(end.unwrap_or(0));
    message.push('…');
    if message.matches('`').count() % 2 == 1 {
        message.push('`');
    }
}

/// Puts a space where a fix would make one word of two, because there was a sign between them and no space:
/// `return!a?b:c` starts with `return if` then, and not with `returnif`.
fn keep_apart(fix: &mut Fix, text: &str, tokens: &[Token]) {
    let is_word = |c: Option<char>| c.is_some_and(|c| c == '_' || c.is_alphanumeric());
    let before = |at: u32| text[..at as usize].chars().next_back();
    let after = |at: u32| text[at as usize..].chars().next();
    // In a word or in the text of a string, where nobody wants another space.
    let is_inside = |at: u32| {
        let token = tokens.get(tokens.partition_point(|t| t.span.end <= at));
        is_word(before(at)) && is_word(after(at))
            || token.is_some_and(|t| t.span.start < at && matches!(t.kind, T::Str | T::StrText))
    };
    fix.edits.sort_by_key(|e| (e.span.start, e.span.end));
    // The end of what is written so far, and where that ends in the source.
    let (mut last, mut end) = (None, 0);
    for at in 0..fix.edits.len() {
        let next = fix.edits.get(at + 1).map(|e| e.span.start);
        let Edit { span, text: new } = &mut fix.edits[at];
        if span.start > end {
            last = before(span.start);
        }
        // `my-name` becomes `my_name`.
        if is_word(last) && is_word(new.chars().next()) && new != "_" && !is_inside(span.start) {
            new.insert(0, ' ');
        }
        last = new.chars().next_back().or(last);
        end = span.end;
        // To take away a space or something that nobody sees is meant to join.
        let old = &text[span.start as usize..end as usize];
        let joins = new == "_" || new.is_empty() && !old.contains(|c: char| c.is_ascii_graphic());
        let is_one = is_word(last) && is_word(after(end)) && !is_inside(end);
        // `f()?` and `??` after it.
        let is_sign = new.ends_with('?') && after(end) == Some('?');
        if next != Some(end) && !joins && (is_one || is_sign) {
            new.push(' ');
            last = Some(' ');
        }
    }
}

/// Whether a fix takes a comment away, or puts something behind one that goes up to the end of its line. Such a fix
/// can be right all the same, but nobody should have to look for what they have written.
fn loses_comment(fix: &Fix, comments: &[Comment]) -> bool {
    // How many there are, and how long they are together: one that is as long as before has swallowed nothing.
    let size = |comments: &[Comment]| (comments.len(), comments.iter().map(|c| c.span.len()).sum());
    let add = |a: (usize, u32), b: (usize, u32)| (a.0 + b.0, a.1 + b.1);
    let mut covered = (0, 0);
    for Edit { span, text } in &fix.edits {
        let first = comments.partition_point(|c| c.span.start < span.start);
        let end = comments.partition_point(|c| c.span.end <= span.end);
        covered = add(covered, size(&comments[first..end.max(first)]));
        let before = first.checked_sub(1).map(|at| comments[at]);
        if before.is_some_and(|c| c.kind != CommentKind::Block && c.span.end == span.start)
            && !(span.is_empty() && text.is_empty() || text.starts_with(['\n', '\r']))
        {
            return true;
        }
    }
    if covered.0 == 0 {
        return false;
    }
    let written = fix
        .edits
        .iter()
        .map(|e| size(&lex(e.span.file, &e.text).comments));
    written.fold((0, 0), add) != covered
}

/// Matches brackets, tolerating errors: `}` closes the nearest `{` and abandons what is open inside it, other
/// closers match only what is directly open.
fn match_brackets(tokens: &[Token]) -> Vec<u32> {
    let mut pairs = vec![NO_PAIR; tokens.len()];
    let mut stack: Vec<usize> = Vec::new();
    // Positions in `stack` of braces, interpolations and strings.
    let mut strong: Vec<usize> = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        match token.kind {
            T::LParen | T::LBracket => stack.push(i),
            T::LBrace | T::StrOpen | T::StrStart => {
                strong.push(stack.len());
                stack.push(i);
            }
            T::RParen | T::RBracket => {
                let matches = |at: Option<usize>| {
                    at.is_some_and(|at| closing(tokens[stack[at]].kind) == Some(token.kind))
                };
                let floor = strong.last().map_or(0, |s| s + 1);
                let top = stack.len().checked_sub(1).filter(|t| *t >= floor);
                let below = stack.len().checked_sub(2).filter(|t| *t >= floor);
                let found = if matches(top) {
                    top
                } else if matches(below) {
                    below
                } else {
                    None
                };
                if let Some(at) = found {
                    pairs[i] = stack[at] as u32;
                    pairs[stack[at]] = i as u32;
                    stack.truncate(at);
                }
            }
            T::RBrace => {
                if let Some(at) = strong.last().copied()
                    && tokens[stack[at]].kind == T::LBrace
                {
                    strong.pop();
                    pairs[i] = stack[at] as u32;
                    pairs[stack[at]] = i as u32;
                    stack.truncate(at);
                }
            }
            T::StrClose | T::StrEnd => {
                while let Some(at) = strong.pop() {
                    let open = stack[at];
                    stack.truncate(at);
                    if closing(tokens[open].kind) == Some(token.kind) {
                        pairs[i] = open as u32;
                        pairs[open] = i as u32;
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    pairs
}
