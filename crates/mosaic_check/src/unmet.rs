//! `until(() => …)` of `std.tasks` with a condition that nothing can change, so that it waits for ever or not at all.

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{CellKind, Expr, ExprKind, FuncId, Ty, TyId};

use crate::checker::Checker;
use crate::decl::Owner;
use crate::effects::EffectKind;
use crate::hash::Set;

/// A condition that is given to `until`.
struct Asked {
    func: FuncId,
    span: Span,
    /// The types of what it has copied.
    copied: Vec<TyId>,
}

struct Finder {
    until: FuncId,
    found: Vec<Asked>,
}

impl Visitor for Finder {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Call(func, _, values) = &e.kind
            && *func == self.until
            && let [given] = &values[..]
            && let ExprKind::Closure(func, copied) = &given.kind
        {
            self.found.push(Asked {
                func: *func,
                span: given.span,
                copied: copied.iter().map(|value| value.ty).collect(),
            });
        }
        read::walk_expr(self, e);
    }
}

impl Checker<'_> {
    /// Reports conditions that can't change. Needs to know which cells each function reads and writes.
    pub fn unmet_conditions(&mut self) {
        let until = {
            let mut all = self.program.funcs.iter_enumerated();
            all.find(|(id, _)| self.is_until(*id)).map(|(id, _)| id)
        };
        let Some(until) = until else {
            return;
        };
        let mut finder = Finder {
            until,
            found: Vec::new(),
        };
        read::walk_program(&mut finder, &self.program);
        for asked in finder.found {
            // One that asks the clock itself has effects, which is reported.
            let mut known = self.diagnostics.iter();
            if known.any(|known| known.code == "effect.hidden" && known.span == asked.span) {
                continue;
            }
            let Some(asks_clock) = self.never_changes(&asked) else {
                continue;
            };
            let message = if asks_clock {
                "only the time changes in this condition, and nobody asks again because of that"
            } else {
                "nothing in this condition can change, so this waits for ever or not at all"
            };
            self.report(
                Diagnostic::error("async.until_constant", asked.span, message)
                    .note("to wait for a time, use `await clock.sleep(300ms)` or `await clock.until(moment)`"),
            );
        }
    }

    /// Whether this is `until` of `std.tasks`.
    pub fn is_until(&self, id: FuncId) -> bool {
        self.program.funcs[id].name == "until"
            && matches!(self.funcs[id].owner, Owner::Module)
            && self.is_std_func(id)
            && self.modules[self.funcs[id].module].path == "core.tasks"
    }

    /// Whether nothing that a condition reads can change, and then whether it asks for the time. `None` also where that isn't certain.
    fn never_changes(&mut self, asked: &Asked) -> Option<bool> {
        let func = &self.program.funcs[asked.func];
        if !func.is_pure || !func.needs.iter().all(|id| self.is_clock(*id)) {
            return None;
        }
        let asks_clock = !func.needs.is_empty();
        if let Some((comp, _)) = func.owner {
            let cells = &self.program.comps[comp].cells;
            let changes = |cell: usize| {
                let kind = &cells.raw[cell].kind;
                !matches!(kind, CellKind::Service(id, _) if self.is_clock(*id))
            };
            if func.reads.iter().any(changes) {
                return None;
            }
        }
        if self.may_read_more(asked.func, &mut Set::default()) {
            return None;
        }
        let mut copied = asked.copied.iter();
        copied
            .all(|ty| !self.may_hold_what_changes(*ty, &mut Set::default()))
            .then_some(asks_clock)
    }

    fn is_clock(&self, id: mosaic_ir::ServiceId) -> bool {
        let service = &self.program.services[id];
        service.name == "clock" && self.project.is_std(service.span.file)
    }

    /// Whether code uses a token, or calls something of which nobody knows here what it reads.
    fn may_read_more(&self, func: FuncId, seen: &mut Set<FuncId>) -> bool {
        if !seen.insert(func) {
            return false;
        }
        let info = &self.funcs[func];
        match info.owner {
            Owner::Service(id) => return !self.is_clock(id),
            Owner::Trait(_) | Owner::Extern(_) => return true,
            _ => {}
        }
        let mut effects = info.effects.iter();
        effects.any(|effect| match effect.kind {
            EffectKind::Call(func) | EffectKind::Closure(func) => self.may_read_more(func, seen),
            // Cells are known.
            EffectKind::Read(_) | EffectKind::Print | EffectKind::Local => false,
            _ => true,
        })
    }

    /// Whether a copy of a value can still change what it gives: a function that reads a state, a service, a handle.
    fn may_hold_what_changes(&mut self, ty: TyId, seen: &mut Set<TyId>) -> bool {
        if !seen.insert(ty) {
            return false;
        }
        match self.kind(ty) {
            Ty::Func { .. }
            | Ty::View
            | Ty::ScenePart
            | Ty::Rendered(_)
            | Ty::Task(_)
            | Ty::Service(..)
            | Ty::Param(..)
            | Ty::Opaque(_) => return true,
            _ => {}
        }
        let parts = self.parts_of(ty);
        parts
            .into_iter()
            .any(|part| self.may_hold_what_changes(part, seen))
    }
}
