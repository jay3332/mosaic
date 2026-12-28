//! `provide player = … { Text(player.name) }`: the text shows another player than the one that is provided.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{CellKind, CompId, ExprKind, Program};

use crate::comps::rules::walk::{Part, each_in_block, provides_of};
use crate::services::Need;

/// Finds the uses of a name in the blocks of a component that provides it. Its own code has the value from around it.
pub(super) fn outer_uses(program: &Program, id: CompId) -> Vec<Diagnostic> {
    let comp = &program.comps[id];
    let mut found: Vec<(Span, Symbol)> = Vec::new();
    for (what, body) in provides_of(comp) {
        let mut first: Option<Span> = None;
        each_in_block(program, id, body, &mut |part| {
            let Part::Expr(e) = part else { return };
            let is_it = match (&e.kind, what) {
                (ExprKind::Cell(cell), Need::Context(context)) => {
                    matches!(comp.cells[*cell].kind, CellKind::Context(of) if of == context)
                }
                (
                    ExprKind::CallService(of, ..) | ExprKind::ServiceCell(of, _),
                    Need::Service(service),
                ) => *of == service,
                (ExprKind::Cell(cell), Need::Service(service)) => {
                    matches!(comp.cells[*cell].kind, CellKind::Service(of, _) if of == service)
                }
                _ => false,
            };
            if is_it && first.is_none_or(|at| e.span.start < at.start) {
                first = Some(e.span);
            }
        });
        let name = match what {
            Need::Service(service) => program.services[service].name,
            Need::Context(context) => program.contexts[context].name,
        };
        if let Some(at) = first.filter(|at| found.iter().all(|(known, _)| known != at)) {
            found.push((at, name));
        }
    }
    let found = found.into_iter();
    found.map(|(at, name)| outer(at, name)).collect()
}

fn outer(at: Span, name: Symbol) -> Diagnostic {
    let message = format!("`{name}` here isn't the one that this block provides");
    Diagnostic::warning("provide.outer", at, message)
        .note("a component doesn't see what it provides itself, only the components inside do")
        .note("put what is inside into a component of its own, which consumes it")
}
