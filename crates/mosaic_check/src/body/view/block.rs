//! What can stand in a block of views.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{
    Arm, Attr, BlockId, CellKind, Code, Const, Expr, ExprKind, Iter, Node, Provided, Ty, TyId,
    TypeTable, View, ViewArm, ViewKind,
};
use mosaic_syntax::ast::{self, Ident, PatternKind, StmtKind};

use super::super::control::{Branch, End};
use super::super::infer::Given;
use super::super::ops::Test;
use super::super::pattern::Role;
use super::super::{Body, LocalName, Ret, VarKind};
use crate::comps::{Loop, no_code};
use crate::decl::Def;
use crate::effects::EffectKind;
use crate::types::Wanted;

impl<'a> Body<'_, 'a> {
    /// The views of a block, whose names end with it.
    pub(in crate::body) fn views(&mut self, block: &'a ast::Block, out: &mut Vec<View>) {
        self.scoped(|b| {
            for stmt in &block.stmts {
                b.view_statement(stmt, out);
            }
        });
    }

    /// One statement in a block of views.
    pub(in crate::body) fn view_statement(&mut self, stmt: &'a ast::Stmt, out: &mut Vec<View>) {
        let span = stmt.span;
        self.c.broken.unit(span);
        match &stmt.kind {
            StmtKind::Let {
                mutable,
                pattern,
                ty,
                value,
                or_else,
            } => {
                if *mutable {
                    self.no_variable(span);
                }
                if let Some(block) = or_else {
                    self.no_else(pattern, value, block, span);
                }
                self.view_let(pattern, ty.as_ref(), value, or_else.is_some());
            }
            StmtKind::Expr(e) => self.view(e, out),
            StmtKind::For {
                pattern,
                iter,
                key,
                body,
            } => self.view_for(pattern, iter, key.as_ref(), body, span, out),
            StmtKind::Provide { name, value, body } => {
                self.view_provide(name, value, body, span, out);
            }
            StmtKind::Return(Some(value)) => {
                self.not_in_views(stmt);
                self.view(value, out);
            }
            _ => self.not_in_views(stmt),
        }
    }

    // What doesn't belong here

    fn no_variable(&mut self, span: Span) {
        let text = self.c.text(span);
        let word = Span::new(span.file, span.start, span.start + 3);
        let diagnostic = Diagnostic::error(
            "view.statement",
            word,
            "views are made again whenever something changes, so they have no variables",
        )
        .note("what a component remembers is a `state` among its members");
        self.report(if text.starts_with("var") {
            diagnostic.fix(
                FixStatus::Likely,
                "give the name to a value that doesn't change",
                word,
                "let",
            )
        } else {
            diagnostic
        });
    }

    fn no_else(
        &mut self,
        pattern: &'a ast::Pattern,
        value: &'a ast::Expr,
        block: &'a ast::Block,
        span: Span,
    ) {
        let before = Span::new(span.file, value.span.end, block.span.start);
        let word = self.c.text(before).find("else").map_or(0, |at| at as u32);
        let word = before.start + word;
        let (pattern, value) = (self.c.text(pattern.span), self.c.text(value.span));
        let note = format!("show what needs it inside of `if let {pattern} = {value} {{ … }}`");
        self.report(
            Diagnostic::error(
                "view.statement",
                Span::new(span.file, word, word + 4),
                "a block of views can't be left, so there is no `else` here",
            )
            .note(note),
        );
    }

    fn not_in_views(&mut self, stmt: &'a ast::Stmt) {
        let word = |len| Span::new(stmt.span.file, stmt.span.start, stmt.span.start + len);
        let (at, message) = match &stmt.kind {
            StmtKind::Return(_) => (
                word(6),
                "every view in a block is shown, so there is nothing to return",
            ),
            StmtKind::Assign { .. } => (
                stmt.span,
                "views only show what there is; values change in handlers and functions",
            ),
            StmtKind::While(..) => (
                word(5),
                "views have no `while`; `for` shows something for each item of a list",
            ),
            StmtKind::Break => (word(5), "a loop of views shows all of its items"),
            StmtKind::Continue => (word(8), "a loop of views shows all of its items"),
            StmtKind::Defer(_) => (word(5), "views don't end; `defer` belongs into `mount`"),
            StmtKind::Expect(_) => (word(6), "`expect` belongs into a test"),
            StmtKind::Go(_) => (word(2), "`go` belongs into a gesture"),
            _ => (stmt.span, "only views can stand here"),
        };
        let mut diagnostic = Diagnostic::error("view.statement", at, message);
        match &stmt.kind {
            StmtKind::Return(Some(value)) => {
                let before = Span::new(at.file, at.start, value.span.start);
                diagnostic = diagnostic.fix(FixStatus::Likely, "remove `return`", before, "");
            }
            StmtKind::Continue | StmtKind::Break => {
                diagnostic = diagnostic
                    .note("put what is shown into an `if`, or go through `items.filter(…)`");
            }
            _ => {}
        }
        self.report(diagnostic);
    }

    // Single views

    /// Shows an expression.
    pub(in crate::body) fn view(&mut self, e: &'a ast::Expr, out: &mut Vec<View>) {
        match &e.kind {
            ast::ExprKind::Paren(inner) => self.view(inner, out),
            ast::ExprKind::Error => {}
            ast::ExprKind::If(i) => self.view_if(i, e.span, out),
            ast::ExprKind::Match(m) => self.view_match(m, e.span, out),
            ast::ExprKind::Block(block) => self.views(block, out),
            ast::ExprKind::Binary(op @ (ast::BinaryOp::And | ast::BinaryOp::Or), cond, shown)
                if is_shown(shown) =>
            {
                self.view_and(*op == ast::BinaryOp::And, e.span, cond, shown, out);
            }
            ast::ExprKind::Call(call) if is_path(&call.callee) => {
                self.enter(Ret::Nothing, false);
                let (target, given) = self.apart(|b| b.call_head(call, e.span, None));
                if let super::super::members::Target::Other(id) = target
                    && self.c.others[id].is_view()
                {
                    // Nothing was evaluated to find it.
                    self.leave();
                    let kind = self.c.view_sig(id).map(|sig| sig.shows());
                    let kind = kind.unwrap_or_default();
                    self.c.index.types.push((e.span, kind.ty()));
                    if !self.c.is_unclear(id) {
                        self.stands_here(kind, Some(given.name), e.span);
                    }
                    let marks = self.c.diagnostics.len();
                    self.use_component(id, given, out);
                    self.is_for_package(id, given, marks);
                    return;
                }
                let marks = self.c.diagnostics.len();
                let wanted = self.holds.kind.ty();
                let mut value = self.apart(|b| b.call_target(target, given, Some(wanted)));
                self.c.index.types.push((e.span, value.ty));
                if self.hides_component(call, value.ty, marks) {
                    value = self.error(e.span);
                }
                self.shown_value(value, e, out);
            }
            _ => {
                self.enter(Ret::Nothing, false);
                let value = self.apart(|b| {
                    b.task_ok = true;
                    b.expr(e, Some(b.holds.kind.ty()))
                });
                self.shown_value(value, e, out);
            }
        }
    }

    /// Ends the code of an expression that is shown.
    fn shown_value(&mut self, value: Expr, e: &'a ast::Expr, out: &mut Vec<View>) {
        let value = self.without_refinement(value);
        let span = e.span;
        if let Some(kind) = ViewKind::of(value.ty) {
            self.slot_stands_here(&value, kind, span);
            let value = self.end_code(value);
            out.push(self.slot(value, span));
            return;
        }
        match *self.c.kind(value.ty) {
            Ty::Str => {
                self.stands_here(ViewKind::Flat, None, span);
                let value = self.end_code(value);
                out.push(self.text(value, span));
            }
            _ => {
                self.not_a_view(&value, e);
                self.end_code(value);
            }
        }
    }

    /// Shows a value of the type `View`. A function that only makes a component is replaced by it.
    fn slot(&mut self, value: Code, span: Span) -> View {
        if self.in_text {
            self.not_in_text(span, "a value of the type `View`");
        }
        if let Some(usage) = self.c.made_by(&value) {
            return View::Comp(Box::new(usage));
        }
        View::Slot { value, span }
    }

    /// A string among views.
    fn text(&mut self, text: Code, span: Span) -> View {
        View::Node(Box::new(Node {
            kind: match self.in_text {
                true => NodeKind::Span,
                false => NodeKind::Text,
            },
            comp: None,
            attrs: vec![Attr {
                prop: PropId::Text,
                value: text,
            }],
            rules: Vec::new(),
            handlers: Vec::new(),
            gestures: Vec::new(),
            is_root: false,
            children: Vec::new(),
            span,
        }))
    }

    fn not_a_view(&mut self, value: &Expr, e: &'a ast::Expr) {
        if self.c.has_error(value.ty) || value.ty == TypeTable::NEVER {
            return;
        }
        let shown = self.show(value.ty);
        let text = self.c.text(e.span);
        let diagnostic = match self.c.kind(value.ty).clone() {
            Ty::Void | Ty::Task(_) => {
                let diagnostic = Diagnostic::error(
                    "view.type",
                    e.span,
                    "this shows nothing, and views do nothing else",
                );
                diagnostic.note(
                    "what a component does belongs into a handler, a function, `watch` or `mount`",
                )
            }
            Ty::Optional(inner) if ViewKind::of(inner).is_some() || inner == TypeTable::STR => {
                let name = match text.rsplit('.').next() {
                    Some(last) if is_name(last) => last,
                    _ => "shown",
                };
                Diagnostic::error(
                    "view.type",
                    e.span,
                    format!("`{}` can be `none`", self.shorten(e.span)),
                )
                .fix(
                    FixStatus::Certain,
                    "show it if it is there",
                    e.span,
                    format!("if let {name} = {text} {{ {name} }}"),
                )
            }
            Ty::List(inner) if ViewKind::of(inner).is_some() => {
                Diagnostic::error("view.type", e.span, "this is a list of views, not a view").fix(
                    FixStatus::Likely,
                    "show each of them",
                    e.span,
                    format!("for (i, view) in {text}.enumerated() key i {{ view }}"),
                )
            }
            Ty::List(inner) if inner == TypeTable::STR => {
                Diagnostic::error("view.type", e.span, "this is a list of texts, not one text").fix(
                    FixStatus::Likely,
                    "show each of them",
                    e.span,
                    format!("for text in {text} {{ text }}"),
                )
            }
            Ty::Func { params, ret, .. } if ViewKind::of(ret).is_some() && params.is_empty() => {
                Diagnostic::error("view.type", e.span, "this is a function that makes a view").fix(
                    FixStatus::Certain,
                    "call it",
                    e.span.at_end(),
                    "()",
                )
            }
            _ => {
                let is_flat = self.holds.kind == ViewKind::Flat;
                let diagnostic = Diagnostic::error(
                    "view.type",
                    e.span,
                    match is_flat {
                        true => {
                            format!("this is a `{shown}`, and only views and texts can be shown")
                        }
                        false => {
                            format!("this is a `{shown}`, and only things in space can stand here")
                        }
                    },
                );
                if is_flat && self.c.is_describable(value.ty, &self.env) && !text.contains('"') {
                    let new = match is_name(text) {
                        true => format!("\"${text}\""),
                        false => format!("\"${{{text}}}\""),
                    };
                    diagnostic.fix(FixStatus::Certain, "put it into a text", e.span, new)
                } else if let Ty::Enum(id, _) = *self.c.kind(value.ty)
                    && self.c.is_load(id)
                {
                    let note = self.how_to_read(e.span);
                    diagnostic.note(note)
                } else {
                    diagnostic
                }
            }
        };
        self.report(diagnostic);
    }

    // Names

    /// `let` among views. Each name becomes a cell of the block around.
    fn view_let(
        &mut self,
        pattern: &'a ast::Pattern,
        ty: Option<&'a ast::Type>,
        value: &'a ast::Expr,
        has_else: bool,
    ) {
        let ty = ty.map(|t| {
            let written = self.written(t);
            if matches!(written, TypeTable::VOID | TypeTable::NEVER) {
                self.c.no_value(t.span, written, "a name");
                return TypeTable::ERROR;
            }
            written
        });
        let (_, block) = self.here();
        self.enter(Ret::Nothing, false);
        let value = self.apart(|b| match ty {
            Some(ty) if !has_else => b.check(value, ty),
            _ => b.value(value, None),
        });
        let found = value.ty;
        if let PatternKind::Name(name) = &pattern.kind {
            let term = self.term_of(&value);
            let code = self.end_code(value);
            let ty = match ty {
                Some(ty) => ty,
                // `else` was reported, and the name would have had the value inside.
                None if has_else => TypeTable::ERROR,
                None => found,
            };
            let name = Ident {
                name: *name,
                span: pattern.span,
            };
            let ty = if ty == TypeTable::NEVER {
                TypeTable::ERROR
            } else {
                ty
            };
            let cell = self.block_cell(block, name, ty, CellKind::Let(code));
            let var = self.declare_cell(name, ty, cell);
            self.same_term(var, term);
            return;
        }
        let whole = Ident {
            name: Symbol::EMPTY,
            span: pattern.span,
        };
        let code = self.end_code(value);
        let cell = self.block_cell(block, whole, found, CellKind::Let(code));
        // The pattern is matched once for each name in it.
        self.enter(Ret::Nothing, false);
        let from = self.names.len();
        let reported = self.c.diagnostics.len();
        let lowered = self.apart(|b| b.pattern(pattern, found, has_else, Role::Bind(VarKind::Let)));
        if !has_else {
            self.must_always_match(pattern, &lowered, found, true);
        }
        let is_wrong = has_else || self.c.diagnostics.len() > reported;
        let names: Vec<LocalName> = self.names[from..].iter().map(|(_, n)| *n).collect();
        let locals = self.leave().locals;
        for name in names {
            let LocalName::Var(var) = name else {
                continue;
            };
            let variable = &self.vars[var];
            let (ty, local, span) = (variable.ty, variable.local, variable.span);
            let name = Ident {
                name: variable.name,
                span,
            };
            let code = if is_wrong || self.c.has_error(ty) {
                no_code(span)
            } else {
                let whole = Expr::new(ExprKind::Cell(cell), found, pattern.span);
                let arm = Arm {
                    pattern: lowered.ir.clone(),
                    guard: None,
                    body: Expr::new(ExprKind::Local(local), ty, span),
                };
                Code {
                    locals: locals.clone(),
                    expr: Expr::new(ExprKind::Match(Box::new(whole), vec![arm]), ty, span),
                    deps: Default::default(),
                    needs_size: false,
                }
            };
            let cell = self.block_cell(block, name, ty, CellKind::Let(code));
            self.vars[var].cell = Some(cell);
            self.track(var);
        }
    }

    // If and match

    fn view_if(&mut self, i: &'a ast::If, span: Span, out: &mut Vec<View>) {
        let then = self.inner_block();
        let reported = self.c.diagnostics.len();
        self.enter(Ret::Nothing, false);
        let (cond, branch, otherwise, before) = self.apart(|b| {
            b.binding = Some(then);
            b.if_head(i)
        });
        let cond = self.end_code(cond);
        let mut ends = vec![self.view_branch(&branch, then)];
        self.after_test(i, reported);
        let or_else = match &i.or_else {
            Some(block) => {
                let id = self.inner_block();
                let branch = Branch {
                    block,
                    names: Vec::new(),
                    facts: otherwise,
                };
                ends.push(self.view_branch(&branch, id));
                Some(id)
            }
            None => {
                ends.push(Some(otherwise));
                None
            }
        };
        self.meet(before, ends);
        out.push(View::If {
            cond,
            then,
            or_else,
            span,
        });
    }

    /// `ok && Text("Fine")`, which is an `if` here.
    fn view_and(
        &mut self,
        is_and: bool,
        span: Span,
        cond: &'a ast::Expr,
        shown: &'a ast::Expr,
        out: &mut Vec<View>,
    ) {
        let then = self.inner_block();
        self.enter(Ret::Nothing, false);
        let (value, is_bool, before) = self.apart(|b| {
            let before = b.flow.fork();
            let value = b.value(cond, Some(TypeTable::BOOL));
            let is_bool = b.fits(value.ty, TypeTable::BOOL);
            if is_bool {
                b.assume(&value, is_and);
            }
            (value, is_bool, before)
        });
        let test = match is_bool {
            true => None,
            false => self.test_for(value.ty, cond.span, Some(shown.span)),
        };
        let ty = value.ty;
        let value = match is_bool {
            true => self.convert(value, TypeTable::BOOL, cond.span),
            false => Expr::new(ExprKind::Error, TypeTable::BOOL, cond.span),
        };
        let value = self.end_code(value);
        let from = self.names.len();
        let outer = std::mem::replace(&mut self.block, from);
        if test.as_ref().is_some_and(|test| !test.before.is_empty()) {
            self.name_again(ty, cond.span, Some(then));
        }
        self.fill(then, |b, out| b.view(shown, out));
        self.end_names(from);
        self.block = outer;
        self.flow.back(before);
        out.push(View::If {
            cond: value,
            then,
            or_else: None,
            span,
        });

        let word = if is_and { "&&" } else { "||" };
        let mut diagnostic = Diagnostic::error(
            "view.type",
            span,
            format!("`{word}` joins two conditions, and here a view stands after it"),
        );
        let text = self.c.text(cond.span);
        let is_known = is_bool || test.is_some();
        let new = match (is_and, test) {
            (true, Some(Test { before, after, .. })) => format!("{before}{text}{after}"),
            (true, None) => text.into(),
            (false, _) => format!("!({text})"),
        };
        if is_known && (is_and || is_bool) {
            let inner = without_parens(shown).span;
            let edit = |span: Span, text: String| Edit { span, text };
            let status = match is_and && is_bool {
                true => FixStatus::Certain,
                false => FixStatus::Likely,
            };
            diagnostic = diagnostic.fix_edits(
                status,
                "show it only sometimes with `if`",
                vec![
                    edit(
                        Span::new(span.file, span.start, inner.start),
                        format!("if {new} {{ "),
                    ),
                    edit(Span::new(span.file, inner.end, span.end), " }".into()),
                ],
            );
        } else {
            diagnostic = diagnostic.note("show a view only sometimes with `if … { … }`");
        }
        self.report(diagnostic);
    }

    /// Fills the block of a branch, where the names and facts of its condition hold.
    fn view_branch(&mut self, branch: &Branch<'a>, id: BlockId) -> End {
        let (_, end) = self.branch(branch, |b, block| {
            b.fill(id, |b, out| b.views(block, out));
            b.void(block.span)
        });
        end
    }

    fn view_match(&mut self, m: &'a ast::Match, span: Span, out: &mut Vec<View>) {
        let blocks: Vec<BlockId> = m.arms.iter().map(|_| self.inner_block()).collect();
        self.enter(Ret::Nothing, false);
        let (value, heads, is_complete, before) = self.apart(|b| {
            let mut value = b.value(&m.value, None);
            let before = b.flow.fork();
            let (heads, is_complete) = b.heads(m, &mut value, span, Some(&blocks));
            (value, heads, is_complete, before)
        });
        let is_right = is_complete && value.ty != TypeTable::ERROR && value.ty != TypeTable::NEVER;
        let value = self.end_code(value);
        let mut arms = Vec::with_capacity(heads.len());
        let mut ends = Vec::with_capacity(heads.len());
        for (head, body) in heads.into_iter().zip(blocks) {
            ends.push(self.view_branch(&head.branch, body));
            arms.push(ViewArm {
                pattern: head.pattern,
                guard: head.guard,
                body,
            });
        }
        self.meet(before, ends);
        if is_right {
            out.push(View::Match { value, arms, span });
        }
    }

    // For

    fn view_for(
        &mut self,
        pattern: &'a ast::Pattern,
        iter: &'a ast::Expr,
        key: Option<&'a ast::Expr>,
        block: &'a ast::Block,
        span: Span,
        out: &mut Vec<View>,
    ) {
        let body = self.inner_block();
        self.enter(Ret::Nothing, false);
        let (items, item) = self.apart(|b| b.items(iter));
        let before = self.flow.fork();
        self.scoped(|b| {
            let lowered = b.apart(|b| {
                b.binding = Some(body);
                b.pattern(pattern, item, false, Role::Bind(VarKind::Pattern))
            });
            b.are_items(body);
            b.name_item(pattern, iter);
            b.must_always_match(pattern, &lowered, item, false);
            let ir = lowered.ir;
            if let Some(items) = &items {
                b.going_through(items, &ir);
            }
            let (value, range) = match items {
                Some(Iter::Value(value)) => (Some(value), None),
                Some(Iter::Range {
                    start,
                    end,
                    exclusive,
                }) => {
                    let ty = b.c.ty(Ty::Tuple(vec![start.ty, end.ty]));
                    let ends = ExprKind::Tuple(vec![start, end]);
                    (Some(Expr::new(ends, ty, iter.span)), Some(exclusive))
                }
                None => (None, None),
            };
            let is_right = value.is_some();
            let is_counted = range.is_some() || value.as_ref().is_some_and(|v| b.are_indices(v));
            let value = value.unwrap_or_else(|| b.error(iter.span));
            let value = b.end_code(value);
            let (comp, outer) = b.here();
            b.inside = Some((comp, body));
            let key = key.map(|key| b.loop_key(key));
            b.inside = Some((comp, outer));
            b.fill(body, |b, out| b.views(block, out));
            if !is_right {
                return;
            }
            if key.is_none() && !is_counted {
                let of = &b.c.program.comps[comp];
                let names = of.blocks[body].params.iter().map(|cell| {
                    let cell = &of.cells[*cell];
                    (cell.name, cell.ty)
                });
                let names = names.collect();
                b.c.comps[comp].loops.push(Loop {
                    body,
                    head: Span::new(span.file, span.start, iter.span.end),
                    names,
                    module: b.env.module,
                });
            }
            out.push(View::For {
                iter: value,
                range,
                pattern: ir,
                key,
                body,
                span,
            });
        });
        self.flow.back(before);
    }

    /// Whether a value is `items.indices` of a list: each number is its own position, as in a range.
    fn are_indices(&self, value: &Expr) -> bool {
        let ExprKind::Call(func, ..) = value.kind else {
            return false;
        };
        self.c.program.funcs[func].name == "List.indices" && self.c.is_std_func(func)
    }

    /// Notes that the names in a block stand for items, which are copies.
    fn are_items(&mut self, body: BlockId) {
        let (comp, _) = self.here();
        let comp = &mut self.c.program.comps[comp];
        for cell in &comp.blocks[body].params {
            comp.cells[*cell].kind = CellKind::Item;
        }
    }

    fn loop_key(&mut self, key: &'a ast::Expr) -> Code {
        self.enter(Ret::Nothing, false);
        let value = self.apart(|b| b.value(key, None));
        let equatable = crate::decl::Structural::Equatable;
        if !self.c.has_error(value.ty) && !self.c.has(value.ty, equatable, &self.env) {
            let shown = self.show(value.ty);
            self.report(Diagnostic::error(
                "view.key",
                key.span,
                format!("a `{shown}` can't tell items apart, because its values can't be compared"),
            ));
        }
        self.end_code(value)
    }

    // Provide

    fn view_provide(
        &mut self,
        path: &'a ast::Path,
        value: &'a ast::Expr,
        block: &'a ast::Block,
        span: Span,
        out: &mut Vec<View>,
    ) {
        let entry = self.c.path_entry(path, self.env.module, Wanted::Need);
        let name = path.parts.last().map_or(span, |p| p.span);
        let def = entry.map_or(Def::Error, |e| e.def);
        let view = match def {
            Def::Context(id) => {
                let ty = self.c.program.contexts[id].ty;
                self.enter(Ret::Nothing, false);
                let value = self.apart(|b| b.context_value(value, ty, name));
                Some((id, self.end_code(value)))
            }
            _ => None,
        };
        let provided = match def {
            Def::Context(_) => None,
            Def::Service(service) => {
                self.c.implemented.push((name, service));
                self.provided(service, value, name)
            }
            Def::Error => {
                self.code(|b| b.expr(value, Some(TypeTable::ERROR)));
                None
            }
            other => {
                let what = self.c.what(other);
                let shown = self.c.text(name);
                let diagnostic = Diagnostic::error(
                    "service.not_a_service",
                    name,
                    format!("`{shown}` is {what}, not a service or context"),
                );
                self.report(diagnostic);
                self.code(|b| b.expr(value, Some(TypeTable::ERROR)));
                None
            }
        };
        if self.in_text {
            let word = Span::new(span.file, span.start, span.start + "provide".len() as u32);
            self.not_in_text(word, "`provide`");
        }
        let body = self.inner_block();
        self.fill(body, |b, out| b.views(block, out));
        if let Some((context, value)) = view {
            out.push(View::ProvideContext {
                context,
                value,
                body,
            });
        } else if let (Some(value), Def::Service(service)) = (provided, def) {
            out.push(View::ProvideService {
                service,
                value,
                body,
            });
        } else {
            // Something was reported. The views inside still count as those of this block.
            out.push(View::If {
                cond: Code::constant(Expr::new(
                    ExprKind::Const(Const::Bool(true)),
                    TypeTable::BOOL,
                    name,
                )),
                then: body,
                or_else: None,
                span: name,
            });
        }
    }

    /// The value for a context, which must have its type.
    pub(in crate::body) fn context_value(
        &mut self,
        value: &'a ast::Expr,
        ty: TyId,
        name: Span,
    ) -> Expr {
        let found = self.value(value, Some(ty));
        match self.try_convert(found, ty) {
            Ok(value) => value,
            Err(found) => {
                let (shown, wanted) = (self.show(found.ty), self.show(ty));
                let name = self.c.text(name);
                let diagnostic = Diagnostic::error(
                    "context.type",
                    value.span,
                    format!("the context `{name}` is a `{wanted}`, and this is a `{shown}`"),
                );
                self.report(diagnostic);
                self.error(value.span)
            }
        }
    }

    /// The implementation that a `provide` gives to the views inside.
    pub(super) fn provided(
        &mut self,
        service: mosaic_ir::ServiceId,
        value: &'a ast::Expr,
        name: Span,
    ) -> Option<Provided> {
        let mut inner = value;
        while let ast::ExprKind::Paren(e) = &inner.kind {
            inner = e;
        }
        let wanted = self.c.program.services[service].name;
        if let ast::ExprKind::Call(call) = &inner.kind
            && let ast::ExprKind::Name(name) = &call.callee.kind
            && let Some(sig) = self.c.services[service].made.clone()
            && let Some(entry) = self.c.lookup(self.env.module, *name)
            && entry.def == Def::Service(service)
        {
            // The implementation that the service has itself.
            let given = Given {
                type_args: &call.type_args,
                args: call.args.as_deref().unwrap_or(&[]),
                span: inner.span,
                name: call.callee.span,
                children: call.children.as_ref(),
                parens: call.args_span,
            };
            self.c.index.refer(call.callee.span, sig.def);
            let props = self.service_values(&sig, given);
            let comp = sig.comp()?;
            return Some(Provided { comp, props });
        }
        if let ast::ExprKind::Call(call) = &inner.kind
            && is_path(&call.callee)
        {
            self.enter(Ret::Nothing, false);
            let (target, given) = self.apart(|b| b.call_head(call, inner.span, None));
            self.leave();
            use super::super::members::Target;
            let id = match target {
                Target::Error => return None,
                Target::Other(id) if self.c.others[id].is_service() => Some(id),
                _ => None,
            };
            if let Some(id) = id {
                let sig = self.c.view_sig(id)?;
                let comp = sig.comp()?;
                let implements = self.c.program.comps[comp].implements.as_ref();
                let of = implements.map(|i| i.service);
                if of != Some(service) {
                    let of = of.map(|of| self.c.program.services[of].name);
                    let of = of.unwrap_or(Symbol::EMPTY);
                    self.quietly(given);
                    self.report(Diagnostic::error(
                        "service.not_a_service",
                        given.name,
                        format!(
                            "`{}` implements the service `{of}`, not `{wanted}`",
                            sig.sig.name
                        ),
                    ));
                    return None;
                }
                let props = self.service_values(&sig, given);
                return Some(Provided { comp, props });
            }
        }
        let _ = name;
        self.report(
            Diagnostic::error(
                "service.not_a_service",
                value.span,
                format!("`provide {wanted} = …` takes an implementation of the service"),
            )
            .note(format!(
                "`service Name for {wanted} {{ … }}` declares one, and `Name()` makes it"
            )),
        );
        None
    }

    /// `x.reload()` for an `async computed`.
    pub(in crate::body) fn reload(&mut self, cell: mosaic_ir::CellId, span: Span) -> Expr {
        self.effect(EffectKind::Action, span);
        Expr::new(ExprKind::Reload(cell), TypeTable::VOID, span)
    }
}

/// Whether an expression is made only of names: `a`, `a.b`.
pub(super) fn is_path(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::Name(_) | ast::ExprKind::SelfValue => true,
        ast::ExprKind::Member {
            object, optional, ..
        } => !optional && is_path(object),
        _ => false,
    }
}

fn without_parens(e: &ast::Expr) -> &ast::Expr {
    match &e.kind {
        ast::ExprKind::Paren(inner) => without_parens(inner),
        _ => e,
    }
}

/// Whether an expression looks like a view or a text, and not like a condition.
fn is_shown(e: &ast::Expr) -> bool {
    match &without_parens(e).kind {
        ast::ExprKind::Str(_) | ast::ExprKind::Raw(_) => true,
        ast::ExprKind::Call(call) => match &call.callee.kind {
            ast::ExprKind::Name(name) => name.as_str().starts_with(char::is_uppercase),
            ast::ExprKind::Member { name, .. } => {
                name.name.as_str().starts_with(char::is_uppercase)
            }
            _ => false,
        },
        _ => false,
    }
}

/// Whether a text is a single name.
pub(super) fn is_name(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
