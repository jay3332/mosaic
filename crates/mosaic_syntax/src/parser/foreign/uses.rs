//! Templates and rules as other languages write them.

use mosaic_base::{Diagnostic, FixStatus, Span};

use super::super::Parser;
use crate::ast::{
    Block, ConditionPart, Expr, ExprKind, Ident, Path, StmtKind, Style, StyleKind, Use,
};
use crate::token::TokenKind as T;

/// How many tokens a condition in front of `?` or of the braces of a rule has at most.
const CONDITION: usize = 32;

/// What the condition of a rule can ask about the view, and `self` about a whole component.
const STATES: &[&str] = &["hovered", "pressed", "focused"];

impl Parser<'_> {
    /// At `use`: whether `if c { A } else { B }` or `c ? A : B` follows.
    pub(in super::super) fn at_use_with_choice(&self) -> bool {
        // `use?` and `use.a?` are values of something called `use`.
        if !self.at_prefix() {
            return false;
        }
        if self.nth(1) == T::If {
            return true;
        }
        let mut depth = 0u32;
        for token in self.tokens[self.pos + 1..].iter().take(CONDITION) {
            match token.kind {
                T::LParen | T::LBracket | T::LBrace => depth += 1,
                T::RParen | T::RBracket | T::RBrace if depth > 0 => depth -= 1,
                T::Question if depth == 0 => return true,
                T::RParen | T::RBracket | T::RBrace | T::Comma | T::Semi | T::Eof if depth == 0 => {
                    return false;
                }
                _ if depth == 0 && token.newline_before => return false,
                _ => {}
            }
        }
        false
    }

    /// `use if c { A } else { B }` at `use`: the condition, and all that is used. `between` separates two rules.
    #[cold]
    pub(in super::super) fn use_with_choice(&mut self, between: &str) -> (Expr, Vec<Style>) {
        let start = self.tok.span.start;
        self.bump();
        let known = self.diagnostics.len();
        let value = self.expr();
        // The same mistake.
        self.drop_since(known, |d| d.code == "syntax.ternary");
        let span = self.span_from(start);
        let mut diagnostic = Diagnostic::error(
            "syntax.expected",
            span,
            "`use` names one template, and has no condition",
        );
        let mut rules = Vec::new();
        let ExprKind::If(choice) = value.kind else {
            self.report(diagnostic.note("`when c { use A }` uses it while `c` holds"));
            return (value, rules);
        };
        let choice = *choice;
        let yes = self.only_use(&choice.then);
        let no = choice.or_else.as_ref().map(|block| self.only_use(block));
        let mut parts = choice.cond.parts;
        let cond = match (parts.pop(), parts.is_empty()) {
            (Some(ConditionPart::Expr(cond)), true) => Some(cond),
            _ => None,
        };
        let text = cond.as_ref().map(|cond| self.slice(cond.span));
        let new = match (text, &yes, &no) {
            (Some(text), Some((yes, _)), None) => Some(format!("when {text} {{ use {yes} }}")),
            (Some(text), Some((yes, _)), Some(Some((no, _)))) => Some(format!(
                "when {text} {{ use {yes} }}{between}when {} {{ use {no} }}",
                opposite(text)
            )),
            _ => None,
        };
        diagnostic = match new {
            Some(new) => diagnostic.fix(
                FixStatus::Likely,
                "write the condition around it, with `when`",
                span,
                new,
            ),
            None => diagnostic.note("`when c { use A }` uses it while `c` holds"),
        };
        let used = yes.into_iter().chain(no.flatten());
        rules.extend(used.map(|(_, rule)| rule));
        self.report(diagnostic);
        let cond = cond.unwrap_or(Expr {
            span,
            kind: ExprKind::Error,
        });
        (cond, rules)
    }

    /// `A` or `A(…)` alone in a block, as text and as what is used.
    fn only_use(&self, block: &Block) -> Option<(&str, Style)> {
        let [stmt] = &block.stmts[..] else {
            return None;
        };
        let StmtKind::Expr(value) = &stmt.kind else {
            return None;
        };
        let (callee, args) = match &value.kind {
            ExprKind::Call(call) if call.children.is_none() => (&call.callee, call.args.clone()),
            _ => (value, None),
        };
        let name = path(callee)?;
        let kind = StyleKind::Use(Use { name, args });
        let span = value.span;
        Some((self.slice(span), Style { span, kind }))
    }

    /// At `use`: whether the name of a template follows in quotes.
    pub(in super::super) fn at_use_in_quotes(&self) -> bool {
        let next = self.nth_token(1);
        let text = self.slice(next.span).trim_matches('"');
        !next.newline_before
            && text.starts_with(char::is_uppercase)
            && text.chars().all(char::is_alphanumeric)
    }

    /// `use "Primary"`, at `use`.
    #[cold]
    pub(in super::super) fn use_in_quotes(&mut self) -> Use {
        self.bump();
        let quoted = self.tok.span;
        self.bump();
        let span = Span::new(self.file, quoted.start + 1, quoted.end - 1);
        let name = self.names.get(self.slice(span));
        self.report(
            Diagnostic::error(
                "syntax.expected",
                quoted,
                "a template is used by its name, without quotes",
            )
            .fix(
                FixStatus::Certain,
                "remove the quotes",
                quoted,
                name.to_string(),
            ),
        );
        let args = match self.at(T::LParen) && self.same_line() {
            true => self.deeper(Self::args),
            false => None,
        };
        let parts = vec![Ident { name, span }];
        Use {
            name: Path { parts },
            args,
        }
    }

    /// `template Large: Primary for Button { … }`, at the colon.
    #[cold]
    pub(in super::super) fn used_template(&mut self) {
        let from = self.prev.span.end;
        let colon = self.tok.span;
        self.bump();
        let used = self.slice(self.tok.span);
        let mut diagnostic = Diagnostic::error(
            "syntax.for_colon",
            colon.to(self.tok.span),
            format!("a template takes over another one in its braces, with `use {used}`"),
        );
        let mut rest = self.tokens[self.pos..].iter().take(CONDITION);
        if let Some(open) = rest.find(|t| t.kind == T::LBrace)
            && let Some(first) = rest.next()
        {
            let end = open.span.end;
            let space = &self.text[end as usize..first.span.start as usize];
            let text = match space.rfind('\n') {
                Some(line) if first.kind != T::RBrace => format!("{}use {used}", &space[line..]),
                _ if first.kind == T::RBrace => format!(" use {used}"),
                _ => format!(" use {used};"),
            };
            let edits = vec![
                self.edit(from, self.tok.span.end, ""),
                self.edit(end, end, text),
            ];
            diagnostic = diagnostic.fix_edits(FixStatus::Certain, "move it there", edits);
        }
        self.report(diagnostic);
        self.bump();
    }

    /// At `if`: whether what stands in its braces belongs to a rule.
    pub(in super::super) fn holds_rules(&self) -> bool {
        let rest = self.tokens[self.pos + 1..].iter().take(CONDITION);
        let mut inside = rest.skip_while(|t| t.kind != T::LBrace).skip(1);
        inside
            .next()
            .is_some_and(|t| matches!(t.kind, T::Set | T::Use))
            && inside
                .next()
                .is_some_and(|t| t.kind.is_word() && !t.newline_before)
    }

    /// `when c { … } else { … }`, at `else`. `between` separates two rules.
    #[cold]
    pub(in super::super) fn else_of_rule(&mut self, cond: &Expr, between: &str) {
        let from = self.prev.span.end;
        let span = self.tok.span;
        let cond = opposite(self.slice(cond.span));
        self.bump();
        let mut diagnostic = Diagnostic::error(
            "syntax.keyword",
            span,
            "a rule has no `else`; another one says what holds otherwise",
        );
        if self.at(T::LBrace) {
            let edit = self.edit(from, self.tok.span.start, format!("{between}when {cond} "));
            diagnostic = diagnostic.fix_edits(
                FixStatus::Certain,
                format!("write `when {cond}`"),
                vec![edit],
            );
        }
        self.report(diagnostic);
        while matches!(self.tok.kind, T::If | T::When) && self.same_line() {
            self.bump();
            self.head(|p| p.expr_after("`when`"));
            self.style_block();
            if !self.eat(T::Else) {
                return;
            }
        }
        self.style_block();
    }

    /// At `on`: whether `on hover { set … }` is meant as a rule. `set` can also be somebody's word for changing a state.
    pub(in super::super) fn at_handler_with_rules(&self) -> bool {
        self.nth(2) == T::LBrace
            && matches!(self.nth_word(1), "hover" | "press" | "focus")
            && self.nth(5) == T::Eq
            && !self.is_declared(&[T::State, T::Var], self.nth_word(4))
    }

    /// `on hover`, at `on`: the condition of the rule that is meant.
    #[cold]
    pub(in super::super) fn state_of_handler(&mut self) -> Expr {
        let start = self.tok.span.start;
        self.bump();
        let state = match self.word() {
            "hover" => "hovered",
            "press" => "pressed",
            _ => "focused",
        };
        self.bump();
        let span = self.span_from(start);
        let message = format!("how a view looks meanwhile is a rule: `when {state} {{ set … }}`");
        self.report(Diagnostic::error("syntax.handler", span, message).fix(
            FixStatus::Certain,
            format!("write `when {state}`"),
            span,
            format!("when {state}"),
        ));
        Expr {
            span,
            kind: ExprKind::Name(self.names.get(state)),
        }
    }

    /// `when hovered { Text("a") }` in a block, at `when`. False if it asks for nothing that only a rule knows.
    #[cold]
    pub(super) fn views_in_rule(&mut self) -> bool {
        let when = self.tok.span;
        let head = self.tokens[self.pos..].windows(2).take(CONDITION);
        let asked: Vec<Span> = head
            .take_while(|pair| pair[1].kind != T::LBrace)
            .filter(|pair| pair[0].kind != T::Dot)
            .map(|pair| pair[1].span)
            .filter(|word| STATES.contains(&self.slice(*word)))
            .collect();
        let Some(first) = asked.first().map(|word| self.slice(*word)) else {
            return false;
        };
        let by = [
            T::State,
            T::Property,
            T::Computed,
            T::Consume,
            T::Let,
            T::Var,
            T::For,
        ];
        if self.is_declared(&by, first) {
            return false;
        }
        let mut edits = vec![self.edit(when.start, when.end, "if")];
        edits.extend(
            asked
                .iter()
                .map(|word| self.edit(word.start, word.start, "self.")),
        );
        let message = "a rule changes how a view looks; which views there are is chosen with `if`";
        self.report(
            Diagnostic::error("syntax.keyword", when, message)
                .note(format!(
                    "`self.{first}` is about the whole component. For a part of it, make a component of the part."
                ))
                .fix_edits(
                    FixStatus::Likely,
                    format!("write `if self.{first}`"),
                    edits,
                ),
        );
        self.tok.kind = T::If;
        true
    }
}

fn path(e: &Expr) -> Option<Path> {
    match &e.kind {
        ExprKind::Name(name) => Some(Path {
            parts: vec![crate::ast::Ident {
                name: *name,
                span: e.span,
            }],
        }),
        ExprKind::Member { object, name, .. } => {
            let mut path = path(object)?;
            path.parts.push(*name);
            Some(path)
        }
        _ => None,
    }
}

/// When a condition doesn't hold.
fn opposite(cond: &str) -> String {
    let is_simple = |text: &str| {
        text.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))
    };
    match cond.strip_prefix('!') {
        Some(rest) if is_simple(rest) => rest.to_owned(),
        _ if is_simple(cond) => format!("!{cond}"),
        _ => format!("!({cond})"),
    }
}
