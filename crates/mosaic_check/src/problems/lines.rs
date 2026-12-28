//! A `Divider` that nobody sees, because nothing makes it longer than 0px.

use mosaic_abi::{Align, Axis, NodeKind, PropId};
use mosaic_base::{Diagnostic, FixStatus, Symbol};
use mosaic_ir::{CompUse, Const, Expr, ExprKind};

use super::around::Step;
use super::{Look, case, has_any};

/// What gives a line a width, or a height.
const WIDENS: [PropId; 5] = [
    PropId::Width,
    PropId::MinWidth,
    PropId::PadStart,
    PropId::PadEnd,
    PropId::Aspect,
];
const RAISES: [PropId; 5] = [
    PropId::Height,
    PropId::MinHeight,
    PropId::PadTop,
    PropId::PadBottom,
    PropId::Aspect,
];

impl Look<'_> {
    pub(super) fn lost_line(&mut self, usage: &CompUse, around: &[Step<'_>]) {
        let Some(Step::Node(line)) = around.last() else {
            return;
        };
        let of = &self.program.comps[usage.comp];
        if of.name.as_str() != "Divider" || !(self.is_library)(usage.comp) {
            return;
        }
        let value = |name: &str| -> Option<&Expr> {
            let cell = of.member(Symbol::new(name))?;
            let given = usage.props.iter().find(|(prop, _)| *prop == cell);
            let value = match given {
                Some((_, value)) => value,
                None => of.props.iter().find(|p| p.cell == cell)?.default.as_ref()?,
            };
            Some(&value.expr)
        };
        let has_word = !value("label").is_some_and(
            |label| matches!(&label.kind, ExprKind::Const(Const::Str(text)) if text.as_str().is_empty()),
        );
        let Some(axis) = value("axis") else { return };
        let ExprKind::Variant(case_of_axis, _) = axis.kind else {
            return;
        };
        let is_across = case_of_axis == u32::from(Axis::Horizontal as u8);
        let gets = |props: &[PropId]| has_any(&usage.outer, &usage.outer_rules, props);
        // The words of a `Divider` with a label are as wide as they are.
        if is_across && has_word {
            return;
        }
        let found = match (line.kind, is_across) {
            (NodeKind::Row | NodeKind::Flow, true) if !gets(&WIDENS) && !gets(&[PropId::Fill]) => {
                let kind = if line.kind == NodeKind::Row {
                    "Row"
                } else {
                    "Flow"
                };
                let found = Diagnostic::warning(
                    "layout.no_size",
                    usage.span,
                    format!(
                        "nobody sees this line: a `{kind}` gives it no width, so it is 0px wide"
                    ),
                );
                let title = "let it stand between the others";
                let found = self.with_argument(found, usage, title, "axis: .vertical");
                self.with_argument(
                    found,
                    usage,
                    "let it take the space that is left",
                    "fill: true",
                )
            }
            (NodeKind::Column, false) if !gets(&RAISES) && !gets(&[PropId::Fill]) => {
                let found = Diagnostic::warning(
                    "layout.no_size",
                    usage.span,
                    "nobody sees this line: a `Column` gives it no height, so it is 0px high",
                );
                found.fix(
                    FixStatus::Likely,
                    "let it lie between the others",
                    axis.span,
                    ".horizontal",
                )
            }
            (NodeKind::Column, true)
                if !gets(&WIDENS)
                    && !gets(&[PropId::AlignSelf])
                    && !has_any(&[], &line.rules, &[PropId::Align])
                    && !self.facts.is_given(self.of, line, &[PropId::Align])
                    && case(&line.attrs, PropId::Align)
                        .and_then(Align::from_u8)
                        .is_some_and(|align| align != Align::Stretch) =>
            {
                let align = line.attrs.iter().find(|attr| attr.prop == PropId::Align);
                let mut found = Diagnostic::warning(
                    "layout.no_size",
                    usage.span,
                    "nobody sees this line: it is only as wide as its content, which is 0px",
                );
                if let Some(align) = align {
                    found = found.label(
                        align.value.expr.span,
                        "with this, the `Column` doesn't stretch what is in it",
                    );
                }
                self.with_argument(found, usage, "stretch it", "align_self: .stretch")
            }
            _ => return,
        };
        self.found.push(found);
    }
}
