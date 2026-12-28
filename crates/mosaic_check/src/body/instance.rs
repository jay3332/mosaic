//! Code of components and services: first values, computed values, functions, `watch` and `mount`.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    BlockId, Cell, CellId, CellKind, Code, CompId, Expr, ExprKind, FuncId, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast::{self, Ident};

use super::assigned::Assigned;
use super::members::Target;
use super::optional::VALUE_OF;
use super::{Body, LocalName, Ret, Want};
use crate::checker::Checker;
use crate::comps::services::member_name;
use crate::comps::{
    CellInfo, CellState, Change, CodeRole, InstanceKind, InstanceName, Noted, Sort,
};
use crate::consts::{CONSTANT, SERVICE};
use crate::decl::{FuncInfo, ModuleId, Need, Needed, Owner, Structural};
use crate::effects::EffectKind;
use crate::hash::Set;
use crate::index::Meaning;
use crate::members::Env;
use crate::text::similar;

/// Facts that any code of a component can name.
pub(super) const FACTS: [&str; 4] = ["dark", "reduced_motion", "can_hover", "direction"];

/// The fix for something that is loading, whose value is needed.
const LAST: &str = "take what was loaded last, or `none`";

/// What to write for something that may have no value.
pub(super) struct Instead {
    pub title: &'static str,
    pub new: String,
}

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
        let before = self.before();
        self.comps[comp].open.push((cell, asked));

        let of_service = self.taken_from(comp, value.span);
        let mut body = self.comp_body(comp, module);
        body.role = Some(role);
        body.quiet = quiet;
        body.of_service = of_service;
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
            self.take_back(before, value.span);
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
        let before = self.before();
        // The names were reported when the component was declared.
        let needs: Vec<Need> = self.needs(needs, module);
        self.diagnostics.truncate(before.diagnostics);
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

        let of_service = self.taken_from(comp, block.span);
        let mut body = self.comp_body(comp, module);
        body.func = Some(id);
        body.of_service = of_service;
        body.enter(Ret::Known(TypeTable::VOID), true);
        body.frame().must_wait = Waits::of(block).waits;
        body.can_need(needs);
        let expr = body.steps(block);
        body.finish(id, expr);
        if quiet {
            self.take_back(before, block.span);
        }
        id
    }

    /// The value after `watch`, which must be one that can be compared.
    pub fn watched_value(
        &mut self,
        comp: CompId,
        module: ModuleId,
        needs: &'a [Ident],
        value: &'a ast::Expr,
        quiet: bool,
    ) -> Code {
        let before = self.before();
        // The names were reported when the component was declared.
        let needs: Vec<Need> = self.needs(needs, module);
        self.diagnostics.truncate(before.diagnostics);
        let of_service = self.taken_from(comp, value.span);
        let mut body = self.comp_body(comp, module);
        body.role = Some(CodeRole::Watch);
        body.quiet = quiet;
        body.of_service = of_service;
        body.enter(Ret::Nothing, false);
        body.can_need(needs);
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
            self.take_back(before, value.span);
        }
        code
    }
}

/// Whether code waits, or starts tasks that it waits for later.
#[derive(Clone, Copy, Default)]
pub(super) struct Waits {
    pub waits: bool,
    pub spawns: bool,
    /// There is a `return` with a value, or a `go`.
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
    /// Gives the code of a component the names of what it needs besides.
    fn can_need(&mut self, needs: Vec<Need>) {
        for (i, need) in needs.iter().enumerate() {
            self.names.push((need.name.name, LocalName::Need(i)));
        }
        self.needs = needs;
        self.block = self.names.len();
    }

    /// The component around the code.
    pub(super) fn comp(&self) -> Option<CompId> {
        self.inside.map(|(comp, _)| comp)
    }

    /// Whether the code belongs to a service.
    pub(super) fn is_service(&self) -> bool {
        self.comp()
            .is_some_and(|c| matches!(self.c.comps[c].sort, Sort::Service(_)))
    }

    /// Ends code that isn't a function, and leaves what it does for the rules of the component.
    pub(super) fn leave_code(&mut self, expr: Expr, role: CodeRole) -> Code {
        let frame = self.leave();
        if let Some(comp) = self.comp() {
            self.c.comps[comp].codes.push(Noted {
                role,
                span: expr.span,
                quiet: self.quiet,
                effects: frame.effects,
                closures: frame.closures,
            });
        }
        Code {
            locals: frame.locals,
            expr,
            deps: Default::default(),
            needs_size: false,
        }
    }

    /// The members of the component around the code.
    pub(super) fn instance_name(&self, name: Symbol) -> Option<InstanceName> {
        let comp = self.comp()?;
        let found = self.c.comps[comp].members.get(&name)?;
        self.is_in_sight(name).then(|| found.clone())
    }

    /// A member of the component around the code that another module keeps to itself: an implementation of a service has those of its service.
    pub(super) fn is_kept(&self, member: &InstanceName) -> bool {
        member
            .private_in
            .is_some_and(|home| home != self.env.module)
    }

    /// The place of a service or context among those that the component consumes.
    pub(super) fn consumed(&self, name: Symbol) -> Option<usize> {
        let comp = self.comp()?;
        let mut consumed = self.c.comps[comp].consumed.iter();
        let at = consumed.position(|c| c.is_everywhere && c.name.name == name)?;
        self.is_in_sight(name).then_some(at)
    }

    /// Whether the code can know a member of the component around it, or what this consumes. The code of a service knows only
    /// what the service says, also where an implementation has taken it over and has more.
    pub(super) fn is_in_sight(&self, name: Symbol) -> bool {
        self.of_service.is_none_or(|service| {
            let mut members = self.c.services[service].place.ast.members.iter();
            members.any(|member| match &member.kind {
                ast::MemberKind::Consume(names) => names.iter().any(|n| n.name == name),
                _ => member_name(member).is_some_and(|n| n.name == name),
            })
        })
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

    /// What to do with a `Load` or a `Result`.
    pub(super) fn how_to_read(&self, ty: TyId, span: Span) -> String {
        let text = self.c.text(span);
        let is_name = !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || c == '_');
        let name = if is_name { text } else { "value" };
        let is_short = !text.contains('\n');
        let shown = if is_short { text } else { "…" };
        let (is_load, has_value) = (self.is_load(ty), self.gives_value(ty, text));
        let all = if is_load {
            format!(
                "it is loading, loaded or failed: `match {shown} {{ case loading => …, case ready({name}) => …, case failed(e) => … }}` handles each of them"
            )
        } else {
            let name = if has_value { &format!("({name})") } else { "" };
            format!(
                "it has worked or failed: `match {shown} {{ case ok{name} => …, case error(e) => … }}` handles both"
            )
        };
        if !has_value || !is_short {
            return all;
        }
        let value = format!("{}.value", self.as_object(span));
        match is_load {
            true => format!("{all}, and `{value}` is what was loaded last, or `none`"),
            false => format!("{all}, and `{value}` is `none` if it has failed"),
        }
    }

    /// Reports `xs ?? []` for something that is loaded, whose `.value` can be `none`.
    pub(super) fn none_while_loading(&mut self, ty: TyId, span: Span) {
        let shown = self.show(ty);
        let message =
            format!("this is a `{shown}`, which is never `none`, so `??` has nothing to replace");
        let mut diagnostic =
            Diagnostic::error("type.not_optional", span, message).note(self.how_to_read(ty, span));
        if self.gives_value(ty, self.c.text(span)) {
            diagnostic = diagnostic.fix(FixStatus::Likely, LAST, span.at_end(), ".value");
        }
        self.report(diagnostic);
    }

    /// Whether a `Load` or `Result` has a `.value`: the name of an `async computed`, and each `Result` of something.
    fn gives_value(&self, ty: TyId, text: &str) -> bool {
        if !self.is_load(ty) {
            return self.loaded_type(ty) != Some(TypeTable::VOID);
        }
        let Some(comp) = self.comp() else {
            return false;
        };
        let mut cells = self.c.program.comps[comp].cells.iter();
        cells.any(|c| c.name == text && matches!(c.kind, CellKind::Async { .. }))
    }

    pub(super) fn is_load(&self, ty: TyId) -> bool {
        matches!(self.c.kind(ty), Ty::Enum(id, _) if self.c.is_load(*id))
    }

    /// What is in a `Load` when it is ready, or in a `Result` that has worked.
    pub(super) fn loaded_type(&self, ty: TyId) -> Option<TyId> {
        match self.c.kind(ty) {
            Ty::Enum(id, args) if self.c.is_load(*id) || Some(*id) == self.c.lang.result => {
                args.first().copied()
            }
            _ => None,
        }
    }

    /// `names.value ?? []`: what is in it, or something empty as long as there is nothing. `ty` is the type of all of it.
    pub(super) fn loaded_or_empty(&self, ty: TyId, span: Span) -> Option<Instead> {
        let empty = match self.c.kind(self.c.underlying(self.loaded_type(ty)?)) {
            Ty::List(_) | Ty::Set(_) => "[]",
            Ty::Map(..) => "[:]",
            Ty::Str => "\"\"",
            _ => return None,
        };
        self.gives_value(ty, self.c.text(span)).then(|| Instead {
            title: match self.is_load(ty) {
                true => "use what is loaded, and something empty before that",
                false => "use its value, and something empty if it has failed",
            },
            new: format!("{}.value ?? {empty}", self.as_object(span)),
        })
    }

    /// `page.value?.body`, for a member that only what is loaded has.
    pub(super) fn with_value(&self, diagnostic: Diagnostic, ty: TyId, object: Span) -> Diagnostic {
        if !self.gives_value(ty, self.c.text(object)) {
            return diagnostic;
        }
        let title = if self.is_load(ty) { LAST } else { VALUE_OF };
        diagnostic.fix(FixStatus::Likely, title, object.at_end(), ".value?")
    }

    /// All of the value of an `async computed`, if the code is directly in it.
    pub(super) fn async_computed(&self) -> Option<Span> {
        if self.role != Some(CodeRole::Load) || self.frames.len() > 1 {
            return None;
        }
        let comp = &self.c.comps[self.comp()?];
        let (cell, _) = comp.open.last()?;
        Some(comp.cells[*cell].value?.span)
    }

    /// Reports that such a value does something with a task, instead of only starting it.
    pub(super) fn more_than_a_call(&mut self, whole: Span) -> Expr {
        if !self.does_more_than_a_call(whole) {
            let message = "an `async computed` is one call of an `async` function, and this is more than that";
            self.report(
                Diagnostic::error("load.call", whole, message)
                    .note("put this into an `async` function, and call that here"),
            );
        }
        self.error(whole)
    }

    /// Whether that was reported.
    fn does_more_than_a_call(&self, whole: Span) -> bool {
        let mut reported = self.c.diagnostics.iter().rev();
        reported.any(|d| d.code == "load.call" && d.span == whole)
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
        if let ast::ExprKind::Await(call) | ast::ExprKind::Spawn(call) = &inner.kind
            && !matches!(call.kind, ast::ExprKind::Tuple(_))
        {
            let word = Span::new(inner.span.file, inner.span.start, inner.span.start + 5);
            let after = Span::new(word.file, word.start, word.start + 6);
            self.report(
                Diagnostic::error(
                    "load.call",
                    word,
                    "an `async computed` starts the call itself, and starts it again when something that it uses has changed",
                )
                .fix(FixStatus::Certain, "leave out the word", after, ""),
            );
            self.task_ok = true;
            self.quietly_expr(call);
            self.task_ok = false;
            return wrong(self);
        }
        self.task_ok = true;
        let call = self.expr(value, None);
        self.task_ok = false;
        let result = match *self.c.kind(call.ty) {
            Ty::Task(result) => result,
            Ty::Error => return wrong(self),
            _ if self.does_more_than_a_call(value.span) => return wrong(self),
            _ => {
                let mut diagnostic = Diagnostic::error(
                    "load.call",
                    value.span,
                    "an `async computed` calls an `async` function, and this isn't such a call",
                );
                diagnostic = diagnostic.note("a `computed` value without `async` has it at once");
                if self.only_computes(&call) {
                    diagnostic = self.with_background(diagnostic, value.span);
                }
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
            let diagnostic = Diagnostic::error(
                "type.mismatch",
                value.span,
                format!("this gives a `{shown}`, and the type that is written is `{wanted}`"),
            );
            let text = &self.c.project.sources.file(value.span.file).text;
            let before = &text[..value.span.start as usize];
            let line = &before[before.rfind("computed ").unwrap_or(0)..];
            let place = line.find(':').zip(line.rfind('='));
            let start = before.len() - line.len();
            self.report(match place {
                Some((colon, equals)) => {
                    let written = Span::new(
                        value.span.file,
                        (start + colon) as u32,
                        (start + equals) as u32,
                    );
                    // The type of what is loaded is there to be read. Another one says that something else is wrong.
                    let status = if want == value_ty {
                        FixStatus::Certain
                    } else {
                        FixStatus::Likely
                    };
                    diagnostic.fix(status, "leave out the type", written, " ")
                }
                None => diagnostic,
            });
        }
        Loaded {
            call,
            ty: want.unwrap_or(ty),
            fallible,
        }
    }

    /// `x.value` and `x.reload` of an `async computed`.
    pub(super) fn load_member(&mut self, cell: CellId, name: Ident) -> Option<Target<'a>> {
        let comp = self.comp()?;
        let of = &self.c.program.comps[comp].cells[cell];
        if !matches!(of.kind, CellKind::Async { .. }) {
            return None;
        }
        let (of_ty, of_name, of_span) = (of.ty, of.name, of.span);
        match name.name.as_str() {
            "reload" => Some(Target::Reload(cell)),
            "value" => {
                let Ty::Enum(_, args) = self.c.kind(of_ty) else {
                    return None;
                };
                let ty = args[0];
                let ty = self.c.optional(ty);
                let cells = self.c.program.comps[comp].cells.iter_enumerated();
                let known = cells
                    .filter(|(_, c)| matches!(c.kind, CellKind::LastValue(of) if of == cell))
                    .map(|(id, _)| id)
                    .next();
                let last = known.unwrap_or_else(|| {
                    let last = Cell {
                        name: Symbol::new(&format!("{of_name}.value")),
                        ty,
                        kind: CellKind::LastValue(cell),
                        block: None,
                        span: of_span,
                    };
                    let module = self.c.comps[comp].module;
                    self.c.new_cell(comp, last, CellInfo::done(module))
                });
                self.effect(EffectKind::Read(of_name), name.span);
                Some(Target::Value(Expr::new(
                    ExprKind::Cell(last),
                    ty,
                    name.span,
                )))
            }
            text => {
                let better = similar(text, ["value", "reload"])?;
                self.report(
                    Diagnostic::error(
                        "type.unknown_member",
                        name.span,
                        format!("`{of_name}` has no member `{text}`"),
                    )
                    .fix(
                        FixStatus::Likely,
                        format!("use `{better}`"),
                        name.span,
                        better,
                    ),
                );
                Some(Target::Error)
            }
        }
    }

    /// The condition of an arm of a `match` in views, where the names of its pattern are cells of the block.
    pub(super) fn guard_of_view(&mut self, guard: &'a ast::Expr, block: BlockId) -> Code {
        let (comp, outer) = self.here();
        self.inside = Some((comp, block));
        let code = self.code(|b| {
            let value = b.condition(guard);
            b.assume(&value, true);
            value
        });
        self.inside = Some((comp, outer));
        code
    }

    /// Whether a token has a value where this code runs, reported if it hasn't.
    pub(super) fn has_theme(&mut self, span: Span) -> bool {
        let what = if self.theme.is_some() {
            return true;
        } else if self.is_constant {
            CONSTANT
        } else if self.is_service() {
            SERVICE
        } else {
            return true;
        };
        let text = self.c.text(span);
        self.report(
            Diagnostic::error(
                "token.no_theme",
                span,
                format!("`{text}` is a token, and {what}"),
            )
            .note("components, templates and functions that they call can use tokens"),
        );
        false
    }
}
