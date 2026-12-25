//! What an app uses. What only tests, explorations and nobody use isn't for people.

use mosaic_base::{BitSet, Idx};
use mosaic_ir::visit::Visitor;
use mosaic_ir::{CompId, ContextId, FuncId, GlobalId, Program, ServiceId, Spec, TraitId, TyId};

use super::Notes;

/// The parts of a program that its app uses.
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
    /// There is no app: other packages can use everything.
    is_all: bool,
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
    pub fn new(program: &Program, notes: &Notes) -> Reached {
        let mut reached = Reached::default();
        let Some(app) = &program.app else {
            reached.is_all = true;
            return reached;
        };
        for window in &app.windows {
            reached.comp_id(&window.comp, None);
        }
        for (_, comp) in &app.routes {
            reached.comp_id(comp, None);
        }
        for (service, provided) in &app.provides {
            reached.service_id(service);
            reached.provided(provided);
        }
        if let Some(func) = &app.on_stop {
            reached.func_id(func, None);
        }
        for title in &notes.titles {
            reached.code(&title.code);
        }
        while let Some(todo) = reached.todo.pop() {
            match todo {
                Todo::Func(id) => reached.func(&program.funcs[id]),
                Todo::Comp(id) => reached.component(&program.comps[id]),
                Todo::Global(id) => reached.code(&program.globals[id].value),
                Todo::Context(id) => reached.code(&program.contexts[id].default),
                Todo::Service(id) => {
                    if let Some(comp) = &program.services[id].default {
                        reached.comp_id(comp, None);
                    }
                }
                Todo::Trait(id) => {
                    for made in program.impls.iter().filter(|made| made.of == id) {
                        for method in &made.methods {
                            reached.func_id(method, None);
                        }
                    }
                }
            }
        }
        reached
    }

    pub fn has_func(&self, id: FuncId) -> bool {
        self.is_all || self.funcs.contains(id.index())
    }

    pub fn has_comp(&self, id: CompId) -> bool {
        self.is_all || self.comps.contains(id.index())
    }

    pub fn has_global(&self, id: GlobalId) -> bool {
        self.is_all || self.globals.contains(id.index())
    }

    pub fn has_context(&self, id: ContextId) -> bool {
        self.is_all || self.contexts.contains(id.index())
    }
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
