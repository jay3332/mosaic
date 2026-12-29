//! Work in the background: `runtime/src/work.js` runs it in a turn of its own, and [`super::apart`] says which works run in a worker.

use mosaic_ir::{CellId, CompId, Expr, FuncId, LoadText, OUTDATED_FOR, Program, ServiceId};

use super::Gen;
use crate::runtime::Part;
use crate::{Entry, js};

/// The `TestClock` of a program, which says how long works take, and the service that it stands for.
pub(super) fn test_clock(program: &Program) -> Option<(ServiceId, CompId)> {
    program.comps.iter_enumerated().find_map(|(id, comp)| {
        let service = comp.implements.as_ref()?.service;
        let (clock, _) = program.library_service("clock")?;
        let is_it = comp.name == "TestClock" && service == clock;
        is_it.then_some((service, id))
    })
}

/// The properties of a [`test_clock`] that the runtime reads: `at` and `work`.
pub(super) fn cells_of_test_clock(program: &Program) -> Vec<(CompId, CellId)> {
    let Some((_, comp)) = test_clock(program) else {
        return Vec::new();
    };
    let cells = program.comps[comp].cells.iter_enumerated();
    let read = cells.filter(|(_, cell)| cell.name == "at" || cell.name == "work");
    read.map(|(id, _)| (comp, id)).collect()
}

impl<'p> Gen<'p> {
    /// The steps of a work, which hasn't begun: `work(() => …)`.
    pub(super) fn work(&mut self, id: FuncId, captures: &'p [Expr]) -> js::Expr {
        if let Some(steps) = self.work_apart(id, captures) {
            return steps;
        }
        let func = self.kept_function(id, captures);
        if self.options.entry == Entry::Tests {
            let clock = self.clock_of_test();
            return self.call("testWork", vec![clock, func], self.at);
        }
        self.call("work", vec![func], self.at)
    }

    /// For an `async computed` that only computes: a function that calls another one when a run has been outdated for as long as it may.
    pub(super) fn late(&mut self, text: &LoadText) -> Option<js::Expr> {
        if !text.only_computes {
            return None;
        }
        self.runtime.parts.add(Part::LATE);
        let then = self.var("then");
        let time = js::Expr::Num(OUTDATED_FOR);
        let (stmts, wait) = self.apart(|g| {
            if g.options.entry == Entry::Tests {
                let clock = g.clock_of_test();
                g.call("testLater", vec![clock, time, then.into()], g.at)
            } else {
                g.call("after", vec![time, then.into()], g.at)
            }
        });
        debug_assert!(stmts.is_empty(), "calls need no statements");
        Some(js::Func::giving(vec![then], wait).into())
    }

    /// The clock that the code goes by, if the program has one.
    fn clock_of_test(&mut self) -> js::Expr {
        match test_clock(self.program) {
            Some((service, _)) => self.service_of(service),
            None => js::Expr::Undefined,
        }
    }
}
