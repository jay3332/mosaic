//! A `gap` that is below 0, as people write it for faces that overlap.

use mosaic_abi::NodeKind;
use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{Const, Expr, ExprKind, UnaryOp};

use super::super::Body;
use crate::comps::ViewTarget;
use crate::text::is_inside;

impl Body<'_, '_> {
    /// Warns about it, since it counts as 0. A `Layer` can have one, and lies over its view then.
    pub(super) fn gap_below_zero(&mut self, target: &ViewTarget, name: Symbol, value: &Expr) {
        let ViewTarget::Node(kind) = target else {
            return;
        };
        if !matches!(name.as_str(), "gap" | "line_gap") || *kind == NodeKind::Layer {
            return;
        }
        let Some(at) = below_zero(value) else {
            return;
        };
        // A token wouldn't help, and neither would `raw`.
        let literals = &mut self.c.themes.literals;
        literals.retain(|literal| !is_inside(literal.at, at));
        let size = match kind {
            NodeKind::Column => "height",
            _ => "width",
        };
        let message = format!("`{name}` counts as 0 where it is below 0, so nothing overlaps");
        self.report(Diagnostic::warning("style.gap", at, message).note(format!(
            "children overlap if they stand in boxes that are smaller than they are: in a `Box({size}: 28px) {{ … }}`, one of 40px sticks out by 12px, below the next one"
        )));
    }
}

/// The part of a value that is below 0 whatever happens, as far as it is written there.
fn below_zero(e: &Expr) -> Option<Span> {
    match &e.kind {
        ExprKind::Const(Const::Float(length)) if *length < 0.0 => Some(e.span),
        ExprKind::Unary(UnaryOp::Neg, of) => match of.kind {
            ExprKind::Token(_) => Some(e.span),
            ExprKind::Const(Const::Float(length)) if length > 0.0 => Some(e.span),
            _ => None,
        },
        ExprKind::Block(_, Some(last)) => below_zero(last),
        ExprKind::If(_, then, Some(or_else)) => below_zero(then).or_else(|| below_zero(or_else)),
        ExprKind::Match(_, arms) => arms.iter().find_map(|arm| below_zero(&arm.body)),
        _ => None,
    }
}
