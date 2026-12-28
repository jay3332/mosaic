//! Habits from other languages.
//!
//! People and models bring the syntax they know. Where the meaning is clear, the parser reports it once, offers the
//! exact edit, and continues with the tree the fixed program would have.

mod arm;
mod block;
mod decl;
mod expr;
mod func;
mod import;
mod loops;
mod own;
mod stmt;
mod suffix;
mod types;
mod uses;
mod view;

use mosaic_base::diagnostic::{closest, one_letter_apart};
use mosaic_base::{Diagnostic, FixStatus, Span};

pub(super) use block::Stray;
pub(super) use expr::Leaving;

use super::Parser;
use crate::ast::{Block, Condition, ConditionPart, Expr, ExprKind, If, Stmt, StmtKind};
use crate::token::{Token, TokenKind as T};

/// `if cond { yes } else { no }`
pub(super) fn choice(span: Span, cond: Expr, yes: Expr, no: Expr) -> Expr {
    let block = |expr: Expr| Block {
        span: expr.span,
        stmts: vec![Stmt {
            span: expr.span,
            kind: StmtKind::Expr(expr),
        }],
    };
    Expr {
        span,
        kind: ExprKind::If(Box::new(If {
            cond: Condition {
                parts: vec![ConditionPart::Expr(cond)],
            },
            then: block(yes),
            or_else: Some(block(no)),
        })),
    }
}

impl Parser<'_> {
    /// Reports that `span` holds another language's word for `better`.
    #[cold]
    pub(super) fn keyword_mistake(&mut self, span: Span, better: &str) {
        self.other_word(FixStatus::Certain, span, better);
    }

    fn other_word(&mut self, status: FixStatus, span: Span, better: &str) {
        let word = self.slice(span);
        self.report(
            Diagnostic::error(
                "syntax.keyword",
                span,
                format!("`{word}` is written `{better}`"),
            )
            .fix(status, format!("write `{better}`"), span, better),
        );
    }

    /// At a name in front of another: reads a misspelled keyword as the one from `words` it resembles.
    #[cold]
    pub(super) fn misspelled(&mut self, words: &[T]) -> bool {
        let word = self.word();
        if !self.same_line_name(1) || word.len() < 3 {
            return false;
        }
        // `closest` takes a while, and allows this much difference at most.
        let limit = (word.len() / 3).max(1);
        let known = words
            .iter()
            .filter_map(|w| w.text())
            .filter(|w| w.len().abs_diff(word.len()) <= limit);
        let Some(better) = closest(word, known) else {
            return false;
        };
        // More than one wrong letter can also be a word of another language.
        let status = match one_letter_apart(word, better) {
            true => FixStatus::Certain,
            false => FixStatus::Likely,
        };
        self.other_word(status, self.tok.span, better);
        self.tok.kind = T::of_word(better);
        true
    }

    /// Reports the current token as another word for `kind` and reads it as `kind`.
    #[cold]
    pub(super) fn read_as(&mut self, kind: T) {
        self.keyword_mistake(self.tok.span, kind.text().unwrap_or_default());
        self.tok.kind = kind;
    }

    /// Reports the current word as meaningless and passes over it. The fix removes it with the space after it.
    pub(super) fn drop_word(&mut self, code: &'static str, message: String, note: Option<&str>) {
        self.drop_word_with(FixStatus::Certain, code, message, note);
    }

    /// The same for a word that says something which nothing here can say. Without it, the program would mean less than
    /// was written, so only somebody who looks can remove it.
    pub(super) fn drop_meaning(&mut self, code: &'static str, message: String, note: Option<&str>) {
        self.drop_word_with(FixStatus::Likely, code, message, note);
    }

    #[cold]
    fn drop_word_with(
        &mut self,
        status: FixStatus,
        code: &'static str,
        message: String,
        note: Option<&str>,
    ) {
        let span = self.tok.span;
        let end = self.nth_token(1).span.start.max(span.end);
        let edit = self.edit(span.start, end, "");
        let mut diagnostic = Diagnostic::error(code, span, message).fix_edits(
            status,
            format!("remove `{}`", self.word()),
            vec![edit],
        );
        if let Some(note) = note {
            diagnostic = diagnostic.note(note);
        }
        self.report(diagnostic);
        let newline = self.tok.newline_before;
        self.bump();
        // What follows now starts the line.
        self.tok.newline_before |= newline;
    }

    /// A hard keyword where a name belongs. All places with the same one are a single mistake.
    ///
    /// From here on the word is read as a name wherever it can only be meant as one.
    #[cold]
    pub(super) fn reserved_name(&mut self) -> crate::ast::Ident {
        let span = self.tok.span;
        let kind = self.tok.kind;
        if self.is_reserved_name(kind) {
            self.also_reserved(kind, span);
            return self.ident();
        }
        let word = self.word();
        self.report(
            Diagnostic::error(
                "syntax.reserved",
                span,
                format!("`{word}` is a keyword and can't be a name"),
            )
            .fix(
                FixStatus::Likely,
                format!("write `{word}_`"),
                span.at_end(),
                "_",
            ),
        );
        let reserved = (kind, self.diagnostics.len() - 1);
        self.naming.reserved.push(reserved);
        self.read_as_names();
        self.ident()
    }

    /// Makes names of the later tokens that are the same keyword as the current one and stand where only a value fits. Their
    /// places are added to the message about the word.
    #[cold]
    fn read_as_names(&mut self) {
        let kind = self.tok.kind;
        // The others can start a value or stand alone, so nothing tells which is meant.
        let is_clear = matches!(
            kind,
            T::Let
                | T::Var
                | T::For
                | T::In
                | T::Is
                | T::Import
                | T::Export
                | T::Struct
                | T::Enum
                | T::Trait
                | T::Extend
                | T::Const
                | T::Defer
        );
        if !is_clear || !self.naming.may_look(kind, false) {
            return;
        }
        let mut found = Vec::new();
        for i in self.pos + 1..self.tokens.len().saturating_sub(1) {
            if self.tokens[i].kind == kind
                && is_used_as_name(self.tokens[i - 1], self.tokens[i], self.tokens[i + 1])
            {
                self.tokens[i].kind = T::Ident;
                found.push(i);
            }
        }
        for i in found {
            self.naming.keywords.push((i, kind));
            self.also_reserved(kind, self.tokens[i].span);
        }
    }

    /// The name of a field, which is also behind the dot of its uses. There a keyword is no mistake by itself.
    #[cold]
    pub(super) fn reserved_field(&mut self) -> crate::ast::Ident {
        let kind = self.tok.kind;
        let name = self.reserved_name();
        if !self.naming.may_look(kind, true) {
            return name;
        }
        for i in 2..self.tokens.len() {
            let is_member = self.tokens[i].kind == kind
                && matches!(self.tokens[i - 1].kind, T::Dot | T::QuestionDot)
                && (self.tokens[i - 2].kind.is_name()
                    || matches!(self.tokens[i - 2].kind, T::RParen | T::RBracket));
            if is_member {
                self.also_reserved(kind, self.tokens[i].span);
            }
        }
        name
    }

    /// Whether a keyword was reported because it is used as a name.
    pub(super) fn is_reserved_name(&self, kind: T) -> bool {
        self.naming.reserved.iter().any(|(known, _)| *known == kind)
    }

    /// Adds a place to the message about a keyword that is used as a name.
    #[cold]
    pub(super) fn also_reserved(&mut self, kind: T, span: Span) {
        let edit = self.edit(span.end, span.end, "_");
        let mut reserved = self.naming.reserved.iter();
        if let Some((_, first)) = reserved.find(|(known, _)| *known == kind)
            && let Some(diagnostic) = self.diagnostics.get_mut(*first)
            && let Some(fix) = diagnostic.fixes.first_mut()
        {
            fix.edits.push(edit);
        }
    }

    /// Makes keywords again of the tokens that were read as names, for everybody who goes through the tokens.
    pub(super) fn restore_keywords(&mut self) {
        for (i, kind) in std::mem::take(&mut self.naming.keywords) {
            self.tokens[i].kind = kind;
        }
        // Some places were found in two ways.
        for (_, first) in std::mem::take(&mut self.naming.reserved) {
            let fixes = self.diagnostics.get_mut(first).map(|d| &mut d.fixes);
            for fix in fixes.into_iter().flatten() {
                fix.edits.sort_by_key(|e| e.span.start);
                fix.edits.dedup();
            }
        }
    }

    /// True if a `;` has to stand for the `,` here, in front of `next`: a `.` in the next line would go on with this
    /// statement, and `///` behind the comma would document what follows.
    fn needs_sign(&self, next: Token) -> bool {
        let rest = self.text[self.tok.span.end as usize..].trim_start_matches([' ', '\t']);
        next.newline_before && next.kind == T::Dot
            || next.kind != T::RBrace && rest.starts_with("///")
    }

    /// `,` where only `;` or a line break separates things, or where there is nothing to separate. Repeated in one
    /// block, it is one mistake.
    #[cold]
    pub(super) fn odd_comma(&mut self, group: usize) {
        let span = self.tok.span;
        let next = self.nth_token(1);
        let is_first = matches!(self.prev.kind, T::LBrace | T::Comma | T::Semi);
        let message = if is_first {
            "there is nothing in front of this comma"
        } else {
            "these are separated by `;` or line breaks, not by commas"
        };
        let is_last = is_first || next.newline_before || next.kind == T::RBrace;
        let (title, text) = if is_last && !self.needs_sign(next) {
            ("remove the commas", "")
        } else {
            ("write `;`", ";")
        };
        self.grouped(
            group,
            Diagnostic::error("syntax.separator", span, message).fix(
                FixStatus::Certain,
                title,
                span,
                text,
            ),
        );
        self.bump();
    }
}

/// Whether a keyword that only starts something, such as `extend`, stands where a value does, with the tokens next to it.
fn is_used_as_name(before: Token, word: Token, after: Token) -> bool {
    let ends = after.newline_before
        || matches!(
            after.kind,
            T::Eof
                | T::RParen
                | T::RBracket
                | T::RBrace
                | T::Comma
                | T::Semi
                | T::StrClose
                | T::Else
                | T::Is
        );
    let is_changed = matches!(
        after.kind,
        T::Eq | T::PlusEq | T::MinusEq | T::StarEq | T::SlashEq | T::PercentEq
    );
    let goes_on = matches!(
        after.kind,
        T::Dot
            | T::QuestionDot
            | T::QuestionQuestion
            | T::DotDot
            | T::DotDotLt
            | T::EqEq
            | T::NotEq
            | T::Lt
            | T::Le
            | T::Gt
            | T::Ge
            | T::Plus
            | T::Minus
            | T::Star
            | T::Slash
            | T::Percent
            | T::AmpAmp
            | T::PipePipe
    );
    let starts_statement =
        word.newline_before || matches!(before.kind, T::LBrace | T::Semi | T::FatArrow);
    if starts_statement {
        // `a` and in the next line `is .b` is a test.
        return is_changed
            || word.kind != T::Is && after.kind == T::Dot
            || word.kind == T::In && !word.newline_before && goes_on
            || before.kind != T::Semi && !word.newline_before && ends;
    }
    let wants_value = matches!(
        before.kind,
        T::LParen
            | T::LBracket
            | T::Comma
            | T::Colon
            | T::StrOpen
            | T::Eq
            | T::PlusEq
            | T::MinusEq
            | T::StarEq
            | T::SlashEq
            | T::PercentEq
            | T::EqEq
            | T::Not
            | T::NotEq
            | T::Lt
            | T::Le
            | T::Gt
            | T::Ge
            | T::Plus
            | T::Minus
            | T::Star
            | T::Slash
            | T::Percent
            | T::AmpAmp
            | T::PipePipe
            | T::QuestionQuestion
            | T::DotDot
            | T::DotDotLt
            | T::If
            | T::Match
            | T::While
            | T::In
            | T::Return
    );
    wants_value && (ends || goes_on || after.kind == T::LBrace)
}
