//! What an app shows: the content of its windows, and the views of its routes. Each becomes a component of its own.

use std::sync::Arc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    BlockId, Cell, CellId, CellKind, CompId, CompKind, CompUse, Expr, ExprKind, FuncId, Prop,
    Provided, ServiceId, Ty, TyId, TypeTable, View,
};
use mosaic_syntax::ast::{self, Ident};

use super::super::members::Target;
use super::super::{Body, Ret};
use crate::checker::Checker;
use crate::comps::{CellInfo, CodeRole, Sort};
use crate::decl::{Def, ModuleId, TypeParams};
use crate::members::Env;
use crate::text::similar;

/// The route around the code.
#[derive(Clone)]
pub(in crate::body) struct InRoute {
    /// The names in the pattern, with their cells.
    names: Arc<[(Symbol, CellId)]>,
    pattern: Span,
    /// A mistake in the pattern was reported, so its names aren't sure.
    is_unclear: bool,
}

impl<'a> Checker<'a> {
    /// Makes the component for the content of a window.
    pub fn window_content(
        &mut self,
        app: Symbol,
        name: Ident,
        module: ModuleId,
        block: &'a ast::Block,
    ) -> CompId {
        let comp = self.part_of_app(app, name, module, Sort::Component);
        self.apps.windows.push(comp);
        let stmts: Vec<&'a ast::Stmt> = block.stmts.iter().collect();
        self.root_view(comp, module, &stmts, &[]);
        comp
    }

    /// Makes the component for a route, which has the names in the pattern as its properties. There are none if a mistake
    /// in the pattern was reported.
    pub fn route_content(
        &mut self,
        app: Symbol,
        name: Ident,
        module: ModuleId,
        names: Option<&[Symbol]>,
        view: &'a ast::Expr,
    ) -> CompId {
        let comp = self.part_of_app(app, name, module, Sort::Made);
        let mut cells = Vec::new();
        for param in names.unwrap_or_default() {
            let cell = Cell {
                name: *param,
                ty: TypeTable::STR,
                kind: CellKind::Prop,
                block: None,
                span: name.span,
            };
            let cell = self.new_cell(comp, cell, CellInfo::done(module));
            self.program.comps[comp].props.push(Prop {
                cell,
                default: None,
            });
            cells.push((*param, cell));
        }
        let mut body = self.comp_body(comp, module);
        body.role = Some(CodeRole::View);
        body.route = Some(InRoute {
            names: cells.into(),
            pattern: name.span,
            is_unclear: names.is_none(),
        });
        body.route_view(view);
        body.end_names(0);
        comp
    }

    /// Makes the component that runs a function when it opens, for `run = main`. `None` if it isn't one that can be run, which was reported.
    pub fn program_content(
        &mut self,
        app: Symbol,
        setting: Ident,
        module: ModuleId,
        value: &'a ast::Expr,
    ) -> Option<CompId> {
        let func = self.func_to_run(value, module);
        let mut is_async = match (&value.kind, func) {
            (ast::ExprKind::Lambda(lambda), _) => lambda.is_async,
            (_, Some(func)) => self.sig(func).is_async,
            _ => true,
        };
        let params = vec![self.ty(Ty::List(TypeTable::STR))];
        if let Some(func) = func {
            let sig = self.sig(func);
            let given: Vec<TyId> = sig.params.iter().map(|p| p.ty).collect();
            let is_wrong = given != params || sig.ret != TypeTable::INT;
            let mut types = given.iter().chain([&sig.ret]);
            if types.any(|ty| self.has_error(*ty)) {
                return None;
            }
            if is_wrong {
                let name = sig.name;
                let declared = self.program.funcs[func].span;
                self.report(
                    Diagnostic::error(
                        "app.run",
                        value.span,
                        format!("`run` needs a function that takes the arguments and gives the exit code, and `{name}` is another one"),
                    )
                    .label(declared, "this one")
                    .note(format!("`func {name}(args: List<string>) -> int`, or an `async` one")),
                );
                return None;
            }
        }
        let comp = self.part_of_app(app, setting, module, Sort::Made);
        let needs = func.and_then(|func| self.funcs[func].needs.clone());
        for need in needs.unwrap_or_default() {
            self.also_consume(comp, need.name, need.what);
        }
        let ty = self.ty(Ty::Func {
            is_async,
            params: params.clone(),
            ret: TypeTable::INT,
        });
        let mut body = self.comp_body(comp, module);
        body.role = Some(CodeRole::View);
        let mut run = body.code(|b| b.check(value, ty));
        body.end_names(0);
        // A function that needs services has effects, which only the types of async functions allow. What calls it here can be one, whether it
        // waits or not.
        if let ExprKind::Closure(caller, _) = run.expr.kind
            && !is_async
            && func.is_some_and(|func| func != caller)
        {
            is_async = true;
            self.program.funcs[caller].is_async = true;
            run.expr.ty = self.ty(Ty::Func {
                is_async,
                params,
                ret: TypeTable::INT,
            });
            self.passed.retain(|passed| passed.span != value.span);
        }
        let name = if is_async { "Program" } else { "PlainProgram" };
        let runner = {
            let mut comps = self.comps.iter_enumerated();
            let found = comps.find(|(_, c)| c.name == name && Some(c.module) == self.lang.cli);
            found.map(|(id, _)| id)?
        };
        self.uses_comp(runner);
        // `run` is its only property.
        let props = self.program.comps[runner].props.iter();
        let props = props.map(|prop| (prop.cell, run.clone()));
        let usage = CompUse {
            comp: runner,
            type_args: Vec::new(),
            props: props.collect(),
            handlers: Vec::new(),
            outer: Vec::new(),
            outer_rules: Vec::new(),
            outer_handlers: Vec::new(),
            outer_gestures: Vec::new(),
            span: value.span,
        };
        self.program.comps[comp].blocks[BlockId(0)].views = vec![View::Comp(Box::new(usage))];
        Some(comp)
    }

    /// The function that an expression names: `main`, or `tool.main`.
    fn func_to_run(&mut self, value: &ast::Expr, module: ModuleId) -> Option<FuncId> {
        let entry = match &value.kind {
            ast::ExprKind::Paren(inner) => return self.func_to_run(inner, module),
            ast::ExprKind::Name(name) => self.lookup(module, *name)?,
            ast::ExprKind::Member { object, name, .. } => match &object.kind {
                ast::ExprKind::Name(of) => match self.lookup(module, *of)?.def {
                    Def::Module(of) => self.modules[of].names.get(&name.name).copied()?,
                    _ => return None,
                },
                _ => return None,
            },
            _ => return None,
        };
        match entry.def {
            Def::Func(func) => Some(func),
            _ => None,
        }
    }

    fn part_of_app(&mut self, app: Symbol, name: Ident, module: ModuleId, sort: Sort) -> CompId {
        let name = Ident {
            name: Symbol::new(&format!("{app}.{}", name.name)),
            span: name.span,
        };
        let (env, names) = (Env::module(module), TypeParams::from([]));
        let comp = self.new_comp(name, module, sort, CompKind::View, env, names);
        self.new_block(comp, None);
        comp
    }

    /// An implementation of a service for the whole app.
    pub fn provided_by_app(
        &mut self,
        service: ServiceId,
        value: &'a ast::Expr,
        name: Span,
        module: ModuleId,
    ) -> Option<Provided> {
        let mut body = Body::new(self, Env::module(module), TypeParams::from([]), None);
        body.provided(service, value, name)
    }

    /// Checks code after `provide` in an app that names no service, for the mistakes in it.
    pub fn provided_for_nothing(&mut self, value: &'a ast::Expr, module: ModuleId) {
        let mut body = Body::new(self, Env::module(module), TypeParams::from([]), None);
        body.enter(Ret::Nothing, false);
        body.value(value, Some(TypeTable::ERROR));
        body.leave();
    }
}

impl<'a> Body<'_, 'a> {
    fn route_view(&mut self, view: &'a ast::Expr) {
        let mut inner = view;
        while let ast::ExprKind::Paren(e) = &inner.kind {
            inner = e;
        }
        if let ast::ExprKind::Error = inner.kind {
            return;
        }
        let is_call = matches!(&inner.kind, ast::ExprKind::Call(call) if self.is_view_called(call));
        let reported = self.c.diagnostics.len();
        self.fill(BlockId(0), |b, out| b.view(inner, out));
        if !is_call && self.c.diagnostics.len() == reported {
            let mut diagnostic = Diagnostic::error(
                "view.type",
                inner.span,
                "a route shows a component, as in `route \"/\" => Home()`",
            );
            if let ast::ExprKind::Name(_) = inner.kind {
                let at = inner.span.at_end();
                diagnostic = diagnostic.fix(FixStatus::Certain, "call it", at, "()");
            }
            self.report(diagnostic);
        }
    }

    /// Whether what is called is something that views show.
    fn is_view_called(&mut self, call: &ast::Call) -> bool {
        let module = self.env.module;
        let entry = match &call.callee.kind {
            ast::ExprKind::Name(name) => self.c.lookup(module, *name),
            ast::ExprKind::Member { object, name, .. } => match &object.kind {
                ast::ExprKind::Name(of) => match self.c.lookup(module, *of).map(|e| e.def) {
                    Some(Def::Module(of)) => self.c.modules[of].names.get(&name.name).copied(),
                    _ => None,
                },
                _ => None,
            },
            // The parser reports what isn't a name.
            _ => None,
        };
        entry.is_none_or(|e| match e.def {
            Def::Other(id) => self.c.others[id].is_view(),
            Def::Error => true,
            _ => false,
        })
    }

    /// `route.id`, where nothing else is called `route`.
    pub(in crate::body) fn route_value(
        &mut self,
        object: &ast::Expr,
        name: Ident,
    ) -> Option<Target<'a>> {
        let ast::ExprKind::Name(route) = object.kind else {
            return None;
        };
        if route != "route" || self.is_near(route) {
            return None;
        }
        if self.route.is_none() && self.c.lookup(self.env.module, route).is_some() {
            return None;
        }
        let whole = object.span.to(name.span);
        let Some(route) = self.route.clone() else {
            self.report(
                Diagnostic::error(
                    "route.value",
                    whole,
                    "`route` is only known after the `=>` of a route in the `app`",
                )
                .note("a component gets a part of the address as a property: `route \"/notes/:id\" => Note(id: route.id)`"),
            );
            return Some(Target::Error);
        };
        if let Some((_, cell)) = route.names.iter().find(|(n, _)| *n == name.name) {
            return Some(Target::Value(Expr::new(
                ExprKind::Cell(*cell),
                TypeTable::STR,
                whole,
            )));
        }
        if name.name == Symbol::EMPTY || route.is_unclear {
            return Some(Target::Error);
        }
        let mut diagnostic = Diagnostic::error(
            "route.value",
            name.span,
            match &route.names[..] {
                [] => format!("the pattern of this route has no `:{}`", name.name),
                _ => format!(
                    "the pattern of this route has {}, and no `:{}`",
                    crate::text::list_of_names(route.names.iter().map(|(n, _)| format!(":{n}"))),
                    name.name
                ),
            },
        );
        if let Some(fix) = self.braces_in_pattern(route.pattern, name.name) {
            self.report(diagnostic.fix(
                FixStatus::Certain,
                format!("write `:{}` in the pattern", name.name),
                route.pattern,
                fix,
            ));
            return Some(Target::Error);
        }
        // `route.params.id`, as in other routers.
        let after = &self.c.project.sources.file(name.span.file).text[name.span.end as usize..];
        if matches!(name.name.as_str(), "params" | "param" | "path_params")
            && after.starts_with(['.', '['])
        {
            let mut diagnostic =
                diagnostic.note("the parts of the address belong to `route` itself");
            if after.starts_with('.') {
                let unneeded = Span::new(name.span.file, object.span.end, name.span.end);
                let title = format!("leave out `.{}`", name.name);
                diagnostic = diagnostic.fix(FixStatus::Certain, title, unneeded, "");
            }
            self.report(diagnostic);
            return Some(Target::Error);
        }
        let names: Vec<&str> = route.names.iter().map(|(n, _)| n.as_str()).collect();
        // With one name there is nothing else that could be meant.
        let better = match names[..] {
            [only] => Some(only),
            _ => similar(name.name.as_str(), names),
        };
        if let Some(better) = better {
            let title = format!("use `{better}`");
            diagnostic = diagnostic.fix(FixStatus::Likely, title, name.span, better);
        }
        self.report(diagnostic);
        Some(Target::Error)
    }
    /// The pattern with `:id` for `{id}`, `<id>` or `[id]`, as other routers have it.
    fn braces_in_pattern(&self, pattern: Span, name: Symbol) -> Option<String> {
        let text = self.c.text(pattern);
        let found = [("{", "}"), ("<", ">"), ("[", "]"), ("$", ""), ("${", "}")];
        let mut parts = text.trim_matches('"').split('/');
        let part = parts.find(|part| {
            let mut found = found.iter();
            found.any(|(a, b)| *part == format!("{a}{name}{b}"))
        })?;
        Some(text.replacen(part, &format!(":{name}"), 1))
    }

    /// Reports `route` alone, which is no value.
    pub(in crate::body) fn report_route(&mut self, name: Ident) -> bool {
        let Some(route) = self.route.as_ref().filter(|_| name.name == "route") else {
            return false;
        };
        let diagnostic = Diagnostic::error(
            "name.unknown",
            name.span,
            "`route` is no value itself, it only has the parts that the pattern names",
        );
        let diagnostic = match &route.names[..] {
            _ if route.is_unclear => diagnostic,
            [] => diagnostic
                .note("in the route `\"/notes/:id\"`, `route.id` is the part after `/notes/`"),
            // With one name there is nothing else that could be meant.
            [(only, _)] => {
                let new = format!("route.{only}");
                let title = format!("use `{new}`");
                let text = &self.c.project.sources.file(name.span.file).text;
                // `$route.id` in a text would be `route`, and then `.id`.
                let new = match text[..name.span.start as usize].ends_with('$') {
                    true => format!("{{{new}}}"),
                    false => new,
                };
                diagnostic.fix(FixStatus::Likely, title, name.span, new)
            }
            all => {
                let all = all.iter().map(|(part, _)| format!("route.{part}"));
                diagnostic.note(format!("here it has {}", crate::text::list_of_names(all)))
            }
        };
        self.report(diagnostic);
        true
    }

    /// What a name alone means in a route: `id` for `route.id`, or `params` for `route`.
    pub(in crate::body) fn meant_in_route(&self, name: Symbol) -> Option<String> {
        let route = self.route.as_ref()?;
        if matches!(name.as_str(), "params" | "param") && !route.names.is_empty() {
            return Some("route".to_owned());
        }
        let mut names = route.names.iter();
        names
            .any(|(known, _)| *known == name)
            .then(|| format!("route.{name}"))
    }
}
