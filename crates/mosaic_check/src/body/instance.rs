//! Code of components and services: first values, computed values, functions, `watch` and `mount`.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{
    BlockId, CellId, CellKind, Code, CompId, Expr, ExprKind, FuncId, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast::{self, Ident};

use super::assigned::Assigned;
use super::{Body, LocalName, Ret, Want};
use crate::checker::{Checker, Mention};
use crate::comps::{CellState, Change, CodeRole, InstanceKind, InstanceName, Noted, Sort};
use crate::decl::{FuncInfo, ModuleId, Need, Needed, Owner, Structural};
use crate::effects::EffectKind;
use crate::hash::Set;
use crate::index::Meaning;
use crate::members::Env;

/// Facts that any code of a component can name.
pub(super) const FACTS: [&str; 2] = ["dark", "reduced_motion"];

/// What is known of a `Load`.
struct Loaded {
    call: Expr,
    ty: TyId,
    fallible: bool,
}

impl<'a> Checker<'a> {
    /// Something that checks code of a component.
    pub(super) fn comp_body(&mut self, comp: CompId, module: ModuleId) -> Body<'_, 'a> {
        let info = &self.comps[comp];
        let env = Env {
            module,
            ..info.env.clone()
        };
        let names = info.names.clone();
        let mut body = Body::new(self, env, names, None);
        body.inside = Some((comp, BlockId(0)));
        body
    }

    /// Checks the code of a cell, unless that has been done.
    pub fn cell_code(&mut self, comp: CompId, cell: CellId, asked: Span) {
        let info = &mut self.comps[comp].cells[cell];
        let Some(value) = info.value.filter(|_| info.state == CellState::New) else {
            return;
        };
        info.state = CellState::Open;
        let (module, quiet, typed, def) = (info.module, info.quiet, info.typed, info.def);
        let decl = &self.program.comps[comp].cells[cell];
        let role = match decl.kind {
            CellKind::Prop => CodeRole::Default,
            CellKind::State(_) => CodeRole::State,
            CellKind::Async { .. } => CodeRole::Load,
            _ => CodeRole::Computed,
        };
        let want = typed.then_some(decl.ty);
        let reported = self.diagnostics.len();
        self.comps[comp].open.push((cell, asked));

        let mut body = self.comp_body(comp, module);
        body.role = Some(role);
        body.quiet = quiet;
        body.enter(Ret::Nothing, false);
        let mut fallible = false;
        let (expr, ty) = if role == CodeRole::Load {
            let found = body.load(value, want);
            fallible = found.fallible;
            (found.call, found.ty)
        } else {
            let expr = match want {
                Some(ty) => body.check(value, ty),
                None => body.value(value, None),
            };
            let ty = want.unwrap_or(expr.ty);
            (expr, ty)
        };
        let code = body.leave_code(expr, role);

        self.comps[comp].open.pop();
        if quiet {
            self.diagnostics.truncate(reported);
        }
        let decl = &mut self.program.comps[comp].cells[cell];
        if !typed && decl.ty == TypeTable::ERROR {
            decl.ty = ty;
        }
        match &mut decl.kind {
            CellKind::State(slot) | CellKind::Computed(slot) => *slot = code,
            CellKind::Async {
                call, fallible: f, ..
            } => {
                *call = code;
                *f = fallible;
            }
            _ => {
                let props = &mut self.program.comps[comp].props;
                if let Some(prop) = props.iter_mut().find(|p| p.cell == cell) {
                    prop.default = Some(code);
                }
            }
        }
        self.comps[comp].cells[cell].state = CellState::Done;
        if let Some(def) = def {
            self.index.definitions[def].meaning = Meaning::Type(ty);
        }
    }

    /// The block of a `watch` or `mount`, as an async function.
    pub fn started_block(
        &mut self,
        comp: CompId,
        module: ModuleId,
        needs: &'a [Ident],
        block: &'a ast::Block,
        what: &str,
        quiet: bool,
    ) -> FuncId {
        let reported = self.diagnostics.len();
        // The names were reported when the component was declared.
        let needs: Vec<Need> = self.needs(needs, module);
        self.diagnostics.truncate(reported);
        let name = Symbol::new(&format!("{}.{what}", self.comps[comp].name));
        let names = self.comps[comp].names.clone();
        let mut info = FuncInfo::made(module, Owner::Component(comp), names);
        info.needs = Some(needs.clone());
        info.quiet = quiet;
        let span = Span::new(block.span.file, block.span.start, block.span.start + 1);
        let id = self.new_func(name, span, info);
        let func = &mut self.program.funcs[id];
        func.owner = Some((comp, BlockId(0)));
        func.generics = self.comps[comp].env.generics.to_vec();
        func.is_async = true;

        let mut body = self.comp_body(comp, module);
        body.func = Some(id);
        body.enter(Ret::Known(TypeTable::VOID), true);
        body.frame().must_wait = Waits::of(block).waits;
        for (i, need) in needs.iter().enumerate() {
            body.names.push((need.name.name, LocalName::Need(i)));
        }
        body.needs = needs;
        body.block = body.names.len();
        let expr = body.steps(block);
        body.finish(id, expr);
        if quiet {
            self.diagnostics.truncate(reported);
        }
        id
    }

    /// The value after `watch`, which must be one that can be compared.
    pub fn watched_value(
        &mut self,
        comp: CompId,
        module: ModuleId,
        value: &'a ast::Expr,
        quiet: bool,
    ) -> Code {
        let reported = self.diagnostics.len();
        let mut body = self.comp_body(comp, module);
        body.role = Some(CodeRole::Watch);
        body.quiet = quiet;
        body.enter(Ret::Nothing, false);
        let expr = body.value(value, None);
        let ty = expr.ty;
        let code = body.leave_code(expr, CodeRole::Watch);
        let env = self.comps[comp].env.clone();
        if !self.has_error(ty) && !self.has(ty, Structural::Equatable, &env) {
            let shown = self.show(ty);
            let mut diagnostic = Diagnostic::error(
                "watch.type",
                value.span,
                format!("a `{shown}` can't be compared, so nobody can tell when it changes"),
            );
            if let Some(part) = self.culprit(ty, Structural::Equatable, &env)
                && part != ty
            {
                diagnostic = diagnostic.note(format!("it holds a `{}`", self.show(part)));
            }
            self.report(diagnostic);
        }
        if quiet {
            self.diagnostics.truncate(reported);
        }
        code
    }
}

/// Whether code waits, or starts tasks that it waits for later.
#[derive(Clone, Copy, Default)]
pub(super) struct Waits {
    pub waits: bool,
    pub spawns: bool,
    /// There is a `return` with a value.
    pub returns: bool,
}

impl Waits {
    /// Looks through a block, without its lambdas.
    pub fn of(block: &ast::Block) -> Self {
        let mut found = Assigned::default();
        found.in_block(block, &Set::default());
        Self {
            waits: found.waits,
            spawns: found.spawns,
            returns: found.returns,
        }
    }
}

impl<'a> Body<'_, 'a> {
    /// The component around the code.
    pub(super) fn comp(&self) -> Option<CompId> {
        self.inside.map(|(comp, _)| comp)
    }

    /// Whether the code belongs to a service.
    fn is_service(&self) -> bool {
        self.comp()
            .is_some_and(|c| matches!(self.c.comps[c].sort, Sort::Service(_)))
    }

    /// Ends code that isn't a function, and leaves what it does for the rules of the component.
    pub(super) fn leave_code(&mut self, expr: Expr, role: CodeRole) -> Code {
        let frame = self.leave();
        if let Some(comp) = self.comp() {
            self.c.comps[comp].codes.push(Noted {
                role,
                quiet: self.quiet,
                effects: frame.effects,
                uses: frame.uses,
                closures: frame.closures,
            });
        }
        Code {
            locals: frame.locals,
            expr,
            deps: Default::default(),
        }
    }

    /// The members of the component around the code.
    pub(super) fn instance_name(&self, name: Symbol) -> Option<InstanceName> {
        let comp = self.comp()?;
        self.c.comps[comp].members.get(&name).cloned()
    }

    /// The place of a service or context among those that the component consumes.
    pub(super) fn consumed(&self, name: Symbol) -> Option<usize> {
        let comp = self.comp()?;
        self.c.comps[comp]
            .consumed
            .iter()
            .position(|c| c.is_everywhere && c.name.name == name)
    }

    /// The value of a context that the component has.
    pub(super) fn consumed_context(&mut self, what: Needed, span: Span) -> Option<Expr> {
        let comp = self.comp()?;
        let found = self.c.comps[comp].consumed.iter_mut();
        let found = found.into_iter().find(|c| c.what == what)?;
        found.used = true;
        let (cell, name) = (found.cell?, found.name.name);
        self.effect(EffectKind::Read(name), span);
        let ty = self.c.program.comps[comp].cells[cell].ty;
        Some(Expr::new(ExprKind::Cell(cell), ty, span))
    }

    /// Notes that code of a component uses a service, so that instances find it.
    pub(super) fn uses_service(&mut self, id: mosaic_ir::ServiceId) {
        if let Some(comp) = self.comp() {
            self.c.comp_has(comp, Needed::Service(id));
            let consumes = &mut self.c.program.comps[comp].consumes;
            if !consumes.contains(&id) {
                consumes.push(id);
            }
        }
    }

    /// Reports a member that the default of a property can't use.
    pub(super) fn not_in_default(&mut self, name: Symbol, what: &str, span: Span) {
        self.report(
            Diagnostic::error(
                "component.default",
                span,
                format!("the default of a property can't use {what} `{name}`"),
            )
            .note("defaults are made from constants, tokens, contexts, pure functions and other properties, before the instance has anything else"),
        );
    }

    /// The type of a cell of the component, whose own code may have to be checked for it.
    pub(super) fn type_of_cell(&mut self, cell: CellId, span: Span) -> TyId {
        let Some(comp) = self.comp() else {
            return TypeTable::ERROR;
        };
        let info = &self.c.comps[comp].cells[cell];
        if info.state == CellState::Open && !info.typed {
            self.c.needs_itself(comp, cell, span);
            return TypeTable::ERROR;
        }
        self.c.cell_type(comp, cell, span)
    }

    pub(super) fn cell_change(&self, cell: CellId) -> Option<(Symbol, Change)> {
        let comp = self.comp()?;
        let members = self.c.comps[comp].members.iter();
        members
            .filter_map(|(name, m)| match m.kind {
                InstanceKind::Cell(id, change) if id == cell => Some((*name, change)),
                _ => None,
            })
            .next()
    }

    /// `async computed x = f(…)`
    fn load(&mut self, value: &'a ast::Expr, want: Want) -> Loaded {
        let mut inner = value;
        while let ast::ExprKind::Paren(e) = &inner.kind {
            inner = e;
        }
        let wrong = |b: &mut Self| Loaded {
            call: b.error(value.span),
            ty: want.unwrap_or(TypeTable::ERROR),
            fallible: false,
        };
        if let ast::ExprKind::Await(_) | ast::ExprKind::Spawn(_) = &inner.kind {
            let word = Span::new(inner.span.file, inner.span.start, inner.span.start + 5);
            let after = Span::new(word.file, word.start, word.start + 6);
            self.report(
                Diagnostic::error(
                    "load.call",
                    word,
                    "an `async computed` starts the call itself, and starts it again when something that it uses has changed",
                )
                .fix(mosaic_base::FixStatus::Certain, "leave out the word", after, ""),
            );
            return wrong(self);
        }
        self.task_ok = true;
        let call = self.expr(value, None);
        self.task_ok = false;
        let result = match *self.c.kind(call.ty) {
            Ty::Task(result) => result,
            Ty::Error => return wrong(self),
            _ => {
                let mut diagnostic = Diagnostic::error(
                    "load.call",
                    value.span,
                    "an `async computed` calls an `async` function, and this isn't such a call",
                );
                let text = self.c.text(value.span);
                let before = &self.c.project.sources.file(value.span.file).text
                    [..value.span.start as usize];
                diagnostic = match before.rfind("async") {
                    Some(at) if !text.contains("async") => {
                        let word =
                            Span::new(value.span.file, at as u32, at as u32 + "async ".len() as u32);
                        diagnostic.fix(
                            mosaic_base::FixStatus::Likely,
                            "a `computed` value has it at once",
                            word,
                            "",
                        )
                    }
                    _ => diagnostic,
                };
                self.report(diagnostic);
                return wrong(self);
            }
        };
        let Some(load) = self.c.lang.enums.get(&Symbol::new("Load")).copied() else {
            return wrong(self);
        };
        let (value_ty, error, fallible) = match self.c.kind(result).clone() {
            Ty::Enum(id, args) if Some(id) == self.c.lang.result => (args[0], args[1], true),
            _ => (result, TypeTable::NEVER, false),
        };
        let ty = self.c.ty(Ty::Enum(load, vec![value_ty, error]));
        if let Some(want) = want
            && want != ty
            && !self.c.has_error(want)
            && !self.c.has_error(ty)
        {
            let (shown, wanted) = (self.show(ty), self.show(want));
            self.report(Diagnostic::error(
                "type.mismatch",
                value.span,
                format!("this gives a `{shown}`, and the type that is written is `{wanted}`"),
            ));
        }
        Loaded {
            call,
            ty: want.unwrap_or(ty),
            fallible,
        }
    }

    /// Whether a token has a value where this code runs, reported if it hasn't.
    pub(super) fn has_theme(&mut self, span: Span) -> bool {
        let what = if self.is_constant {
            "a constant has its value before there is a theme"
        } else if self.is_service() {
            "a service belongs to no place on the screen, so it has no theme"
        } else {
            return true;
        };
        let text = self.c.text(span);
        self.report(
            Diagnostic::error("token.no_theme", span, format!("`{text}` is a token, and {what}"))
                .note("components, templates and functions that they call can use tokens"),
        );
        false
    }

    /// Mentions a function whose code belongs to another one.
    pub(super) fn mentions(&mut self, func: FuncId, span: Span) {
        self.mention(Mention::Func(func), span);
    }
}
