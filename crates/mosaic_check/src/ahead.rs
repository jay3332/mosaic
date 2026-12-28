//! Calls that are computed while the program is checked: those of a `const func` whose arguments are constant.
//!
//! Such a call becomes a constant without a name, so everything that comes after this treats it like one that is written. If it would stop, that
//! is an error where the call stands. Everything else stays a call, and one that is too much work gets a warning.

use mosaic_base::{BitSet, Diagnostic, Idx, IndexVec, Span};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::evaluate::{Evaluator, Outcome, Why};
use mosaic_ir::visit::{Visitor, VisitorMut, read, write};
use mosaic_ir::{
    CellId, Code, Expr, ExprKind, Func, FuncBody, FuncId, Global, GlobalId, KernelId, Local,
    LocalId, Place, PlaceRoot, Program, Stmt, StmtKind, TokenId, TraitId, TyId, print,
};

use crate::checker::Checker;
use crate::consts::{STEPS, STEPS_SHOWN};
use crate::decl::Owner;
use crate::hash::{Map, Set};

/// A call of a `const func`.
struct Found {
    /// As the value of a constant. `None` if it uses something from around it.
    code: Option<Code>,
    /// The function that it stands in.
    inside: Option<FuncId>,
    /// The innermost other one that it stands in, as a place among all of them.
    around: Option<usize>,
}

/// What becomes of a call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fate {
    /// It runs when the program does.
    Stays,
    /// It has a value.
    Known,
    /// It would stop, which is reported.
    Stops,
    /// Its value depends on functions of traits, which are known when all type arguments are put in.
    Generic,
}

impl Checker<'_> {
    /// Checks that each `const func` can be computed before the program runs.
    pub fn const_funcs(&mut self) {
        for id in self.all_const_funcs() {
            let effects = self.funcs[id].effects.clone();
            self.constant_effects(&effects, "a `const` function");
            let Some(ast) = self.funcs[id].source.func() else {
                continue;
            };
            if let Some(needs) = ast.needs_span {
                self.report(Diagnostic::error(
                    "function.modifier",
                    needs,
                    "a `const` function can't have `needs`, because there are no services before the program runs",
                ));
            }
            let (ret, mut bad) = (self.program.funcs[id].ret, None);
            self.has_view_or_action(ret, &mut Vec::new(), &mut bad);
            if let Some(bad) = bad {
                let shown = self.show(bad);
                self.report(Diagnostic::error(
                    "const.type",
                    ast.ret.as_ref().map_or(ast.name.span, |ty| ty.span),
                    format!(
                        "a `const` function can't give a `{shown}`, because a constant can't be one"
                    ),
                ));
            }
        }
    }

    /// Without those where the modifier is a mistake.
    fn all_const_funcs(&self) -> Vec<FuncId> {
        let all = self.funcs.iter_enumerated().filter(|(_, info)| {
            let is_right =
                |ast: &mosaic_syntax::ast::Func| ast.is_const && !ast.is_async && !ast.is_mutating;
            matches!(
                info.owner,
                Owner::Module | Owner::Extend(_) | Owner::Theme(_)
            ) && info.source.func().is_some_and(is_right)
        });
        all.map(|(id, _)| id).collect()
    }

    /// Computes the calls, when nothing else is left to do with the code.
    pub fn compute_calls(&mut self) {
        let of: Set<FuncId> = self.all_const_funcs().into_iter().collect();
        if of.is_empty() {
            return;
        }
        let mut found = find(&self.program, &of);
        for call in &mut found {
            let types = call.code.iter().flat_map(types_in);
            let types: Vec<TyId> = types.collect();
            if types.iter().any(|ty| self.has_params(*ty)) {
                // Each copy of the function around it has a call of its own.
                call.code = None;
            }
        }
        if found.iter().all(|call| call.code.is_none()) {
            return;
        }
        let (fates, keys) = self.fates(&found);
        self.lift(&of, &found, &fates, &keys);
    }

    /// What becomes of each call, and what is the same for equal calls.
    fn fates(&mut self, found: &[Found]) -> (Vec<Fate>, Vec<String>) {
        let mut fates: Vec<Fate> = Vec::with_capacity(found.len());
        let mut keys = Vec::with_capacity(found.len());
        // Where the values are, so that equal calls are computed once.
        let mut known: Map<String, Fate> = Map::default();
        let mut reported: Set<Span> = Set::default();
        let mut wrong = Vec::new();
        let mut later = Vec::new();
        // Functions with a call that is too much work. One warning says enough about each.
        let mut slow: Set<FuncId> = Set::default();
        let mut evaluator = Evaluator::new(&self.program, STEPS);
        for call in found {
            let mut key = String::new();
            // What stands in a call with a value is part of that.
            let mut around = call.around;
            while let Some(at) = around.filter(|at| fates[*at] == Fate::Stays) {
                around = found[at].around;
            }
            let fate = match &call.code {
                Some(code) if around.is_none() => {
                    key = key_of(&self.program, code);
                    let before = known.get(&key).copied();
                    before.unwrap_or_else(|| {
                        let (outcome, fits) = evaluator.ahead(code);
                        match outcome {
                            Outcome::Done if fits => Fate::Known,
                            Outcome::Done | Outcome::Unknown => Fate::Stays,
                            Outcome::TooMuch => {
                                wrong.extend(self.too_much(code, &mut slow));
                                Fate::Stays
                            }
                            Outcome::Generic => Fate::Generic,
                            Outcome::Stops(places, why) => {
                                let at = code.expr.span;
                                if !self.project.is_std(at.file) && reported.insert(at) {
                                    wrong.push(self.cannot_call(code, &places, &why));
                                }
                                Fate::Stops
                            }
                        }
                    })
                }
                _ => Fate::Stays,
            };
            if !key.is_empty() && fate != Fate::Stops && !known.contains_key(&key) {
                known.insert(key.clone(), fate);
            }
            if fate == Fate::Generic {
                later.push(fates.len());
            }
            fates.push(fate);
            keys.push(key);
        }
        drop(evaluator);
        self.diagnostics.extend(wrong);
        if !later.is_empty() {
            self.generic_fates(found, &later, &mut fates, &mut slow);
        }
        (fates, keys)
    }

    /// The same for calls that need functions of traits, in the program without type parameters.
    fn generic_fates(
        &mut self,
        found: &[Found],
        later: &[usize],
        fates: &mut [Fate],
        slow: &mut Set<FuncId>,
    ) {
        for at in later {
            fates[*at] = Fate::Stays;
        }
        if self.diagnostics.iter().any(Diagnostic::is_error) {
            return;
        }
        let mut program = self.program.clone();
        // Their names are how they are found again.
        let name = |at: usize| format!("call {at}");
        for at in later {
            if let Some(code) = &found[*at].code {
                program.globals.push(constant(name(*at), code.clone()));
            }
        }
        let options = MonoOptions {
            keep_all: true,
            ..Default::default()
        };
        // A program that this can't handle has a mistake that is reported elsewhere.
        let Ok(program) = mono_with(program, &options) else {
            return;
        };
        let names = program.globals.iter_enumerated();
        let places: Map<&str, GlobalId> = names.map(|(id, g)| (g.name.as_str(), id)).collect();
        let mut evaluator = Evaluator::new(&program, STEPS);
        let mut wrong = Vec::new();
        for at in later {
            let Some(id) = places.get(name(*at).as_str()) else {
                continue;
            };
            let code = &program.globals[*id].value;
            // The copy is of a function that has another place in this program.
            let written = found[*at].code.as_ref().unwrap_or(code);
            fates[*at] = match evaluator.ahead(code) {
                (Outcome::Done, true) => Fate::Known,
                (Outcome::TooMuch, _) => {
                    wrong.extend(self.too_much(written, slow));
                    Fate::Stays
                }
                (Outcome::Stops(places, why), _) => {
                    let span = code.expr.span;
                    if !self.project.is_std(span.file) {
                        wrong.push(self.cannot_call(written, &places, &why));
                    }
                    Fate::Stops
                }
                _ => Fate::Stays,
            };
        }
        self.diagnostics.extend(wrong);
    }

    /// The warning for a call that takes too long, if its function has none yet.
    fn too_much(&self, code: &Code, slow: &mut Set<FuncId>) -> Option<Diagnostic> {
        let ExprKind::Call(func, ..) = &code.expr.kind else {
            return None;
        };
        if self.project.is_std(code.expr.span.file) || !slow.insert(*func) {
            return None;
        }
        let name = self.func_name(*func);
        let diagnostic = Diagnostic::warning(
            "const.too_much",
            code.expr.span,
            "this is too much work to compute before the program runs, so it is called when the program gets here",
        );
        let is_own = !self.project.is_std(self.program.funcs[*func].span.file);
        let instead = if is_own {
            ". If it is only for the running program, leave out `const`"
        } else {
            ""
        };
        Some(diagnostic.note(format!(
            "`{name}` is a `const` function: with constant arguments, up to {STEPS_SHOWN} calls and rounds of loops are tried at every check{instead}"
        )))
    }

    /// A call that would stop.
    fn cannot_call(&self, code: &Code, places: &[Span], why: &Why) -> Diagnostic {
        let diagnostic = self.cannot_compute("this call", code.expr.span, places, why);
        let ExprKind::Call(func, ..) = &code.expr.kind else {
            return diagnostic;
        };
        let name = self.func_name(*func);
        diagnostic.note(format!(
            "`{name}` is a `const` function, so it is called when the program is checked if all arguments are constant"
        ))
    }

    /// Makes the calls with values into constants.
    fn lift(&mut self, of: &Set<FuncId>, found: &[Found], fates: &[Fate], keys: &[String]) {
        let mut made: Map<&str, GlobalId> = Map::default();
        let mut reached: Map<&str, BitSet> = Map::default();
        let mut to = vec![None; found.len()];
        for (at, call) in found.iter().enumerate() {
            let (Some(code), Fate::Known) = (&call.code, fates[at]) else {
                continue;
            };
            let key = keys[at].as_str();
            // A constant can't be made by a function that uses it.
            let is_circle = call.inside.is_some_and(|inside| {
                let reached = reached.entry(key);
                let reached = reached.or_insert_with(|| reach(&self.program, &code.expr));
                reached.contains(inside.index())
            });
            let ExprKind::Call(func, ..) = &code.expr.kind else {
                continue;
            };
            if is_circle {
                continue;
            }
            to[at] = Some(match made.get(key) {
                Some(id) => *id,
                None => {
                    let name = self.program.funcs[*func].name.to_string();
                    let id = self.program.globals.push(constant(name, code.clone()));
                    made.insert(key, id);
                    id
                }
            });
        }
        let globals = std::mem::take(&mut self.program.globals);
        let mut lift = Lift { of, to, next: 0 };
        write::walk_program(&mut lift, &mut self.program);
        self.program.globals = globals;
    }
}

fn constant(name: String, code: Code) -> Global {
    Global {
        name: name.as_str().into(),
        ty: code.expr.ty,
        span: code.expr.span,
        value: code,
    }
}

/// The same for two calls only if they are the same. Names alone don't say that, because modules can have the same ones.
fn key_of(program: &Program, code: &Code) -> String {
    use std::fmt::Write;

    struct Ids(String);
    impl Visitor for Ids {
        fn ty(&mut self, id: &TyId) {
            let _ = write!(self.0, " {}", id.0);
        }
        fn func_id(&mut self, id: &FuncId, args: Option<&Vec<TyId>>) {
            let _ = write!(self.0, " f{}", id.0);
            read::walk_type_args(self, args);
        }
    }
    let mut ids = Ids(print::expr(program, None, &code.locals, &code.expr));
    ids.expr(&code.expr);
    ids.0
}

/// The types that a code mentions.
fn types_in(code: &Code) -> Vec<TyId> {
    struct Types(Vec<TyId>);
    impl Visitor for Types {
        fn ty(&mut self, id: &TyId) {
            self.0.push(*id);
        }
    }
    let mut types = Types(Vec::new());
    types.code(code);
    types.0
}

/// Every call of these functions outside of constants, in the order of [`Lift`].
fn find(program: &Program, of: &Set<FuncId>) -> Vec<Found> {
    let values = program.globals.iter();
    let mut finder = Finder {
        program,
        of,
        constants: values.map(|g| std::ptr::from_ref(&g.value)).collect(),
        funcs: program.funcs.indices(),
        inside: None,
        around: None,
        calls: Vec::new(),
        found: Vec::new(),
    };
    read::walk_program(&mut finder, program);
    finder.found
}

struct Finder<'p, F> {
    program: &'p Program,
    of: &'p Set<FuncId>,
    constants: Set<*const Code>,
    /// Those that weren't visited yet.
    funcs: F,
    inside: Option<FuncId>,
    around: Option<usize>,
    /// The calls in the code that is being visited, whose locals are looked at in the end.
    calls: Vec<(usize, Expr)>,
    found: Vec<Found>,
}

impl<F> Finder<'_, F> {
    /// Visits code with locals of its own.
    fn with_locals(&mut self, locals: &IndexVec<LocalId, Local>, walk: impl FnOnce(&mut Self)) {
        let calls = std::mem::take(&mut self.calls);
        let around = self.around.take();
        walk(self);
        self.around = around;
        for (at, call) in std::mem::replace(&mut self.calls, calls) {
            self.found[at].code = as_constant(self.program, locals, call);
        }
    }
}

impl<F: Iterator<Item = FuncId>> Visitor for Finder<'_, F> {
    fn func(&mut self, func: &Func) {
        self.inside = self.funcs.next();
        self.with_locals(&func.locals, |v| read::walk_func(v, func));
        self.inside = None;
    }
    fn code(&mut self, code: &Code) {
        if !self.constants.contains(&std::ptr::from_ref(code)) {
            self.with_locals(&code.locals, |v| read::walk_code(v, code));
        }
    }
    fn expr(&mut self, e: &Expr) {
        if !matches!(&e.kind, ExprKind::Call(func, ..) if self.of.contains(func)) {
            return read::walk_expr(self, e);
        }
        let at = self.found.len();
        self.found.push(Found {
            code: None,
            inside: self.inside,
            around: self.around,
        });
        self.calls.push((at, e.clone()));
        let around = self.around.replace(at);
        read::walk_expr(self, e);
        self.around = around;
    }
}

/// Puts constants in the place of calls.
struct Lift<'a> {
    of: &'a Set<FuncId>,
    /// By the order in which [`Finder`] finds them.
    to: Vec<Option<GlobalId>>,
    next: usize,
}

impl VisitorMut for Lift<'_> {
    fn expr(&mut self, e: &mut Expr) {
        let is_one = matches!(&e.kind, ExprKind::Call(func, ..) if self.of.contains(func));
        let at = self.next;
        self.next += usize::from(is_one);
        // Those inside count too.
        write::walk_expr(self, e);
        if is_one && let Some(id) = self.to[at] {
            e.kind = ExprKind::Global(id);
        }
    }
}

/// A call as the value of a constant, if it uses nothing from around it.
fn as_constant(program: &Program, locals: &IndexVec<LocalId, Local>, call: Expr) -> Option<Code> {
    let mut uses = Uses {
        program,
        is_free: true,
        read: Set::default(),
        named: Map::default(),
    };
    uses.expr(&call);
    let is_own = |id: &LocalId| uses.named.get(id).is_some_and(|times| *times > 0);
    if !uses.is_free || !uses.read.iter().all(is_own) {
        return None;
    }
    let mut code = Code::constant(call);
    let mut own: Vec<LocalId> = uses.named.into_keys().collect();
    own.sort_unstable();
    let mut to = Map::default();
    for id in own {
        to.insert(id, code.locals.push(locals.get(id)?.clone()));
    }
    Renumber(to).expr(&mut code.expr);
    Some(code)
}

struct Renumber(Map<LocalId, LocalId>);

impl VisitorMut for Renumber {
    fn local(&mut self, id: &mut LocalId) {
        *id = self.0[id];
    }
}

/// What an expression uses.
struct Uses<'p> {
    program: &'p Program,
    /// Nothing but locals that is only there where the expression stands.
    is_free: bool,
    /// Locals that are read or changed.
    read: Set<LocalId>,
    /// How often each local is mentioned without that, which is where it gets its value.
    named: Map<LocalId, i32>,
}

impl Uses<'_> {
    fn reads(&mut self, id: LocalId) {
        self.read.insert(id);
        *self.named.entry(id).or_default() -= 1;
    }
}

impl Visitor for Uses<'_> {
    fn local(&mut self, id: &LocalId) {
        *self.named.entry(*id).or_default() += 1;
    }
    fn cell(&mut self, _: &CellId) {
        self.is_free = false;
    }
    fn token_id(&mut self, _: &TokenId) {
        self.is_free = false;
    }
    fn place(&mut self, place: &Place) {
        if let PlaceRoot::Local(id) = place.root {
            self.reads(id);
        }
        read::walk_place(self, place);
    }
    fn stmt(&mut self, stmt: &Stmt) {
        // It would leave the function or loop around the call.
        let leaves = matches!(
            stmt.kind,
            StmtKind::Return(_) | StmtKind::Break | StmtKind::Continue
        );
        self.is_free &= !leaves;
        read::walk_stmt(self, stmt);
    }
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Local(id) => self.reads(*id),
            ExprKind::Closure(func, _) => {
                let func = &self.program.funcs[*func];
                // It can use what the instance has without naming it here, and it has the type parameters of the function around it.
                self.is_free &= func.owner.is_none() && func.generics.is_empty();
            }
            ExprKind::ServiceCell(..)
            | ExprKind::CallService(..)
            | ExprKind::Emit(..)
            | ExprKind::Reload(_)
            | ExprKind::Try { .. }
            | ExprKind::Await(_)
            | ExprKind::Spawn(_)
            | ExprKind::ViewBlock(_)
            | ExprKind::MakeView(_)
            | ExprKind::MakeService(..)
            | ExprKind::Render(_)
            | ExprKind::SpecAttr(..)
            | ExprKind::SpecCall(..)
            | ExprKind::SpecSelf
            | ExprKind::SpecStateIs(..)
            | ExprKind::Error => self.is_free = false,
            _ => {}
        }
        if self.is_free {
            read::walk_expr(self, e);
        }
    }
}

/// The functions that an expression can call, directly or through others and through constants.
fn reach(program: &Program, e: &Expr) -> BitSet {
    #[derive(Default)]
    struct Reach {
        funcs: Vec<FuncId>,
        globals: Vec<GlobalId>,
        traits: Vec<TraitId>,
        kernels: Vec<KernelId>,
    }
    impl Visitor for Reach {
        fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
            self.funcs.push(*id);
        }
        fn global_id(&mut self, id: &GlobalId) {
            self.globals.push(*id);
        }
        fn trait_id(&mut self, id: &TraitId) {
            self.traits.push(*id);
        }
        fn kernel_id(&mut self, id: &KernelId) {
            self.kernels.push(*id);
        }
    }
    let mut found = Reach::default();
    found.expr(e);
    let (mut funcs, mut globals, mut traits) = (BitSet::new(), BitSet::new(), BitSet::new());
    loop {
        if let Some(id) = found.funcs.pop() {
            if funcs.insert(id.index()) {
                match &program.funcs[id].body {
                    FuncBody::Expr(body) => found.expr(body),
                    FuncBody::Kernel(kernel) => found.kernels.push(*kernel),
                    _ => {}
                }
            }
        } else if let Some(id) = found.globals.pop() {
            if globals.insert(id.index()) {
                found.expr(&program.globals[id].value.expr);
            }
        } else if let Some(id) = found.traits.pop() {
            if traits.insert(id.index()) {
                // Whichever type it is.
                let all = program.impls.iter().filter(|one| one.of == id);
                found.funcs.extend(all.flat_map(|one| &one.methods));
            }
        } else if let Some(id) = found.kernels.pop() {
            found.funcs.push(program.kernels[id].reference);
        } else {
            return funcs;
        }
    }
}
