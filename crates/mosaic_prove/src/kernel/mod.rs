//! Do the versions of a kernel match its `reference`?
//!
//! [`Prover::kernel`] gives an [`Outcome`] for each `impl`. What a kernel can be called with, what it computes and what *matching* means is said by
//! the chapter about kernels of the specification: the same value, or both stop.
//!
//! 1. [`domain`] takes the arguments apart into numbers, with the values that each can have.
//! 2. [`trace`] runs `reference` and `impl` on these, and gives a [`graph`] of what is computed, with a condition for every way to stop. It is also
//!    how code is run for one input.
//! 3. [`versus`] makes conditions of the two that hold where they differ.
//! 4. [`decide`] looks whether one of these holds for some input. It tries a few inputs ([`sample`]), writes both in the same way ([`normal`]), tries all
//!    inputs ([`cover`], [`columns`]), and searches with circuits ([`blast`], [`sweep`], [`search`]), whose proofs are checked ([`proof`]).
//! 5. An input that shows a difference is made simpler and run with both versions. Only such a run makes an answer *refuted*.

pub mod answer;
mod blast;
mod circuit;
mod columns;
mod cover;
mod decide;
mod demand;
mod domain;
mod fits;
mod graph;
mod normal;
mod op;
mod proof;
mod sample;
mod search;
mod show;
mod simpler;
mod sweep;
#[cfg(test)]
mod tests;
mod trace;
mod value;
mod values;
mod versus;

use mosaic_ir::{KernelId, Verify};

pub use answer::{Difference, How, KernelAnswer, Outcome, Ran};
pub use fits::Fit;

use crate::answer::{Reason, Verdict, Why};
use crate::prove::Prover;

impl Prover<'_> {
    /// Whether the versions of a kernel match its `reference`, checked as its `verify` says. One answer for each `impl`.
    pub fn kernel(&self, id: KernelId) -> Vec<KernelAnswer> {
        let kernel = &self.program.kernels[id];
        let versions = kernel.impls.iter();
        versions
            .map(|(version, func)| KernelAnswer {
                kernel: id,
                version: *version,
                func: *func,
                span: self.program.funcs[*func].span,
                outcome: self.matches(kernel.reference, *func, kernel.verify),
            })
            .collect()
    }

    /// Whether two functions with the same parameters do the same: give the same value, or both stop. `Lanes<T>` in one stands for `T` in the
    /// other.
    pub fn matches(
        &self,
        reference: mosaic_ir::FuncId,
        other: mosaic_ir::FuncId,
        verify: Verify,
    ) -> Outcome {
        let question = decide::Question {
            program: self.program,
            funcs: [reference, other],
            verify,
        };
        match question.answer() {
            // The arguments aren't numbers, so what is left is what the prover knows about texts and lists.
            Outcome::Unknown(reasons) if reasons.is_empty() => self.by_arithmetic(question.funcs),
            outcome => outcome,
        }
    }

    fn by_arithmetic(&self, [reference, other]: [mosaic_ir::FuncId; 2]) -> Outcome {
        let mut reasons = Vec::new();
        // One direction says nothing about inputs for which only the first one stops.
        for (a, b) in [(reference, other), (other, reference)] {
            match self.same(a, b) {
                Verdict::Proved(_) => {}
                Verdict::Unknown(more) => reasons.extend(more),
                Verdict::Refuted(_) => reasons.push(Reason {
                    span: self.program.funcs[other].span,
                    why: Why::TooHard,
                }),
            }
        }
        if reasons.is_empty() && !has_floats(self.program, reference) {
            return Outcome::Proved {
                inputs: None,
                how: How::Arithmetic,
            };
        }
        if reasons.is_empty() {
            // Numbers are exact there: -0 is 0, and there is no NaN.
            reasons.push(Reason {
                span: self.program.funcs[other].span,
                why: Why::Loose("a float".into()),
            });
        }
        Outcome::Unknown(reasons)
    }
}

/// Whether a function takes or gives a float.
fn has_floats(program: &mosaic_ir::Program, func: mosaic_ir::FuncId) -> bool {
    fn inside(
        program: &mosaic_ir::Program,
        ty: mosaic_ir::TyId,
        seen: &mut Vec<mosaic_ir::TyId>,
    ) -> bool {
        use mosaic_ir::{Dim, Ty};
        if seen.contains(&ty) {
            return false;
        }
        seen.push(ty);
        let parts: Vec<mosaic_ir::TyId> = match program.types.get(ty) {
            Ty::Float | Ty::Float32 => return true,
            Ty::Dim(dim) => return *dim != Dim::Bytes,
            Ty::Optional(t) | Ty::List(t) | Ty::Set(t) => vec![*t],
            Ty::Map(k, v) => vec![*k, *v],
            Ty::Tuple(ts) => ts.clone(),
            Ty::Struct(id, _) => program.structs[*id].fields.iter().map(|f| f.ty).collect(),
            Ty::Enum(id, _) => {
                let parts = program.enums[*id].cases.iter().flat_map(|c| &c.payload);
                parts.map(|(_, ty)| *ty).collect()
            }
            Ty::Refined(id) => vec![program.refined[*id].base],
            _ => return false,
        };
        parts.into_iter().any(|ty| inside(program, ty, seen))
    }
    let func = &program.funcs[func];
    let params = func
        .locals
        .raw
        .iter()
        .take((func.captures + func.params) as usize);
    let mut types = params.map(|p| p.ty).chain([func.ret]);
    types.any(|ty| inside(program, ty, &mut Vec::new()))
}
