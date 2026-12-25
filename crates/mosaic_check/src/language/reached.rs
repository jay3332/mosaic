//! What an app uses, or everything that a package without one has for others. What only tests and explorations use isn't for people.

use mosaic_base::{BitSet, Idx, IndexVec, Span};
use mosaic_ir::visit::Visitor;
use mosaic_ir::{
    App, CompId, ContextId, FuncId, GlobalId, Program, ServiceId, Spec, TraitId, TyId,
};

use super::Notes;
use crate::checker::Checker;
use crate::decl::ModuleId;

/// The parts of a program that people see.
#[derive(Default)]
pub(super) struct Reached {
    funcs: BitSet,
    comps: BitSet,
    globals: BitSet,
    contexts: BitSet,
    services: BitSet,
    traits: BitSet,
    /// Found, but not looked at yet.
    todo: Vec<Todo>,
}

enum Todo {
    Func(FuncId),
    Comp(CompId),
    Global(GlobalId),
    Context(ContextId),
    Service(ServiceId),
    Trait(TraitId),
}

impl Reached {
    pub fn new(c: &Checker) -> Reached {
        let mut reached = Reached::default();
        match &c.program.app {
            Some(app) => reached.app(app, &c.notes),
            None => reached.package(c),
        }
        reached.follow(&c.program);
        reached
    }

    /// Everything of a package without an app, which others can use. What it doesn't use of the library isn't its concern.
    fn package(&mut self, c: &Checker) {
        let root = c.project.root();
        let is_own = |module: ModuleId| Some(c.modules[module].package) == root;
        for (id, info) in c.funcs.iter_enumerated() {
            if is_own(info.module) {
                self.func_id(&id, None);
            }
        }
        for (id, info) in c.comps.iter_enumerated() {
            if is_own(info.module) {
                self.comp_id(&id, None);
            }
        }
        for (id, info) in c.globals.iter_enumerated() {
            if is_own(info.module) {
                self.global_id(&id);
            }
        }
        for (id, place) in c.contexts.iter_enumerated() {
            if is_own(place.module) {
                self.context_id(&id);
            }
        }
        for (id, place) in c.services.iter_enumerated() {
            if is_own(place.place.module) {
                self.service_id(&id);
            }
        }
        for title in &c.notes.titles {
            self.code(&title.code);
        }
    }

    fn app(&mut self, app: &App, notes: &Notes) {
        for window in &app.windows {
            self.comp_id(&window.comp, None);
        }
        for (_, comp) in &app.routes {
            self.comp_id(comp, None);
        }
        for (service, provided) in &app.provides {
            self.service_id(service);
            self.provided(provided);
        }
        if let Some(func) = &app.on_stop {
            self.func_id(func, None);
        }
        for title in &notes.titles {
            self.code(&title.code);
        }
    }

    /// Finds what is used by what was found.
    fn follow(&mut self, program: &Program) {
        while let Some(todo) = self.todo.pop() {
            match todo {
                Todo::Func(id) => self.func(&program.funcs[id]),
                Todo::Comp(id) => self.component(&program.comps[id]),
                Todo::Global(id) => self.code(&program.globals[id].value),
                Todo::Context(id) => self.code(&program.contexts[id].default),
                Todo::Service(id) => {
                    if let Some(comp) = &program.services[id].default {
                        self.comp_id(comp, None);
                    }
                }
                Todo::Trait(id) => {
                    for made in program.impls.iter().filter(|made| made.of == id) {
                        for method in &made.methods {
                            self.func_id(method, None);
                        }
                    }
                }
            }
        }
    }

    pub fn has_func(&self, id: FuncId) -> bool {
        self.funcs.contains(id.index())
    }

    pub fn has_comp(&self, id: CompId) -> bool {
        self.comps.contains(id.index())
    }

    pub fn has_global(&self, id: GlobalId) -> bool {
        self.globals.contains(id.index())
    }

    pub fn has_context(&self, id: ContextId) -> bool {
        self.contexts.contains(id.index())
    }
}

/// The numbers of what isn't from the library.
fn own<I: Idx, T>(all: &IndexVec<I, T>, is_library: impl Fn(&T) -> bool) -> Vec<I> {
    let own = all.iter_enumerated().filter(|(_, one)| !is_library(one));
    own.map(|(id, _)| id).collect()
}

impl Visitor for Reached {
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        if self.funcs.insert(id.index()) {
            self.todo.push(Todo::Func(*id));
        }
    }

    fn comp_id(&mut self, id: &CompId, _: Option<&Vec<TyId>>) {
        if self.comps.insert(id.index()) {
            self.todo.push(Todo::Comp(*id));
        }
    }

    fn global_id(&mut self, id: &GlobalId) {
        if self.globals.insert(id.index()) {
            self.todo.push(Todo::Global(*id));
        }
    }

    fn context_id(&mut self, id: &ContextId) {
        if self.contexts.insert(id.index()) {
            self.todo.push(Todo::Context(*id));
        }
    }

    fn service_id(&mut self, id: &ServiceId) {
        if self.services.insert(id.index()) {
            self.todo.push(Todo::Service(*id));
        }
    }

    fn trait_id(&mut self, id: &TraitId) {
        if self.traits.insert(id.index()) {
            self.todo.push(Todo::Trait(*id));
        }
    }

    /// Only the prover looks at what a component promises.
    fn spec(&mut self, _: &Spec) {}
}
