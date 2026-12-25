//! What runs in the background: what it may do, and which values may go there and come back.
//!
//! A work runs beside the window, so it can only compute. It may call functions of libraries that don't care where they are called, which are
//! those of C, Rust and WebAssembly. Everything that it reads goes there at the moment of the call. A function stays where it is, since it may
//! read what changes, and so does what belongs to the window. The rules are in *Work in the background* in chapter 6 of the specification.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    CellId, CellKind, CompId, CompUse, Expr, ExprKind, FuncBody, FuncId, LocalId, Program, Ty,
    TyId, TypeTable, ViewKind,
};

use crate::checker::Checker;
use crate::comps::Sort;
use crate::decl::{Owner, Source};
use crate::effects::{Effect, EffectKind, does_what};
use crate::externs::Lang;
use crate::hash::{Map, Set};

/// A call of `in_background`.
#[derive(Clone, Copy)]
pub(crate) struct Work {
    /// The lambda or function.
    pub func: FuncId,
    /// `in_background`
    pub call: Span,
    /// The argument.
    pub given: Span,
    /// The function around the call.
    pub within: Option<FuncId>,
    /// The component around it.
    pub comp: Option<CompId>,
    /// Nothing uses the value that it gives.
    pub is_unused: bool,
}

/// Something with type parameters.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Generic {
    Func(FuncId),
    Comp(CompId),
}

/// Why a value stays with the window.
struct Stays {
    /// The part of it that is meant, unless it is the value itself: `TableColumn.text`.
    part: Option<String>,
    /// `it is a function, and a function may read what changes`
    why: Why,
}

#[derive(Clone, Copy)]
enum Why {
    Function,
    View(ViewKind),
    Task,
    Canvas,
    Service,
    Handle(Symbol, Lang),
}

/// A value that a work reads.
struct Taken {
    name: Symbol,
    ty: TyId,
    span: Span,
}

/// What the code of a work is made of.
#[derive(Default)]
struct Contents {
    taken: Vec<Taken>,
    /// Where it makes views and services.
    made: Vec<(Span, Why)>,
}

const TAKE_OUT: &str = "take what the work needs out of it first";

impl Checker<'_> {
    /// Checks everything that runs in the background. The effects of all functions are known.
    pub fn background(&mut self) {
        let mut seen = Set::default();
        let mut params: Vec<(Generic, u32, Work)> = Vec::new();
        for work in std::mem::take(&mut self.works) {
            // The code of a service can be there for each implementation, and that of a component for each size.
            if !seen.insert(work.call) {
                continue;
            }
            let reports = self.diagnostics.len();
            let calls_library = self.work_effects(&work);
            self.work_values(&work, &mut params);
            let is_void = self.program.funcs[work.func].ret == TypeTable::VOID;
            if reports == self.diagnostics.len()
                && (is_void || work.is_unused)
                && !calls_library
                && !self.does[work.func.0 as usize].prints
            {
                let message = if is_void {
                    "this gives no value, and running it in the background does nothing else"
                } else {
                    "nothing uses what this gives, and running it in the background does nothing else"
                };
                self.report(Diagnostic::warning("statement.unused", work.given, message));
            }
        }
        self.types_of_works(params);
    }

    // What it does

    /// Reports what a work can't do. Gives whether it calls a library.
    fn work_effects(&mut self, work: &Work) -> bool {
        let mut effects = Vec::new();
        if self.funcs[work.func].owner == Owner::Made {
            self.effects_in(work.func, &mut effects);
        } else {
            effects.push(Effect {
                kind: EffectKind::Call(work.func),
                span: work.given,
            });
        }
        let mut calls_library = false;
        let mut seen: Set<Span> = Set::default();
        for effect in effects {
            let (EffectKind::Call(func) | EffectKind::Closure(func)) = effect.kind else {
                if let Some(diagnostic) = not_in_work(effect)
                    && seen.insert(effect.span)
                {
                    self.report(diagnostic);
                }
                continue;
            };
            // A work in a work is reported where it stands, and so is what waits.
            let mut waited = self.waited_in_works.iter();
            let is_waited = waited.any(|name| name.to(effect.span) == *name);
            if is_waited || self.lang.in_background == Some(func) {
                continue;
            }
            let mut looked = Looked::default();
            let why = self.stays_here(func, &mut looked);
            calls_library |= looked.library;
            if let Some(why) = why
                && seen.insert(effect.span)
            {
                let diagnostic = Diagnostic::error(
                    "background.effect",
                    effect.span,
                    format!(
                        "`{}` can't run in the background: only pure code and functions of C, Rust and wasm can",
                        self.func_name(func)
                    ),
                );
                let diagnostic = match why {
                    Some(why) => diagnostic.note(format!("`{}` {why}", self.func_name(func))),
                    None => diagnostic,
                };
                let called = &self.program.funcs[func];
                self.report(diagnostic.note(if called.ret == TypeTable::VOID {
                    "do it after the `await`, with the value of the lambda"
                } else if called.is_async {
                    "wait for it before, and use its value in the lambda"
                } else {
                    "call it before, and use its value in the lambda"
                }));
            }
        }
        calls_library
    }

    /// The effects of a lambda, with those of the lambdas in it.
    fn effects_in(&self, func: FuncId, out: &mut Vec<Effect>) {
        let info = &self.funcs[func];
        out.extend(info.effects.iter().filter(|effect| {
            // Those are among the lambdas.
            !matches!(effect.kind, EffectKind::Closure(inner) if info.closures.contains(&inner))
        }));
        for inner in &info.closures {
            self.effects_in(*inner, out);
        }
    }

    /// Whether a function can only run in a turn: `Some(None)` if it says so itself, and otherwise with what it does.
    fn stays_here(&self, func: FuncId, looked: &mut Looked) -> Option<Option<String>> {
        if !looked.seen.insert(func) {
            return None;
        }
        let info = &self.funcs[func];
        let has_code = match info.source {
            Source::Func(ast) => ast.body.is_some(),
            Source::Value(_) | Source::Version(..) | Source::Keep(_) => true,
            Source::Intrinsic | Source::Kernel(_) => false,
            // Lambdas.
            Source::None => matches!(self.program.funcs[func].body, FuncBody::Expr(_)),
        };
        match info.owner {
            Owner::Extern(id) => {
                return match self.externs[id].lang {
                    Some(lang) if !can_leave(lang) => Some(Some(format!(
                        "is a function of {}, which lives with the window",
                        lang.name()
                    ))),
                    _ => {
                        looked.library = true;
                        None
                    }
                };
            }
            Owner::Service(_) => {
                return (self.program.funcs[func].name != "system.platform").then_some(None);
            }
            Owner::Trait(_) => return info.needs.is_some().then_some(None),
            Owner::Component(comp)
                if !has_code && matches!(self.comps[comp].sort, Sort::Service(_)) =>
            {
                return Some(None);
            }
            _ => {}
        }
        if !has_code {
            let is_async = self.program.funcs[func].is_async;
            return (info.needs.is_some() || is_async).then_some(None);
        }
        let mut effects = Vec::new();
        self.effects_in(func, &mut effects);
        effects.into_iter().find_map(|effect| match effect.kind {
            EffectKind::Call(next) | EffectKind::Closure(next) => {
                let why = self.stays_here(next, looked)?;
                let name = self.func_name(next);
                Some(Some(match why {
                    Some(why) => format!("calls `{name}`, which {why}"),
                    None => format!("calls `{name}`"),
                }))
            }
            kind => not_in_work(effect).map(|_| Some(does_what(kind).to_string())),
        })
    }

    // What it reads

    /// Reports values that can't go to a work or come back. Notes the type parameters of which that depends.
    fn work_values(&mut self, work: &Work, params: &mut Vec<(Generic, u32, Work)>) {
        let mut contents = self.contents(work);
        contents.taken.sort_by_key(|taken| taken.span.start);
        let mut names = Set::default();
        let mut depends = Vec::new();
        for (span, why) in contents.made {
            self.report(
                Diagnostic::error(
                    "background.type",
                    span,
                    format!("this can't be made in the background: {}", self.says(why)),
                )
                .note("let the work give the values for it, and make it from them"),
            );
        }
        for taken in contents.taken {
            if !names.insert(taken.name) {
                continue;
            }
            if let Some(stays) = self.stays(taken.ty, &mut depends) {
                let whole = format!("`{}` can't go to the background", taken.name);
                let message = self.why_not(&whole, &stays);
                self.report(
                    Diagnostic::error("background.type", taken.span, message).note(TAKE_OUT),
                );
            }
        }
        let ret = self.program.funcs[work.func].ret;
        if let Some(stays) = self.stays(ret, &mut depends) {
            let message = self.why_not(
                "what this gives can't come back from the background",
                &stays,
            );
            self.report(Diagnostic::error("background.type", work.given, message));
        }
        let around = self.generic_around(work.within, work.comp);
        depends.sort_unstable();
        depends.dedup();
        if let Some(around) = around {
            params.extend(depends.into_iter().map(|param| (around, param, *work)));
        }
    }

    /// Follows type parameters to the calls that say what they are, and reports types there that can't go to the background.
    fn types_of_works(&mut self, params: Vec<(Generic, u32, Work)>) {
        if params.is_empty() {
            return;
        }
        let uses = self.uses_of_generics();
        let mut seen: Set<(Generic, u32)> = Set::default();
        let mut reported: Set<Span> = Set::default();
        let mut todo = params;
        while let Some((of, param, work)) = todo.pop() {
            if !seen.insert((of, param)) {
                continue;
            }
            for given in uses.iter().filter(|given| given.of == of) {
                let Some(ty) = given.args.get(param as usize).copied() else {
                    continue;
                };
                let mut depends = Vec::new();
                if let Some(stays) = self.stays(ty, &mut depends)
                    && reported.insert(given.span)
                {
                    let whole = format!("a `{}` can't go to the background", self.show(ty));
                    let message = self.why_not(&whole, &stays);
                    self.report(
                        Diagnostic::error("background.type", given.span, message)
                            .label(work.given, "it would go there here"),
                    );
                }
                if let Some(from) = given.from {
                    todo.extend(depends.into_iter().map(|param| (from, param, work)));
                }
            }
        }
    }

    /// All uses of functions and components with type arguments.
    fn uses_of_generics(&self) -> Vec<Given> {
        // A lambda has the type parameters of the function that it is in.
        let mut parents: Map<FuncId, FuncId> = Map::default();
        for (id, info) in self.funcs.iter_enumerated() {
            parents.extend(info.closures.iter().map(|inner| (*inner, id)));
        }
        let mut uses = Uses {
            from: None,
            found: Vec::new(),
        };
        for (id, func) in self.program.funcs.iter_enumerated() {
            let mut outer = id;
            while let Some(parent) = parents.get(&outer) {
                outer = *parent;
            }
            uses.from = self.generic_around(Some(outer), func.owner.map(|(comp, _)| comp));
            read::walk_func(&mut uses, func);
        }
        for (id, comp) in self.program.comps.iter_enumerated() {
            uses.from = self.generic_around(None, Some(id));
            read::walk_component(&mut uses, comp);
        }
        uses.found
    }

    /// Whose type parameters code has.
    fn generic_around(&self, func: Option<FuncId>, comp: Option<CompId>) -> Option<Generic> {
        if let Some(comp) = comp
            && !self.program.comps[comp].generics.is_empty()
        {
            return Some(Generic::Comp(comp));
        }
        func.map(Generic::Func)
    }

    /// What a work reads: what it captures, and what its code and that of the functions that it calls names.
    fn contents(&self, work: &Work) -> Contents {
        let program = &self.program;
        let mut walk = Walk {
            program,
            at: None,
            comp: work.comp,
            seen: Set::default(),
            cells: Set::default(),
            found: Contents::default(),
        };
        let of = &program.funcs[work.func];
        if self.funcs[work.func].owner == Owner::Made {
            walk.func(work.func, None);
        } else {
            walk.func(work.func, Some(work.given));
        }
        for (id, local) in of.locals.iter_enumerated().take(of.captures as usize) {
            let span = first_use(program, work.func, id).unwrap_or(work.given);
            walk.found.taken.push(Taken {
                name: local.name,
                ty: local.ty,
                span,
            });
        }
        walk.found
    }

    // Which types

    /// Why values of a type stay with the window, if they do. `depends` gets the type parameters that decide it, too.
    fn stays(&mut self, ty: TyId, depends: &mut Vec<u32>) -> Option<Stays> {
        self.stays_with(ty, depends, &mut Set::default())
    }

    fn stays_with(
        &mut self,
        ty: TyId,
        depends: &mut Vec<u32>,
        seen: &mut Set<TyId>,
    ) -> Option<Stays> {
        if !seen.insert(ty) {
            return None;
        }
        let itself = |why| Some(Stays { part: None, why });
        let names: Vec<String> = match self.kind(ty).clone() {
            Ty::Func { .. } => return itself(Why::Function),
            Ty::View | Ty::ScenePart | Ty::Rendered(_) => {
                return itself(Why::View(ViewKind::of(ty).unwrap_or_default()));
            }
            Ty::Task(_) => return itself(Why::Task),
            Ty::Service(..) => return itself(Why::Service),
            Ty::Param(i, _) => {
                depends.push(i);
                return None;
            }
            Ty::Opaque(id) => {
                let decl = self.opaques[id].0;
                let of = &self.opaque_decls[decl];
                let lang = of.library.and_then(|library| self.externs[library].lang);
                if let Some(lang) = lang.filter(|lang| !can_leave(*lang)) {
                    return itself(Why::Handle(of.name, lang));
                }
                if [self.lang.canvas, self.lang.layer].contains(&Some(decl)) {
                    return itself(Why::Canvas);
                }
                Vec::new()
            }
            Ty::Struct(id, _) => {
                let of = &self.program.structs[id];
                let fields = of.fields.iter();
                fields.map(|f| format!("{}.{}", of.name, f.name)).collect()
            }
            Ty::Enum(id, _) => {
                let of = &self.program.enums[id];
                let cases = of.cases.iter();
                let names = cases.flat_map(|case| {
                    let name = format!("{}.{}", of.name, case.name);
                    std::iter::repeat_n(name, case.payload.len())
                });
                names.collect()
            }
            _ => Vec::new(),
        };
        let parts = self.parts_of(ty);
        for (i, part) in parts.into_iter().enumerate() {
            if let Some(mut stays) = self.stays_with(part, depends, seen) {
                stays.part = stays.part.or_else(|| names.get(i).cloned());
                return Some(stays);
            }
        }
        None
    }

    fn why_not(&self, whole: &str, stays: &Stays) -> String {
        match (&stays.part, stays.why) {
            (Some(part), Why::Function) => format!("{whole}: `{part}` in it is a function"),
            (Some(part), why) => format!("{whole}, because of `{part}` in it: {}", self.says(why)),
            (None, why) => format!("{whole}: {}", self.says(why)),
        }
    }

    fn says(&self, why: Why) -> String {
        match why {
            Why::Function => "it is a function, and a function may read what changes".into(),
            Why::View(kind) => format!("a `{}` is made in a turn", kind.name()),
            Why::Task => "a task belongs to the code that has started it".into(),
            Why::Canvas => "a `Canvas` is painted on in a turn".into(),
            Why::Service => "a service lives with the window".into(),
            Why::Handle(name, lang) => format!(
                "`{name}` is a value of {}, which lives with the window",
                lang.name()
            ),
        }
    }
}

/// What was looked at to find out whether a function can run in the background.
#[derive(Default)]
struct Looked {
    seen: Set<FuncId>,
    /// It calls a library that can be called there.
    library: bool,
}

/// Whether functions and handles of a language can be used beside the window.
fn can_leave(lang: Lang) -> bool {
    matches!(lang, Lang::C | Lang::Rust | Lang::Wasm)
}

/// What to say about something that code does itself, if it can't do that in the background.
fn not_in_work(effect: Effect) -> Option<Diagnostic> {
    let (message, note) = match effect.kind {
        EffectKind::Write(name) => (
            "a state can't be written in the background",
            format!("let the lambda give the new value: `{name} = await in_background(() => …)`"),
        ),
        EffectKind::Emit(name) => (
            "an event can't be sent in the background",
            format!("send `{name}` after the `await`"),
        ),
        EffectKind::Claim => (
            "a press can't be claimed in the background",
            "do it before the call".into(),
        ),
        EffectKind::Action => (
            "a function value that can have effects can't be called in the background",
            "call it after the `await`".into(),
        ),
        EffectKind::Wait => (
            "nothing can be waited for in the background",
            "wait for it before, and use its value in the lambda".into(),
        ),
        EffectKind::Start => (
            "nothing can be started in the background",
            "start it after the `await`".into(),
        ),
        _ => return None,
    };
    let diagnostic = Diagnostic::error("background.effect", effect.span, message);
    Some(diagnostic.note(note))
}

/// Type arguments, where something gets them.
struct Given {
    of: Generic,
    args: Vec<TyId>,
    span: Span,
    /// Whose type parameters can be in them.
    from: Option<Generic>,
}

struct Uses {
    from: Option<Generic>,
    found: Vec<Given>,
}

impl Uses {
    fn note(&mut self, of: Generic, args: &[TyId], span: Span) {
        if !args.is_empty() {
            self.found.push(Given {
                of,
                args: args.to_vec(),
                span,
                from: self.from,
            });
        }
    }
}

impl Visitor for Uses {
    fn comp_use(&mut self, usage: &CompUse) {
        self.note(Generic::Comp(usage.comp), &usage.type_args, usage.span);
        read::walk_comp_use(self, usage);
    }
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Call(func, args, _) | ExprKind::CallMut(func, args, ..) = &e.kind {
            self.note(Generic::Func(*func), args, e.span);
        }
        read::walk_expr(self, e);
    }
}

/// Goes through the code of a work and everything that it calls.
struct Walk<'p> {
    program: &'p Program,
    /// The place in the work itself that leads here.
    at: Option<Span>,
    comp: Option<CompId>,
    seen: Set<FuncId>,
    cells: Set<CellId>,
    found: Contents,
}

impl Walk<'_> {
    fn func(&mut self, id: FuncId, at: Option<Span>) {
        let program = self.program;
        if !self.seen.insert(id) {
            return;
        }
        if let FuncBody::Expr(body) = &program.funcs[id].body {
            let outer = std::mem::replace(&mut self.at, at);
            self.expr(body);
            self.at = outer;
        }
    }

    fn take(&mut self, name: Symbol, ty: TyId, span: Span) {
        let span = self.at.unwrap_or(span);
        self.found.taken.push(Taken { name, ty, span });
    }
}

impl Visitor for Walk<'_> {
    fn expr(&mut self, e: &Expr) {
        let program = self.program;
        let at = self.at.unwrap_or(e.span);
        match &e.kind {
            ExprKind::Cell(id) => {
                let Some(comp) = self.comp else { return };
                let cell = &program.comps[comp].cells[*id];
                self.take(cell.name, cell.ty, e.span);
                if let CellKind::Computed(code) = &cell.kind
                    && self.cells.insert(*id)
                {
                    let outer = self.at.replace(at);
                    self.expr(&code.expr);
                    self.at = outer;
                }
            }
            ExprKind::ServiceCell(service, i) => {
                let (name, ty) = &program.services[*service].cells[*i as usize];
                self.take(*name, *ty, e.span);
            }
            ExprKind::ViewBlock(_) | ExprKind::MakeView(_) | ExprKind::Render(_) => {
                let kind = ViewKind::of(e.ty).unwrap_or_default();
                self.found.made.push((at, Why::View(kind)));
                return;
            }
            ExprKind::MakeService(..) => self.found.made.push((at, Why::Service)),
            ExprKind::Closure(func, _) => self.func(*func, self.at),
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) => self.func(*func, Some(at)),
            _ => {}
        }
        read::walk_expr(self, e);
    }
}

/// Where a function first uses a local.
fn first_use(program: &Program, func: FuncId, local: LocalId) -> Option<Span> {
    let FuncBody::Expr(body) = &program.funcs[func].body else {
        return None;
    };
    let mut found = None;
    mosaic_ir::visit::each_expr(body, &mut |e| {
        if found.is_none() && matches!(e.kind, ExprKind::Local(id) if id == local) {
            found = Some(e.span);
        }
    });
    found
}
