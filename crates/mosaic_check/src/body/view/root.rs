//! The root view of a component, which takes the size, the look and the events that are given to the component.

use std::sync::Arc;

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{
    BlockId, CellKind, Code, CompId, CompUse, Const, Expr, ExprKind, FuncBody, FuncId, TypeTable,
    View, ViewKind,
};
use mosaic_syntax::ast::{self, ArgKind, ArgMode, Ident, StmtKind};

use super::super::Body;
use super::super::LocalName;
use super::sheet::{Sheet, moved};
use super::space::Holds;
use super::style::Ranked;
use crate::checker::Checker;
use crate::comps::{CodeRole, Sort};
use crate::decl::{ModuleId, Source};
use crate::suggest::similar;

/// The arguments of `semantics(…)`: those of the group "Meaning".
const MEANING: [&str; 16] = [
    "role",
    "label",
    "hint",
    "value_text",
    "value_now",
    "value_min",
    "value_max",
    "level",
    "checked",
    "selected",
    "expanded",
    "disabled",
    "live",
    "hidden",
    "inert",
    "href",
];

/// How deep functions of a component that give its root view can call each other.
const DEEP: usize = 8;

impl<'a> Checker<'a> {
    /// Lowers the views of a component, and finds its root.
    pub fn root_view(
        &mut self,
        comp: CompId,
        module: ModuleId,
        stmts: &[&'a ast::Stmt],
        semantics: &[&'a [ast::Arg]],
    ) {
        let mut body = self.comp_body(comp, module);
        body.role = Some(CodeRole::View);
        let mut meaning = Sheet::default();
        body.holds = Holds::of(body.c.program.comps[comp].shows);
        for args in semantics {
            let sheet = body.semantics(args);
            meaning.over(sheet, &body.c.program.types);
        }
        let reported = body.c.diagnostics.len();
        let in_text = body.c.is_in_text(comp);
        body.in_text = in_text;
        body.fill(BlockId(0), |b, out| {
            for stmt in stmts {
                b.view_statement(stmt, out);
            }
        });
        if in_text {
            body.no_box(semantics);
        }
        // A missing label says nothing about the views themselves.
        let is_wrong = |d: &Diagnostic| d.is_error() && d.code != "access.no_label";
        let is_right = !body.c.diagnostics[reported..].iter().any(is_wrong);
        if !body.count_roots(stmts) || !body.c.comps[comp].both_kinds.is_empty() {
            body.c.comps[comp].is_broken = true;
        } else {
            let mut calls = Vec::new();
            let found = body.mark_block(BlockId(0), &Arc::new(meaning), &mut calls);
            if !(found && is_right) {
                body.c.comps[comp].is_broken = true;
            }
        }
        body.end_names(0);
    }

    /// Whether a component that was made for a function has one root view. The first question finds it.
    fn has_root(&mut self, comp: CompId) -> bool {
        if let Some(known) = self.comps[comp].has_root {
            return known;
        }
        // A function that shows itself has none.
        self.comps[comp].has_root = Some(false);
        let module = self.comps[comp].module;
        let mut body = self.comp_body(comp, module);
        let reported = body.c.diagnostics.len();
        let count = body.c.program.comps[comp].blocks[BlockId(0)].views.len();
        let found = count == 1 && body.mark_block(BlockId(0), &Arc::default(), &mut Vec::new());
        // The place that needs one says so.
        self.diagnostics.truncate(reported);
        self.comps[comp].has_root = Some(found);
        found
    }

    /// The source of views, put into the braces of a container.
    pub fn inside_of(&self, container: &str, views: Span) -> String {
        let text = self.text(views);
        let source = &self.project.sources.file(views.file).text;
        let line = source[..views.start as usize].rfind('\n');
        let before = &source[line.map_or(0, |i| i + 1)..views.start as usize];
        if !before.trim().is_empty() {
            return format!("{container} {{ {text} }}");
        }
        // Texts over several lines would get other content, but those are rare among views.
        let inner = text.replace('\n', "\n  ");
        format!("{container} {{\n{before}  {inner}\n{before}}}")
    }

    /// The component that a call of a function makes, if the function does nothing else.
    pub(super) fn made_by(&mut self, value: &Code) -> Option<CompUse> {
        let ExprKind::Call(func, type_args, values) = &value.expr.kind else {
            return None;
        };
        let FuncBody::Expr(body) = &self.program.funcs[*func].body else {
            return None;
        };
        let ExprKind::MakeView(usage) = &body.kind else {
            return None;
        };
        let mut usage = (**usage).clone();
        for (_, prop) in &mut usage.props {
            let ExprKind::Local(param) = prop.expr.kind else {
                return None;
            };
            let argument = values.get(param.0 as usize)?;
            *prop = super::sheet::alone(&value.locals, argument.clone());
        }
        let args = usage
            .type_args
            .iter()
            .map(|t| self.subst(*t, type_args, None));
        usage.type_args = args.collect();
        usage.span = value.expr.span;
        Some(usage)
    }
}

impl<'a> Body<'_, 'a> {
    // Counting

    /// Whether there is one view, where the size and look of the component go.
    fn count_roots(&mut self, stmts: &[&'a ast::Stmt]) -> bool {
        let mut views: Vec<&'a ast::Stmt> = stmts
            .iter()
            .copied()
            .filter(|s| !matches!(s.kind, StmtKind::Let { .. }))
            .collect();
        if views.len() > 1 {
            // A call of something that doesn't exist, such as `useEffect(…)`, isn't meant as a view.
            views.retain(|s| !self.is_unknown_name(s.span));
            if views.is_empty() {
                return false;
            }
        }
        match &views[..] {
            [] => {
                let (comp, _) = self.here();
                let of = &self.c.program.comps[comp];
                let (name, span) = (of.name, of.span);
                let works = !of.watches.is_empty() || !of.mounts.is_empty();
                // `func render() -> View`, as elsewhere
                let mut funcs = of.funcs.iter();
                let render = funcs.find(|(name, func)| {
                    let func = &self.c.program.funcs[*func];
                    ViewKind::of(func.ret).is_some()
                        && func.params == 0
                        && !self.c.comps[comp].used.contains(name)
                });
                if render.is_none() && works {
                    self.show_nothing(span);
                    return true;
                }
                let note = match render {
                    Some((render, _)) => format!(
                        "nothing calls `{render}`: write its view directly among the members"
                    ),
                    None => "a component has one view among its members, such as a `Column { … }`"
                        .to_owned(),
                };
                self.report(
                    Diagnostic::error("component.root", span, format!("`{name}` shows nothing"))
                        .note(note),
                );
                false
            }
            [one] => self.count_inside(one),
            [first, .., last] => {
                let all = first.span.to(last.span);
                self.several_roots(
                    first.span,
                    views[1].span,
                    all,
                    self.are_together(stmts, all),
                );
                false
            }
        }
    }

    /// The root of a component that only works in the background: a branch without a view that is never taken.
    fn show_nothing(&mut self, span: Span) {
        let (comp, block) = self.here();
        let never = ExprKind::Const(Const::Bool(false));
        let nothing = View::If {
            cond: Code::constant(Expr::new(never, TypeTable::BOOL, span)),
            then: self.inner_block(),
            or_else: None,
            span,
        };
        let views = &mut self.c.program.comps[comp].blocks[block].views;
        views.push(nothing);
    }

    /// Whether a statement starts with a name that was reported as unknown.
    fn is_unknown_name(&self, stmt: Span) -> bool {
        self.c.diagnostics.iter().any(|d| {
            d.code == "name.unknown" && d.span.file == stmt.file && d.span.start == stmt.start
        })
    }

    /// The same for a block of the root view, which can also be empty.
    fn count_block(&mut self, block: &'a ast::Block) -> bool {
        let stmts: Vec<&'a ast::Stmt> = block.stmts.iter().collect();
        let is_empty = stmts.iter().all(|s| matches!(s.kind, StmtKind::Let { .. }));
        is_empty || self.count_roots(&stmts)
    }

    fn count_inside(&mut self, stmt: &'a ast::Stmt) -> bool {
        match &stmt.kind {
            StmtKind::Expr(e) => self.count_expr(e),
            StmtKind::Provide { body, .. } => self.count_block(body),
            StmtKind::For { iter, key, .. } => {
                let word = Span::new(stmt.span.file, stmt.span.start, stmt.span.start + 3);
                let is_key = key.as_ref().is_some_and(|key| ast::is_key_view(iter, key));
                let message = if is_key {
                    "`key` makes other views when its value changes, and the root view of a component stays"
                } else {
                    "a loop can show many views or none, and a component has one root view"
                };
                let diagnostic = Diagnostic::error("component.root", word, message);
                let diagnostic = self.in_column(diagnostic, stmt.span, self.container());
                self.report(diagnostic);
                false
            }
            // It was reported as something that doesn't belong here.
            _ => true,
        }
    }

    fn count_expr(&mut self, e: &'a ast::Expr) -> bool {
        match &e.kind {
            ast::ExprKind::Paren(inner) => self.count_expr(inner),
            ast::ExprKind::Block(block) => self.count_block(block),
            ast::ExprKind::If(i) => {
                let then = self.count_block(&i.then);
                let or_else = i.or_else.as_ref();
                or_else.is_none_or(|b| self.count_block(b)) && then
            }
            ast::ExprKind::Match(m) => {
                let mut is_right = true;
                for arm in &m.arms {
                    is_right &= self.count_block(&arm.body);
                }
                is_right
            }
            _ => true,
        }
    }

    /// Whether there is nothing but views in a part of a component, and no `state` or `watch` that can't go into a container.
    fn are_together(&self, stmts: &[&'a ast::Stmt], all: Span) -> bool {
        let text = |start, end| self.c.text(Span::new(all.file, start, end));
        let mut end = all.start;
        stmts
            .iter()
            .filter(|s| all.start <= s.span.start && s.span.end <= all.end)
            .all(|stmt| {
                let mut between = text(end, stmt.span.start).split(['\n', ';']).map(str::trim);
                end = stmt.span.end;
                between.all(|line| line.is_empty() || line.starts_with("//"))
            })
    }

    fn several_roots(&mut self, first: Span, second: Span, all: Span, are_together: bool) {
        let diagnostic = Diagnostic::error(
            "component.root",
            second,
            "a component has one root view, and this is another one",
        )
        .label(first, "the first one is here");
        let container = self.container();
        let (comp, _) = self.here();
        let things = &self.c.comps[comp].things;
        let diagnostic = match are_together {
            _ if !things.is_empty() => {
                let diagnostic =
                    diagnostic.note("a thing in space needs a scene to stand beside flat views");
                self.c.in_scene(diagnostic, things, self.env.module)
            }
            true => self.in_column(diagnostic, all, container),
            false if container == "Group" => {
                diagnostic.note("a `Group` around them makes them one")
            }
            false => diagnostic.note("a `Column`, `Row` or `Box` around them makes them one"),
        };
        self.report(diagnostic);
    }

    /// What can hold all views of this component.
    fn container(&self) -> &'static str {
        let (comp, _) = self.here();
        let is_mixed = !self.c.comps[comp].both_kinds.is_empty();
        match self.c.program.comps[comp].shows {
            ViewKind::Thing if !is_mixed => "Group",
            _ => "Column",
        }
    }

    /// Offers to put views into a container.
    fn in_column(&self, diagnostic: Diagnostic, views: Span, container: &str) -> Diagnostic {
        let mut edits = vec![Edit {
            span: views,
            text: self.c.inside_of(container, views),
        }];
        if container == "Group" {
            edits.extend(self.c.import_for_space(self.env.module, container));
        }
        let title = format!("put it all into a `{container}`");
        diagnostic.fix_edits(FixStatus::Likely, title, edits)
    }

    // Marking

    /// Marks the root of a block, and gives it what the component says about its meaning. Whether there is one is only
    /// known for functions now.
    fn mark_block(&mut self, id: BlockId, meaning: &Arc<Sheet>, calls: &mut Vec<FuncId>) -> bool {
        let (comp, _) = self.here();
        let views = std::mem::take(&mut self.c.program.comps[comp].blocks[id].views);
        let mut out = Vec::with_capacity(views.len());
        let mut is_right = views.len() <= 1;
        for view in views {
            is_right &= self.mark_root(id, view, meaning, calls, &mut out);
        }
        self.c.program.comps[comp].blocks[id].views = out;
        is_right
    }

    fn mark_root(
        &mut self,
        id: BlockId,
        mut view: View,
        meaning: &Arc<Sheet>,
        calls: &mut Vec<FuncId>,
        out: &mut Vec<View>,
    ) -> bool {
        let is_right = match &mut view {
            View::Node(node) => {
                node.is_root = true;
                let mut sheet = Sheet {
                    attrs: std::mem::take(&mut node.attrs),
                    rules: std::mem::take(&mut node.rules),
                };
                sheet.over((**meaning).clone(), &self.c.program.types);
                (node.attrs, node.rules) = (sheet.attrs, sheet.rules);
                true
            }
            View::Comp(usage) if self.c.is_router(usage.comp) => {
                let (comp, _) = self.here();
                // A window has no look of its own that would need a view.
                let is_right = self.c.apps.windows.contains(&comp);
                if !is_right {
                    let diagnostic = Diagnostic::error(
                        "component.root",
                        usage.span,
                        "`Router` has no root view of its own, and a component has one",
                    );
                    let diagnostic = self.in_column(diagnostic, usage.span, "Column");
                    self.report(diagnostic);
                }
                is_right
            }
            View::Comp(usage) => {
                let mut sheet = Sheet {
                    attrs: std::mem::take(&mut usage.outer),
                    rules: std::mem::take(&mut usage.outer_rules),
                };
                sheet.over((**meaning).clone(), &self.c.program.types);
                (usage.outer, usage.outer_rules) = (sheet.attrs, sheet.rules);
                let is_made = self.c.comps[usage.comp].sort == Sort::Made;
                let is_right = !is_made || self.c.has_root(usage.comp);
                if !is_right {
                    self.report(
                        Diagnostic::error(
                            "component.root",
                            usage.span,
                            "this function shows several views or none, and a component has one root view",
                        )
                        .note(format!(
                            "put the views of the function into a `{}`, or this call",
                            self.container()
                        )),
                    );
                }
                is_right
            }
            View::If { then, or_else, .. } => {
                let then = self.mark_block(*then, meaning, calls);
                or_else.is_none_or(|b| self.mark_block(b, meaning, calls)) && then
            }
            View::Match { arms, .. } => {
                let mut is_right = true;
                for arm in arms {
                    is_right &= self.mark_block(arm.body, meaning, calls);
                }
                is_right
            }
            View::ProvideContext { body, .. } | View::ProvideService { body, .. } => {
                self.mark_block(*body, meaning, calls)
            }
            // Counting has reported it.
            View::For { .. } => false,
            View::Slot { value, span } => {
                if let Some(usage) = self.c.made_by(value) {
                    let view = View::Comp(Box::new(usage));
                    return self.mark_root(id, view, meaning, calls, out);
                }
                let (comp, _) = self.here();
                if let ExprKind::Call(func, _, values) = &value.expr.kind
                    && self.c.funcs[*func].owner == crate::decl::Owner::Component(comp)
                    && !calls.contains(func)
                    && calls.len() < DEEP
                {
                    calls.push(*func);
                    let is_right = self.inlined(id, *func, value, values, meaning, calls, out);
                    calls.pop();
                    return is_right;
                }
                let span = *span;
                let name = self.c.program.comps[comp].shows.name();
                let diagnostic = Diagnostic::error(
                    "component.root",
                    span,
                    format!(
                        "a `{name}` can hold several views or none, and a component has one root view"
                    ),
                );
                let diagnostic = self.in_column(diagnostic, span, self.container());
                self.report(diagnostic);
                false
            }
        };
        out.push(view);
        is_right
    }

    /// Shows what a function of the component itself gives, as if its code stood here. Its views can't be moved, because
    /// other places may call it too, so they are lowered once more.
    #[allow(clippy::too_many_arguments)]
    fn inlined(
        &mut self,
        id: BlockId,
        func: FuncId,
        value: &Code,
        values: &[Expr],
        meaning: &Arc<Sheet>,
        calls: &mut Vec<FuncId>,
        out: &mut Vec<View>,
    ) -> bool {
        let Source::Func(ast) = self.c.funcs[func].source else {
            return false;
        };
        let Some(code) = &ast.body else {
            return false;
        };
        let (comp, around) = self.here();
        let c = &*self.c;
        // Everything in it has been reported and noted.
        let before = c.before();
        let (codes, funcs) = (c.comps[comp].codes.len(), c.funcs.len());
        let names = std::mem::take(&mut self.names);
        let needs = self.c.funcs[func].needs.clone().unwrap_or_default();
        for (i, need) in needs.iter().enumerate() {
            self.names.push((need.name.name, LocalName::Need(i)));
        }
        let needs = std::mem::replace(&mut self.needs, needs);
        self.inside = Some((comp, id));
        let params = self.c.program.funcs[func].params as usize;
        for (i, value_of) in values.iter().enumerate().take(params) {
            let mut locals = Default::default();
            let expr = moved(&value.locals, value_of.clone(), &mut locals);
            let code = Code {
                locals,
                expr,
                deps: Default::default(),
                needs_size: false,
            };
            let local = &self.c.program.funcs[func].locals[mosaic_ir::LocalId(i as u32)];
            let name = Ident {
                name: local.name,
                span: local.span,
            };
            let ty = local.ty;
            let cell = self.block_cell(id, name, ty, CellKind::Let(code));
            self.declare_cell(name, ty, cell);
        }
        let mut views = Vec::new();
        match code {
            ast::FuncBody::Expr(e) => self.view(e, &mut views),
            ast::FuncBody::Block(block) => self.views(block, &mut views),
        }
        self.names = names;
        self.needs = needs;
        let mut is_right = match code {
            ast::FuncBody::Expr(e) => self.count_expr(e),
            ast::FuncBody::Block(block) => self.count_block(block),
        } && views.len() <= 1;
        for view in views {
            is_right &= self.mark_root(id, view, meaning, calls, out);
        }
        self.inside = Some((comp, around));
        let c = &mut *self.c;
        c.take_back(before, ast.span);
        c.comps[comp].codes.truncate(codes);
        for made in (funcs..c.funcs.len()).map(|i| FuncId(i as u32)) {
            c.funcs[made].needs_wrong = true;
        }
        if !is_right {
            self.report(
                Diagnostic::error(
                    "component.root",
                    value.expr.span,
                    "this function shows several views or none, and a component has one root view",
                )
                .note(format!(
                    "put the views of the function into a `{}`",
                    self.container()
                )),
            );
        }
        is_right
    }

    // Semantics

    /// `semantics(role: .slider, label: label)`
    fn semantics(&mut self, args: &'a [ast::Arg]) -> Sheet {
        if self.holds.kind == ViewKind::Thing {
            self.no_meaning_of_thing(args);
            return Sheet::default();
        }
        let every = self.c.every(ViewKind::Flat);
        let mut ranked = Ranked::default();
        let mut given: Vec<(Symbol, Span)> = Vec::new();
        for arg in args {
            let ArgKind::Value {
                name: Some(name),
                mode,
                value,
            } = &arg.kind
            else {
                self.report(Diagnostic::error(
                    "component.semantics",
                    arg.span,
                    "`semantics` only takes arguments with a name, such as `role: .slider`",
                ));
                continue;
            };
            if *mode == ArgMode::Bind {
                self.report(Diagnostic::error(
                    "component.semantics",
                    arg.span,
                    "`semantics` describes the component, so there is nothing to bind",
                ));
            }
            let prop = every.prop(name.name);
            let Some(prop) = prop.filter(|_| MEANING.contains(&name.name.as_str())) else {
                self.not_meaning(*name, prop.is_some());
                self.code(|b| b.expr(value, Some(mosaic_ir::TypeTable::ERROR)));
                continue;
            };
            self.c.index.refer(name.span, every.prop_defs[prop]);
            if let Some((_, first)) = given.iter().find(|(n, _)| *n == name.name) {
                self.report(
                    Diagnostic::error(
                        "component.duplicate_argument",
                        name.span,
                        format!("`{}` is given twice", name.name),
                    )
                    .label(*first, "the first time here"),
                );
                continue;
            }
            given.push((name.name, name.span));
            let ty = every.sig.params[prop].ty;
            let value = self.code(|b| b.check(value, ty));
            self.attrs(name.name, value, &mut ranked);
        }
        ranked.sheet(&self.c.program.types)
    }

    fn not_meaning(&mut self, name: Ident, is_universal: bool) {
        let diagnostic = Diagnostic::error(
            "component.semantics",
            name.span,
            format!(
                "`{}` says nothing about the meaning of a component",
                name.name
            ),
        );
        let better = similar(name.name.as_str(), MEANING);
        self.report(match better {
            Some(better) if !is_universal => diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            ),
            _ if is_universal => diagnostic.note("it is an argument for the root view"),
            _ => diagnostic.note("there are `role`, `label`, `hint`, `checked` and others"),
        });
    }
}
