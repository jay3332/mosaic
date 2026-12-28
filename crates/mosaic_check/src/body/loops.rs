//! Loops as statements: `while`, `for`, and what `for` goes over.

use super::assigned::Assigned;
use super::pattern::Role;
use super::{Body, VarKind};
use crate::text::is_inside;
use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{Const, Expr, ExprKind, Iter, Stmt, StmtKind, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self};

impl<'a> Body<'_, 'a> {
    pub(super) fn no_loop(&mut self, word: &str, span: Span) {
        let frame = self.frame();
        if frame.in_defer && frame.defer_in_loop {
            self.report(Diagnostic::error(
                "defer.leaves",
                span,
                format!("code after `defer` can't `{word}` a loop around it"),
            ));
            return;
        }
        let diagnostic = Diagnostic::error(
            "statement.no_loop",
            span,
            format!("there is no loop here for `{word}`"),
        );
        let outer = &self.frames[..self.frames.len() - 1];
        let is_outside = outer.iter().any(|f| !f.loops.is_empty());
        self.report(if is_outside {
            diagnostic.note("a lambda can't leave the loop around it; `return` ends the lambda")
        } else {
            diagnostic
        });
    }

    pub(super) fn while_(
        &mut self,
        condition: &'a ast::Condition,
        body: &'a ast::Block,
        span: Span,
        out: &mut Vec<Stmt>,
    ) -> bool {
        let around = self.flow.is_on().then(|| {
            let mut assigned = Assigned::default();
            assigned.condition(condition, &self.c.mutating);
            assigned.in_block(body, &self.c.mutating);
            self.begin_loop(&assigned)
        });
        let before = self.flow.fork();
        let begin = self.begins();
        let block = body;
        let (condition, body, broke) = self.scoped(|b| {
            let condition = b.condition_list(condition, None);
            b.frame().loops.push(false);
            let body = b.steps(body);
            let broke = b.frame().loops.pop().unwrap_or(true);
            (condition, body, broke)
        });
        self.flow.back(before);
        self.end_loop(around);
        if self.flow.is_on() {
            // The text of the body doesn't show all of it.
            let mut changes = self.changes_of(&condition);
            changes.add(self.changes_of(&body));
            self.repeats(&begin, &changes);
        }
        let is_endless = matches!(condition.kind, ExprKind::Const(Const::Bool(true))) && !broke;
        if is_endless {
            self.starts_without_end(span, block);
        }
        out.push(Stmt {
            kind: StmtKind::While(condition, body),
            span,
        });
        is_endless
    }

    pub(super) fn for_(
        &mut self,
        pattern: &'a ast::Pattern,
        iter: &'a ast::Expr,
        key: Option<&'a ast::Expr>,
        body: &'a ast::Block,
        span: Span,
        out: &mut Vec<Stmt>,
    ) {
        let iter_ast = iter;
        let (iter, item) = self.items(iter);
        let iter = iter.map(|iter| self.counted(iter));
        let mut assigned = Assigned::default();
        let around = self.flow.is_on().then(|| {
            assigned.in_block(body, &self.c.mutating);
            self.begin_loop(&assigned)
        });
        let before = self.flow.fork();
        let (pattern, body, begin) = self.scoped(|b| {
            let lowered = b.pattern(pattern, item, false, Role::Bind(VarKind::Pattern));
            b.must_always_match(pattern, &lowered, item, false);
            b.name_item(pattern, iter_ast);
            if let Some(key) = key {
                let is_alone = ast::is_key_view(iter_ast, key);
                let diagnostic = Diagnostic::error(
                    "statement.key",
                    key.span,
                    if is_alone {
                        "`key` makes views anew when its value changes, and there are none here"
                    } else {
                        "`key` tells the views of a loop apart, and this loop makes none"
                    },
                );
                b.report(if is_alone {
                    diagnostic
                } else {
                    diagnostic.fix(
                        FixStatus::Certain,
                        "remove it",
                        b.with_word_before(key.span, "key"),
                        "",
                    )
                });
                if !is_alone {
                    b.run(key);
                }
            }
            if let Some(iter) = &iter {
                b.going_through(iter, &lowered.ir);
                // The ends were worked out once, so from the second round on, a variable in them may have another value.
                b.begin_loop(&assigned);
            }
            let begin = b.begins();
            b.frame().loops.push(false);
            let body = b.steps(body);
            b.frame().loops.pop();
            (lowered.ir, body, begin)
        });
        self.flow.back(before);
        self.end_loop(around);
        if self.flow.is_on() {
            let changes = self.changes_of(&body);
            self.repeats(&begin, &changes);
        }
        let Some(iter) = iter else {
            return;
        };
        out.push(Stmt {
            kind: StmtKind::For {
                pattern,
                iter,
                body,
            },
            span,
        });
    }

    /// A place with the word and the spaces before it.
    fn with_word_before(&self, span: Span, word: &str) -> Span {
        let text = &self.c.project.sources.file(span.file).text[..span.start as usize];
        let start = text
            .trim_end()
            .strip_suffix(word)
            .map_or(span.start, |t| t.trim_end().len() as u32);
        Span::new(span.file, start, span.end)
    }

    /// Goes through the numbers of `list.indices` without a list of them.
    fn counted(&self, iter: Iter) -> Iter {
        let list = match &iter {
            Iter::Value(value) if self.are_indices(value) => match &value.kind {
                ExprKind::Call(_, _, args) => &args[0],
                _ => return iter,
            },
            _ => return iter,
        };
        let Some(count) = self.c.func_named(list.ty, "count") else {
            return iter;
        };
        let Iter::Value(Expr {
            kind: ExprKind::Call(_, types, args),
            span,
            ..
        }) = iter
        else {
            return iter;
        };
        Iter::Range {
            start: Expr::new(ExprKind::Const(Const::Int(0)), TypeTable::INT, span),
            end: Expr::new(ExprKind::Call(count, types, args), TypeTable::INT, span),
            exclusive: true,
        }
    }

    /// What a `for` goes through, with the type of an item.
    pub(super) fn items(&mut self, e: &'a ast::Expr) -> (Option<Iter>, TyId) {
        let mut inner = e;
        while let ast::ExprKind::Paren(e) = &inner.kind {
            inner = e;
        }
        if let ast::ExprKind::Range {
            exclusive,
            start,
            end,
        } = &inner.kind
        {
            let Some((start, end, ty)) = self.range_ends(start, end, inner.span, None) else {
                return (None, TypeTable::ERROR);
            };
            let iter = Iter::Range {
                start,
                end,
                exclusive: *exclusive,
            };
            return (Some(iter), ty);
        }
        let marks = self.c.diagnostics.len();
        let value = self.value(e, None);
        let value = self.without_refinement(value);
        let ty = value.ty;
        if self.c.has_error(ty) || ty == TypeTable::NEVER {
            return (None, TypeTable::ERROR);
        }
        if let Some(item) = self.item_type(ty) {
            return (Some(Iter::Value(value)), item);
        }
        // `"1.."<count`: what is wrong with it was said.
        if self.c.diagnostics[marks..]
            .iter()
            .any(|d| d.is_error() && is_inside(d.span, e.span))
        {
            return (None, TypeTable::ERROR);
        }
        let shown = self.show(ty);
        let text = self.c.text(e.span).to_string();
        let mut diagnostic = Diagnostic::error(
            "type.not_iterable",
            e.span,
            format!("`for` can't go through a `{shown}`"),
        );
        let below = self.c.below_optionals(ty);
        let has_items = self.item_type(below).is_some();
        diagnostic = match self.c.kind(ty) {
            Ty::Int(_) => diagnostic.fix(
                FixStatus::Likely,
                format!("go through the numbers below `{text}`"),
                e.span.at_start(),
                "0..<",
            ),
            Ty::Optional(_) if has_items => diagnostic.note("`if let` takes care of `none` first"),
            _ if self.loaded_type(ty).is_some() => diagnostic.note(self.how_to_read(ty, e.span)),
            _ => diagnostic.note("lists, sets, maps, texts and ranges of integers have items"),
        };
        self.report(diagnostic);
        (None, TypeTable::ERROR)
    }
}
