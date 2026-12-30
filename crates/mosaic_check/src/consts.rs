//! Constants: which types they can have, circles, and what stops while they are evaluated.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::opt::evaluate::{Evaluator, MOST_WORK, Outcome, Why};
use mosaic_ir::{Code, Expr, FuncBody, FuncId, GlobalId, TokenId, Ty, TyId, TypeTable, ViewKind};

use crate::checker::{Checker, GlobalState, Mention};
use crate::decl::{Owner, Source};
use crate::effects::{Does, Effect, EffectKind, does_what};
use crate::hash::{Map, Set};
use crate::index::DefinitionKind;

/// How much work computing one constant can be, in calls and rounds of loops. A build does as much, so that a constant that stops is
/// always reported here.
pub(crate) const STEPS: u64 = MOST_WORK;

/// The same for people.
pub(crate) const STEPS_SHOWN: &str = "2 million";

/// Why a constant can't use a token.
pub(crate) const CONSTANT: &str = "a constant has its value before there is a theme";

/// Why the code of a service can't use one.
pub(crate) const SERVICE: &str = "a service belongs to no place on the screen, so it has no theme";

/// A constant value for a refinement type, whose condition couldn't be proved.
#[derive(Clone)]
pub(crate) struct PendingProof {
    /// The conditions of the type and those that it is based on.
    pub conditions: Vec<FuncId>,
    pub value: Expr,
    /// What to report if the condition isn't true.
    pub otherwise: Diagnostic,
    /// Its message if the condition is known to be false.
    pub wrong: String,
}

impl<'a> Checker<'a> {
    /// Checks all constants, when all code is there.
    pub fn constants(&mut self) {
        for id in (0..self.globals.len()).map(|i| GlobalId(i as u32)) {
            let effects = self.globals[id].effects.clone();
            self.constant_effects(&effects, "a constant");
        }
        let generic = (0..self.funcs.len()).map(|i| FuncId(i as u32));
        let mut generic: Vec<FuncId> = generic.filter(|id| self.is_constant(*id)).collect();
        for id in &generic {
            let effects = self.funcs[*id].effects.clone();
            self.constant_effects(&effects, "a constant");
        }
        for effects in std::mem::take(&mut self.context_effects) {
            self.constant_effects(&effects, "the default of a context");
        }
        for effects in std::mem::take(&mut self.default_effects) {
            self.default_is_pure(&effects);
        }
        for id in (0..self.refined.len()).map(|i| mosaic_ir::RefinedId(i as u32)) {
            let condition = self.program.refined[id].condition;
            let does = self.does[condition.0 as usize];
            if does.prints && !does.effects {
                let effects = self.funcs[condition].effects.iter();
                if let Some(effect) = effects.copied().find(|e| self.prints_or_reads(e)) {
                    self.report(Diagnostic::error(
                        "effect.not_pure",
                        effect.span,
                        "the condition of a refinement type can't print",
                    ));
                }
            }
        }
        self.const_funcs();
        if self.circles(&generic) | self.circles_in_traits() {
            // They would call each other without end.
            generic.clear();
        }
        self.evaluate(&generic);
        self.count_samples();
    }

    /// Whether a function stands for a constant. Those of a type with type parameters have a value for each type.
    pub fn is_constant(&self, id: FuncId) -> bool {
        let info = &self.funcs[id];
        let is_const = |def| self.index.definitions[def].kind == DefinitionKind::Const;
        matches!(info.source, Source::Value(_)) && info.def.is_some_and(is_const)
    }

    /// Whether something isn't allowed in constants although it is no effect.
    fn prints_or_reads(&self, effect: &Effect) -> bool {
        match effect.kind {
            EffectKind::Print | EffectKind::Read(_) | EffectKind::Token(_) => true,
            EffectKind::Call(func) | EffectKind::Closure(func) => {
                let does = self.does[func.0 as usize];
                does.prints || does.reads
            }
            _ => false,
        }
    }

    fn has_effect(&self, effect: &Effect) -> bool {
        match effect.kind {
            EffectKind::Call(func) | EffectKind::Closure(func) => {
                self.does[func.0 as usize].effects
            }
            EffectKind::Print
            | EffectKind::Read(_)
            | EffectKind::Token(_)
            | EffectKind::Local
            | EffectKind::Refused => false,
            _ => true,
        }
    }

    pub fn constant_effects(&mut self, effects: &[Effect], of: &str) {
        if effects.iter().any(|e| e.kind == EffectKind::Refused) {
            return;
        }
        let bad = effects
            .iter()
            .find(|e| self.has_effect(e) || self.prints_or_reads(e));
        let Some(effect) = bad else {
            return;
        };
        if let Some(diagnostic) = self.token_through(effect, &self.does, CONSTANT) {
            self.report(diagnostic);
            return;
        }
        let message = match effect.kind {
            EffectKind::Call(func) => {
                let name = self.func_name(func);
                let does = self.does[func.0 as usize];
                let what = if does.effects {
                    "has effects"
                } else if does.prints {
                    "prints"
                } else if matches!(self.funcs[func].owner, Owner::Extern(_)) {
                    "comes from a library, which is only there when the program runs"
                } else {
                    "needs something that isn't there yet"
                };
                format!("`{name}` {what}, so {of} can't use it")
            }
            EffectKind::Closure(_) => format!("this lambda has effects, so {of} can't use it"),
            EffectKind::Read(name) => {
                format!("`{name}` has no value before the program runs, so {of} can't use it")
            }
            other => format!("this {}, which {of} can't do", does_what(other)),
        };
        let mut diagnostic = Diagnostic::error("const.not_pure", effect.span, message);
        if let EffectKind::Call(func) = effect.kind
            && let Some(why) = self.why(func, &self.does)
            && !self.funcs[func].effects.is_empty()
        {
            diagnostic = diagnostic.note(why);
        }
        diagnostic = diagnostic.note("constants are evaluated while compiling");
        self.report(diagnostic);
    }

    /// Reports that a function uses a token, directly or through others, where there is no theme.
    pub fn token_through(&self, effect: &Effect, does: &[Does], why: &str) -> Option<Diagnostic> {
        let (EffectKind::Call(func) | EffectKind::Closure(func)) = effect.kind else {
            return None;
        };
        let does = does[func.0 as usize];
        if !does.reads || does.effects || does.prints {
            return None;
        }
        let (token, at) = self.token_in(func, &mut Set::default())?;
        let token = self.token_name(token);
        let message = match effect.kind {
            EffectKind::Call(_) => {
                let name = self.func_name(func);
                format!("`{name}` uses the token `{token}`, and {why}")
            }
            _ => format!("this uses the token `{token}`, and {why}"),
        };
        Some(
            Diagnostic::error("token.no_theme", effect.span, message)
                .label(at, "the token is used here")
                .note("components, templates and functions that they call can use tokens"),
        )
    }

    /// The first token that a function uses, and where.
    fn token_in(&self, func: FuncId, seen: &mut Set<FuncId>) -> Option<(TokenId, Span)> {
        if !seen.insert(func) {
            return None;
        }
        let effects = &self.funcs[func].effects;
        effects.iter().find_map(|effect| match effect.kind {
            EffectKind::Token(token) => Some((token, effect.span)),
            EffectKind::Call(next) | EffectKind::Closure(next) => self.token_in(next, seen),
            _ => None,
        })
    }

    fn default_is_pure(&mut self, effects: &[Effect]) {
        if let Some(effect) = effects.iter().find(|e| self.has_effect(e)) {
            let diagnostic = self.not_pure(effect, &self.does);
            self.report(diagnostic.note("a default must be pure"));
        }
    }

    /// Types that constants can't have.
    pub fn const_type(&mut self, id: GlobalId, ty: TyId) {
        let ast = self.globals[id].ast;
        let at = ast.ty.as_ref().map_or(ast.name.span, |t| t.span);
        if let Some(diagnostic) = self.no_const_type(ty, at) {
            self.report(diagnostic);
        }
    }

    /// Why a constant can't have a type.
    pub fn no_const_type(&mut self, ty: TyId, at: Span) -> Option<Diagnostic> {
        let what = match ty {
            TypeTable::VOID => "has no value".to_string(),
            TypeTable::NEVER => "never gets a value".to_string(),
            _ => {
                let mut bad = None;
                self.has_view_or_action(ty, &mut Vec::new(), &mut bad);
                match bad {
                    Some(view) if ViewKind::of(view).is_some() => {
                        let shown = self.show(view);
                        format!("holds a `{shown}`, which only exists in a component")
                    }
                    Some(action) => {
                        let shown = self.show(action);
                        format!("holds a `{shown}`, which can have effects")
                    }
                    None => return None,
                }
            }
        };
        Some(Diagnostic::error(
            "const.type",
            at,
            format!(
                "a constant can't have the type `{}`: it {what}",
                self.show(ty)
            ),
        ))
    }

    pub fn has_view_or_action(&mut self, ty: TyId, seen: &mut Vec<TyId>, bad: &mut Option<TyId>) {
        /// A generic type that contains itself with ever larger types never ends. That is reported elsewhere.
        const MOST: usize = 1000;
        if bad.is_some() || seen.contains(&ty) || seen.len() >= MOST {
            return;
        }
        seen.push(ty);
        match *self.kind(ty) {
            Ty::View | Ty::ScenePart => {
                *bad = Some(ty);
                return;
            }
            Ty::Func { .. } => {
                if self.is_action(ty) {
                    *bad = Some(ty);
                }
                return;
            }
            _ => {}
        }
        for part in self.parts_of(ty) {
            self.has_view_or_action(part, seen, bad);
        }
    }

    /// Reports constants that need their own value, directly or through other constants and functions, and says whether there are some. `generic`
    /// are the functions that stand for constants.
    fn circles(&mut self, generic: &[FuncId]) -> bool {
        #[derive(Clone, Copy, PartialEq)]
        enum Mark {
            Open(usize),
            Done,
        }
        let mut marks: Map<Mention, Mark> = Map::default();
        let mut found = Vec::new();
        let globals = self.globals.iter_enumerated();
        let globals = globals.map(|(id, global)| (Mention::Const(id), global.ast.name.span));
        let funcs = generic
            .iter()
            .map(|id| (Mention::Func(*id), self.program.funcs[*id].span));
        for (id, start) in globals.chain(funcs) {
            if marks.contains_key(&id) {
                continue;
            }
            // The way to where the search is, with how many mentions of each have been followed.
            let mut path: Vec<(Mention, usize, Span)> = Vec::new();
            path.push((id, 0, start));
            marks.insert(id, Mark::Open(0));
            while let Some((at, next, _)) = path.last_mut() {
                let uses = match *at {
                    Mention::Const(id) => &self.globals[id].uses,
                    Mention::Func(id) => &self.funcs[id].uses,
                };
                let Some((to, span)) = uses.get(*next).copied() else {
                    marks.insert(*at, Mark::Done);
                    path.pop();
                    continue;
                };
                *next += 1;
                match marks.get(&to) {
                    Some(Mark::Done) => {}
                    Some(Mark::Open(from)) => {
                        // Functions that call each other are fine.
                        let circle = &path[*from..];
                        let first = circle.iter().position(|p| match p.0 {
                            Mention::Const(_) => true,
                            Mention::Func(id) => self.is_constant(id),
                        });
                        if let Some(first) = first {
                            let mut steps: Vec<(Mention, Span)> =
                                circle.iter().skip(1).map(|p| (p.0, p.2)).collect();
                            steps.push((to, span));
                            let count = steps.len();
                            steps.rotate_left(first % count);
                            found.push(steps);
                        }
                    }
                    None => {
                        marks.insert(to, Mark::Open(path.len()));
                        path.push((to, 0, span));
                    }
                }
            }
        }
        for steps in &found {
            self.report_circle(steps);
        }
        !found.is_empty()
    }

    /// `steps` are mentions, each of them inside of the one before, and the last one leads back to where the first one is.
    fn report_circle(&mut self, steps: &[(Mention, Span)]) {
        let Some((last, _)) = steps.last().copied() else {
            return;
        };
        let named = |c: &Self, m: Mention| match m {
            Mention::Const(id) => c.program.globals[id].name,
            Mention::Func(id) => c.func_name(id),
        };
        let name = named(self, last);
        let mut diagnostic = Diagnostic::error(
            "const.cycle",
            steps[0].1,
            if steps.len() == 1 {
                format!("the constant `{name}` can't be made from itself")
            } else {
                format!("the constant `{name}` needs its own value")
            },
        );
        for pair in steps.windows(2) {
            let (from, to) = (named(self, pair[0].0), named(self, pair[1].0));
            diagnostic = diagnostic.label(pair[1].1, format!("`{from}` uses `{to}` here"));
        }
        self.report(diagnostic);
    }

    /// Evaluates the constants of the project, and values whose place in a refinement type couldn't be proved. `generic` are the functions that
    /// stand for constants.
    fn evaluate(&mut self, generic: &[FuncId]) {
        let own: Vec<GlobalId> = self
            .globals
            .iter_enumerated()
            // Others can stop only when the program runs, which is said then.
            .filter(|(_, g)| !self.modules[g.module].is_std && !self.is_out_of_sight(g.module))
            .map(|(id, _)| id)
            .collect();
        let generic = generic.iter().copied();
        let generic = generic.filter(|id| !self.modules[self.funcs[*id].module].is_std);
        let generic: Vec<FuncId> = generic.collect();
        if own.is_empty()
            && generic.is_empty()
            && self.pending_proofs.is_empty()
            && self.opener.is_empty()
        {
            return;
        }
        let mut proofs = Vec::new();
        let (mut found, mut slow) = (Vec::new(), Vec::new());
        let mut is_generic = false;
        let (mut evaluator, unknown) = loop {
            // Files that were read have more of them.
            proofs.append(&mut self.pending_proofs);
            let mut evaluator = self.evaluator();
            let unknown = self.open_files(&mut evaluator);
            if !self.opener.wants_more() {
                break (evaluator, unknown);
            }
            drop(evaluator);
            self.read_wanted();
        };
        let everything = !proofs.is_empty();
        let all = self.globals.iter_enumerated();
        // Those of the library that nothing uses may have no value yet.
        let all = all.filter(|(_, g)| g.state == GlobalState::Done);
        let all = all.map(|(id, _)| id);
        let all: Vec<GlobalId> = all.collect();
        let roots = if everything { all } else { own };
        for (id, outcome) in evaluator.globals(roots) {
            is_generic |= outcome == Outcome::Generic;
            let value = &self.program.globals[id];
            let span = value.value.expr.span;
            match outcome {
                Outcome::Stops(places, why) => {
                    found.push(self.stops(value.name, span, &places, &why));
                }
                Outcome::TooMuch if !self.project.is_std(span.file) => {
                    slow.push(too_much(value.name, span));
                }
                _ => {}
            }
        }
        // What depends on a type parameter has no value here.
        for func in generic.into_iter().map(|id| &self.program.funcs[id]) {
            let FuncBody::Expr(value) = &func.body else {
                continue;
            };
            let code = Code {
                locals: func.locals.clone(),
                ..Code::constant(value.clone())
            };
            if let (Outcome::Stops(places, why), _) = evaluator.code(&code) {
                found.push(self.stops(func.name, value.span, &places, &why));
            }
        }
        let mut refused = Vec::new();
        for proof in proofs {
            let mut holds = true;
            let mut otherwise = proof.otherwise;
            for condition in &proof.conditions {
                match evaluator.holds(*condition, &proof.value) {
                    (Outcome::Done, true) => {}
                    (Outcome::Done, false) => {
                        holds = false;
                        otherwise.message.clone_from(&proof.wrong);
                        otherwise.notes.clear();
                    }
                    _ => holds = false,
                }
            }
            if !holds {
                refused.push(otherwise);
            }
        }
        found.extend(crate::body::limited(refused));
        drop(evaluator);
        self.put_files_in(&unknown);
        let is_right = found.is_empty() && !self.diagnostics.iter().any(Diagnostic::is_error);
        if is_generic && is_right {
            // All of them again, with those that were too much work.
            found = self.evaluate_generic();
        } else {
            // A path in it that can't be computed says more, and where.
            slow.retain(|slow| {
                let of = slow.place_in_code();
                let is_told = |d: &Diagnostic| {
                    let at = d.place_in_code();
                    d.is_error() && at.file == of.file && of.start <= at.start && at.end <= of.end
                };
                !self.diagnostics.iter().any(is_told)
            });
            found.append(&mut slow);
        }
        self.diagnostics.extend(found);
    }

    /// The same for constants that call functions of traits, which are known when all type arguments are put in.
    fn evaluate_generic(&self) -> Vec<Diagnostic> {
        let program = match self.specialized() {
            Ok(program) => program,
            Err(problem) => return vec![*problem],
        };
        let mut found = Vec::new();
        let mut evaluator = Evaluator::new(&program, STEPS);
        for (id, outcome) in evaluator.globals(program.globals.indices()) {
            let value = &program.globals[id];
            let span = value.value.expr.span;
            if self.project.is_std(span.file) {
                continue;
            }
            match outcome {
                Outcome::Stops(places, why) => {
                    found.push(self.stops(value.name, span, &places, &why));
                }
                Outcome::TooMuch => found.push(too_much(value.name, span)),
                _ => {}
            }
        }
        found
    }

    /// A constant that can't be computed. `places` lead from where it stops to the constant.
    pub fn stops(&self, name: Symbol, value: Span, places: &[Span], why: &Why) -> Diagnostic {
        self.cannot_compute(&format!("the constant `{name}`"), value, places, why)
    }

    /// The same for anything that is computed while the program is checked: `what` is its name in the message.
    pub fn cannot_compute(
        &self,
        what: &str,
        value: Span,
        places: &[Span],
        why: &Why,
    ) -> Diagnostic {
        let inside =
            |s: &&Span| s.file == value.file && value.start <= s.start && s.end <= value.end;
        let at = places.iter().find(inside).copied().unwrap_or(value);
        let why = match why {
            Why::Panic(message) => format!("it panics with \"{message}\""),
            Why::DividesByZero => "it divides by zero".to_string(),
            Why::Overflow => "a result doesn't fit in its type".to_string(),
            Why::Outside => "an index isn't in its list".to_string(),
            Why::TooDeep => "too many calls are inside each other".to_string(),
        };
        let mut diagnostic = Diagnostic::error(
            "const.stops",
            at,
            format!("{what} can't be computed, because {why}"),
        );
        let outside = places.iter().find(|s| !self.project.is_std(s.file));
        if let Some(outside) = outside.filter(|s| !inside(s)) {
            diagnostic = diagnostic.label(*outside, "it stops here");
        }
        diagnostic
    }
}

/// The warning for a constant that takes too long.
fn too_much(name: Symbol, value: Span) -> Diagnostic {
    let diagnostic = Diagnostic::warning(
        "const.too_much",
        value,
        format!(
            "the constant `{name}` is too much work to compute before the program runs, so it is computed when it is first used"
        ),
    );
    diagnostic.note(format!(
        "up to {STEPS_SHOWN} calls and rounds of loops are tried at every check"
    ))
}
