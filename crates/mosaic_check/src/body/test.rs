//! What only the code of tests can do: `expect`, and services and contexts without a declaration.

use std::sync::Arc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    Code, CompId, Const, Context, ContextId, Expr, ExprKind, FuncId, ServiceId, Stmt, StmtKind,
    Test, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast::{self, Ident};

use super::members::Target;
use super::view::moved;
use super::{Body, LocalName, Ret, VarKind};
use crate::checker::Checker;
use crate::comps::{CodeRole, InstanceKind};
use crate::decl::{Def, FuncInfo, ModuleId, Owner, TypeParams};
use crate::effects::EffectKind;
use crate::hash::Map;
use crate::members::Env;
use crate::text::similar;
use crate::types::Wanted;

/// Names after `with` that stand for settings of the window.
pub(crate) const SETTINGS: [&str; 6] = [
    "dark",
    "reduced_motion",
    "can_hover",
    "direction",
    "theme",
    "motion",
];

/// Services that have another implementation in tests.
const STAND_INS: [(&str, &str); 5] = [
    ("clipboard", "TestClipboard()"),
    ("clock", "TestClock()"),
    ("notifications", "TestNotifications()"),
    ("random", "TestRandom()"),
    ("storage", "TestStorage()"),
];

/// What a test has given to itself: values of contexts, which its code sees too.
pub(super) type InTest = Arc<[(ContextId, Code)]>;

/// What stands after `with`, sorted.
#[derive(Default)]
pub(super) struct With<S = Expr> {
    pub services: Vec<(ServiceId, S)>,
    pub contexts: Vec<(ContextId, S)>,
}

/// What a name after `with` stands for.
struct WithName {
    entry: Option<Entry>,
    /// The name as it should be. None if that is unclear, or if a value is missing after it.
    written: Option<Symbol>,
}

/// What an entry after `with` is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Service(ServiceId),
    Context(ContextId),
}

impl<'a> Checker<'a> {
    /// Checks a test.
    pub fn test_code(&mut self, module: ModuleId, ast: &'a ast::Test, name: String, span: Span) {
        let env = || Env::module(module);
        let names = || TypeParams::from([]);
        let mut body = Body::new(self, env(), names(), None);
        body.test = Some(Arc::from([]));
        body.c.test_has_clock = false;
        let given = body.given_to_test(&ast.with);
        let has_clock = (given.services.iter()).any(|(_, code)| body.is_test_clock(code.expr.ty));
        let is_unclear = body.is_with_unclear;
        body.c.test_has_clock = has_clock || is_unclear;
        body.needs_clock(&ast.with);
        if is_unclear {
            self.unclear_with.insert(span);
        }
        let info = FuncInfo::made(module, Owner::Made, names());
        let func = self.new_func(Symbol::new("test"), span, info);
        self.program.funcs[func].is_async = true;
        let mut body = Body::new(self, env(), names(), None);
        let mut known = given.contexts.clone();
        if is_unclear {
            body.unknown_contexts(&mut known, span);
        }
        body.test = Some(known.into());
        body.func = Some(func);
        body.enter(Ret::Known(TypeTable::VOID), true);
        body.take_stand_ins(&given.services, ast.body.span);
        let params = body.stand_ins.len();
        let code = body.steps(&ast.body);
        body.finish(func, code);
        let made = &mut self.program.funcs[func];
        made.params = params as u32;
        made.defaults = vec![None; params];
        self.program.tests.push(Test {
            name,
            func,
            services: given.services,
            contexts: given.contexts,
            span,
        });
    }

    /// Checks what an app does when the program has stopped. Its code asks for services by their names, as a test does.
    pub fn stop_code(&mut self, module: ModuleId, handler: &'a ast::Handler) -> Option<FuncId> {
        let ty = self.struct_called("Problem")?;
        let names = || TypeParams::from([]);
        let info = FuncInfo::made(module, Owner::Made, names());
        let func = self.new_func(Symbol::new("stop"), handler.span, info);
        let of_app = self.program.app.iter().flat_map(|app| &app.contexts);
        let given: InTest = of_app.cloned().collect();
        let mut body = Body::new(self, Env::module(module), names(), None);
        body.test = Some(given);
        body.is_last_moment = true;
        body.func = Some(func);
        body.enter(Ret::Known(TypeTable::VOID), false);
        body.frame().params = 1;
        let nameless = Ident {
            name: Symbol::EMPTY,
            span: handler.event.span,
        };
        let name = handler.params.first().map_or(nameless, |param| param.name);
        body.declare(name, ty, VarKind::LambdaParam);
        if let Some(more) = handler.params.get(1) {
            body.report(Diagnostic::error(
                "event.parameters",
                more.name.span,
                "`stop` brings one value, the problem",
            ));
        }
        let code = body.steps(&handler.body);
        body.finish(func, code);
        let made = &mut self.program.funcs[func];
        made.params = 1;
        made.defaults = vec![None];
        Some(func)
    }

    /// The context by which a test sets something of the window, made when it is first used.
    fn setting(&mut self, name: Symbol) -> Option<ContextId> {
        if let Some(known) = self.settings.get(&name) {
            return Some(*known);
        }
        let nowhere = Span::new(mosaic_base::FileId(0), 0, 0);
        let (ty, value) = match name.as_str() {
            "dark" | "reduced_motion" | "motion" => {
                (TypeTable::BOOL, ExprKind::Const(Const::Bool(false)))
            }
            "can_hover" => (TypeTable::BOOL, ExprKind::Const(Const::Bool(true))),
            "direction" => {
                let id = *self.lang.enums.get(&Symbol::new("TextDirection"))?;
                (self.enum_type(id), ExprKind::Variant(0, Vec::new()))
            }
            "theme" => {
                let base = self.usual_theme().map_or(0, |id| id.0);
                let number = ExprKind::Const(Const::Int(i128::from(base)));
                (self.theme_ty()?, number)
            }
            _ => return None,
        };
        let id = self.program.contexts.push(Context {
            name,
            ty,
            default: Code::constant(Expr::new(value, ty, nowhere)),
            span: nowhere,
        });
        self.settings.insert(name, id);
        Some(id)
    }
}

impl<'a> Body<'_, 'a> {
    /// Reports something that only tests can do.
    pub(super) fn outside_test(&mut self, what: &str, span: Span) {
        self.report(
            Diagnostic::error(
                "test.outside_test",
                span,
                format!("`{what}` can only stand in the block of a `test`"),
            )
            .note(match what {
                "render" => "a component is shown by writing it among the views of another one",
                _ => "a program that can't go on calls `panic(\"…\")`",
            }),
        );
    }

    /// `expect e`
    pub(super) fn expect(&mut self, e: &'a ast::Expr, span: Span, out: &mut Vec<Stmt>) {
        if self.test.is_none() || self.is_last_moment {
            let word = Span::new(span.file, span.start, span.start + "expect".len() as u32);
            self.outside_test("expect", word);
        }
        // `expect(view.text, "3")`, as other tools compare.
        if let ast::ExprKind::Tuple(parts) = &e.kind
            && let [a, b] = &parts[..]
        {
            let reported = self.c.diagnostics.len();
            self.value(a, None);
            self.value(b, None);
            if self.c.diagnostics.len() == reported {
                let (a, b) = (self.c.text(a.span), self.c.text(b.span));
                let is_apart = e.span.start > span.start + "expect".len() as u32;
                let new = format!("{}{a} == {b}", if is_apart { "" } else { " " });
                let diagnostic = Diagnostic::error(
                    "type.mismatch",
                    e.span,
                    "`expect` takes one condition, and these are two values",
                );
                let title = "compare them";
                self.report(diagnostic.fix(FixStatus::Likely, title, e.span, new));
            }
            return;
        }
        let value = self.condition(e);
        self.assume(&value, true);
        out.push(Stmt {
            kind: StmtKind::Expect(value),
            span,
        });
    }

    // With

    /// Gives the function of a test, as its parameters, what stands in for services and is named in the test by itself.
    fn take_stand_ins(&mut self, given: &[(ServiceId, Code)], test: Span) {
        let text = self.c.text(test);
        for (service, code) in given {
            let ty = code.expr.ty;
            if !matches!(self.c.kind(ty), Ty::Service(..)) || !self.names_stand_in(text, *service) {
                continue;
            }
            let name = self.c.program.services[*service].name;
            let def = self.c.services[*service].place.def;
            _ = self.bind_again(name, code.expr.span, ty, def);
            // The name still means the service, so that nothing hides what it has.
            if let Some((_, LocalName::Var(var))) = self.names.pop() {
                self.stand_ins.push((*service, var));
            }
            self.frame().params += 1;
        }
    }

    /// Whether the name of a service stands in a text alone, or before something that the service doesn't have.
    fn names_stand_in(&self, text: &str, service: ServiceId) -> bool {
        let name = self.c.program.services[service].name.as_str();
        let is_part = |c: char| c.is_alphanumeric() || c == '_';
        text.match_indices(name).any(|(at, _)| {
            let after = &text[at + name.len()..];
            if text[..at].ends_with(|c: char| is_part(c) || c == '.') || after.starts_with(is_part)
            {
                return false;
            }
            let Some(member) = after.trim_start().strip_prefix('.') else {
                return true;
            };
            let member = member
                .split(|c: char| !is_part(c))
                .next()
                .unwrap_or_default();
            let member = Symbol::new(member);
            !self.c.services[service].members.contains_key(&member)
                && self.c.beside_service(service, member).is_none()
        })
    }

    /// What stands in for a service in this test, as a value.
    pub(super) fn stand_in(&mut self, service: ServiceId, span: Span) -> Option<Expr> {
        let var = self.stand_ins.iter().find(|(id, _)| *id == service)?.1;
        Some(self.read(var, span))
    }

    /// The implementation that stands in for a service in this test.
    pub(super) fn is_stood_in_by(&self, service: ServiceId) -> Option<CompId> {
        let var = self.stand_ins.iter().find(|(id, _)| *id == service)?.1;
        match *self.c.kind(self.vars[var].ty) {
            Ty::Service(_, comp) => Some(comp),
            _ => None,
        }
    }

    /// The entries after the `with` of a test, each as code of its own.
    fn given_to_test(&mut self, entries: &'a [(Ident, Option<ast::Expr>)]) -> With<Code> {
        self.given_by(entries, |b, f| {
            b.enter(Ret::Nothing, false);
            let value = f(b);
            let is_there = value.is_some();
            let value = value.unwrap_or_else(|| b.error(Span::default()));
            let code = b.leave_code(value, CodeRole::View);
            is_there.then_some(code)
        })
    }

    /// The entries after the `with` of a `render`.
    pub(super) fn given_to_render(&mut self, entries: &'a [(Ident, Option<ast::Expr>)]) -> With {
        let given = self.given_by(entries, |b, f| f(b));
        if !(given.services.iter()).any(|(_, value)| self.is_test_clock(value.ty)) {
            self.needs_clock(entries);
        }
        given
    }

    fn is_test_clock(&self, ty: TyId) -> bool {
        match *self.c.kind(ty) {
            Ty::Service(_, comp) => self.c.program.comps[comp].name == "TestClock",
            _ => false,
        }
    }

    /// Reports `motion: true` where a test has no clock that it can move. `entries` have none.
    fn needs_clock(&mut self, entries: &'a [(Ident, Option<ast::Expr>)]) {
        let motion = entries.iter().find(|(name, _)| name.name == "motion");
        let has_clock = self.c.test_has_clock || self.is_with_unclear;
        let Some((name, value)) = motion.filter(|_| !has_clock) else {
            return;
        };
        let is_off = |value: &ast::Expr| matches!(value.kind, ast::ExprKind::Bool(false));
        if value.as_ref().is_some_and(is_off) {
            return;
        }
        let mut diagnostic = Diagnostic::error(
            "test.motion",
            name.span,
            "to look at a moment, the test has to move the time, and there is no `TestClock` here",
        );
        if !entries.iter().any(|(name, _)| name.name == "clock") {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                "give it a clock that the test can move",
                name.span.at_start(),
                "clock: TestClock(), ",
            );
        }
        self.report(diagnostic);
    }

    fn given_by<S>(
        &mut self,
        entries: &'a [(Ident, Option<ast::Expr>)],
        mut code: impl FnMut(&mut Self, &mut dyn FnMut(&mut Self) -> Option<Expr>) -> Option<S>,
    ) -> With<S> {
        let mut with = With {
            services: Vec::new(),
            contexts: Vec::new(),
        };
        let mut names: Map<Symbol, Span> = Map::default();
        for (name, value) in entries {
            if name.name == Symbol::EMPTY {
                continue;
            }
            self.c.names_here(name.span, self.env.module, Wanted::Need);
            let WithName { mut entry, written } = self.entry_of_with(*name, value.is_none());
            if let Some(first) = names.insert(name.name, name.span) {
                self.report(
                    Diagnostic::error(
                        "test.with",
                        name.span,
                        format!("`{}` is given twice", name.name),
                    )
                    .label(first, "the first time here"),
                );
                entry = None;
            }
            let value = code(self, &mut |b| {
                let value = match (value, written) {
                    // Its message says what to write.
                    (None, None) if !b.is_near(name.name) => b.error(name.span),
                    (None, Some(meant)) => {
                        let span = name.span;
                        b.value_of_with(Ident { name: meant, span }, None, entry)
                    }
                    _ => b.value_of_with(*name, value.as_ref(), entry),
                };
                entry.is_some().then_some(value)
            });
            match (entry, value) {
                (Some(Entry::Service(id)), Some(value)) => with.services.push((id, value)),
                (Some(Entry::Context(id)), Some(value)) => with.contexts.push((id, value)),
                _ => {}
            }
        }
        with
    }

    /// What the name of an entry stands for. Local names don't count. One that `is_alone` has no value after it.
    fn entry_of_with(&mut self, name: Ident, is_alone: bool) -> WithName {
        let as_written = |entry| WithName {
            entry,
            written: Some(name.name),
        };
        let found = self.c.need(self.env.module, name.name).map(|e| e.def);
        let entry = match found {
            Some(def @ (Def::Service(_) | Def::Context(_))) => {
                return as_written(self.need_of(def, name.span));
            }
            Some(Def::Error) => {
                self.is_with_unclear = true;
                return as_written(None);
            }
            _ => self.c.setting(name.name).map(Entry::Context),
        };
        if entry.is_some() || SETTINGS.contains(&name.name.as_str()) {
            return as_written(entry);
        }
        let module = self.env.module;
        if found.is_none()
            && let Some(def) = self.c.need_elsewhere(name.name, module)
        {
            self.c.unknown_name(name, module, Wanted::Need, &[], None);
            return as_written(self.need_of(def, name.span));
        }
        let message = match found {
            Some(def) => format!(
                "`{}` is {}, and `with` gives services and contexts",
                name.name,
                self.c.what(def)
            ),
            None => format!("there is no service or context `{}`", name.name),
        };
        let mut meant = None;
        let mut written = None;
        let mut diagnostic = Diagnostic::error("test.with", name.span, message);
        // The service that something implements is most likely meant.
        let implemented = match found {
            Some(Def::Other(id)) => self.c.view_sig(id).and_then(|s| s.comp()),
            _ => None,
        };
        let implemented = implemented
            .and_then(|comp| self.c.program.comps[comp].implements.as_ref())
            .map(|i| i.service);
        if let Some(service) = implemented {
            let service = self.c.program.services[service].name;
            diagnostic = diagnostic
                .note(format!(
                    "it is the service `{service}` that gets another implementation: `{service}: {}()`",
                    name.name
                ))
                .fix(
                    FixStatus::Likely,
                    format!("write `{service}` before the `:`"),
                    name.span,
                    service.as_str(),
                );
        } else {
            let names = self.c.modules[module].names.iter();
            let names = names
                .chain(self.c.known_in(module))
                .chain(&self.c.behind_words);
            let names = names.filter(|(_, e)| matches!(e.def, Def::Service(_) | Def::Context(_)));
            let mut names: Vec<&str> = names.map(|(name, _)| name.as_str()).collect();
            names.extend(SETTINGS);
            names.sort_unstable();
            names.dedup();
            if let Some(better) = similar(name.name.as_str(), names) {
                meant = Some(Symbol::new(better));
                let given = is_alone && !self.is_near(Symbol::new(better));
                written = meant.filter(|_| !given);
                let new = match STAND_INS.iter().find(|(service, _)| *service == better) {
                    _ if !given => better.to_owned(),
                    Some((_, value)) => format!("{better}: {value}"),
                    None => format!("{better}: …"),
                };
                let title = format!("use `{better}`");
                diagnostic = diagnostic.fix(FixStatus::Likely, title, name.span, new);
            }
        }
        self.report(diagnostic);
        // What is missing then isn't another mistake.
        let meant = meant.and_then(|name| self.c.lookup(module, name));
        let meant = meant.map(|e| e.def).or(implemented.map(Def::Service));
        let entry = meant.and_then(|def| self.need_of(def, name.span));
        self.is_with_unclear |= entry.is_none();
        WithName { entry, written }
    }

    fn need_of(&mut self, def: Def, at: Span) -> Option<Entry> {
        match def {
            Def::Service(id) => {
                self.c.index.refer(at, self.c.services[id].place.def);
                Some(Entry::Service(id))
            }
            Def::Context(id) => {
                self.c.index.refer(at, self.c.contexts[id].def);
                Some(Entry::Context(id))
            }
            _ => None,
        }
    }

    /// The value of an entry after `with`. `name` alone is short for `name: name`.
    fn value_of_with(
        &mut self,
        name: Ident,
        value: Option<&'a ast::Expr>,
        entry: Option<Entry>,
    ) -> Expr {
        let want = match entry {
            Some(Entry::Context(id)) => Some(self.c.program.contexts[id].ty),
            Some(Entry::Service(_)) => None,
            None => Some(TypeTable::ERROR),
        };
        let found = match value {
            Some(value) => self.value(value, want),
            None if self.is_near(name.name) => {
                let target = self.named(name);
                self.use_target(target, want, name.span)
            }
            None if let Some(Entry::Service(id)) = entry
                && let Some(value) = self.stand_in(id, name.span) =>
            {
                value
            }
            None => {
                if entry.is_some() {
                    self.nothing_to_give(name);
                }
                return self.error(name.span);
            }
        };
        match entry {
            Some(Entry::Service(id)) => self.implementation(found, id),
            Some(Entry::Context(id)) => {
                let ty = self.c.program.contexts[id].ty;
                match self.try_convert(found, ty) {
                    Ok(value) => value,
                    Err(found) => {
                        let (shown, wanted) = (self.show(found.ty), self.show(ty));
                        self.report(Diagnostic::error(
                            "test.with",
                            found.span,
                            format!("`{}` is a `{wanted}`, and this is a `{shown}`", name.name),
                        ));
                        self.error(found.span)
                    }
                }
            }
            None => found,
        }
    }

    fn nothing_to_give(&mut self, name: Ident) {
        let text = name.name.as_str();
        let mut diagnostic = Diagnostic::error(
            "test.with",
            name.span,
            format!("`{text}` alone is short for `{text}: {text}`, and nothing here has this name"),
        );
        let stand_in = STAND_INS.iter().find(|(service, _)| *service == text);
        diagnostic = match stand_in {
            Some((_, value)) => diagnostic.fix(
                FixStatus::Likely,
                "give the one for tests",
                name.span.at_end(),
                format!(": {value}"),
            ),
            None => diagnostic.note(format!(
                "make a value before, as in `let {text} = …`, or give it here: `{text}: …`"
            )),
        };
        self.report(diagnostic);
    }

    /// Makes sure that a value is an implementation of a service.
    fn implementation(&mut self, value: Expr, wanted: ServiceId) -> Expr {
        if self.c.has_error(value.ty) || value.ty == TypeTable::NEVER {
            return self.error(value.span);
        }
        let of = match *self.c.kind(value.ty) {
            Ty::Service(service, _) if service == wanted => return value,
            Ty::Service(service, comp) => Some((service, comp)),
            _ => None,
        };
        let name = self.c.program.services[wanted].name;
        let message = match of {
            Some((of, comp)) => format!(
                "`{}` implements the service `{}`, not `{name}`",
                self.c.comps[comp].name, self.c.program.services[of].name
            ),
            None => format!(
                "this is a `{}`, not an implementation of the service `{name}`",
                self.show(value.ty)
            ),
        };
        self.report(Diagnostic::error("test.with", value.span, message));
        self.error(value.span)
    }

    // Contexts and services

    /// The value of a context for the code of a test: what the test has after `with`, or the default.
    pub(super) fn context_in_test(&mut self, id: ContextId, span: Span) -> Option<Expr> {
        let given = self.test.clone()?;
        let code = match given.iter().find(|(context, _)| *context == id) {
            Some((_, code)) => code.clone(),
            None if self.c.is_required(id) => {
                self.context_missing_here(id, span, &given);
                let ty = self.c.program.contexts[id].ty;
                return Some(Expr::new(ExprKind::Error, ty, span));
            }
            None => self.c.program.contexts[id].default.clone(),
        };
        let ty = self.c.program.contexts[id].ty;
        if matches!(code.expr.kind, ExprKind::Error) {
            return Some(Expr::new(ExprKind::Error, ty, span));
        }
        let frame = self.frame();
        let mut value = moved(&code.locals, code.expr, &mut frame.locals);
        frame.vars.resize(frame.locals.len(), None);
        value.span = span;
        Some(value)
    }

    /// What a test gives isn't known, so nothing is said about a context that it seems to lack.
    fn unknown_contexts(&self, known: &mut Vec<(ContextId, Code)>, span: Span) {
        for id in (0..self.c.contexts.len()).map(|i| ContextId(i as u32)) {
            if self.c.is_required(id) && known.iter().all(|(of, _)| *of != id) {
                let ty = self.c.program.contexts[id].ty;
                let error = Expr::new(ExprKind::Error, ty, span);
                known.push((id, Code::constant(error)));
            }
        }
    }

    /// Reports that the test, or the app, gives its own code no value for a context. However often that is used, it is one mistake.
    fn context_missing_here(&mut self, id: ContextId, span: Span, given: &InTest) {
        let missing = self.c.context_missing(id, span, None, self.is_last_moment);
        self.report(missing);
        let ty = self.c.program.contexts[id].ty;
        let error = Code::constant(Expr::new(ExprKind::Error, ty, span));
        let known = given.iter().cloned().chain([(id, error)]);
        self.test = Some(known.collect());
    }

    /// `clock.advance`, for an implementation of a service that the code has made.
    pub(super) fn member_of_service(
        &mut self,
        value: Expr,
        comp: CompId,
        name: Ident,
    ) -> Target<'a> {
        let found = self.c.comps[comp].members.get(&name.name).cloned();
        let Some(found) = found else {
            let of = self.c.comps[comp].name;
            let mut names: Vec<&str> = self.c.comps[comp]
                .members
                .iter()
                .filter(|(_, m)| m.private_in.is_none_or(|m| m == self.env.module))
                .map(|(n, _)| n.as_str())
                .collect();
            names.sort_unstable();
            let mut diagnostic = Diagnostic::error(
                "type.unknown_member",
                name.span,
                format!("`{of}` has no member `{}`", name.name),
            );
            if let Some(better) = similar(name.name.as_str(), names) {
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    format!("use `{better}`"),
                    name.span,
                    better,
                );
            }
            let service = self.c.program.comps[comp].implements.as_ref();
            if let Some(service) = service.map(|of| of.service)
                && self.c.beside_service(service, name.name).is_some()
            {
                let of = self.c.program.services[service].name;
                diagnostic = diagnostic.note(format!(
                    "`{of}.{}` belongs to the service and not to what implements it: components that get this one from a `with` can call it",
                    name.name
                ));
            }
            self.report(diagnostic);
            return Target::Error;
        };
        if self.is_private_elsewhere(&found, comp, name) {
            return Target::Error;
        }
        self.c.index.refer(name.span, found.def);
        let used = self.c.index.definitions[found.def].name;
        self.c.comps[comp].used.insert(used);
        match found.kind {
            InstanceKind::Cell(cell, _) => {
                let ty = self.c.cell_type(comp, cell, name.span);
                self.effect(EffectKind::Read(name.name), name.span);
                let span = value.span.to(name.span);
                Target::Value(Expr::new(
                    ExprKind::Field(Box::new(value), cell.0),
                    ty,
                    span,
                ))
            }
            InstanceKind::Func(func) => Target::Func {
                func,
                known: Vec::new(),
                this: Some(Box::new(value)),
            },
            InstanceKind::Event(..) => Target::Error,
        }
    }
}
