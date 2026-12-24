//! Services that need no instance: the platform's, such as `http` and `clock`. Their functions are functions of the runtime library or plain
//! functions around those. They become calls like any other, unless something in the program puts another implementation in their place.

use mosaic_base::{BitSet, Idx};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    CompId, CompKind, Component, Expr, ExprKind, Func, FuncId, Program, Provided, ServiceId,
};

/// Which services are only functions. See the [module](self).
pub struct Services {
    /// Components that keep nothing: all that an instance would be good for.
    plain: BitSet,
    /// Components that the program makes services of.
    made: BitSet,
}

impl Services {
    /// Looks at every component.
    pub fn of(program: &Program) -> Self {
        let mut found = Made(BitSet::new());
        read::walk_program(&mut found, program);
        let plain = program
            .comps
            .iter_enumerated()
            .filter(|(_, comp)| keeps_nothing(comp))
            .map(|(id, _)| id.index())
            .collect();
        Self {
            plain,
            made: found.0,
        }
    }

    /// Whether a function gets the instance that it belongs to.
    pub fn has_instance(&self, func: &Func) -> bool {
        func.owner
            .is_some_and(|(comp, _)| !self.plain.contains(comp.index()))
    }

    /// The function behind a function of a service, when it is always the same one and needs no instance.
    pub fn function(&self, program: &Program, service: ServiceId, method: u32) -> Option<FuncId> {
        let default = program.services[service].default?;
        let of = |comp: CompId| {
            program.comps[comp]
                .implements
                .as_ref()
                .filter(|i| i.service == service)
        };
        let is_replaced = self
            .made
            .iter()
            .any(|comp| comp != default.index() && of(CompId::new(comp)).is_some());
        if is_replaced || !self.plain.contains(default.index()) {
            return None;
        }
        of(default)?.methods.get(method as usize).copied()
    }
}

fn keeps_nothing(comp: &Component) -> bool {
    matches!(comp.kind, CompKind::Service)
        && comp.cells.is_empty()
        && comp.events.is_empty()
        && comp.consumes.is_empty()
        && comp.watches.is_empty()
        && comp.mounts.is_empty()
}

struct Made(BitSet);

impl Visitor for Made {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::MakeService(comp, _) = &e.kind {
            self.0.insert(comp.index());
        }
        read::walk_expr(self, e);
    }
    fn provided(&mut self, provided: &Provided) {
        self.0.insert(provided.comp.index());
        read::walk_provided(self, provided);
    }
}
