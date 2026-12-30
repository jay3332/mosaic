//! `if`, `match` and blocks, as statements and where their value is used.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{
    Arm, BlockId, CellKind, Code, Conversion, Expr, ExprKind, Pattern, PatternVar, Stmt, StmtKind,
    Ty, TyId, TypeTable,
};
use mosaic_syntax::ast;

use super::changes::Changes;
use super::expr::{can_be_none, lacks_else};
use super::flexible::{is_flexible, is_float_literal, is_int_arithmetic};
use super::pattern::{Lowered, Role};
use super::proof::is_constant;
use super::{Body, LocalName, Part, VarKind, Want};
use crate::index::DefinitionId;
use crate::patterns;
use crate::refine::Facts;
use crate::text::has_word;

/// A block that runs only sometimes, with what is known when it does.
pub(super) struct Branch<'a> {
    pub block: &'a ast::Block,
    /// Names from the condition or pattern before it.
    pub names: Vec<(Symbol, LocalName)>,
    pub facts: Facts,
}

/// An arm whose body wasn't looked at yet.
pub(super) struct Head<'a> {
    pub pattern: Pattern,
    /// In views, the condition is code of its own.
    pub guard: Option<Code>,
    pub branch: Branch<'a>,
    span: Span,
}

/// A name for an optional, with the type of what it holds.
#[derive(Clone, Copy)]
struct Opened {
    name: Symbol,
    /// Where the `match` says it.
    span: Span,
    ty: TyId,
    def: DefinitionId,
}

/// Whether a pattern matches `none`, and with it all that an optional is without a value.
fn takes_none(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::None => true,
        Pattern::Or(all) => all.iter().any(takes_none),
        _ => false,
    }
}

/// The end of a branch: what is known there, unless it can't be reached.
pub(super) type End = Option<Facts>;

impl<'a> Body<'_, 'a> {
    // Conditions

    /// The conditions of an `if` or `while` as one expression. The names that they bind stay in scope.
    /// `body` is what runs if they hold.
    pub(super) fn condition_list(
        &mut self,
        condition: &'a ast::Condition,
        body: Option<Span>,
    ) -> Expr {
        let binding = self.binding.take();
        let mut all: Option<Expr> = None;
        let mut parts: Vec<(Option<&'a ast::Pattern>, &'a ast::Expr, Option<Span>)> = Vec::new();
        for part in &condition.parts {
            match part {
                ast::ConditionPart::Expr(e) => parts.push((None, e, None)),
                ast::ConditionPart::Let(pattern, value) => {
                    // `let x = y && z`, where a comma was meant.
                    let mut rest = Vec::new();
                    let mut first = value;
                    if !matches!(pattern.kind, ast::PatternKind::Literal(_)) {
                        while let ast::ExprKind::Binary(ast::BinaryOp::And, a, b) = &first.kind {
                            rest.push((None, &**b, None));
                            first = a;
                        }
                    }
                    let next = rest
                        .last()
                        .map(|(_, e, _)| Span::new(e.span.file, first.span.end, e.span.start));
                    parts.push((Some(pattern), first, next));
                    parts.extend(rest.into_iter().rev());
                }
            }
        }
        for (pattern, value, joined) in parts {
            let part = match pattern {
                Some(pattern) => self.let_condition(pattern, value, joined, binding),
                None => self.condition_for(value, body, binding),
            };
            self.assume(&part, true);
            all = Some(match all {
                None => part,
                Some(before) => {
                    let span = before.span.to(part.span);
                    let kind = ExprKind::And(Box::new(before), Box::new(part));
                    Expr::new(kind, TypeTable::BOOL, span)
                }
            });
        }
        // The parser reports a condition without parts.
        all.unwrap_or_else(|| Expr::new(ExprKind::Error, TypeTable::BOOL, Span::default()))
    }

    /// `let p = e` in a condition. If `&&` joins it with the next one, `joined` is where that stands.
    fn let_condition(
        &mut self,
        pattern: &'a ast::Pattern,
        value: &'a ast::Expr,
        joined: Option<Span>,
        binding: Option<BlockId>,
    ) -> Expr {
        let value = self.value(value, None);
        let ty = value.ty;
        let errors = self.c.diagnostics.len();
        self.binding = binding;
        let Lowered { ir, pat, .. } = self.pattern(pattern, ty, true, Role::Bind(VarKind::Pattern));
        self.binding = None;
        let span = pattern.span.to(value.span);
        let is_unknown = ty == TypeTable::ERROR || self.c.is_unclear(ty);
        if is_unknown || ty == TypeTable::NEVER || self.c.diagnostics.len() > errors {
            return Expr::new(ExprKind::Error, TypeTable::BOOL, span);
        }
        let is_always = self.c.always_matches(ty, &pat);
        if let Some(joined) = joined
            && !is_always
        {
            self.joined_by_and(joined);
        }
        if is_always {
            let note = "`let … = …` alone gives names to a value";
            self.always_matches(pattern, ty, Some(&value), note);
        }
        if let ast::PatternKind::Name(_) = pattern.kind
            && matches!(self.c.kind(ty), Ty::Optional(_))
            && let Some((_, LocalName::Var(var))) = self.names.last()
            && self.vars[*var].span == pattern.span
        {
            // `_` would also match `none`.
            let test = self.with_test(value.span, "!= none");
            let before = &self.c.project.sources.file(span.file).text[..span.start as usize];
            let word = before.trim_end().strip_suffix("let");
            let whole = Span::new(
                span.file,
                word.map_or(span.start, |w| w.len() as u32),
                span.end,
            );
            self.vars[*var].instead = Some((whole, test));
        }
        let kind = ExprKind::Is(Box::new(value), Box::new(ir));
        Expr::new(kind, TypeTable::BOOL, span)
    }

    /// `if let p = a && b { … }`, from Rust, where `between` is what stands between `a` and `b`.
    fn joined_by_and(&mut self, between: Span) {
        let text = self.c.text(between);
        let Some(at) = text.find("&&") else {
            return;
        };
        let start = between.start + at as u32;
        let sign = Span::new(between.file, start, start + 2);
        let before = &text[..at];
        // `a, b`, and a comment or a new line in front of the sign stays behind the comma.
        let edits = if before.trim().is_empty() && !before.contains('\n') {
            vec![Edit {
                span: Span::new(between.file, between.start, sign.end),
                text: ",".into(),
            }]
        } else {
            let space = text[at + 2..].len() - text[at + 2..].trim_start_matches(' ').len();
            vec![
                Edit {
                    span: between.at_start(),
                    text: ",".into(),
                },
                Edit {
                    span: Span::new(between.file, sign.start, sign.end + space as u32),
                    text: String::new(),
                },
            ]
        };
        self.report(
            Diagnostic::error(
                "match.always",
                sign,
                "`&&` joins two values here, and not two conditions",
            )
            .note("a comma joins conditions: `if let name = name, name != \"\" { … }`")
            .fix_edits(FixStatus::Certain, "write a comma", edits),
        );
    }

    /// A pattern that should test something, and doesn't.
    pub(super) fn always_matches(
        &mut self,
        pattern: &ast::Pattern,
        ty: TyId,
        value: Option<&Expr>,
        note: &str,
    ) {
        let shown = self.show(ty);
        let is_optional = matches!(self.c.kind(ty), Ty::Optional(_));
        let message = if is_optional {
            "`_` also stands for `none`, so this always matches".to_string()
        } else {
            format!("this matches every `{shown}`, so there is nothing to test")
        };
        let diagnostic = Diagnostic::error("match.always", pattern.span, message);
        let with_note = |d: Diagnostic| {
            d.note(if is_optional {
                "`!= none` tests whether there is a value"
            } else {
                note
            })
        };
        self.report(match value {
            Some(value) => self.is_never_none(diagnostic, value, with_note),
            None => with_note(diagnostic),
        });
    }

    // Branches

    /// Looks at a branch with its names and facts.
    pub(super) fn branch(
        &mut self,
        branch: &Branch<'a>,
        f: impl FnOnce(&mut Self, &'a ast::Block) -> Expr,
    ) -> (Expr, End) {
        let from = self.names.len();
        let outer = std::mem::replace(&mut self.block, from);
        self.names.extend(branch.names.iter().copied());
        self.flow.back(branch.facts.clone());
        let value = f(self, branch.block);
        let end = (value.ty != TypeTable::NEVER).then(|| self.flow.fork());
        self.end_names(from);
        self.block = outer;
        (value, end)
    }

    /// What is known after branches that started with the facts `before`.
    pub(super) fn meet(&mut self, before: Facts, ends: Vec<End>) {
        let mut live: Vec<Facts> = ends.into_iter().flatten().collect();
        match live.len() {
            0 => {
                self.flow.back(before);
            }
            1 => {
                self.flow.back(live.swap_remove(0));
            }
            _ => self.flow.join(before, &live),
        }
    }

    /// Finds the values of branches, with one type.
    fn branch_values(
        &mut self,
        branches: &[Branch<'a>],
        before: Facts,
        want: Want,
    ) -> (Vec<Expr>, TyId) {
        if let Some(ty) = want {
            let mut values = Vec::with_capacity(branches.len());
            let mut ends = Vec::with_capacity(branches.len());
            for branch in branches {
                let (value, end) = self.branch(branch, |b, block| b.block_as(block, ty));
                values.push(value);
                ends.push(end);
            }
            let all_leave = ends.iter().all(Option::is_none);
            self.meet(before, ends);
            let ty = if all_leave { TypeTable::NEVER } else { ty };
            let values = values.into_iter().map(|v| to_type(v, ty)).collect();
            return (values, ty);
        }

        let mut found: Vec<Option<Expr>> = vec![None; branches.len()];
        let mut ends: Vec<End> = vec![None; branches.len()];
        let mut parts = Vec::new();
        let is_float = |b: &Branch<'a>| last_value(b.block).is_some_and(is_float_literal);
        // Float literals come after the others, because they could be `float32`s.
        let mut order: Vec<usize> = (0..branches.len()).collect();
        order.sort_by_key(|i| is_float(&branches[*i]));
        let lacks = |b: &Branch<'a>| self.block_lacks_type(b.block, &b.names);
        let lacks: Vec<bool> = branches.iter().map(lacks).collect();
        for i in order {
            let branch = &branches[i];
            let is_flexible = last_value(branch.block).is_some_and(is_flexible);
            if is_flexible || lacks[i] || is_float(branch) && self.is_all_float32(&parts) {
                continue;
            }
            let (value, end) = self.branch(branch, |b, block| b.block_value(block, None));
            parts.push(Part {
                ty: value.ty,
                span: value_span(branch.block),
            });
            found[i] = Some(value);
            ends[i] = end;
        }
        parts.sort_by_key(|p| p.span.start);
        // Only flexible ones: the first that has a type by itself decides.
        if parts.iter().all(|p| p.ty == TypeTable::NEVER) {
            let is_own = |(i, b): &(usize, &Branch<'a>)| {
                found[*i].is_none() && last_value(b.block).is_some_and(|e| !can_be_none(e))
            };
            let mut all = branches.iter().enumerate().filter(is_own);
            let own = all.clone().find(|(i, _)| !lacks[*i]);
            let own = own.or_else(|| all.next());
            let own = own.or_else(|| {
                branches
                    .iter()
                    .enumerate()
                    .find(|(i, _)| found[*i].is_none())
            });
            if let Some((i, branch)) = own {
                let (value, end) = self.branch(branch, |b, block| b.block_value(block, None));
                parts.push(Part {
                    ty: value.ty,
                    span: value_span(branch.block),
                });
                found[i] = Some(value);
                ends[i] = end;
            }
        }
        let mut ty = self.join_branches(branches, &parts);
        let is_number = |b: &Branch<'a>| last_value(b.block).is_some_and(is_int_arithmetic);
        if !self.takes_numbers(ty) && ty != TypeTable::VOID && branches.iter().any(is_number) {
            let all: Vec<Part> = branches
                .iter()
                .zip(&found)
                .filter_map(|(branch, found)| {
                    let ty = match found {
                        Some(expr) => expr.ty,
                        None => is_number(branch).then_some(TypeTable::INT)?,
                    };
                    let span = value_span(branch.block);
                    Some(Part { ty, span })
                })
                .collect();
            ty = self.join(&all);
        }
        let has_none = branches
            .iter()
            .any(|b| last_value(b.block).is_some_and(can_be_none));
        let is_value = !matches!(ty, TypeTable::ERROR | TypeTable::NEVER | TypeTable::VOID);
        if has_none && is_value && !matches!(self.c.kind(ty), Ty::Optional(_)) {
            ty = self.c.optional(ty);
        }
        let mut values = Vec::with_capacity(branches.len());
        for ((i, branch), found) in branches.iter().enumerate().zip(found) {
            let value = match found {
                Some(value) if ty == TypeTable::ERROR => value,
                Some(value) => {
                    let value = self.below_optional(value, ty);
                    self.settle(value, ty, branch.block)
                }
                None => {
                    let (value, end) = self.branch(branch, |b, block| b.block_as(block, ty));
                    ends[i] = end;
                    value
                }
            };
            values.push(value);
        }
        self.meet(before, ends);
        (values, ty)
    }

    /// The type of all branches together.
    fn join_branches(&mut self, branches: &[Branch<'a>], parts: &[Part]) -> TyId {
        let is_void = |p: &&Part| p.ty == TypeTable::VOID;
        let Some(void) = parts.iter().find(is_void) else {
            return self.join(parts);
        };
        let other = parts
            .iter()
            .find(|p| !matches!(p.ty, TypeTable::VOID | TypeTable::NEVER));
        match other {
            None if parts.len() == branches.len() => TypeTable::VOID,
            Some(other) if other.ty == TypeTable::ERROR => TypeTable::ERROR,
            _ => {
                let values = branches.iter().filter_map(|b| last_value(b.block));
                let mut without = values.filter(|e| e.span == void.span && lacks_else(e));
                if let Some(e) = without.next() {
                    self.missing_else(e);
                } else if let Some(other) = other {
                    let shown = self.show(other.ty);
                    self.no_value(void.span, &format!("the other branches give a `{shown}`"));
                } else {
                    self.no_value(void.span, "the other branches have a value");
                }
                TypeTable::ERROR
            }
        }
    }

    fn no_value(&mut self, span: Span, why: &str) {
        self.report(
            Diagnostic::error(
                "type.void",
                span,
                "this block has no value, because its last statement has none",
            )
            .note(why),
        );
    }

    /// Converts the value of a block to the type of its place.
    fn settle(&mut self, value: Expr, ty: TyId, block: &'a ast::Block) -> Expr {
        if value.ty == TypeTable::VOID && ty != TypeTable::VOID && ty != TypeTable::ERROR {
            if let Some(e) = last_value(block) {
                self.as_value(value, e);
            } else {
                let shown = self.show(ty);
                self.no_value(value_span(block), &format!("a `{shown}` is expected"));
            }
            return Expr::new(ExprKind::Error, ty, block.span);
        }
        if value.ty == TypeTable::NEVER {
            return value;
        }
        self.convert(value, ty, value_span(block))
    }

    // Blocks

    /// The value of a block, converted to a type where it is made, so that what is known there counts.
    fn block_as(&mut self, block: &'a ast::Block, ty: TyId) -> Expr {
        let value = self.block_with(block, Some(ty), |b, value| b.settle(value, ty, block));
        self.settle(value, ty, block)
    }

    /// The value of a block: that of its last statement.
    pub(super) fn block_value(&mut self, block: &'a ast::Block, want: Want) -> Expr {
        self.block_with(block, want, |_, value| value)
    }

    /// The value of a block, after something was done with that of its last statement.
    fn block_with(
        &mut self,
        block: &'a ast::Block,
        want: Want,
        then: impl FnOnce(&mut Self, Expr) -> Expr,
    ) -> Expr {
        let Some((last, before)) = block.stmts.split_last() else {
            return self.void(block.span);
        };
        let ast::StmtKind::Expr(e) = &last.kind else {
            return self.steps(block);
        };
        self.scoped(|b| {
            let mut stmts = Vec::new();
            if let Some(at) = b.statements(before, &mut stmts) {
                if at + 1 == before.len() {
                    b.unreachable(last.span);
                }
                b.not_reached(last);
                return Expr::new(ExprKind::Block(stmts, None), TypeTable::NEVER, block.span);
            }
            let is_void = want == Some(TypeTable::VOID);
            let outer = std::mem::replace(&mut b.task_ok, is_void);
            let value = b.expr(e, want);
            b.task_ok = outer;
            let value = match b.c.kind(value.ty) {
                Ty::Task(_) if is_void => b.dropped(value),
                Ty::Task(_) => b.as_value(value, e),
                _ => value,
            };
            let value = then(b, value);
            b.after_defers(&stmts);
            if stmts.is_empty() {
                return value;
            }
            let ty = value.ty;
            if matches!(ty, TypeTable::VOID | TypeTable::NEVER) {
                stmts.push(Stmt {
                    span: value.span,
                    kind: StmtKind::Expr(value),
                });
                return Expr::new(ExprKind::Block(stmts, None), ty, block.span);
            }
            let kind = ExprKind::Block(stmts, Some(Box::new(value)));
            b.prove_value(Expr::new(kind, ty, block.span), want, last.span)
        })
    }

    /// Converts the value of a block to a refinement type where it stands, because what is known there proves the condition. A block that
    /// is a constant is evaluated as a whole.
    fn prove_value(&mut self, mut block: Expr, want: Want, span: Span) -> Expr {
        let Some(want) = want else {
            return block;
        };
        let inner = self.c.below_optionals(want);
        if !matches!(self.c.kind(inner), Ty::Refined(_)) || is_constant(&block) {
            return block;
        }
        if let ExprKind::Block(_, Some(value)) = &mut block.kind {
            let own = std::mem::replace(&mut **value, Expr::new(ExprKind::Error, want, span));
            **value = self.convert(own, want, span);
            block.ty = want;
        }
        block
    }

    // If

    /// The conditions of an `if`, and what holds in its branches.
    pub(super) fn if_head(&mut self, i: &'a ast::If) -> (Expr, Branch<'a>, Facts, Facts) {
        self.tested(&i.cond, &i.then)
    }

    /// The same for a condition and what runs if it holds.
    pub(super) fn tested(
        &mut self,
        cond: &'a ast::Condition,
        block: &'a ast::Block,
    ) -> (Expr, Branch<'a>, Facts, Facts) {
        let before = self.flow.fork();
        let from = self.names.len();
        let outer = std::mem::replace(&mut self.block, from);
        let condition = self.condition_list(cond, Some(block.span));
        let names = self.names.split_off(from);
        self.block = outer;
        let then = Branch {
            block,
            names,
            facts: self.flow.fork(),
        };
        self.flow.back(before.clone());
        if self.flow.is_on() {
            let changes = self.changes_of(&condition);
            self.end_changed(&changes);
        }
        self.assume(&condition, false);
        let otherwise = self.flow.fork();
        (condition, then, otherwise, before)
    }

    /// An `if` whose value is used, or that is the value of a block.
    pub(super) fn if_value(&mut self, i: &'a ast::If, span: Span, want: Want) -> Expr {
        let Some(or_else) = &i.or_else else {
            return match want {
                Some(TypeTable::VOID) => self.if_statement(i, span),
                Some(_) => self.without_else(i, span, want),
                None => self.first_right(
                    span,
                    &[&|b| b.if_statement(i, span), &|b| {
                        b.without_else(i, span, None)
                    }],
                ),
            };
        };
        let reported = self.c.diagnostics.len();
        let (condition, then, otherwise, before) = self.if_head(i);
        let otherwise = Branch {
            block: or_else,
            names: Vec::new(),
            facts: otherwise,
        };
        let (values, ty) = self.branch_values(&[then, otherwise], before, want);
        self.after_test(i, reported);
        self.lanes_chosen(i, or_else, span, reported);
        if ty == TypeTable::ERROR {
            return self.error(span);
        }
        let mut values = values.into_iter().map(Box::new);
        let (Some(then), otherwise) = (values.next(), values.next()) else {
            return self.error(span);
        };
        Expr::new(ExprKind::If(Box::new(condition), then, otherwise), ty, span)
    }

    /// An `if` whose value is needed, although it has none if its condition is false.
    fn without_else(&mut self, i: &'a ast::If, span: Span, want: Want) -> Expr {
        let reported = self.c.diagnostics.len();
        let (condition, then, otherwise, before) = self.if_head(i);
        let (then, end) = self.branch(&then, |b, block| b.block_value(block, want));
        self.after_test(i, reported);
        self.meet(before, vec![end, Some(otherwise)]);
        let then = Box::new(self.discarded(then));
        let kind = ExprKind::If(Box::new(condition), then, None);
        Expr::new(kind, TypeTable::VOID, span)
    }

    /// An `if` whose value nobody uses.
    pub(super) fn if_statement(&mut self, i: &'a ast::If, span: Span) -> Expr {
        let reported = self.c.diagnostics.len();
        let (condition, then, otherwise, before) = self.if_head(i);
        let (then, then_end) = self.branch(&then, Self::steps);
        self.after_test(i, reported);
        let Some(or_else) = &i.or_else else {
            self.meet(before, vec![then_end, Some(otherwise)]);
            let then = Box::new(to_type(then, TypeTable::VOID));
            let kind = ExprKind::If(Box::new(condition), then, None);
            return Expr::new(kind, TypeTable::VOID, span);
        };
        let otherwise = Branch {
            block: or_else,
            names: Vec::new(),
            facts: otherwise,
        };
        let (otherwise, other_end) = self.branch(&otherwise, Self::steps);
        let ty = match (&then_end, &other_end) {
            (None, None) => TypeTable::NEVER,
            _ => TypeTable::VOID,
        };
        self.meet(before, vec![then_end, other_end]);
        let kind = ExprKind::If(
            Box::new(condition),
            Box::new(to_type(then, ty)),
            Some(Box::new(to_type(otherwise, ty))),
        );
        Expr::new(kind, ty, span)
    }

    // Match

    pub(super) fn match_value(&mut self, m: &'a ast::Match, span: Span, want: Want) -> Expr {
        self.match_with(m, span, |b, branches, before| {
            b.branch_values(branches, before, want)
        })
    }

    /// A `match` whose value nobody uses.
    pub(super) fn match_statement(&mut self, m: &'a ast::Match, span: Span) -> Expr {
        self.match_with(m, span, |b, branches, before| {
            let mut values = Vec::with_capacity(branches.len());
            let mut ends = Vec::with_capacity(branches.len());
            for branch in branches {
                let (value, end) = b.branch(branch, Self::steps);
                values.push(value);
                ends.push(end);
            }
            let leaves = ends.iter().all(Option::is_none);
            let ty = if leaves {
                TypeTable::NEVER
            } else {
                TypeTable::VOID
            };
            b.meet(before, ends);
            (values.into_iter().map(|v| to_type(v, ty)).collect(), ty)
        })
    }

    fn match_with(
        &mut self,
        m: &'a ast::Match,
        span: Span,
        bodies: impl FnOnce(&mut Self, &[Branch<'a>], Facts) -> (Vec<Expr>, TyId),
    ) -> Expr {
        let mut value = self.value(&m.value, None);
        let before = self.flow.fork();
        let (heads, is_complete) = self.heads(m, &mut value, span, None);
        let (patterns, branches): (Vec<_>, Vec<_>) = heads
            .into_iter()
            .map(|h| ((h.pattern, h.guard, h.span), h.branch))
            .unzip();
        let (values, ty) = bodies(self, &branches, before);
        if value.ty == TypeTable::NEVER {
            // No arm is ever reached.
            return Expr { span, ..value };
        }
        if ty == TypeTable::ERROR || value.ty == TypeTable::ERROR || !is_complete {
            let is_never = ty == TypeTable::NEVER && self.c.is_strict();
            let ty = if value.ty == TypeTable::ERROR && !is_never {
                TypeTable::ERROR
            } else {
                ty
            };
            return Expr::new(ExprKind::Error, ty, span);
        }
        let arms = patterns
            .into_iter()
            .zip(values)
            .map(|((pattern, guard, _), body)| Arm {
                pattern,
                guard: guard.map(|g: Code| g.expr),
                body,
            });
        let kind = ExprKind::Match(Box::new(value), arms.collect());
        Expr::new(kind, ty, span)
    }

    /// Patterns and guards of all arms, and whether every value has an arm. In views, each arm has a block, and its names are
    /// cells there. The patterns are for `value` as it is afterwards.
    pub(super) fn heads(
        &mut self,
        m: &'a ast::Match,
        value: &mut Expr,
        span: Span,
        blocks: Option<&[BlockId]>,
    ) -> (Vec<Head<'a>>, bool) {
        let ty = value.ty;
        let mut heads = Vec::with_capacity(m.arms.len());
        let mut arms = Vec::with_capacity(m.arms.len());
        let mut all_right = true;
        let opened = self.opened_name(&m.value, value);
        let mut is_some = false;
        let mut present = Vec::new();
        // What the guards before have changed since the value was read.
        let mut changes = Changes::default();
        for (i, arm) in m.arms.iter().enumerate() {
            // What the arms before don't match.
            let rest = self.flow.fork();
            let from = self.names.len();
            let outer = std::mem::replace(&mut self.block, from);
            let reported = self.c.diagnostics.len();
            self.binding = blocks.map(|b| b[i]);
            let Lowered { ir, pat, .. } = self.pattern(&arm.pattern, ty, true, Role::Arm);
            all_right &= self.c.diagnostics.len() == reported;
            let is_known = !self.is_changed(value, &changes);
            if is_known {
                self.matched(value, &ir, true);
            }
            if is_some
                && let Some(opened) = opened
                && let Some(var) = self.name_in_arm(opened, arm, from)
            {
                let whole = Pattern::Some(Box::new(Pattern::Bind(var)));
                if is_known {
                    self.matched(value, &whole, false);
                }
                present.push((i, whole));
            }
            self.binding = None;
            let guard = arm.guard.as_ref().map(|guard| match blocks {
                Some(blocks) => self.guard_of_view(guard, blocks[i]),
                None => {
                    let guard = self.condition(guard);
                    self.assume(&guard, true);
                    Code::constant(guard)
                }
            });
            let names = self.names.split_off(from);
            self.block = outer;
            let facts = self.flow.back(rest);
            if let Some(guard) = guard
                .as_ref()
                .filter(|_| blocks.is_none() && self.flow.is_on())
            {
                let changed = self.changes_of(&guard.expr);
                self.end_changed(&changed);
                changes.add(changed);
            }
            if guard.is_none() {
                if is_known {
                    self.not_matched(value, &ir);
                }
                is_some |= takes_none(&ir);
            }
            arms.push(patterns::Arm {
                pattern: pat,
                guarded: guard.is_some(),
            });
            heads.push(Head {
                pattern: ir,
                guard,
                branch: Branch {
                    block: &arm.body,
                    names,
                    facts,
                },
                span: arm.span,
            });
        }
        self.bind_present(value, &mut heads, present);
        // A wrong pattern could match anything, so nothing can be said about the others.
        if !all_right || self.c.has_error(ty) || ty == TypeTable::NEVER {
            return (heads, all_right);
        }
        let coverage = self.c.coverage(ty, &arms);
        // The first arm that a new name instead of a case or a constant may have made too wide.
        let too_wide = heads.iter().position(|head: &Head| {
            let mut names = head.branch.names.iter();
            names.any(
                |(_, name)| matches!(name, LocalName::Var(var) if self.vars[*var].is_mistaken()),
            )
        });
        for unreachable in &coverage.unreachable {
            let is_right = too_wide.is_none_or(|first| unreachable.arm <= first);
            self.never_reached(m, unreachable, is_right);
        }
        if coverage.missing.is_empty() && !coverage.more {
            return (heads, true);
        }
        self.missing_arms(m, &coverage, ty, span, blocks.is_some());
        (heads, false)
    }

    /// The name that a `match` is about, if it is for an optional that can't change: behind the arm for `none` it has a value.
    fn opened_name(&mut self, written: &ast::Expr, value: &Expr) -> Option<Opened> {
        let ast::ExprKind::Name(name) = written.kind else {
            return None;
        };
        let Ty::Optional(ty) = *self.c.kind(value.ty) else {
            return None;
        };
        let var = self.names.iter().rev().find(|(n, _)| *n == name);
        let is_fixed = match (&value.kind, var) {
            (_, Some((_, LocalName::Var(var)))) => !self.vars[*var].kind.is_mutable(),
            (ExprKind::Cell(cell), None) => {
                let comp = self.comp()?;
                match self.c.program.comps[comp].cells[*cell].kind {
                    // Behind `bind`, a property is what the parent gave, with its type.
                    CellKind::Prop => {
                        self.inside.is_none() || self.event_of_property(*cell).is_none()
                    }
                    CellKind::Computed(_) | CellKind::LastValue(_) => true,
                    _ => false,
                }
            }
            _ => false,
        };
        let refers = self.c.index.references.iter().rev();
        let def = refers.copied().find(|(span, _)| *span == written.span)?.1;
        is_fixed.then_some(Opened {
            name,
            span: written.span,
            ty,
            def,
        })
    }

    /// Gives an arm behind the one for `none` the value under the same name, unless the arm has no use for it or a name of
    /// its own that is the same.
    fn name_in_arm(&mut self, opened: Opened, arm: &ast::Arm, from: usize) -> Option<PatternVar> {
        let is_taken = self.names[from..].iter().any(|(n, _)| *n == opened.name);
        if is_taken || !has_word(self.c.text(arm.span), opened.name.as_str()) {
            return None;
        }
        Some(self.bind_again(opened.name, opened.span, opened.ty, opened.def))
    }

    /// Lets arms set the names that stand for the value itself. An arm that takes everything does it with its own pattern. For
    /// the others, the value is there twice.
    fn bind_present(
        &mut self,
        value: &mut Expr,
        heads: &mut [Head<'a>],
        present: Vec<(usize, Pattern)>,
    ) {
        if present.is_empty() {
            return;
        }
        if present
            .iter()
            .all(|(i, _)| matches!(heads[*i].pattern, Pattern::Any))
        {
            for (i, whole) in present {
                heads[i].pattern = whole;
            }
            return;
        }
        let ty = self.c.ty(Ty::Tuple(vec![value.ty, value.ty]));
        let both = ExprKind::Tuple(vec![value.clone(), value.clone()]);
        *value = Expr::new(both, ty, value.span);
        let mut present = present.into_iter().peekable();
        for (i, head) in heads.iter_mut().enumerate() {
            let whole = present.next_if(|(at, _)| *at == i);
            let whole = whole.map_or(Pattern::Any, |(_, whole)| whole);
            let own = std::mem::replace(&mut head.pattern, Pattern::Any);
            head.pattern = Pattern::Tuple(vec![own, whole]);
        }
    }

    /// An arm or alternative that nothing gets to. If the arms before it are as they are meant, it can go.
    fn never_reached(
        &mut self,
        m: &'a ast::Match,
        what: &patterns::Unreachable,
        before_is_right: bool,
    ) {
        let arm = &m.arms[what.arm];
        let mut diagnostic = Diagnostic::warning(
            "match.unreachable",
            what.span,
            if what.impossible {
                "no value can match this, because a part of it has a type without values"
            } else if what.whole {
                "no value gets here, because the arms before match all of them"
            } else {
                "no value is matched by this alternative, because something before matches all of them"
            },
        );
        if let Some(by) = what.covered_by {
            diagnostic = diagnostic.label(m.arms[by].pattern.span, "this matches them");
        }
        if what.whole && before_is_right {
            let line = self.c.whole_line(arm.span);
            diagnostic = diagnostic.fix(FixStatus::Likely, "remove the arm", line, "");
        }
        self.report(diagnostic);
    }

    fn missing_arms(
        &mut self,
        m: &'a ast::Match,
        coverage: &patterns::Coverage,
        ty: TyId,
        span: Span,
        in_views: bool,
    ) {
        if let Ty::Enum(id, _) = self.c.kind(self.c.below_optionals(ty)) {
            let cases = &self.c.program.enums[*id].cases;
            let mut names: Vec<_> = cases.iter().map(|case| case.name.as_str()).collect();
            names.sort_unstable();
            if names.windows(2).any(|two| two[0] == two[1]) {
                // No arm can be for the second of two cases with one name. The enum has been reported.
                return;
            }
        }
        let shown = self.show(ty);
        let word = Span::new(span.file, span.start, m.value.span.end);
        let examples = coverage.missing.iter().take(4).map(|m| &m.example);
        let mut list = crate::text::list_of_names(examples);
        if coverage.missing.len() > 4 || coverage.more {
            list.push_str(" and more");
        }
        let diagnostic = Diagnostic::error(
            "match.missing",
            word,
            if list.is_empty() {
                format!("not every `{shown}` has an arm")
            } else if list == "`value`" {
                "no arm is for the case that there is a value".to_string()
            } else {
                format!("no arm is for {list}")
            },
        );
        let diagnostic = match self.c.kind(ty) {
            Ty::Refined(_) => diagnostic.note(format!(
                "a `match` doesn't look at the condition of `{shown}`; `case _` can be the last arm"
            )),
            Ty::Enum(id, _)
                if self.is_drop_item(*id)
                    && (coverage.missing.iter()).any(|m| m.pattern.starts_with("picture")) =>
            {
                diagnostic.note(super::dropped::PASTED)
            }
            _ => diagnostic,
        };
        let mut patterns: Vec<&str> = Vec::new();
        for missing in &coverage.missing {
            patterns.push(&missing.pattern);
        }
        if coverage.more || patterns.len() > 8 {
            patterns = vec!["_"];
        }
        let (at, text) = self.new_arms(m, &patterns, span, in_views);
        let title = if patterns.len() == 1 {
            "add the arm"
        } else {
            "add the arms"
        };
        self.report(diagnostic.fix(FixStatus::Likely, title, at, text));
    }

    /// Arms to add, in the style of those that are there.
    fn new_arms(
        &self,
        m: &ast::Match,
        patterns: &[&str],
        span: Span,
        in_views: bool,
    ) -> (Span, String) {
        let text = &self.c.project.sources.file(span.file).text;
        let indent_of = |at: u32| {
            let line = text[..at as usize].rfind('\n').map_or(0, |i| i + 1);
            let rest = &text[line..at as usize];
            let width = rest.len() - rest.trim_start().len();
            rest[..width].to_string()
        };
        // An empty block is a view that shows nothing.
        let body = match in_views {
            true => "{ }",
            false => "=> panic(\"not written yet\")",
        };
        let Some(last) = m.arms.last() else {
            // `match e { }`
            let open = text[m.value.span.end as usize..span.end as usize].find('{');
            let from = m.value.span.end + open.map_or(0, |at| at as u32 + 1);
            let outer = indent_of(span.start);
            let mut new: String = patterns
                .iter()
                .map(|p| format!("\n{outer}  case {p} {body}"))
                .collect();
            new.push_str(&format!("\n{outer}"));
            let end = span.end.saturating_sub(1).max(from);
            return (Span::new(span.file, from, end), new);
        };
        let between = &text[last.span.end as usize..span.end as usize];
        let new = if between.contains('\n') {
            let indent = indent_of(last.span.start);
            let arms = patterns.iter();
            arms.map(|p| format!("\n{indent}case {p} {body}")).collect()
        } else {
            let arms = patterns.iter();
            arms.map(|p| format!(", case {p} {body}")).collect()
        };
        (last.span.at_end(), new)
    }
}

/// The last expression of a block, if that is what its last statement is.
pub(super) fn last_value(block: &ast::Block) -> Option<&ast::Expr> {
    match block.stmts.last().map(|s| &s.kind) {
        Some(ast::StmtKind::Expr(e)) => Some(e),
        _ => None,
    }
}

/// The place that a message about the value of a block is for.
fn value_span(block: &ast::Block) -> Span {
    block.stmts.last().map_or(block.span, |s| s.span)
}

/// Lets code that never ends stand where a type is expected.
pub(super) fn to_type(value: Expr, ty: TyId) -> Expr {
    if value.ty != TypeTable::NEVER || ty == TypeTable::NEVER {
        return value;
    }
    let span = value.span;
    let kind = ExprKind::Convert(Conversion::FromNever, Box::new(value));
    Expr::new(kind, ty, span)
}
