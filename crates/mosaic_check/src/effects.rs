//! Which code does more than giving a value, and where that isn't allowed.
//!
//! While code is checked, each function notes its [`Effect`]s: what it does itself, and what it calls. When all code is
//! there, the calls are followed, and what [`Checker::effects`] finds is held against what the program promises. The rules
//! are in *Purity and needs* in chapter 6 of the specification.

use std::borrow::Cow;

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{FuncBody, FuncId, TokenId, TypeTable};

use crate::checker::Checker;
use crate::comps::Sort;
use crate::decl::{Needed, Owner, Source};
use crate::painters::WHY_PURE;

/// Something that code does besides giving its value, or that constants can't do.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Effect {
    pub kind: EffectKind,
    pub span: Span,
}

/// The kinds of [`Effect`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum EffectKind {
    /// Gives a state a new value.
    Write(Symbol),
    /// Tells the parent.
    Emit(Symbol),
    /// `claim()`
    Claim,
    /// Calls a function. What that means is known when all code has been checked.
    Call(FuncId),
    /// Calls a function value whose type allows effects.
    Action,
    /// `await`
    Wait,
    /// Starts a task.
    Start,
    /// Passes a lambda to a function that runs it before it returns.
    Closure(FuncId),

    // These aren't effects.
    /// `print`
    Print,
    /// Reads a state, property, service, context or token.
    Read(Symbol),
    /// Reads a token, whose value depends on the theme.
    Token(TokenId),
    /// Changes a variable of the function itself.
    Local,
    /// Waits where nothing can wait, which was reported. Other effects would only repeat it.
    Refused,
}

impl EffectKind {
    /// Whether it is an effect whatever is called.
    fn is_certain(self) -> bool {
        matches!(
            self,
            Self::Write(_) | Self::Emit(_) | Self::Claim | Self::Action | Self::Wait | Self::Start
        )
    }

    /// The function that decides whether this is an effect.
    fn calls(self) -> Option<FuncId> {
        match self {
            Self::Call(func) | Self::Closure(func) => Some(func),
            _ => None,
        }
    }
}

/// A statement whose value is dropped, and that does nothing if none of these calls does something.
#[derive(Clone)]
pub(crate) struct PendingUnused {
    pub calls: Vec<FuncId>,
    pub diagnostic: Diagnostic,
    /// What to say if one of them does something.
    pub otherwise: Option<Diagnostic>,
}

/// A function used as a value of a type that promises that it has no effects.
#[derive(Clone)]
pub(crate) struct Passed {
    /// The function or lambda.
    pub func: FuncId,
    pub span: Span,
    /// The whole value, of which `span` can be the beginning.
    pub whole: Span,
    /// For a lambda that is an argument of a call which can only use it while it runs: the function that is called.
    pub directly_to: Option<FuncId>,
}

/// The value of a property that is a function without effects: the component asks it for something.
#[derive(Clone)]
pub(crate) struct Asked {
    /// The value.
    pub span: Span,
    pub name: Symbol,
    /// The name of the component.
    pub of: Symbol,
    /// The names of its events.
    pub events: Vec<Symbol>,
}

/// What a function does, with everything that it calls.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct Does {
    pub effects: bool,
    pub prints: bool,
    pub reads: bool,
}

impl Does {
    fn add(&mut self, other: Self) -> bool {
        let before = *self;
        self.effects |= other.effects;
        self.prints |= other.prints;
        self.reads |= other.reads;
        *self != before
    }

    /// What one effect does by itself.
    fn itself(kind: EffectKind) -> Self {
        Self {
            effects: kind.is_certain(),
            prints: kind == EffectKind::Print,
            reads: matches!(kind, EffectKind::Read(_) | EffectKind::Token(_)),
        }
    }
}

impl<'a> Checker<'a> {
    /// Whether a call can change states, as far as the head of the function says.
    pub fn may_change_state(&self, func: FuncId) -> bool {
        let info = &self.funcs[func];
        info.needs.is_some() || self.is_of_instance(func)
    }

    /// Whether states can change while a function value runs that was made by the code here: a lambda, or a function by its name.
    pub fn changes_states(&self, func: FuncId) -> bool {
        let info = &self.funcs[func];
        let mut effects = info.effects.iter();
        info.needs.is_some()
            || effects.any(|effect| match effect.kind {
                EffectKind::Read(_)
                | EffectKind::Token(_)
                | EffectKind::Print
                | EffectKind::Local
                | EffectKind::Refused => false,
                EffectKind::Call(func) => self.call_changes(func),
                EffectKind::Closure(func) => self.changes_when_called(func),
                _ => true,
            })
    }

    /// Follows the calls of all functions, and reports effects where there must be none.
    pub fn effects(&mut self) {
        let does = self.follow_calls(false);
        self.component_effects(&does);
        self.hidden_effects(&does);
        self.quantified_effects(&does);
        self.effects_of_drop_conditions(&does);
        for id in (0..self.funcs.len()).map(|i| FuncId(i as u32)) {
            if !self.func_waits(id) {
                self.function_effects(id, &does);
            }
        }
        for pending in std::mem::take(&mut self.pending_unused) {
            let does_something = pending.calls.iter().any(|f| {
                let does = does[f.0 as usize];
                does.effects || does.prints
            });
            if !does_something {
                self.report(pending.diagnostic);
            } else if let Some(diagnostic) = pending.otherwise {
                self.report(diagnostic);
            }
        }
        self.does = does;
    }

    /// What each function does. First values of states may ask services and foreign functions, so there is a second answer, in
    /// which that doesn't count.
    pub fn follow_calls(&self, may_ask: bool) -> Vec<Does> {
        let count = self.funcs.len();
        let mut does = vec![Does::default(); count];
        let mut callers: Vec<Vec<u32>> = vec![Vec::new(); count];
        let mut todo = Vec::new();
        for (id, info) in self.funcs.iter_enumerated() {
            let index = id.0 as usize;
            does[index] = self.declared(id);
            does[index].effects &= !may_ask || matches!(info.owner, Owner::Trait(_));
            // What a trait says about a function holds for every implementation.
            if !matches!(info.owner, Owner::Trait(_) | Owner::Service(_)) {
                for effect in &info.effects {
                    does[index].add(Does::itself(effect.kind));
                    if let Some(func) = effect.kind.calls() {
                        callers[func.0 as usize].push(id.0);
                    }
                }
            }
            if does[index] != Does::default() {
                todo.push(id.0);
            }
        }
        // A function of a service does what the implementations do that have taken it over.
        for (wanted, own) in self.service_copies() {
            callers[own.0 as usize].push(wanted.0);
        }
        while let Some(id) = todo.pop() {
            let mut out = does[id as usize];
            // An effect that isn't allowed is reported once, in the function that has it.
            if out.effects && self.must_be_pure(FuncId(id)) {
                out.effects = false;
            }
            for caller in std::mem::take(&mut callers[id as usize]) {
                if does[caller as usize].add(out) {
                    todo.push(caller);
                }
                callers[id as usize].push(caller);
            }
        }
        does
    }

    /// What the head of a function says about it, for functions without code to look at.
    fn declared(&self, id: FuncId) -> Does {
        let info = &self.funcs[id];
        let has_code = match info.source {
            Source::Func(ast) => ast.body.is_some(),
            Source::Value(_) | Source::Version(..) | Source::Keep(_) => true,
            Source::Intrinsic | Source::Kernel(_) | Source::None => false,
        };
        let needs = info.needs.is_some();
        match info.owner {
            // A default that does nothing is what one writes first for sounds, so it says nothing about the others.
            Owner::Service(_) => Does {
                effects: match has_code {
                    true => needs || self.program.funcs[id].ret == TypeTable::VOID,
                    false => self.may_do_more(id) && !self.is_platform(id),
                },
                prints: false,
                reads: true,
            },
            Owner::Trait(_) => Does {
                effects: needs,
                prints: false,
                reads: needs,
            },
            // Foreign code only runs with the program. A constant can be read there at any time.
            Owner::Extern(_) => Does {
                effects: needs || info.source.func().is_some_and(|ast| !ast.is_pure),
                prints: false,
                reads: true,
            },
            // An `intrinsic` function of a service that has its own implementation. Others without code are only there while
            // nothing implements the service.
            Owner::Component(comp)
                if info.source.func().is_some_and(|ast| ast.is_intrinsic)
                    && !has_code
                    && matches!(self.comps[comp].sort, Sort::Service(_)) =>
            {
                Does {
                    effects: !self.is_platform(id),
                    prints: false,
                    reads: true,
                }
            }
            _ if has_code => Does {
                // Naming a service is enough to keep it out of constants.
                reads: info.needs.as_ref().is_some_and(|n| !n.is_empty()),
                ..Does::default()
            },
            _ => Does {
                effects: needs || self.program.funcs[id].is_async && info.def.is_some(),
                prints: self.lang.print == Some(id),
                reads: needs,
            },
        }
    }

    /// Whether a function of a service that has no body there may do more than give a value: then an implementation can have effects. Those of the
    /// library that have no body at all are part of the platform, and are taken as they are.
    fn may_do_more(&self, id: FuncId) -> bool {
        let info = &self.funcs[id];
        let func = &self.program.funcs[id];
        func.ret == TypeTable::VOID
            || func.is_async
            || info.needs.is_some()
            || info.source.func().is_some_and(|ast| ast.is_intrinsic)
    }

    /// Whether this is `system.platform`, what a program for the command line was called with, or the picture of a player or of the camera. It asks
    /// nothing, since it never changes while the program runs: a picture stays the same one, whatever is seen in it.
    fn is_platform(&self, id: FuncId) -> bool {
        const FIXED: [&str; 5] = [
            "camera.sight",
            "cli.fact",
            "cli.given",
            "system.platform",
            "tape.picture",
        ];
        self.is_std_func(id) && FIXED.contains(&self.program.funcs[id].name.as_str())
    }

    /// Whether a function is one that must have no effects because it doesn't say that it has some.
    pub fn must_be_pure(&self, id: FuncId) -> bool {
        let info = &self.funcs[id];
        match info.owner {
            Owner::Module
            | Owner::Extend(_)
            | Owner::Trait(_)
            | Owner::Condition(_)
            | Owner::Theme(_) => info.needs.is_none(),
            Owner::Component(_) => self.is_in_drawing(id) && !self.promises_effects(id),
            _ => false,
        }
    }

    fn hidden_effects(&mut self, does: &[Does]) {
        for passed in std::mem::take(&mut self.passed) {
            if !does[passed.func.0 as usize].effects {
                continue;
            }
            let is_lambda = self.funcs[passed.func].owner == Owner::Made;
            let text = self.text(passed.span);
            // An event is a function of its own, too.
            let is_name = !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || c == '_');
            let mut diagnostic = Diagnostic::error(
                "effect.hidden",
                passed.span,
                if is_lambda && is_name {
                    format!(
                        "`{text}` has effects, and the type that is expected here is for functions without"
                    )
                } else if is_lambda {
                    "this lambda has effects, and the type that is expected here is for functions without".to_string()
                } else {
                    format!(
                        "`{}` has effects, and the type that is expected here is for functions without",
                        self.func_name(passed.func)
                    )
                },
            );
            match passed.directly_to {
                Some(to) if !does[to.0 as usize].effects => continue,
                // It runs during a call that is an effect itself, and foreign objects can only be read with foreign functions.
                Some(to) if self.is_foreign(to) && self.only_asks_foreign(passed.func, does) => {
                    continue;
                }
                Some(to) if self.is_foreign(to) => {
                    diagnostic = diagnostic.note(
                        "a lambda for foreign code can call foreign functions without `needs`, and do nothing else",
                    );
                }
                // Not the usual words, because nobody means an effect here.
                Some(to)
                    if self.is_until(to)
                        && (self.why(passed.func, does))
                            .is_some_and(|why| why.contains("`clock.")) =>
                {
                    diagnostic = diagnostic.note(
                        "`until` asks again when a state changes that the condition reads, and never because time has passed: `await clock.until(moment)` waits for a time",
                    );
                }
                Some(to) => {
                    diagnostic = diagnostic.note(format!(
                        "`{}` has effects itself, so nobody could tell when those of the lambda happen",
                        self.func_name(to)
                    ));
                }
                None if self.has_canvas(passed.func) => diagnostic = diagnostic.note(WHY_PURE),
                None => {
                    let mut asked = self.asked.iter();
                    let note = match asked.find(|asked| is_same_start(asked.span, passed.whole)) {
                        Some(asked) => for_a_property(asked),
                        None => {
                            "only the types `(…) -> void` and `async (…) -> T` allow effects".into()
                        }
                    };
                    diagnostic = diagnostic.note(note);
                }
            }
            if let Some(why) = self.why(passed.func, does) {
                diagnostic = diagnostic.note(why);
            }
            self.report(diagnostic);
        }
    }

    /// Whether an error is reported at a place already.
    fn is_wrong_at(&self, span: Span) -> bool {
        let mut all = self.diagnostics.iter();
        all.any(|d| d.is_error() && d.span == span)
    }

    /// Reports effects in the condition and the body of a quantifier.
    fn quantified_effects(&mut self, does: &[Does]) {
        for effects in std::mem::take(&mut self.quantified) {
            let Some(effect) = effects.iter().find(|e| self.is_effect(e, does)) else {
                continue;
            };
            // The code around it may have to be pure too, and a quantifier can stand in another one.
            if self.is_wrong_at(effect.span) {
                continue;
            }
            let diagnostic = self.not_pure(effect, does);
            self.report(diagnostic.note(
                "`forall` and `exists` end as soon as the answer is known, so nobody could tell how often this happens",
            ));
        }
    }

    /// Conditions of handlers for `drop`, which are asked with every movement.
    fn effects_of_drop_conditions(&mut self, does: &[Does]) {
        for effects in std::mem::take(&mut self.drop_conditions) {
            let effect = effects.iter().find(|e| self.is_effect(e, does));
            let Some(effect) = effect.filter(|e| !self.is_wrong_at(e.span)) else {
                continue;
            };
            let diagnostic = self.not_pure(effect, does);
            self.report(diagnostic.note(
                "the condition is asked again and again while something is carried over the view",
            ));
        }
    }

    fn is_foreign(&self, func: FuncId) -> bool {
        matches!(self.funcs[func].owner, Owner::Extern(_))
    }

    /// Whether a function is written in another language and may give something else each time.
    pub fn asks_foreign(&self, func: FuncId) -> bool {
        let ast = self.funcs[func].source.func();
        self.is_foreign(func) && ast.is_some_and(|ast| !ast.is_pure)
    }

    /// Whether calls of foreign functions are the only effects of a function. Those with `needs` reach something outside of the program.
    fn only_asks_foreign(&self, func: FuncId, does: &[Does]) -> bool {
        let mut seen = vec![func];
        let mut at = 0;
        while let Some(&func) = seen.get(at) {
            at += 1;
            for effect in &self.funcs[func].effects {
                if !self.is_effect(effect, does) {
                    continue;
                }
                let Some(called) = effect.kind.calls() else {
                    return false;
                };
                let info = &self.funcs[called];
                match info.owner {
                    Owner::Extern(_) if info.needs.is_none() => {}
                    Owner::Module | Owner::Extend(_) | Owner::Component(_) | Owner::Made
                        if !info.effects.is_empty() =>
                    {
                        if !seen.contains(&called) {
                            seen.push(called);
                        }
                    }
                    // Services change what is outside of the lambda, and nobody knows what stands behind a trait.
                    _ => return false,
                }
            }
        }
        true
    }

    /// The chain of calls that leads from a function to an effect: `` `save` calls `store`, which waits ``.
    pub fn why(&self, func: FuncId, does: &[Does]) -> Option<String> {
        let mut at = func;
        let mut out = String::new();
        for step in 0..4 {
            let found = self.funcs[at]
                .effects
                .iter()
                .find(|e| self.is_effect(e, does))?;
            let subject = match step {
                0 if self.funcs[at].owner == Owner::Made => "it".to_string(),
                0 => format!("`{}`", self.func_name(at)),
                _ => ", which".to_string(),
            };
            out.push_str(&subject);
            out.push(' ');
            match found.kind {
                EffectKind::Call(next) => {
                    out.push_str(&format!("calls `{}`", self.func_name(next)));
                    if self.funcs[next].effects.is_empty() {
                        return Some(out);
                    }
                    at = next;
                }
                EffectKind::Closure(next) => {
                    out.push_str("runs a lambda");
                    at = next;
                }
                other => {
                    out.push_str(&does_what(other));
                    return Some(out);
                }
            }
        }
        Some(out)
    }

    pub fn is_effect(&self, effect: &Effect, does: &[Does]) -> bool {
        let called = effect
            .kind
            .calls()
            .is_some_and(|f| does[f.0 as usize].effects && !self.must_be_pure(f));
        effect.kind.is_certain() || called
    }

    /// Checks the effects of a function against its head.
    fn function_effects(&mut self, id: FuncId, does: &[Does]) {
        let info = &self.funcs[id];
        if info.needs_wrong
            // The rules for constants are stricter.
            || self.is_constant(id)
            || !matches!(
                info.owner,
                Owner::Module
                    | Owner::Extend(_)
                    | Owner::Trait(_)
                    | Owner::Condition(_)
                    | Owner::Theme(_)
                    | Owner::Component(_)
            )
        {
            return;
        }
        let mut calls = Vec::new();
        self.each_call(id, &mut calls);
        if self.missing_needs(id, &calls) {
            return;
        }
        self.unused_needs(id, does);
        if !self.must_be_pure(id) {
            return;
        }
        let effects = self.funcs[id].effects.iter();
        let mut effects = effects.copied().filter(|e| self.is_effect(e, does));
        // An effect in a quantifier is wrong in every function.
        let Some(effect) = effects.find(|e| !self.is_wrong_at(e.span)) else {
            return;
        };
        let mut diagnostic = self.not_pure(&effect, does);
        let info = &self.funcs[id];
        match (info.owner, info.source) {
            (Owner::Condition(_), _) => {
                diagnostic = diagnostic.note("the condition of a refinement type must be pure");
            }
            (_, Source::Value(_)) => diagnostic = diagnostic.note("a computed value must be pure"),
            (_, Source::Version(..)) => diagnostic = diagnostic.note("a kernel must be pure"),
            (_, Source::Keep(_)) => {
                diagnostic.code = "kernel.keep";
                diagnostic = diagnostic
                    .note("`keep if` compares what was measured, `self.speedup`, with constants");
            }
            (Owner::Component(comp), _) => {
                diagnostic = diagnostic.note(self.why_pure_drawing(comp));
            }
            // With `needs`, nothing that paints could call it.
            _ if self.has_canvas(id) => diagnostic = diagnostic.note(WHY_PURE),
            _ => {
                let name = self.func_name(id);
                diagnostic = diagnostic.note(format!(
                    "functions are pure unless they say otherwise, and `{name}` doesn't"
                ));
                if !self.program.funcs[id].inout_self
                    && !matches!(info.owner, Owner::Extend(e) if self.extends[e].implements.is_some())
                    && let Some(edit) = self.needs_edit(id, &[])
                {
                    diagnostic = diagnostic.fix_edits(
                        FixStatus::Likely,
                        format!("let `{name}` have effects"),
                        vec![edit],
                    );
                }
            }
        }
        self.report(diagnostic);
    }

    /// An effect in code that must be pure.
    pub fn not_pure(&self, effect: &Effect, does: &[Does]) -> Diagnostic {
        let message = match effect.kind {
            EffectKind::Call(func) => {
                format!(
                    "`{}` has effects, so it can't be called in pure code",
                    self.func_name(func)
                )
            }
            EffectKind::Closure(_) => {
                "this lambda has effects, so it can't run in pure code".to_string()
            }
            EffectKind::Write(name) => {
                format!("this changes `{name}`, which pure code can't do")
            }
            other => format!("this {}, which pure code can't do", does_what(other)),
        };
        let diagnostic = Diagnostic::error("effect.not_pure", effect.span, message);
        match effect.kind {
            EffectKind::Call(func)
                if matches!(self.program.funcs[func].body, FuncBody::Extern(..))
                    && self.program.funcs[func].ret != TypeTable::VOID
                    && self.is_own_sync(func) =>
            {
                let name = self.func_name(func);
                diagnostic.note(format!(
                    "if all that `{name}` does is to compute its result, it is a `pure func`"
                ))
            }
            EffectKind::Call(func) | EffectKind::Closure(func)
                if !self.funcs[func].effects.is_empty() =>
            {
                match self.why(func, does) {
                    Some(why) => diagnostic.note(why),
                    None => diagnostic,
                }
            }
            _ => diagnostic,
        }
    }

    /// Whether a function of this package gives its result at once.
    fn is_own_sync(&self, func: FuncId) -> bool {
        let ast = self.funcs[func].source.func();
        ast.is_some_and(|ast| !ast.is_async && !self.project.is_std(ast.name.span.file))
    }

    /// All calls of a function, with those in its lambdas.
    pub fn each_call(&self, id: FuncId, out: &mut Vec<(FuncId, Span)>) {
        for effect in &self.funcs[id].effects {
            if let EffectKind::Call(func) = effect.kind {
                out.push((func, effect.span));
            }
        }
        // Lambdas come after the function that they are in.
        for inner in &self.funcs[id].closures {
            self.each_call(*inner, out);
        }
    }

    /// Whether a function belongs to a component that has something for all of its code.
    fn consumes(&mut self, id: FuncId, what: Needed) -> bool {
        match self.funcs[id].owner {
            Owner::Component(comp) => self.comp_has(comp, what),
            _ => false,
        }
    }

    /// Reports calls of functions that need something which this one doesn't have.
    fn missing_needs(&mut self, id: FuncId, calls: &[(FuncId, Span)]) -> bool {
        let mut missing: Vec<(Needed, Symbol, Span, FuncId)> = Vec::new();
        for (func, span) in calls {
            if matches!(self.funcs[*func].owner, Owner::Service(_)) {
                continue;
            }
            for need in self.funcs[*func].needs.clone().unwrap_or_default() {
                let own = self.funcs[id].needs.as_mut();
                if need.what == Needed::Error {
                    // It may be any of them.
                    own.into_iter().flatten().for_each(|own| own.used = true);
                    continue;
                }
                let own = own.and_then(|n| n.iter_mut().find(|o| o.what == need.what));
                if let Some(own) = own {
                    own.used = true;
                } else if !self.consumes(id, need.what) && missing.iter().all(|m| m.0 != need.what)
                {
                    missing.push((need.what, need.name.name, *span, *func));
                }
            }
        }
        let is_code = matches!(self.funcs[id].source, Source::Func(_));
        let owner = self.funcs[id].owner;
        let first = missing.first().map(|m| (m.2, m.3));
        // It may have it by a name that is still unknown, which is reported.
        let needs = self.funcs[id].needs.iter().flatten();
        let mut unknown: Vec<Symbol> = needs
            .filter(|n| n.what == Needed::Error)
            .map(|n| n.name.name)
            .collect();
        if let Owner::Component(comp) = owner {
            let consumed = self.comps[comp].consumed.iter();
            let consumed = consumed.filter(|c| c.what == Needed::Error);
            unknown.extend(consumed.map(|c| c.name.name));
        }
        missing.retain(|m| !unknown.contains(&m.1));
        if let Owner::Component(comp) = owner {
            // Adding what was reported before cures this too.
            missing.retain(|m| self.comps[comp].missing.insert(m.1));
        }
        let Some((span, func)) = first else {
            return false;
        };
        if missing.is_empty() {
            return true;
        }
        let names: Vec<Symbol> = missing.iter().map(|m| m.1).collect();
        let own_name = self.func_name(id);
        let who = match own_name.as_str() {
            "mount" | "watch" if !is_code => format!("this `{own_name}`"),
            name if !is_code && name.starts_with("on_") => "this handler".to_string(),
            name => format!("`{name}`"),
        };
        let what = crate::text::list_of_names(names.iter());
        let mut diagnostic = Diagnostic::error(
            "needs.missing",
            span,
            format!(
                "`{}` needs {what}, and {who} doesn't have {}",
                self.func_name(func),
                if names.len() == 1 { "it" } else { "them" }
            ),
        );
        if let Owner::Component(comp) = owner {
            diagnostic = self.with_consume(comp, diagnostic, &names);
        } else if is_code && let Some(edit) = self.needs_edit(id, &names) {
            diagnostic = diagnostic.fix_edits(
                FixStatus::Certain,
                format!("add {what} to `needs`"),
                vec![edit],
            );
        } else if matches!(self.funcs[id].source, Source::Value(_)) {
            diagnostic = diagnostic.note(
                "a `computed` value has no `needs`; a `func` can say that it needs something",
            );
        }
        self.report(diagnostic);
        true
    }

    fn unused_needs(&mut self, id: FuncId, does: &[Does]) {
        let info = &self.funcs[id];
        let Source::Func(ast) = info.source else {
            return;
        };
        // An implementation has the needs that the trait gives it.
        let is_given = match info.owner {
            Owner::Extend(e) => self.extends[e].implements.is_some(),
            Owner::Trait(_) => true,
            _ => false,
        };
        if ast.body.is_none() || is_given {
            return;
        }
        let needs = info.needs.clone().unwrap_or_default();
        let effects = &info.effects;
        // An empty `needs` allows effects without a service.
        let keep = !matches!(info.owner, Owner::Component(_))
            && effects.iter().any(|e| self.is_effect(e, does));
        let whole = match (keep, needs.len()) {
            (false, 1) => ast.needs_span.and_then(|span| self.without_needs(span)),
            _ => None,
        };
        for (i, need) in needs.iter().enumerate().filter(|(_, n)| !n.used) {
            let name = need.name;
            let span = match (needs.get(i + 1), i.checked_sub(1).map(|b| &needs[b])) {
                (Some(next), _) => Span::new(name.span.file, name.span.start, next.name.span.start),
                (None, Some(before)) => {
                    Span::new(name.span.file, before.name.span.end, name.span.end)
                }
                (None, None) => whole.unwrap_or(name.span),
            };
            self.report(
                Diagnostic::warning(
                    "needs.unused",
                    name.span,
                    format!("`{}` doesn't use `{}`", self.func_name(id), name.name),
                )
                .fix(
                    FixStatus::Certain,
                    format!("remove `{}`", name.name),
                    span,
                    "",
                ),
            );
        }
    }

    /// What to remove so that a function has no `needs`: also the space before it.
    fn without_needs(&self, needs: Span) -> Option<Span> {
        let text = &self.project.sources.file(needs.file).text;
        let inside = &text[needs.start as usize..needs.end as usize];
        if inside.contains("//") || inside.contains("/*") {
            return None;
        }
        let before = text[..needs.start as usize].trim_end().len() as u32;
        Some(Span::new(needs.file, before, needs.end))
    }

    /// Adds names to the `needs` of a function, or `needs { }` if there are none to add.
    pub fn needs_edit(&self, id: FuncId, names: &[Symbol]) -> Option<Edit> {
        let ast = self.funcs[id].source.func()?;
        if mosaic_syntax::ast::is_sign(ast.name.name.as_str()) {
            return None;
        }
        let names: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
        let names = names.join(", ");
        if let Some(span) = ast.needs_span {
            return Some(match ast.needs.last() {
                Some(last) => Edit {
                    span: last.span.at_end(),
                    text: format!(", {names}"),
                },
                None => Edit {
                    span,
                    text: format!("needs {{ {names} }}"),
                },
            });
        }
        let at = match &ast.ret {
            Some(ret) => ret.span.at_end(),
            None => self.after_params(ast)?,
        };
        let text = if names.is_empty() {
            " needs { }".to_string()
        } else {
            format!(" needs {{ {names} }}")
        };
        Some(Edit { span: at, text })
    }

    /// The place behind the parameters of a function, where its result type would be written.
    pub fn after_params(&self, ast: &mosaic_syntax::ast::Func) -> Option<Span> {
        let file = &self.project.sources.file(ast.span.file).text;
        let from = ast.params.last().map_or(ast.name.span.end, |p| {
            let ty = p.ty.as_ref().map_or(p.name.span.end, |t| t.span.end);
            p.default.as_ref().map_or(ty, |d| d.span.end)
        });
        let close = file[from as usize..].find(')')?;
        let at = from + close as u32 + 1;
        Some(Span::new(ast.span.file, at, at))
    }
}

/// What a certain effect does, after `this` or a name.
pub(crate) fn does_what(kind: EffectKind) -> Cow<'static, str> {
    let words = match kind {
        EffectKind::Write(name) => return format!("changes `{name}`").into(),
        EffectKind::Emit(name) => return format!("sends the event `{name}`").into(),
        EffectKind::Claim => "claims a press",
        EffectKind::Action => "calls a function value that can have effects",
        EffectKind::Wait => "waits",
        EffectKind::Start => "starts a task",
        EffectKind::Print => "prints",
        EffectKind::Read(_) => "reads something that can change",
        EffectKind::Token(_) => "uses a token",
        EffectKind::Call(_) | EffectKind::Closure(_) => "calls a function",
        EffectKind::Local => "changes a variable",
        EffectKind::Refused => "waits where nothing can wait",
    };
    words.into()
}

/// Whether two places begin at the same letter. That of a lambda with a block has only what stands before it.
fn is_same_start(a: Span, b: Span) -> bool {
    a.file == b.file && a.start == b.start
}

/// Why the value of a property has no effects, and where they belong.
fn for_a_property(asked: &Asked) -> String {
    let Asked {
        name, of, events, ..
    } = asked;
    let names: Vec<String> = events.iter().map(|event| format!("`on {event}`")).collect();
    let place = match names.as_slice() {
        [] => format!("an event, and `{of}` has none"),
        [one] => format!("its event: {one}"),
        many => format!("one of its events: {}", many.join(", ")),
    };
    format!(
        "`{of}` asks `{name}` whenever it needs the answer, so nobody could tell how often this happens; what is done belongs into {place}"
    )
}
