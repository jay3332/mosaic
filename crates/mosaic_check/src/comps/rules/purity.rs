//! Code of components that isn't a function must be pure, and may only call functions whose `needs` the component has.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{CompId, FuncId};

use crate::checker::Checker;
use crate::comps::{CodeRole, Noted, Sort};
use crate::consts::SERVICE;
use crate::decl::{Needed, Owner, Source};
use crate::effects::{Does, Effect, EffectKind};
use crate::text::list_of_names;

impl Checker<'_> {
    /// Holds what the code of components does against what it may do.
    pub fn component_effects(&mut self, does: &[Does]) {
        self.made_needs();
        self.service_effects(does);
        self.service_tokens(does);
        // First values may ask services and foreign code, so nothing that only these do counts for them.
        let mut without_services: Option<Vec<Does>> = None;
        for comp in (0..self.comps.len()).map(|i| CompId(i as u32)) {
            for noted in std::mem::take(&mut self.comps[comp].codes) {
                let is_refused = |e: &Effect| e.kind == EffectKind::Refused;
                if noted.quiet
                    || self.code_needs(comp, &noted)
                    || noted.effects.iter().any(is_refused)
                {
                    continue;
                }
                let mut effects = &noted.effects[..];
                if noted.role == CodeRole::Load
                    && let Some((last, before)) = effects.split_last()
                    && matches!(last.kind, EffectKind::Call(_) | EffectKind::Action)
                {
                    // This is the call that loads.
                    effects = before;
                }
                if noted.role == CodeRole::Spec
                    && let Some(print) = effects.iter().find(|e| prints(e, does))
                {
                    if self.has_no_value(print) {
                        continue;
                    }
                    self.report(
                        Diagnostic::error(
                            "effect.not_pure",
                            print.span,
                            "this prints something, and a `spec` only says what is true",
                        )
                        .note("a statement holds for all runs, and none of them is done while it is checked"),
                    );
                    continue;
                }
                let Some(effect) = effects.iter().find(|e| self.is_effect(e, does)) else {
                    continue;
                };
                if noted.role != CodeRole::State {
                    self.impure_code(effect, noted.role, does);
                    continue;
                }
                let does = without_services.get_or_insert_with(|| self.follow_calls(true));
                if let Some(effect) = effects.iter().find(|e| self.is_effect(e, does)) {
                    let does = std::mem::take(does);
                    self.impure_code(effect, noted.role, &does);
                    without_services = Some(does);
                }
            }
        }
    }

    /// The code of a service can't use tokens through functions either.
    fn service_tokens(&mut self, does: &[Does]) {
        let mut found = Vec::new();
        let is_service = |comp: CompId| matches!(self.comps[comp].sort, Sort::Service(_));
        for info in &self.funcs {
            let Owner::Component(comp) = info.owner else {
                continue;
            };
            if is_service(comp) && !info.quiet {
                found.extend(
                    info.effects
                        .iter()
                        .find_map(|e| self.token_through(e, does, SERVICE)),
                );
            }
        }
        for comp in self.comps.indices().filter(|comp| is_service(*comp)) {
            for noted in self.comps[comp].codes.iter().filter(|noted| !noted.quiet) {
                let effects = noted.effects.iter();
                found.extend(
                    effects
                        .copied()
                        .find_map(|e| self.token_through(&e, does, SERVICE)),
                );
            }
        }
        for diagnostic in found {
            self.report(diagnostic);
        }
    }

    /// Whether a function names a service that isn't known, so that its effects aren't either.
    fn needs_unknown(&self, func: FuncId) -> bool {
        let mut needs = self.funcs[func].needs.iter().flatten();
        self.is_strict() && needs.any(|need| need.what == Needed::Error)
    }

    /// A function that implements one of a service may only have effects if that one has.
    fn service_effects(&mut self, does: &[Does]) {
        for comp in (0..self.comps.len()).map(|i| CompId(i as u32)) {
            let Some(implements) = &self.program.comps[comp].implements else {
                continue;
            };
            let service = &self.program.services[implements.service];
            let pairs = implements.methods.iter().zip(&service.methods);
            let wrong = pairs.filter(|(own, wanted)| {
                own != wanted
                    && !self.funcs[**own].quiet
                    && !does[wanted.0 as usize].effects
                    && !self.needs_unknown(**wanted)
            });
            let wrong: Vec<(FuncId, FuncId)> = wrong.map(|(a, b)| (*a, *b)).collect();
            let of = service.name;
            for (own, wanted) in wrong {
                let effects = self.funcs[own].effects.iter();
                let Some(effect) = effects.copied().find(|e| self.is_effect(e, does)) else {
                    continue;
                };
                let name = self.func_name(own);
                let mut diagnostic = self
                    .not_pure(&effect, does)
                    .label(self.program.funcs[wanted].span, "this has no effects")
                    .note(format!(
                        "whoever calls `{of}.{name}` relies on what the service says about it"
                    ));
                let has_body = |ast: &mosaic_syntax::ast::Func| ast.body.is_some();
                if !self.funcs[wanted].source.func().is_some_and(has_body)
                    && let Some(edit) = self.needs_edit(wanted, &[])
                {
                    diagnostic = diagnostic
                        .note("a function that gives a value has effects if the service says so with `needs { }`")
                        .fix_edits(
                            FixStatus::Likely,
                            format!("let `{of}.{name}` have effects"),
                            vec![edit],
                        );
                }
                self.report(diagnostic);
            }
        }
    }

    /// A call that gives nothing can't stand in pure code whatever it does, nor can one that starts a task, and that was
    /// said.
    fn has_no_value(&self, effect: &Effect) -> bool {
        self.diagnostics.iter().any(|d| {
            matches!(d.code, "view.type" | "type.void" | "async.task_value")
                && d.span.file == effect.span.file
                && d.span.start <= effect.span.start
                && effect.span.end <= d.span.end
        })
    }

    fn impure_code(&mut self, effect: &Effect, role: CodeRole, does: &[Does]) {
        if self.has_no_value(effect) {
            return;
        }
        let effect = &self.in_lambda(*effect, does);
        let found = self.reached(*effect, does);
        if !matches!(found, EffectKind::Write(_) | EffectKind::Emit(_)) {
            let mut diagnostic = self.not_pure(effect, does);
            diagnostic = match role {
                CodeRole::View => {
                    diagnostic.note("views are made again whenever something changes; do this in a handler, `watch` or `mount`")
                }
                CodeRole::State => diagnostic.note("start it in `mount`, or load it with `async computed`"),
                CodeRole::Computed => {
                    diagnostic.note("a `state` can keep the result, set by `mount`, `watch` or a handler")
                }
                CodeRole::Spec => diagnostic.note("a `spec` only says what is true"),
                _ => diagnostic,
            };
            self.report(diagnostic);
            return;
        }
        let when = match role {
            CodeRole::View => "while views are made",
            CodeRole::State => "while a state gets its first value",
            CodeRole::Spec => "in a statement about the component",
            _ => "while a value is computed",
        };
        let message = match (effect.kind, found) {
            (EffectKind::Write(name), _) => format!("this changes `{name}` {when}"),
            (EffectKind::Emit(name), _) => format!("this sends the event `{name}` {when}"),
            (EffectKind::Call(func), EffectKind::Write(name)) => {
                format!(
                    "`{}` changes `{name}`, and is called {when}",
                    self.func_name(func)
                )
            }
            (EffectKind::Call(func), EffectKind::Emit(name)) => {
                format!(
                    "`{}` sends the event `{name}`, and is called {when}",
                    self.func_name(func)
                )
            }
            _ => format!("this lambda changes something {when}"),
        };
        self.report(match role {
            CodeRole::Spec => Diagnostic::error("effect.not_pure", effect.span, message)
                .note("a `spec` only says what is true"),
            _ => Diagnostic::error("state.in_view", effect.span, message)
                .note("change it in a handler, `watch` or `mount`; what follows from a state is a `computed` value"),
        });
    }

    /// What a lambda does that runs here, at its place in the lambda.
    fn in_lambda(&self, effect: Effect, does: &[Does]) -> Effect {
        let mut at = effect;
        for _ in 0..self.funcs.len() {
            let EffectKind::Closure(func) = at.kind else {
                break;
            };
            let mut inside = self.funcs[func].effects.iter().copied();
            let Some(next) = inside.find(|e| self.is_effect(e, does)) else {
                break;
            };
            at = next;
        }
        at
    }

    /// What an effect is in the end, after all calls.
    fn reached(&self, effect: Effect, does: &[Does]) -> EffectKind {
        let mut at = effect.kind;
        for _ in 0..self.funcs.len() {
            let (EffectKind::Call(func) | EffectKind::Closure(func)) = at else {
                break;
            };
            let next = self.funcs[func].effects.iter();
            let Some(next) = next.copied().find(|e| self.is_effect(e, does)) else {
                break;
            };
            at = next.kind;
        }
        at
    }

    // Needs

    /// Notes which `needs` of functions are used by the views that they make.
    fn made_needs(&mut self) {
        let mut calls: Vec<(CompId, FuncId)> = Vec::new();
        for (id, info) in self.funcs.iter_enumerated() {
            if let Owner::Component(comp) = info.owner
                && self.comps[comp].made_for.is_some()
            {
                calls.extend(self.called_by(id).into_iter().map(|(func, _)| (comp, func)));
            }
        }
        for comp in (0..self.comps.len()).map(|i| CompId(i as u32)) {
            if self.comps[comp].made_for.is_some() {
                for i in 0..self.comps[comp].codes.len() {
                    let found = self.calls_of(&self.comps[comp].codes[i]);
                    calls.extend(found.into_iter().map(|(func, _)| (comp, func)));
                }
            }
        }
        for (comp, func) in calls {
            for need in self.funcs[func].needs.clone().unwrap_or_default() {
                self.comp_has(comp, need.what);
            }
        }
        for info in &self.comps {
            let Some(func) = info.made_for else {
                continue;
            };
            for used in info.consumed.iter().filter(|c| c.used) {
                let needs = self.funcs[func].needs.iter_mut().flatten();
                needs
                    .filter(|n| n.what == used.what)
                    .for_each(|n| n.used = true);
            }
        }
    }

    fn called_by(&self, id: FuncId) -> Vec<(FuncId, Span)> {
        let mut calls = Vec::new();
        self.each_call(id, &mut calls);
        calls
    }

    /// All calls in a code, with those in its lambdas.
    fn calls_of(&self, noted: &Noted) -> Vec<(FuncId, Span)> {
        let mut calls = Vec::new();
        for effect in &noted.effects {
            if let EffectKind::Call(func) = effect.kind {
                calls.push((func, effect.span));
            }
        }
        for inner in &noted.closures {
            self.each_call(*inner, &mut calls);
        }
        calls
    }

    /// Reports calls of functions that need something which the component doesn't have.
    fn code_needs(&mut self, comp: CompId, noted: &Noted) -> bool {
        let mut missing: Vec<(Needed, Symbol)> = Vec::new();
        let mut first = None;
        for (func, span) in self.calls_of(noted) {
            if matches!(self.funcs[func].owner, Owner::Service(_)) {
                continue;
            }
            for need in self.funcs[func].needs.clone().unwrap_or_default() {
                let is_known = need.what == Needed::Error || self.comp_has(comp, need.what);
                if !is_known && !missing.iter().any(|m| m.0 == need.what) {
                    missing.push((need.what, need.name.name));
                    first.get_or_insert((func, span));
                }
            }
        }
        // Adding what was reported before cures this too.
        missing.retain(|m| !self.comps[comp].missing.contains(&m.1));
        let Some((func, span)) = first else {
            return false;
        };
        if missing.is_empty() {
            return true;
        }
        self.comps[comp].missing.extend(missing.iter().map(|m| m.1));
        let names: Vec<Symbol> = missing.iter().map(|m| m.1).collect();
        let what = list_of_names(names.iter());
        let info = &self.comps[comp];
        let who = match info.made_for {
            Some(func) => format!("`{}`", self.func_name(func)),
            None => format!("the {} `{}`", self.comp_word(comp), info.name),
        };
        let diagnostic = Diagnostic::error(
            "needs.missing",
            span,
            format!(
                "`{}` needs {what}, and {who} doesn't have {}",
                self.func_name(func),
                if names.len() == 1 { "it" } else { "them" }
            ),
        );
        let diagnostic = self.with_consume(comp, diagnostic, &names);
        self.report(diagnostic);
        true
    }

    /// Functions of services that are written with a body, each with the copies that implementations have taken over.
    pub fn service_copies(&self) -> Vec<(FuncId, FuncId)> {
        let mut copies = Vec::new();
        for (comp, info) in self.comps.iter_enumerated() {
            let Sort::Service(service) = info.sort else {
                continue;
            };
            let Some(implements) = &self.program.comps[comp].implements else {
                continue;
            };
            let wanted = &self.program.services[service].methods;
            for (own, wanted) in implements.methods.iter().zip(wanted) {
                if let (Source::Func(a), Source::Func(b)) =
                    (self.funcs[*own].source, self.funcs[*wanted].source)
                    && own != wanted
                    && std::ptr::eq(a, b)
                    && a.body.is_some()
                {
                    copies.push((*wanted, *own));
                }
            }
        }
        copies
    }
}

/// Whether something prints, itself or in what it calls.
fn prints(effect: &Effect, does: &[Does]) -> bool {
    match effect.kind {
        EffectKind::Print => true,
        EffectKind::Call(func) | EffectKind::Closure(func) => does[func.0 as usize].prints,
        _ => false,
    }
}
