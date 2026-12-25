//! What a component can do over time.

mod aspects;
mod certain;
mod decide;
mod due;
mod ends;
mod follow;
mod graph;
mod judge;
mod output;
mod plan;
mod shortcut;
mod stage;
#[cfg(test)]
mod tests;
mod turns;
mod values;
mod verdict;
mod waits;
mod walk;
mod words;
mod world;

use mosaic_ir::{Code, CompId};

use crate::prove::Prover;
pub(crate) use decide::is_about_states;
pub(crate) use graph::Explored;
pub use output::{Graph, State, Step, StepCause, Wait};

impl<'p> Prover<'p> {
    /// What a component can do over time, with inputs that meet some conditions.
    pub fn states(&self, comp: CompId, givens: &[Code]) -> Graph {
        let specs = &self.program.comps[comp].specs;
        let statements: Vec<&Code> = specs.iter().flat_map(|spec| &spec.asserts).collect();
        self.explore(comp, givens, &statements).graph()
    }

    /// Looks at everything that a component can do, as far as it matters for these statements.
    pub(crate) fn explore(
        &self,
        comp: CompId,
        givens: &[Code],
        statements: &[&Code],
    ) -> Explored<'p> {
        let case = |may_stop: bool| self.case_that(comp, givens, may_stop);
        Explored::new(&case, givens, statements)
    }
}
