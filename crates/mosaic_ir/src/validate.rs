//! Checks that a program keeps the promises of the IR.
//!
//! [`validate`] gives every violation as a sentence that says where it is. An empty list means that a backend can rely on everything the
//! documentation of the IR says: ids refer to something, types agree, locals are set before they are read, cells are used where they
//! exist, patterns fit, dependencies and effects are complete, and nothing generic is left after [`crate::mono`]. What the
//! [text](crate::text) decides has to cover what is still there; whether it says more than the text did can't be seen anymore.
//!
//! Meant for tests, fuzzers and debug builds after each pass; it recomputes all effects.

mod code;
mod decls;
mod text;
mod views;

use mosaic_base::{BitSet, Idx, IndexVec, Symbol};

use crate::{
    CellId, CellKind, Code, CompId, Component, Func, FuncId, Program, Ty, TyId, effects, print,
    visit::{Visitor, read},
};

/// How far a program is through the compiler.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    /// Straight from the checker: type parameters and trait calls are fine, and so is [`crate::ExprKind::Error`] when it reported errors.
    Checked,
    /// After [`crate::mono`]: every type is concrete.
    Mono,
}

/// Every violation in a program, in the order of the program.
pub fn validate(program: &Program, stage: Stage) -> Vec<String> {
    let mut v = Validator {
        program,
        stage,
        errors: Vec::new(),
        place: String::new(),
    };
    // Everything after this looks things up by id, so it can only run when ids are fine.
    v.ids();
    if !v.errors.is_empty() {
        return v.errors;
    }
    v.declarations();
    for id in program.funcs.indices() {
        v.func(id);
    }
    let named_lets = crate::text::kept(program);
    for id in program.comps.indices() {
        v.component(id);
        if stage == Stage::Mono {
            v.text(id, &named_lets[id]);
        }
    }
    v.effects();
    v.errors
}

/// Panics with all violations and the program when there are any. For tests.
#[track_caller]
pub fn assert_valid(program: &Program, stage: Stage) {
    let errors = validate(program, stage);
    assert!(
        errors.is_empty(),
        "invalid program:\n{}\n\n{}",
        errors.join("\n"),
        print::program(program)
    );
}

struct Validator<'a> {
    program: &'a Program,
    stage: Stage,
    errors: Vec<String>,
    /// What is being checked, for messages.
    place: String,
}

impl Validator<'_> {
    fn error(&mut self, message: impl std::fmt::Display) {
        self.errors.push(format!("{}: {message}", self.place));
    }

    fn ensure(&mut self, holds: bool, message: impl FnOnce() -> String) {
        if !holds {
            self.error(message());
        }
    }

    fn ty_name(&self, id: TyId) -> String {
        print::ty(self.program, id)
    }

    fn func_name(&self, id: FuncId) -> String {
        format!("{}#{}", self.program.funcs[id].name, id.0)
    }

    fn ids(&mut self) {
        let program = self.program;
        let mut ids = Ids {
            v: self,
            locals: 0,
            cells: 0,
            blocks: 0,
            generics: None,
            next_func: 0,
        };
        ids.types();
        read::walk_program(&mut ids, program);
    }

    /// Compares recorded effects and dependencies with recomputed ones.
    fn effects(&mut self) {
        let program = self.program;
        let effects = effects::analyze(program);
        for (id, func) in program.funcs.iter_enumerated() {
            let summary = effects.func(id);
            self.place = format!("function `{}`", self.func_name(id));
            let comp = func.owner.map(|(comp, _)| comp);
            for (what, recorded, actual) in [
                ("reads", &func.reads, &summary.reads),
                ("writes", &func.writes, &summary.writes),
            ] {
                if recorded != actual {
                    let recorded = cell_names(program, comp, recorded);
                    let actual = cell_names(program, comp, actual);
                    self.error(format!("{what} {actual} but is recorded as {recorded}"));
                }
            }
            self.ensure(func.is_pure == summary.is_pure(), || {
                format!("is_pure is recorded as {}", func.is_pure)
            });
            self.ensure(func.needs.iter().eq(&summary.needs), || {
                format!(
                    "needs {:?} but is recorded as needing {:?}",
                    summary.needs, func.needs
                )
            });
        }
        for (comp, decl) in program.comps.iter_enumerated() {
            for (cell, kind) in decl.cells.iter_enumerated() {
                if let CellKind::Computed(code) | CellKind::Let(code) = &kind.kind {
                    self.place = format!("component `{}`", decl.path);
                    let reads = effects.code(program, Some(comp), code).reads;
                    self.ensure(!reads.contains(cell.index()), || {
                        format!("cell `{}` depends on itself", kind.name)
                    });
                }
            }
        }
        let expected = effects::dependencies(program, &effects);
        let mut deps = Deps {
            v: self,
            effects: &effects,
            expected: expected.into_iter(),
            may_act: false,
            comp: None,
            next_comp: 0,
            next_func: 0,
        };
        read::walk_program(&mut deps, program);
    }
}

fn cell_names(program: &Program, comp: Option<CompId>, set: &BitSet) -> String {
    let names: Vec<String> = set
        .iter()
        .map(|i| {
            let cell = comp.and_then(|c| program.comps[c].cells.get(CellId(i as u32)));
            cell.map_or_else(|| format!("%{i}"), |c| format!("{}.{i}", c.name))
        })
        .collect();
    format!("{{{}}}", names.join(", "))
}

/// Compares the dependencies of codes, in the order of [`effects::dependencies`].
struct Deps<'v, 'a> {
    v: &'v mut Validator<'a>,
    effects: &'v effects::Effects,
    expected: std::vec::IntoIter<BitSet>,
    /// Effects are fine in the code being walked.
    may_act: bool,
    comp: Option<CompId>,
    next_comp: u32,
    next_func: u32,
}

impl Visitor for Deps<'_, '_> {
    fn cell_decl(&mut self, cell: &crate::Cell) {
        // The first value of a state may be made with effects, and `async computed` cells always wait.
        self.may_act = matches!(cell.kind, CellKind::State(_) | CellKind::Async { .. });
        read::walk_cell(self, cell);
        self.may_act = false;
    }
    fn component(&mut self, comp: &Component) {
        self.comp = Some(CompId(self.next_comp));
        self.next_comp += 1;
        self.v.place = format!("component `{}`", comp.path);
        read::walk_component(self, comp);
        self.comp = None;
        self.v.place = "declarations".into();
    }
    fn func(&mut self, func: &Func) {
        self.comp = func.owner.map(|(comp, _)| comp);
        self.v.place = format!("function `{}`", self.v.func_name(FuncId(self.next_func)));
        self.next_func += 1;
        read::walk_func(self, func);
        self.comp = None;
        self.v.place = "declarations".into();
    }
    fn code(&mut self, code: &Code) {
        read::walk_code(self, code);
        let expected = self.expected.next().unwrap_or_default();
        let summary = self.effects.code(self.v.program, self.comp, code);
        if !self.may_act && summary.acts {
            let text = print::expr(self.v.program, self.comp, &code.locals, &code.expr);
            self.v
                .error(format!("`{text}` has effects where only pure code can be"));
        }
        if code.deps != expected {
            let expected = cell_names(self.v.program, self.comp, &expected);
            let actual = cell_names(self.v.program, self.comp, &code.deps);
            let text = print::expr(self.v.program, self.comp, &code.locals, &code.expr);
            self.v.error(format!(
                "`{text}` depends on {expected} but is recorded as depending on {actual}"
            ));
        }
    }
}

/// Checks that every id refers to something.
struct Ids<'v, 'a> {
    v: &'v mut Validator<'a>,
    locals: usize,
    cells: usize,
    blocks: usize,
    /// Number of type parameters in scope, in functions and components.
    generics: Option<usize>,
    next_func: u32,
}

macro_rules! check_ids {
    ($($hook:ident, $Id:ident, $table:ident;)*) => {
        $(fn $hook(&mut self, id: &crate::$Id) {
            self.range(id.index(), self.v.program.$table.len(), stringify!($table));
        })*
    };
}

impl Ids<'_, '_> {
    fn range(&mut self, id: usize, len: usize, table: &str) {
        self.v.ensure(id < len, || {
            format!("mentions number {id} of {len} {table}")
        });
    }

    fn types(&mut self) {
        let program = self.v.program;
        self.v.place = "types".into();
        for (_, ty) in program.types.iter() {
            // Heads of functions about any component, which `mono` leaves out.
            let is_any =
                matches!(ty, Ty::StateRef(id) | Ty::TransitionRef(id) if *id == CompId::ANY);
            if is_any && self.v.stage == Stage::Checked {
                continue;
            }
            read::walk_ty(self, ty);
            if self.v.stage == Stage::Mono {
                let generic = match ty {
                    Ty::Struct(id, args) => program
                        .structs
                        .get(*id)
                        .is_none_or(|s| !s.generics.is_empty() || !args.is_empty()),
                    Ty::Enum(id, args) => program
                        .enums
                        .get(*id)
                        .is_none_or(|e| !e.generics.is_empty() || !args.is_empty()),
                    Ty::Param(..) | Ty::SelfTy | Ty::Infer(_) => true,
                    _ => false,
                };
                self.v.ensure(!generic, || {
                    format!("{ty:?} is still generic after specialization")
                });
            }
        }
    }
}

impl Visitor for Ids<'_, '_> {
    fn ty(&mut self, id: &TyId) {
        self.range(id.index(), self.v.program.types.len(), "types");
        if let Some(generics) = self.generics
            && id.index() < self.v.program.types.len()
        {
            let most = params_in(self.v.program, *id);
            self.v.ensure(most <= generics, || {
                format!("mentions type parameter {most} of {generics}")
            });
        }
    }
    fn local(&mut self, id: &crate::LocalId) {
        self.range(id.index(), self.locals, "locals");
    }
    fn cell(&mut self, id: &CellId) {
        self.range(id.index(), self.cells, "cells");
    }
    fn cells(&mut self, set: &BitSet) {
        if let Some(last) = set.iter().last() {
            self.range(last, self.cells, "cells");
        }
    }
    fn foreign_cell(&mut self, comp: CompId, id: &CellId) {
        if let Some(comp) = self.v.program.comps.get(comp) {
            self.range(id.index(), comp.cells.len(), "cells of another component");
        }
    }
    fn block_id(&mut self, id: &crate::BlockId) {
        self.range(id.index(), self.blocks, "blocks");
    }
    fn func_id(&mut self, id: &FuncId, args: Option<&Vec<TyId>>) {
        self.range(id.index(), self.v.program.funcs.len(), "funcs");
        read::walk_type_args(self, args);
    }
    fn comp_id(&mut self, id: &CompId, args: Option<&Vec<TyId>>) {
        self.range(id.index(), self.v.program.comps.len(), "comps");
        read::walk_type_args(self, args);
    }
    check_ids! {
        global_id, GlobalId, globals;
        token_id, TokenId, tokens;
        theme_id, ThemeId, themes;
        refined_id, RefinedId, refined;
        service_id, ServiceId, services;
        context_id, ContextId, contexts;
        trait_id, TraitId, traits;
        kernel_id, KernelId, kernels;
    }
    fn extern_id(&mut self, id: &crate::ExternId, index: &u32) {
        let program = self.v.program;
        self.range(id.index(), program.externs.len(), "externs");
        if let Some(library) = program.externs.get(*id) {
            self.range(*index as usize, library.funcs.len(), "foreign functions");
        }
    }
    fn code(&mut self, code: &Code) {
        // Codes inside of a function's expressions use the function's locals.
        let outside = self.locals;
        if !code.locals.is_empty() {
            self.locals = code.locals.len();
        }
        read::walk_code(self, code);
        self.locals = outside;
    }
    fn component(&mut self, comp: &Component) {
        self.v.place = format!("component `{}`", comp.path);
        self.cells = comp.cells.len();
        self.blocks = comp.blocks.len();
        self.generics = Some(comp.generics.len());
        read::walk_component(self, comp);
        self.cells = 0;
        self.blocks = 0;
        self.generics = None;
        self.v.place = "declarations".into();
    }
    fn func(&mut self, func: &Func) {
        self.v.place = format!("function `{}#{}`", func.name, self.next_func);
        self.next_func += 1;
        let owner = func
            .owner
            .and_then(|(comp, _)| self.v.program.comps.get(comp));
        // The owner's block is checked as a mention. Components without views have none, and own functions in block 0.
        self.cells = owner.map_or(0, |c| c.cells.len());
        self.blocks = owner.map_or(0, |c| c.blocks.len().max(1));
        self.locals = func.locals.len();
        self.generics = Some(func.generics.len());
        read::walk_func(self, func);
        self.generics = None;
        (self.cells, self.blocks, self.locals) = (0, 0, 0);
        self.v.place = "declarations".into();
    }
}

/// How many type parameters there must be for this type to make sense.
fn params_in(program: &Program, id: TyId) -> usize {
    struct Most<'p>(&'p Program, usize);
    impl Visitor for Most<'_> {
        fn ty(&mut self, id: &TyId) {
            if let Some(ty) = (id.index() < self.0.types.len()).then(|| self.0.types.get(*id)) {
                if let Ty::Param(i, _) = ty {
                    self.1 = self.1.max(*i as usize + 1);
                }
                read::walk_ty(self, ty);
            }
        }
    }
    let mut most = Most(program, 0);
    most.ty(&id);
    most.1
}

/// The first item that occurs a second time.
fn repeated<T: PartialEq + Copy>(items: impl IntoIterator<Item = T>) -> Option<T> {
    let mut seen = Vec::new();
    for item in items {
        if seen.contains(&item) {
            return Some(item);
        }
        seen.push(item);
    }
    None
}

/// Names of locals for messages.
fn local_name(locals: &IndexVec<crate::LocalId, crate::Local>, id: crate::LocalId) -> String {
    let name: Symbol = locals[id].name;
    format!("`{name}.{}`", id.0)
}
