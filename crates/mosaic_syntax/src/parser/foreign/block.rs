//! What stands in a block but belongs elsewhere: arguments, handlers, members and declarations; and blocks without
//! braces.

use mosaic_base::{Diagnostic, FixStatus, Span};

use super::super::component::Owner;
use super::super::recover::{indentation, is_closer};
use super::super::{Ctx, Parser};
use crate::ast::{Arg, ArgKind, Block, Stmt, StmtKind, Use};
use crate::token::TokenKind as T;

/// An argument written between the braces of a view instead of its parentheses.
pub(in super::super) struct Stray {
    /// Token of the `{` around it.
    block: usize,
    /// What it sets or handles.
    name: Span,
    /// All of it, with a comma after it.
    span: Span,
    /// What follows on the line and is no statement of its own, as in `padding: 8px 16px`. Nothing moves then, because it
    /// would stay behind.
    behind: Option<Span>,
    /// How it is written as an argument.
    text: String,
    arg: Arg,
}

impl Parser<'_> {
    // Arguments.

    /// At the start of a statement: true for `name: value`, `on click => …`, `use T` and `set a = b`.
    #[inline]
    pub(in super::super) fn at_stray_arg(&self) -> bool {
        match self.nth(1) {
            T::Colon => self.tok.kind.is_name() && self.at_stray_value(),
            kind if kind.is_word() => match self.tok.kind {
                T::On => {
                    !self.nth_token(1).newline_before
                        && matches!(
                            self.nth(2),
                            T::FatArrow | T::LBrace | T::LParen | T::Colon | T::Eof | T::RBrace
                        )
                }
                T::Use => self.same_line_name(1),
                T::Set => self.same_line_name(1) && self.nth(2) == T::Eq,
                T::When => self.at_prefix(),
                _ => false,
            },
            _ => false,
        }
    }

    /// At a name with `:` after it: false for `x := 1` and `x: int = 1`.
    fn at_stray_value(&self) -> bool {
        let value = self.nth_token(2);
        !self.nth_token(1).newline_before
            && !matches!(value.kind, T::Eq | T::Colon)
            && !self
                .scan_type(self.pos + 2, 0)
                .is_some_and(|end| self.tokens[end].kind == T::Eq)
    }

    /// Reads an argument in a statement's place. Whoever parses the view around it reports it.
    #[cold]
    pub(in super::super) fn stray_arg(&mut self) -> Option<Stmt> {
        if self.at(T::When) && !self.when_has_styles() {
            // `when`, a conditional in other languages, or a `match` with arrows, from Kotlin.
            let start = self.tok.span.start;
            let has_arms = self.when_has_arms();
            if has_arms {
                self.read_as(T::Match);
            } else if !self.views_in_rule() {
                self.read_as(T::If);
            }
            let expr = match has_arms {
                true => self.match_expr(),
                false => self.if_expr(),
            };
            return Some(Stmt {
                span: self.span_from(start),
                kind: StmtKind::Expr(expr),
            });
        }
        if self.same_line() && self.args_behind_view() {
            return None;
        }
        let start = self.tok.span.start;
        let block = self.recovery.block;
        let (name, arg, text) = self.loose_arg()?;
        if matches!(self.tok.kind, T::Comma | T::Semi) {
            self.bump();
        }
        let behind = self.rest_of_line();
        let span = self.span_from(start);
        self.recovery.strays.push(Stray {
            block,
            name,
            span,
            behind,
            text,
            arg,
        });
        None
    }

    /// At an argument in a statement's place: what it sets or handles, the argument, and how it is written in parentheses.
    pub(super) fn loose_arg(&mut self) -> Option<(Span, Arg, String)> {
        let start = self.tok.span.start;
        let mut name = self.tok.span;
        if self.at(T::Set) {
            self.bump();
            name = self.tok.span;
            let ident = self.ident();
            self.bump();
            let from = self.tok.span.start;
            let mode = self.arg_mode();
            let value = self.beside(|p| p.expr_after("`=`"));
            let span = self.span_from(start);
            let end = span.end.max(from);
            let text = format!(
                "{}: {}",
                ident.name,
                &self.text[from as usize..end as usize]
            );
            let kind = ArgKind::Value {
                name: Some(ident),
                mode,
                value,
            };
            return Some((name, Arg { span, kind }, text));
        }
        if matches!(self.tok.kind, T::On | T::Use) {
            name.end = self.nth_token(1).span.end;
        }
        let block = self.recovery.block;
        let ctx = std::mem::replace(&mut self.ctx, Ctx::BLOCK);
        let arg = self.beside(|p| p.arg(block));
        self.ctx = ctx;
        let arg = arg?;
        let text = match &arg.kind {
            // `use Night`, where this file has a theme with this name.
            ArgKind::Use(used) if self.is_declared(&[T::Theme], used_name(used)) => {
                format!("theme: {}", used_name(used))
            }
            _ => self.slice(arg.span).to_owned(),
        };
        Some((name, arg, text))
    }

    /// What follows on the line and is no statement of its own.
    pub(super) fn rest_of_line(&self) -> Option<Span> {
        let is_over = self.prev.kind == T::Semi
            || self.tok.newline_before
            || is_closer(self.tok.kind)
            || self.may_share_line()
            || self.at_stray_arg();
        (!is_over).then_some(self.tok.span)
    }

    /// At `when`: true when its braces hold styles or nothing yet.
    fn when_has_styles(&self) -> bool {
        self.tokens[self.pos..]
            .iter()
            .take(256)
            .skip_while(|t| t.kind != T::LBrace)
            .nth(1)
            .is_none_or(|t| matches!(t.kind, T::Set | T::Use | T::When | T::RBrace | T::Eof))
    }

    /// At `when`: whether an arrow stands in the first line between its braces.
    fn when_has_arms(&self) -> bool {
        self.tokens[self.pos..]
            .iter()
            .take(256)
            .skip_while(|t| t.kind != T::LBrace)
            .skip(1)
            .enumerate()
            .take_while(|(i, t)| {
                !(*i > 0 && t.newline_before || matches!(t.kind, T::LBrace | T::RBrace))
            })
            .any(|(_, t)| t.kind == T::Arrow)
    }

    /// True right after [`Self::stray_arg`].
    pub(in super::super) fn after_stray_arg(&self) -> bool {
        self.recovery
            .strays
            .last()
            .is_some_and(|s| s.span.end == self.prev.span.end)
    }

    /// Reports the arguments found between the braces that `block` spans, the first of which is token `open`, and
    /// gives them back. `args` is where the parentheses of the call are, if it has any.
    #[inline]
    pub(in super::super) fn take_strays(
        &mut self,
        open: usize,
        view: Span,
        args: Option<Span>,
        block: &Block,
    ) -> Vec<Arg> {
        if self.recovery.strays.is_empty() {
            return Vec::new();
        }
        self.claim_strays(open, view, args, block)
    }

    #[cold]
    fn claim_strays(
        &mut self,
        open: usize,
        view: Span,
        args: Option<Span>,
        block: &Block,
    ) -> Vec<Arg> {
        // Those in blocks further inside belong to no view.
        let first = self
            .recovery
            .strays
            .iter()
            .rposition(|s| s.block < open)
            .map_or(0, |i| i + 1);
        let inside = self.recovery.strays.split_off(first);
        let (mut mine, lost): (Vec<_>, Vec<_>) = inside.into_iter().partition(|s| s.block == open);
        self.recovery.lost_strays.extend(lost);
        // The value of one can hold another, as after an `if` without braces.
        mine.sort_by_key(|s| s.span.start);
        let mut end = 0;
        mine.retain(|s| {
            let apart = s.span.start >= end;
            end = end.max(s.span.end);
            apart
        });
        let Some(one) = mine.first() else {
            return Vec::new();
        };
        let list: Vec<&str> = mine.iter().map(|s| s.text.as_str()).collect();
        let mut text = list.join(", ");
        let mut insert = self.tokens[open - 1].span.at_end();
        // Without a `)`, nobody knows where the arguments end.
        let closed = args.is_none_or(|args| self.closes(open - 1, args.start));
        let behind = mine.iter().find_map(|s| s.behind);
        if let Some(args) = args
            && closed
        {
            insert = Span::new(self.file, args.end - 1, args.end - 1);
            let before = self.text[args.start as usize + 1..args.end as usize - 1].trim_end();
            if !(before.is_empty() || before.ends_with(',')) {
                text.insert_str(0, ", ");
            }
        } else {
            text = format!("({text})");
        }
        let mut edits = vec![self.edit(insert.start, insert.end, text)];
        let rest: String = self.without(block.span, mine.iter().map(|s| s.span));
        if rest.chars().all(|c| c.is_whitespace() || "{};".contains(c)) {
            // Nothing else is between the braces.
            edits.push(self.edit(self.tokens[open - 1].span.end, block.span.end, ""));
        } else {
            for stray in &mine {
                let after = &self.text[stray.span.end as usize..];
                let space = after.len() - after.trim_start().len();
                let next = stray.span.end + space as u32;
                let end = if after[space..].starts_with('}') {
                    stray.span.end
                } else {
                    next
                };
                edits.push(self.edit(stray.span.start, end, ""));
            }
        }
        let name = self.slice(one.name);
        let sign = match &one.arg.kind {
            ArgKind::On(_) => format!("{name} => …"),
            ArgKind::Value { .. } => format!("{name}: …"),
            ArgKind::Use(_) => one.text.clone(),
            ArgKind::When(..) => format!("{name} …"),
        };
        // `use` can also name a theme that is imported, which is given in another way.
        let is_known = mine.iter().all(|s| match &s.arg.kind {
            ArgKind::Use(used) => {
                self.is_declared(&[T::Theme, T::Template, T::Gesture], used_name(used))
            }
            _ => true,
        });
        let mut diagnostic = Diagnostic::error(
            "syntax.argument",
            one.name,
            format!(
                "`{name}` goes in the parentheses: `{}({sign})`",
                self.slice(view)
            ),
        );
        if let Some(behind) = behind {
            let behind = self.slice(behind);
            diagnostic = diagnostic.note(format!(
                "An argument has one value, but `{behind}` follows it."
            ));
        } else if closed {
            let status = match is_known {
                true => FixStatus::Certain,
                false => FixStatus::Likely,
            };
            diagnostic = diagnostic.fix_edits(status, "move it into the parentheses", edits);
        }
        self.report(diagnostic);
        mine.into_iter().map(|s| s.arg).collect()
    }

    /// The text of `span` without `parts`, which are in order.
    fn without(&self, span: Span, parts: impl Iterator<Item = Span>) -> String {
        let mut out = String::new();
        let mut from = span.start;
        for part in parts {
            out.push_str(&self.text[from as usize..part.start as usize]);
            from = part.end;
        }
        out.push_str(&self.text[from as usize..span.end as usize]);
        out
    }

    /// Reports arguments in blocks that belong to no view.
    pub(in super::super) fn report_strays(&mut self) {
        let mut lost = std::mem::take(&mut self.recovery.lost_strays);
        lost.append(&mut self.recovery.strays);
        lost.sort_by_key(|s| s.span.start);
        let mut last = None;
        for stray in lost {
            // One message for each block.
            if last.replace(stray.block) == Some(stray.block) {
                continue;
            }
            let name = self.slice(stray.name);
            let message = match stray.arg.kind {
                ArgKind::On(_) => {
                    format!("`{name}` belongs in the parentheses of a view: `Button({name} => …)`")
                }
                ArgKind::Value { .. } => format!(
                    "`{name}: …` is an argument, which belongs in the parentheses of a view or call"
                ),
                _ => format!("`{name}` belongs in the parentheses of a view"),
            };
            self.report(Diagnostic::error("syntax.argument", stray.name, message));
        }
    }

    // Members and declarations.

    /// `state x = 1` in a block.
    #[cold]
    pub(in super::super) fn member_in_block(&mut self) {
        self.loose_member(false);
        if let Some(diagnostic) = self.diagnostics.last_mut() {
            diagnostic.notes.push(
                "In a block, values are named with `let`, and with `var` when they change."
                    .to_owned(),
            );
        }
    }

    /// At the top level: true for `state x = 1`, `spec { … }` and other members of components.
    pub(in super::super) fn at_loose_member(&self) -> bool {
        match self.tok.kind {
            T::Property | T::Event | T::State | T::Computed | T::Consume => self.declares(),
            T::Spec | T::Mount => self.nth(1) == T::LBrace,
            T::Watch => self.at_prefix(),
            _ => false,
        }
    }

    /// `again` when the previous one was reported: together they are the body of something whose first line is broken.
    #[cold]
    pub(in super::super) fn loose_member(&mut self, again: bool) {
        let span = self.tok.span;
        let word = self.word();
        let place = if matches!(self.tok.kind, T::State | T::Computed | T::Consume) {
            "a component or service"
        } else {
            "a component"
        };
        let known = self.diagnostics.len();
        let mut members = Vec::new();
        self.deeper(|p| p.member(Owner::Component, &mut members));
        self.keep_diagnostics(known);
        if !again {
            self.report(Diagnostic::error(
                "syntax.misplaced",
                span,
                format!("`{word}` belongs directly in {place}"),
            ));
        }
    }

    /// Something that only stands at the top level, inside a block.
    #[cold]
    pub(in super::super) fn misplaced_item(&mut self) {
        self.structural(|p| {
            Diagnostic::error(
                "syntax.misplaced",
                p.tok.span,
                format!(
                    "{} is declared at the top level of a file, not inside something else",
                    p.found_text()
                ),
            )
        });
        let before = self.pos;
        self.deeper(|p| p.item());
        if self.pos == before {
            self.skip_line();
        }
    }

    // Blocks without braces.

    /// At `:` after a function: true when statements follow rather than a type.
    pub(in super::super) fn at_python_body(&self) -> bool {
        let next = self.nth_token(1);
        self.same_line()
            && (next.newline_before
                || matches!(
                    next.kind,
                    T::Return | T::If | T::For | T::While | T::Let | T::Var | T::Match
                )
                || next.kind.is_name() && self.nth(2) == T::LParen)
    }

    /// `if a: { … }` and `if a then { … }`, at the `:` or the word.
    #[cold]
    pub(in super::super) fn colon_before_brace(&mut self) {
        let span = self.tok.span;
        let sign = self.slice(span);
        let message = format!("a body between `{{` and `}}` has no `{sign}` in front of it");
        let title = format!("remove the `{sign}`");
        let edit = self.edit(self.prev.span.end, span.end, "");
        self.report(
            Diagnostic::error("syntax.colon_block", span, message).fix_edits(
                FixStatus::Certain,
                title,
                vec![edit],
            ),
        );
        self.bump();
    }

    /// Whether a body without braces is here: one statement behind a condition in parentheses or `else`, from C, or what
    /// follows `then`.
    pub(in super::super) fn at_bare_body(&mut self) -> bool {
        if is_closer(self.tok.kind) {
            return false;
        }
        let after_head = matches!(self.prev.kind, T::RParen | T::Else);
        if self.tok.newline_before {
            if !(after_head && self.lacks_brace()) {
                return false;
            }
            // Otherwise only the `{` is missing.
            return !self.some_brace_is_missing();
        }
        let is_body = matches!(self.tok.kind, T::Return | T::Break | T::Continue)
            || self.at_then()
            || after_head && self.starts_operand() && self.nth(1) != T::LBrace;
        is_body && !self.lacks_brace()
    }

    /// `then` and `do`, which begin a body in other languages.
    pub(in super::super) fn at_then(&self) -> bool {
        self.at(T::Ident) && self.word_in(&["then", "do"])
    }

    /// `:` and indented lines, from Python, or another body without braces.
    #[cold]
    pub(in super::super) fn colon_block(&mut self) -> Block {
        let start = self.tok.span.start;
        let stmts = self.deeper(Self::colon_block_stmts);
        Block {
            span: self.span_from(start),
            stmts: stmts.unwrap_or_default(),
        }
    }

    fn colon_block_stmts(&mut self) -> Vec<Stmt> {
        let is_python = self.at(T::Colon);
        let has_sign = is_python || self.at_then();
        let base = self.colon_opens();
        let one_line = self.same_line();
        let ctx = Ctx {
            colon: one_line,
            ..Ctx::BLOCK
        };
        let outer = std::mem::replace(&mut self.ctx, ctx);
        let start = self.pool::<Stmt>().len();
        loop {
            let first = one_line && self.pool::<Stmt>().len() == start;
            if !self.in_colon_block(base, first) {
                break;
            }
            if self.eat(T::Semi) {
                continue;
            }
            let next = self.nth_token(1);
            if self.at(T::Ident)
                && self.word() == "pass"
                && (next.newline_before || is_closer(next.kind))
            {
                let span = self.tok.span;
                let edit = self.edit(span.start, span.end, "");
                self.colon_edit(edit);
                self.bump();
                continue;
            }
            if one_line && !is_python {
                // What follows belongs to whatever is around.
                self.beside(Self::stmt);
                break;
            }
            self.stmt_line();
        }
        self.ctx = outer;
        let next = self.nth_token(1);
        let ends = next.newline_before || matches!(next.kind, T::Else | T::RBrace | T::Eof);
        if one_line && !is_python && self.at(T::Semi) && ends {
            let edit = self.edit(self.prev.span.end, self.tok.span.end, " }");
            self.colon_edit(edit);
            self.bump();
        } else {
            self.colon_closes(base, one_line);
        }
        let stmts = self.take_from(start);
        if !has_sign && stmts.len() > 1 {
            // In C only the first one belongs to the condition, wherever the others stand.
            self.only_likely(self.recovery.item, "syntax.colon_block");
        }
        stmts
    }

    /// Reports the `:` or `then` at the current token and passes it, or that a brace is missing in front of the token.
    /// Gives the indentation of the line.
    pub(in super::super) fn colon_opens(&mut self) -> usize {
        let before = self.prev.span;
        let has_sign = self.at(T::Colon) || self.at_then();
        let end = if has_sign {
            self.tok.span.end
        } else {
            before.end
        };
        let edit = self.edit(before.end, end, " {");
        self.colon_edit(edit);
        if has_sign {
            self.bump();
        }
        self.indent(before.start)
    }

    /// True while what follows is indented further than `base`, or on the line of the `:`.
    pub(in super::super) fn in_colon_block(&self, base: usize, first_on_line: bool) -> bool {
        if is_closer(self.tok.kind) || self.ctx.colon && self.at(T::Else) {
            return false;
        }
        if self.tok.newline_before {
            return !first_on_line && self.indent(self.tok.span.start) > base;
        }
        // Whatever else is on a line belongs to the same block as its beginning.
        first_on_line || !self.ctx.colon || self.at(T::Semi) || self.prev.kind == T::Semi
    }

    pub(in super::super) fn colon_closes(&mut self, base: usize, one_line: bool) {
        let end = self.prev.span.end;
        let text = if one_line {
            " }".to_owned()
        } else {
            format!("\n{}}}", indentation(base))
        };
        let edit = self.edit(end, end, text);
        self.colon_edit(edit);
    }

    /// Everything about the braces of one item is a single mistake.
    fn colon_edit(&mut self, edit: mosaic_base::Edit) {
        let span = self.tok.span;
        let message = match self.at(T::Colon) {
            true => "a body goes between `{` and `}`; indentation has no meaning",
            false => "a body goes between `{` and `}`",
        };
        self.grouped(
            self.recovery.item,
            Diagnostic::error("syntax.colon_block", span, message).fix_edits(
                FixStatus::Certain,
                "add braces",
                vec![edit],
            ),
        );
    }

    /// `namespace A { … }` and `package a.b`: every file is a module already.
    #[cold]
    pub(in super::super) fn namespace(&mut self) {
        let start = self.tok.span;
        let word = self.word();
        self.bump();
        self.path();
        let mut edits = Vec::new();
        // The names in the braces have its name before them elsewhere.
        let status = if self.at(T::LBrace) {
            FixStatus::Likely
        } else {
            FixStatus::Certain
        };
        if self.at(T::LBrace) {
            edits.push(self.edit(start.start, self.tok.span.end, ""));
            if let Some(close) = self.pair(self.pos) {
                let span = self.tokens[close].span;
                edits.push(self.edit(span.start, span.end, ""));
                self.recovery.namespace_end = Some(close);
            }
            self.bump();
        } else {
            self.eat(T::Semi);
            edits.push(self.edit(start.start, self.prev.span.end, ""));
        }
        self.report(
            Diagnostic::error(
                "syntax.keyword",
                start,
                format!("there is no `{word}`; every file is a module"),
            )
            .fix_edits(status, format!("remove `{word}`"), edits),
        );
    }
}

/// The name of a template, gesture or theme behind `use`, without its module.
fn used_name(used: &Use) -> &str {
    used.name.parts.last().map_or("", |name| name.name.as_str())
}
