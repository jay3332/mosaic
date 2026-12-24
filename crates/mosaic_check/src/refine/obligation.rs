//! What wasn't shown, for provers that know more than linear arithmetic.

use mosaic_base::Span;
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{Conversion, Expr, ExprKind, Program, RefinedId, Ty};

use crate::Checked;

/// A value that may not meet the condition of the refinement type that it is used as. The program is rejected for it, whatever others find
/// out: which programs are right doesn't depend on how strong a prover is. But one can say for which arguments it goes wrong, or that
/// it never does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Obligation {
    /// The type.
    pub refined: RefinedId,
    /// The value, which is also where `refine.unproved` is reported. In the program, a conversion ([`Conversion::Refine`]) to the type is
    /// there.
    pub span: Span,
}

impl Checked {
    /// What was reported as `refine.unproved`, in the order of the program. Nothing if there are other errors too, because then parts of
    /// the program are missing. Otherwise, the program can go through [`mosaic_ir::mono`] although it is rejected.
    pub fn obligations(&self) -> Vec<Obligation> {
        let mut errors = self.diagnostics.iter().filter(|d| d.is_error());
        if !errors.all(|d| d.code == "refine.unproved") {
            return Vec::new();
        }
        let errors = self.diagnostics.iter().filter(|d| d.is_error());
        let mut unproved = Unproved {
            program: &self.program,
            spans: errors.map(|d| d.span).collect(),
            found: Vec::new(),
        };
        if !unproved.spans.is_empty() {
            read::walk_program(&mut unproved, &self.program);
        }
        unproved.found
    }
}

struct Unproved<'p> {
    program: &'p Program,
    spans: Vec<Span>,
    found: Vec<Obligation>,
}

impl Visitor for Unproved<'_> {
    fn expr(&mut self, e: &Expr) {
        if let (ExprKind::Convert(Conversion::Refine, value), Ty::Refined(id)) =
            (&e.kind, self.program.types.get(e.ty))
            && self.program.refined[*id].base == value.ty
            && self.spans.contains(&e.span)
        {
            let obligation = Obligation {
                refined: *id,
                span: e.span,
            };
            if !self.found.contains(&obligation) {
                self.found.push(obligation);
            }
        }
        read::walk_expr(self, e);
    }
}
